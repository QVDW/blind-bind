use std::collections::HashSet;

use crate::model::{BoardSize, Key, LayoutFamily};

#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub key: Option<Key>,
    #[allow(dead_code)]
    pub units: f32,
}

fn u(key: Key) -> Slot {
    Slot {
        key: Some(key),
        units: 1.0,
    }
}

fn w(key: Key, units: f32) -> Slot {
    Slot {
        key: Some(key),
        units,
    }
}

fn g(units: f32) -> Slot {
    Slot { key: None, units }
}

pub fn is_iso(layout: LayoutFamily) -> bool {
    matches!(
        layout,
        LayoutFamily::Uk | LayoutFamily::Azerty | LayoutFamily::Qwertz
    )
}

pub fn rows(layout: LayoutFamily, size: BoardSize) -> Vec<Vec<Slot>> {
    let iso = is_iso(layout);
    match size {
        BoardSize::Sixty => typing_block(iso, false),
        BoardSize::SixtyFive => {
            let mut rows = typing_block(iso, false);
            push(&mut rows[0], &[u(Key::Delete)]);
            push(&mut rows[1], &[u(Key::PageUp)]);
            push(&mut rows[2], &[u(Key::PageDown)]);
            push(&mut rows[3], &[g(1.0), u(Key::Up)]);
            push(&mut rows[4], &[u(Key::Left), u(Key::Down), u(Key::Right)]);
            rows
        }
        BoardSize::SeventyFive => {
            let mut rows = vec![function_row(false)];
            rows[0].push(g(0.5));
            rows[0].push(u(Key::Delete));
            rows.extend(typing_block(iso, true));
            push(&mut rows[2], &[u(Key::PageUp)]);
            push(&mut rows[3], &[u(Key::PageDown)]);
            push(&mut rows[4], &[g(1.0), u(Key::Up)]);
            push(&mut rows[5], &[u(Key::Left), u(Key::Down), u(Key::Right)]);
            rows
        }
        BoardSize::Tkl => tkl(iso),
        BoardSize::Full => {
            let mut rows = tkl(iso);
            // The function row is 0.325 units short of the number row once the
            // gap between keys is 1/8 of a key, which is how the board is drawn.
            push_at(
                &mut rows[0],
                0.775,
                &[
                    u(Key::NumLock),
                    u(Key::NumDivide),
                    u(Key::NumMultiply),
                    u(Key::NumMinus),
                ],
            );
            push(
                &mut rows[1],
                &[u(Key::Num7), u(Key::Num8), u(Key::Num9), u(Key::NumPlus)],
            );
            push(&mut rows[2], &[u(Key::Num4), u(Key::Num5), u(Key::Num6), g(1.0)]);
            push(
                &mut rows[3],
                &[u(Key::Num1), u(Key::Num2), u(Key::Num3), u(Key::NumEnter)],
            );
            push(&mut rows[4], &[w(Key::Num0, 2.0), u(Key::NumDot), g(1.0)]);
            rows
        }
    }
}

fn tkl(iso: bool) -> Vec<Vec<Slot>> {
    let mut rows = vec![function_row(true)];
    rows.extend(typing_block(iso, true));
    push(
        &mut rows[1],
        &[u(Key::Insert), u(Key::Home), u(Key::PageUp)],
    );
    push(
        &mut rows[2],
        &[u(Key::Delete), u(Key::End), u(Key::PageDown)],
    );
    // Same width as the navigation cluster so the numpad shares one column.
    push(&mut rows[3], &[g(1.0), g(1.0), g(1.0)]);
    push(&mut rows[4], &[g(1.0), u(Key::Up), g(1.0)]);
    push(&mut rows[5], &[u(Key::Left), u(Key::Down), u(Key::Right)]);
    rows
}

fn function_row(cluster: bool) -> Vec<Slot> {
    let mut row = vec![u(Key::Escape), g(0.5)];
    row.extend(fkeys(1, 4));
    row.push(g(0.5));
    row.extend(fkeys(5, 8));
    row.push(g(0.5));
    row.extend(fkeys(9, 12));
    if cluster {
        row.push(g(0.5));
        row.push(u(Key::Print));
        row.push(u(Key::Scroll));
        row.push(u(Key::Pause));
    }
    row
}

fn fkeys(from: u8, to: u8) -> Vec<Slot> {
    (from..=to).map(|n| u(fkey(n))).collect()
}

