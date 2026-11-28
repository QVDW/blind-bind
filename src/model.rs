use serde::{Deserialize, Serialize};

use crate::layout;

macro_rules! keys {
    ($($name:ident),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
        pub enum Key {
            $($name,)*
        }

        impl Key {
            pub const ALL: &'static [Key] = &[$(Key::$name),*];
        }
    };
}

keys! {
    Escape,
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    F13, F14, F15, F16, F17, F18, F19, F20, F21, F22, F23, F24,
    Grave, D1, D2, D3, D4, D5, D6, D7, D8, D9, D0, Minus, Equal, Backspace,
    Tab, Q, W, E, R, T, Y, U, I, O, P, LBracket, RBracket, Backslash,
    Caps, A, S, D, F, G, H, J, K, L, Semicolon, Quote, Enter,
    LShift, Z, X, C, V, B, N, M, Comma, Period, Slash, RShift,
    IntlBackslash,
    LCtrl, LWin, LAlt, Space, RAlt, RWin, Menu, RCtrl,
    Print, Scroll, Pause,
    Insert, Home, PageUp, Delete, End, PageDown,
    Left, Up, Down, Right,
    NumLock, NumDivide, NumMultiply, NumMinus,
    Num7, Num8, Num9, NumPlus,
    Num4, Num5, Num6,
    Num1, Num2, Num3, NumEnter,
    Num0, NumDot,
    VolumeMute, VolumeDown, VolumeUp,
    MediaNext, MediaPrev, MediaStop, MediaPlay,
    Mail, MediaSelect, App1, App2,
    BrowserBack, BrowserForward, BrowserRefresh, BrowserStop,
    BrowserSearch, BrowserFavorites, BrowserHome,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum LayoutFamily {
    Qwerty,
    Uk,
    Azerty,
    Qwertz,
    Dvorak,
    Colemak,
}

impl LayoutFamily {
    pub fn label(self) -> &'static str {
        match self {
            Self::Qwerty => "QWERTY",
            Self::Uk => "UK",
            Self::Azerty => "AZERTY",
            Self::Qwertz => "QWERTZ",
            Self::Dvorak => "Dvorak",
            Self::Colemak => "Colemak",
        }
    }

    pub fn all() -> &'static [LayoutFamily] {
        &[
            Self::Qwerty,
            Self::Uk,
            Self::Azerty,
            Self::Qwertz,
            Self::Dvorak,
            Self::Colemak,
        ]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum BoardSize {
    Full,
    Tkl,
    SeventyFive,
    SixtyFive,
    Sixty,
}

impl BoardSize {
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "100%",
            Self::Tkl => "TKL",
            Self::SeventyFive => "75%",
            Self::SixtyFive => "65%",
            Self::Sixty => "60%",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Self::Full => "Full-size keyboard",
            Self::Tkl => "Tenkeyless keyboard",
            Self::SeventyFive => "75% keyboard",
            Self::SixtyFive => "65% keyboard",
            Self::Sixty => "60% keyboard",
        }
    }

    pub fn all() -> &'static [BoardSize] {
        &[
            Self::Full,
            Self::Tkl,
            Self::SeventyFive,
            Self::SixtyFive,
            Self::Sixty,
        ]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum ThemePref {
    Auto,
    Dark,
    Light,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum MouseButton {
    Middle,
    Back,
    Forward,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
    Extra(u8),
}

impl MouseButton {
    #[allow(dead_code)]
    pub fn standard() -> &'static [MouseButton] {
        &[
            Self::Middle,
            Self::Back,
            Self::Forward,
            Self::WheelUp,
            Self::WheelDown,
            Self::WheelLeft,
            Self::WheelRight,
        ]
    }

    pub fn legend(self) -> String {
        match self {
            Self::Middle => "M3".into(),
            Self::Back => "MB".into(),
            Self::Forward => "MF".into(),
            Self::WheelUp => "WU".into(),
            Self::WheelDown => "WD".into(),
            Self::WheelLeft => "WL".into(),
            Self::WheelRight => "WR".into(),
            Self::Extra(n) => format!("M{n}"),
        }
    }

    pub fn tip(self) -> String {
        match self {
            Self::Middle => "Middle click".into(),
            Self::Back => "Back".into(),
            Self::Forward => "Forward".into(),
            Self::WheelUp => "Wheel up".into(),
            Self::WheelDown => "Wheel down".into(),
            Self::WheelLeft => "Wheel left".into(),
            Self::WheelRight => "Wheel right".into(),
            Self::Extra(n) => format!("Mouse {n}"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Source {
    Key(Key),
    Mouse(MouseButton),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Output {
    Key(Key),
    Char(char),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Binding {
    pub source: Source,
    pub target: Output,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub theme: ThemePref,
    pub layout_override: Option<LayoutFamily>,
    pub size: BoardSize,
    pub enabled: bool,
    pub bindings: Vec<Binding>,
    pub extra_buttons: Vec<u8>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: ThemePref::Auto,
            layout_override: None,
            size: BoardSize::Full,
            enabled: true,
            bindings: Vec::new(),
            extra_buttons: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Function,
    Nav,
    Arrows,
    Numpad,
    Extended,
    Media,
}

impl Group {
    pub fn all() -> &'static [Group] {
        &[
            Self::Function,
            Self::Nav,
            Self::Arrows,
            Self::Numpad,
            Self::Extended,
            Self::Media,
        ]
    }

    pub fn tip(self) -> &'static str {
        match self {
            Self::Function => "Function keys",
            Self::Nav => "Navigation",
            Self::Arrows => "Arrow keys",
            Self::Numpad => "Numpad",
            Self::Extended => "Keys this keyboard lacks",
            Self::Media => "Media and browser keys",
        }
    }
}

impl Key {
    pub fn group(self) -> Group {
        match self {
            Key::F1 | Key::F2 | Key::F3 | Key::F4 | Key::F5 | Key::F6 | Key::F7 | Key::F8
            | Key::F9 | Key::F10 | Key::F11 | Key::F12 => Group::Function,
            Key::Print
            | Key::Scroll
            | Key::Pause
            | Key::Insert
            | Key::Home
            | Key::PageUp
            | Key::Delete
            | Key::End
            | Key::PageDown => Group::Nav,
            Key::Left | Key::Up | Key::Down | Key::Right => Group::Arrows,
            Key::NumLock
            | Key::NumDivide
            | Key::NumMultiply
            | Key::NumMinus
            | Key::Num7
            | Key::Num8
            | Key::Num9
            | Key::NumPlus
            | Key::Num4
            | Key::Num5
            | Key::Num6
            | Key::Num1
            | Key::Num2
            | Key::Num3
            | Key::NumEnter
            | Key::Num0
            | Key::NumDot => Group::Numpad,
            Key::VolumeMute
            | Key::VolumeDown
            | Key::VolumeUp
            | Key::MediaNext
            | Key::MediaPrev
            | Key::MediaStop
            | Key::MediaPlay
            | Key::Mail
            | Key::MediaSelect
            | Key::App1
            | Key::App2
            | Key::BrowserBack
            | Key::BrowserForward
            | Key::BrowserRefresh
            | Key::BrowserStop
            | Key::BrowserSearch
            | Key::BrowserFavorites
            | Key::BrowserHome => Group::Media,
            _ => Group::Extended,
        }
    }
}

pub fn key_taken(key: Key, bindings: &[Binding]) -> bool {
    bindings.iter().any(|binding| {
        binding.target == Output::Key(key)
            || matches!(binding.source, Source::Key(source) if source == key)
    })
}

pub fn source_taken(source: Source, bindings: &[Binding]) -> bool {
    if bindings.iter().any(|binding| binding.source == source) {
        return true;
    }
    if let Source::Key(key) = source {
        return bindings
            .iter()
            .any(|binding| binding.target == Output::Key(key));
    }
    false
}

pub fn output_taken(output: Output, bindings: &[Binding], skip: Option<usize>) -> bool {
    bindings.iter().enumerate().any(|(index, binding)| {
        Some(index) != skip
            && (binding.target == output
                || matches!(
                    (output, binding.source),
                    (Output::Key(key), Source::Key(source)) if source == key
                ))
    })
}

const SPECIAL: &[(char, &str)] = &[
    ('ß', "German eszett"),
    ('ä', "German a umlaut"),
    ('ö', "German o umlaut"),
    ('ü', "German u umlaut"),
    ('Ä', "German A umlaut"),
    ('Ö', "German O umlaut"),
    ('Ü', "German U umlaut"),
    ('é', "French e acute"),
    ('è', "French e grave"),
    ('ê', "French e circumflex"),
    ('ë', "French e diaeresis"),
    ('à', "A grave"),
    ('â', "A circumflex"),
    ('ù', "U grave"),
    ('û', "U circumflex"),
    ('ç', "C cedilla"),
    ('Ç', "C cedilla"),
    ('œ', "French oe"),
    ('æ', "Ae ligature"),
    ('Æ', "Ae ligature"),
    ('²', "Superscript 2"),
    ('³', "Superscript 3"),
    ('ñ', "Spanish n tilde"),
    ('Ñ', "Spanish N tilde"),
    ('¿', "Inverted question mark"),
    ('¡', "Inverted exclamation mark"),
    ('á', "A acute"),
    ('í', "I acute"),
    ('ó', "O acute"),
    ('ú', "U acute"),
    ('ì', "I grave"),
    ('ò', "O grave"),
    ('ø', "Nordic o slash"),
    ('Ø', "Nordic O slash"),
    ('å', "Nordic a ring"),
    ('Å', "Nordic A ring"),
    ('ð', "Eth"),
    ('þ', "Thorn"),
    ('ą', "Polish a ogonek"),
    ('ć', "C acute"),
    ('ę', "E ogonek"),
    ('ł', "Polish l slash"),
    ('Ł', "Polish L slash"),
    ('ń', "N acute"),
    ('ś', "S acute"),
    ('ź', "Z acute"),
    ('ż', "Z dot"),
    ('ě', "E caron"),
    ('š', "S caron"),
    ('č', "C caron"),
    ('ř', "R caron"),
    ('ž', "Z caron"),
    ('ů', "U ring"),
    ('ď', "D caron"),
    ('ť', "T caron"),
    ('ň', "N caron"),
    ('ő', "Hungarian o double acute"),
    ('ű', "Hungarian u double acute"),
    ('ă', "A breve"),
    ('â', "A circumflex"),
    ('î', "I circumflex"),
    ('ș', "S comma"),
    ('ț', "T comma"),
    ('ğ', "Turkish g breve"),
    ('ş', "S cedilla"),
    ('ı', "Turkish dotless i"),
    ('İ', "Turkish I"),
    ('€', "Euro"),
    ('£', "Pound"),
    ('¥', "Yen"),
    ('§', "Section"),
    ('°', "Degree"),
    ('µ', "Micro"),
    ('«', "Left guillemet"),
    ('»', "Right guillemet"),
    ('´', "Acute accent"),
];

pub fn character_tip(ch: char) -> &'static str {
    SPECIAL
        .iter()
        .find(|(candidate, _)| *candidate == ch)
        .map(|(_, tip)| *tip)
        .unwrap_or("Character")
}

pub fn available_characters(layout: LayoutFamily, bindings: &[Binding]) -> Vec<char> {
    let mut present = std::collections::HashSet::new();
    for key in Key::ALL {
        for ch in layout::legend(*key, layout).chars() {
            present.insert(ch);
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (ch, _) in SPECIAL {
        if present.contains(ch) || !seen.insert(*ch) {
            continue;
        }
        if output_taken(Output::Char(*ch), bindings, None) {
            continue;
        }
        out.push(*ch);
    }
    out
}

pub fn available_targets(
    layout: LayoutFamily,
    size: BoardSize,
    bindings: &[Binding],
) -> Vec<Key> {
    let present = layout::present_keys(layout, size);
    let mut out = Vec::new();
    for group in Group::all() {
        for key in Key::ALL {
            if key.group() != *group || present.contains(key) || key_taken(*key, bindings) {
                continue;
            }
            out.push(*key);
        }
    }
    out
}

#[allow(dead_code)]
pub fn mouse_sources(extras: &[u8], bindings: &[Binding]) -> Vec<MouseButton> {
    let mut buttons = MouseButton::standard().to_vec();
    for extra in extras {
        buttons.push(MouseButton::Extra(*extra));
    }
    buttons.retain(|button| !source_taken(Source::Mouse(*button), bindings));
    buttons
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(layout: LayoutFamily, size: BoardSize) -> Vec<Key> {
        available_targets(layout, size, &[])
    }

    #[test]
    fn full_qwerty_keeps_extended_keys_only() {
        let got = targets(LayoutFamily::Qwerty, BoardSize::Full);
        assert!(got.contains(&Key::F13));
        assert!(got.contains(&Key::VolumeUp));
        assert!(got.contains(&Key::IntlBackslash));
        assert!(!got.contains(&Key::A));
        assert!(!got.contains(&Key::F1));
        assert!(!got.contains(&Key::Num7));
        assert!(!got.contains(&Key::Left));
    }

    #[test]
    fn sixty_exposes_missing_blocks() {
        let got = targets(LayoutFamily::Qwerty, BoardSize::Sixty);
        assert!(got.contains(&Key::F1));
        assert!(got.contains(&Key::Grave));
        assert!(got.contains(&Key::Left));
        assert!(got.contains(&Key::Num0));
        assert!(got.contains(&Key::PageUp));
        assert!(!got.contains(&Key::A));
        assert!(!got.contains(&Key::Escape));
        assert!(!got.contains(&Key::Enter));
    }

    #[test]
    fn used_source_and_target_disappear() {
        let bindings = vec![Binding {
            source: Source::Mouse(MouseButton::Back),
            target: Output::Key(Key::F13),
        }];
        let targets = available_targets(LayoutFamily::Qwerty, BoardSize::Full, &bindings);
        assert!(!targets.contains(&Key::F13));
        let mice = mouse_sources(&[], &bindings);
        assert!(!mice.contains(&MouseButton::Back));
        assert!(mice.contains(&MouseButton::Forward));
        assert!(key_taken(Key::F13, &bindings));
    }

    #[test]
    fn iso_board_does_not_offer_its_extra_key() {
        let ansi = targets(LayoutFamily::Qwerty, BoardSize::Full);
        let iso = targets(LayoutFamily::Azerty, BoardSize::Full);
        assert!(ansi.contains(&Key::IntlBackslash));
        assert!(!iso.contains(&Key::IntlBackslash));
    }

    #[test]
    fn source_key_is_removed_from_targets() {
        let bindings = vec![Binding {
            source: Source::Key(Key::F13),
            target: Output::Key(Key::F14),
        }];
        let got = available_targets(LayoutFamily::Qwerty, BoardSize::Full, &bindings);
        assert!(!got.contains(&Key::F13));
        assert!(!got.contains(&Key::F14));
    }

    #[test]
    fn qwerty_offers_german_eszett_and_qwertz_does_not() {
        let qwerty = available_characters(LayoutFamily::Qwerty, &[]);
        let qwertz = available_characters(LayoutFamily::Qwertz, &[]);
        assert!(qwerty.contains(&'ß'));
        assert!(qwerty.contains(&'€'));
        assert!(!qwertz.contains(&'ß'));
        assert!(!qwertz.contains(&'Ä'));
    }

    #[test]
    fn used_character_disappears() {
        let bindings = vec![Binding {
            source: Source::Mouse(MouseButton::Middle),
            target: Output::Char('ß'),
        }];
        let got = available_characters(LayoutFamily::Qwerty, &bindings);
        assert!(!got.contains(&'ß'));
        let json = serde_json::to_string(&bindings[0]).unwrap();
        let back: Binding = serde_json::from_str(&json).unwrap();
        assert_eq!(back.target, Output::Char('ß'));
        let key = Binding {
            source: Source::Key(Key::A),
            target: Output::Key(Key::F13),
        };
        let json = serde_json::to_string(&key).unwrap();
        assert!(json.contains("\"F13\""));
        let back: Binding = serde_json::from_str(&json).unwrap();
        assert_eq!(back.target, Output::Key(Key::F13));
    }
}
