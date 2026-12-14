//! Start-with-Windows, via the per-user Run key.
//!
//! Deliberately `reg.exe` rather than a new dependency: it is one value in one
//! key, the failure mode is a plain error string, and the user can see and delete
//! the same value in Task Manager's Startup tab. Per-user, so it never needs
//! elevation.

use std::process::Command;

#[cfg(windows)]
const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "NetFloat";

#[cfg(windows)]
fn reg(args: &[&str]) -> Result<(bool, String), String> {
    use std::os::windows::process::CommandExt;
    /// `CREATE_NO_WINDOW`: never flash a console at the user.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let output = Command::new("reg")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| error.to_string())?;
    Ok((
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).to_string()
            + &String::from_utf8_lossy(&output.stderr),
    ))
}

/// Whether the Run value exists.
#[cfg(windows)]
pub fn is_enabled() -> bool {
    match reg(&["query", KEY, "/v", VALUE]) {
        Ok((ok, _)) => ok,
        Err(_) => false,
    }
}

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    false
}

/// Register or remove the Run value for the current executable.
#[cfg(windows)]
pub fn set(enabled: bool) -> Result<(), String> {
    if !enabled {
        let (ok, text) = reg(&["delete", KEY, "/v", VALUE, "/f"])?;
        // Deleting a value that is not there is not a failure.
        return if ok || text.to_lowercase().contains("unable to find") {
            Ok(())
        } else {
            Err(text.trim().to_string())
        };
    }

    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let command = format!("\"{}\"", exe.display());
    let (ok, text) = reg(&["add", KEY, "/v", VALUE, "/t", "REG_SZ", "/d", &command, "/f"])?;
    if ok {
        Ok(())
    } else {
        Err(text.trim().to_string())
    }
}

#[cfg(not(windows))]
pub fn set(_enabled: bool) -> Result<(), String> {
    Err("autostart is Windows-only".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reporting_state_never_panics() {
        // Whatever the machine says, this only ever returns a bool.
        let _ = is_enabled();
    }

    #[cfg(windows)]
    #[test]
    fn registering_and_removing_round_trips() {
        let before = is_enabled();
        if before {
            // Leave a machine that already has the entry exactly as it was.
            assert!(set(true).is_ok());
            return;
        }

        set(true).expect("register");
        assert!(is_enabled(), "value should exist after registering");
        set(false).expect("remove");
        assert!(!is_enabled(), "value should be gone after removing");
    }
}