fn fkey(n: u8) -> Key {
    match n {
        1 => Key::F1,
        2 => Key::F2,
        3 => Key::F3,
        4 => Key::F4,
        5 => Key::F5,
        6 => Key::F6,
        7 => Key::F7,
        8 => Key::F8,
        9 => Key::F9,
        10 => Key::F10,
        11 => Key::F11,
        12 => Key::F12,
        _ => unreachable!("function key {n}"),
    }
}

fn push(row: &mut Vec<Slot>, slots: &[Slot]) {
    push_at(row, 0.45, slots);
}

fn push_at(row: &mut Vec<Slot>, lead: f32, slots: &[Slot]) {
    row.push(g(lead));
    row.extend_from_slice(slots);
}

fn typing_block(iso: bool, grave: bool) -> Vec<Vec<Slot>> {
    let mut number = vec![u(if grave { Key::Grave } else { Key::Escape })];
    for key in [
        Key::D1,
        Key::D2,
        Key::D3,
        Key::D4,
        Key::D5,
        Key::D6,
        Key::D7,
        Key::D8,
        Key::D9,
        Key::D0,
        Key::Minus,
        Key::Equal,
    ] {
        number.push(u(key));
    }
    number.push(w(Key::Backspace, 2.0));

    let mut qrow = vec![w(Key::Tab, 1.5)];
    for key in [
        Key::Q,
        Key::W,
        Key::E,
        Key::R,
        Key::T,
        Key::Y,
        Key::U,
        Key::I,
        Key::O,
        Key::P,
    ] {
        qrow.push(u(key));
    }
    qrow.push(u(Key::LBracket));
    qrow.push(u(Key::RBracket));
    qrow.push(if iso {
        w(Key::Enter, 1.5)
    } else {
        w(Key::Backslash, 1.5)
    });

    let mut arow = vec![w(Key::Caps, 1.75)];
    for key in [
        Key::A,
        Key::S,
        Key::D,
        Key::F,
        Key::G,
        Key::H,
        Key::J,
        Key::K,
        Key::L,
    ] {
        arow.push(u(key));
    }
    arow.push(u(Key::Semicolon));
    arow.push(u(Key::Quote));
    arow.push(if iso {
        w(Key::Backslash, 2.25)
    } else {
        w(Key::Enter, 2.25)
    });

    let mut zrow = Vec::new();
    if iso {
        zrow.push(w(Key::LShift, 1.25));
        zrow.push(u(Key::IntlBackslash));
    } else {
        zrow.push(w(Key::LShift, 2.25));
    }
    for key in [Key::Z, Key::X, Key::C, Key::V, Key::B, Key::N, Key::M] {
        zrow.push(u(key));
    }
    zrow.push(u(Key::Comma));
    zrow.push(u(Key::Period));
    zrow.push(u(Key::Slash));
    zrow.push(w(Key::RShift, 2.75));

    let space = vec![
        w(Key::LCtrl, 1.25),
        w(Key::LWin, 1.25),
        w(Key::LAlt, 1.25),
        w(Key::Space, 6.25),
        w(Key::RAlt, 1.25),
        w(Key::RWin, 1.25),
        w(Key::Menu, 1.25),
        w(Key::RCtrl, 1.25),
    ];
    vec![number, qrow, arow, zrow, space]
}

pub fn present_keys(layout: LayoutFamily, size: BoardSize) -> HashSet<Key> {
    let mut set = HashSet::new();
    for row in rows(layout, size) {
        for slot in row {
            if let Some(key) = slot.key {
                set.insert(key);
            }
        }
    }
    set
}

#[allow(dead_code)]
pub fn slot_width(slot: Slot, unit: f32, gap: f32) -> f32 {
    let raw = match slot.key {
        None => slot.units * unit,
        Some(_) => slot.units * unit + (slot.units - 1.0).max(0.0) * gap,
    };
    raw.round().max(1.0)
}

#[allow(dead_code)]
pub fn row_width(row: &[Slot], unit: f32, gap: f32) -> f32 {
    let mut width = 0.0;
    for (index, slot) in row.iter().enumerate() {
        if index > 0 {
            width += gap;
        }
        width += slot_width(*slot, unit, gap);
    }
    width
}

#[allow(dead_code)]
pub fn keyboard_width(rows: &[Vec<Slot>], unit: f32, gap: f32) -> f32 {
    rows.iter()
        .map(|row| row_width(row, unit, gap))
        .fold(0.0, f32::max)
}

