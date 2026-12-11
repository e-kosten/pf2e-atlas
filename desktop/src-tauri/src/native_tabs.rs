//! AppKit window grouping. All calls run on the native main thread.

#![allow(unsafe_code)]

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAppearance, NSAppearanceCustomization, NSApplication,
    NSColor, NSEventModifierFlags, NSWindow, NSWindowOrderingMode, NSWindowTabbingMode,
};
use objc2_foundation::{NSArray, NSString};
use objc2_web_kit::WKWebView;
use tauri::{Manager, WebviewWindow, window::Color};

use crate::{
    appearance::{Appearance, canvas},
    display,
    mac_opening_cover::{self, Destination},
};

pub fn apply_appearance(window: &WebviewWindow, appearance: Appearance, dark: bool) {
    let _ = set_canvas(window, dark, Some(appearance), None);
}

pub fn prepare_canvas(
    window: &WebviewWindow,
    dark: bool,
    destination: Destination,
) -> tauri::Result<()> {
    set_canvas(window, dark, None, Some(destination))
}

fn set_canvas(
    window: &WebviewWindow,
    dark: bool,
    appearance: Option<Appearance>,
    destination: Option<Destination>,
) -> tauri::Result<()> {
    let workspace = window.label() != crate::settings::WINDOW;
    let label = window.label().to_owned();
    window.with_webview(move |platform| {
        // Tauri owns both objects and provides them here on the main thread.
        let Some(native) = (unsafe { platform.ns_window().cast::<NSWindow>().as_ref() }) else {
            return;
        };
        if let Some(appearance) = appearance {
            let name = match appearance {
                Appearance::System => None,
                Appearance::Light => Some("NSAppearanceNameAqua"),
                Appearance::Dark => Some("NSAppearanceNameDarkAqua"),
            };
            let appearance =
                name.and_then(|name| NSAppearance::appearanceNamed(&NSString::from_str(name)));
            native.setAppearance(appearance.as_deref());
        }
        let Color(red, green, blue, _) = canvas(dark);
        let background = NSColor::colorWithSRGBRed_green_blue_alpha(
            f64::from(red) / 255.0,
            f64::from(green) / 255.0,
            f64::from(blue) / 255.0,
            1.0,
        );
        native.setBackgroundColor(Some(&background));
        if let Some(destination) = destination {
            mac_opening_cover::show(&label, native, &background, destination);
        } else {
            mac_opening_cover::recolor(&label, &background);
        }
        if workspace {
            let view = unsafe { &*platform.inner().cast::<WKWebView>() };
            unsafe { view.setUnderPageBackgroundColor(Some(&background)) };
        }
    })
}

pub fn system_dark() -> bool {
    MainThreadMarker::new().is_some_and(|main| {
        let dark = NSString::from_str("NSAppearanceNameDarkAqua");
        let light = NSString::from_str("NSAppearanceNameAqua");
        NSApplication::sharedApplication(main)
            .effectiveAppearance()
            .bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[
                dark.as_ref(),
                light.as_ref(),
            ]))
            .is_some_and(|name| name == dark)
    })
}

#[tauri::command]
pub fn desktop_native_tab_title(
    window: WebviewWindow,
    token: String,
    title: String,
) -> Result<(), String> {
    let label = window.label().to_owned();
    crate::run_on_main(window.app_handle(), move |app| {
        let Ok((_, instance)) = crate::current_product(app) else {
            return;
        };
        let Some(window) = app.get_webview_window(&label) else {
            return;
        };
        if !crate::product_document::owns_document(&window, &instance, &token) {
            return;
        }
        if let Err(error) = with_window(&window, |native| {
            native.tab().setTitle(Some(&NSString::from_str(&title)));
        }) {
            eprintln!("Could not name Atlas tab: {error}");
        }
    })
}

#[cfg(debug_assertions)]
pub fn tab_title(window: &WebviewWindow) -> Result<String, String> {
    with_window(window, |native| native.tab().title().to_string())
}

pub fn disable_automatic_grouping() -> Result<(), String> {
    NSWindow::setAllowsAutomaticWindowTabbing(false, main_thread()?);
    Ok(())
}

pub fn configure_zoom_shortcut() {
    let item = MainThreadMarker::new()
        .and_then(|main| NSApplication::sharedApplication(main).mainMenu())
        .and_then(|menu| menu.itemWithTitle(&NSString::from_str("View")))
        .and_then(|item| item.submenu())
        .and_then(|menu| menu.itemWithTitle(&NSString::from_str("Zoom In (+)")));
    if let Some(item) = item {
        item.setKeyEquivalent(&NSString::from_str("+"));
        item.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
        item.setAllowsKeyEquivalentWhenHidden(true);
        item.setHidden(true);
    }
}

