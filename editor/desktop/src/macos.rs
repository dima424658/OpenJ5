use objc2::runtime::{Imp, Sel};
use objc2::{ClassType, sel};
use objc2_app_kit::NSView;
use objc2_foundation::{NSRange, NSRect};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::OnceLock;

type TextRect = unsafe extern "C-unwind" fn(&NSView, Sel, NSRange, *mut NSRange) -> NSRect;

static ORIGINAL: OnceLock<Imp> = OnceLock::new();

/// Backports the detached-view guard from winit PR #4334 for the 0.30 AppKit backend.
pub fn install_text_input_guard(context: &eframe::CreationContext<'_>) {
    let Ok(handle) = context.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };

    // SAFETY: The creation context keeps the AppKit window and its NSView alive.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    // AccessKit can already have subclassed the view when eframe calls us.
    let mut class = view.as_super().as_super().class();
    while class.name() != "WinitView" {
        let Some(superclass) = class.superclass() else {
            return;
        };
        class = superclass;
    }
    let selector = sel!(firstRectForCharacterRange:actualRange:);
    let Some(method) = class.instance_method(selector) else {
        return;
    };

    ORIGINAL.get_or_init(|| {
        // SAFETY: WinitView's method uses the NSTextInputClient signature (TextRect).
        // Installation runs on AppKit's main thread before this callback can run again.
        unsafe { method.set_implementation(std::mem::transmute::<TextRect, Imp>(text_rect)) }
    });
}

unsafe extern "C-unwind" fn text_rect(
    view: &NSView,
    selector: Sel,
    range: NSRange,
    actual_range: *mut NSRange,
) -> NSRect {
    // Keep the window alive for the duration of the original callback.
    let Some(_window) = view.window() else {
        return NSRect::ZERO;
    };
    let Some(original) = ORIGINAL.get().copied() else {
        return NSRect::ZERO;
    };

    // SAFETY: The implementation was captured from this exact selector on WinitView.
    // The receiver and arguments come from AppKit and remain valid for this call.
    unsafe { std::mem::transmute::<Imp, TextRect>(original)(view, selector, range, actual_range) }
}

mod documents {
    use eframe::egui;
    use objc2::runtime::{AnyObject, Imp, Sel};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{MainThreadMarker, NSArray, NSURL};
    use std::cell::RefCell;
    use std::ffi::{CStr, OsStr};
    use std::os::unix::ffi::OsStrExt;
    use std::path::PathBuf;

    #[derive(Default)]
    struct OpenDocuments {
        path: Option<PathBuf>,
        context: Option<egui::Context>,
    }

    thread_local! {
        static OPEN_DOCUMENTS: RefCell<OpenDocuments> = RefCell::default();
    }

    pub(super) fn install() {
        let marker = MainThreadMarker::new().expect("AppKit event loop runs on the main thread");
        let app = NSApplication::sharedApplication(marker);
        // SAFETY: Winit owns and retains this AppKit delegate for the duration of the event loop.
        let Some(delegate) = (unsafe { app.delegate() }) else {
            return;
        };
        let object = std::ptr::from_ref(&*delegate).cast::<AnyObject>();
        let added = unsafe {
            // The installed method has the NSApplicationDelegate openURLs signature.
            objc2::ffi::class_addMethod(
                (&*object).class() as *const _ as *mut _,
                objc2::ffi::sel_registerName(c"application:openURLs:".as_ptr()),
                Some(std::mem::transmute::<OpenUrls, Imp>(open_urls)),
                c"v@:@@".as_ptr(),
            )
        };
        if added {
            // AppKit caches which optional methods its delegate implements.
            app.setDelegate(None);
            app.setDelegate(Some(&delegate));
        }
    }

    type OpenUrls = unsafe extern "C-unwind" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSURL>);

    unsafe extern "C-unwind" fn open_urls(
        _: &AnyObject,
        _: Sel,
        _: &NSApplication,
        urls: &NSArray<NSURL>,
    ) {
        let Some(path) = urls.iter().find_map(|url| {
            // SAFETY: The URL is retained by the array while its filesystem path is copied.
            unsafe {
                url.isFileURL().then(|| {
                    let bytes = CStr::from_ptr(url.fileSystemRepresentation().as_ptr()).to_bytes();
                    PathBuf::from(OsStr::from_bytes(bytes))
                })
            }
        }) else {
            return;
        };
        let context = OPEN_DOCUMENTS.with_borrow_mut(|state| {
            state.path = Some(path);
            state.context.clone()
        });
        if let Some(context) = context {
            context.request_repaint();
        }
    }

    pub fn set_context(context: &egui::Context) {
        OPEN_DOCUMENTS.with_borrow_mut(|state| state.context = Some(context.clone()));
    }

    pub fn take_path() -> Option<PathBuf> {
        OPEN_DOCUMENTS.with_borrow_mut(|state| state.path.take())
    }
}

pub use documents::{set_context as set_document_context, take_path as take_document_path};

pub fn run(options: eframe::NativeOptions, creator: eframe::AppCreator<'static>) -> eframe::Result {
    let events = winit::event_loop::EventLoop::<eframe::UserEvent>::with_user_event().build()?;
    // Install after winit creates its delegate and before AppKit delivers launch events.
    documents::install();
    let mut app = eframe::create_native("OpenJ5", options, creator, &events);
    events.run_app(&mut app)?;
    Ok(())
}