/// Scan code and whether the E0 prefix is set.
pub fn chord(key: Key) -> (u16, bool) {
    use Key::*;
    match key {
        Escape => (0x01, false),
        F1 => (0x3B, false),
        F2 => (0x3C, false),
        F3 => (0x3D, false),
        F4 => (0x3E, false),
        F5 => (0x3F, false),
        F6 => (0x40, false),
        F7 => (0x41, false),
        F8 => (0x42, false),
        F9 => (0x43, false),
        F10 => (0x44, false),
        F11 => (0x57, false),
        F12 => (0x58, false),
        F13 => (0x64, false),
        F14 => (0x65, false),
        F15 => (0x66, false),
        F16 => (0x67, false),
        F17 => (0x68, false),
        F18 => (0x69, false),
        F19 => (0x6A, false),
        F20 => (0x6B, false),
        F21 => (0x6C, false),
        F22 => (0x6D, false),
        F23 => (0x6E, false),
        F24 => (0x6F, false),
        Grave => (0x29, false),
        D1 => (0x02, false),
        D2 => (0x03, false),
        D3 => (0x04, false),
        D4 => (0x05, false),
        D5 => (0x06, false),
        D6 => (0x07, false),
        D7 => (0x08, false),
        D8 => (0x09, false),
        D9 => (0x0A, false),
        D0 => (0x0B, false),
        Minus => (0x0C, false),
        Equal => (0x0D, false),
        Backspace => (0x0E, false),
        Tab => (0x0F, false),
        Q => (0x10, false),
        W => (0x11, false),
        E => (0x12, false),
        R => (0x13, false),
        T => (0x14, false),
        Y => (0x15, false),
        U => (0x16, false),
        I => (0x17, false),
        O => (0x18, false),
        P => (0x19, false),
        LBracket => (0x1A, false),
        RBracket => (0x1B, false),
        Backslash => (0x2B, false),
        Caps => (0x3A, false),
        A => (0x1E, false),
        S => (0x1F, false),
        D => (0x20, false),
        F => (0x21, false),
        G => (0x22, false),
        H => (0x23, false),
        J => (0x24, false),
        K => (0x25, false),
        L => (0x26, false),
        Semicolon => (0x27, false),
        Quote => (0x28, false),
        Enter => (0x1C, false),
        LShift => (0x2A, false),
        Z => (0x2C, false),
        X => (0x2D, false),
        C => (0x2E, false),
        V => (0x2F, false),
        B => (0x30, false),
        N => (0x31, false),
        M => (0x32, false),
        Comma => (0x33, false),
        Period => (0x34, false),
        Slash => (0x35, false),
        RShift => (0x36, false),
        IntlBackslash => (0x56, false),
        LCtrl => (0x1D, false),
        LWin => (0x5B, true),
        LAlt => (0x38, false),
        Space => (0x39, false),
        RAlt => (0x38, true),
        RWin => (0x5C, true),
        Menu => (0x5D, true),
        RCtrl => (0x1D, true),
        Print => (0x37, true),
        Scroll => (0x46, false),
        Pause => (0x45, false),
        Insert => (0x52, true),
        Home => (0x47, true),
        PageUp => (0x49, true),
        Delete => (0x53, true),
        End => (0x4F, true),
        PageDown => (0x51, true),
        Left => (0x4B, true),
        Up => (0x48, true),
        Down => (0x50, true),
        Right => (0x4D, true),
        NumLock => (0x45, false),
        NumDivide => (0x35, true),
        NumMultiply => (0x37, false),
        NumMinus => (0x4A, false),
        Num7 => (0x47, false),
        Num8 => (0x48, false),
        Num9 => (0x49, false),
        NumPlus => (0x4E, false),
        Num4 => (0x4B, false),
        Num5 => (0x4C, false),
        Num6 => (0x4D, false),
        Num1 => (0x4F, false),
        Num2 => (0x50, false),
        Num3 => (0x51, false),
        NumEnter => (0x1C, true),
        Num0 => (0x52, false),
        NumDot => (0x53, false),
        VolumeMute => (0x20, true),
        VolumeDown => (0x2E, true),
        VolumeUp => (0x30, true),
        MediaNext => (0x19, true),
        MediaPrev => (0x10, true),
        MediaStop => (0x24, true),
        MediaPlay => (0x22, true),
        Mail => (0x6C, true),
        MediaSelect => (0x6D, true),
        App1 => (0x6B, true),
        App2 => (0x21, true),
        BrowserBack => (0x6A, true),
        BrowserForward => (0x69, true),
        BrowserRefresh => (0x67, true),
        BrowserStop => (0x68, true),
        BrowserSearch => (0x65, true),
        BrowserFavorites => (0x66, true),
        BrowserHome => (0x32, true),
    }
}

