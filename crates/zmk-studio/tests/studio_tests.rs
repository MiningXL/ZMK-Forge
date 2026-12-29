use std::path::PathBuf;
use std::time::{Duration, Instant};

use zmk_core::workspace::ZmkRepo;
use zmk_studio::bridge::export_studio_to_keymap;
use zmk_studio::{StudioCommand, StudioEvent, StudioLockState, StudioWorkerHandle};

fn recv_matching<F, T>(worker: &StudioWorkerHandle, mut pred: F) -> T
where
    F: FnMut(StudioEvent) -> Option<T>,
{
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Some(ev) = worker.try_recv()
            && let Some(val) = pred(ev)
        {
            return val;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for studio event");
}

#[test]
fn mock_studio_worker_flow_and_lossless_export() {
    let worker = StudioWorkerHandle::spawn(None);

    // Connect mock device (starts Locked)
    worker.send(StudioCommand::ConnectMock);
    let snap = recv_matching(&worker, |ev| match ev {
        StudioEvent::Connected(s) => Some(s),
        _ => None,
    });
    assert_eq!(snap.lock_state, StudioLockState::Locked);
    assert_eq!(snap.physical_layouts.len(), 1);
    assert_eq!(snap.physical_layouts[0].keys.len(), 42);

    // Editing while locked returns Locked error
    worker.send(StudioCommand::SetLayerBinding {
        layer_id: 0,
        key_position: 1,
        dts_binding: "&kp X".into(),
    });
    let err = recv_matching(&worker, |ev| match ev {
        StudioEvent::Error(e) => Some(e),
        _ => None,
    });
    assert!(err.to_lowercase().contains("locked"));

    // Unlock and live-edit key 1 to &kp X
    worker.send(StudioCommand::SimulateMockUnlock);
    let unlocked = recv_matching(&worker, |ev| match ev {
        StudioEvent::SnapshotUpdated(s) => Some(s),
        _ => None,
    });
    assert_eq!(unlocked.lock_state, StudioLockState::Unlocked);

    worker.send(StudioCommand::SetLayerBinding {
        layer_id: 0,
        key_position: 1,
        dts_binding: "&kp X".into(),
    });
    let edited = recv_matching(&worker, |ev| match ev {
        StudioEvent::SnapshotUpdated(s) => Some(s),
        _ => None,
    });
    assert!(edited.unsaved_changes);
    assert_eq!(edited.layers[0].bindings[1].display_dts, "&kp X");

    // Save changes to flash
    worker.send(StudioCommand::SaveChanges);
    let saved = recv_matching(&worker, |ev| match ev {
        StudioEvent::SnapshotUpdated(s) => Some(s),
        _ => None,
    });
    assert!(!saved.unsaved_changes);

    // Export into corne-split fixture losslessly
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/corne-split");
    let mut repo = ZmkRepo::open(fixture).unwrap();
    let doc = repo.keymap.as_mut().unwrap();
    let changed = export_studio_to_keymap(&saved, doc).unwrap();
    assert!(changed > 0);
    assert_eq!(doc.layers[0].bindings[1].to_dts(), "&kp X");
    assert!(
        doc.source
            .contains("/* Balanced home-row mods for split ergonomics */")
    );
}
