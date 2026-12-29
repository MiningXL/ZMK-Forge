//! Right key inspector: behavior dropdown, typed params, searchable keycode grid,
//! "Press Key to Bind" live keyboard capture, and raw binding fallback.

use egui::{Key, RichText, Ui};
use zmk_core::dts::model::Binding;
use zmk_core::keycodes::{
    BT_ACTIONS, KEYCODES, KeyCategory, MODIFIER_KEYS, OUT_ACTIONS, RGB_ACTIONS, STANDARD_BEHAVIORS,
    behavior_spec,
};

use crate::app::ZmkForgeApp;
use crate::theme::AppPalette;

pub fn show(app: &mut ZmkForgeApp, ui: &mut Ui) {
    let pal = AppPalette::for_kind(app.theme);

    egui::Panel::right("inspector_panel")
        .resizable(true)
        .default_size(310.0)
        .min_size(260.0)
        .max_size(460.0)
        .show(ui, |ui| {
            let inner_w = (ui.available_width() - 4.0).max(160.0);
            let Some(key_idx) = app.selected_key else {
                ui.label("Select a key on the canvas to edit its binding.");
                return;
            };

            ui.heading(format!("Key #{key_idx}"));

            let (current_binding, layer_names, custom_phandles) =
                match app.repo.as_ref().and_then(|r| r.keymap.as_ref()) {
                    Some(doc) => {
                        let b = doc
                            .layers
                            .get(app.active_layer)
                            .and_then(|l| l.bindings.get(key_idx))
                            .cloned()
                            .unwrap_or_else(Binding::trans);
                        let layers: Vec<(usize, String)> = doc
                            .layers
                            .iter()
                            .enumerate()
                            .map(|(i, l)| {
                                let val = doc
                                    .layer_define_name(i)
                                    .map(ToString::to_string)
                                    .unwrap_or_else(|| i.to_string());
                                (i, format!("{i}: {} ({val})", l.title()))
                            })
                            .collect();
                        (b, layers, doc.custom_phandles())
                    }
                    None => {
                        ui.label("Open a ZMK repository to start editing.");
                        return;
                    }
                };

            // Press Key to Bind live capture
            let cap_label = if app.capture_next_key {
                "Listening... (Esc cancels)"
            } else {
                "Press Key to Bind"
            };
            if ui
                .add_sized(
                    [inner_w, 28.0],
                    egui::Button::new(RichText::new(cap_label).color(if app.capture_next_key {
                        pal.warning
                    } else {
                        pal.text_primary
                    })),
                )
                .clicked()
            {
                app.capture_next_key = !app.capture_next_key;
            }

            ui.separator();

            // Behavior selector
            let mut next_binding: Option<Binding> = None;
            ui.label(RichText::new("BEHAVIOR").small().color(pal.text_muted));
            let cur_beh = current_binding.behavior.clone();
            egui::ComboBox::from_id_salt("behavior_combo")
                .selected_text(format!("&{cur_beh}"))
                .width((inner_w - 8.0).max(120.0))
                .show_ui(ui, |ui| {
                    for spec in STANDARD_BEHAVIORS {
                        if ui
                            .selectable_label(cur_beh == spec.code, spec.display_name)
                            .on_hover_text(spec.description)
                            .clicked()
                        {
                            next_binding = Some(default_binding_for(spec.code));
                        }
                    }
                    if !custom_phandles.is_empty() {
                        ui.separator();
                        for (ph, kind) in &custom_phandles {
                            if ui
                                .selectable_label(cur_beh == *ph, format!("&{ph} ({kind})"))
                                .clicked()
                            {
                                let params = if kind.contains("Macro") {
                                    vec![]
                                } else {
                                    vec!["LGUI".into(), "A".into()]
                                };
                                next_binding = Some(Binding::new(ph.clone(), params));
                            }
                        }
                    }
                });

            ui.add_space(6.0);

            // Dynamic parameter controls based on behavior
            match cur_beh.as_str() {
                "bt" => {
                    ui.label("Bluetooth Action:");
                    for &act in BT_ACTIONS {
                        let params: Vec<String> =
                            act.split_whitespace().map(ToString::to_string).collect();
                        if ui
                            .selectable_label(current_binding.params == params, act)
                            .clicked()
                        {
                            next_binding = Some(Binding::new("bt", params));
                        }
                    }
                }
                "out" => {
                    ui.label("Output Selection:");
                    for &act in OUT_ACTIONS {
                        if ui
                            .selectable_label(
                                current_binding.params.first().map(String::as_str) == Some(act),
                                act,
                            )
                            .clicked()
                        {
                            next_binding = Some(Binding::new("out", vec![act.to_string()]));
                        }
                    }
                }
                "rgb_ug" => {
                    ui.label("RGB Underglow:");
                    ui.horizontal_wrapped(|ui| {
                        for &act in RGB_ACTIONS {
                            if ui
                                .small_button(act.strip_prefix("RGB_").unwrap_or(act))
                                .clicked()
                            {
                                next_binding = Some(Binding::new("rgb_ug", vec![act.to_string()]));
                            }
                        }
                    });
                }
                "mo" | "to" | "tog" | "sl" => {
                    ui.label("Target Layer:");
                    for (idx, label) in &layer_names {
                        let param = app
                            .repo
                            .as_ref()
                            .and_then(|r| r.keymap.as_ref())
                            .and_then(|d| d.layer_define_name(*idx))
                            .map(ToString::to_string)
                            .unwrap_or_else(|| idx.to_string());
                        if ui
                            .selectable_label(
                                current_binding.params.first().map(String::as_str)
                                    == Some(param.as_str()),
                                label,
                            )
                            .clicked()
                        {
                            next_binding = Some(Binding::new(cur_beh.clone(), vec![param]));
                        }
                    }
                }
                "mt" | "sk" => {
                    ui.label("Modifier:");
                    ui.horizontal_wrapped(|ui| {
                        for &m in MODIFIER_KEYS {
                            let active =
                                current_binding.params.first().map(String::as_str) == Some(m);
                            if ui.selectable_label(active, m).clicked() {
                                let mut params = vec![m.to_string()];
                                if cur_beh == "mt" {
                                    params.push(
                                        current_binding
                                            .params
                                            .get(1)
                                            .cloned()
                                            .unwrap_or_else(|| "SPACE".into()),
                                    );
                                }
                                next_binding = Some(Binding::new(cur_beh.clone(), params));
                            }
                        }
                    });
                }
                "lt" => {
                    ui.label("Hold Layer:");
                    ui.horizontal_wrapped(|ui| {
                        for (idx, _) in &layer_names {
                            let param = app
                                .repo
                                .as_ref()
                                .and_then(|r| r.keymap.as_ref())
                                .and_then(|d| d.layer_define_name(*idx))
                                .map(ToString::to_string)
                                .unwrap_or_else(|| idx.to_string());
                            if ui.small_button(&param).clicked() {
                                let tap = current_binding
                                    .params
                                    .get(1)
                                    .cloned()
                                    .unwrap_or_else(|| "SPACE".into());
                                next_binding = Some(Binding::new("lt", vec![param, tap]));
                            }
                        }
                    });
                }
                _ => {}
            }

            // Keycode palette for behaviors accepting a keycode param
            let wants_keycode = matches!(cur_beh.as_str(), "kp" | "mt" | "lt")
                || behavior_spec(&cur_beh).is_none() && current_binding.params.len() >= 2;
            if wants_keycode {
                ui.separator();
                ui.label(
                    RichText::new("KEYCODE PALETTE")
                        .small()
                        .color(pal.text_muted),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut app.keycode_search)
                        .desired_width((inner_w - 8.0).max(120.0)),
                )
                .on_hover_text("Filter keycodes (e.g. space, f12, vol)");

                ui.horizontal_wrapped(|ui| {
                    for (ci, cat) in KeyCategory::ALL.iter().enumerate() {
                        if ui
                            .selectable_label(app.keycode_category_idx == ci, cat.label())
                            .clicked()
                        {
                            app.keycode_category_idx = ci;
                        }
                    }
                });

                let search = app.keycode_search.trim().to_ascii_lowercase();
                let selected_cat = KeyCategory::ALL[app.keycode_category_idx];
                egui::ScrollArea::vertical()
                    .id_salt("keycode_grid_scroll")
                    .max_height(260.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for spec in KEYCODES {
                                let matches = if search.is_empty() {
                                    spec.category == selected_cat
                                } else {
                                    spec.code.to_ascii_lowercase().contains(&search)
                                        || spec.display_name.to_ascii_lowercase().contains(&search)
                                };
                                if !matches {
                                    continue;
                                }
                                if ui
                                    .button(spec.short_label)
                                    .on_hover_text(format!("{} ({})", spec.display_name, spec.code))
                                    .clicked()
                                {
                                    next_binding = Some(match cur_beh.as_str() {
                                        "kp" => Binding::kp(spec.code),
                                        "mt" | "lt" => {
                                            let first = current_binding
                                                .params
                                                .first()
                                                .cloned()
                                                .unwrap_or_else(|| "LSHFT".into());
                                            Binding::new(
                                                cur_beh.clone(),
                                                vec![first, spec.code.into()],
                                            )
                                        }
                                        _ => {
                                            let first = current_binding
                                                .params
                                                .first()
                                                .cloned()
                                                .unwrap_or_else(|| "LGUI".into());
                                            Binding::new(
                                                cur_beh.clone(),
                                                vec![first, spec.code.into()],
                                            )
                                        }
                                    });
                                }
                            }
                        });
                    });
            }

            // Raw binding override
            ui.separator();
            ui.label(RichText::new("RAW BINDING").small().color(pal.text_muted));
            ui.horizontal(|ui| {
                let btn_w = 56.0;
                let gap = ui.spacing().item_spacing.x;
                let edit_w = (inner_w - btn_w - gap - 6.0).max(80.0);
                ui.add(
                    egui::TextEdit::singleline(&mut app.raw_binding_draft)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(edit_w),
                );
                if ui
                    .add_sized([btn_w, 22.0], egui::Button::new("Apply"))
                    .clicked()
                {
                    next_binding = Some(Binding::from_raw(&app.raw_binding_draft));
                }
            });

            if let Some(b) = next_binding {
                app.apply_binding_to_selected(b);
            }
        });
}

