//! Product WebView registration, navigation identity, and native command admission.
use std::{
    collections::HashMap,
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering},
    },
};

use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewWindow, ipc::CapabilityBuilder, webview::PageLoadEvent};
use url::{Origin, Url};

use crate::{Desktop, display, lock, staged_setup};

#[derive(Default)]
pub(crate) struct ProductDocuments {
    documents: Mutex<HashMap<String, Document>>,
    menu_requests: AtomicUsize,
}

struct Document {
    instance: String,
    origin: Origin,
    token: Option<String>,
    settings_request: Option<SettingsRequest>,
}

impl Document {
    fn matches_service(&self, instance: Option<&str>, origin: &Origin) -> bool {
        instance == Some(self.instance.as_str()) && origin == &self.origin
    }

    fn matches_attachment(&self, instance: &str, token: &str) -> bool {
        self.instance == instance && self.token.as_deref() == Some(token)
    }
}

pub(crate) struct DocumentSnapshot {
    pub(crate) label: String,
    pub(crate) origin: Origin,
    pub(crate) token: String,
    pub(crate) settings_request: Option<SettingsRequest>,
}

#[derive(Clone, Copy, Serialize)]
pub(crate) struct SettingsRequest {
    id: usize,
    destination: crate::settings::Destination,
}

pub(crate) struct Authorization<'a> {
    _documents: MutexGuard<'a, HashMap<String, Document>>,
}

impl ProductDocuments {
    pub fn attach_window(
        &self,
        app: &AppHandle,
        label: &str,
        url: &Url,
        instance: &str,
    ) -> Result<(), String> {
        let origin = url.origin();
        if lock(&self.documents)
            .get(label)
            .is_some_and(|doc| doc.instance == instance && doc.origin == origin)
        {
            return Ok(());
        }
        let permission = CapabilityBuilder::new(format!("atlas-setup-{label}-{instance}"))
            .local(false)
            .remote(format!("{}/*", origin.ascii_serialization()))
            .webview(label)
            .permission("allow-desktop-appearance")
            .permission("allow-desktop-settings-open");
        let settings_window = label == crate::settings::WINDOW;
        let permission = if settings_window || cfg!(windows) {
            permission
                .permission("allow-desktop-setup-action")
                .permission("allow-desktop-update-action")
                .permission("allow-desktop-check-for-updates")
                .permission("allow-desktop-channel-action")
                .permission("allow-desktop-settings-ack")
        } else {
            permission
        };
        let permission = if settings_window {
            permission.permission("allow-desktop-settings-pane")
        } else {
            let permission = permission
                .permission("allow-desktop-tab-link")
                .permission("allow-desktop-copy-link")
                .permission("allow-desktop-copy-availability");
            #[cfg(target_os = "macos")]
            let permission = permission
                .permission("allow-desktop-native-tab-title")
                .permission("allow-desktop-history");
            #[cfg(windows)]
            let permission = permission
                .permission("allow-desktop-tabs-state")
                .permission("allow-desktop-tabs-ack")
                .permission("allow-desktop-tabs-close")
                .permission("allow-desktop-tabs-new-window")
                .permission("allow-desktop-tabs-exit-status");
            permission
        };
        app.add_capability(permission).map_err(display)?;
        lock(&self.documents).insert(
            label.into(),
            Document {
                instance: instance.into(),
                origin,
                token: None,
                settings_request: None,
            },
        );
        Ok(())
    }

    pub(crate) fn detach_window(&self, label: &str) {
        lock(&self.documents).remove(label);
    }

    pub(crate) fn clear(&self) {
        lock(&self.documents).clear();
    }

    pub(crate) fn authorize(
        &self,
        label: &str,
        instance: &str,
        token: &str,
        origin: &Origin,
    ) -> Option<Authorization<'_>> {
        let documents = lock(&self.documents);
        if documents
            .get(label)
            .is_some_and(|doc| doc.matches_attachment(instance, token) && &doc.origin == origin)
        {
            Some(Authorization {
                _documents: documents,
            })
        } else {
            None
        }
    }

    fn navigation_started(&self, label: &str, instance: Option<&str>, origin: &Origin) -> bool {
        let mut documents = lock(&self.documents);
        let Some(document) = documents.get_mut(label) else {
            return false;
        };
        document.token = None;
        document.matches_service(instance, origin)
    }

    fn navigation_finished(&self, label: &str, instance: Option<&str>, origin: &Origin) -> bool {
        let mut documents = lock(&self.documents);
        let Some(document) = documents
            .get_mut(label)
            .filter(|document| document.matches_service(instance, origin))
        else {
            return false;
        };
        let mut token = [0; 32];
        if getrandom::fill(&mut token).is_err() {
            return false;
        }
        document.token = Some(token.iter().map(|byte| format!("{byte:02x}")).collect());
        true
    }

    pub(crate) fn ready_documents(&self) -> Vec<DocumentSnapshot> {
        lock(&self.documents)
            .iter()
            .filter_map(|(label, document)| {
                Some(DocumentSnapshot {
                    label: label.clone(),
                    origin: document.origin.clone(),
                    token: document.token.clone()?,
                    settings_request: document.settings_request,
                })
            })
            .collect()
    }

    pub fn attached_to(&self, label: &str, instance: &str) -> bool {
        lock(&self.documents)
            .get(label)
            .is_some_and(|document| document.instance == instance)
    }

    pub(crate) fn has_attached_document(&self) -> bool {
        lock(&self.documents)
            .values()
            .any(|document| document.token.is_some())
    }

    pub fn has_document(&self, label: &str, instance: &str) -> bool {
        lock(&self.documents)
            .get(label)
            .is_some_and(|document| document.instance == instance && document.token.is_some())
    }

    pub fn request_settings(
        &self,
        label: &str,
        instance: &str,
        destination: crate::settings::Destination,
    ) -> Result<(), String> {
        // Store the intent even if the physical WebView is still mounting. Its
        // next authenticated document snapshot will deliver the latest request.
        let mut documents = lock(&self.documents);
        let doc = documents
            .get_mut(label)
            .filter(|doc| doc.instance == instance)
            .ok_or("The Settings destination is no longer available.")?;
        doc.settings_request = Some(SettingsRequest {
            id: self.menu_requests.fetch_add(1, Ordering::Relaxed) + 1,
            destination,
        });
        Ok(())
    }

    pub fn ack_settings(&self, label: &str, token: &str, id: usize) {
        let mut documents = lock(&self.documents);
        if let Some(doc) = documents.get_mut(label)
            && doc.token.as_deref() == Some(token)
            && doc.settings_request.is_some_and(|request| request.id == id)
        {
            doc.settings_request = None;
        }
    }
}

