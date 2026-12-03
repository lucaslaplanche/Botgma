//! The Background setting below 100 %: the page's canvas lets the desktop behind the window show
//! through, blurred. AppKit directly (PrismSDK has no such window option): the window stops being
//! opaque, an `NSVisualEffectView` blurs what is behind it under the content, and the web view
//! stops painting its own background.

/// Shows or hides the blurred desktop behind the page; false where the app cannot show it (the
/// page then keeps its canvas opaque and hides the setting). Until it is first shown, the window
/// stays as PrismSDK made it.
#[cfg(target_os = "macos")]
pub fn set(on: bool) -> bool {
    use objc2::rc::Retained;
    use objc2::runtime::AnyClass;
    use objc2::{MainThreadMarker, MainThreadOnly, Message, msg_send};
    use objc2_app_kit::{
        NSApplication, NSAutoresizingMaskOptions, NSColor, NSView, NSVisualEffectBlendingMode,
        NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindowOrderingMode,
    };
    use objc2_foundation::{NSNumber, NSObjectProtocol, ns_string};
    use std::cell::RefCell;

    thread_local! {
        /// The blur this module added under the page, once shown.
        static BLUR: RefCell<Option<Retained<NSVisualEffectView>>> = const { RefCell::new(None) };
    }
    fn find(view: &NSView, class: &AnyClass) -> Option<Retained<NSView>> {
        if view.isKindOfClass(class) {
            return Some(view.retain());
        }
        view.subviews().iter().find_map(|v| find(&v, class))
    }
    let (Some(mtm), Some(web_class)) = (MainThreadMarker::new(), AnyClass::get(c"WKWebView")) else {
        return false;
    };
    let blur = BLUR.with_borrow(Clone::clone);
    if !on && blur.is_none() {
        return true;
    }
    // The window holding the page's web view: the app's only one (the others are menus,
    // popovers and PrismSDK's layers).
    let windows = NSApplication::sharedApplication(mtm).windows();
    let Some((window, content, web)) = windows.iter().find_map(|w| {
        let content = w.contentView()?;
        let web = find(&content, web_class)?;
        Some((w, content, web))
    }) else {
        return false;
    };
    // The blur goes under the content, in the window's frame view: PrismSDK lays out the
    // content view's subviews itself.
    let Some(frame) = (unsafe { content.superview() }) else { return false };
    window.setOpaque(!on);
    window.setBackgroundColor(Some(&*if on { NSColor::clearColor() } else { NSColor::windowBackgroundColor() }));
    // `drawsBackground`: WebKit's key for it (the macOS WKWebView has no public setter); the
    // web view clears its layer on its next drawing.
    let _: () = unsafe { msg_send![&*web, setValue: &*NSNumber::new_bool(!on), forKey: ns_string!("drawsBackground")] };
    match blur {
        Some(blur) => blur.setHidden(!on),
        None => {
            let blur = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), frame.bounds());
            blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            // The lightest tint that follows light / dark: the desktop shows through
            // (UnderWindowBackground, the window's own, is as grey as an opaque window).
            blur.setMaterial(NSVisualEffectMaterial::FullScreenUI);
            blur.setState(NSVisualEffectState::Active);
            blur.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
            frame.addSubview_positioned_relativeTo(&blur, NSWindowOrderingMode::Below, Some(&content));
            BLUR.set(Some(blur));
        }
    }
    true
}

#[cfg(not(target_os = "macos"))]
pub fn set(_on: bool) -> bool {
    false
}