fn default_binding_for(code: &str) -> Binding {
    match code {
        "kp" => Binding::kp("A"),
        "mt" => Binding::new("mt", vec!["LSHFT".into(), "SPACE".into()]),
        "lt" => Binding::new("lt", vec!["1".into(), "SPACE".into()]),
        "mo" | "to" | "tog" | "sl" => Binding::new(code, vec!["1".into()]),
        "sk" => Binding::new("sk", vec!["LSHFT".into()]),
        "bt" => Binding::new("bt", vec!["BT_SEL".into(), "0".into()]),
        "out" => Binding::new("out", vec!["OUT_TOG".into()]),
        "rgb_ug" => Binding::new("rgb_ug", vec!["RGB_TOG".into()]),
        "ext_power" => Binding::new("ext_power", vec!["EP_TOG".into()]),
        "mkp" => Binding::new("mkp", vec!["LCLK".into()]),
        "mmv" => Binding::new("mmv", vec!["MOVE_UP".into()]),
        "msc" => Binding::new("msc", vec!["SCRL_UP".into()]),
        other => Binding::new(other, vec![]),
    }
}

/// Captures the next physical key press into a ZMK keycode string.
pub fn capture_egui_key(ctx: &egui::Context) -> Option<String> {
    let mut result = None;
    ctx.input(|i| {
        for ev in &i.events {
            if let egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                ..
            } = ev
            {
                if *key == Key::Escape {
                    result = Some("__ESC_CANCEL__".to_string());
                    break;
                }
                if let Some(code) = egui_key_to_zmk(*key) {
                    result = Some(code.to_string());
                    break;
                }
            }
        }
    });
    result
}

fn egui_key_to_zmk(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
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
        Key::ArrowUp => "UP",
        Key::ArrowDown => "DOWN",
        Key::ArrowLeft => "LEFT",
        Key::ArrowRight => "RIGHT",
        Key::Enter => "RET",
        Key::Space => "SPACE",
        Key::Tab => "TAB",
        Key::Backspace => "BSPC",
        Key::Delete => "DEL",
        Key::Insert => "INS",
        Key::Home => "HOME",
        Key::End => "END",
        Key::PageUp => "PG_UP",
        Key::PageDown => "PG_DN",
        Key::Minus => "MINUS",
        Key::Equals => "EQUAL",
        Key::OpenBracket => "LBKT",
        Key::CloseBracket => "RBKT",
        Key::Backslash => "BSLH",
        Key::Semicolon => "SEMI",
        Key::Quote => "SQT",
        Key::Backtick => "GRAVE",
        Key::Comma => "COMMA",
        Key::Period => "DOT",
        Key::Slash => "FSLH",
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
        _ => return None,
    })
}
