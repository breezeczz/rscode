// Copyright (c) Microsoft Corporation. MIT license.
// cursorDeleteOperations.ts and strings.ts (getLeftDeleteOffset).
use super::pairs::{is_quote, EditStrategy, Pair};
use super::*;
use crate::editor::navigation::{
    adjacent_grapheme, atomic_position, emoji_imprecise, TabDirection,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub use_tab_stops: bool,
    pub sticky_tab_stops: bool,
    pub trim_whitespace: bool,
    pub auto_delete: EditStrategy,
    pub close_brackets: bool,
    pub close_quotes: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            use_tab_stops: true,
            sticky_tab_stops: false,
            trim_whitespace: false,
            auto_delete: EditStrategy::Auto,
            close_brackets: true,
            close_quotes: true,
        }
    }
}
fn prev_codepoint(b: &PieceTree, at: usize) -> (usize, u32) {
    let index = at - 1;
    let low = b.unit(index).unwrap();
    if (0xdc00..=0xdfff).contains(&low) && index > 0 {
        if let Some(high @ 0xd800..=0xdbff) = b.unit(index - 1) {
            return (
                index - 1,
                0x10000 + ((u32::from(high) - 0xd800) << 10) + u32::from(low) - 0xdc00,
            );
        }
    }
    (index, u32::from(low))
}
pub fn left_offset(b: &PieceTree, at: usize) -> usize {
    let n = b.position_at(at).line;
    let start = b.line_start(n);
    if at <= start {
        return if n > 1 { b.line_end(n - 1) } else { at };
    }
    let (single, mut code) = prev_codepoint(b, at);
    let mut cursor = single;
    while matches!(code, 0x1f3fb..=0x1f3ff | 0xfe0f | 0x20e3) {
        if cursor == start {
            return single;
        }
        (cursor, code) = prev_codepoint(b, cursor);
    }
    if !emoji_imprecise(code) {
        return single;
    }
    if cursor > start && b.unit(cursor - 1) == Some(0x200d) {
        cursor - 1
    } else {
        cursor
    }
}

pub fn pair_delete(m: &TextModel, o: &Options, pairs: &[Pair], tracked: &[Range<usize>]) -> bool {
    if o.auto_delete == EditStrategy::Never || pairs.is_empty() {
        return false;
    }
    let b = &m.buffer;
    m.cursors.iter().all(|c| {
        let p = c.active;
        if !c.range().is_empty() || p == 0 {
            return false;
        }
        let (Some(open), Some(close)) = (b.unit(p - 1), b.unit(p)) else {
            return false;
        };
        if is_quote(u32::from(open)) && !o.close_quotes
            || !is_quote(u32::from(open)) && !o.close_brackets
        {
            return false;
        }
        pairs
            .iter()
            .any(|pair| pair.open.as_slice() == [open] && pair.close.as_slice() == [close])
            && (o.auto_delete == EditStrategy::Always || tracked.iter().any(|r| r.start == p))
    })
}
fn nonblank(b: &PieceTree, n: usize) -> Option<usize> {
    let mut at = b.line_start(n);
    let end = b.line_end(n);
    while at < end {
        let z = end.min(at + 512);
        if let Some(i) = b.slice(at..z).iter().position(|u| !matches!(u, 9 | 32)) {
            return Some(at + i);
        }
        at = z;
    }
    None
}
fn right_offset(m: &TextModel, at: usize, o: &Options) -> usize {
    let b = &m.buffer;
    let n = b.position_at(at).line;
    let start = b.line_start(n);
    let end = b.line_end(n);
    if o.sticky_tab_stops
        && at < end
        && matches!(b.unit(start), Some(9 | 32))
        && matches!(b.unit(at), Some(9 | 32))
    {
        let tab = m.indentation.tab_size;
        let units = b.slice(start..end.min(at + tab));
        if let Some(next) = atomic_position(&units, at - start, tab, TabDirection::Right) {
            return start + next;
        }
    }
    if o.trim_whitespace && at == end && n < b.line_count() && nonblank(b, n).is_some() {
        if let Some(first) = nonblank(b, n + 1) {
            return first;
        }
    }
    adjacent_grapheme(b, at, true)
}
pub fn run(
    m: &mut TextModel,
    right: bool,
    o: &Options,
    pairs: &[Pair],
    tracked: &[Range<usize>],
) -> Result<(), String> {
    let b = &m.buffer;
    let paired = !right && pair_delete(m, o, pairs, tracked);
    let mut boundary = paired;
    let commands = m
        .cursors
        .iter()
        .map(|c| {
            let mut range = c.range();
            if paired {
                range = c.active - 1..c.active + 1;
            } else if range.is_empty() {
                let next = if right {
                    right_offset(m, c.active, o)
                } else {
                    o.use_tab_stops
                        .then(|| indentation::backspace_indent(b, c.active, m.indentation))
                        .flatten()
                        .unwrap_or_else(|| left_offset(b, c.active))
                };
                range = c.active.min(next)..c.active.max(next);
            }
            let mut tx = Transaction::default();
            if !range.is_empty() {
                boundary |= b.position_at(range.start).line != b.position_at(range.end).line;
                tx.targets.push(Target::Inserted(range.start, 0, 0));
                tx.edit(b, range, "");
            }
            tx
        })
        .collect();
    m.begin_delete(right, boundary);
    apply_grouped_commands(m, commands, true)
}
