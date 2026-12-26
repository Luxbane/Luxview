//! The installer script registers the same things as `registration.rs`.

use luxview::registration::{Value, entries};
use std::path::Path;

const SCRIPT: &str = include_str!("../installer/luxview.iss");

#[test]
fn installer_registers_every_key_and_value_the_app_registers() {
    let exe = Path::new(r"C:\Luxview\Luxview.exe");
    for entry in entries(exe) {
        let subkey = format!("Subkey: \"{}\"", entry.key);
        assert!(SCRIPT.contains(&subkey), "installer lacks key {}", entry.key);

        let name = entry.name.as_deref().unwrap_or("");
        let line = SCRIPT
            .lines()
            .find(|l| {
                l.contains(&subkey) && l.contains(&format!("ValueName: \"{name}\""))
            })
            .unwrap_or_else(|| panic!("installer lacks value {name:?} in {}", entry.key));

        if let Value::Text(text) = &entry.value {
            // The installer writes {app}\Luxview.exe where the app writes its own path.
            let expected = text
                .replace(r"C:\Luxview", "{app}")
                .replace('"', "\"\"");
            assert!(
                line.contains(&format!("ValueData: \"{expected}\"")),
                "installer writes a different value for {name:?} in {}: {line}",
                entry.key
            );
        }
    }
}

#[test]
fn installer_runs_per_user_without_administrator_rights() {
    assert!(SCRIPT.contains("PrivilegesRequired=lowest"));
    assert!(!SCRIPT.contains("Root: HKLM"));
}