pub fn from_hook(scan: u16, extended: bool, vk: u32) -> Option<Key> {
    if scan == 0x45 && !extended {
        return Some(if vk == 0x13 { Key::Pause } else { Key::NumLock });
    }
    // Numpad virtual keys stay distinct from the number row even when the
    // scan code is missing or looks like a digit key.
    if let Some(key) = from_numpad_vk(vk) {
        return Some(key);
    }
    let scan = scan & 0xFF;
    Some(match (scan, extended) {
        (0x01, false) => Key::Escape,
        (0x3B, false) => Key::F1,
        (0x3C, false) => Key::F2,
        (0x3D, false) => Key::F3,
        (0x3E, false) => Key::F4,
        (0x3F, false) => Key::F5,
        (0x40, false) => Key::F6,
        (0x41, false) => Key::F7,
        (0x42, false) => Key::F8,
        (0x43, false) => Key::F9,
        (0x44, false) => Key::F10,
        (0x57, false) => Key::F11,
        (0x58, false) => Key::F12,
        (0x64, false) => Key::F13,
        (0x65, false) => Key::F14,
        (0x66, false) => Key::F15,
        (0x67, false) => Key::F16,
        (0x68, false) => Key::F17,
        (0x69, false) => Key::F18,
        (0x6A, false) => Key::F19,
        (0x6B, false) => Key::F20,
        (0x6C, false) => Key::F21,
        (0x6D, false) => Key::F22,
        (0x6E, false) => Key::F23,
        (0x6F, false) => Key::F24,
        (0x29, false) => Key::Grave,
        (0x02, false) => Key::D1,
        (0x03, false) => Key::D2,
        (0x04, false) => Key::D3,
        (0x05, false) => Key::D4,
        (0x06, false) => Key::D5,
        (0x07, false) => Key::D6,
        (0x08, false) => Key::D7,
        (0x09, false) => Key::D8,
        (0x0A, false) => Key::D9,
        (0x0B, false) => Key::D0,
        (0x0C, false) => Key::Minus,
        (0x0D, false) => Key::Equal,
        (0x0E, false) => Key::Backspace,
        (0x0F, false) => Key::Tab,
        (0x10, false) => Key::Q,
        (0x11, false) => Key::W,
        (0x12, false) => Key::E,
        (0x13, false) => Key::R,
        (0x14, false) => Key::T,
        (0x15, false) => Key::Y,
        (0x16, false) => Key::U,
        (0x17, false) => Key::I,
        (0x18, false) => Key::O,
        (0x19, false) => Key::P,
        (0x1A, false) => Key::LBracket,
        (0x1B, false) => Key::RBracket,
        (0x2B, false) => Key::Backslash,
        (0x3A, false) => Key::Caps,
        (0x1E, false) => Key::A,
        (0x1F, false) => Key::S,
        (0x20, false) => Key::D,
        (0x21, false) => Key::F,
        (0x22, false) => Key::G,
        (0x23, false) => Key::H,
        (0x24, false) => Key::J,
        (0x25, false) => Key::K,
        (0x26, false) => Key::L,
        (0x27, false) => Key::Semicolon,
        (0x28, false) => Key::Quote,
        (0x1C, false) => Key::Enter,
        (0x2A, false) => Key::LShift,
        (0x2C, false) => Key::Z,
        (0x2D, false) => Key::X,
        (0x2E, false) => Key::C,
        (0x2F, false) => Key::V,
        (0x30, false) => Key::B,
        (0x31, false) => Key::N,
        (0x32, false) => Key::M,
        (0x33, false) => Key::Comma,
        (0x34, false) => Key::Period,
        (0x35, false) => Key::Slash,
        (0x36, false) => Key::RShift,
        (0x56, false) => Key::IntlBackslash,
        (0x1D, false) => Key::LCtrl,
        (0x5B, true) => Key::LWin,
        (0x38, false) => Key::LAlt,
        (0x39, false) => Key::Space,
        (0x38, true) => Key::RAlt,
        (0x5C, true) => Key::RWin,
        (0x5D, true) => Key::Menu,
        (0x1D, true) => Key::RCtrl,
        (0x37, true) => Key::Print,
        (0x46, false) => Key::Scroll,
        (0x52, true) => Key::Insert,
        (0x47, true) => Key::Home,
        (0x49, true) => Key::PageUp,
        (0x53, true) => Key::Delete,
        (0x4F, true) => Key::End,
        (0x51, true) => Key::PageDown,
        (0x4B, true) => Key::Left,
        (0x48, true) => Key::Up,
        (0x50, true) => Key::Down,
        (0x4D, true) => Key::Right,
        (0x35, true) => Key::NumDivide,
        (0x37, false) => Key::NumMultiply,
        (0x4A, false) => Key::NumMinus,
        (0x47, false) => Key::Num7,
        (0x48, false) => Key::Num8,
        (0x49, false) => Key::Num9,
        (0x4E, false) => Key::NumPlus,
        (0x4B, false) => Key::Num4,
        (0x4C, false) => Key::Num5,
        (0x4D, false) => Key::Num6,
        (0x4F, false) => Key::Num1,
        (0x50, false) => Key::Num2,
        (0x51, false) => Key::Num3,
        (0x1C, true) => Key::NumEnter,
        (0x52, false) => Key::Num0,
        (0x53, false) => Key::NumDot,
        (0x20, true) => Key::VolumeMute,
        (0x2E, true) => Key::VolumeDown,
        (0x30, true) => Key::VolumeUp,
        (0x19, true) => Key::MediaNext,
        (0x10, true) => Key::MediaPrev,
        (0x24, true) => Key::MediaStop,
        (0x22, true) => Key::MediaPlay,
        (0x6C, true) => Key::Mail,
        (0x6D, true) => Key::MediaSelect,
        (0x6B, true) => Key::App1,
        (0x21, true) => Key::App2,
        (0x6A, true) => Key::BrowserBack,
        (0x69, true) => Key::BrowserForward,
        (0x67, true) => Key::BrowserRefresh,
        (0x68, true) => Key::BrowserStop,
        (0x65, true) => Key::BrowserSearch,
        (0x66, true) => Key::BrowserFavorites,
        (0x32, true) => Key::BrowserHome,
        _ => return None,
    })
}

