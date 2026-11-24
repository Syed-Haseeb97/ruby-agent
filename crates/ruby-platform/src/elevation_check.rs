//! Process elevation (UIPI guard) and password field detection for text insertion.
//! Implements Win32 controls, styles, and UI Automation (IUIAutomation Element CurrentIsPassword).
//! Fails closed (refuses insertion) if the security check cannot be completed.

use tracing::{debug, warn};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::ProcessStatus::GetProcessImageFileNameW;
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongW, GetWindowThreadProcessId,
    SendMessageW, GUITHREADINFO, GWL_STYLE,
};

use crate::PlatformError;

const EM_GETPASSWORDCHAR: u32 = 0x00D2;
pub const ES_PASSWORD: i32 = 0x0020;

/// Check if a process token has elevated privileges.
unsafe fn is_token_elevated(token: HANDLE) -> bool {
    let mut elevation = TOKEN_ELEVATION::default();
    let mut return_length = 0u32;
    let res = GetTokenInformation(
        token,
        TokenElevation,
        Some(&mut elevation as *mut _ as *mut _),
        std::mem::size_of::<TOKEN_ELEVATION>() as u32,
        &mut return_length,
    );

    if res.is_ok() {
        elevation.TokenIsElevated != 0
    } else {
        false
    }
}

/// Check if current Ruby agent process is running elevated.
pub fn is_current_process_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_ok() {
            let elevated = is_token_elevated(token);
            let _ = CloseHandle(token);
            elevated
        } else {
            false
        }
    }
}

/// Check if target window's owning process is elevated.
/// Under Windows UIPI, an unelevated process cannot inject input into an elevated window.
pub fn is_target_window_elevated(hwnd: HWND) -> Result<bool, PlatformError> {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return Ok(false);
        }

        let process_handle = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h) => h,
            Err(_e) => {
                // If OpenProcess fails with ACCESS_DENIED, the target process is elevated or protected (SYSTEM/Admin).
                return Ok(true);
            }
        };

        let mut token = HANDLE::default();
        let is_elevated = if OpenProcessToken(process_handle, TOKEN_QUERY, &mut token).is_ok() {
            let elevated = is_token_elevated(token);
            let _ = CloseHandle(token);
            elevated
        } else {
            // Cannot query token -> protected/elevated
            true
        };

        let _ = CloseHandle(process_handle);
        Ok(is_elevated)
    }
}

/// Get process executable name for foreground window (for tone adaptation).
pub fn get_foreground_process_name() -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }

        let process_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let len = GetProcessImageFileNameW(process_handle, &mut buf);
        let _ = CloseHandle(process_handle);

        if len > 0 {
            let full_path = String::from_utf16_lossy(&buf[..len as usize]);
            let file_name = full_path.rsplit('\\').next().unwrap_or(&full_path);
            Some(file_name.to_lowercase())
        } else {
            None
        }
    }
}

/// Checks the focused element via Windows UI Automation (IUIAutomation Element CurrentIsPassword).
/// Covers Chromium/Edge web pages and Electron applications.
/// Strict rule: Fails closed (returns Err) if the element cannot be inspected or queried.
pub fn is_focused_element_password_uia() -> Result<bool, PlatformError> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let uia: IUIAutomation = match CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        {
            Ok(u) => u,
            Err(e) => {
                warn!("UI Automation CoCreateInstance failed: {:?}", e);
                return Err(PlatformError::SecurityCheckFailed(format!(
                    "UI Automation initialization error: {:?}",
                    e
                )));
            }
        };

        let focused = match uia.GetFocusedElement() {
            Ok(el) => el,
            Err(e) => {
                debug!("UI Automation GetFocusedElement returned: {:?}", e);
                // If there is no focused element or inaccessible, fail closed
                return Err(PlatformError::SecurityCheckFailed(format!(
                    "Cannot retrieve focused UI Automation element: {:?}",
                    e
                )));
            }
        };

        let is_pw = match focused.CurrentIsPassword() {
            Ok(b) => b.as_bool(),
            Err(e) => {
                warn!("UI Automation CurrentIsPassword failed: {:?}", e);
                return Err(PlatformError::SecurityCheckFailed(format!(
                    "Cannot query CurrentIsPassword: {:?}",
                    e
                )));
            }
        };

        Ok(is_pw)
    }
}

