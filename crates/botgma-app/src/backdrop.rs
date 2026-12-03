//! The Background setting below 100 %: the page's canvas lets the desktop behind the window show
//! through, blurred. AppKit directly (PrismSDK has no such window option): the window stops being
//! opaque, the window server blurs what is behind it, and the web view stops painting its own
//! background.

/// Shows or hides the blurred desktop behind the page; false where the app cannot show it (the
/// page then keeps its canvas opaque and hides the setting). Until it is first shown, the window
/// stays as PrismSDK made it.
#[cfg(target_os = "macos")]
pub fn set(on: bool) -> bool {
    use objc2::rc::Retained;
    use objc2::runtime::AnyClass;
    use objc2::{MainThreadMarker, Message, msg_send};
    use objc2_app_kit::{NSApplication, NSColor, NSView};
    use objc2_foundation::{NSNumber, NSObjectProtocol, ns_string};
    use std::cell::Cell;
    use std::ffi::{c_char, c_void};

    /// The blur radius, in points: the desktop's shapes and colours stay readable, not its text.
    const BLUR: i32 = 24;
    thread_local! {
        /// Whether the blurred desktop was shown once.
        static SHOWN: Cell<bool> = const { Cell::new(false) };
    }
    fn find(view: &NSView, class: &AnyClass) -> Option<Retained<NSView>> {
        if view.isKindOfClass(class) {
            return Some(view.retain());
        }
        view.subviews().iter().find_map(|v| find(&v, class))
    }
    unsafe extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    /// `CGSSetWindowBackgroundBlurRadius(connection, window, radius)`: the window server's blur of
    /// what is behind a window, with no tint (an `NSVisualEffectView` greys the whole canvas).
    /// Private to CoreGraphics, as iTerm2, kitty and Alacritty use it: looked up when needed, so
    /// a macOS without it only loses the setting.
    type SetBlur = unsafe extern "C" fn(i32, isize, i32) -> i32;
    type Connection = unsafe extern "C" fn() -> i32;
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    let (set_blur, connection) = unsafe {
        let set_blur = dlsym(RTLD_DEFAULT, c"CGSSetWindowBackgroundBlurRadius".as_ptr());
        let connection = dlsym(RTLD_DEFAULT, c"CGSMainConnectionID".as_ptr());
        if set_blur.is_null() || connection.is_null() {
            return false;
        }
        (std::mem::transmute::<*mut c_void, SetBlur>(set_blur), std::mem::transmute::<*mut c_void, Connection>(connection))
    };
    let (Some(mtm), Some(web_class)) = (MainThreadMarker::new(), AnyClass::get(c"WKWebView")) else {
        return false;
    };
    if !on && !SHOWN.get() {
        return true;
    }
    // The window holding the page's web view: the app's only one (the others are menus,
    // popovers and PrismSDK's layers).
    let windows = NSApplication::sharedApplication(mtm).windows();
    let Some((window, web)) = windows.iter().find_map(|w| {
        let web = find(&*w.contentView()?, web_class)?;
        Some((w, web))
    }) else {
        return false;
    };
    // The blur first: when the window server refuses it, the window stays as it was (the page
    // then keeps its canvas opaque).
    if unsafe { set_blur(connection(), window.windowNumber(), if on { BLUR } else { 0 }) } != 0 {
        return false;
    }
    SHOWN.set(true);
    window.setOpaque(!on);
    window.setBackgroundColor(Some(&*if on { NSColor::clearColor() } else { NSColor::windowBackgroundColor() }));
    // `drawsBackground`: WebKit's key for it (the macOS WKWebView has no public setter); the
    // web view clears its layer on its next drawing.
    let _: () = unsafe { msg_send![&*web, setValue: &*NSNumber::new_bool(!on), forKey: ns_string!("drawsBackground")] };
    true
}

#[cfg(not(target_os = "macos"))]
pub fn set(_on: bool) -> bool {
    false
}
