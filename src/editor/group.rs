// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// src/vs/workbench/common/editor/editorGroupModel.ts: openEditor, setActive, doCloseEditor.
mod lifecycle;
pub mod tab_strip;
pub use lifecycle::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT_GROUP: AtomicU64 = AtomicU64::new(1);
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SerializedInput {
    pub id: String,
    pub value: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SerializedGroup {
    pub id: u64,
    pub editors: Vec<SerializedInput>,
    pub mru: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sticky: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
}
#[derive(Clone)]
pub struct EditorGroup {
    pub id: u64,
    pub preview: Option<usize>,
    pub sticky: Option<usize>,
    pub locked: bool,
    pub editors: Vec<usize>,
    pub mru: Vec<usize>,
    pub selection: Vec<usize>,
    pub transient: BTreeSet<usize>,
    pub positioning: OpenPosition,
    pub focus_recent: bool,
}
impl EditorGroup {
    pub fn replace_handle(&mut self, old: usize, new: usize) {
        if old == new || !self.editors.contains(&old) {
            return;
        }
        let sticky = self.editors[..self.sticky_count()]
            .iter()
            .map(|&i| if i == old { new } else { i })
            .collect::<BTreeSet<_>>();
        for list in [&mut self.editors, &mut self.mru, &mut self.selection] {
            let mut seen = BTreeSet::new();
            list.retain_mut(|i| {
                if *i == old {
                    *i = new;
                }
                seen.insert(*i)
            });
        }
        self.sticky = sticky.len().checked_sub(1);
        if self.preview.is_some_and(|i| i == old || i == new) {
            self.preview = None;
        }
        self.transient.remove(&old);
        self.transient.remove(&new);
    }
    pub fn new(id: usize) -> Self {
        Self {
            id: NEXT_GROUP.fetch_add(1, Ordering::Relaxed),
            preview: None,
            sticky: None,
            locked: false,
            editors: vec![id],
            mru: vec![id],
            selection: vec![id],
            transient: Default::default(),
            positioning: OpenPosition::Right,
            focus_recent: true,
        }
    }
    pub fn serialize(
        &self,
        mut serialize: impl FnMut(usize) -> Option<SerializedInput>,
    ) -> SerializedGroup {
        let mut editors = vec![];
        let mut retained = vec![];
        let mut preview = None;
        let mut sticky_count = 0;
        for (i, &id) in self.editors.iter().enumerate() {
            if let Some(input) = serialize(id) {
                if self.preview == Some(id) {
                    preview = Some(editors.len());
                }
                if self.sticky.is_some_and(|s| i <= s) {
                    sticky_count += 1usize;
                }
                editors.push(input);
                retained.push(id);
            }
        }
        let mru = self
            .mru
            .iter()
            .filter_map(|id| retained.iter().position(|v| v == id))
            .collect();
        SerializedGroup {
            id: self.id,
            editors,
            mru,
            preview,
            sticky: sticky_count.checked_sub(1),
            locked: self.locked.then_some(true),
        }
    }
    pub fn deserialize(
        s: &SerializedGroup,
        mut revive: impl FnMut(&SerializedInput) -> Option<usize>,
    ) -> Self {
        NEXT_GROUP.fetch_max(s.id.saturating_add(1), Ordering::Relaxed);
        let entries: Vec<_> = s.editors.iter().map(&mut revive).collect();
        let editors: Vec<_> = entries.iter().flatten().copied().collect();
        let mut mru: Vec<_> = s
            .mru
            .iter()
            .filter_map(|&i| entries.get(i).copied().flatten())
            .collect();
        for &id in &editors {
            if !mru.contains(&id) {
                mru.push(id);
            }
        }
        let preview = s.preview.and_then(|i| entries.get(i).copied().flatten());
        let sticky = s.sticky.and_then(|i| {
            entries
                .iter()
                .take(i.saturating_add(1))
                .flatten()
                .count()
                .checked_sub(1)
        });
        Self {
            id: s.id,
            selection: mru.first().copied().into_iter().collect(),
            editors,
            mru,
            preview,
            sticky,
            locked: s.locked.unwrap_or(false),
            transient: Default::default(),
            positioning: OpenPosition::Right,
            focus_recent: true,
        }
    }
    pub fn active(&self) -> Option<usize> {
        self.selection.first().copied()
    }
    pub fn open(&mut self, id: usize) {
        self.apply(Operation::Open(
            id,
            OpenOptions {
                pinned: true,
                active: true,
                ..Default::default()
            },
        ));
    }
    pub fn close(&mut self, id: usize) -> Option<usize> {
        self.apply(Operation::Close(id, CloseContext::Unknown, true));
        self.active()
    }
}
