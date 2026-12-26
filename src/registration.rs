//! Registering Luxview with Windows as a PDF reader, for the current user only
//! (no administrator rights needed).
//!
//! This makes Luxview appear in "Open with" and in Settings > Default apps.
//! Windows does not let a program make itself the default: the user still
//! picks it once in Settings, which [`open_default_apps_settings`] opens.

use std::path::Path;

/// The name of the file type Luxview opens.
pub const PROG_ID: &str = "Luxview.PDF";
pub const APP_NAME: &str = "Luxview";
const APP_DESCRIPTION: &str = "Fast PDF reader with a presenter mode";
/// Where the "capabilities" that Settings > Default apps reads are kept.
const CAPABILITIES_KEY: &str = r"Software\Luxview\Capabilities";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(String),
    /// A value with no data: its presence is the message.
    Empty,
}

/// One registry value under `HKEY_CURRENT_USER`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    /// `None` is the key's default value.
    pub name: Option<String>,
    pub value: Value,
}

fn text(key: &str, name: Option<&str>, value: impl Into<String>) -> Entry {
    Entry {
        key: key.to_owned(),
        name: name.map(str::to_owned),
        value: Value::Text(value.into()),
    }
}

/// The command Windows runs to open a PDF: the program, then the file.
pub fn open_command(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

/// Everything that must be written to register `exe`.
pub fn entries(exe: &Path) -> Vec<Entry> {
    let file_name = exe
        .file_name()
        .map_or_else(|| "luxview.exe".to_owned(), |n| n.to_string_lossy().into_owned());
    let command = open_command(exe);
    let prog = format!(r"Software\Classes\{PROG_ID}");
    let app = format!(r"Software\Classes\Applications\{file_name}");

    vec![
        // The file type.
        text(&prog, None, "PDF document"),
        text(&format!(r"{prog}\DefaultIcon"), None, format!("\"{}\",0", exe.display())),
        text(&format!(r"{prog}\shell\open\command"), None, command.clone()),
        // The program, for "Open with".
        text(&format!(r"{app}\shell\open\command"), None, command),
        text(&app, Some("FriendlyAppName"), APP_NAME),
        text(&format!(r"{app}\SupportedTypes"), Some(".pdf"), ""),
        Entry {
            key: r"Software\Classes\.pdf\OpenWithProgids".to_owned(),
            name: Some(PROG_ID.to_owned()),
            value: Value::Empty,
        },
        // What Settings > Default apps lists.
        text(CAPABILITIES_KEY, Some("ApplicationName"), APP_NAME),
        text(CAPABILITIES_KEY, Some("ApplicationDescription"), APP_DESCRIPTION),
        text(&format!(r"{CAPABILITIES_KEY}\FileAssociations"), Some(".pdf"), PROG_ID),
        text(r"Software\RegisteredApplications", Some(APP_NAME), CAPABILITIES_KEY),
    ]
}

/// What to delete to unregister `exe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removal {
    /// A key with everything below it.
    Tree(String),
    /// One value in a key that other programs share.
    Value { key: String, name: String },
}

pub fn removals(exe: &Path) -> Vec<Removal> {
    let file_name = exe
        .file_name()
        .map_or_else(|| "luxview.exe".to_owned(), |n| n.to_string_lossy().into_owned());
    vec![
        Removal::Tree(format!(r"Software\Classes\{PROG_ID}")),
        Removal::Tree(format!(r"Software\Classes\Applications\{file_name}")),
        Removal::Tree(r"Software\Luxview".to_owned()),
        Removal::Value {
            key: r"Software\Classes\.pdf\OpenWithProgids".to_owned(),
            name: PROG_ID.to_owned(),
        },
        Removal::Value {
            key: r"Software\RegisteredApplications".to_owned(),
            name: APP_NAME.to_owned(),
        },
    ]
}

#[cfg(windows)]
mod windows {
    use super::{Entry, Removal, Value};
    use std::io;

    type Hkey = isize;

