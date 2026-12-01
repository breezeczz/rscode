// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// editorCommands.ts, editorActions.ts, editorGroupFinder.ts and multiEditorTabsControl.ts.
use super::*;
use crate::editor::group::Operation;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TabCommand {
    Keep,
    Pin,
    Unpin,
    TogglePreview,
    Lock(Option<bool>),
    MoveLeft,
    MoveRight,
    MoveFirst,
    MoveLast,
    Previous,
    Next,
    First,
    Last,
    ClosePinned,
    CloseSaved,
    CloseOthers,
    CloseRight,
    CloseAll,
}
use TabCommand::*;
pub(super) const COMMANDS: &[(TabCommand, &str, &str)] = &[
    (Keep, "Keep Editor", "workbench.action.keepEditor"),
    (Pin, "Pin Editor", "workbench.action.pinEditor"),
    (Unpin, "Unpin Editor", "workbench.action.unpinEditor"),
    (
        TogglePreview,
        "Toggle Preview Editors",
        "workbench.action.toggleKeepEditors",
    ),
    (
        Lock(None),
        "Toggle Editor Group Lock",
        "workbench.action.toggleEditorGroupLock",
    ),
    (
        Lock(Some(true)),
        "Lock Editor Group",
        "workbench.action.lockEditorGroup",
    ),
    (
        Lock(Some(false)),
        "Unlock Editor Group",
        "workbench.action.unlockEditorGroup",
    ),
    (
        MoveFirst,
        "Move Editor to Start",
        "workbench.action.moveEditorToStart",
    ),
    (
        MoveLast,
        "Move Editor to End",
        "workbench.action.moveEditorToEnd",
    ),
    (
        MoveLeft,
        "Move Editor Left",
        "workbench.action.moveEditorLeftInGroup",
    ),
    (
        MoveRight,
        "Move Editor Right",
        "workbench.action.moveEditorRightInGroup",
    ),
    (
        Previous,
        "Open Previous Editor in Group",
        "workbench.action.previousEditorInGroup",
    ),
    (
        Next,
        "Open Next Editor in Group",
        "workbench.action.nextEditorInGroup",
    ),
    (
        First,
        "Open First Editor in Group",
        "workbench.action.firstEditorInGroup",
    ),
    (
        Last,
        "Open Last Editor in Group",
        "workbench.action.lastEditorInGroup",
    ),
    (
        ClosePinned,
        "Close Editor (Including Pinned)",
        "workbench.action.closeActivePinnedEditor",
    ),
    (
        CloseSaved,
        "Close Saved Editors in Group",
        "workbench.action.closeUnmodifiedEditors",
    ),
    (
        CloseOthers,
        "Close Other Editors in Group",
        "workbench.action.closeOtherEditors",
    ),
    (
        CloseRight,
        "Close Editors to the Right in Group",
        "workbench.action.closeEditorsToTheRight",
    ),
    (
        CloseAll,
        "Close All Editors in Group",
        "workbench.action.closeEditorsInGroup",
    ),
];
impl App {
    pub(super) fn tab_command(&mut self, cmd: TabCommand) {
        self.tab_command_for(cmd, None);
    }
    pub(super) fn tab_command_for(&mut self, cmd: TabCommand, target: Option<usize>) {
        let g = self.group;
        let id = self.id();
        if matches!(
            cmd,
            Pin | Unpin | MoveFirst | MoveLast | MoveLeft | MoveRight
        ) {
            self.views[g].tab_strip.reveal = true;
        }
        let t = &mut self.views[g].tabs;
        let mut selected: Vec<_> = if let Some(target) = target.filter(|e| !t.selection.contains(e))
        {
            vec![target]
        } else {
            t.selected_editors().collect()
        };
        match cmd {
            Keep | Pin | Unpin => {
                for id in selected {
                    t.apply(match cmd {
                        Keep => Operation::Pin(id),
                        Pin => Operation::Stick(id),
                        _ => Operation::Unstick(id),
                    });
                }
            }
            TogglePreview => {
                self.preview_disabled = !self.preview_disabled;
                if self.preview_disabled {
                    for v in &mut self.views {
                        if let Some(id) = v.tabs.preview {
                            v.tabs.apply(Operation::Pin(id));
                        }
                    }
                }
            }
            Lock(state) => {
                t.apply(Operation::Lock(state.unwrap_or(!t.locked)));
            }
            MoveLeft | MoveRight | MoveFirst | MoveLast => {
                if matches!(cmd, MoveFirst | MoveRight) {
                    selected.reverse();
                }
                for id in selected {
                    let from = t.index(id).unwrap();
                    let end = t.editors.len() - 1;
                    let to = match cmd {
                        MoveLeft => from.saturating_sub(1),
                        MoveRight => (from + 1).min(end),
                        MoveFirst => 0,
                        _ => end,
                    };
                    if from != to {
                        t.apply(Operation::Move(id, to as isize));
                        t.apply(Operation::Pin(id));
                    }
                }
            }
            Next | Previous | First | Last => {
                let n = t.editors.len();
                let i = t.index(id).unwrap();
                let to = match cmd {
                    Next => (i + 1) % n,
                    Previous => (i + n - 1) % n,
                    First => 0,
                    _ => n - 1,
                };
                let dest = t.editors[to];
                self.activate(dest);
            }
            ClosePinned => self.close_tabs(selected),
            CloseSaved | CloseOthers | CloseRight | CloseAll => {
                if cmd == CloseOthers {
                    for &e in &selected {
                        t.apply(Operation::Pin(e));
                    }
                }
                if cmd == CloseRight {
                    t.apply(Operation::Pin(id));
                }
                let right = t.index(*selected.first().unwrap_or(&id)).unwrap_or(0);
                let ids = t
                    .editors
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &e)| {
                        let keep = t.is_sticky(e)
                            || match cmd {
                                CloseSaved => self.docs[e].as_ref().unwrap().modified(),
                                CloseOthers => selected.contains(&e),
                                CloseRight => i <= right,
                                _ => false,
                            };
                        (!keep).then_some(e)
                    })
                    .collect();
                self.close_tabs(ids);
            }
        }
    }
    pub(super) fn close_selected(&mut self) {
        let t = &self.views[self.group].tabs;
        if t.is_sticky(self.id()) {
            let recent = |g: usize| {
                self.views[g]
                    .tabs
                    .mru
                    .iter()
                    .copied()
                    .find(|&e| !self.views[g].tabs.is_sticky(e))
                    .map(|e| (g, e))
            };
            let target = recent(self.group).or_else(|| {
                self.group_mru
                    .iter()
                    .filter_map(|gid| self.views.iter().position(|v| v.tabs.id == *gid))
                    .find_map(recent)
            });
            if let Some((g, e)) = target {
                self.focus_group(g);
                self.activate(e);
                return;
            }
        }
        let ids = t.selected_editors().filter(|&e| !t.is_sticky(e)).collect();
        self.close_tabs(ids);
    }
    pub(super) fn route_open(&mut self, id: usize, pinned: bool) {
        let available = |v: &View| !v.tabs.locked || v.tabs.editors.contains(&id);
        if !available(&self.views[self.group]) {
            let target = self
                .group_mru
                .iter()
                .filter_map(|gid| self.views.iter().position(|v| v.tabs.id == *gid))
                .find(|&g| available(&self.views[g]))
                .or_else(|| self.views.iter().position(available));
            if let Some(g) = target {
                self.focus_group(g);
            } else {
                let mut view = View::new(id);
                if !pinned && !self.preview_disabled && !self.docs[id].as_ref().unwrap().modified()
                {
                    view.tabs.apply(Operation::Unpin(id));
                }
                let g = self.views.len();
                self.grid
                    .split(self.group, g, grid::Axis::Horizontal, false);
                self.views.push(view);
                self.focus_group(g);
            }
        }
        self.activate_with(id, pinned, vec![]);
    }
    pub(super) fn tab_click(&mut self, g: usize, id: usize, double: bool) {
        self.focus_group(g);
        if !self.views[g].tabs.editors.contains(&id) {
            self.activate_with(id, double, vec![]);
            return;
        }
        let v = &mut self.views[g];
        let t = &v.tabs;
        let mut selected: Vec<_> = t.selected_editors().collect();
        let mut next = id;
        if self.mods.shift_key() {
            let anchor = v
                .last_selected_tab
                .filter(|e| selected.contains(e))
                .unwrap_or(v.doc);
            v.last_selected_tab = Some(anchor);
            let a = t.index(anchor).unwrap();
            let z = t.index(id).unwrap();
            let mut i = a;
            while let Some(n) = if a < z {
                i.checked_sub(1)
            } else {
                (i + 1 < t.editors.len()).then_some(i + 1)
            } {
                let e = t.editors[n];
                if !selected.contains(&e) {
                    break;
                }
                selected.retain(|&v| v != e);
                i = n;
            }
            for &e in &t.editors[a.min(z)..=a.max(z)] {
                if !selected.contains(&e) {
                    selected.push(e)
                }
            }
        } else if self.mods.control_key() {
            if selected.contains(&id) {
                if selected.len() == 1 {
                    return;
                }
                selected.retain(|&e| e != id);
                next = if id == v.doc {
                    t.mru
                        .iter()
                        .copied()
                        .find(|e| selected.contains(e))
                        .unwrap()
                } else {
                    v.doc
                };
            } else {
                v.last_selected_tab = Some(id);
            }
        } else {
            if !selected.contains(&id) {
                selected.clear();
            }
        }
        selected.retain(|&e| e != next);
        self.activate_with(next, double, selected);
    }
    pub(super) fn open_tab_menu(&mut self) {
        let (x, y) = self.mouse;
        self.menu = None;
        self.tab_menu = self
            .zones
            .iter()
            .rev()
            .find(|(r, _)| r.hit(x, y))
            .and_then(|(_, a)| match *a {
                Action::Tab(g, id) | Action::CloseTab(g, id) | Action::UnstickTab(g, id) => {
                    Some((g, id, x, y))
                }
                _ => None,
            });
    }
    pub(super) fn tab_binding(
        &mut self,
        ctrl: bool,
        shift: bool,
        alt: bool,
        event: &winit::event::KeyEvent,
    ) -> bool {
        use winit::keyboard::{KeyCode, PhysicalKey};
        if alt || self.palette || self.focus.is_some() {
            return false;
        }
        let chord = self.fold_chord.is_some_and(|t| t.elapsed().as_secs() < 5);
        if chord && !ctrl && !shift && event.physical_key == PhysicalKey::Code(KeyCode::KeyS) {
            self.fold_chord = None;
            self.command(Cmd::SaveAll(save::SaveScope::All));
            return true;
        }
        let cmd = match (event.physical_key, ctrl, shift, chord) {
            (PhysicalKey::Code(KeyCode::Enter), false, false, true) => Keep,
            (PhysicalKey::Code(KeyCode::Enter), false, true, true) => {
                if self.views[self.group].tabs.is_sticky(self.id()) {
                    Unpin
                } else {
                    Pin
                }
            }
            (PhysicalKey::Code(KeyCode::PageUp), true, true, false) => MoveLeft,
            (PhysicalKey::Code(KeyCode::PageDown), true, true, false) => MoveRight,
            (PhysicalKey::Code(KeyCode::PageUp), true, false, true) => Previous,
            (PhysicalKey::Code(KeyCode::PageDown), true, false, true) => Next,
            (PhysicalKey::Code(KeyCode::F4), true, false, false) => {
                self.command(Cmd::Close);
                return true;
            }
            _ => return false,
        };
        self.fold_chord = None;
        self.command(Cmd::Tabs(cmd));
        true
    }
    pub(super) fn middle_tab(&mut self) -> bool {
        let (x, y) = self.mouse;
        let within =
            self.zones
                .iter()
                .rev()
                .find(|(r, _)| r.hit(x, y))
                .and_then(|(_, a)| match *a {
                    Action::Tab(g, e) | Action::CloseTab(g, e) | Action::UnstickTab(g, e) => {
                        Some((g, e))
                    }
                    _ => None,
                });
        if let Some((g, e)) = within {
            if !self.views[g].tabs.is_sticky(e) {
                self.focus_group(g);
                self.close_doc(e);
            }
            return true;
        }
        false
    }
    fn close_tabs(&mut self, ids: Vec<usize>) {
        let mut ids = ids;
        ids.sort_by_key(|&e| e == self.id());
        if ids.iter().all(|&e| self.can_close_tab(e)) {
            for id in ids {
                self.close_confirmed(id);
            }
        }
    }
}
