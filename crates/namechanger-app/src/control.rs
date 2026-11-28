//! A control channel for agents and evidence scripts: with `NAMECHANGER_CONTROL=1` the app
//! listens on the Unix socket `$TMPDIR/namechanger-<pid>.sock` (user only, removed on quit), or
//! `/tmp/namechanger-<uid>-<pid>.sock` when the first is too long for a socket address.
//! Each line is one JSON request, answered by one JSON line, `{"ok":true,...}` or
//! `{"ok":false,"error":"..."}`. A line that is not a known request closes the connection.
//!
//! - `{"request":"windows"}`: `windows` with each window's `id`, `title` and `kind`.
//! - `{"request":"dispatch","window":ID,"command":"file_list::SelectNext"}`: runs the action in
//!   that window, refused when nothing in the window handles it now.
//! - `{"request":"type","window":ID,"text":"..."}`: presses each character in that window, as
//!   typing into its focused input would. `\n` presses Enter, `\t` Tab.
//! - `{"request":"keys","window":ID,"keys":["alt-up","cmd-k","shift-right"]}`: presses each
//!   keystroke, with modifiers, as the keyboard would.
//! - `{"request":"mouse","window":ID,"kind":"down","x":120,"y":200,"clicks":1}`: one mouse
//!   event at a point in the window (`down`, `move` with the left button held, `up`, `hover`
//!   with no button). Send a drag as separate requests with a short pause between them, so a
//!   frame draws in between.
//! - `{"request":"state","window":ID}`: the main window's rule list as preset TOML (`rules`),
//!   the new name of every shown row (`names`) and its path (`paths`), the selected row's
//!   index (`selected`), the rule errors (`errors`), the rule rows in display order with their
//!   depth (`rows`), the filter chips (`filters`), the presets popover's rows when it is open
//!   (`presets`), the Apply bar's activity (`activity`), the open sheet (`sheet`) and the
//!   next undo and redo step (`can_undo`, `can_redo`).
//! - `{"request":"resize","window":ID,"width":1440,"height":900}`: sets the window's content
//!   size in points.
//! - `{"request":"screenshot","window":ID,"path":"/abs/shot.png"}`: saves a PNG of that window
//!   alone. macOS uses `screencapture -l`, X11 uses ImageMagick's `import -window`; Wayland has
//!   no way to capture one window from outside and answers with an error.

use std::any::TypeId;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use gpui::{AnyView, AnyWindowHandle, App, AppContext, Keystroke, Window};
use gpui_component::Root;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde::Deserialize;
use serde_json::{Value, json};

/// How often the main thread picks up requests.
const POLL: Duration = Duration::from_millis(15);

#[derive(Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
enum Request {
    Windows,
    Dispatch {
        window: u64,
        command: String,
    },
    Type {
        window: u64,
        text: String,
    },
    Keys {
        window: u64,
        keys: Vec<String>,
    },
    Mouse {
        window: u64,
        kind: MouseKind,
        x: f32,
        y: f32,
        #[serde(default = "one")]
        clicks: usize,
    },
    State {
        window: u64,
    },
    Resize {
        window: u64,
        width: f32,
        height: f32,
    },
    Screenshot {
        window: u64,
        path: PathBuf,
    },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MouseKind {
    Down,
    Move,
    Up,
    /// A move with no button held, which shows hover states and tooltips.
    Hover,
}

fn one() -> usize {
    1
}

type Reply = Result<Value, String>;

/// A request on its way to the main thread, with where its reply goes.
struct Job {
    request: Request,
    reply: Sender<Reply>,
}

/// Whether the environment asks for the control channel.
pub fn enabled() -> bool {
    std::env::var_os("NAMECHANGER_CONTROL").is_some_and(|value| value == "1")
}

/// Listens on the socket until the app quits. Prints the socket path, or why it could not open.
pub fn listen(cx: &mut App) {
    // SAFETY: getuid has no preconditions and cannot fail.
    let uid = unsafe { libc::getuid() };
    let path = socket_path(&std::env::temp_dir(), uid, std::process::id());
    let listener = match bind(&path) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("control channel {}: {error}", path.display());
            return;
        }
    };
    eprintln!("control channel on {}", path.display());
    cx.on_app_quit(move |_| {
        let _ = std::fs::remove_file(&path);
        async {}
    })
    .detach();

    let (jobs, inbox) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let jobs = jobs.clone();
            std::thread::spawn(move || serve(stream, jobs));
        }
    });
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(POLL).await;
            cx.update(|cx| drain(&inbox, cx));
        }
    })
    .detach();
}

