// Only internally generated official osu! URLs reach the system browser.
#[cfg(windows)]
fn open_browser(address: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let url: Vec<u16> = address.encode_utf16().chain(Some(0)).collect();
    let operation: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
    // SAFETY: both UTF-16 strings are NUL-terminated and alive throughout this
    // synchronous call. Optional window, parameter and directory pointers are null.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        Err("Could not open the osu! page in your browser".into())
    } else {
        Ok(())
    }
}
#[cfg(all(not(windows), feature = "desktop"))]
fn open_browser(address: &str) -> Result<(), String> {
    tauri_plugin_opener::open_url(address, None::<&str>)
        .map_err(|err| format!("Could not start the browser ({err}). Open {address} manually."))
}
#[cfg(all(not(windows), not(feature = "desktop")))]
fn open_browser(address: &str) -> Result<(), String> {
    Err(format!("Open {address} in your browser"))
}
pub fn open_registration() -> Result<(), String> {
    open_browser("https://osu.ppy.sh/home/account/edit#new-oauth-application")
}
pub fn score_url(id: &str, mode: u8, legacy: bool) -> Result<String, String> {
    if !id.bytes().all(|b| b.is_ascii_digit())
        || !id
            .parse::<u64>()
            .is_ok_and(|n| n > 0 && n < i64::MAX as u64)
    {
        return Err("This score has no valid online score ID".into());
    }
    let modes = ["osu", "taiko", "fruits", "mania"];
    let mode = modes
        .get(usize::from(mode))
        .ok_or("Unknown score ruleset")?;
    Ok(if legacy {
        format!("https://osu.ppy.sh/scores/{mode}/{id}")
    } else {
        format!("https://osu.ppy.sh/scores/{id}")
    })
}
pub fn open_score(id: &str, mode: u8, legacy: bool) -> Result<(), String> {
    open_browser(&score_url(id, mode, legacy)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_use_the_correct_osu_score_namespace() {
        let unified = score_url("123", 3, false).unwrap();
        let legacy = score_url("456", 2, true).unwrap();
        assert_eq!(unified, "https://osu.ppy.sh/scores/123");
        assert_eq!(legacy, "https://osu.ppy.sh/scores/fruits/456");
    }

    #[test]
    fn invalid_score_fields_cannot_become_browser_arguments() {
        for id in [
            "",
            "0",
            "-1",
            "1/../account",
            "1?user=2",
            "9223372036854775807",
        ] {
            assert!(score_url(id, 0, false).is_err(), "{id}");
        }
        assert!(score_url("42", 4, true).is_err());
    }
}