pub(crate) fn owns_document(window: &WebviewWindow, instance: &str, token: &str) -> bool {
    let Ok(url) = window.url() else {
        return false;
    };
    window
        .state::<Desktop>()
        .product_documents
        .authorize(window.label(), instance, token, &url.origin())
        .is_some()
}

#[cfg(target_os = "macos")]
pub(crate) fn owns_attachment(window: &WebviewWindow, instance: &str, token: &str) -> bool {
    let desktop = window.state::<Desktop>();
    lock(&desktop.product_documents.documents)
        .get(window.label())
        .is_some_and(|document| document.matches_attachment(instance, token))
}

pub fn page_load(window: WebviewWindow, payload: tauri::webview::PageLoadPayload<'_>) {
    if payload.event() == PageLoadEvent::Finished {
        crate::zoom::apply(&window);
        #[cfg(target_os = "macos")]
        crate::find_macos::document_loaded(&window);
    }
    let desktop = window.state::<Desktop>();
    let instance = lock(&desktop.launcher)
        .as_ref()
        .map(|launcher| launcher.ready.instance.clone());
    let label = window.label();
    let origin = payload.url().origin();
    if payload.event() == PageLoadEvent::Started {
        let in_product =
            desktop
                .product_documents
                .navigation_started(label, instance.as_deref(), &origin);
        #[cfg(target_os = "macos")]
        crate::mac_history::document_committed(
            &window,
            in_product && label != crate::settings::WINDOW,
        );
        #[cfg(not(target_os = "macos"))]
        let _ = in_product;
        return;
    }
    if !desktop
        .product_documents
        .navigation_finished(label, instance.as_deref(), &origin)
    {
        return;
    }
    staged_setup::load_reference(window.app_handle(), false);
    let reason = if window.label() == crate::settings::WINDOW {
        crate::updates::SelectionRefresh::Check
    } else {
        crate::updates::SelectionRefresh::Attach
    };
    crate::updates::refresh_selection(window.app_handle(), reason);
    staged_setup::broadcast(window.app_handle());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_ack_applies_only_to_the_current_request_and_document() {
        let setup = ProductDocuments::default();
        for label in ["first", "second"] {
            lock(&setup.documents).insert(
                label.into(),
                Document {
                    instance: "current".into(),
                    origin: Url::parse("http://127.0.0.1:4210").unwrap().origin(),
                    token: Some(format!("token-{label}")),
                    settings_request: Some(SettingsRequest {
                        id: 2,
                        destination: crate::settings::Destination::Terminal,
                    }),
                },
            );
        }
        let pending = |label: &str| lock(&setup.documents)[label].settings_request.is_some();
        setup.ack_settings("first", "token-first", 1);
        setup.ack_settings("first", "old-document", 2);
        assert!(pending("first"));
        setup.ack_settings("first", "token-first", 2);
        assert!(!pending("first"));
        assert!(pending("second"));
    }

    #[test]
    fn navigation_rotates_authorization_and_rejects_other_origins_and_instances() {
        let registry = ProductDocuments::default();
        let origin = Url::parse("http://127.0.0.1:4210").unwrap().origin();
        let other = Url::parse("http://127.0.0.1:4211").unwrap().origin();
        lock(&registry.documents).insert(
            "tab".into(),
            Document {
                instance: "current".into(),
                origin: origin.clone(),
                token: Some("old".into()),
                settings_request: None,
            },
        );
        let guard = registry
            .authorize("tab", "current", "old", &origin)
            .unwrap();
        assert!(registry.documents.try_lock().is_err());
        drop(guard);
        assert!(
            registry
                .authorize("tab", "current", "old", &other)
                .is_none()
        );
        assert!(registry.navigation_started("tab", Some("current"), &origin));
        assert!(registry.attached_to("tab", "current"));
        assert!(!registry.has_document("tab", "current"));
        assert!(
            registry
                .authorize("tab", "current", "old", &origin)
                .is_none()
        );
        registry
            .request_settings("tab", "current", crate::settings::Destination::Terminal)
            .unwrap();
        assert!(!registry.navigation_finished("tab", Some("previous"), &origin));
        assert!(!registry.navigation_finished("tab", Some("current"), &other));
        assert!(registry.ready_documents().is_empty());
        assert!(registry.navigation_finished("tab", Some("current"), &origin));
        let snapshot = registry.ready_documents().pop().unwrap();
        assert_ne!(snapshot.token, "old");
        assert_eq!(
            snapshot.settings_request.unwrap().destination,
            crate::settings::Destination::Terminal
        );
        assert!(
            registry
                .authorize("tab", "current", &snapshot.token, &origin)
                .is_some()
        );
        registry.clear();
        assert!(
            registry
                .authorize("tab", "current", &snapshot.token, &origin)
                .is_none()
        );
    }
}
