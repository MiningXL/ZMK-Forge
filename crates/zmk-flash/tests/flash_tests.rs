use std::path::Path;

use zmk_build::BuiltArtifact;
use zmk_core::build_yaml::SplitRole;
use zmk_flash::uf2::{flash_uf2_file, parse_info_uf2};
use zmk_flash::{FlashStepStatus, build_split_flash_plan};

#[test]
fn parses_info_uf2_variants() {
    let nicenano = "\
UF2 Bootloader 0.6.0 lib/nrfx (v2.0.0) lib/tinyusb (0.12.0)
Model: nice!nano
Board-ID: nRF52840-nice-nano-v2
SoftDevice: S140 6.1.1
";
    let parsed = parse_info_uf2(nicenano);
    assert_eq!(parsed.model.as_deref(), Some("nice!nano"));
    assert_eq!(parsed.board_id.as_deref(), Some("nRF52840-nice-nano-v2"));
    assert!(
        parsed
            .bootloader_version
            .as_deref()
            .unwrap()
            .contains("0.6.0")
    );

    let rpi = "\
UF2 Bootloader v3.0
Model: Raspberry Pi RP2
Board-ID: RPI-RP2
";
    let rpi_parsed = parse_info_uf2(rpi);
    assert_eq!(rpi_parsed.model.as_deref(), Some("Raspberry Pi RP2"));
    assert_eq!(rpi_parsed.board_id.as_deref(), Some("RPI-RP2"));
}

#[test]
fn split_flash_plan_orders_reset_left_right() {
    let arts = vec![
        BuiltArtifact {
            target_name: "corne_right".into(),
            path: "/tmp/corne_right.uf2".into(),
            role: SplitRole::Right,
            size_bytes: 1024,
        },
        BuiltArtifact {
            target_name: "settings_reset".into(),
            path: "/tmp/settings_reset.uf2".into(),
            role: SplitRole::SettingsReset,
            size_bytes: 512,
        },
        BuiltArtifact {
            target_name: "corne_left".into(),
            path: "/tmp/corne_left.uf2".into(),
            role: SplitRole::Left,
            size_bytes: 1024,
        },
    ];

    let mut plan = build_split_flash_plan(&arts, true);
    assert_eq!(plan.steps.len(), 3);
    assert_eq!(plan.steps[0].role, SplitRole::SettingsReset);
    assert_eq!(plan.steps[0].status, FlashStepStatus::WaitForBootloader);
    assert_eq!(plan.steps[1].role, SplitRole::Left);
    assert_eq!(plan.steps[2].role, SplitRole::Right);

    plan.advance();
    assert_eq!(plan.steps[0].status, FlashStepStatus::Done);
    assert_eq!(plan.steps[1].status, FlashStepStatus::WaitForBootloader);

    let no_reset = build_split_flash_plan(&arts, false);
    assert_eq!(no_reset.steps.len(), 2);
    assert_eq!(no_reset.steps[0].role, SplitRole::Left);
    assert_eq!(no_reset.steps[1].role, SplitRole::Right);
}

#[test]
fn flashes_uf2_to_synthetic_mount_directory() {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join("zmk-flash-synth");
    let mount = base.join("NICENANO");
    let src = base.join("corne_left.uf2");
    std::fs::create_dir_all(&mount).unwrap();
    std::fs::write(&src, vec![0x42u8; 4096]).unwrap();

    flash_uf2_file(&src, &mount, false, |_| {}).unwrap();
    let copied = std::fs::read(mount.join("corne_left.uf2")).unwrap();
    assert_eq!(copied.len(), 4096);
    assert_eq!(copied[0], 0x42);

    let _ = std::fs::remove_dir_all(&base);
}
