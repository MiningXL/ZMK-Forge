//! Lossless Kconfig (`.conf`) parser, patcher, and curated ZMK settings catalog.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum KconfigValue {
    Bool(bool),
    Int(i64),
    Str(String),
}

impl KconfigValue {
    pub fn format_line(&self, key: &str) -> String {
        match self {
            Self::Bool(true) => format!("{key}=y"),
            Self::Bool(false) => format!("# {key} is not set"),
            Self::Int(n) => format!("{key}={n}"),
            Self::Str(s) => format!("{key}=\"{}\"", s.replace('"', "\\\"")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KconfigEntry {
    pub key: String,
    pub value: KconfigValue,
    pub line_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KconfigDoc {
    pub source: String,
    pub entries: Vec<KconfigEntry>,
}

impl KconfigDoc {
    pub fn parse(source: &str) -> Self {
        let mut entries = Vec::new();
        for (idx, line) in source.lines().enumerate() {
            if let Some((key, value)) = parse_kconfig_line(line) {
                entries.push(KconfigEntry {
                    key,
                    value,
                    line_index: idx,
                });
            }
        }
        Self {
            source: source.to_string(),
            entries,
        }
    }

    pub fn get(&self, key: &str) -> Option<&KconfigValue> {
        self.entries
            .iter()
            .rev()
            .find(|e| e.key == key)
            .map(|e| &e.value)
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        match self.get(key) {
            Some(KconfigValue::Bool(b)) => Some(*b),
            _ => None,
        }
    }

    pub fn get_int(&self, key: &str) -> Option<i64> {
        match self.get(key) {
            Some(KconfigValue::Int(n)) => Some(*n),
            _ => None,
        }
    }

    /// Updates an existing `CONFIG_*` line in place (preserving all comments and blank lines),
    /// or appends it cleanly to the end of the file.
    pub fn set(&mut self, key: &str, value: KconfigValue) {
        let formatted = value.format_line(key);
        let trailing_nl = self.source.ends_with('\n');
        let mut lines: Vec<String> = self.source.lines().map(ToString::to_string).collect();

        if let Some(pos) = lines.iter().position(|l| {
            parse_kconfig_line(l)
                .map(|(k, _)| k == key)
                .unwrap_or(false)
        }) {
            lines[pos] = formatted;
        } else {
            if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
                // Keep clean spacing without over-inserting blank lines
            }
            lines.push(formatted);
        }

        let mut updated = lines.join("\n");
        if trailing_nl || !updated.is_empty() {
            updated.push('\n');
        }
        *self = Self::parse(&updated);
    }

    /// Removes a `CONFIG_*` line if present.
    pub fn remove(&mut self, key: &str) {
        let trailing_nl = self.source.ends_with('\n');
        let lines: Vec<String> = self
            .source
            .lines()
            .filter(|l| {
                parse_kconfig_line(l)
                    .map(|(k, _)| k != key)
                    .unwrap_or(true)
            })
            .map(ToString::to_string)
            .collect();
        let mut updated = lines.join("\n");
        if trailing_nl && !updated.is_empty() {
            updated.push('\n');
        }
        *self = Self::parse(&updated);
    }
}

fn parse_kconfig_line(line: &str) -> Option<(String, KconfigValue)> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("# ")
        && let Some(key) = rest.strip_suffix(" is not set")
    {
        let key = key.trim();
        if key.starts_with("CONFIG_") {
            return Some((key.to_string(), KconfigValue::Bool(false)));
        }
    }
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let (key, val) = trimmed.split_once('=')?;
    let key = key.trim();
    if !key.starts_with("CONFIG_") {
        return None;
    }
    let val = val.trim();
    let parsed = match val {
        "y" => KconfigValue::Bool(true),
        "n" => KconfigValue::Bool(false),
        v if v.starts_with('"') && v.ends_with('"') && v.len() >= 2 => {
            KconfigValue::Str(v[1..v.len() - 1].replace("\\\"", "\""))
        }
        v => {
            if let Ok(n) = v.parse::<i64>() {
                KconfigValue::Int(n)
            } else {
                KconfigValue::Str(v.to_string())
            }
        }
    };
    Some((key.to_string(), parsed))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KconfigKind {
    Bool(bool),
    Int { default: i64, min: i64, max: i64 },
    Str(&'static str),
}

#[derive(Debug, Clone)]
pub struct KconfigMeta {
    pub key: &'static str,
    pub category: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub kind: KconfigKind,
}

pub const KCONFIG_CATALOG: &[KconfigMeta] = &[
    // ZMK Studio
    KconfigMeta {
        key: "CONFIG_ZMK_STUDIO",
        category: "ZMK Studio",
        label: "Enable ZMK Studio",
        description: "Allow live keymap editing over USB/BLE without reflashing.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_STUDIO_LOCKING",
        category: "ZMK Studio",
        label: "Require Unlock Key",
        description: "Protect live edits behind the &studio_unlock behavior.",
        kind: KconfigKind::Bool(true),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_STUDIO_LOCK_ON_DISCONNECT",
        category: "ZMK Studio",
        label: "Lock on Disconnect",
        description: "Automatically re-lock Studio when the client disconnects.",
        kind: KconfigKind::Bool(true),
    },
    // Bluetooth & Power
    KconfigMeta {
        key: "CONFIG_BT_CTLR_TX_PWR_PLUS_8",
        category: "Bluetooth & Power",
        label: "Boost TX Power (+8 dBm)",
        description: "Increase Bluetooth radio power for stronger range & split stability.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_BLE_EXPERIMENTAL_CONN",
        category: "Bluetooth & Power",
        label: "Experimental BLE Connections",
        description: "Enable improved Windows/iOS/Linux BLE compatibility tweaks.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_SLEEP",
        category: "Bluetooth & Power",
        label: "Enable Deep Sleep",
        description: "Enter ultra-low-power deep sleep after inactivity.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_IDLE_TIMEOUT",
        category: "Bluetooth & Power",
        label: "Idle Timeout (ms)",
        description: "Milliseconds of inactivity before entering idle state.",
        kind: KconfigKind::Int {
            default: 30_000,
            min: 5_000,
            max: 3_600_000,
        },
    },
    KconfigMeta {
        key: "CONFIG_ZMK_IDLE_SLEEP_TIMEOUT",
        category: "Bluetooth & Power",
        label: "Deep Sleep Timeout (ms)",
        description: "Milliseconds of inactivity before entering deep sleep (e.g. 900000 = 15m).",
        kind: KconfigKind::Int {
            default: 900_000,
            min: 30_000,
            max: 7_200_000,
        },
    },
    KconfigMeta {
        key: "CONFIG_ZMK_PM_SOFT_OFF",
        category: "Bluetooth & Power",
        label: "Enable Soft-Off",
        description: "Allow entering soft-off power state via &soft_off.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_BATTERY_REPORTING",
        category: "Bluetooth & Power",
        label: "Battery Reporting",
        description: "Report battery percentage over BLE BAS.",
        kind: KconfigKind::Bool(true),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_EXT_POWER",
        category: "Bluetooth & Power",
        label: "External Power Control",
        description: "Enable switching external VCC power rail for RGB/OLED.",
        kind: KconfigKind::Bool(false),
    },
    // Split & Matrix
    KconfigMeta {
        key: "CONFIG_ZMK_SPLIT_BLE_CENTRAL_BATTERY_LEVEL_FETCHING",
        category: "Split & Matrix",
        label: "Fetch Peripheral Battery",
        description: "Read peripheral half battery level on the central half.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_SPLIT_BLE_CENTRAL_BATTERY_LEVEL_PROXY",
        category: "Split & Matrix",
        label: "Proxy Peripheral Battery",
        description: "Expose peripheral battery level to the host OS over BLE.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_KSCAN_DEBOUNCE_PRESS_MS",
        category: "Split & Matrix",
        label: "Debounce Press (ms)",
        description: "Switch debounce time on press (eager debounce = 1).",
        kind: KconfigKind::Int {
            default: 5,
            min: 0,
            max: 50,
        },
    },
    KconfigMeta {
        key: "CONFIG_ZMK_KSCAN_DEBOUNCE_RELEASE_MS",
        category: "Split & Matrix",
        label: "Debounce Release (ms)",
        description: "Switch debounce time on release.",
        kind: KconfigKind::Int {
            default: 5,
            min: 0,
            max: 50,
        },
    },
    // RGB & Display
    KconfigMeta {
        key: "CONFIG_ZMK_RGB_UNDERGLOW",
        category: "RGB & Display",
        label: "RGB Underglow",
        description: "Enable WS2812 RGB underglow LED support.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_BACKLIGHT",
        category: "RGB & Display",
        label: "Key Backlight",
        description: "Enable single-color key matrix backlight.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_DISPLAY",
        category: "RGB & Display",
        label: "Enable Display",
        description: "Enable OLED / nice!view / e-paper display output.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_WIDGET_BATTERY_STATUS",
        category: "RGB & Display",
        label: "Battery Status Widget",
        description: "Show battery icon and percentage on display.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_WIDGET_LAYER_STATUS",
        category: "RGB & Display",
        label: "Layer Status Widget",
        description: "Show active layer indicator on display.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_WIDGET_WPM_STATUS",
        category: "RGB & Display",
        label: "WPM Status Widget",
        description: "Show live words-per-minute counter on display.",
        kind: KconfigKind::Bool(false),
    },
    // Input & USB
    KconfigMeta {
        key: "CONFIG_ZMK_POINTING",
        category: "Input & USB",
        label: "Mouse / Pointing Keys",
        description: "Enable mouse movement, click, and scroll behaviors.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_HID_REPORT_TYPE_NKRO",
        category: "Input & USB",
        label: "Enable NKRO",
        description: "Use N-key rollover HID report descriptor.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_USB_LOGGING",
        category: "Input & USB",
        label: "USB Debug Logging",
        description: "Stream Zephyr/ZMK debug logs over USB CDC-ACM serial.",
        kind: KconfigKind::Bool(false),
    },
    KconfigMeta {
        key: "CONFIG_ZMK_KEYBOARD_NAME",
        category: "Input & USB",
        label: "Keyboard Name",
        description: "Custom Bluetooth / USB display name (max 16 chars recommended).",
        kind: KconfigKind::Str("ZMK Keyboard"),
    },
];
