// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// MultiEditorTabsControl.onDrop and EditorGroupView.doMoveOrCopyEditorAcrossGroups.
#[cfg(test)]
mod tests;
use super::*;
use crate::editor::group::{CloseContext, OpenOptions, Operation};

pub(super) struct Drag {
    source: u64,
    editors: Vec<usize>,
    start: (f32, f32),
    moved: bool,
}

impl App {
    pub(super) fn arm_tab_drag(&mut self, g: usize) {
        let v = &self.views[g];
        let (x, y) = self.mouse;
        if !self
            .panes
            .get(g)
            .is_some_and(|b| x >= b.x && x < b.x + b.w && y >= b.y - 54. && y < b.y - 22.)
        {
            return;
        }
        self.tab_drag = Some(Drag {
            source: v.tabs.id,
            editors: v.tabs.selected_editors().collect(),
            start: self.mouse,
            moved: false,
        });
    }
    pub(super) fn move_tab_pointer(&mut self, x: f32, y: f32) -> bool {
        let Some(d) = &mut self.tab_drag else {
            return false;
        };
        d.moved |= (x - d.start.0).abs() >= 4. || (y - d.start.1).abs() >= 4.;
        true
    }
    fn tab_drop_target(&self) -> Option<(usize, usize, f32)> {
        let (x, y) = self.mouse;
        let (g, b) = self
            .panes
            .iter()
            .enumerate()
            .find(|(_, b)| x >= b.x && x < b.x + b.w && y >= b.y - 54. && y < b.y - 22.)?;
        let view = &self.views[g];
        let right = (b.x + b.w - 54.).max(b.x);
        if x >= right {
            return None;
        }
        let mut left = b.x - view.tab_strip.left;
        for (i, &id) in view.tabs.editors.iter().enumerate() {
            let width = self.tab_width(id);
            if x < left + width {
                let after = x > left + width / 2.;
                return Some((
                    g,
                    i + usize::from(after),
                    (if after { left + width } else { left }).clamp(b.x, right),
                ));
            }
            left += width;
        }
        Some((g, view.tabs.editors.len(), left.min(right)))
    }
    pub(super) fn tab_drop_marker(&self) -> Option<(usize, f32)> {
        self.tab_drag.as_ref().filter(|d| d.moved)?;
        self.tab_drop_target().map(|(g, _, x)| (g, x))
    }
    pub(super) fn release_tab_pointer(&mut self) {
        let Some(drag) = self.tab_drag.take() else {
            return;
        };
        let Some(source) = self.views.iter().position(|v| v.tabs.id == drag.source) else {
            return;
        };
        if !drag.moved {
            if !self.mods.control_key()
                && !self.mods.shift_key()
                && self.views[source].tabs.selection.len() > 1
            {
                let id = self.views[source].doc;
                self.views[source]
                    .tabs
                    .apply(Operation::SetActive(Some(id)));
            }
            return;
        }
        let Some((target, index, _)) = self.tab_drop_target() else {
            return;
        };
        self.drop_editors(
            drag.source,
            drag.editors,
            target,
            index,
            self.mods.control_key(),
        );
    }
    fn drop_editors(
        &mut self,
        source: u64,
        editors: Vec<usize>,
        target: usize,
        mut index: usize,
        copy: bool,
    ) {
        let target_uid = self.views[target].tabs.id;
        for id in editors {
            let Some(s) = self.views.iter().position(|v| v.tabs.id == source) else {
                break;
            };
            let Some(t) = self.views.iter().position(|v| v.tabs.id == target_uid) else {
                break;
            };
            let Some(from) = self.views[s].tabs.index(id) else {
                continue;
            };
            if s == t {
                if from < index {
                    index -= 1;
                }
                if from != index {
                    self.views[s].tab_strip.reveal = true;
                    self.views[s]
                        .tabs
                        .apply(Operation::Move(id, index as isize));
                    self.views[s].tabs.apply(Operation::Pin(id));
                }
            } else {
                // Capture the active source editor's view before the target takes focus.
                let source_view = &self.views[s];
                let state = (source_view.doc == id).then(|| {
                    let m = &self.docs[id].as_ref().unwrap().model;
                    let selection = if s == self.group {
                        m.cursors.clone()
                    } else {
                        source_view
                            .selections
                            .get(&id)
                            .map_or_else(|| m.cursors.clone(), |(_, c)| c.clone())
                    };
                    (
                        m.version,
                        selection,
                        source_view.top,
                        source_view.top_delta,
                        source_view.left,
                        source_view.folds.get(&id).cloned(),
                        source_view.first_positions.get(&id).copied(),
                    )
                });
                self.focus_group(t);
                // Save the current position first when the target already shows this editor.
                self.open_tab(
                    id,
                    OpenOptions {
                        active: true,
                        pinned: true,
                        index: Some(index as isize),
                        ..Default::default()
                    },
                );
                if let Some((version, selection, top, delta, left, folds, first)) = state {
                    let v = &mut self.views[t];
                    v.selections.insert(id, (version, selection));
                    if let Some(first) = first {
                        v.use_first_position(id, first);
                    }
                    v.top = top;
                    v.top_delta = delta;
                    v.left = left;
                    if let Some(f) = folds {
                        v.folds.insert(id, f);
                    }
                    self.restore();
                }
                if !copy {
                    self.remove_tab(s, id, CloseContext::Move);
                }
            }
            index += 1;
        }
        if let Some(g) = self.views.iter().position(|v| v.tabs.id == target_uid) {
            self.focus_group(g);
        }
    }
}
