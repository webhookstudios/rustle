//! Undo and redo snapshot stack for Song edits.

use std::collections::VecDeque;

const MAX_UNDO: usize = 60;

#[derive(Clone, Debug)]
struct Entry<T> {
    label: String,
    state: T,
}

#[derive(Debug)]
pub struct History<T> {
    undo_stack: VecDeque<Entry<T>>,
    redo_stack: Vec<Entry<T>>,
}

impl<T: Clone> Default for History<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> History<T> {
    pub fn new() -> Self {
        Self {
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    /// Record the state *before* applying an edit labeled `label`.
    pub fn push(&mut self, label: impl Into<String>, before: T) {
        if self.undo_stack.len() >= MAX_UNDO {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(Entry {
            label: label.into(),
            state: before,
        });
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo_stack.back().map(|e| e.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo_stack.last().map(|e| e.label.as_str())
    }

    pub fn undo(&mut self, current: T) -> Option<T> {
        let prev = self.undo_stack.pop_back()?;
        self.redo_stack.push(Entry {
            label: prev.label,
            state: current,
        });
        Some(prev.state)
    }

    pub fn redo(&mut self, current: T) -> Option<T> {
        let next = self.redo_stack.pop()?;
        if self.undo_stack.len() >= MAX_UNDO {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(Entry {
            label: next.label,
            state: current,
        });
        Some(next.state)
    }
}
