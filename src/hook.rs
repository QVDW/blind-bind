use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::mem::size_of;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, OnceLock};
use std::thread;

use arc_swap::ArcSwap;

use crate::layout::{self, from_hook};
use crate::model::{Key, MouseButton, Output, Source};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_PAUSE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx,     DispatchMessageW, GetForegroundWindow, GetMessageW, SetWindowsHookExW,
    TranslateMessage, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED,
    LLKHF_LOWER_IL_INJECTED, LLMHF_INJECTED, LLMHF_LOWER_IL_INJECTED, MSLLHOOKSTRUCT, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEWHEEL,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

pub struct Snapshot {
    pub enabled: bool,
    pub capturing: bool,
    pub hwnd: isize,
    pub bindings: HashMap<Source, Output>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            enabled: true,
            capturing: false,
            hwnd: 0,
            bindings: HashMap::new(),
        }
    }
}

static SNAP: OnceLock<Arc<ArcSwap<Snapshot>>> = OnceLock::new();
static CAPTURE: OnceLock<Sender<Source>> = OnceLock::new();
static RAW_BUTTONS: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static HELD: RefCell<HashSet<Source>> = RefCell::new(HashSet::new());
    static CAPTURED: RefCell<Option<Source>> = const { RefCell::new(None) };
}

pub fn start(snapshot: Arc<ArcSwap<Snapshot>>, capture: Sender<Source>) {
    let _ = SNAP.set(snapshot);
    let _ = CAPTURE.set(capture);
    thread::Builder::new()
        .name("blind-bind-hook".into())
        .spawn(|| unsafe { hook_thread() })
        .ok();
}

unsafe fn hook_thread() {
    let _keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), None, 0);
    let _mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0);
    let _raw = install_raw_window();
    let mut message = windows::Win32::UI::WindowsAndMessaging::MSG::default();
    while GetMessageW(&mut message, None, 0, 0).as_bool() {
        let _ = TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(None, code, wparam, lparam);
    }
    let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    if info.flags.contains(LLKHF_INJECTED) || info.flags.contains(LLKHF_LOWER_IL_INJECTED) {
        return CallNextHookEx(None, code, wparam, lparam);
    }
    let down = wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN;
    let up = wparam.0 as u32 == WM_KEYUP || wparam.0 as u32 == WM_SYSKEYUP;
    if !down && !up {
        return CallNextHookEx(None, code, wparam, lparam);
    }
    let extended = info.flags.contains(LLKHF_EXTENDED);
    let Some(key) = from_hook(info.scanCode as u16, extended, info.vkCode) else {
        return CallNextHookEx(None, code, wparam, lparam);
    };
    if consume(Source::Key(key), down, false) {
        LRESULT(1)
    } else {
        CallNextHookEx(None, code, wparam, lparam)
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(None, code, wparam, lparam);
    }
    let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
    if info.flags & LLMHF_INJECTED != 0 || info.flags & LLMHF_LOWER_IL_INJECTED != 0 {
        return CallNextHookEx(None, code, wparam, lparam);
    }
    let message = wparam.0 as u32;
    let button = match message {
        WM_MBUTTONDOWN => Some((MouseButton::Middle, true, false)),
        WM_MBUTTONUP => Some((MouseButton::Middle, false, false)),
        WM_XBUTTONDOWN | WM_XBUTTONUP => {
            let which = (info.mouseData >> 16) & 0xFFFF;
            let down = message == WM_XBUTTONDOWN;
            match which {
                1 => Some((MouseButton::Back, down, false)),
                2 => Some((MouseButton::Forward, down, false)),
                _ => None,
            }
        }
        WM_MOUSEWHEEL => {
            let delta = (info.mouseData >> 16) as i16;
            let button = if delta > 0 {
                MouseButton::WheelUp
            } else {
                MouseButton::WheelDown
            };
            Some((button, true, true))
        }
        WM_MOUSEHWHEEL => {
            let delta = (info.mouseData >> 16) as i16;
            let button = if delta > 0 {
                MouseButton::WheelRight
            } else {
                MouseButton::WheelLeft
            };
            Some((button, true, true))
        }
        _ => None,
    };
    let Some((button, down, tap)) = button else {
        return CallNextHookEx(None, code, wparam, lparam);
    };
    if consume(Source::Mouse(button), down, tap) {
        LRESULT(1)
    } else {
        CallNextHookEx(None, code, wparam, lparam)
    }
}

fn consume(source: Source, down: bool, tap: bool) -> bool {
    if !down && !tap && take_captured(source) {
        return true;
    }
    let Some(slots) = SNAP.get() else {
        return false;
    };
    let snapshot = slots.load();
    if snapshot.capturing {
        let _ = capture_source(source, down, tap);
        // Leave the event for the focused window. Listening reads it there,
        // because swallowing it here drops the key before the UI can see it.
        return !ui_is_open(snapshot.hwnd);
    }
    if ui_is_open(snapshot.hwnd) {
        return false;
    }
    if !snapshot.enabled {
        return false;
    }
    let Some(target) = snapshot.bindings.get(&source).copied() else {
        return false;
    };
    if tap {
        inject(target, true);
        inject(target, false);
        return true;
    }
    let mut swallow = false;
    HELD.with(|held| {
        let mut held = held.borrow_mut();
        if down {
            swallow = true;
            if held.insert(source) {
                inject(target, true);
            }
        } else if held.remove(&source) {
            swallow = true;
            inject(target, false);
        }
    });
    swallow
}