/// The longest socket path macOS takes is 103 bytes, plus the terminating NUL.
const SUN_PATH: usize = 104;

/// `<temp>/namechanger-<pid>.sock`, or `/tmp/namechanger-<uid>-<pid>.sock` when that does not
/// fit in a socket address.
fn socket_path(temp: &Path, uid: u32, pid: u32) -> PathBuf {
    let path = temp.join(format!("namechanger-{pid}.sock"));
    if path.as_os_str().len() < SUN_PATH {
        path
    } else {
        PathBuf::from(format!("/tmp/namechanger-{uid}-{pid}.sock"))
    }
}

fn bind(path: &Path) -> std::io::Result<UnixListener> {
    // A file left by an earlier run with the same pid is stale.
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Answers one connection line by line, until it closes or sends a line that is no request.
fn serve(stream: UnixStream, jobs: Sender<Job>) {
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    for line in BufReader::new(stream).lines() {
        let Ok(request) = line
            .map_err(drop)
            .and_then(|line| serde_json::from_str::<Request>(&line).map_err(drop))
        else {
            return;
        };
        let (reply, answer) = mpsc::channel();
        if jobs.send(Job { request, reply }).is_err() {
            return;
        }
        let Ok(reply) = answer.recv() else {
            return;
        };
        let reply = match reply {
            Ok(Value::Object(fields)) => {
                let mut reply = serde_json::Map::from_iter([("ok".into(), true.into())]);
                reply.extend(fields);
                Value::Object(reply)
            }
            Ok(_) => json!({ "ok": true }),
            Err(error) => json!({ "ok": false, "error": error }),
        };
        if writeln!(out, "{reply}").is_err() {
            return;
        }
    }
}

fn drain(inbox: &Receiver<Job>, cx: &mut App) {
    while let Ok(job) = inbox.try_recv() {
        handle(job, cx);
    }
}

fn handle(Job { request, reply }: Job, cx: &mut App) {
    let answer = match request {
        Request::Windows => Ok(windows(cx)),
        Request::Dispatch { window, command } => dispatch(window, &command, cx),
        Request::Type { window, text } => {
            in_window(window, cx, |window, cx| type_text(&text, window, cx))
        }
        Request::Keys { window, keys } => {
            press_keys(window, keys, reply, cx);
            return;
        }
        Request::Mouse {
            window,
            kind,
            x,
            y,
            clicks,
        } => {
            // Listeners for a drag in progress are registered when a frame paints, and an
            // inactive window paints rarely, so the window draws before each event.
            let target = in_window(window, cx, |window, _| native::Target::of(window));
            cx.spawn(async move |cx| {
                if let Ok(Ok(target)) = &target {
                    target.draw_now();
                }
                let position = gpui::point(gpui::px(x), gpui::px(y));
                let done = cx.update(|cx| {
                    in_window(window, cx, |window, cx| {
                        mouse(kind, position, clicks, window, cx)
                    })
                });
                let _ = reply.send(done);
            })
            .detach();
            return;
        }
        Request::State { window } => in_window(window, cx, |window, cx| {
            let root = window.root::<Root>().flatten();
            root.and_then(|root| {
                root.read(cx)
                    .view()
                    .clone()
                    .downcast::<crate::workspace::Workspace>()
                    .ok()
            })
            .map(|workspace| workspace.read(cx).control_state(cx))
            .ok_or_else(|| "not a main window".to_owned())
        })
        .and_then(|r| r),
        Request::Resize {
            window,
            width,
            height,
        } => in_window(window, cx, |window, _| {
            window.resize(gpui::size(gpui::px(width), gpui::px(height)));
            Value::Null
        }),
        Request::Screenshot { window, path } => {
            match in_window(window, cx, |window, _| native::Target::of(window)) {
                Ok(Ok(target)) => {
                    cx.spawn(async move |cx| {
                        target.draw_now();
                        let id = target.id();
                        // The capture tool takes a moment, so it runs off the main thread,
                        // after the frame is on screen.
                        let captured = cx.background_spawn(async move {
                            std::thread::sleep(Duration::from_millis(100));
                            native::capture(id, &path)
                        });
                        let _ = reply.send(captured.await);
                    })
                    .detach();
                    return;
                }
                Ok(Err(error)) | Err(error) => Err(error),
            }
        }
    };
    let _ = reply.send(answer);
}

fn windows(cx: &mut App) -> Value {
    let windows: Vec<Value> = cx
        .windows()
        .into_iter()
        .filter_map(|handle| {
            handle
                .update(cx, |root, window, cx| {
                    json!({
                        "id": handle.window_id().as_u64(),
                        "title": window.window_title(),
                        "kind": kind(root, cx),
                    })
                })
                .ok()
        })
        .collect();
    json!({ "windows": windows })
}

fn dispatch(window: u64, command: &str, cx: &mut App) -> Reply {
    let action = cx
        .build_action(command, None)
        .map_err(|_| format!("no command {command}"))?;
    in_window(window, cx, |window, cx| {
        let available = window
            .available_actions(cx)
            .iter()
            .any(|other| other.partial_eq(action.as_ref()));
        if !available {
            return Err(format!("{command} is not available in this window now"));
        }
        window.dispatch_action(action, cx);
        Ok(Value::Null)
    })?
}

/// Presses each character, Enter for a newline and Tab for a tab.
fn type_text(text: &str, window: &mut Window, cx: &mut App) -> Value {
    for character in text.chars() {
        let keystroke = match character {
            '\n' => named_key("enter"),
            '\t' => named_key("tab"),
            _ => Keystroke {
                modifiers: Default::default(),
                key: character.to_string(),
                key_char: Some(character.to_string()),
            },
        };
        window.dispatch_keystroke(keystroke, cx);
    }
    Value::Null
}

/// Presses keystrokes such as `alt-up` or `cmd-shift-z`, each down and then up a frame later,
/// as a keyboard would: buttons and switches act on the key going up. Replies when done.
fn press_keys(window: u64, keys: Vec<String>, reply: Sender<Reply>, cx: &mut App) {
    let os = if cfg!(target_os = "macos") {
        gpui::OperatingSystem::Mac
    } else {
        gpui::OperatingSystem::Linux
    };
    let parsed: Result<Vec<Keystroke>, String> = keys
        .iter()
        .map(|key| Keystroke::parse_with_os(key, os).map_err(|error| format!("{key}: {error}")))
        .collect();
    let keystrokes = match parsed {
        Ok(keystrokes) => keystrokes,
        Err(error) => {
            let _ = reply.send(Err(error));
            return;
        }
    };
    cx.spawn(async move |cx| {
        let frame = Duration::from_millis(20);
        for keystroke in keystrokes {
            let up = keystroke.clone();
            let pressed = cx.update(|cx| {
                in_window(window, cx, |window, cx| {
                    window.dispatch_keystroke(keystroke, cx);
                })
            });
            if let Err(error) = pressed {
                let _ = reply.send(Err(error));
                return;
            }
            cx.background_executor().timer(frame).await;
            let _ = cx.update(|cx| {
                in_window(window, cx, |window, cx| {
                    window.dispatch_event(
                        gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke: up }),
                        cx,
                    );
                })
            });
            cx.background_executor().timer(frame).await;
        }
        let _ = reply.send(Ok(Value::Null));
    })
    .detach();
}

