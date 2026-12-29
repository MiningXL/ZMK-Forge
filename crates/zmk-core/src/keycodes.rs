//! Comprehensive ZMK keycode & behavior catalog, legend formatting, and HID usage mapping.

use crate::dts::model::{Binding, KeymapDoc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BehaviorCategory {
    KeyPress,
    Layer,
    HoldTap,
    Bluetooth,
    Output,
    RgbMedia,
    System,
    Mouse,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    Keycode,
    Layer,
    Modifier,
    BtAction,
    BtProfile,
    OutAction,
    RgbAction,
    Raw,
}

#[derive(Debug, Clone)]
pub struct BehaviorSpec {
    pub code: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub category: BehaviorCategory,
    pub params: &'static [ParamKind],
}

pub const STANDARD_BEHAVIORS: &[BehaviorSpec] = &[
    BehaviorSpec {
        code: "kp",
        display_name: "Key Press (&kp)",
        description: "Send a standard keyboard key press",
        category: BehaviorCategory::KeyPress,
        params: &[ParamKind::Keycode],
    },
    BehaviorSpec {
        code: "mt",
        display_name: "Mod-Tap (&mt)",
        description: "Modifier when held, key when tapped",
        category: BehaviorCategory::HoldTap,
        params: &[ParamKind::Modifier, ParamKind::Keycode],
    },
    BehaviorSpec {
        code: "lt",
        display_name: "Layer-Tap (&lt)",
        description: "Momentary layer when held, key when tapped",
        category: BehaviorCategory::Layer,
        params: &[ParamKind::Layer, ParamKind::Keycode],
    },
    BehaviorSpec {
        code: "mo",
        display_name: "Momentary Layer (&mo)",
        description: "Activate layer while held",
        category: BehaviorCategory::Layer,
        params: &[ParamKind::Layer],
    },
    BehaviorSpec {
        code: "to",
        display_name: "To Layer (&to)",
        description: "Switch exclusively to layer",
        category: BehaviorCategory::Layer,
        params: &[ParamKind::Layer],
    },
    BehaviorSpec {
        code: "tog",
        display_name: "Toggle Layer (&tog)",
        description: "Toggle layer on/off",
        category: BehaviorCategory::Layer,
        params: &[ParamKind::Layer],
    },
    BehaviorSpec {
        code: "sl",
        display_name: "Sticky Layer (&sl)",
        description: "Activate layer for the next key press",
        category: BehaviorCategory::Layer,
        params: &[ParamKind::Layer],
    },
    BehaviorSpec {
        code: "sk",
        display_name: "Sticky Key (&sk)",
        description: "Hold modifier for the next key press",
        category: BehaviorCategory::HoldTap,
        params: &[ParamKind::Modifier],
    },
    BehaviorSpec {
        code: "trans",
        display_name: "Transparent (&trans)",
        description: "Fall through to lower active layer",
        category: BehaviorCategory::System,
        params: &[],
    },
    BehaviorSpec {
        code: "none",
        display_name: "None (&none)",
        description: "Block key (do nothing)",
        category: BehaviorCategory::System,
        params: &[],
    },
    BehaviorSpec {
        code: "bt",
        display_name: "Bluetooth (&bt)",
        description: "Select/clear Bluetooth profiles",
        category: BehaviorCategory::Bluetooth,
        params: &[ParamKind::BtAction],
    },
    BehaviorSpec {
        code: "out",
        display_name: "Output (&out)",
        description: "Switch between USB and BLE outputs",
        category: BehaviorCategory::Output,
        params: &[ParamKind::OutAction],
    },
    BehaviorSpec {
        code: "rgb_ug",
        display_name: "RGB Underglow (&rgb_ug)",
        description: "Control RGB underglow effects",
        category: BehaviorCategory::RgbMedia,
        params: &[ParamKind::RgbAction],
    },
    BehaviorSpec {
        code: "ext_power",
        display_name: "External Power (&ext_power)",
        description: "Toggle external VCC power rail",
        category: BehaviorCategory::System,
        params: &[ParamKind::Raw],
    },
    BehaviorSpec {
        code: "caps_word",
        display_name: "Caps Word (&caps_word)",
        description: "Capitalize until word separator",
        category: BehaviorCategory::KeyPress,
        params: &[],
    },
    BehaviorSpec {
        code: "key_repeat",
        display_name: "Key Repeat (&key_repeat)",
        description: "Repeat the last pressed key",
        category: BehaviorCategory::KeyPress,
        params: &[],
    },
    BehaviorSpec {
        code: "studio_unlock",
        display_name: "Studio Unlock (&studio_unlock)",
        description: "Unlock ZMK Studio live editing",
        category: BehaviorCategory::System,
        params: &[],
    },
    BehaviorSpec {
        code: "bootloader",
        display_name: "Bootloader (&bootloader)",
        description: "Enter UF2/DFU flashing bootloader",
        category: BehaviorCategory::System,
        params: &[],
    },
    BehaviorSpec {
        code: "sys_reset",
        display_name: "System Reset (&sys_reset)",
        description: "Reboot the keyboard microcontroller",
        category: BehaviorCategory::System,
        params: &[],
    },
    BehaviorSpec {
        code: "mkp",
        display_name: "Mouse Button (&mkp)",
        description: "Click a mouse button (LCLK/RCLK/MCLK)",
        category: BehaviorCategory::Mouse,
        params: &[ParamKind::Raw],
    },
    BehaviorSpec {
        code: "mmv",
        display_name: "Mouse Move (&mmv)",
        description: "Move pointer cursor",
        category: BehaviorCategory::Mouse,
        params: &[ParamKind::Raw],
    },
    BehaviorSpec {
        code: "msc",
        display_name: "Mouse Scroll (&msc)",
        description: "Scroll wheel movement",
        category: BehaviorCategory::Mouse,
        params: &[ParamKind::Raw],
    },
];

pub fn behavior_spec(code: &str) -> Option<&'static BehaviorSpec> {
    let clean = code.trim_start_matches('&');
    STANDARD_BEHAVIORS.iter().find(|b| b.code == clean)
}