    /// `HKEY_CURRENT_USER`, which Windows defines as a sign-extended 32-bit value.
    const HKEY_CURRENT_USER: Hkey = 0x8000_0001u32 as i32 as isize;
    const KEY_WRITE: u32 = 0x0002_0006;
    const REG_NONE: u32 = 0;
    const REG_SZ: u32 = 1;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const ERROR_PATH_NOT_FOUND: i32 = 3;
    const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegCreateKeyExW(
            key: Hkey,
            sub_key: *const u16,
            reserved: u32,
            class: *const u16,
            options: u32,
            access: u32,
            security: *const core::ffi::c_void,
            result: *mut Hkey,
            disposition: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            key: Hkey,
            name: *const u16,
            reserved: u32,
            kind: u32,
            data: *const u8,
            size: u32,
        ) -> i32;
        fn RegCloseKey(key: Hkey) -> i32;
        fn RegDeleteTreeW(key: Hkey, sub_key: *const u16) -> i32;
        fn RegDeleteKeyValueW(key: Hkey, sub_key: *const u16, name: *const u16) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, item1: *const core::ffi::c_void, item2: *const core::ffi::c_void);
    }

    /// A string as UTF-16 with a terminating zero.
    pub(super) fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn check(status: i32, what: &str) -> io::Result<()> {
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::other(format!("{what} failed (error {status})")))
        }
    }

    pub(super) fn write(entries: &[Entry]) -> io::Result<()> {
        for entry in entries {
            let key_name = wide(&entry.key);
            let mut key: Hkey = 0;
            // SAFETY: all pointers refer to live, NUL-terminated buffers or locals.
            let status = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    key_name.as_ptr(),
                    0,
                    core::ptr::null(),
                    0,
                    KEY_WRITE,
                    core::ptr::null(),
                    &mut key,
                    core::ptr::null_mut(),
                )
            };
            check(status, &format!("creating {}", entry.key))?;

            let name = entry.name.as_deref().map(wide);
            let name_ptr = name.as_ref().map_or(core::ptr::null(), |n| n.as_ptr());
            let (kind, bytes): (u32, Vec<u8>) = match &entry.value {
                Value::Empty => (REG_NONE, Vec::new()),
                Value::Text(text) => (
                    REG_SZ,
                    wide(text).iter().flat_map(|unit| unit.to_le_bytes()).collect(),
                ),
            };
            // SAFETY: `key` was just opened; the buffers outlive the call.
            let status = unsafe {
                RegSetValueExW(key, name_ptr, 0, kind, bytes.as_ptr(), bytes.len() as u32)
            };
            // SAFETY: `key` is open and closed exactly once.
            unsafe { RegCloseKey(key) };
            check(status, &format!("writing a value in {}", entry.key))?;
        }
        Ok(())
    }

    pub(super) fn remove(removals: &[Removal]) -> io::Result<()> {
        for removal in removals {
            let status = match removal {
                Removal::Tree(key) => {
                    let key = wide(key);
                    // SAFETY: the buffer is NUL-terminated and outlives the call.
                    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) }
                }
                Removal::Value { key, name } => {
                    let (key, name) = (wide(key), wide(name));
                    // SAFETY: both buffers are NUL-terminated and outlive the call.
                    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) }
                }
            };
            // Something that is already gone counts as removed.
            if status != ERROR_FILE_NOT_FOUND && status != ERROR_PATH_NOT_FOUND {
                check(status, "removing registry entries")?;
            }
        }
        Ok(())
    }

    /// Tells Explorer that file associations changed, so that it refreshes them.
    pub(super) fn notify_shell() {
        // SAFETY: this notification takes no pointers for this event.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, 0, core::ptr::null(), core::ptr::null()) };
    }

    #[cfg(test)]
    pub(super) mod test_support {
        use super::*;

        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn RegGetValueW(
                key: Hkey,
                sub_key: *const u16,
                name: *const u16,
                flags: u32,
                kind: *mut u32,
                data: *mut core::ffi::c_void,
                size: *mut u32,
            ) -> i32;
        }

        const RRF_RT_REG_SZ: u32 = 0x2;

        /// Reads a text value back from `HKEY_CURRENT_USER`.
        pub fn read_text(key: &str, name: Option<&str>) -> Option<String> {
            let (key, name) = (wide(key), name.map(wide));
            let name_ptr = name.as_ref().map_or(core::ptr::null(), |n| n.as_ptr());
            let mut size = 0u32;
            // SAFETY: first call only asks for the size.
            let status = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name_ptr,
                    RRF_RT_REG_SZ,
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    &mut size,
                )
            };
            if status != ERROR_SUCCESS {
                return None;
            }
            let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
            // SAFETY: `buffer` holds at least `size` bytes.
            let status = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name_ptr,
                    RRF_RT_REG_SZ,
                    core::ptr::null_mut(),
                    buffer.as_mut_ptr().cast(),
                    &mut size,
                )
            };
            (status == ERROR_SUCCESS).then(|| {
                let end = buffer.iter().position(|&u| u == 0).unwrap_or(buffer.len());
                String::from_utf16_lossy(&buffer[..end])
            })
        }
    }
}

