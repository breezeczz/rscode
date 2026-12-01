// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// src/vs/editor/contrib/linesOperations/browser/{linesOperations,copyLinesCommand,sortLinesCommand,moveLinesCommand}.ts
mod case;
pub mod comment;
use super::{
    core::{Position, Selection},
    decorations::{Stickiness, TrackedRange},
    model::{Cursor, Edit, TextModel},
    piece_tree::{normalize_eol, PieceTree},
};
use std::{collections::HashSet, ops::Range};
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum LineAction {
    CopyUp,
    CopyDown,
    Duplicate,
    MoveUp,
    MoveDown,
    SortAsc,
    SortDesc,
    Unique,
    Reverse,
    Trim,
    Delete,
    Indent,
    Outdent,
    InsertBefore,
    InsertAfter,
    DeleteLeft,
    DeleteRight,
    Join,
    Transpose,
    TransposeLetters,
    MoveSelectedLeft,
    MoveSelectedRight,
    Upper,
    Lower,
    Title,
    Snake,
    Camel,
    Pascal,
    Kebab,
}
pub const ACTIONS: &[(LineAction, &str, &str)] = &[
    (
        LineAction::CopyUp,
        "Copy Line Up",
        "editor.action.copyLinesUpAction",
    ),
    (
        LineAction::CopyDown,
        "Copy Line Down",
        "editor.action.copyLinesDownAction",
    ),
    (
        LineAction::Duplicate,
        "Duplicate Selection",
        "editor.action.duplicateSelection",
    ),
    (
        LineAction::MoveUp,
        "Move Line Up",
        "editor.action.moveLinesUpAction",
    ),
    (
        LineAction::MoveDown,
        "Move Line Down",
        "editor.action.moveLinesDownAction",
    ),
    (
        LineAction::SortAsc,
        "Sort Lines Ascending",
        "editor.action.sortLinesAscending",
    ),
    (
        LineAction::SortDesc,
        "Sort Lines Descending",
        "editor.action.sortLinesDescending",
    ),
    (
        LineAction::Unique,
        "Delete Duplicate Lines",
        "editor.action.removeDuplicateLines",
    ),
    (
        LineAction::Reverse,
        "Reverse Lines",
        "editor.action.reverseLines",
    ),
    (
        LineAction::Trim,
        "Trim Trailing Whitespace",
        "editor.action.trimTrailingWhitespace",
    ),
    (
        LineAction::Delete,
        "Delete Line",
        "editor.action.deleteLines",
    ),
    (
        LineAction::Indent,
        "Indent Line",
        "editor.action.indentLines",
    ),
    (
        LineAction::Outdent,
        "Outdent Line",
        "editor.action.outdentLines",
    ),
    (
        LineAction::InsertBefore,
        "Insert Line Above",
        "editor.action.insertLineBefore",
    ),
    (
        LineAction::InsertAfter,
        "Insert Line Below",
        "editor.action.insertLineAfter",
    ),
    (LineAction::DeleteLeft, "Delete All Left", "deleteAllLeft"),
    (
        LineAction::DeleteRight,
        "Delete All Right",
        "deleteAllRight",
    ),
    (
        LineAction::MoveSelectedLeft,
        "Move Selected Text Left",
        "editor.action.moveCarretLeftAction",
    ),
    (
        LineAction::MoveSelectedRight,
        "Move Selected Text Right",
        "editor.action.moveCarretRightAction",
    ),
    (
        LineAction::TransposeLetters,
        "Transpose Letters",
        "editor.action.transposeLetters",
    ),
    (LineAction::Join, "Join Lines", "editor.action.joinLines"),
    (
        LineAction::Transpose,
        "Transpose Characters around the Cursor",
        "editor.action.transpose",
    ),
    (
        LineAction::Upper,
        "Transform to Uppercase",
        "editor.action.transformToUppercase",
    ),
    (
        LineAction::Lower,
        "Transform to Lowercase",
        "editor.action.transformToLowercase",
    ),
    (
        LineAction::Title,
        "Transform to Title Case",
        "editor.action.transformToTitlecase",
    ),
    (
        LineAction::Snake,
        "Transform to Snake Case",
        "editor.action.transformToSnakecase",
    ),
    (
        LineAction::Camel,
        "Transform to Camel Case",
        "editor.action.transformToCamelcase",
    ),
    (
        LineAction::Pascal,
        "Transform to Pascal Case",
        "editor.action.transformToPascalcase",
    ),
    (
        LineAction::Kebab,
        "Transform to Kebab Case",
        "editor.action.transformToKebabcase",
    ),
];
#[derive(Clone)]
pub struct Settings {
    pub tab_size: usize,
    pub indent_size: usize,
    pub spaces: bool,
    pub full_indent: bool,
    pub language_rules: serde_json::Value,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            tab_size: 4,
            indent_size: 4,
            spaces: true,
            full_indent: true,
            language_rules: serde_json::Value::Null,
        }
    }
}
impl Settings {
    pub fn model_options(mut self, options: super::indentation::ModelOptions) -> Self {
        self.tab_size = options.tab_size;
        self.indent_size = options.indent();
        self.spaces = options.insert_spaces;
        self
    }
    pub fn for_language(lang: Option<&str>) -> Self {
        let config = lang
            .and_then(crate::languages::by_id)
            .map(|l| l.config.clone())
            .unwrap_or(serde_json::Value::Null);
        Self {
            language_rules: config,
            ..Default::default()
        }
    }
}
enum Target {
    Adjusted(Cursor, Stickiness, bool, usize),
    Track(Cursor, Stickiness),
    FixedStart(Cursor, Stickiness, usize),
    Position(Selection),
    Inserted(usize, usize, usize),
    Inverse(usize, usize, usize),
}
#[derive(Default)]
struct Transaction {
    edits: Vec<Edit>,
    targets: Vec<Target>,
}
fn cursor(b: &PieceTree, s: Selection) -> Cursor {
    Cursor {
        anchor: b.offset_at(s.anchor),
        active: b.offset_at(s.active),
    }
}
fn selection(b: &PieceTree, c: Cursor) -> Selection {
    Selection {
        anchor: b.position_at(c.anchor),
        active: b.position_at(c.active),
    }
}
fn text(b: &PieceTree, range: Range<usize>) -> String {
    String::from_utf16_lossy(&b.slice(range))
}
fn line(b: &PieceTree, n: usize) -> String {
    text(b, b.line_start(n)..b.line_end(n))
}
fn length(s: &str) -> usize {
    s.encode_utf16().count()
}
impl Transaction {
    fn edit(&mut self, b: &PieceTree, r: Range<usize>, s: &str) {
        self.edits.push(Edit {
            range: r,
            text: normalize_eol(s, b.eol).encode_utf16().collect(),
        });
    }
    fn apply(self, m: &mut TextModel) -> Result<(), String> {
        self.apply_grouped(m, false)
    }
    fn apply_grouped(mut self, m: &mut TextModel, merge: bool) -> Result<(), String> {
        if self.edits.is_empty() {
            return Ok(());
        }
        let mut inverse = vec![];
        if self
            .targets
            .iter()
            .any(|t| matches!(t, Target::Inverse(..)))
        {
            let mut order: Vec<_> = (0..self.edits.len()).collect();
            order.sort_by_key(|&i| (self.edits[i].range.start, self.edits[i].range.end));
            inverse.resize(self.edits.len(), 0);
            let mut delta = 0isize;
            for i in order {
                let e = &self.edits[i];
                inverse[i] = e
                    .range
                    .start
                    .checked_add_signed(delta)
                    .ok_or("Invalid inverse offset")?;
                delta += e.text.len() as isize - e.range.len() as isize;
            }
        }
        self.edits.sort_by_key(|e| (e.range.start, e.range.end));
        // Positions returned by commands may be in the target model or tracked through all edits.
        let mut final_positions = vec![];
        for t in self.targets {
            let adjustment = if let Target::Adjusted(_, _, down, delta) = &t {
                Some((*down, *delta))
            } else {
                None
            };
            let fixed = if let Target::FixedStart(_, _, col) = &t {
                Some(*col)
            } else {
                None
            };
            let next = match t {
                Target::Position(s) => Err(s),
                Target::Track(c, sticky)
                | Target::Adjusted(c, sticky, ..)
                | Target::FixedStart(c, sticky, _) => {
                    let mut r = TrackedRange {
                        range: c.range(),
                        stickiness: sticky,
                        collapse_on_replace: false,
                    };
                    for e in self.edits.iter().rev() {
                        r.accept_edit(e.range.clone(), e.text.len(), false);
                    }
                    let (a, z) = (r.range.start, r.range.end);
                    Ok(if c.anchor > c.active {
                        Cursor {
                            anchor: z,
                            active: a,
                        }
                    } else if c.anchor == c.active {
                        Cursor::at(z)
                    } else {
                        Cursor {
                            anchor: a,
                            active: z,
                        }
                    })
                }
                Target::Inverse(i, a, z) => Ok(Cursor {
                    anchor: inverse[i] + a,
                    active: inverse[i] + z,
                }),
                Target::Inserted(at, a, z) => {
                    let delta: isize = self
                        .edits
                        .iter()
                        .take_while(|e| e.range.start < at)
                        .map(|e| e.text.len() as isize - e.range.len() as isize)
                        .sum();
                    let at = at.checked_add_signed(delta).unwrap();
                    Ok(Cursor {
                        anchor: at + a,
                        active: at + z,
                    })
                }
            };
            final_positions.push((next, adjustment, fixed));
        }
        m.apply(self.edits, merge)?;
        let mut cursors = vec![];
        for (next, adjustment, fixed) in final_positions {
            let mut c = next.unwrap_or_else(|s| cursor(&m.buffer, s));
            if let Some((down, delta)) = adjustment {
                let mut s = selection(&m.buffer, c);
                if down {
                    s = s.set_end(Position::new(s.range().end.line + 1, 1));
                }
                s.anchor = s.anchor.delta(0, delta as isize);
                s.active = s.active.delta(0, delta as isize);
                c = cursor(&m.buffer, s);
            }
            if let Some(col) = fixed {
                let s = selection(&m.buffer, c);
                let p = s.range().start;
                if p.column > col {
                    c = cursor(&m.buffer, s.set_start(Position::new(p.line, col)));
                }
            }
            if !cursors.contains(&c) {
                cursors.push(c);
            }
        }
        if !cursors.is_empty() {
            m.cursors = cursors;
        }
        m.record_final_selection();
        if !merge {
            m.stop_group();
        }
        Ok(())
    }
}
fn whole(b: &PieceTree) -> Cursor {
    Cursor {
        anchor: 0,
        active: b.len(),
    }
}
fn command_stick(b: &PieceTree, c: Cursor) -> Stickiness {
    if !c.range().is_empty() {
        Stickiness::Never
    } else if c.active == b.line_end(b.position_at(c.active).line) {
        Stickiness::Before
    } else {
        Stickiness::After
    }
}
#[cfg(windows)]
fn collate(a: &str, b: &str) -> std::cmp::Ordering {
    use windows_sys::Win32::Globalization::CompareStringEx;
    let a: Vec<_> = a.encode_utf16().collect();
    let b: Vec<_> = b.encode_utf16().collect();
    let result = unsafe {
        CompareStringEx(
            std::ptr::null(),
            0,
            a.as_ptr(),
            a.len() as i32,
            b.as_ptr(),
            b.len() as i32,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    };
    if result == 0 {
        return a.cmp(&b);
    }
    result.cmp(&2)
}
#[cfg(not(windows))]
fn collate(a: &str, b: &str) -> std::cmp::Ordering {
    a.cmp(b)
}
pub fn execute(m: &mut TextModel, action: LineAction, settings: &Settings) -> Result<(), String> {
    execute_with_context(m, action, settings, false)
}
pub fn execute_with_context(
    m: &mut TextModel,
    action: LineAction,
    settings: &Settings,
    direct: bool,
) -> Result<(), String> {
    use LineAction::*;
    let b = &m.buffer;
    let selections = m.cursors.clone();
    let mut tx = Transaction::default();
    match action {
        Indent | Outdent | InsertBefore | InsertAfter => {
            let a = match action {
                Indent => indentation::Action::Indent,
                Outdent => indentation::Action::Outdent,
                InsertBefore => indentation::Action::LineBefore,
                _ => indentation::Action::LineAfter,
            };
            return indentation::execute(
                m,
                a,
                settings,
                true,
                if settings.full_indent { 4 } else { 0 },
                |_, _| Default::default(),
            );
        }
        MoveSelectedLeft | MoveSelectedRight | TransposeLetters => {
            return caret::execute(m, action)
        }
        Upper | Lower | Title | Snake | Camel | Pascal | Kebab => {
            for c in &selections {
                let range = if c.range().is_empty() {
                    let p = b.position_at(c.active);
                    let Some(word) = super::word_helper::word_at(b, p, None) else {
                        tx.targets.push(Target::Track(*c, Stickiness::Always));
                        continue;
                    };
                    word
                } else {
                    c.range()
                };
                if !tx.edits.iter().any(|e| e.range == range) {
                    let replacement = case::transform(action, &text(b, range.clone()));
                    tx.edit(b, range, &replacement);
                }
                tx.targets.push(Target::Track(*c, Stickiness::Always));
            }
        }
        SortAsc | SortDesc | Reverse | Unique => {
            let mut lines_deleted = 0;
            for &original in &selections {
                let sel = selection(b, original);
                let all = !direct && selections.len() == 1 && sel.range().is_single_line();
                let c = if all { whole(b) } else { original };
                let r = selection(b, c).range();
                let start = r.start.line;
                let mut end = r.end.line;
                if action != Unique && r.end.column == 1 && (action != Reverse || end > start) {
                    end = end.saturating_sub(1);
                }
                if action == Reverse
                    && end == b.line_count()
                    && b.line_start(end) == b.line_end(end)
                {
                    end = end.saturating_sub(1);
                }
                if end < start {
                    return Ok(());
                }
                let mut lines: Vec<_> = (start..=end).map(|n| line(b, n)).collect();
                if matches!(action, SortAsc | SortDesc) {
                    if start >= end {
                        return Ok(());
                    }
                    let old = lines.clone();
                    lines.sort_by(|a, b| collate(a, b));
                    if action == SortDesc {
                        lines.reverse();
                    }
                    if lines == old && !direct {
                        return Ok(());
                    }
                    tx.targets.push(Target::Track(c, command_stick(b, c)));
                } else if action == Unique {
                    let mut seen = HashSet::new();
                    lines.retain(|l| seen.insert(l.clone()));
                    if all {
                        tx.targets.push(Target::Track(original, Stickiness::Always));
                    } else {
                        let a = start - lines_deleted;
                        tx.targets.push(Target::Position(Selection {
                            anchor: Position::new(a, 1),
                            active: Position::new(
                                a + lines.len() - 1,
                                length(lines.last().unwrap()) + 1,
                            ),
                        }));
                    }
                    lines_deleted += end - start + 1 - lines.len();
                } else {
                    lines.reverse();
                    let flip = |p: Position| {
                        Position::new(
                            if p.line <= end {
                                end - p.line + start
                            } else {
                                p.line
                            },
                            p.column,
                        )
                    };
                    tx.targets.push(Target::Position(Selection {
                        anchor: flip(sel.anchor),
                        active: flip(sel.active),
                    }));
                }
                tx.edit(b, b.line_start(start)..b.line_end(end), &lines.join(b.eol));
            }
        }
        Delete => {
            if b.is_empty() {
                return Ok(());
            }
            let mut ranges: Vec<_> = selections
                .iter()
                .map(|&c| {
                    let s = selection(b, c);
                    let r = s.range();
                    (
                        r.start.line,
                        r.end.line - usize::from(r.start.line < r.end.line && r.end.column == 1),
                        s.active.column,
                    )
                })
                .collect();
            ranges.sort_by_key(|r| (r.0, r.1));
            let mut merged: Vec<(usize, usize, usize)> = vec![];
            for (a, z, col) in ranges {
                if let Some(last) = merged.last_mut() {
                    if last.1 + 1 >= a {
                        last.1 = z;
                        continue;
                    }
                }
                merged.push((a, z, col));
            }
            let mut removed = 0;
            for (a, z, col) in merged {
                let (r, l) = if z < b.line_count() {
                    (b.line_start(a)..b.line_start(z + 1), a)
                } else if a > 1 {
                    (b.line_end(a - 1)..b.line_end(z), a - 1)
                } else {
                    (0..b.line_end(z), a)
                };
                tx.edit(b, r, "");
                tx.targets
                    .push(Target::Position(Selection::at(Position::new(
                        l.saturating_sub(removed).max(1),
                        col,
                    ))));
                removed += z - a + 1;
            }
        }
        _ => lines::build(b, &selections, action, settings, &mut tx)?,
    }
    tx.apply(m)
}
pub mod anchor;
fn overlapping_commands(commands: &[Transaction]) -> HashSet<usize> {
    let mut ops: Vec<_> = commands
        .iter()
        .enumerate()
        .flat_map(|(index, cmd)| cmd.edits.iter().map(move |edit| (index, &edit.range)))
        .collect();
    ops.sort_by_key(|(_, r)| std::cmp::Reverse((r.end, r.start)));
    let mut losers = HashSet::new();
    // Walk from the end as in the editor command executor. Losing a cursor removes all of its edits.
    while let Some(pair) = ops.windows(2).find(|pair| pair[0].1.start < pair[1].1.end) {
        let loser = pair[0].0.max(pair[1].0);
        losers.insert(loser);
        ops.retain(|(i, _)| *i != loser);
    }
    losers
}
fn apply_commands(m: &mut TextModel, commands: Vec<Transaction>) -> Result<(), String> {
    apply_grouped_commands(m, commands, false)
}
fn apply_grouped_commands(
    m: &mut TextModel,
    mut commands: Vec<Transaction>,
    merge: bool,
) -> Result<(), String> {
    if commands.is_empty() {
        return Ok(());
    }
    if !merge {
        m.stop_group();
    }
    // The command array for Transpose Letters omits ineligible selections. CommandExecutor
    // indexes the remaining commands against the original selection array.
    commands.resize_with(m.cursors.len(), Transaction::default);
    let losers = overlapping_commands(&commands);
    if losers.contains(&0) {
        return Ok(());
    }
    let mut result = Transaction::default();
    for (i, cmd) in commands.into_iter().enumerate() {
        if losers.contains(&i) {
            continue;
        }
        if cmd.edits.is_empty() {
            result
                .targets
                .push(Target::Position(selection(&m.buffer, m.cursors[i])));
        } else {
            let base = result.edits.len();
            for target in cmd.targets {
                if let Target::Inserted(at, a, z) = target {
                    if let Some(i) = cmd.edits.iter().position(|e| e.range.start == at) {
                        result.targets.push(Target::Inverse(base + i, a, z));
                        continue;
                    }
                }
                result.targets.push(target);
            }
            result.edits.extend(cmd.edits);
        }
    }
    if result.edits.is_empty() {
        return Ok(());
    }
    result.apply_grouped(m, merge)?;
    let cursors = m
        .cursors
        .iter()
        .map(|c| Cursor {
            anchor: m.validate_offset(c.anchor),
            active: m.validate_offset(c.active),
        })
        .collect();
    m.cursors = multicursor::normalize(cursors);
    m.record_final_selection();
    Ok(())
}
pub fn erase_near_cursors(
    m: &mut TextModel,
    right: bool,
    leading_stops: bool,
) -> Result<(), String> {
    delete::run(
        m,
        right,
        &delete::Options {
            use_tab_stops: leading_stops,
            ..Default::default()
        },
        &[],
        &[],
    )
}
mod caret;
pub mod delete;
pub mod indentation;
mod lines;
pub mod multicursor;
pub mod pairs;
pub mod word;