pub fn behavior_category(code: &str) -> BehaviorCategory {
    if let Some(spec) = behavior_spec(code) {
        spec.category
    } else {
        BehaviorCategory::Custom
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCategory {
    Letters,
    Numbers,
    Function,
    Modifiers,
    Navigation,
    Symbols,
    Numpad,
    Media,
}

impl KeyCategory {
    pub const ALL: &'static [Self] = &[
        Self::Letters,
        Self::Numbers,
        Self::Navigation,
        Self::Modifiers,
        Self::Symbols,
        Self::Function,
        Self::Numpad,
        Self::Media,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Letters => "Letters",
            Self::Numbers => "Numbers",
            Self::Navigation => "Nav / Edit",
            Self::Modifiers => "Modifiers",
            Self::Symbols => "Symbols",
            Self::Function => "F-Keys",
            Self::Numpad => "Numpad",
            Self::Media => "Media",
        }
    }
}

#[derive(Debug, Clone)]
pub struct KeycodeSpec {
    pub code: &'static str,
    pub short_label: &'static str,
    pub display_name: &'static str,
    pub category: KeyCategory,
    /// HID usage page (`0x07` Keyboard/Keypad, `0x0C` Consumer).
    pub hid_page: u16,
    /// HID usage ID.
    pub hid_id: u16,
    /// Implicit modifier bits for shifted aliases (e.g. `EXCL` = LS + N1).
    pub mods: u8,
}

pub const MOD_LCTL: u8 = 0x01;
pub const MOD_LSFT: u8 = 0x02;
pub const MOD_LALT: u8 = 0x04;
pub const MOD_LGUI: u8 = 0x08;
pub const MOD_RCTL: u8 = 0x10;
pub const MOD_RSFT: u8 = 0x20;
pub const MOD_RALT: u8 = 0x40;
pub const MOD_RGUI: u8 = 0x80;

const fn k(
    code: &'static str,
    short_label: &'static str,
    display_name: &'static str,
    category: KeyCategory,
    hid_id: u16,
) -> KeycodeSpec {
    KeycodeSpec {
        code,
        short_label,
        display_name,
        category,
        hid_page: 0x07,
        hid_id,
        mods: 0,
    }
}

