use std::path::PathBuf;

use zmk_core::build_yaml::{BuildMatrix, SplitRole};
use zmk_core::dts::model::{Binding, Combo, CustomBehavior, CustomBehaviorKind, MacroDef};
use zmk_core::dts::{generate_keymap, parse_keymap};
use zmk_core::kconfig::{KconfigDoc, KconfigValue};
use zmk_core::keycodes::{format_binding_legend, hid_encoded_to_keycode, keycode_to_hid_encoded};
use zmk_core::layout::{
    LayoutSource, dtsi::parse_physical_layout_dtsi, info_json::parse_info_json, resolve_layout,
};
use zmk_core::validation::validate_repo;
use zmk_core::workspace::ZmkRepo;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}

#[test]
fn parses_corne_fixture_and_preserves_comments_losslessly() {
    let repo = ZmkRepo::open(fixture_path("corne-split")).expect("open corne fixture");
    let mut doc = repo.keymap.expect("keymap loaded");

    assert_eq!(doc.layers.len(), 4);
    assert_eq!(doc.layers[0].title(), "Base");
    assert_eq!(doc.layers[0].bindings.len(), 42);
    assert_eq!(doc.layers[1].bindings.len(), 42);
    assert_eq!(doc.layers[2].bindings.len(), 42);
    assert_eq!(doc.layers[3].bindings.len(), 42);
    assert_eq!(doc.combos.len(), 2);
    assert_eq!(doc.macros.len(), 1);
    assert_eq!(doc.behaviors.len(), 1);
    assert_eq!(doc.conditional_layers.len(), 1);

    // Check #define resolution
    assert_eq!(doc.resolve_layer_index("BASE"), Some(0));
    assert_eq!(doc.resolve_layer_index("LOWER"), Some(1));
    assert_eq!(doc.resolve_layer_index("RAISE"), Some(2));
    assert_eq!(doc.resolve_layer_index("ADJUST"), Some(3));

    // Check home-row-mod binding parsed accurately
    assert_eq!(doc.layers[0].bindings[13].behavior, "hrm");
    assert_eq!(doc.layers[0].bindings[13].params, vec!["LGUI", "A"]);

    // Mutate one binding in place
    let original_comment = "/* Balanced home-row mods for split ergonomics */";
    let original_esc_comment = "// Q + W on base layer triggers Escape";
    assert!(doc.source.contains(original_comment));
    assert!(doc.source.contains(original_esc_comment));

    doc.set_binding(0, 1, &Binding::kp("W")).unwrap();
    assert_eq!(doc.layers[0].bindings[1].to_dts(), "&kp W");
    assert!(doc.source.contains(original_comment));
    assert!(doc.source.contains(original_esc_comment));
    assert!(doc.source.contains("#include <dt-bindings/zmk/bt.h>"));
    assert!(doc.source.contains("#define ADJUST 3"));

    // Add combo, macro, and custom behavior
    doc.upsert_combo(
        None,
        &Combo {
            name: "combo_tab".into(),
            key_positions: vec![13, 14],
            binding: Binding::kp("TAB"),
            timeout_ms: Some(35),
            layers: Some(vec!["BASE".into()]),
            require_prior_idle_ms: None,
            span: Default::default(),
        },
    )
    .unwrap();
    assert_eq!(doc.combos.len(), 3);
    assert_eq!(doc.combos[2].name, "combo_tab");

    doc.upsert_macro(
        None,
        &MacroDef {
            label: Some("macro_hi".into()),
            name: "macro_hi".into(),
            binding_cells: 0,
            wait_ms: Some(10),
            tap_ms: Some(10),
            bindings: vec![Binding::kp("H"), Binding::kp("I")],
            span: Default::default(),
        },
    )
    .unwrap();
    assert_eq!(doc.macros.len(), 2);

    doc.upsert_behavior(
        None,
        &CustomBehavior {
            label: Some("td_esc".into()),
            name: "td_esc".into(),
            kind: CustomBehaviorKind::TapDance,
            compatible: "zmk,behavior-tap-dance".into(),
            binding_cells: 0,
            flavor: None,
            tapping_term_ms: Some(200),
            quick_tap_ms: None,
            require_prior_idle_ms: None,
            hold_trigger_key_positions: vec![],
            bindings: vec![Binding::kp("ESC"), Binding::kp("CAPS")],
            mods: None,
            keep_mods: None,
            span: Default::default(),
        },
    )
    .unwrap();
    assert_eq!(doc.behaviors.len(), 2);
    assert!(doc.source.contains(original_comment));
    assert!(doc.diagnostics.is_empty());
}