/// Registers `exe` for the current user.
#[cfg(windows)]
pub fn register(exe: &Path) -> std::io::Result<()> {
    windows::write(&entries(exe))?;
    windows::notify_shell();
    Ok(())
}

/// Removes everything [`register`] wrote.
#[cfg(windows)]
pub fn unregister(exe: &Path) -> std::io::Result<()> {
    windows::remove(&removals(exe))?;
    windows::notify_shell();
    Ok(())
}

#[cfg(not(windows))]
pub fn register(_exe: &Path) -> std::io::Result<()> {
    Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
}

#[cfg(not(windows))]
pub fn unregister(_exe: &Path) -> std::io::Result<()> {
    Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
}

/// Opens Windows' Default apps page, where the user picks Luxview for PDFs.
pub fn open_default_apps_settings() -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:defaultapps"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
    }
    #[cfg(not(windows))]
    {
        Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn exe() -> PathBuf {
        PathBuf::from(r"C:\Users\Test User\AppData\Local\Programs\Luxview\Luxview.exe")
    }

    fn find<'a>(entries: &'a [Entry], key: &str, name: Option<&str>) -> Option<&'a Entry> {
        entries
            .iter()
            .find(|e| e.key == key && e.name.as_deref() == name)
    }

    #[test]
    fn the_open_command_quotes_the_program_and_the_file() {
        // Paths with spaces must stay in one piece, for the program and the PDF.
        assert_eq!(
            open_command(&exe()),
            r#""C:\Users\Test User\AppData\Local\Programs\Luxview\Luxview.exe" "%1""#
        );
    }

    #[test]
    fn the_file_type_opens_with_the_program_and_has_its_icon() {
        let all = entries(&exe());
        let command = find(&all, r"Software\Classes\Luxview.PDF\shell\open\command", None).unwrap();
        assert_eq!(command.value, Value::Text(open_command(&exe())));
        let icon = find(&all, r"Software\Classes\Luxview.PDF\DefaultIcon", None).unwrap();
        assert_eq!(
            icon.value,
            Value::Text(r#""C:\Users\Test User\AppData\Local\Programs\Luxview\Luxview.exe",0"#.to_owned())
        );
    }

    #[test]
    fn the_program_is_listed_under_open_with_for_pdf() {
        let all = entries(&exe());
        let with = find(&all, r"Software\Classes\.pdf\OpenWithProgids", Some("Luxview.PDF")).unwrap();
        assert_eq!(with.value, Value::Empty);
        let app = find(&all, r"Software\Classes\Applications\Luxview.exe\SupportedTypes", Some(".pdf"));
        assert!(app.is_some());
    }

    #[test]
    fn the_program_key_uses_the_real_file_name() {
        let debug_build = PathBuf::from(r"E:\Lite PDF\target\debug\luxview.exe");
        let all = entries(&debug_build);
        assert!(all
            .iter()
            .any(|e| e.key == r"Software\Classes\Applications\luxview.exe\shell\open\command"));
    }

    #[test]
    fn settings_default_apps_can_find_the_capabilities() {
        let all = entries(&exe());
        let registered = find(&all, r"Software\RegisteredApplications", Some("Luxview")).unwrap();
        assert_eq!(registered.value, Value::Text(r"Software\Luxview\Capabilities".to_owned()));
        let capability_key = r"Software\Luxview\Capabilities";
        assert_eq!(
            find(&all, capability_key, Some("ApplicationName")).unwrap().value,
            Value::Text("Luxview".to_owned())
        );
        let assoc = find(&all, r"Software\Luxview\Capabilities\FileAssociations", Some(".pdf")).unwrap();
        assert_eq!(assoc.value, Value::Text("Luxview.PDF".to_owned()));
    }

    #[test]
    fn only_the_current_users_part_of_the_registry_is_touched() {
        for entry in entries(&exe()) {
            assert!(entry.key.starts_with(r"Software\"), "{}", entry.key);
        }
    }

    #[test]
    fn every_value_written_is_covered_by_something_removed() {
        let removals = removals(&exe());
        for entry in entries(&exe()) {
            let in_a_removed_tree = removals.iter().any(|r| match r {
                Removal::Tree(tree) => {
                    entry.key == *tree || entry.key.starts_with(&format!("{tree}\\"))
                }
                Removal::Value { .. } => false,
            });
            let removed_by_name = removals.iter().any(|r| match r {
                Removal::Value { key, name } => {
                    entry.key == *key && entry.name.as_deref() == Some(name.as_str())
                }
                Removal::Tree(_) => false,
            });
            assert!(
                in_a_removed_tree || removed_by_name,
                "{} / {:?} would be left behind",
                entry.key,
                entry.name
            );
        }
    }

    #[test]
    fn removing_never_deletes_a_key_that_other_programs_use() {
        for removal in removals(&exe()) {
            if let Removal::Tree(key) = removal {
                for shared in [r"Software\Classes\.pdf", r"Software\RegisteredApplications", r"Software\Classes"] {
                    assert_ne!(key, shared, "removing {key} would take other programs' data");
                }
            }
        }
    }

    #[cfg(windows)]
    mod windows_registry {
        use super::super::windows::{self, test_support};
        use super::super::{Entry, Removal, Value};

        /// A throwaway key, so the test never touches the real file associations.
        /// Writes the entries. Returns false (skipping the test) when the environment
        /// forbids registry writes, as a sandboxed process does (error 5).
        fn write_or_skip(entries: &[Entry]) -> bool {
            match windows::write(entries) {
                Ok(()) => true,
                Err(error) if error.to_string().contains("(error 5)") => {
                    eprintln!("skipped: registry is read-only here: {error}");
                    false
                }
                Err(error) => panic!("registry writes: {error}"),
            }
        }

        fn scratch() -> String {
            format!(r"Software\LuxviewTest-{}", std::process::id())
        }

        #[test]
        fn writes_values_reads_them_back_and_removes_them() {
            let root = scratch();
            let entries = vec![
                Entry {
                    key: format!(r"{root}\Child"),
                    name: None,
                    value: Value::Text(r#""C:\Path With Spaces\App.exe" "%1""#.to_owned()),
                },
                Entry {
                    key: format!(r"{root}\Child"),
                    name: Some("Named".to_owned()),
                    value: Value::Text("caf\u{e9} \u{65e5}\u{672c}".to_owned()),
                },
                Entry {
                    key: format!(r"{root}\Marker"),
                    name: Some("Flag".to_owned()),
                    value: Value::Empty,
                },
            ];
            if !write_or_skip(&entries) {
                return;
            }

            assert_eq!(
                test_support::read_text(&format!(r"{root}\Child"), None).as_deref(),
                Some(r#""C:\Path With Spaces\App.exe" "%1""#)
            );
            assert_eq!(
                test_support::read_text(&format!(r"{root}\Child"), Some("Named")).as_deref(),
                Some("caf\u{e9} \u{65e5}\u{672c}")
            );

            windows::remove(&[Removal::Tree(root.clone())]).expect("registry removes");
            assert_eq!(test_support::read_text(&format!(r"{root}\Child"), None), None);
            // Removing what is already gone is not an error.
            windows::remove(&[Removal::Tree(root)]).expect("second removal is harmless");
        }

        #[test]
        fn a_single_value_can_be_removed_without_its_neighbours() {
            let root = format!(r"{}-values", scratch());
            let entry = |name: &str| Entry {
                key: root.clone(),
                name: Some(name.to_owned()),
                value: Value::Text(name.to_owned()),
            };
            if !write_or_skip(&[entry("keep"), entry("drop")]) {
                return;
            }
            windows::remove(&[Removal::Value {
                key: root.clone(),
                name: "drop".to_owned(),
            }])
            .unwrap();
            assert_eq!(test_support::read_text(&root, Some("drop")), None);
            assert_eq!(test_support::read_text(&root, Some("keep")).as_deref(), Some("keep"));
            windows::remove(&[Removal::Tree(root)]).unwrap();
        }
    }
}