const fn ks(
    code: &'static str,
    short_label: &'static str,
    display_name: &'static str,
    category: KeyCategory,
    hid_id: u16,
) -> KeycodeSpec {
    KeycodeSpec {
        code,
        short_label,
        display_name,
        category,
        hid_page: 0x07,
        hid_id,
        mods: MOD_LSFT,
    }
}

const fn kc(
    code: &'static str,
    short_label: &'static str,
    display_name: &'static str,
    hid_id: u16,
) -> KeycodeSpec {
    KeycodeSpec {
        code,
        short_label,
        display_name,
        category: KeyCategory::Media,
        hid_page: 0x0C,
        hid_id,
        mods: 0,
    }
}

pub const KEYCODES: &[KeycodeSpec] = &[
    // Letters
    k("A", "A", "A", KeyCategory::Letters, 0x04),
    k("B", "B", "B", KeyCategory::Letters, 0x05),
    k("C", "C", "C", KeyCategory::Letters, 0x06),
    k("D", "D", "D", KeyCategory::Letters, 0x07),
    k("E", "E", "E", KeyCategory::Letters, 0x08),
    k("F", "F", "F", KeyCategory::Letters, 0x09),
    k("G", "G", "G", KeyCategory::Letters, 0x0A),
    k("H", "H", "H", KeyCategory::Letters, 0x0B),
    k("I", "I", "I", KeyCategory::Letters, 0x0C),
    k("J", "J", "J", KeyCategory::Letters, 0x0D),
    k("K", "K", "K", KeyCategory::Letters, 0x0E),
    k("L", "L", "L", KeyCategory::Letters, 0x0F),
    k("M", "M", "M", KeyCategory::Letters, 0x10),
    k("N", "N", "N", KeyCategory::Letters, 0x11),
    k("O", "O", "O", KeyCategory::Letters, 0x12),
    k("P", "P", "P", KeyCategory::Letters, 0x13),
    k("Q", "Q", "Q", KeyCategory::Letters, 0x14),
    k("R", "R", "R", KeyCategory::Letters, 0x15),
    k("S", "S", "S", KeyCategory::Letters, 0x16),
    k("T", "T", "T", KeyCategory::Letters, 0x17),
    k("U", "U", "U", KeyCategory::Letters, 0x18),
    k("V", "V", "V", KeyCategory::Letters, 0x19),
    k("W", "W", "W", KeyCategory::Letters, 0x1A),
    k("X", "X", "X", KeyCategory::Letters, 0x1B),
    k("Y", "Y", "Y", KeyCategory::Letters, 0x1C),
    k("Z", "Z", "Z", KeyCategory::Letters, 0x1D),
    // Numbers
    k("N1", "1", "1 / !", KeyCategory::Numbers, 0x1E),
    k("N2", "2", "2 / @", KeyCategory::Numbers, 0x1F),
    k("N3", "3", "3 / #", KeyCategory::Numbers, 0x20),
    k("N4", "4", "4 / $", KeyCategory::Numbers, 0x21),
    k("N5", "5", "5 / %", KeyCategory::Numbers, 0x22),
    k("N6", "6", "6 / ^", KeyCategory::Numbers, 0x23),
    k("N7", "7", "7 / &", KeyCategory::Numbers, 0x24),
    k("N8", "8", "8 / *", KeyCategory::Numbers, 0x25),
    k("N9", "9", "9 / (", KeyCategory::Numbers, 0x26),
    k("N0", "0", "0 / )", KeyCategory::Numbers, 0x27),
    // Navigation & Editing
    k(
        "RET",
        "Enter",
        "Enter / Return",
        KeyCategory::Navigation,
        0x28,
    ),
    k("ESC", "Esc", "Escape", KeyCategory::Navigation, 0x29),
    k("BSPC", "Bksp", "Backspace", KeyCategory::Navigation, 0x2A),
    k("TAB", "Tab", "Tab", KeyCategory::Navigation, 0x2B),
    k("SPACE", "Space", "Spacebar", KeyCategory::Navigation, 0x2C),
    k("CAPS", "Caps", "Caps Lock", KeyCategory::Navigation, 0x39),
    k(
        "PSCRN",
        "PrtSc",
        "Print Screen",
        KeyCategory::Navigation,
        0x46,
    ),
    k(
        "SLCK",
        "ScrLk",
        "Scroll Lock",
        KeyCategory::Navigation,
        0x47,
    ),
    k(
        "PAUSE_BREAK",
        "Pause",
        "Pause / Break",
        KeyCategory::Navigation,
        0x48,
    ),
    k("INS", "Ins", "Insert", KeyCategory::Navigation, 0x49),
    k("HOME", "Home", "Home", KeyCategory::Navigation, 0x4A),
    k("PG_UP", "PgUp", "Page Up", KeyCategory::Navigation, 0x4B),
    k("DEL", "Del", "Delete", KeyCategory::Navigation, 0x4C),
    k("END", "End", "End", KeyCategory::Navigation, 0x4D),
    k("PG_DN", "PgDn", "Page Down", KeyCategory::Navigation, 0x4E),
    k(
        "RIGHT",
        "Right",
        "Right Arrow",
        KeyCategory::Navigation,
        0x4F,
    ),
    k("LEFT", "Left", "Left Arrow", KeyCategory::Navigation, 0x50),
    k("DOWN", "Down", "Down Arrow", KeyCategory::Navigation, 0x51),
    k("UP", "Up", "Up Arrow", KeyCategory::Navigation, 0x52),
    // Modifiers
    k(
        "LCTRL",
        "LCtl",
        "Left Control",
        KeyCategory::Modifiers,
        0xE0,
    ),
    k("LSHFT", "LSft", "Left Shift", KeyCategory::Modifiers, 0xE1),
    k("LALT", "LAlt", "Left Alt", KeyCategory::Modifiers, 0xE2),
    k(
        "LGUI",
        "LGui",
        "Left GUI / Super",
        KeyCategory::Modifiers,
        0xE3,
    ),
    k(
        "RCTRL",
        "RCtl",
        "Right Control",
        KeyCategory::Modifiers,
        0xE4,
    ),
    k("RSHFT", "RSft", "Right Shift", KeyCategory::Modifiers, 0xE5),
    k(
        "RALT",
        "RAlt",
        "Right Alt / AltGr",
        KeyCategory::Modifiers,
        0xE6,
    ),
    k(
        "RGUI",
        "RGui",
        "Right GUI / Super",
        KeyCategory::Modifiers,
        0xE7,
    ),
    // Symbols (unshifted + shifted)
    k("MINUS", "-", "Minus (-)", KeyCategory::Symbols, 0x2D),
    k("EQUAL", "=", "Equal (=)", KeyCategory::Symbols, 0x2E),
    k("LBKT", "[", "Left Bracket ([)", KeyCategory::Symbols, 0x2F),
    k("RBKT", "]", "Right Bracket (])", KeyCategory::Symbols, 0x30),
    k("BSLH", "\\", "Backslash (\\)", KeyCategory::Symbols, 0x31),
    k("SEMI", ";", "Semicolon (;)", KeyCategory::Symbols, 0x33),
    k("SQT", "'", "Single Quote (')", KeyCategory::Symbols, 0x34),
    k(
        "GRAVE",
        "`",
        "Grave / Backtick (`)",
        KeyCategory::Symbols,
        0x35,
    ),
    k("COMMA", ",", "Comma (,)", KeyCategory::Symbols, 0x36),
    k("DOT", ".", "Period (.)", KeyCategory::Symbols, 0x37),
    k("FSLH", "/", "Slash (/)", KeyCategory::Symbols, 0x38),
    ks("EXCL", "!", "Exclamation (!)", KeyCategory::Symbols, 0x1E),
    ks("AT", "@", "At (@)", KeyCategory::Symbols, 0x1F),
    ks("HASH", "#", "Hash (#)", KeyCategory::Symbols, 0x20),
    ks("DLLR", "$", "Dollar ($)", KeyCategory::Symbols, 0x21),
    ks("PRCNT", "%", "Percent (%)", KeyCategory::Symbols, 0x22),
    ks("CARET", "^", "Caret (^)", KeyCategory::Symbols, 0x23),
    ks("AMPS", "&", "Ampersand (&)", KeyCategory::Symbols, 0x24),
    ks("STAR", "*", "Asterisk (*)", KeyCategory::Symbols, 0x25),
    ks("LPAR", "(", "Left Paren (()", KeyCategory::Symbols, 0x26),
    ks("RPAR", ")", "Right Paren ())", KeyCategory::Symbols, 0x27),
    ks("UNDER", "_", "Underscore (_)", KeyCategory::Symbols, 0x2D),
    ks("PLUS", "+", "Plus (+)", KeyCategory::Symbols, 0x2E),
    ks("LBRC", "{", "Left Brace ({)", KeyCategory::Symbols, 0x2F),
    ks("RBRC", "}", "Right Brace (})", KeyCategory::Symbols, 0x30),
    ks("PIPE", "|", "Pipe (|)", KeyCategory::Symbols, 0x31),
    ks("COLON", ":", "Colon (:)", KeyCategory::Symbols, 0x33),
    ks("DQT", "\"", "Double Quote (\")", KeyCategory::Symbols, 0x34),
    ks("TILDE", "~", "Tilde (~)", KeyCategory::Symbols, 0x35),
    ks("LT", "<", "Less Than (<)", KeyCategory::Symbols, 0x36),
    ks("GT", ">", "Greater Than (>)", KeyCategory::Symbols, 0x37),
    ks("QMARK", "?", "Question (?)", KeyCategory::Symbols, 0x38),
    // Function Keys
    k("F1", "F1", "F1", KeyCategory::Function, 0x3A),
    k("F2", "F2", "F2", KeyCategory::Function, 0x3B),
    k("F3", "F3", "F3", KeyCategory::Function, 0x3C),
    k("F4", "F4", "F4", KeyCategory::Function, 0x3D),
    k("F5", "F5", "F5", KeyCategory::Function, 0x3E),
    k("F6", "F6", "F6", KeyCategory::Function, 0x3F),
    k("F7", "F7", "F7", KeyCategory::Function, 0x40),
    k("F8", "F8", "F8", KeyCategory::Function, 0x41),
    k("F9", "F9", "F9", KeyCategory::Function, 0x42),
    k("F10", "F10", "F10", KeyCategory::Function, 0x43),
    k("F11", "F11", "F11", KeyCategory::Function, 0x44),
    k("F12", "F12", "F12", KeyCategory::Function, 0x45),
    k("F13", "F13", "F13", KeyCategory::Function, 0x68),
    k("F14", "F14", "F14", KeyCategory::Function, 0x69),
    k("F15", "F15", "F15", KeyCategory::Function, 0x6A),
    k("F16", "F16", "F16", KeyCategory::Function, 0x6B),
    k("F17", "F17", "F17", KeyCategory::Function, 0x6C),
    k("F18", "F18", "F18", KeyCategory::Function, 0x6D),
    k("F19", "F19", "F19", KeyCategory::Function, 0x6E),
    k("F20", "F20", "F20", KeyCategory::Function, 0x6F),
    k("F21", "F21", "F21", KeyCategory::Function, 0x70),
    k("F22", "F22", "F22", KeyCategory::Function, 0x71),
    k("F23", "F23", "F23", KeyCategory::Function, 0x72),
    k("F24", "F24", "F24", KeyCategory::Function, 0x73),
    // Numpad
    k("KP_NUM", "Num", "Num Lock", KeyCategory::Numpad, 0x53),
    k("KP_DIVIDE", "KP/", "Numpad /", KeyCategory::Numpad, 0x54),
    k("KP_MULTIPLY", "KP*", "Numpad *", KeyCategory::Numpad, 0x55),
    k("KP_MINUS", "KP-", "Numpad -", KeyCategory::Numpad, 0x56),
    k("KP_PLUS", "KP+", "Numpad +", KeyCategory::Numpad, 0x57),
    k(
        "KP_ENTER",
        "KPEnt",
        "Numpad Enter",
        KeyCategory::Numpad,
        0x58,
    ),
    k("KP_N1", "KP1", "Numpad 1", KeyCategory::Numpad, 0x59),
    k("KP_N2", "KP2", "Numpad 2", KeyCategory::Numpad, 0x5A),
    k("KP_N3", "KP3", "Numpad 3", KeyCategory::Numpad, 0x5B),
    k("KP_N4", "KP4", "Numpad 4", KeyCategory::Numpad, 0x5C),
    k("KP_N5", "KP5", "Numpad 5", KeyCategory::Numpad, 0x5D),
    k("KP_N6", "KP6", "Numpad 6", KeyCategory::Numpad, 0x5E),
    k("KP_N7", "KP7", "Numpad 7", KeyCategory::Numpad, 0x5F),
    k("KP_N8", "KP8", "Numpad 8", KeyCategory::Numpad, 0x60),
    k("KP_N9", "KP9", "Numpad 9", KeyCategory::Numpad, 0x61),
    k("KP_N0", "KP0", "Numpad 0", KeyCategory::Numpad, 0x62),
    k("KP_DOT", "KP.", "Numpad .", KeyCategory::Numpad, 0x63),
    // Media / Consumer
    kc("C_VOL_UP", "Vol+", "Volume Up", 0xE9),
    kc("C_VOL_DN", "Vol-", "Volume Down", 0xEA),
    kc("C_MUTE", "Mute", "Mute", 0xE2),
    kc("C_PP", "Play", "Play / Pause", 0xCD),
    kc("C_NEXT", "Next", "Next Track", 0xB5),
    kc("C_PREV", "Prev", "Prev Track", 0xB6),
    kc("C_STOP", "Stop", "Stop", 0xB7),
    kc("C_BRI_UP", "Bri+", "Brightness Up", 0x6F),
    kc("C_BRI_DN", "Bri-", "Brightness Down", 0x70),
];