#[test]
fn generate_keymap_round_trips() {
    let repo = ZmkRepo::open(fixture_path("corne-split")).unwrap();
    let doc = repo.keymap.unwrap();
    let generated = generate_keymap(&doc);
    let reparsed = parse_keymap(&generated);
    assert_eq!(reparsed.layers.len(), doc.layers.len());
    assert_eq!(reparsed.combos.len(), doc.combos.len());
    assert_eq!(reparsed.macros.len(), doc.macros.len());
    assert_eq!(reparsed.behaviors.len(), doc.behaviors.len());
    assert!(reparsed.diagnostics.is_empty());
}

#[test]
fn kconfig_preserves_comments_and_updates_values() {
    let input = "# Header comment\nCONFIG_ZMK_SLEEP=y\n# CONFIG_ZMK_RGB_UNDERGLOW is not set\nCONFIG_ZMK_IDLE_TIMEOUT=30000\n";
    let mut doc = KconfigDoc::parse(input);
    assert_eq!(doc.get_bool("CONFIG_ZMK_SLEEP"), Some(true));
    assert_eq!(doc.get_bool("CONFIG_ZMK_RGB_UNDERGLOW"), Some(false));
    assert_eq!(doc.get_int("CONFIG_ZMK_IDLE_TIMEOUT"), Some(30000));

    doc.set("CONFIG_ZMK_RGB_UNDERGLOW", KconfigValue::Bool(true));
    doc.set("CONFIG_ZMK_IDLE_TIMEOUT", KconfigValue::Int(60000));
    doc.set("CONFIG_ZMK_STUDIO", KconfigValue::Bool(true));

    assert!(doc.source.contains("# Header comment"));
    assert!(doc.source.contains("CONFIG_ZMK_RGB_UNDERGLOW=y"));
    assert!(doc.source.contains("CONFIG_ZMK_IDLE_TIMEOUT=60000"));
    assert!(doc.source.contains("CONFIG_ZMK_STUDIO=y"));
}

#[test]
fn build_yaml_detects_split_roles_and_injects_studio() {
    let yaml = std::fs::read_to_string(fixture_path("corne-split").join("build.yaml")).unwrap();
    let matrix = BuildMatrix::parse(&yaml).unwrap();
    assert_eq!(matrix.include.len(), 3);
    assert_eq!(matrix.include[0].detect_split_role(), SplitRole::Left);
    assert_eq!(matrix.include[1].detect_split_role(), SplitRole::Right);
    assert_eq!(
        matrix.include[2].detect_split_role(),
        SplitRole::SettingsReset
    );

    let with_studio = matrix.include[0].with_studio_enabled();
    assert!(
        with_studio
            .snippet
            .as_deref()
            .unwrap()
            .contains("studio-rpc-usb-uart")
    );
    assert!(
        with_studio
            .cmake_args
            .as_deref()
            .unwrap()
            .contains("-DCONFIG_ZMK_STUDIO=y")
    );

    // settings_reset should remain unchanged
    let reset_studio = matrix.include[2].with_studio_enabled();
    assert!(reset_studio.snippet.is_none());
}

#[test]
fn parses_dtsi_and_info_json_physical_layouts() {
    let dtsi_src = r#"
    / {
        physical_layout0: physical_layout_0 {
            compatible = "zmk,physical-layout";
            display-name = "Test Layout";
            keys = <
                &key_physical_attrs 100 100 0 0 0 0 0
                &key_physical_attrs 150 100 125 50 (-1500) 125 50
            >;
        };
    };
    "#;
    let layout = parse_physical_layout_dtsi(dtsi_src, "test.dtsi").expect("parse dtsi");
    assert_eq!(layout.keys.len(), 2);
    assert!((layout.keys[1].w - 1.5).abs() < 0.001);
    assert!((layout.keys[1].x - 1.25).abs() < 0.001);
    assert!((layout.keys[1].y - 0.5).abs() < 0.001);
    assert!((layout.keys[1].r_deg - (-15.0)).abs() < 0.001);

    // Hit testing works on rotated keys
    let (cx, cy) = layout.keys[1].center();
    assert!(layout.keys[1].contains_point(cx, cy));

    // info.json on ansi-60 fixture
    let info_src =
        std::fs::read_to_string(fixture_path("ansi-60").join("config/info.json")).unwrap();
    let info_layout = parse_info_json(&info_src, "info.json").expect("parse info.json");
    assert_eq!(info_layout.keys.len(), 61);

    // Multi-source resolver prioritizes local DTSI for ansi-60 and Corne preset for corne-split
    let ansi_repo = ZmkRepo::open(fixture_path("ansi-60")).unwrap();
    let ansi_resolved = resolve_layout(None, Some(&ansi_repo), 61, None, 12, false);
    assert!(matches!(ansi_resolved.source, LayoutSource::LocalDtsi(_)));
    assert_eq!(ansi_resolved.keys.len(), 61);

    let corne_repo = ZmkRepo::open(fixture_path("corne-split")).unwrap();
    let corne_resolved = resolve_layout(None, Some(&corne_repo), 42, None, 12, false);
    assert!(matches!(
        corne_resolved.source,
        LayoutSource::BuiltInPreset(_)
    ));
    assert_eq!(corne_resolved.keys.len(), 42);
}

