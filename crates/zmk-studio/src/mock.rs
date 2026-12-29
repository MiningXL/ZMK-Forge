//! In-memory mock ZMK Studio device (42-key Corne) for deterministic testing and UI previews.

use zmk_core::layout::presets::corne_42;

use crate::{
    StudioBehaviorMeta, StudioBinding, StudioError, StudioLayer, StudioLockState, StudioSnapshot,
    StudioTransportKind,
};

pub struct MockStudioDevice {
    saved_layers: Vec<StudioLayer>,
    working_layers: Vec<StudioLayer>,
    behaviors: Vec<StudioBehaviorMeta>,
    lock_state: StudioLockState,
    unsaved_changes: bool,
    active_layout_index: usize,
}

impl MockStudioDevice {
    pub fn new_corne() -> Self {
        let behaviors = vec![
            StudioBehaviorMeta {
                id: 0,
                display_name: "Key Press".into(),
            },
            StudioBehaviorMeta {
                id: 1,
                display_name: "Mod-Tap".into(),
            },
            StudioBehaviorMeta {
                id: 2,
                display_name: "Layer-Tap".into(),
            },
            StudioBehaviorMeta {
                id: 3,
                display_name: "Momentary Layer".into(),
            },
            StudioBehaviorMeta {
                id: 4,
                display_name: "Transparent".into(),
            },
            StudioBehaviorMeta {
                id: 5,
                display_name: "None".into(),
            },
            StudioBehaviorMeta {
                id: 6,
                display_name: "Studio Unlock".into(),
            },
        ];

        let base_keys = [
            "&kp TAB",
            "&kp Q",
            "&kp W",
            "&kp E",
            "&kp R",
            "&kp T",
            "&kp Y",
            "&kp U",
            "&kp I",
            "&kp O",
            "&kp P",
            "&kp BSPC",
            "&kp LCTRL",
            "&kp A",
            "&kp S",
            "&kp D",
            "&kp F",
            "&kp G",
            "&kp H",
            "&kp J",
            "&kp K",
            "&kp L",
            "&kp SEMI",
            "&kp SQT",
            "&kp LSHFT",
            "&kp Z",
            "&kp X",
            "&kp C",
            "&kp V",
            "&kp B",
            "&kp N",
            "&kp M",
            "&kp COMMA",
            "&kp DOT",
            "&kp FSLH",
            "&kp ESC",
            "&kp LGUI",
            "&mo 1",
            "&kp SPACE",
            "&kp RET",
            "&mo 2",
            "&kp RALT",
        ];

        let layer0 = StudioLayer {
            id: 0,
            name: "Base".into(),
            bindings: base_keys
                .iter()
                .map(|d| StudioBinding {
                    behavior_id: 0,
                    param1: 0,
                    param2: 0,
                    display_dts: (*d).to_string(),
                })
                .collect(),
        };

        let mut l1_bindings: Vec<StudioBinding> = (0..42)
            .map(|_| StudioBinding {
                behavior_id: 4,
                param1: 0,
                param2: 0,
                display_dts: "&trans".into(),
            })
            .collect();
        for (i, code) in ["N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8", "N9", "N0"]
            .iter()
            .enumerate()
        {
            l1_bindings[1 + i] = StudioBinding {
                behavior_id: 0,
                param1: 0,
                param2: 0,
                display_dts: format!("&kp {code}"),
            };
        }
        let layer1 = StudioLayer {
            id: 1,
            name: "Lower".into(),
            bindings: l1_bindings,
        };

        let mut l2_bindings: Vec<StudioBinding> = (0..42)
            .map(|_| StudioBinding {
                behavior_id: 4,
                param1: 0,
                param2: 0,
                display_dts: "&trans".into(),
            })
            .collect();
        l2_bindings[11].display_dts = "&studio_unlock".into();
        let layer2 = StudioLayer {
            id: 2,
            name: "Raise".into(),
            bindings: l2_bindings,
        };

        let layers = vec![layer0, layer1, layer2];
        Self {
            saved_layers: layers.clone(),
            working_layers: layers,
            behaviors,
            lock_state: StudioLockState::Locked,
            unsaved_changes: false,
            active_layout_index: 0,
        }
    }

    pub fn unlock(&mut self) {
        self.lock_state = StudioLockState::Unlocked;
    }

    pub fn snapshot(&self) -> StudioSnapshot {
        let mut layout = corne_42();
        layout.source = zmk_core::layout::LayoutSource::ZmkStudio;
        StudioSnapshot {
            device_name: "Corne (Mock Studio)".into(),
            transport: StudioTransportKind::Mock,
            lock_state: self.lock_state,
            unsaved_changes: self.unsaved_changes,
            physical_layouts: vec![layout],
            active_layout_index: self.active_layout_index,
            layers: self.working_layers.clone(),
            behaviors: self.behaviors.clone(),
        }
    }

    pub fn set_layer_binding(
        &mut self,
        layer_id: u32,
        key_position: usize,
        dts_binding: &str,
    ) -> Result<(), StudioError> {
        if self.lock_state != StudioLockState::Unlocked {
            return Err(StudioError::Locked);
        }
        let layer = self
            .working_layers
            .iter_mut()
            .find(|l| l.id == layer_id)
            .ok_or_else(|| StudioError::Rpc(format!("layer {layer_id} not found")))?;
        let slot = layer
            .bindings
            .get_mut(key_position)
            .ok_or_else(|| StudioError::Rpc(format!("key position {key_position} out of range")))?;
        slot.display_dts = dts_binding.trim().to_string();
        self.unsaved_changes = true;
        Ok(())
    }

    pub fn set_active_layout(&mut self, index: usize) -> Result<(), StudioError> {
        if self.lock_state != StudioLockState::Unlocked {
            return Err(StudioError::Locked);
        }
        if index != 0 {
            return Err(StudioError::Rpc("layout index out of range".into()));
        }
        self.active_layout_index = index;
        Ok(())
    }

    pub fn save_changes(&mut self) -> Result<(), StudioError> {
        if self.lock_state != StudioLockState::Unlocked {
            return Err(StudioError::Locked);
        }
        self.saved_layers = self.working_layers.clone();
        self.unsaved_changes = false;
        Ok(())
    }

    pub fn discard_changes(&mut self) -> Result<(), StudioError> {
        self.working_layers = self.saved_layers.clone();
        self.unsaved_changes = false;
        Ok(())
    }

    pub fn reset_settings(&mut self) -> Result<(), StudioError> {
        if self.lock_state != StudioLockState::Unlocked {
            return Err(StudioError::Locked);
        }
        *self = Self::new_corne();
        self.lock_state = StudioLockState::Unlocked;
        Ok(())
    }
}