pub fn configure(window: &WebviewWindow, product: bool) -> Result<(), String> {
    with_window(window, |native| {
        native.setTabbingMode(if product {
            NSWindowTabbingMode::Automatic
        } else {
            NSWindowTabbingMode::Disallowed
        });
        if product {
            native.setTabbingIdentifier(&NSString::from_str("atlas-product"));
        }
    })
}

pub fn attach(
    source: &WebviewWindow,
    target: &WebviewWindow,
    foreground: bool,
) -> Result<(), String> {
    with_window(source, |source| {
        with_window(target, |target| {
            target.setAppearance(source.appearance().as_deref());
            source.addTabbedWindow_ordered(target, NSWindowOrderingMode::Above);
            let group = source
                .tabGroup()
                .ok_or("Could not create an Atlas tab group.")?;
            if !group
                .windows()
                .iter()
                .any(|window| std::ptr::eq(&*window, target))
            {
                return Err("Could not attach the new Atlas tab.".into());
            }
            if !foreground {
                group.setSelectedWindow(Some(source));
                #[cfg(debug_assertions)]
                if crate::smoke::is_background() {
                    source.orderBack(None);
                    return Ok(());
                }
                source.makeKeyAndOrderFront(None);
            }
            Ok::<(), String>(())
        })?
    })??;
    if foreground {
        select(target)?;
    }
    Ok(())
}

#[cfg(debug_assertions)]
pub fn enable_background_windows() -> Result<(), String> {
    use objc2_app_kit::NSApplicationActivationPolicy;
    NSApplication::sharedApplication(main_thread()?)
        .setActivationPolicy(NSApplicationActivationPolicy::Accessory)
        .then_some(())
        .ok_or_else(|| "Could not enable native background smoke windows.".into())
}

#[cfg(debug_assertions)]
pub fn present_in_background(window: &WebviewWindow) -> Result<(), String> {
    with_window(window, |native| {
        if let Some(group) = native.tabGroup() {
            group.setSelectedWindow(Some(native));
        }
        native.orderBack(None);
    })
}

pub fn select(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(debug_assertions)]
    if crate::smoke::is_background() {
        return present_in_background(window);
    }
    let main = main_thread()?;
    with_window(window, |native| {
        let app = NSApplication::sharedApplication(main);
        app.unhide(None);
        if let Some(group) = native.tabGroup() {
            group.setSelectedWindow(Some(native));
        }
        native.deminiaturize(None);
        native.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    })
}

#[cfg(debug_assertions)]
pub fn verify_group(source: &WebviewWindow, tab: &WebviewWindow) -> Result<(), String> {
    with_window(source, |source| {
        with_window(tab, |tab| {
            let group = source.tabGroup().ok_or("No native tab group")?;
            if group.windows().len() != 2
                || group
                    .selectedWindow()
                    .as_deref()
                    .is_none_or(|selected| !std::ptr::eq(selected, tab))
            {
                return Err("The expected tab was not selected in the original window".into());
            }
            Ok(())
        })?
    })?
}

pub fn report(message: &str, detail: &str) {
    if let Some(alert) = alert(message, detail) {
        alert.runModal();
    }
}

pub fn offer_retry(message: &str, detail: &str) -> bool {
    alert(message, detail).is_some_and(|alert| {
        alert.addButtonWithTitle(&NSString::from_str("Retry"));
        alert.addButtonWithTitle(&NSString::from_str("Close"));
        alert.runModal() == NSAlertFirstButtonReturn
    })
}

fn alert(message: &str, detail: &str) -> Option<objc2::rc::Retained<NSAlert>> {
    eprintln!("{message}: {detail}");
    #[cfg(debug_assertions)]
    if crate::smoke::block_background_escape(message, detail) {
        return None;
    }
    let alert = NSAlert::new(main_thread().ok()?);
    alert.setMessageText(&NSString::from_str(message));
    alert.setInformativeText(&NSString::from_str(detail));
    Some(alert)
}

fn main_thread() -> Result<MainThreadMarker, String> {
    MainThreadMarker::new()
        .ok_or_else(|| "Atlas window placement requires the macOS main thread.".into())
}

fn with_window<T>(
    window: &WebviewWindow,
    action: impl FnOnce(&NSWindow) -> T,
) -> Result<T, String> {
    main_thread()?;
    let native = window.ns_window().map_err(display)?.cast::<NSWindow>();
    // Tauri owns the NSWindow. Use the borrowed pointer synchronously on the
    // main thread without keeping it beyond this call.
    let native = unsafe { native.as_ref() }.ok_or("The Atlas window is unavailable.")?;
    Ok(action(native))
}