#[test]
fn validation_passes_fixtures_and_catches_errors() {
    let repo = ZmkRepo::open(fixture_path("corne-split")).unwrap();
    let layout = resolve_layout(None, Some(&repo), 42, None, 12, false);
    let diags = validate_repo(&repo, &layout);
    assert!(diags.is_empty(), "expected clean fixture, got: {diags:?}");

    let mut bad_repo = repo.clone();
    let doc = bad_repo.keymap.as_mut().unwrap();
    doc.set_binding(0, 0, &Binding::new("mo", vec!["99".into()]))
        .unwrap();
    let bad_diags = validate_repo(&bad_repo, &layout);
    assert!(bad_diags.iter().any(|d| d.message.contains("layer 99")));
}

#[test]
fn hid_encoding_and_legends_round_trip() {
    let a = keycode_to_hid_encoded("A").unwrap();
    assert_eq!(a, 0x0007_0004);
    assert_eq!(hid_encoded_to_keycode(a).as_deref(), Some("A"));

    let excl = keycode_to_hid_encoded("EXCL").unwrap();
    assert_eq!(hid_encoded_to_keycode(excl).as_deref(), Some("EXCL"));

    let ctrl_tab = keycode_to_hid_encoded("LC(TAB)").unwrap();
    assert_eq!(hid_encoded_to_keycode(ctrl_tab).as_deref(), Some("LC(TAB)"));

    let doc = parse_keymap(
        "#define LOWER 1\n/ { keymap { compatible = \"zmk,keymap\"; l0 { display-name = \"Base\"; bindings = <&kp A &mo LOWER>; }; l1 { display-name = \"Lower\"; bindings = <&trans &none>; }; }; };",
    );
    assert_eq!(
        format_binding_legend(&doc.layers[0].bindings[0], &doc),
        ("A".to_string(), None)
    );
    assert_eq!(
        format_binding_legend(&doc.layers[0].bindings[1], &doc),
        ("Lower".to_string(), Some("MO".to_string()))
    );
}

#[test]
fn all_builtin_presets_have_no_overlapping_keys() {
    use zmk_core::layout::presets::{PRESET_LIST, preset_by_id};

    fn polygons_overlap(a: &[(f32, f32); 4], b: &[(f32, f32); 4], eps: f32) -> bool {
        for poly in [a, b] {
            for i in 0..4 {
                let p1 = poly[i];
                let p2 = poly[(i + 1) % 4];
                let ax = -(p2.1 - p1.1);
                let ay = p2.0 - p1.0;
                let (mut min_a, mut max_a) = (f32::INFINITY, f32::NEG_INFINITY);
                let (mut min_b, mut max_b) = (f32::INFINITY, f32::NEG_INFINITY);
                for p in a {
                    let proj = p.0 * ax + p.1 * ay;
                    min_a = min_a.min(proj);
                    max_a = max_a.max(proj);
                }
                for p in b {
                    let proj = p.0 * ax + p.1 * ay;
                    min_b = min_b.min(proj);
                    max_b = max_b.max(proj);
                }
                if max_a <= min_b + eps || max_b <= min_a + eps {
                    return false;
                }
            }
        }
        true
    }

    for &(id, _) in PRESET_LIST {
        let layout = preset_by_id(id).expect("preset exists");
        let polys: Vec<_> = layout.keys.iter().map(|k| k.corners()).collect();
        for i in 0..polys.len() {
            for j in (i + 1)..polys.len() {
                assert!(
                    !polygons_overlap(&polys[i], &polys[j], 1e-3),
                    "preset '{id}' has overlapping keys {i} and {j}"
                );
            }
        }
    }
}
