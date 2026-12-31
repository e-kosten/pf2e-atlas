use atlas_embedding_contract::{
    EmbeddingError, EmbeddingModelCacheFile, EmbeddingRuntimeConfig, baseline_tokenizer_cache_file,
    embedding_model_for_model_id, profile_for_model, required_embedding_model_cache_files,
    validate_embedding_model_cache,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};
use tracing::info;

pub fn prepare_baseline_tokenizer_cache(
    cache_root: impl AsRef<Path>,
) -> Result<bool, EmbeddingError> {
    let file = baseline_tokenizer_cache_file(cache_root);
    prepare_cache_file(&file, download)
}
pub fn prepare_embedding_model_cache(
    config: &EmbeddingRuntimeConfig,
) -> Result<Vec<PathBuf>, EmbeddingError> {
    let mut downloaded = Vec::new();
    for file in required_embedding_model_cache_files(config) {
        if prepare_cache_file(&file, download)? {
            downloaded.push(file.local_path);
        }
    }
    validate_embedding_model_cache(config)?;
    Ok(downloaded)
}
fn prepare_cache_file(
    file: &EmbeddingModelCacheFile,
    fetch: impl FnOnce(&EmbeddingModelCacheFile) -> Result<(), EmbeddingError>,
) -> Result<bool, EmbeddingError> {
    if file.local_path.is_file() {
        match file.verify() {
            Ok(()) => return Ok(false),
            Err(EmbeddingError::AssetChecksumMismatch { .. }) => {}
            Err(error) => return Err(error),
        }
    }
    let label = embedding_model_for_model_id(file.source_repo)
        .map(profile_for_model)
        .map_or(file.source_repo, |profile| profile.label);
    let asset = match file.source_path {
        "onnx/model.onnx" => "model",
        "onnx/model.onnx_data" => "model weights",
        "tokenizer.json" => "tokenizer",
        _ => "configuration",
    };
    info!(target: "atlas_progress",
        phase = %format!("embedding_model_cache:{}/{}/{}", file.source_repo, file.source_revision, file.source_path),
        repo = file.source_repo, revision = file.source_revision, asset = file.source_path,
        "Downloading {label} {asset}");
    // The existing verified temporary-file/rename path preserves any previous
    // file until its replacement has passed the exact checksum contract.
    fetch(file)?;
    file.verify()?;
    Ok(true)
}
fn download(file: &EmbeddingModelCacheFile) -> Result<(), EmbeddingError> {
    let url = format!(
        "https://huggingface.co/{}/resolve/{}/{}",
        file.source_repo, file.source_revision, file.source_path
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .build()
        .into();
    download_from(file, &url, &agent)
}

fn download_from(
    file: &EmbeddingModelCacheFile,
    url: &str,
    agent: &ureq::Agent,
) -> Result<(), EmbeddingError> {
    const MAX_ATTEMPTS: u32 = 3;
    let mut attempt = 1;
    loop {
        let (result, retryable) = match agent.get(url).call() {
            Ok(mut response) => {
                let result =
                    store_verified_download(file, &mut response.body_mut().as_reader(), url);
                let retryable =
                    matches!(result, Err(EmbeddingError::ModelCacheDownloadFailed { .. }));
                (result, retryable)
            }
            Err(error) => {
                let retryable = matches!(
                    error,
                    ureq::Error::Io(_)
                        | ureq::Error::Timeout(_)
                        | ureq::Error::ConnectionFailed
                        | ureq::Error::StatusCode(408 | 500 | 502 | 503 | 504)
                );
                (Err(download_failed(file, url, error)), retryable)
            }
        };
        if !retryable || attempt == MAX_ATTEMPTS {
            return result;
        }
        info!(target: "atlas_progress", phase = "retry_embedding_model",
            "Search model download interrupted. Retrying (attempt {} of {MAX_ATTEMPTS}).", attempt + 1);
        std::thread::sleep(Duration::from_secs(u64::from(attempt)));
        attempt += 1;
    }
}

fn download_failed(
    file: &EmbeddingModelCacheFile,
    url: &str,
    error: impl std::fmt::Display,
) -> EmbeddingError {
    EmbeddingError::ModelCacheDownloadFailed {
        url: url.into(),
        path: file.local_path.display().to_string(),
        message: error.to_string(),
    }
}
fn store_verified_download(
    file: &EmbeddingModelCacheFile,
    input: &mut dyn io::Read,
    url: &str,
) -> Result<(), EmbeddingError> {
    use io::{Seek, Write};
    let parent = file
        .local_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| EmbeddingError::ModelCachePrepareFailed {
        path: parent.display().to_string(),
        message: e.to_string(),
    })?;
    // Each operation owns its file, including across concurrent model.onnx and
    // model.onnx_data repairs. Drop cleans only this operation's unfinished file.
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|e| {
        EmbeddingError::ModelCachePrepareFailed {
            path: parent.display().to_string(),
            message: e.to_string(),
        }
    })?;
    let temporary_path = temporary.path().to_path_buf();
    let mut buffer = [0; 64 * 1024];
    loop {
        let bytes = match input.read(&mut buffer) {
            Ok(0) => break,
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(download_failed(file, url, error)),
        };
        temporary
            .as_file_mut()
            .write_all(&buffer[..bytes])
            .map_err(|error| EmbeddingError::ModelCachePrepareFailed {
                path: temporary_path.display().to_string(),
                message: error.to_string(),
            })?;
    }
    temporary
        .as_file()
        .sync_all()
        .map_err(|e| EmbeddingError::ModelCachePrepareFailed {
            path: temporary_path.display().to_string(),
            message: e.to_string(),
        })?;
    temporary
        .as_file_mut()
        .rewind()
        .map_err(|e| EmbeddingError::ModelCachePrepareFailed {
            path: temporary_path.display().to_string(),
            message: e.to_string(),
        })?;
    // Verify through the owned descriptor, then publish the same owned file.
    file.verify_reader(&temporary_path, temporary.as_file_mut())?;
    temporary
        .persist(&file.local_path)
        .map_err(|e| EmbeddingError::ModelCachePrepareFailed {
            path: file.local_path.display().to_string(),
            message: e.to_string(),
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disconnected_download_retries_and_publishes_only_the_verified_file() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/model", listener.local_addr().unwrap());
        let directory = tempfile::tempdir().unwrap();
        let file = EmbeddingModelCacheFile {
            source_repo: "test",
            source_revision: "pinned",
            source_path: "model",
            local_path: directory.path().join("model"),
            sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
        };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .proxy(None)
            .timeout_global(Some(Duration::from_secs(5)))
            .build()
            .into();
        std::thread::scope(|scope| {
            let server = scope.spawn(|| {
                for body in ["he", "hello"] {
                    let mut connection = (0..500)
                        .find_map(|_| match listener.accept() {
                            Ok((connection, _)) => Some(connection),
                            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                                std::thread::sleep(Duration::from_millis(10));
                                None
                            }
                            Err(error) => panic!("{error}"),
                        })
                        .expect("request did not arrive");
                    connection.set_nonblocking(false).unwrap();
                    connection
                        .set_read_timeout(Some(Duration::from_secs(5)))
                        .unwrap();
                    let mut request = BufReader::new(&connection);
                    let mut line = String::new();
                    while request.read_line(&mut line).unwrap() > 0 && !line.ends_with("\r\n\r\n") {
                    }
                    write!(
                        connection,
                        "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\n{body}"
                    )
                    .unwrap();
                }
            });
            download_from(&file, &url, &agent).unwrap();
            server.join().unwrap();
        });
        assert_eq!(fs::read(&file.local_path).unwrap(), b"hello");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }
    #[test]
    fn model_asset_downloads_have_distinct_progress_phases() {
        let directory = tempfile::tempdir().unwrap();
        let config = EmbeddingRuntimeConfig::new(
            atlas_embedding_contract::EmbeddingModelId::EmbeddingGemma300M,
            directory.path(),
        );
        let files = required_embedding_model_cache_files(&config);
        let (_, events) = crate::tests::observed_progress(|| {
            for file in &files {
                let result = prepare_cache_file(file, |_| {
                    Err(EmbeddingError::ModelCacheDownloadFailed {
                        url: "test://download".into(),
                        path: file.local_path.display().to_string(),
                        message: "fixture".into(),
                    })
                });
                assert!(matches!(
                    result,
                    Err(EmbeddingError::ModelCacheDownloadFailed { .. })
                ));
            }
        });
        assert!(!files.is_empty());
        assert_eq!(events.len(), files.len());
        for (event, file) in events.iter().zip(&files) {
            assert_eq!(event["asset"], file.source_path);
        }
        let phases = events
            .iter()
            .map(|event| &event["phase"])
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(phases.len(), files.len());
    }

    #[test]
    fn selected_checksum_repair_is_verified_atomic_and_failed_partial_download_preserves_previous_bytes()
     {
        let directory = tempfile::tempdir().unwrap();
        let bytes = b"verified replacement";
        let expected: &'static str =
            "7b78065a0cb885356a64334b6679db89184e8e45d62ce9124a08c5c9376cb21b";
        let file = EmbeddingModelCacheFile {
            source_repo: "test/model",
            source_revision: "pinned-revision",
            source_path: "weights",
            local_path: directory.path().join("pinned-revision/weights"),
            sha256: expected,
        };
        fs::create_dir_all(file.local_path.parent().unwrap()).unwrap();
        fs::write(&file.local_path, b"previous mismatched bytes").unwrap();
        assert!(
            prepare_cache_file(&file, |f| store_verified_download(
                f,
                &mut io::Cursor::new(bytes),
                "test://verified"
            ))
            .unwrap()
        );
        assert_eq!(fs::read(&file.local_path).unwrap(), bytes);
        assert!(!prepare_cache_file(&file, |_| panic!("verified file must not download")).unwrap());
        fs::write(&file.local_path, b"preserve on repair failure").unwrap();
        let error = prepare_cache_file(&file, |f| {
            store_verified_download(
                f,
                &mut io::Cursor::new(b"partial corrupt bytes"),
                "test://partial",
            )
        })
        .unwrap_err();
        assert!(matches!(
            error,
            EmbeddingError::AssetChecksumMismatch { .. }
        ));
        assert_eq!(
            fs::read(&file.local_path).unwrap(),
            b"preserve on repair failure"
        );
        assert_eq!(
            fs::read_dir(file.local_path.parent().unwrap())
                .unwrap()
                .count(),
            1
        );
        struct Broken;
        impl io::Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("interrupted fixture response"))
            }
        }
        let mut interrupted = io::Read::chain(io::Cursor::new(b"partial bytes"), Broken);
        assert!(matches!(
            store_verified_download(&file, &mut interrupted, "test://interrupted"),
            Err(EmbeddingError::ModelCacheDownloadFailed { .. })
        ));
        assert_eq!(
            fs::read(&file.local_path).unwrap(),
            b"preserve on repair failure"
        );
        assert_eq!(
            fs::read_dir(file.local_path.parent().unwrap())
                .unwrap()
                .count(),
            1
        );
        assert!(
            prepare_cache_file(&file, |f| store_verified_download(
                f,
                &mut io::Cursor::new(bytes),
                "test://retry"
            ))
            .unwrap()
        );
        assert_eq!(fs::read(&file.local_path).unwrap(), bytes);
    }

    #[test]
    fn overlapping_repairs_isolate_same_target_and_external_weight_temporaries() {
        use std::sync::mpsc::{self, Receiver, SyncSender};
        use std::time::Duration;

        struct PausedEndReader {
            bytes: io::Cursor<Vec<u8>>,
            reached_end: SyncSender<()>,
            resume: Receiver<()>,
            fail: bool,
        }
        impl io::Read for PausedEndReader {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                let read = self.bytes.read(buffer)?;
                if read != 0 {
                    return Ok(read);
                }
                // io::copy has written all bytes before requesting this read.
                self.reached_end.send(()).unwrap();
                self.resume.recv_timeout(Duration::from_secs(10)).unwrap();
                if self.fail {
                    Err(io::Error::other("interrupted overlapping repair"))
                } else {
                    Ok(0)
                }
            }
        }

        for second_name in ["model.onnx", "model.onnx_data"] {
            let directory = tempfile::tempdir().unwrap();
            let verified = b"complete verified model";
            let file = EmbeddingModelCacheFile {
                source_repo: "test/model",
                source_revision: "pinned-revision",
                source_path: "onnx/model.onnx",
                local_path: directory.path().join("model.onnx"),
                sha256: "21297388972b0194eb2b64dc7a16f6d2be49217646d95b8b1d0e5a4c541cdac8",
            };
            let mut second = file.clone();
            second.local_path = directory.path().join(second_name);
            second.source_path = if second_name == "model.onnx" {
                "onnx/model.onnx"
            } else {
                "onnx/model.onnx_data"
            };
            fs::write(&file.local_path, b"previous model").unwrap();
            if second.local_path != file.local_path {
                fs::write(&second.local_path, b"previous external weights").unwrap();
            }

            let (first_ready, first_wait) = mpsc::sync_channel(0);
            let (finish_first, first_resume) = mpsc::sync_channel(0);
            let first_file = file.clone();
            let first = std::thread::spawn(move || {
                store_verified_download(
                    &first_file,
                    &mut PausedEndReader {
                        bytes: io::Cursor::new(verified.to_vec()),
                        reached_end: first_ready,
                        resume: first_resume,
                        fail: false,
                    },
                    "test://complete",
                )
            });
            first_wait.recv_timeout(Duration::from_secs(10)).unwrap();

            let (second_ready, second_wait) = mpsc::sync_channel(0);
            let (fail_second, second_resume) = mpsc::sync_channel(0);
            let second_file = second.clone();
            let failed = std::thread::spawn(move || {
                store_verified_download(
                    &second_file,
                    &mut PausedEndReader {
                        bytes: io::Cursor::new(b"partial unverified response".to_vec()),
                        reached_end: second_ready,
                        resume: second_resume,
                        fail: true,
                    },
                    "test://partial",
                )
            });
            second_wait.recv_timeout(Duration::from_secs(10)).unwrap();
            let before_publication = fs::read(&file.local_path).unwrap();
            // Publish A while B still owns its open, partially written file.
            finish_first.send(()).unwrap();
            let first_result = first.join().unwrap();
            let after_publication = fs::read(&file.local_path).unwrap();
            // B fails only after A has verified and attempted publication.
            fail_second.send(()).unwrap();
            let failed_result = failed.join().unwrap();

            assert_eq!(before_publication, b"previous model", "{second_name}");
            assert!(first_result.is_ok(), "{second_name}: {first_result:?}");
            assert_eq!(after_publication, verified, "{second_name}");
            assert!(matches!(
                failed_result,
                Err(EmbeddingError::ModelCacheDownloadFailed { .. })
            ));
            assert_eq!(
                fs::read(&file.local_path).unwrap(),
                verified,
                "{second_name}"
            );
            if second.local_path != file.local_path {
                assert_eq!(
                    fs::read(&second.local_path).unwrap(),
                    b"previous external weights"
                );
            }
            assert_eq!(
                fs::read_dir(directory.path()).unwrap().count(),
                if second.local_path == file.local_path {
                    1
                } else {
                    2
                },
                "failed cleanup must leave only the destination assets: {second_name}"
            );
        }
    }
}
