// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// EditorGroupModel in src/vs/workbench/common/editor/editorGroupModel.ts.
use super::EditorGroup;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenPosition {
    First,
    Last,
    Left,
    Right,
}

#[derive(Clone, Debug, Default)]
pub struct OpenOptions {
    pub index: Option<isize>,
    pub active: bool,
    pub pinned: bool,
    pub sticky: bool,
    pub transient: bool,
    pub inactive: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CloseContext {
    Unknown,
    Replace,
    Move,
    Unpin,
}

pub enum Operation {
    Open(usize, OpenOptions),
    Close(usize, CloseContext, bool),
    Move(usize, isize),
    SetActive(Option<usize>),
    Select(usize, Vec<usize>),
    Pin(usize),
    Unpin(usize),
    Stick(usize),
    Unstick(usize),
    Transient(usize, bool),
    Lock(bool),
    Index,
    Label,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    GroupActive,
    GroupIndex,
    GroupLabel,
    Locked,
    Selection,
    Opened(usize, isize),
    Closed {
        editor: usize,
        index: usize,
        sticky: bool,
        context: CloseContext,
    },
    Moved {
        editor: usize,
        from: usize,
        to: usize,
    },
    Active(usize, usize),
    Pinned(usize, usize),
    Transient(usize, isize),
    Sticky(usize, usize),
}
impl EditorGroup {
    pub fn index(&self, id: usize) -> Option<usize> {
        self.editors.iter().position(|&e| e == id)
    }
    pub fn sticky_count(&self) -> usize {
        self.sticky.map_or(0, |n| n + 1)
    }
    pub fn is_sticky(&self, id: usize) -> bool {
        self.index(id).is_some_and(|i| i < self.sticky_count())
    }
    pub fn selected_editors(&self) -> impl Iterator<Item = usize> + '_ {
        self.editors
            .iter()
            .copied()
            .filter(|e| self.selection.contains(e))
    }
    pub fn apply(&mut self, op: Operation) -> Vec<Event> {
        let mut events = vec![];
        match op {
            Operation::Open(id, options) => self.open_editor(id, options, &mut events),
            Operation::Close(id, context, open_next) => {
                if let Some(event) = self.do_close(id, context, open_next, &mut events) {
                    events.push(event)
                }
            }
            Operation::Move(id, to) => self.move_editor(id, to, &mut events),
            Operation::SetActive(Some(id)) => self.set_selection(id, &[], &mut events),
            Operation::SetActive(None) => events.push(Event::GroupActive),
            Operation::Select(id, other) => self.set_selection(id, &other, &mut events),
            Operation::Pin(id) => self.pin(id, &mut events),
            Operation::Unpin(id) => {
                if let Some(i) = self.index(id) {
                    if self.preview != Some(id) {
                        let previous = self.preview.replace(id);
                        events.push(Event::Pinned(id, i));
                        if let Some(old) = previous {
                            if let Some(close) =
                                self.do_close(old, CloseContext::Unpin, true, &mut events)
                            {
                                events.push(close)
                            }
                        }
                    }
                }
            }
            Operation::Stick(id) => self.stick(id, &mut events),
            Operation::Unstick(id) => {
                if self.is_sticky(id) {
                    let end = self.sticky.unwrap();
                    self.move_editor(id, end as isize, &mut events);
                    self.sticky = end.checked_sub(1);
                    events.push(Event::Sticky(id, end));
                }
            }
            Operation::Transient(id, value) => {
                if let Some(i) = self.index(id) {
                    self.set_transient(id, i as isize, value, &mut events)
                }
            }
            Operation::Lock(value) => {
                if self.locked != value {
                    self.locked = value;
                    events.push(Event::Locked)
                }
            }
            Operation::Index => events.push(Event::GroupIndex),
            Operation::Label => events.push(Event::GroupLabel),
        }
        events
    }
    fn set_transient(&mut self, id: usize, i: isize, value: bool, events: &mut Vec<Event>) {
        let changed = if value {
            self.transient.insert(id)
        } else {
            self.transient.remove(&id)
        };
        if changed {
            events.push(Event::Transient(id, i));
        }
    }
    fn pin(&mut self, id: usize, events: &mut Vec<Event>) {
        if let Some(i) = self.index(id) {
            if self.preview == Some(id) {
                self.set_transient(id, i as isize, false, events);
                self.preview = None;
                events.push(Event::Pinned(id, i));
            }
        }
    }
    fn stick(&mut self, id: usize, events: &mut Vec<Event>) {
        if self.index(id).is_none() || self.is_sticky(id) {
            return;
        }
        self.pin(id, events);
        let target = self.sticky_count();
        self.move_editor(id, target as isize, events);
        self.sticky = Some(target);
        events.push(Event::Sticky(id, target));
    }
    fn move_editor(&mut self, id: usize, to: isize, events: &mut Vec<Event>) {
        let Some(from) = self.index(id) else { return };
        let to = to.clamp(0, self.editors.len() as isize - 1) as usize;
        if to == from {
            return;
        }
        let before = self.sticky;
        let count = self.sticky_count();
        if from < count && to >= count {
            self.sticky = count.checked_sub(2);
        } else if from >= count && to < count {
            self.sticky = Some(count);
        }
        self.editors.remove(from);
        self.editors.insert(to, id);
        events.push(Event::Moved {
            editor: id,
            from,
            to,
        });
        if before != self.sticky {
            events.push(Event::Sticky(id, to));
        }
    }
    fn set_selection(&mut self, active: usize, inactive: &[usize], events: &mut Vec<Event>) {
        if self.index(active).is_none() || inactive.iter().any(|&e| self.index(e).is_none()) {
            return;
        }
        let mut next = vec![active];
        for e in inactive {
            if !next.contains(e) {
                next.push(*e);
            }
        }
        self.select_valid(next, events);
    }
    fn select_valid(&mut self, next: Vec<usize>, events: &mut Vec<Event>) {
        let previous = std::mem::replace(&mut self.selection, next);
        let active = self.active();
        let changed = active.is_some() && active != previous.first().copied();
        if let Some(id) = active.filter(|_| changed) {
            self.mru.retain(|&e| e != id);
            self.mru.insert(0, id);
            events.push(Event::Active(id, self.index(id).unwrap()));
        }
        if changed
            || previous.len() != self.selection.len()
            || previous.iter().any(|e| !self.selection.contains(e))
        {
            events.push(Event::Selection);
        }
    }
    fn do_close(
        &mut self,
        id: usize,
        context: CloseContext,
        open_next: bool,
        events: &mut Vec<Event>,
    ) -> Option<Event> {
        let i = self.index(id)?;
        let sticky = i < self.sticky_count();
        if self.active() == Some(id) {
            if open_next {
                if self.mru.len() > 1 {
                    let next = if self.focus_recent {
                        self.mru[1]
                    } else if i + 1 == self.editors.len() {
                        self.editors[i - 1]
                    } else {
                        self.editors[i + 1]
                    };
                    let mut selected = vec![next];
                    selected.extend(
                        self.selection
                            .iter()
                            .copied()
                            .filter(|&e| e != id && e != next),
                    );
                    self.select_valid(selected, events);
                } else {
                    self.select_valid(vec![], events);
                }
            }
        } else if self.selection.contains(&id) {
            self.select_valid(
                self.selection
                    .iter()
                    .copied()
                    .filter(|&e| e != id)
                    .collect(),
                events,
            );
        }
        if self.preview == Some(id) {
            self.preview = None;
        }
        self.transient.remove(&id);
        if sticky {
            self.sticky = self.sticky.and_then(|end| end.checked_sub(1));
        }
        self.editors.remove(i);
        self.mru.retain(|&e| e != id);
        Some(Event::Closed {
            editor: id,
            index: i,
            sticky,
            context,
        })
    }
    fn insert(&mut self, id: usize, at: isize) {
        let len = self.editors.len() as isize;
        let at = if at < 0 {
            (len + at).max(0)
        } else {
            at.min(len)
        };
        self.editors.insert(at as usize, id);
        self.mru.insert(self.mru.len().min(1), id);
    }
    fn open_editor(&mut self, id: usize, opts: OpenOptions, events: &mut Vec<Event>) {
        let sticky_count = self.sticky_count() as isize;
        let make_sticky = opts.sticky || opts.index.is_some_and(|i| (0..sticky_count).contains(&i));
        let pinned = opts.pinned || opts.sticky;
        let active =
            opts.active || self.active().is_none() || (!pinned && self.preview == self.active());
        if let Some(i) = self.index(id) {
            self.set_transient(
                id,
                i as isize,
                opts.transient && self.transient.contains(&id),
                events,
            );
            if pinned {
                self.pin(id, events);
            }
            if let Some(selected) = if active { Some(id) } else { self.active() } {
                self.set_selection(selected, &opts.inactive, events);
            }
            if let Some(at) = opts.index {
                self.move_editor(id, at, events);
            }
            if make_sticky {
                self.stick(id, events);
            }
            return;
        }
        let active_index = self
            .active()
            .and_then(|id| self.index(id))
            .map_or(-1, |i| i as isize);
        let mut at = opts.index.unwrap_or_else(|| {
            let pos = match self.positioning {
                OpenPosition::First => 0,
                OpenPosition::Last => self.editors.len() as isize,
                OpenPosition::Left => {
                    if self.editors.is_empty() {
                        0
                    } else {
                        active_index
                    }
                }
                OpenPosition::Right => active_index + 1,
            };
            if !make_sticky && (0..sticky_count).contains(&pos) {
                sticky_count
            } else {
                pos
            }
        });
        if make_sticky {
            self.sticky = Some(sticky_count as usize);
            if !(0..=sticky_count).contains(&at) {
                at = sticky_count;
            }
        }
        if pinned || self.preview.is_none() {
            self.insert(id, at);
        }
        if opts.transient {
            self.set_transient(id, at, true, events);
        }
        if !pinned {
            if let Some(old) = self.preview {
                if let Some(i) = self.index(old) {
                    if at > i as isize {
                        at -= 1;
                    }
                }
                let close = self.do_close(old, CloseContext::Replace, !active, events);
                self.insert(id, at);
                if let Some(event) = close {
                    events.push(event);
                }
            }
            self.preview = Some(id);
        }
        events.push(Event::Opened(id, at));
        if let Some(selected) = if active { Some(id) } else { self.active() } {
            self.set_selection(selected, &opts.inactive, events);
        }
    }
}