/// Pure decision function for password control detection based on Win32 style, password char, and window class name.
pub fn is_password_control(style: i32, pw_char: u32, class_name: &str) -> bool {
    if (style & ES_PASSWORD) != 0 {
        return true;
    }
    if pw_char != 0 {
        return true;
    }
    class_name.to_lowercase().contains("password")
}

/// Evaluates password guardrails given Win32 parameters and a UI Automation check closure.
/// Returns Ok(()) if safe, Err(PlatformError::PasswordFieldDetected) if a password field is detected,
/// or Err(PlatformError::SecurityCheckFailed(...)) if UIA fails (fail-closed).
pub fn evaluate_password_guards_with_uia<F>(
    style: i32,
    pw_char: u32,
    class_name: &str,
    uia_check: F,
) -> Result<(), PlatformError>
where
    F: FnOnce() -> Result<bool, PlatformError>,
{
    if is_password_control(style, pw_char, class_name) {
        return Err(PlatformError::PasswordFieldDetected);
    }

    match uia_check() {
        Ok(true) => Err(PlatformError::PasswordFieldDetected),
        Ok(false) => Ok(()),
        Err(e) => Err(e),
    }
}

/// Inspect foreground window and focused control using Win32 and UI Automation.
/// Returns Ok(()) if safe, or Err(PlatformError) if a password field is detected
/// or if security checks fail closed.
pub fn check_password_guardrails() -> Result<(), PlatformError> {
    unsafe {
        let hwnd_foreground = GetForegroundWindow();
        if hwnd_foreground.0.is_null() {
            return Err(PlatformError::SecurityCheckFailed(
                "No foreground window active".to_string(),
            ));
        }

        let thread_id = GetWindowThreadProcessId(hwnd_foreground, None);
        let mut gui_info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };

        let focused_hwnd = if GetGUIThreadInfo(thread_id, &mut gui_info).is_ok()
            && !gui_info.hwndFocus.0.is_null()
        {
            gui_info.hwndFocus
        } else {
            hwnd_foreground
        };

        // 1. Read Win32 style, password char, and class name
        let style = GetWindowLongW(focused_hwnd, GWL_STYLE);
        let pw_char = SendMessageW(focused_hwnd, EM_GETPASSWORDCHAR, WPARAM(0), LPARAM(0));
        let mut class_buf = [0u16; 128];
        let class_len = GetClassNameW(focused_hwnd, &mut class_buf);
        let class_name = if class_len > 0 {
            String::from_utf16_lossy(&class_buf[..class_len as usize])
        } else {
            String::new()
        };

        // 2. Evaluate Win32 guardrails and UI Automation (fail-closed)
        evaluate_password_guards_with_uia(
            style,
            pw_char.0 as u32,
            &class_name,
            is_focused_element_password_uia,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_password_field_guard() {
        // 1. Real Win32 cases for pure decision function is_password_control:
        // (a) ES_PASSWORD style flag set
        assert!(
            is_password_control(ES_PASSWORD, 0, "Edit"),
            "ES_PASSWORD alone must be detected as password control"
        );
        assert!(
            is_password_control(0x14000000 | ES_PASSWORD, 0, "Edit"),
            "Window style with ES_PASSWORD must be detected"
        );

        // (b) Non-zero password character (e.g. EM_GETPASSWORDCHAR returned asterisk '*' or bullet)
        assert!(
            is_password_control(0x14000000, 0x002A, "Edit"),
            "Non-zero password char '*' (0x2A) must be detected as password control"
        );
        assert!(
            is_password_control(0x14000000, 0x2022, "Edit"),
            "Non-zero password char bullet (0x2022) must be detected as password control"
        );

        // (c) Password class name heuristics
        assert!(
            is_password_control(0x14000000, 0, "PasswordBox"),
            "PasswordBox class name must be detected"
        );
        assert!(
            is_password_control(0x14000000, 0, "Windows.UI.Xaml.Controls.PasswordBox"),
            "XAML PasswordBox must be detected"
        );
        assert!(
            is_password_control(0x14000000, 0, "MyCustomPasswordInput"),
            "Custom class name containing password must be detected"
        );

        // (d) Safe standard controls
        assert!(
            !is_password_control(0x14000000, 0, "Edit"),
            "Standard Edit control without password style/char must be safe"
        );
        assert!(
            !is_password_control(0x14000000, 0, "TextBox"),
            "TextBox control must be safe"
        );
        assert!(
            !is_password_control(0x14000000, 0, "RichEdit20W"),
            "RichEdit control must be safe"
        );
        assert!(
            !is_password_control(0x14000000, 0, "Chrome_RenderWidgetHostHWND"),
            "Chrome render host must be safe at Win32 level (deferred to UIA)"
        );

        // 2. Real scenarios with UI Automation mock via evaluate_password_guards_with_uia:
        // (a) Win32 safe, UIA mock reports web password field (<input type="password"> in Chrome/Edge)
        let web_pw_res =
            evaluate_password_guards_with_uia(0x14000000, 0, "Chrome_RenderWidgetHostHWND", || {
                Ok(true)
            });
        assert!(
            matches!(web_pw_res, Err(PlatformError::PasswordFieldDetected)),
            "UIA reporting password element must return PasswordFieldDetected error"
        );

        // (b) Win32 safe, UIA mock reports standard input element
        let safe_res = evaluate_password_guards_with_uia(0x14000000, 0, "Edit", || Ok(false));
        assert!(
            safe_res.is_ok(),
            "Non-password Win32 and non-password UIA must pass"
        );

        // (c) Win32 password control, UIA mock returns false -> Win32 guard catches it immediately
        let win32_pw_res = evaluate_password_guards_with_uia(ES_PASSWORD, 0, "Edit", || Ok(false));
        assert!(
            matches!(win32_pw_res, Err(PlatformError::PasswordFieldDetected)),
            "Win32 ES_PASSWORD must trigger PasswordFieldDetected even if UIA says false"
        );

        // (d) Win32 safe, UIA mock encounters error -> fails closed
        let uia_err_res = evaluate_password_guards_with_uia(0x14000000, 0, "Edit", || {
            Err(PlatformError::SecurityCheckFailed("COM error".to_string()))
        });
        assert!(
            matches!(uia_err_res, Err(PlatformError::SecurityCheckFailed(_))),
            "UIA error must fail closed with SecurityCheckFailed"
        );

        // (e) Win32 password control, UIA is not invoked (short-circuits)
        let short_circuit_res = evaluate_password_guards_with_uia(0, 0x2A, "Edit", || {
            panic!("UIA closure must not be called when Win32 password check already triggers")
        });
        assert!(
            matches!(short_circuit_res, Err(PlatformError::PasswordFieldDetected)),
            "Win32 password char must short-circuit before UIA check"
        );
    }

    #[test]
    fn test_elevation_check() {
        // Query elevation through the public interface
        let is_elevated = is_current_process_elevated();

        // Query elevation directly via Windows Security token APIs to cross-verify
        unsafe {
            let mut token = HANDLE::default();
            let open_res = OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token);
            assert!(
                open_res.is_ok(),
                "Failed to open current process token for elevation cross-check"
            );

            let mut elevation = TOKEN_ELEVATION::default();
            let mut ret_len = 0u32;
            let query_res = GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut elevation as *mut _ as *mut _),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret_len,
            );
            assert!(
                query_res.is_ok(),
                "Failed to query TokenElevation via GetTokenInformation"
            );
            let expected_elevated = elevation.TokenIsElevated != 0;

            // Direct assertion: is_current_process_elevated MUST accurately reflect TokenElevation
            assert_eq!(
                is_elevated, expected_elevated,
                "is_current_process_elevated ({is_elevated}) does not match OS TokenElevation ({expected_elevated})"
            );

            let _ = CloseHandle(token);
        }
    }
}