fn from_numpad_vk(vk: u32) -> Option<Key> {
    Some(match vk {
        0x60 => Key::Num0,
        0x61 => Key::Num1,
        0x62 => Key::Num2,
        0x63 => Key::Num3,
        0x64 => Key::Num4,
        0x65 => Key::Num5,
        0x66 => Key::Num6,
        0x67 => Key::Num7,
        0x68 => Key::Num8,
        0x69 => Key::Num9,
        0x6A => Key::NumMultiply,
        0x6B => Key::NumPlus,
        0x6D => Key::NumMinus,
        0x6E => Key::NumDot,
        0x6F => Key::NumDivide,
        _ => return None,
    })
}

pub fn legend(key: Key, layout: LayoutFamily) -> &'static str {
    glyph(key, layout).unwrap_or_else(|| fixed_legend(key))
}

pub fn tip(key: Key, layout: LayoutFamily) -> &'static str {
    match key {
        Key::Escape => "Escape",
        Key::Backspace => "Backspace",
        Key::Tab => "Tab",
        Key::Caps => "Caps lock",
        Key::Enter => "Enter",
        Key::LShift => "Left shift",
        Key::RShift => "Right shift",
        Key::LCtrl => "Left ctrl",
        Key::RCtrl => "Right ctrl",
        Key::LWin => "Left Windows",
        Key::RWin => "Right Windows",
        Key::LAlt => "Left alt",
        Key::RAlt => "Right alt",
        Key::Menu => "Menu",
        Key::Space => "Space",
        Key::Print => "Print screen",
        Key::Scroll => "Scroll lock",
        Key::Pause => "Pause",
        Key::Insert => "Insert",
        Key::Home => "Home",
        Key::PageUp => "Page up",
        Key::Delete => "Delete",
        Key::End => "End",
        Key::PageDown => "Page down",
        Key::Left => "Left",
        Key::Up => "Up",
        Key::Down => "Down",
        Key::Right => "Right",
        Key::NumLock => "Num lock",
        Key::NumDivide => "Numpad divide",
        Key::NumMultiply => "Numpad multiply",
        Key::NumMinus => "Numpad minus",
        Key::NumPlus => "Numpad plus",
        Key::NumEnter => "Numpad enter",
        Key::NumDot => "Numpad decimal",
        Key::Num0 => "Numpad 0",
        Key::Num1 => "Numpad 1",
        Key::Num2 => "Numpad 2",
        Key::Num3 => "Numpad 3",
        Key::Num4 => "Numpad 4",
        Key::Num5 => "Numpad 5",
        Key::Num6 => "Numpad 6",
        Key::Num7 => "Numpad 7",
        Key::Num8 => "Numpad 8",
        Key::Num9 => "Numpad 9",
        Key::VolumeMute => "Mute",
        Key::VolumeDown => "Volume down",
        Key::VolumeUp => "Volume up",
        Key::MediaNext => "Next track",
        Key::MediaPrev => "Previous track",
        Key::MediaStop => "Stop",
        Key::MediaPlay => "Play",
        Key::Mail => "Mail",
        Key::MediaSelect => "Media",
        Key::App1 => "App 1",
        Key::App2 => "App 2",
        Key::BrowserBack => "Browser back",
        Key::BrowserForward => "Browser forward",
        Key::BrowserRefresh => "Refresh",
        Key::BrowserStop => "Browser stop",
        Key::BrowserSearch => "Search",
        Key::BrowserFavorites => "Favorites",
        Key::BrowserHome => "Browser home",
        Key::IntlBackslash => "ISO key",
        _ => legend(key, layout),
    }
}