fn capture_source(source: Source, down: bool, tap: bool) -> bool {
    if tap {
        if let Some(tx) = CAPTURE.get() {
            let _ = tx.send(source);
        }
        return true;
    }
    if !down {
        return take_captured(source);
    }
    let mut send = false;
    CAPTURED.with(|slot| {
        let mut slot = slot.borrow_mut();
        if *slot != Some(source) {
            *slot = Some(source);
            send = true;
        }
    });
    if send {
        if let Some(tx) = CAPTURE.get() {
            let _ = tx.send(source);
        }
    }
    true
}

fn take_captured(source: Source) -> bool {
    CAPTURED.with(|slot| {
        let mut slot = slot.borrow_mut();
        if *slot == Some(source) {
            *slot = None;
            true
        } else {
            false
        }
    })
}

fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

fn ui_is_open(hwnd: isize) -> bool {
    if hwnd == 0 || foreground() != hwnd {
        return false;
    }
    unsafe {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
        IsWindowVisible(HWND(hwnd as *mut std::ffi::c_void)).as_bool()
    }
}

fn inject(output: Output, down: bool) {
    match output {
        Output::Key(key) => inject_key(key, down),
        Output::Char(ch) => inject_char(ch, down),
    }
}

fn inject_char(ch: char, down: bool) {
    let mut flags = KEYEVENTF_UNICODE;
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: ch as u16,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        let _ = SendInput(std::slice::from_ref(&input), size_of::<INPUT>() as i32);
    }
}

fn inject_key(key: Key, down: bool) {
    let (scan, extended) = layout::chord(key);
    let input = if key == Key::Pause {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_PAUSE,
                    wScan: 0,
                    dwFlags: if down {
                        KEYBD_EVENT_FLAGS(0)
                    } else {
                        KEYEVENTF_KEYUP
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    } else {
        let mut flags = KEYEVENTF_SCANCODE;
        if !down {
            flags |= KEYEVENTF_KEYUP;
        }
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    };
    unsafe {
        let _ = SendInput(std::slice::from_ref(&input), size_of::<INPUT>() as i32);
    }
}

unsafe fn install_raw_window() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::{RegisterRawInputDevices, RAWINPUTDEVICE, RIDEV_INPUTSINK};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, RegisterClassW, HWND_MESSAGE, WINDOW_EX_STYLE,
        WINDOW_STYLE, WNDCLASSW,
    };
    use windows::core::w;

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == windows::Win32::UI::WindowsAndMessaging::WM_INPUT {
            handle_raw(lparam);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    let class = w!("BlindBindRawInput");
    let instance = GetModuleHandleW(None).ok()?;
    let window_class = WNDCLASSW {
        lpfnWndProc: Some(wnd_proc),
        hInstance: instance.into(),
        lpszClassName: class,
        ..WNDCLASSW::default()
    };
    if RegisterClassW(&window_class) == 0 {
        return None;
    }
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        class,
        w!("BlindBindRaw"),
        WINDOW_STYLE(0),
        0,
        0,
        0,
        0,
        Some(HWND_MESSAGE),
        None,
        Some(instance.into()),
        None,
    )
    .ok()?;
    let device = RAWINPUTDEVICE {
        usUsagePage: 0x01,
        usUsage: 0x02,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };
    if RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32).is_err() {
        return None;
    }
    Some(hwnd)
}

unsafe fn handle_raw(lparam: LPARAM) {
    use windows::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTHEADER, RID_INPUT, RIM_TYPEMOUSE,
    };

    let raw_input = HRAWINPUT(lparam.0 as *mut _);
    let mut size = 0u32;
    let header = size_of::<RAWINPUTHEADER>() as u32;
    if GetRawInputData(raw_input, RID_INPUT, None, &mut size, header) == u32::MAX || size == 0 {
        return;
    }
    let mut buffer = vec![0u8; size as usize];
    let got = GetRawInputData(
        raw_input,
        RID_INPUT,
        Some(buffer.as_mut_ptr().cast()),
        &mut size,
        header,
    );
    if got == u32::MAX || got == 0 {
        return;
    }
    let input = &*(buffer.as_ptr() as *const RAWINPUT);
    if input.header.dwType != RIM_TYPEMOUSE.0 {
        return;
    }
    let buttons = input.data.mouse.ulRawButtons;
    let previous = RAW_BUTTONS.swap(buttons, Ordering::Relaxed);
    let changed = previous ^ buttons;
    for bit in 5..16 {
        if changed & (1 << bit) == 0 {
            continue;
        }
        let down = buttons & (1 << bit) != 0;
        let _ = consume(Source::Mouse(MouseButton::Extra((bit + 1) as u8)), down, false);
    }
}
