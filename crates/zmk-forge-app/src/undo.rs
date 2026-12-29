//! Bounded undo/redo snapshot stack for lossless keymap, Kconfig, and `build.yaml` edits.

const MAX_HISTORY: usize = 100;

#[derive(Debug, Clone)]
pub struct HistorySnapshot {
    pub description: String,
    pub keymap_source: Option<String>,
    pub kconfig_source: Option<String>,
    pub build_yaml: Option<String>,
}

#[derive(Debug, Default)]
pub struct UndoStack {
    undo: Vec<HistorySnapshot>,
    redo: Vec<HistorySnapshot>,
}

impl UndoStack {
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    pub fn push(&mut self, snapshot: HistorySnapshot) {
        self.undo.push(snapshot);
        if self.undo.len() > MAX_HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn last_undo_label(&self) -> Option<&str> {
        self.undo.last().map(|s| s.description.as_str())
    }

    pub fn last_redo_label(&self) -> Option<&str> {
        self.redo.last().map(|s| s.description.as_str())
    }

    pub fn undo(&mut self, current: HistorySnapshot) -> Option<HistorySnapshot> {
        let prev = self.undo.pop()?;
        self.redo.push(current);
        Some(prev)
    }

    pub fn redo(&mut self, current: HistorySnapshot) -> Option<HistorySnapshot> {
        let next = self.redo.pop()?;
        self.undo.push(current);
        Some(next)
    }
}