fn fixed_legend(key: Key) -> &'static str {
    match key {
        Key::Escape => "Esc",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::F13 => "F13",
        Key::F14 => "F14",
        Key::F15 => "F15",
        Key::F16 => "F16",
        Key::F17 => "F17",
        Key::F18 => "F18",
        Key::F19 => "F19",
        Key::F20 => "F20",
        Key::F21 => "F21",
        Key::F22 => "F22",
        Key::F23 => "F23",
        Key::F24 => "F24",
        Key::Backspace => "Bk",
        Key::Tab => "Tab",
        Key::Caps => "Cp",
        Key::Enter => "Ent",
        Key::LShift => "LS",
        Key::RShift => "RS",
        Key::LCtrl => "LC",
        Key::RCtrl => "RC",
        Key::LWin => "LW",
        Key::RWin => "RW",
        Key::LAlt => "LA",
        Key::RAlt => "RA",
        Key::Menu => "Mn",
        Key::Space => "Space",
        Key::Print => "PS",
        Key::Scroll => "SL",
        Key::Pause => "PB",
        Key::Insert => "Ins",
        Key::Home => "Hm",
        Key::PageUp => "PU",
        Key::Delete => "Del",
        Key::End => "End",
        Key::PageDown => "PD",
        // Phosphor arrows. The text font has no arrow glyphs, so these
        // codepoints resolve from the icon font loaded with the UI.
        Key::Left => "\u{E058}",
        Key::Up => "\u{E08E}",
        Key::Down => "\u{E03E}",
        Key::Right => "\u{E06C}",
        Key::NumLock => "Nl",
        Key::NumDivide => "N/",
        Key::NumMultiply => "N*",
        Key::NumMinus => "N-",
        Key::NumPlus => "N+",
        Key::NumEnter => "NE",
        Key::NumDot => "N.",
        Key::Num0 => "N0",
        Key::Num1 => "N1",
        Key::Num2 => "N2",
        Key::Num3 => "N3",
        Key::Num4 => "N4",
        Key::Num5 => "N5",
        Key::Num6 => "N6",
        Key::Num7 => "N7",
        Key::Num8 => "N8",
        Key::Num9 => "N9",
        Key::VolumeMute => "Mu",
        Key::VolumeDown => "V-",
        Key::VolumeUp => "V+",
        Key::MediaNext => "Nx",
        Key::MediaPrev => "Pv",
        Key::MediaStop => "St",
        Key::MediaPlay => "Pl",
        Key::Mail => "@",
        Key::MediaSelect => "Md",
        Key::App1 => "A1",
        Key::App2 => "A2",
        Key::BrowserBack => "Bb",
        Key::BrowserForward => "Bf",
        Key::BrowserRefresh => "Br",
        Key::BrowserStop => "Bs",
        Key::BrowserSearch => "Se",
        Key::BrowserFavorites => "Fv",
        Key::BrowserHome => "Bh",
        Key::IntlBackslash => "ISO",
        _ => "",
    }
}