pub const MODIFIER_KEYS: &[&str] = &[
    "LSHFT", "LCTRL", "LALT", "LGUI", "RSHFT", "RCTRL", "RALT", "RGUI",
];

pub const BT_ACTIONS: &[&str] = &[
    "BT_CLR",
    "BT_CLR_ALL",
    "BT_SEL 0",
    "BT_SEL 1",
    "BT_SEL 2",
    "BT_SEL 3",
    "BT_SEL 4",
    "BT_NXT",
    "BT_PRV",
];

pub const OUT_ACTIONS: &[&str] = &["OUT_TOG", "OUT_USB", "OUT_BLE"];

pub const RGB_ACTIONS: &[&str] = &[
    "RGB_TOG", "RGB_EFF", "RGB_EFR", "RGB_BRI", "RGB_BRD", "RGB_HUI", "RGB_HUD", "RGB_SAI",
    "RGB_SAD", "RGB_SPI", "RGB_SPD",
];

/// Normalizes common ZMK keycode aliases to their canonical name in `KEYCODES`.
pub fn canonical_keycode(code: &str) -> &str {
    match code {
        "ENTER" | "RETURN" => "RET",
        "ESCAPE" => "ESC",
        "BACKSPACE" => "BSPC",
        "DELETE" => "DEL",
        "SPC" => "SPACE",
        "LSHIFT" | "LSH" => "LSHFT",
        "RSHIFT" | "RSH" => "RSHFT",
        "LCTL" | "LEFT_CONTROL" => "LCTRL",
        "RCTL" | "RIGHT_CONTROL" => "RCTRL",
        "LCMD" | "LMETA" | "LSUPER" | "LWIN" | "LEFT_GUI" => "LGUI",
        "RCMD" | "RMETA" | "RSUPER" | "RWIN" | "RIGHT_GUI" => "RGUI",
        "LEFT_ALT" => "LALT",
        "RIGHT_ALT" => "RALT",
        "SEMICOLON" => "SEMI",
        "APOS" | "SINGLE_QUOTE" => "SQT",
        "SLASH" => "FSLH",
        "BACKSLASH" => "BSLH",
        "PERIOD" => "DOT",
        "RIGHT_ARROW" => "RIGHT",
        "LEFT_ARROW" => "LEFT",
        "UP_ARROW" => "UP",
        "DOWN_ARROW" => "DOWN",
        "PAGE_UP" => "PG_UP",
        "PAGE_DOWN" => "PG_DN",
        other => other,
    }
}