/// Sends one mouse event at `position`, with the left button.
fn mouse(
    kind: MouseKind,
    position: gpui::Point<gpui::Pixels>,
    clicks: usize,
    window: &mut Window,
    cx: &mut App,
) -> Value {
    let button = gpui::MouseButton::Left;
    let modifiers = gpui::Modifiers::default();
    let event = match kind {
        MouseKind::Down => gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
            button,
            position,
            modifiers,
            click_count: clicks,
            first_mouse: false,
        }),
        MouseKind::Move => gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
            position,
            pressed_button: Some(button),
            modifiers,
        }),
        MouseKind::Up => gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
            button,
            position,
            modifiers,
            click_count: clicks,
        }),
        MouseKind::Hover => gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers,
        }),
    };
    window.dispatch_event(event, cx);
    Value::Null
}

fn named_key(key: &str) -> Keystroke {
    Keystroke {
        modifiers: Default::default(),
        key: key.into(),
        key_char: None,
    }
}

/// Runs `f` in the window with this id, or says that there is none.
fn in_window<R>(
    id: u64,
    cx: &mut App,
    f: impl FnOnce(&mut Window, &mut App) -> R,
) -> Result<R, String> {
    let handle: AnyWindowHandle = cx
        .windows()
        .into_iter()
        .find(|handle| handle.window_id().as_u64() == id)
        .ok_or_else(|| format!("no window {id}"))?;
    handle
        .update(cx, |_, window, cx| f(window, cx))
        .map_err(|error| error.to_string())
}

/// What a window shows, from the type of its root view.
fn kind(root: AnyView, cx: &App) -> &'static str {
    let view = match root.clone().downcast::<Root>() {
        Ok(root) => root.read(cx).view().entity_type(),
        Err(_) => root.entity_type(),
    };
    if view == TypeId::of::<crate::workspace::Workspace>() {
        "main"
    } else {
        "other"
    }
}