fn glyph(key: Key, layout: LayoutFamily) -> Option<&'static str> {
    use Key::*;
    use LayoutFamily::*;
    Some(match (layout, key) {
        (Qwerty | Uk | Colemak, Grave) => "`",
        (Azerty, Grave) => "²",
        (Qwertz, Grave) => "^",
        (Dvorak, Grave) => "`",
        (_, D1) if layout == Azerty => "&",
        (_, D2) if layout == Azerty => "é",
        (_, D3) if layout == Azerty => "\"",
        (_, D4) if layout == Azerty => "'",
        (_, D5) if layout == Azerty => "(",
        (_, D6) if layout == Azerty => "-",
        (_, D7) if layout == Azerty => "è",
        (_, D8) if layout == Azerty => "_",
        (_, D9) if layout == Azerty => "ç",
        (_, D0) if layout == Azerty => "à",
        (_, D1) => "1",
        (_, D2) => "2",
        (_, D3) => "3",
        (_, D4) => "4",
        (_, D5) => "5",
        (_, D6) => "6",
        (_, D7) => "7",
        (_, D8) => "8",
        (_, D9) => "9",
        (_, D0) => "0",
        (Azerty, Minus) => ")",
        (Qwertz, Minus) => "ß",
        (Dvorak, Minus) => "[",
        (_, Minus) => "-",
        (Azerty, Equal) => "=",
        (Qwertz, Equal) => "´",
        (Dvorak, Equal) => "]",
        (_, Equal) => "=",
        (Azerty, Q) => "A",
        (Dvorak, Q) => "'",
        (_, Q) => "Q",
        (Azerty, W) => "Z",
        (Dvorak, W) => ",",
        (_, W) => "W",
        (Colemak, E) => "F",
        (Dvorak, E) => ".",
        (_, E) => "E",
        (Colemak, R) => "P",
        (Dvorak, R) => "P",
        (_, R) => "R",
        (Colemak, T) => "G",
        (Dvorak, T) => "Y",
        (_, T) => "T",
        (Azerty, Y) => "Y",
        (Qwertz, Y) => "Z",
        (Colemak, Y) => "J",
        (Dvorak, Y) => "F",
        (_, Y) => "Y",
        (Colemak, U) => "L",
        (Dvorak, U) => "G",
        (_, U) => "U",
        (Colemak, I) => "U",
        (Dvorak, I) => "C",
        (_, I) => "I",
        (Colemak, O) => "Y",
        (Dvorak, O) => "R",
        (_, O) => "O",
        (Azerty, P) => "P",
        (Colemak, P) => ";",
        (Dvorak, P) => "L",
        (_, P) => "P",
        (Azerty, LBracket) => "^",
        (Qwertz, LBracket) => "Ü",
        (Dvorak, LBracket) => "/",
        (_, LBracket) => "[",
        (Azerty, RBracket) => "$",
        (Qwertz, RBracket) => "+",
        (Dvorak, RBracket) => "=",
        (_, RBracket) => "]",
        (Azerty, Backslash) => "*",
        (Qwertz | Uk, Backslash) => "#",
        (_, Backslash) => "\\",
        (Azerty, A) => "Q",
        (Dvorak, A) => "A",
        (_, A) => "A",
        (Colemak, S) => "R",
        (Dvorak, S) => "O",
        (_, S) => "S",
        (Colemak, D) => "S",
        (Dvorak, D) => "E",
        (_, D) => "D",
        (Colemak, F) => "T",
        (Dvorak, F) => "U",
        (_, F) => "F",
        (Colemak, G) => "D",
        (Dvorak, G) => "I",
        (_, G) => "G",
        (Dvorak, H) => "D",
        (_, H) => "H",
        (Colemak, J) => "N",
        (Dvorak, J) => "H",
        (_, J) => "J",
        (Colemak, K) => "E",
        (Dvorak, K) => "T",
        (_, K) => "K",
        (Colemak, L) => "I",
        (Dvorak, L) => "N",
        (_, L) => "L",
        (Azerty, Semicolon) => "M",
        (Qwertz, Semicolon) => "Ö",
        (Colemak, Semicolon) => "O",
        (Dvorak, Semicolon) => "S",
        (_, Semicolon) => ";",
        (Azerty, Quote) => "Ù",
        (Qwertz, Quote) => "Ä",
        (Dvorak, Quote) => "-",
        (_, Quote) => "'",
        (Azerty, Z) => "W",
        (Qwertz, Z) => "Y",
        (Dvorak, Z) => ";",
        (_, Z) => "Z",
        (Dvorak, X) => "Q",
        (_, X) => "X",
        (Dvorak, C) => "J",
        (_, C) => "C",
        (Dvorak, V) => "K",
        (_, V) => "V",
        (Dvorak, B) => "X",
        (_, B) => "B",
        (Colemak, N) => "K",
        (Dvorak, N) => "B",
        (_, N) => "N",
        (Azerty, M) => ",",
        (Dvorak, M) => "M",
        (_, M) => "M",
        (Azerty, Comma) => ";",
        (Dvorak, Comma) => "W",
        (_, Comma) => ",",
        (Azerty, Period) => ":",
        (Dvorak, Period) => "V",
        (_, Period) => ".",
        (Azerty, Slash) => "!",
        (Qwertz, Slash) => "-",
        (Dvorak, Slash) => "Z",
        (_, Slash) => "/",
        (Azerty | Qwertz, IntlBackslash) => "<",
        (Uk, IntlBackslash) => "\\",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_roundtrip() {
        for key in Key::ALL {
            let (scan, extended) = chord(*key);
            let vk = if *key == Key::Pause { 0x13 } else { 0x90 };
            assert_eq!(from_hook(scan, extended, vk), Some(*key), "{key:?}");
        }
    }

    #[test]
    fn numpad_three_is_not_the_number_row() {
        assert_eq!(from_hook(0x04, false, 0x63), Some(Key::Num3));
        assert_eq!(from_hook(0x51, false, 0), Some(Key::Num3));
        assert_eq!(from_hook(0x04, false, 0x33), Some(Key::D3));
    }

    #[test]
    fn sixty_omits_the_function_row_and_grave() {
        let present = present_keys(LayoutFamily::Qwerty, BoardSize::Sixty);
        assert!(present.contains(&Key::A));
        assert!(present.contains(&Key::Escape));
        assert!(!present.contains(&Key::F1));
        assert!(!present.contains(&Key::Grave));
        assert!(!present.contains(&Key::Left));
        assert!(!present.contains(&Key::Delete));
        assert!(!present.contains(&Key::Num7));
    }

    #[test]
    fn sixty_five_has_arrows_without_f_row() {
        let present = present_keys(LayoutFamily::Qwerty, BoardSize::SixtyFive);
        assert!(present.contains(&Key::Left));
        assert!(present.contains(&Key::Delete));
        assert!(present.contains(&Key::PageUp));
        assert!(!present.contains(&Key::F5));
        assert!(!present.contains(&Key::Grave));
        assert!(!present.contains(&Key::Home));
        assert!(!present.contains(&Key::NumLock));
    }

    #[test]
    fn seventy_five_has_f_row_without_numpad() {
        let present = present_keys(LayoutFamily::Qwerty, BoardSize::SeventyFive);
        assert!(present.contains(&Key::F12));
        assert!(present.contains(&Key::Grave));
        assert!(present.contains(&Key::Delete));
        assert!(present.contains(&Key::Up));
        assert!(!present.contains(&Key::Print));
        assert!(!present.contains(&Key::Insert));
        assert!(!present.contains(&Key::Num7));
    }

    #[test]
    fn tkl_drops_only_the_numpad() {
        let present = present_keys(LayoutFamily::Qwerty, BoardSize::Tkl);
        assert!(present.contains(&Key::Print));
        assert!(present.contains(&Key::Insert));
        assert!(present.contains(&Key::F1));
        assert!(!present.contains(&Key::Num7));
        assert!(!present.contains(&Key::NumEnter));
    }

    fn key_x(rows: &[Vec<Slot>], key: Key) -> f32 {
        key_x_at(rows, key, 32.0, 4.0)
    }

    fn key_x_at(rows: &[Vec<Slot>], key: Key, unit: f32, gap: f32) -> f32 {
        for row in rows {
            let mut x = 0.0;
            for (index, slot) in row.iter().enumerate() {
                if index > 0 {
                    x += gap;
                }
                if slot.key == Some(key) {
                    return x;
                }
                x += slot_width(*slot, unit, gap);
            }
        }
        panic!("missing {key:?}");
    }

    #[test]
    fn full_numpad_shares_one_column() {
        let rows = rows(LayoutFamily::Qwerty, BoardSize::Full);
        let lock = key_x(&rows, Key::NumLock);
        let seven = key_x(&rows, Key::Num7);
        let four = key_x(&rows, Key::Num4);
        let one = key_x(&rows, Key::Num1);
        let zero = key_x(&rows, Key::Num0);
        let up = key_x(&rows, Key::Up);
        let down = key_x(&rows, Key::Down);
        assert!(
            (seven - lock).abs() <= 1.0
                && (four - lock).abs() <= 1.0
                && (one - lock).abs() <= 1.0
                && (zero - lock).abs() <= 1.0
                && (up - down).abs() <= 1.0,
            "lock {lock} 7 {seven} 4 {four} 1 {one} 0 {zero} up {up} down {down}"
        );
    }

    #[test]
    fn azerty_legends_follow_the_physical_key() {
        assert_eq!(legend(Key::Q, LayoutFamily::Azerty), "A");
        assert_eq!(legend(Key::A, LayoutFamily::Azerty), "Q");
        assert_eq!(legend(Key::W, LayoutFamily::Azerty), "Z");
        assert_eq!(legend(Key::Z, LayoutFamily::Azerty), "W");
        assert_eq!(legend(Key::Y, LayoutFamily::Qwertz), "Z");
        assert_eq!(legend(Key::Z, LayoutFamily::Qwertz), "Y");
        assert_eq!(legend(Key::E, LayoutFamily::Colemak), "F");
        assert_eq!(legend(Key::Q, LayoutFamily::Dvorak), "'");
    }
}
