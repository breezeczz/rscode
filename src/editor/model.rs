// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// src/vs/editor/common/model/{textModel,editStack,pieceTreeTextBuffer/pieceTreeTextBuffer}.ts
use super::piece_tree::{normalize_eol, PieceTree};
use std::ops::Range;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Cursor {
    pub anchor: usize,
    pub active: usize,
}
impl Cursor {
    pub fn at(p: usize) -> Self {
        Self {
            anchor: p,
            active: p,
        }
    }
    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.active)..self.anchor.max(self.active)
    }
}
#[derive(Debug, Clone)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: Vec<u16>,
}
use super::core::Range as ModelRange;
use super::text_change::{compress, Change};
#[derive(Debug, Clone)]
pub struct ContentChange {
    pub force_move_markers: bool,
    pub range: ModelRange,
    pub range_offset: usize,
    pub range_length: usize,
    pub text: Vec<u16>,
}
#[derive(Debug, Clone)]
pub struct ContentChanged {
    pub version: u64,
    pub changes: Vec<ContentChange>,
    pub is_undoing: bool,
    pub is_redoing: bool,
}

impl ContentChanged {
    pub fn track_cursors(&self, cursors: &mut [Cursor]) {
        for cursor in cursors {
            for pt in [&mut cursor.anchor, &mut cursor.active] {
                for c in &self.changes {
                    if *pt >= c.range_offset + c.range_length {
                        *pt = *pt - c.range_length + c.text.len();
                    } else if *pt > c.range_offset {
                        *pt = c.range_offset + c.text.len();
                    }
                }
            }
        }
    }
}
struct StackElement {
    changes: Vec<Change>,
    before: Vec<Cursor>,
    after: Vec<Cursor>,
    before_version: u64,
    after_version: u64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum EditKind {
    #[default]
    Other,
    Typing,
    FirstSpace,
    MoreSpaces,
    DeleteLeft,
    DeleteRight,
}
pub struct TextModel {
    pub decorations: super::decoration_store::DecorationStore,
    pub last_event: Option<std::sync::Arc<ContentChanged>>,
    pub identity: u64,
    pub buffer: PieceTree,
    pub cursors: Vec<Cursor>,
    pub version: u64,
    pub alternative_version: u64,
    saved: u64,
    undo: Vec<StackElement>,
    redo: Vec<StackElement>,
    typing: bool,
    last_typing: EditKind,
    pub indentation: super::indentation::ModelOptions,
    indentation_config: Option<super::indentation::Config>,
    pub large: bool,
    pub too_large_for_sync: bool,
}
impl TextModel {
    pub fn new(text: &str) -> Self {
        let buffer = PieceTree::new(text);
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let identity = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self::from_buffer(identity, buffer)
    }
    fn from_buffer(identity: u64, buffer: PieceTree) -> Self {
        let large = buffer.len() > 20 * 1024 * 1024 || buffer.line_count() > 300_000;
        Self {
            decorations: super::decoration_store::DecorationStore::new(identity),
            last_event: None,
            identity,
            too_large_for_sync: buffer.len() > 50 * 1024 * 1024,
            buffer,
            cursors: vec![Cursor::default()],
            version: 1,
            alternative_version: 1,
            saved: 1,
            undo: vec![],
            redo: vec![],
            typing: false,
            last_typing: EditKind::Other,
            indentation: Default::default(),
            indentation_config: None,
            large,
        }
    }
    /// Share immutable piece buffers with a background tokenizer, excluding editor history and decorations.
    pub fn tokenization_snapshot(&self) -> Self {
        let mut model = Self::from_buffer(self.identity, self.buffer.clone());
        model.version = self.version;
        model.indentation = self.indentation;
        model.indentation_config = self.indentation_config;
        model.large = self.large;
        model.too_large_for_sync = self.too_large_for_sync;
        model.last_event = self.last_event.clone();
        model
    }
    pub fn configure_indentation(&mut self, config: super::indentation::Config) {
        if self.indentation_config != Some(config) {
            self.indentation = config.resolve(&self.buffer, self.indentation_config.is_none());
            self.indentation_config = Some(config);
        }
    }
    pub fn detect_indentation(&mut self, config: super::indentation::Config) {
        self.indentation = super::indentation::Config {
            detect: true,
            ..config
        }
        .resolve(&self.buffer, false);
    }
    pub fn dirty(&self) -> bool {
        self.alternative_version != self.saved
    }
    pub(crate) fn mark_recovered(&mut self) {
        self.saved = 0;
        self.typing = false;
    }
    pub fn mark_saved(&mut self) {
        self.saved = self.alternative_version;
        self.typing = false;
    }
    pub fn mark_dirty(&mut self) {
        self.version += 1;
        self.alternative_version = self.version;
        self.stop_group();
    }
    pub fn record_final_selection(&mut self) {
        if let Some(e) = self.undo.last_mut() {
            e.after = self.cursors.clone();
        }
    }
    pub(crate) fn continue_typing_other(&mut self) {
        self.typing = true;
        self.last_typing = EditKind::Typing;
    }
    pub fn stop_group(&mut self) {
        self.typing = false;
    }
    pub(crate) fn validate_offset(&self, offset: usize) -> usize {
        self.buffer.valid_cursor_offset(offset)
    }
    pub fn select(&mut self, a: usize, b: usize) {
        self.cursors = vec![Cursor {
            anchor: self.validate_offset(a),
            active: self.validate_offset(b),
        }];
        self.stop_group();
    }
    pub(crate) fn prepare_typing(&mut self, text: &str, typing: bool) {
        use EditKind::*;
        let next = if !typing {
            Other
        } else if text != " " {
            Typing
        } else if self.typing && matches!(self.last_typing, FirstSpace | MoreSpaces) {
            MoreSpaces
        } else {
            FirstSpace
        };
        let spaces = |kind| matches!(kind, FirstSpace | MoreSpaces);
        if self.last_typing != FirstSpace
            && self.last_typing != next
            && !(spaces(self.last_typing) && spaces(next))
        {
            self.stop_group();
        }
        self.last_typing = next;
    }
    pub(crate) fn begin_delete(&mut self, right: bool, boundary: bool) {
        let op = if right {
            EditKind::DeleteRight
        } else {
            EditKind::DeleteLeft
        };
        if boundary || op != self.last_typing {
            self.stop_group();
        }
        self.last_typing = op;
    }
    pub fn insert(&mut self, text: &str, typing: bool) -> Result<(), String> {
        self.prepare_typing(text, typing);
        let text: Vec<_> = normalize_eol(text, self.buffer.eol)
            .encode_utf16()
            .collect();
        let mut ranges: Vec<_> = self.cursors.iter().map(|c| c.range()).collect();
        ranges.sort_by_key(|r| (r.start, r.end));
        let mut edits: Vec<Edit> = Vec::new();
        for r in ranges {
            if let Some(last) = edits.last_mut() {
                if last.range.end > r.start || last.range == r {
                    last.range.end = last.range.end.max(r.end);
                    continue;
                }
            }
            edits.push(Edit {
                range: r,
                text: text.clone(),
            });
        }
        self.apply(edits, typing)
    }
    pub fn apply(&mut self, edits: Vec<Edit>, typing: bool) -> Result<(), String> {
        self.apply_with_markers(edits.into_iter().map(|e| (e, false)).collect(), typing)
    }
    pub fn apply_with_markers(
        &mut self,
        mut edits: Vec<(Edit, bool)>,
        typing: bool,
    ) -> Result<(), String> {
        edits.sort_by_key(|(e, _)| (e.range.start, e.range.end));
        let mut flags = Vec::with_capacity(edits.len());
        let len = self.buffer.len();
        let mut end = 0;
        let mut delta: isize = 0;
        let mut changes = Vec::new();
        for (edit, force) in edits {
            if edit.range.start < end || edit.range.end > len || edit.range.start > edit.range.end {
                return Err("Overlapping or out-of-bounds edits".into());
            }
            end = edit.range.end;
            if edit.range.is_empty() && edit.text.is_empty() {
                continue;
            }
            flags.push(force);
            let removed = self.buffer.slice(edit.range.clone());
            let before = edit.range.start;
            let after = before.checked_add_signed(delta).ok_or("Invalid offset")?;
            delta += edit.text.len() as isize - removed.len() as isize;
            changes.push(Change {
                before,
                after,
                removed,
                inserted: edit.text,
            });
        }
        if changes.is_empty()
            || changes
                .iter()
                .all(|c| c.removed.is_empty() && c.inserted.is_empty())
        {
            return Ok(());
        }
        let before = self.cursors.clone();
        let before_version = self.alternative_version;
        self.execute(&changes, false, false, &flags);
        self.cursors = changes
            .iter()
            .map(|c| Cursor::at(c.after + c.inserted.len()))
            .collect();
        self.version += 1;
        self.alternative_version = self.version;
        let merge = typing && self.typing && self.undo.last().is_some_and(|e| e.after == before);
        if merge {
            let e = self.undo.last_mut().unwrap();
            e.after = self.cursors.clone();
            e.after_version = self.version;
            e.changes = compress(std::mem::take(&mut e.changes), changes);
        } else {
            self.undo.push(StackElement {
                changes,
                before,
                after: self.cursors.clone(),
                before_version,
                after_version: self.version,
            });
        }
        self.typing = typing;
        self.redo.clear();
        Ok(())
    }
    fn execute(&mut self, changes: &[Change], undo: bool, redo: bool, flags: &[bool]) {
        let mut events = Vec::with_capacity(changes.len());
        for (i, c) in changes.iter().enumerate().rev() {
            let force_move_markers = flags.get(i).copied().unwrap_or(false);
            let (at, remove, text) = if undo {
                (c.after, c.inserted.len(), &c.removed)
            } else {
                (c.before, c.removed.len(), &c.inserted)
            };
            let range = ModelRange::new(
                self.buffer.position_at(at),
                self.buffer.position_at(at + remove),
            );
            events.push(ContentChange {
                force_move_markers,
                range,
                range_offset: at,
                range_length: remove,
                text: text.clone(),
            });
            self.decorations
                .accept_replace(at, remove, text.len(), force_move_markers);
            self.buffer.replace(at..at + remove, text);
        }
        self.last_event = Some(std::sync::Arc::new(ContentChanged {
            version: self.version + 1,
            changes: events,
            is_undoing: undo,
            is_redoing: redo,
        }));
    }
    pub fn set_eol(&mut self, eol: &'static str) -> Result<bool, String> {
        if self.buffer.eol == eol {
            return Ok(false);
        }
        self.buffer.eol = eol;
        let lines = self.buffer.line_count();
        if lines <= 1 {
            return Ok(true);
        }
        let saved: Vec<_> = self
            .cursors
            .iter()
            .map(|c| {
                (
                    self.buffer.position_at(c.anchor),
                    self.buffer.position_at(c.active),
                )
            })
            .collect();
        let replacement: Vec<u16> = eol.encode_utf16().collect();
        let edits = (1..lines)
            .map(|n| Edit {
                range: self.buffer.line_end(n)..self.buffer.line_start(n + 1),
                text: replacement.clone(),
            })
            .collect();
        self.stop_group();
        self.apply(edits, false)?;
        self.cursors = saved
            .into_iter()
            .map(|(a, b)| Cursor {
                anchor: self.buffer.offset_at(a),
                active: self.buffer.offset_at(b),
            })
            .collect();
        self.record_final_selection();
        self.stop_group();
        Ok(true)
    }
    pub fn set_bom(&mut self, bom: bool) -> bool {
        if self.buffer.bom == bom {
            return false;
        }
        self.buffer.bom = bom;
        self.version += 1;
        self.alternative_version = self.version;
        self.stop_group();
        true
    }
    pub fn undo(&mut self) {
        let Some(e) = self.undo.pop() else { return };
        self.execute(&e.changes, true, false, &[]);
        self.cursors = e.before.clone();
        self.version += 1;
        self.alternative_version = e.before_version;
        self.redo.push(e);
        self.stop_group();
    }
    pub fn redo(&mut self) {
        let Some(e) = self.redo.pop() else { return };
        self.execute(&e.changes, false, true, &[]);
        self.cursors = e.after.clone();
        self.version += 1;
        self.alternative_version = e.after_version;
        self.undo.push(e);
        self.stop_group();
    }
}
