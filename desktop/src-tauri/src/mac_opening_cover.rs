//! Keeps the provisional WebKit frame behind the native startup canvas.

#![allow(unsafe_code)]

use std::{
    cell::RefCell,
    collections::HashMap,
    ptr::NonNull,
    sync::atomic::{AtomicU64, Ordering},
};

use block2::RcBlock;
use objc2::{MainThreadOnly, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBox, NSBoxType, NSColor, NSTitlePosition, NSWindow,
};
use objc2_foundation::{NSError, NSString, NSTimer};
use objc2_web_kit::{WKContentWorld, WKWebView};
use tauri::{WebviewWindow, window::Color};
use url::{Origin, Url};

const COVER_TIMEOUT_SECONDS: u32 = 30;
const WAIT_FOR_CANVAS: &str = r#"
    const colors = new Set([light, dark]);
    const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
    while (!document.documentElement ||
           !colors.has(getComputedStyle(document.documentElement).backgroundColor)) {
        if (performance.now() >= deadline) throw new Error("Atlas canvas did not paint");
        await frame();
    }
    await frame();
    await frame();
"#;

fn painted_canvas_script() -> Retained<NSString> {
    let Color(lr, lg, lb, _) = crate::appearance::canvas(false);
    let Color(dr, dg, db, _) = crate::appearance::canvas(true);
    NSString::from_str(&format!(
        "const light = 'rgb({lr}, {lg}, {lb})'; const dark = 'rgb({dr}, {dg}, {db})'; \
         const deadline = performance.now() + {}; {WAIT_FOR_CANVAS}",
        COVER_TIMEOUT_SECONDS * 1000,
    ))
}

pub enum Destination {
    Bundled,
    Workspace(Origin),
}

impl Destination {
    fn matches(&self, url: &Url) -> bool {
        match self {
            Self::Bundled => crate::bundled_origin(url),
            Self::Workspace(origin) => url.origin() == *origin,
        }
    }
}

struct Cover {
    generation: u64,
    destination: Destination,
    view: Retained<NSBox>,
    expiry: Retained<NSTimer>,
}

thread_local! {
    static COVERS: RefCell<HashMap<String, Cover>> = RefCell::default();
}

static NEXT_GENERATION: AtomicU64 = AtomicU64::new(0);

pub fn prepare_handoff(window: &WebviewWindow, destination: Destination) -> tauri::Result<u64> {
    let label = window.label().to_owned();
    let generation = next_generation();
    window.with_webview(move |platform| {
        let Some(native) = (unsafe { platform.ns_window().cast::<NSWindow>().as_ref() }) else {
            return;
        };
        install(
            &label,
            native,
            &native.backgroundColor(),
            destination,
            generation,
        );
    })?;
    Ok(generation)
}

pub fn show(label: &str, window: &NSWindow, color: &NSColor, destination: Destination) {
    install(label, window, color, destination, next_generation());
}

fn next_generation() -> u64 {
    NEXT_GENERATION.fetch_add(1, Ordering::Relaxed)
}

fn install(
    label: &str,
    window: &NSWindow,
    color: &NSColor,
    destination: Destination,
    generation: u64,
) {
    let Some(content) = window.contentView() else {
        return;
    };

    let cover = NSBox::initWithFrame(NSBox::alloc(window.mtm()), content.bounds());
    cover.setBoxType(NSBoxType::Custom);
    cover.setTitlePosition(NSTitlePosition::NoTitle);
    cover.setBorderWidth(0.0);
    cover.setFillColor(color);
    cover.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );

    let label = label.to_owned();
    let on_expiry = RcBlock::new({
        let label = label.clone();
        move |_: NonNull<NSTimer>| remove(&label, Some(generation))
    });
    // Scheduled on the AppKit main run loop. The block captures only owned values.
    let expiry = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(
            f64::from(COVER_TIMEOUT_SECONDS),
            false,
            &on_expiry,
        )
    };
    content.addSubview(&cover);
    let previous = COVERS.with_borrow_mut(|covers| {
        covers.insert(
            label,
            Cover {
                generation,
                destination,
                view: cover,
                expiry,
            },
        )
    });
    if let Some(previous) = previous {
        detach(previous);
    }
}

pub fn recolor(label: &str, color: &NSColor) {
    COVERS.with_borrow(|covers| {
        if let Some(cover) = covers.get(label) {
            cover.view.setFillColor(color);
        }
    });
}

pub fn page_committed(window: &WebviewWindow, url: &Url) {
    let label = window.label().to_owned();
    let url = url.clone();
    let _ = window.with_webview(move |platform| {
        let generation = COVERS.with_borrow(|covers| {
            covers
                .get(&label)
                .filter(|cover| cover.destination.matches(&url))
                .map(|cover| cover.generation)
        });
        let Some(generation) = generation else {
            return;
        };
        let view = unsafe { &*platform.inner().cast::<WKWebView>() };
        let completion = RcBlock::new(move |_: *mut AnyObject, error: *mut NSError| {
            if error.is_null() {
                remove(&label, Some(generation));
            }
        });
        // Let the document-start theme paint behind the native cover before
        // exposing the WebView. The renderer still owns the opening indicator.
        unsafe {
            view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &painted_canvas_script(),
                None,
                None,
                &WKContentWorld::pageWorld(view.mtm()),
                Some(&completion),
            )
        };
    });
}

pub fn forget(label: &str) {
    remove(label, None);
}

pub fn cancel(window: &WebviewWindow, generation: u64) {
    let label = window.label().to_owned();
    let _ = window.run_on_main_thread(move || remove(&label, Some(generation)));
}

fn remove(label: &str, generation: Option<u64>) {
    let cover = COVERS.with_borrow_mut(|covers| {
        if covers
            .get(label)
            .is_some_and(|cover| generation.is_none_or(|id| cover.generation == id))
        {
            covers.remove(label)
        } else {
            None
        }
    });
    if let Some(cover) = cover {
        detach(cover);
    }
}

fn detach(cover: Cover) {
    cover.expiry.invalidate();
    cover.view.removeFromSuperview();
}