pub fn lookup_keycode(code: &str) -> Option<&'static KeycodeSpec> {
    let canon = canonical_keycode(code.trim());
    KEYCODES.iter().find(|k| k.code == canon)
}

/// Returns a short display label for a keycode token (handles modifier wrappers like `LS(TAB)`).
pub fn short_keycode_label(code: &str) -> String {
    let trimmed = code.trim();
    if let Some((mods, inner)) = unwrap_mod_expr(trimmed) {
        let mod_str = mods
            .iter()
            .map(|m| match m.as_str() {
                "LS" | "RS" => "S+",
                "LC" | "RC" => "C+",
                "LA" | "RA" => "A+",
                "LG" | "RG" => "G+",
                _ => "",
            })
            .collect::<String>();
        return format!("{mod_str}{}", short_keycode_label(inner));
    }
    if let Some(spec) = lookup_keycode(trimmed) {
        spec.short_label.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Formats a binding into `(primary_legend, optional_secondary_sub_label)` for keycap rendering.
pub fn format_binding_legend(binding: &Binding, doc: &KeymapDoc) -> (String, Option<String>) {
    let beh = binding.behavior.as_str();
    match beh {
        "trans" => ("---".to_string(), None),
        "none" => ("None".to_string(), None),
        "kp" => {
            let key = binding
                .params
                .first()
                .map(|s| short_keycode_label(s))
                .unwrap_or_default();
            (key, None)
        }
        "mt" => {
            let hold = binding
                .params
                .first()
                .map(|s| short_keycode_label(s))
                .unwrap_or_default();
            let tap = binding
                .params
                .get(1)
                .map(|s| short_keycode_label(s))
                .unwrap_or_default();
            (tap, Some(hold))
        }
        "lt" => {
            let layer_tok = binding.params.first().map(String::as_str).unwrap_or("0");
            let hold = doc
                .resolve_layer_index(layer_tok)
                .map(|i| doc.layer_display_label(i))
                .unwrap_or_else(|| layer_tok.to_string());
            let tap = binding
                .params
                .get(1)
                .map(|s| short_keycode_label(s))
                .unwrap_or_default();
            (tap, Some(hold))
        }
        "mo" | "to" | "tog" | "sl" => {
            let layer_tok = binding.params.first().map(String::as_str).unwrap_or("0");
            let label = doc
                .resolve_layer_index(layer_tok)
                .map(|i| doc.layer_display_label(i))
                .unwrap_or_else(|| layer_tok.to_string());
            let sub = match beh {
                "mo" => "MO",
                "to" => "TO",
                "tog" => "TOG",
                "sl" => "SL",
                _ => beh,
            };
            (label, Some(sub.to_string()))
        }
        "sk" => {
            let key = binding
                .params
                .first()
                .map(|s| short_keycode_label(s))
                .unwrap_or_default();
            (key, Some("SK".to_string()))
        }
        "bt" => {
            let action = binding.params.first().map(String::as_str).unwrap_or("");
            match action {
                "BT_CLR" => ("CLR".to_string(), Some("BT".to_string())),
                "BT_CLR_ALL" => ("CLRA".to_string(), Some("BT".to_string())),
                "BT_SEL" => {
                    let n = binding.params.get(1).map(String::as_str).unwrap_or("0");
                    (format!("BT {n}"), Some("SEL".to_string()))
                }
                "BT_NXT" => ("NXT".to_string(), Some("BT".to_string())),
                "BT_PRV" => ("PRV".to_string(), Some("BT".to_string())),
                _ => (action.to_string(), Some("BT".to_string())),
            }
        }
        "out" => {
            let action = binding.params.first().map(String::as_str).unwrap_or("");
            let short = action.strip_prefix("OUT_").unwrap_or(action);
            (short.to_string(), Some("OUT".to_string()))
        }
        "rgb_ug" => {
            let action = binding.params.first().map(String::as_str).unwrap_or("");
            let short = action.strip_prefix("RGB_").unwrap_or(action);
            (short.to_string(), Some("RGB".to_string()))
        }
        "caps_word" => ("CapsW".to_string(), None),
        "key_repeat" => ("Rpt".to_string(), None),
        "studio_unlock" => ("Unlock".to_string(), Some("Studio".to_string())),
        "bootloader" => ("Boot".to_string(), Some("UF2".to_string())),
        "sys_reset" => ("Reset".to_string(), Some("SYS".to_string())),
        _ => {
            // Custom hold-tap (2 params) vs macro / 1-param behavior
            if binding.params.len() == 2 {
                let hold = short_keycode_label(&binding.params[0]);
                let tap = short_keycode_label(&binding.params[1]);
                (tap, Some(hold))
            } else if binding.params.len() == 1 {
                (
                    short_keycode_label(&binding.params[0]),
                    Some(beh.to_string()),
                )
            } else {
                (beh.to_string(), None)
            }
        }
    }
}

/// Unwraps nested modifier calls like `LS(LC(TAB))` -> `(["LS", "LC"], "TAB")`.
fn unwrap_mod_expr(expr: &str) -> Option<(Vec<String>, &str)> {
    let mut mods = Vec::new();
    let mut cur = expr.trim();
    while let Some(open) = cur.find('(') {
        let Some(close) = cur.rfind(')') else { break };
        if close != cur.len() - 1 {
            return None;
        }
        let prefix = cur[..open].trim();
        if matches!(
            prefix,
            "LS" | "LC" | "LA" | "LG" | "RS" | "RC" | "RA" | "RG"
        ) {
            mods.push(prefix.to_string());
            cur = cur[open + 1..close].trim();
        } else {
            break;
        }
    }
    if mods.is_empty() {
        None
    } else {
        Some((mods, cur))
    }
}

/// Encodes a ZMK keycode (including optional `LS(...)` / `LC(...)` wrappers) into ZMK's
/// 32-bit HID usage format: `(mods << 24) | (page << 16) | usage_id`.
pub fn keycode_to_hid_encoded(code: &str) -> Option<u32> {
    let trimmed = code.trim();
    let (mut mod_bits, base) = if let Some((mods, inner)) = unwrap_mod_expr(trimmed) {
        let mut bits = 0u8;
        for m in mods {
            bits |= match m.as_str() {
                "LC" => MOD_LCTL,
                "LS" => MOD_LSFT,
                "LA" => MOD_LALT,
                "LG" => MOD_LGUI,
                "RC" => MOD_RCTL,
                "RS" => MOD_RSFT,
                "RA" => MOD_RALT,
                "RG" => MOD_RGUI,
                _ => 0,
            };
        }
        (bits, inner)
    } else {
        (0u8, trimmed)
    };

    let spec = lookup_keycode(base)?;
    mod_bits |= spec.mods;
    let encoded =
        (u32::from(mod_bits) << 24) | (u32::from(spec.hid_page) << 16) | u32::from(spec.hid_id);
    Some(encoded)
}

/// Decodes ZMK's 32-bit HID usage encoding `(mods << 24) | (page << 16) | usage_id` back
/// into a ZMK keycode expression (e.g. `"A"`, `"EXCL"`, or `"LC(TAB)"`).
pub fn hid_encoded_to_keycode(encoded: u32) -> Option<String> {
    let mods = ((encoded >> 24) & 0xFF) as u8;
    let page = ((encoded >> 16) & 0xFF) as u16;
    let id = (encoded & 0xFFFF) as u16;

    // Prefer exact shifted match first (e.g., LSFT + N1 -> EXCL)
    if let Some(exact) = KEYCODES
        .iter()
        .find(|k| k.hid_page == page && k.hid_id == id && k.mods == mods)
    {
        return Some(exact.code.to_string());
    }

    let base = KEYCODES
        .iter()
        .find(|k| k.hid_page == page && k.hid_id == id && k.mods == 0)?;

    if mods == 0 {
        return Some(base.code.to_string());
    }

    let mut expr = base.code.to_string();
    let pairs: &[(u8, &str)] = &[
        (MOD_RGUI, "RG"),
        (MOD_RALT, "RA"),
        (MOD_RSFT, "RS"),
        (MOD_RCTL, "RC"),
        (MOD_LGUI, "LG"),
        (MOD_LALT, "LA"),
        (MOD_LSFT, "LS"),
        (MOD_LCTL, "LC"),
    ];
    for (bit, name) in pairs {
        if (mods & bit) != 0 {
            expr = format!("{name}({expr})");
        }
    }
    Some(expr)
}
