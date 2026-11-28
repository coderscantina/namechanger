//! Paths the system hands to the running app: Dock drops and `open -a` on macOS, and the
//! Finder Services entry "Rename with NameChanger". Linux file managers start the app with
//! the paths as arguments, which `main` already imports, so nothing is listened for there.
//!
//! [`register`] runs before the app starts, [`listen`] once it runs; every path batch the
//! system sends then goes into the open window's import, or into a new window when none is open.

use std::path::PathBuf;
use std::sync::OnceLock;

use gpui::{AnyWindowHandle, App, Application};
use gpui_component::Root;

use crate::settings::Settings;
use crate::workspace::Workspace;

type Paths = Vec<PathBuf>;

/// Where the system callbacks, which run without an `App`, leave their paths.
static INBOX: OnceLock<async_channel::Sender<Paths>> = OnceLock::new();

/// Starts collecting paths the system opens in the app. Call before `Application::run`:
/// the first open can arrive before the app has launched, and waits in the returned inbox.
pub fn register(app: &Application) -> Inbox {
    let (sender, inbox) = async_channel::unbounded();
    let _ = INBOX.set(sender);
    #[cfg(target_os = "macos")]
    app.on_open_urls(|urls| send(urls.iter().filter_map(|url| file_url_path(url)).collect()));
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    Inbox(inbox)
}

pub struct Inbox(async_channel::Receiver<Paths>);

/// Imports each batch of paths the system sends until the app quits, and installs the
/// Services provider. Call once the app has launched.
pub fn listen(inbox: Inbox, cx: &mut App) {
    #[cfg(target_os = "macos")]
    services::install();
    cx.spawn(async move |cx| {
        while let Ok(paths) = inbox.0.recv().await {
            cx.update(|cx| import(paths, cx));
        }
    })
    .detach();
}

fn import(paths: Paths, cx: &mut App) {
    let imported = cx
        .windows()
        .into_iter()
        .any(|window| import_into(window, &paths, cx));
    if !imported && let Err(error) = crate::open_window(Settings::load(), paths, cx) {
        eprintln!("cannot open the window: {error}");
    }
}

/// Imports into `window` and raises it when it is the workspace window.
fn import_into(window: AnyWindowHandle, paths: &[PathBuf], cx: &mut App) -> bool {
    window
        .update(cx, |root, window, cx| {
            let workspace = root
                .downcast::<Root>()
                .ok()?
                .read(cx)
                .view()
                .clone()
                .downcast::<Workspace>()
                .ok()?;
            workspace.update(cx, |workspace, cx| workspace.import(paths.to_vec(), cx));
            window.activate_window();
            Some(())
        })
        .is_ok_and(|found| found.is_some())
}

#[cfg(target_os = "macos")]
fn send(paths: Paths) {
    if let Some(sender) = INBOX.get()
        && !paths.is_empty()
    {
        let _ = sender.try_send(paths);
    }
}

/// The path of a `file://` URL, percent decoded; `None` for any other URL.
#[cfg(target_os = "macos")]
fn file_url_path(url: &str) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let rest = url.strip_prefix("file://")?;
    // Finder URLs have an empty host; the path starts at the next slash.
    let path = &rest[rest.find('/')?..];
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let decoded = (bytes[at] == b'%')
            .then(|| bytes.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match decoded {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    Some(PathBuf::from(OsString::from_vec(out)))
}

#[cfg(target_os = "macos")]
mod services {
    //! The provider behind the `NSServices` entry in Info.plist: Finder calls
    //! `renameWithNameChanger:userData:error:` with the selection on a pasteboard.

    use std::ffi::{CStr, c_char};

    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, NSObject};
    use objc2::{AnyThread, define_class, msg_send};

    use super::{file_url_path, send};

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "NameChangerServiceProvider"]
        #[ivars = ()]
        struct Provider;

        impl Provider {
            #[unsafe(method(renameWithNameChanger:userData:error:))]
            fn rename_with_name_changer(
                &self,
                pasteboard: &AnyObject,
                _user_data: Option<&AnyObject>,
                _error: *mut *mut AnyObject,
            ) {
                send(file_urls(pasteboard));
            }
        }
    );

    /// Registers the provider with `NSApp`. Without it the Services menu entry does nothing.
    pub fn install() {
        let Some(app_class) = AnyClass::get(c"NSApplication") else {
            return;
        };
        let provider: Retained<Provider> =
            unsafe { msg_send![super(Provider::alloc().set_ivars(())), init] };
        // SAFETY: `sharedApplication` exists once the app has launched; the provider is not
        // retained by it, so one reference is leaked to keep it alive for the whole run.
        unsafe {
            let app: *mut AnyObject = msg_send![app_class, sharedApplication];
            if !app.is_null() {
                let _: () = msg_send![app, setServicesProvider: &*provider];
            }
        }
        std::mem::forget(provider);
    }

    /// The file paths on a pasteboard, one per item.
    fn file_urls(pasteboard: &AnyObject) -> Vec<std::path::PathBuf> {
        let Some(string_class) = AnyClass::get(c"NSString") else {
            return Vec::new();
        };
        // SAFETY: plain getters on a pasteboard that is alive for the duration of the call;
        // results are autoreleased and read before returning.
        unsafe {
            let kind: *mut AnyObject =
                msg_send![string_class, stringWithUTF8String: c"public.file-url".as_ptr()];
            let items: *mut AnyObject = msg_send![pasteboard, pasteboardItems];
            if items.is_null() {
                return Vec::new();
            }
            let count: usize = msg_send![items, count];
            (0..count)
                .filter_map(|index| {
                    let item: *mut AnyObject = msg_send![items, objectAtIndex: index];
                    let url: *mut AnyObject = msg_send![item, stringForType: kind];
                    if url.is_null() {
                        return None;
                    }
                    let utf8: *const c_char = msg_send![url, UTF8String];
                    let url = CStr::from_ptr(utf8).to_str().ok()?;
                    file_url_path(url)
                })
                .collect()
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::file_url_path;

    #[test]
    fn file_urls_become_decoded_paths() {
        assert_eq!(
            file_url_path("file:///Users/me/My%20Files/caf%C3%A9.txt").as_deref(),
            Some(std::path::Path::new("/Users/me/My Files/café.txt"))
        );
        assert_eq!(file_url_path("https://example.com/a"), None);
    }
}
