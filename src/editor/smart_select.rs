// Copyright (c) Microsoft Corporation. MIT license.
// smartSelect.ts, wordSelections.ts and bracketSelections.ts.
pub mod json;
use super::{
    brackets::Lookup,
    commands::multicursor::normalize,
    core::{Position, Range},
    model::Cursor,
    piece_tree::PieceTree,
};
use regress::Regex;
use std::{
    cmp::Reverse,
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Options {
    pub trivia: bool,
    pub subwords: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            trivia: true,
            subwords: true,
        }
    }
}
fn offsets(b: &PieceTree, start: usize, end: usize) -> Range {
    Range::new(b.position_at(start), b.position_at(end))
}
fn max_col(b: &PieceTree, line: usize) -> usize {
    b.line_end(line) - b.line_start(line) + 1
}
fn whitespace_columns(b: &PieceTree, line: usize) -> (usize, usize) {
    let start = b.line_start(line);
    let end = b.line_end(line);
    let mut at = start;
    let first = loop {
        if at == end {
            return (0, 0);
        }
        let next = (at + 256).min(end);
        if let Some(i) = b.slice(at..next).iter().position(|u| !matches!(u, 9 | 32)) {
            break at + i - start + 1;
        }
        at = next;
    };
    at = end;
    loop {
        let lo = at.saturating_sub(256).max(start);
        if let Some(i) = b.slice(lo..at).iter().rposition(|u| !matches!(u, 9 | 32)) {
            return (first, lo + i - start + 2);
        }
        at = lo;
    }
}
pub fn word_ranges(
    b: &PieceTree,
    pos: Position,
    subwords: bool,
    definition: Option<&Regex>,
) -> Vec<Range> {
    let mut ranges = Vec::new();
    let line = b.line_start(pos.line);
    let length = b.line_end(pos.line) - line;
    if let Some(r) = super::word_helper::word_at(b, pos, definition) {
        let base = r.start;
        let word = b.slice(r);
        let offset = line + pos.column - 1 - base;
        if subwords {
            let mut start = offset;
            let mut end = offset;
            let mut last = None;
            loop {
                let c = word.get(start).copied();
                if (start != offset && matches!(c, Some(95 | 45)))
                    || (matches!(c, Some(97..=122)) && matches!(last, Some(65..=90)))
                {
                    start += 1;
                    break;
                }
                last = c;
                if start == 0 {
                    break;
                }
                start -= 1;
            }
            while let Some(&c) = word.get(end) {
                if matches!(c, 95 | 45)
                    || ((65..=90).contains(&c) && matches!(last, Some(97..=122)))
                {
                    break;
                }
                last = Some(c);
                end += 1;
            }
            if start < end {
                ranges.push(offsets(b, base + start, base + end));
            }
        }
        ranges.push(offsets(b, base, base + word.len()));
    }
    if length > 0 && whitespace_columns(b, pos.line).0 == 0 {
        ranges.push(offsets(b, line, line + length));
    }
    ranges.push(offsets(b, 0, b.len()));
    ranges
}
fn kind(unit: u16) -> (usize, bool) {
    match unit {
        40 => (0, true),
        41 => (0, false),
        91 => (1, true),
        93 => (1, false),
        123 => (2, true),
        125 => (2, false),
        _ => unreachable!("bracket lookup returned text"),
    }
}
fn bracket_leading(b: &PieceTree, r: Range, out: &mut Vec<Range>) {
    if r.start.line == r.end.line {
        return;
    }
    let line = r.start.line;
    let (col, _) = whitespace_columns(b, line);
    if col != 0 && col != r.start.column {
        out.push(Range::new(Position::new(line, col), r.end));
        out.push(Range::new(Position::new(line, 1), r.end));
    }
    if line > 1 {
        let (col, last) = whitespace_columns(b, line - 1);
        if col == r.start.column && col != last {
            out.push(Range::new(Position::new(line - 1, col), r.end));
            out.push(Range::new(Position::new(line - 1, 1), r.end));
        }
    }
}
// The time limit is per round and per direction. As in the original, the left scan
// can continue past two rounds while it still has unmatched closers to consume.
pub fn bracket_ranges(
    b: &PieceTree,
    pos: usize,
    lookup: &mut impl Lookup,
    budget: Duration,
    keep: impl Fn() -> bool,
) -> Vec<Range> {
    let mut closers: [VecDeque<usize>; 3] = Default::default();
    let mut out = vec![];
    for right in [true, false] {
        let mut at = pos;
        let mut counts = [0usize; 3];
        let mut round = 0;
        let mut start = Instant::now();
        let mut retry = None;
        while (round < 2 || !right && closers.iter().any(|v| !v.is_empty())) && keep() {
            let Some(i) = retry.take().or_else(|| {
                if right {
                    lookup.next_at(at)
                } else {
                    lookup.previous_at(at)
                }
            }) else {
                break;
            };
            if start.elapsed().as_millis() > budget.as_millis() {
                // The snapshot is immutable, so the next round can reuse this bracket at the same position.
                retry = Some(i);
                std::thread::yield_now();
                round += 1;
                counts = [0; 3];
                start = Instant::now();
                continue;
            }
            let (k, opening) = kind(b.unit(i).unwrap());
            if opening == right {
                counts[k] += 1;
            } else if counts[k] > 0 {
                counts[k] -= 1;
            } else if right {
                closers[k].push_back(i);
            } else if let Some(close) = closers[k].pop_front() {
                let outer = offsets(b, i, close + 1);
                out.push(offsets(b, i + 1, close));
                out.push(outer);
                bracket_leading(b, outer, &mut out);
            }
            at = if right { i + 1 } else { i };
        }
    }
    out
}
pub fn combine(b: &PieceTree, pos: Position, mut raw: Vec<Range>, trivia: bool) -> Vec<Range> {
    raw.retain(|r| r.contains(pos));
    raw.sort_by_key(|r| (Reverse(r.start), r.end));
    let mut nested = vec![];
    for r in raw {
        if nested
            .last()
            .is_none_or(|&prev| r != prev && r.contains_range(prev))
        {
            nested.push(r);
        }
    }
    if !trivia || nested.len() < 2 {
        return nested;
    }
    let mut out = vec![nested[0]];
    for pair in nested.windows(2) {
        let (prev, cur) = (pair[0], pair[1]);
        let (a, z) = (prev.start.line, prev.end.line);
        if a != cur.start.line || z != cur.end.line {
            let trimmed = Range::new(
                Position::new(a, whitespace_columns(b, a).0),
                Position::new(z, whitespace_columns(b, z).1),
            );
            let full = Range::new(Position::new(a, 1), Position::new(z, max_col(b, z)));
            if trimmed.contains_range(prev)
                && trimmed != prev
                && cur.contains_range(trimmed)
                && cur != trimmed
            {
                out.push(trimmed);
            }
            if full.contains_range(prev)
                && full != trimmed
                && cur.contains_range(full)
                && cur != full
            {
                out.push(full);
            }
        }
        out.push(cur);
    }
    out
}
struct Levels {
    ranges: Vec<Range>,
    index: usize,
}
pub struct Session {
    levels: Vec<Levels>,
}
impl Session {
    pub fn new(b: &PieceTree, selections: &[Cursor], ranges: Vec<Vec<Range>>) -> Option<Self> {
        if selections.is_empty() || selections.len() != ranges.len() {
            return None;
        }
        let levels = selections
            .iter()
            .zip(ranges)
            .map(|(c, rs)| {
                let initial = offsets(b, c.anchor, c.active);
                let ranges = std::iter::once(initial)
                    .chain(rs.into_iter().filter(|r| r.contains_range(initial)))
                    .collect();
                Levels { ranges, index: 0 }
            })
            .collect();
        Some(Self { levels })
    }
    pub fn step(&mut self, b: &PieceTree, forward: bool) -> Vec<Cursor> {
        let cursors = self
            .levels
            .iter_mut()
            .map(|level| {
                let old = level.ranges[level.index];
                while let Some(next) = level
                    .index
                    .checked_add_signed(if forward { 1 } else { -1 })
                    .filter(|&i| i < level.ranges.len())
                {
                    level.index = next;
                    if level.ranges[next] != old {
                        break;
                    }
                }
                let r = level.ranges[level.index];
                Cursor {
                    anchor: b.valid_cursor_offset(b.offset_at(r.start)),
                    active: b.valid_cursor_offset(b.offset_at(r.end)),
                }
            })
            .collect();
        normalize(cursors)
    }
}
