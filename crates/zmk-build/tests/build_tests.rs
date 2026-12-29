use std::io::{Cursor, Write};
use std::path::Path;

use zmk_build::docker::build_docker_args;
use zmk_build::github::{extract_firmware_from_zip, parse_github_remote};
use zmk_build::local_west::build_west_args;
use zmk_build::strip_ansi;
use zmk_core::build_yaml::{BuildTarget, SplitRole};

#[test]
fn strips_ansi_escape_sequences() {
    let raw = "\x1b[32mBuilding\x1b[0m corne_left \x1b[1;31mOK\x1b[m";
    assert_eq!(strip_ansi(raw), "Building corne_left OK");
}

#[test]
fn parses_github_remote_urls() {
    let ssh = parse_github_remote("git@github.com:alice/zmk-config.git").unwrap();
    assert_eq!(ssh.owner, "alice");
    assert_eq!(ssh.repo, "zmk-config");

    let https = parse_github_remote("https://github.com/bob/my-corne").unwrap();
    assert_eq!(https.owner, "bob");
    assert_eq!(https.repo, "my-corne");

    let ssh_scheme = parse_github_remote("ssh://git@github.com/carol/kb.git").unwrap();
    assert_eq!(ssh_scheme.owner, "carol");
    assert_eq!(ssh_scheme.repo, "kb");

    assert!(parse_github_remote("https://gitlab.com/alice/zmk.git").is_none());
}

#[test]
fn builds_docker_and_west_args_with_studio() {
    let target = BuildTarget {
        board: "nice_nano_v2".into(),
        shield: Some("corne_left".into()),
        snippet: None,
        cmake_args: None,
        artifact_name: Some("corne_left".into()),
    }
    .with_studio_enabled();

    let docker_args = build_docker_args(
        Path::new("/repo"),
        Path::new("/repo/.zmk-forge/artifacts"),
        "zmk-forge-west-cache",
        "zmkfirmware/zmk-build-arm:stable",
        &target,
        true,
    );
    let joined = docker_args.join(" ");
    assert!(joined.contains("zmk-forge-west-cache:/workspace/zmk-app"));
    assert!(joined.contains("-S studio-rpc-usb-uart"));
    assert!(joined.contains("-DCONFIG_ZMK_STUDIO=y"));
    assert!(joined.contains("-p"));

    let west_args = build_west_args(
        Path::new("/repo"),
        Path::new("/repo/.zmk-forge/build/corne_left"),
        &target,
        false,
    );
    assert!(west_args.contains(&"studio-rpc-usb-uart".to_string()));
    assert!(west_args.contains(&"-DSHIELD=corne_left".to_string()));
    assert!(west_args.contains(&"-DCONFIG_ZMK_STUDIO=y".to_string()));
}

#[test]
fn extracts_uf2_files_from_artifact_zip() {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("corne_left-nice_nano_v2-zmk.uf2", opts)
            .unwrap();
        zw.write_all(b"UF2-LEFT").unwrap();
        zw.start_file("corne_right-nice_nano_v2-zmk.uf2", opts)
            .unwrap();
        zw.write_all(b"UF2-RIGHT").unwrap();
        zw.start_file("notes.txt", opts).unwrap();
        zw.write_all(b"ignore me").unwrap();
        zw.finish().unwrap();
    }

    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("zmk-build-zip-test");
    let _ = std::fs::remove_dir_all(&out_dir);
    let artifacts = extract_firmware_from_zip(buf.get_ref(), &out_dir).unwrap();
    assert_eq!(artifacts.len(), 2);
    assert_eq!(artifacts[0].role, SplitRole::Left);
    assert_eq!(artifacts[1].role, SplitRole::Right);
    assert!(artifacts[0].path.is_file());
    let _ = std::fs::remove_dir_all(&out_dir);
}