fn raw_handle(window: &Window) -> Result<RawWindowHandle, String> {
    HasWindowHandle::window_handle(window)
        .map(|handle| handle.as_raw())
        .map_err(|error| format!("no native window: {error}"))
}

/// Runs a capture tool and checks it wrote the file.
fn run_capture(mut command: Command, path: &Path) -> Reply {
    let program = command.get_program().to_string_lossy().into_owned();
    let status = command
        .status()
        .map_err(|error| format!("{program}: {error}"))?;
    if status.success() && path.exists() {
        Ok(json!({ "path": path }))
    } else {
        Err(format!("{program} failed ({status})"))
    }
}

#[cfg(target_os = "macos")]
mod native {
    use std::path::Path;
    use std::process::Command;

    use gpui::Window;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use raw_window_handle::RawWindowHandle;

    use super::{Reply, raw_handle, run_capture};

    /// The window's CoreGraphics number, which `screencapture -l` takes, and its view.
    pub struct Target {
        number: isize,
        view: Retained<AnyObject>,
    }

    impl Target {
        pub fn of(window: &Window) -> Result<Self, String> {
            let RawWindowHandle::AppKit(handle) = raw_handle(window)? else {
                return Err("not an AppKit window".into());
            };
            let view: *mut AnyObject = handle.ns_view.as_ptr().cast();
            // SAFETY: the view is gpui's live NSView, on the main thread; NSView.window and
            // NSWindow.windowNumber are plain getters.
            unsafe {
                let native: *mut AnyObject = msg_send![view, window];
                if native.is_null() {
                    return Err("the view has no window".into());
                }
                let view = Retained::retain(view).ok_or("the view is gone")?;
                Ok(Self {
                    number: msg_send![native, windowNumber],
                    view,
                })
            }
        }

        /// A window behind others draws no frames, so it draws one now, as AppKit asks for it.
        pub fn draw_now(&self) {
            // SAFETY: called from a main-thread task; the view is retained.
            unsafe {
                let layer: *mut AnyObject = msg_send![&*self.view, layer];
                if !layer.is_null() {
                    let _: () = msg_send![layer, setNeedsDisplay];
                    let _: () = msg_send![layer, displayIfNeeded];
                }
            }
        }

        pub fn id(&self) -> isize {
            self.number
        }
    }

    /// Saves the window with this number as a PNG, without its shadow.
    pub fn capture(number: isize, path: &Path) -> Reply {
        let mut command = Command::new("screencapture");
        command
            .args(["-x", "-o", "-t", "png", "-l", &number.to_string()])
            .arg(path);
        run_capture(command, path)
    }
}

#[cfg(target_os = "linux")]
mod native {
    use std::path::Path;
    use std::process::Command;

    use gpui::Window;
    use raw_window_handle::RawWindowHandle;

    use super::{Reply, raw_handle, run_capture};

    /// The X11 window id, which `import -window` takes.
    pub struct Target {
        xid: u64,
    }

    impl Target {
        pub fn of(window: &Window) -> Result<Self, String> {
            match raw_handle(window)? {
                RawWindowHandle::Xcb(handle) => Ok(Self {
                    xid: u64::from(handle.window.get()),
                }),
                RawWindowHandle::Xlib(handle) => Ok(Self {
                    xid: handle.window as u64,
                }),
                RawWindowHandle::Wayland(_) => Err(
                    "Wayland cannot capture one window from outside; run under X11 or use the compositor's tool".into(),
                ),
                _ => Err("not an X11 window".into()),
            }
        }

        /// X11 draws on its own schedule; nothing to force.
        pub fn draw_now(&self) {}

        pub fn id(&self) -> u64 {
            self.xid
        }
    }

    /// Saves the X11 window with this id as a PNG.
    pub fn capture(xid: u64, path: &Path) -> Reply {
        let mut command = Command::new("import");
        command.args(["-window", &format!("0x{xid:x}")]).arg(path);
        run_capture(command, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_temp_dir_falls_back_to_tmp() {
        let short = socket_path(Path::new("/var/folders/ab/T"), 501, 42);
        assert_eq!(short, Path::new("/var/folders/ab/T/namechanger-42.sock"));
        let long = Path::new("/").join("x".repeat(90));
        assert_eq!(
            socket_path(&long, 501, 42),
            Path::new("/tmp/namechanger-501-42.sock")
        );
    }
}
