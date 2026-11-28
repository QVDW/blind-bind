use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use crate::model::LayoutFamily;

static SESSION_END: AtomicBool = AtomicBool::new(false);
static PREV_WNDPROC: AtomicIsize = AtomicIsize::new(0);
static WATCH_ARMED: AtomicBool = AtomicBool::new(false);

/// True after Windows has confirmed sign-out, shutdown, or an installer close.
pub fn session_ending() -> bool {
    SESSION_END.load(Ordering::SeqCst)
}

/// Closing the window hides Blind-Binder in the tray, so Setup cannot replace a
/// running copy unless the window agrees to `WM_QUERYENDSESSION` and then exits
/// on `WM_ENDSESSION`.
pub fn arm_session_watch(hwnd: isize) {
    if hwnd == 0
        || WATCH_ARMED
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
    {
        return;
    }
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowLongPtrW, GWLP_WNDPROC};

    unsafe {
        let prev = SetWindowLongPtrW(
            HWND(hwnd as *mut std::ffi::c_void),
            GWLP_WNDPROC,
            session_wndproc as *const () as usize as isize,
        );
        if prev == 0 {
            WATCH_ARMED.store(false, Ordering::SeqCst);
            return;
        }
        PREV_WNDPROC.store(prev, Ordering::SeqCst);
    }
}

unsafe extern "system" fn session_wndproc(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, PostQuitMessage, WM_ENDSESSION, WM_QUERYENDSESSION, WNDPROC,
    };

    if msg == WM_QUERYENDSESSION {
        return LRESULT(1);
    }
    if msg == WM_ENDSESSION && wparam.0 != 0 {
        SESSION_END.store(true, Ordering::SeqCst);
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    let prev = PREV_WNDPROC.load(Ordering::SeqCst);
    if prev == 0 {
        return LRESULT(0);
    }
    let prev: WNDPROC = unsafe { std::mem::transmute(prev) };
    unsafe { CallWindowProcW(prev, hwnd, msg, wparam, lparam) }
}

pub struct DetectedKeyboard {
    pub layout: LayoutFamily,
    pub name: String,
}

pub fn detect() -> DetectedKeyboard {
    DetectedKeyboard {
        layout: layout_from_windows(),
        name: product_name().unwrap_or_else(|| "Keyboard".into()),
    }
}

fn layout_from_windows() -> LayoutFamily {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutNameW;

    let mut buf = [0u16; 9];
    let ok = unsafe { GetKeyboardLayoutNameW(&mut buf).is_ok() };
    if !ok {
        return LayoutFamily::Qwerty;
    }
    let klid = String::from_utf16_lossy(&buf);
    parse_klid(klid.trim_end_matches('\0'))
}

pub fn parse_klid(klid: &str) -> LayoutFamily {
    let id = klid.trim().to_ascii_uppercase();
    let id = id.trim_start_matches('0');
    match id {
        "809" | "1809" | "452" => LayoutFamily::Uk,
        "40C" | "80C" | "C0C" => LayoutFamily::Azerty,
        "407" | "807" | "C07" | "1007" | "1407" | "100C" | "41A" | "405" | "40E" | "41B" => {
            LayoutFamily::Qwertz
        }
        "10409" | "30409" => LayoutFamily::Dvorak,
        _ => LayoutFamily::Qwerty,
    }
}

fn product_name() -> Option<String> {
    use std::mem::size_of;

    use windows::Win32::UI::Input::{GetRawInputDeviceList, RAWINPUTDEVICELIST, RIM_TYPEKEYBOARD};

    unsafe {
        let mut count = 0u32;
        let header = size_of::<RAWINPUTDEVICELIST>() as u32;
        if GetRawInputDeviceList(None, &mut count, header) == u32::MAX || count == 0 {
            return None;
        }
        let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
        let written = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, header);
        if written == u32::MAX {
            return None;
        }
        let mut fallback = None;
        for device in list.into_iter().take(written as usize) {
            if device.dwType != RIM_TYPEKEYBOARD {
                continue;
            }
            let Some(path) = device_path(device.hDevice) else {
                continue;
            };
            let Some(name) = hid_product(&path) else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let virtual_device = path.to_ascii_uppercase().contains("ROOT")
                || name.to_ascii_lowercase().contains("virtual");
            if virtual_device {
                fallback.get_or_insert(name);
                continue;
            }
            return Some(name);
        }
        fallback
    }
}

unsafe fn device_path(device: windows::Win32::Foundation::HANDLE) -> Option<String> {
    use windows::Win32::UI::Input::{GetRawInputDeviceInfoW, RIDI_DEVICENAME};

    let mut size = 0u32;
    let _ = GetRawInputDeviceInfoW(Some(device), RIDI_DEVICENAME, None, &mut size);
    if size < 2 {
        return None;
    }
    let mut name = vec![0u16; size as usize];
    let got = GetRawInputDeviceInfoW(
        Some(device),
        RIDI_DEVICENAME,
        Some(name.as_mut_ptr().cast()),
        &mut size,
    );
    if got == u32::MAX || got == 0 {
        return None;
    }
    let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    let path = String::from_utf16_lossy(&name[..end]);
    if path.is_empty() { None } else { Some(path) }
}

unsafe fn hid_product(path: &str) -> Option<String> {
    use windows::Win32::Devices::HumanInterfaceDevice::HidD_GetProductString;
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::core::PCWSTR;

    let mut wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let name = PCWSTR::from_raw(wide.as_mut_ptr());
    let handle = CreateFileW(
        name,
        GENERIC_READ.0,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        None,
        OPEN_EXISTING,
        FILE_ATTRIBUTE_NORMAL,
        None,
    )
    .or_else(|_| {
        CreateFileW(
            name,
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    })
    .ok()?;
    let mut buf = [0u16; 126];
    let ok = HidD_GetProductString(
        handle,
        buf.as_mut_ptr().cast(),
        (buf.len() * 2) as u32,
    );
    let _ = CloseHandle(handle);
    if !ok {
        return None;
    }
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    let text = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

pub fn claim_single_instance() -> bool {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::core::w;

    unsafe {
        let handle = match CreateMutexW(None, true, w!("Local\\BlindBind.SingleInstance")) {
            Ok(handle) => handle,
            Err(_) => {
                focus_existing();
                return false;
            }
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            focus_existing();
            return false;
        }
        // HANDLE is Copy and is not closed on drop, so the mutex lives until exit.
        let _instance = handle;
        true
    }
}

fn focus_existing() {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::core::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    unsafe extern "system" fn visit(hwnd: HWND, found: LPARAM) -> BOOL {
        let mut buf = [0u16; 64];
        let count = GetWindowTextW(hwnd, &mut buf);
        if count > 0 {
            let title = String::from_utf16_lossy(&buf[..count as usize]);
            if title == "Blind-Binder" {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
                if found.0 != 0 {
                    *(found.0 as *mut bool) = true;
                }
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    let mut found = false;
    let _ = unsafe { EnumWindows(Some(visit), LPARAM((&mut found as *mut bool) as isize)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn klid_maps_common_layouts() {
        assert_eq!(parse_klid("00000409"), LayoutFamily::Qwerty);
        assert_eq!(parse_klid("00000809"), LayoutFamily::Uk);
        assert_eq!(parse_klid("0000040C"), LayoutFamily::Azerty);
        assert_eq!(parse_klid("00000407"), LayoutFamily::Qwertz);
        assert_eq!(parse_klid("00010409"), LayoutFamily::Dvorak);
    }
}
