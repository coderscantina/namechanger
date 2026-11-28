//! What the system says about the user: preferred languages and whether to reduce motion.

/// The user's preferred languages as BCP 47 or POSIX tags, most preferred first.
pub fn languages() -> Vec<String> {
    platform::languages()
}

/// Whether the user asked the system to reduce motion.
pub fn reduce_motion() -> bool {
    platform::reduce_motion()
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::{CStr, c_char};

    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject, Bool};

    pub fn languages() -> Vec<String> {
        let Some(locale) = AnyClass::get(c"NSLocale") else {
            return Vec::new();
        };
        // SAFETY: `+[NSLocale preferredLanguages]` returns an autoreleased NSArray of NSString,
        // read on the main thread before the run loop drains the pool.
        unsafe {
            let array: *mut AnyObject = msg_send![locale, preferredLanguages];
            if array.is_null() {
                return Vec::new();
            }
            let count: usize = msg_send![array, count];
            (0..count)
                .filter_map(|index| {
                    let string: *mut AnyObject = msg_send![array, objectAtIndex: index];
                    if string.is_null() {
                        return None;
                    }
                    let utf8: *const c_char = msg_send![string, UTF8String];
                    (!utf8.is_null()).then(|| CStr::from_ptr(utf8).to_string_lossy().into_owned())
                })
                .collect()
        }
    }

    pub fn reduce_motion() -> bool {
        let Some(workspace) = AnyClass::get(c"NSWorkspace") else {
            return false;
        };
        // SAFETY: plain getters on the shared workspace.
        unsafe {
            let shared: *mut AnyObject = msg_send![workspace, sharedWorkspace];
            if shared.is_null() {
                return false;
            }
            let reduce: Bool = msg_send![shared, accessibilityDisplayShouldReduceMotion];
            reduce.as_bool()
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    pub fn languages() -> Vec<String> {
        // `LANGUAGE` is a colon list; the others hold one locale.
        let mut tags = Vec::new();
        if let Ok(list) = std::env::var("LANGUAGE") {
            tags.extend(
                list.split(':')
                    .filter(|tag| !tag.is_empty())
                    .map(str::to_owned),
            );
        }
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(tag) = std::env::var(key)
                && !tag.is_empty()
            {
                tags.push(tag);
            }
        }
        tags
    }

    /// GNOME's switch for animations; other desktops have no common one.
    pub fn reduce_motion() -> bool {
        std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .output()
            .is_ok_and(|out| out.status.success() && out.stdout.starts_with(b"false"))
    }
}
