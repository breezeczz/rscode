// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// cursorMoveCommands.ts, cursorMoveOperations.ts, cursorColumns.ts and oneCursor.ts.
use super::{core::Position, model::Cursor, piece_tree::PieceTree, view_lines::ViewLines};
use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub cursor: Cursor,
    pub view: Position,
    pub leftover: isize,
    pub view_leftover: isize,
}
impl State {
    pub fn new(b: &PieceTree, rows: &ViewLines, c: Cursor) -> Self {
        let (l, col) = rows.output(b.position_at(c.active));
        Self {
            cursor: c,
            view: Position::new(l, col + 1),
            leftover: 0,
            view_leftover: 0,
        }
    }
}
#[derive(Default, Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Arguments {
    pub to: String,
    pub by: String,
    pub value: usize,
    pub select: bool,
}
pub struct Context<'a> {
    pub buffer: &'a PieceTree,
    pub rows: &'a ViewLines,
    pub first: Position,
    pub last: Position,
    pub tab: usize,
    pub sticky_tabs: bool,
    pub page: usize,
}
pub(crate) fn emoji_imprecise(code: u32) -> bool {
    matches!(code,0x1f1e6..=0x1f1ff|8986|8987|9200|9203|9728..=10175|11088|11093|127744..=128591|128640..=128764|128992..=129008|129280..=129535|129648..=129782)
}
fn width(code: u32, col: usize, tab: usize) -> usize {
    match code {
        9 => tab - col % tab,
        0x2e80..=0xd7af | 0xf900..=0xfaff | 0xff01..=0xff5e | 0xffe0..=0xffe6 => 2,
        _ if emoji_imprecise(code) => 2,
        _ => 1,
    }
}
// cursorAtomicMoveOperations.ts. A partial indentation moves one character at a time.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TabDirection {
    Left,
    Right,
    Nearest,
}
fn advance_tab(visible: usize, u: u16, tab: usize) -> Option<usize> {
    match u {
        32 => Some(visible + 1),
        9 => Some(visible + tab - visible % tab),
        _ => None,
    }
}
pub fn whitespace_visible_column(
    line: &[u16],
    at: usize,
    tab: usize,
) -> Option<(Option<(usize, usize)>, usize)> {
    let mut visible = 0usize;
    let mut previous = None;
    for (i, &u) in line.get(..at)?.iter().enumerate() {
        if visible.is_multiple_of(tab) {
            previous = Some((i, visible));
        }
        visible = advance_tab(visible, u, tab)?;
    }
    Some((previous, visible))
}
pub fn atomic_position(line: &[u16], at: usize, tab: usize, dir: TabDirection) -> Option<usize> {
    let (previous, visible) = whitespace_visible_column(line, at, tab)?;
    if dir == TabDirection::Nearest && visible.is_multiple_of(tab) {
        return Some(at);
    }
    let left =
        dir == TabDirection::Left || dir == TabDirection::Nearest && visible % tab <= tab / 2;
    let (start, v) = if left { previous? } else { (at, visible) };
    let goal = v + tab - v % tab;
    let mut col = v;
    for (i, &u) in line[start..].iter().enumerate() {
        col = advance_tab(col, u, tab)?;
        if col == goal {
            return Some(if left { start } else { start + i + 1 });
        }
    }
    None
}
/// MoveOperations.leftPosition/rightPosition in model coordinates, including a whole line ending.
pub fn adjacent_grapheme(b: &PieceTree, at: usize, right: bool) -> usize {
    let at = at.min(b.len());
    let line = b.position_at(at).line;
    let line_end = b.line_end(line);
    if at > line_end {
        return if right {
            b.line_start(line + 1)
        } else {
            line_end
        };
    }
    let edge = if right { line_end } else { b.line_start(line) };
    if at == edge {
        return if right && line < b.line_count() {
            b.line_start(line + 1)
        } else if !right && line > 1 {
            b.line_end(line - 1)
        } else {
            at
        };
    }
    let plain = |i: usize| b.unit(i).is_none_or(|u| u < 128);
    if right && plain(at) && plain(at + 1) {
        return at + 1;
    }
    if !right && plain(at - 1) && (at == edge + 1 || plain(at - 2)) {
        return at - 1;
    }

    // GraphemeCursor requests more context for a boundary crossing a chunk, including
    // regional indicator parity. Keep the common case bounded even on a very long line.
    let mut span = 64usize;
    loop {
        let mut lo = if right {
            at
        } else {
            at.saturating_sub(span).max(edge)
        };
        let mut hi = if right {
            at.saturating_add(span).min(edge)
        } else {
            at
        };
        if !right && lo > edge && b.unit(lo).is_some_and(|u| (0xdc00..=0xdfff).contains(&u)) {
            lo -= 1;
        }
        if right && hi < edge && b.unit(hi).is_some_and(|u| (0xdc00..=0xdfff).contains(&u)) {
            hi += 1;
        }
        let text = String::from_utf16_lossy(&b.slice(lo..hi));
        // Leave one virtual byte beyond an incomplete window so it is not considered the line boundary.
        let base = usize::from(!right && lo > edge);
        let end = base + text.len();
        let total = end + usize::from(right && hi < edge);
        let mut cursor =
            unicode_segmentation::GraphemeCursor::new(if right { base } else { end }, total, true);
        let boundary = if right {
            cursor.next_boundary(&text, base)
        } else {
            cursor.prev_boundary(&text, base)
        };
        if let Ok(Some(byte)) = boundary {
            return if right {
                at + text[..byte - base].encode_utf16().count()
            } else {
                at - text[byte - base..].encode_utf16().count()
            };
        }
        if lo == edge || hi == edge {
            return edge;
        }
        span = span.saturating_mul(2);
    }
}
pub fn visible(units: &[u16], column: usize, tab: usize) -> usize {
    let prefix = &units[..column.saturating_sub(1).min(units.len())];
    if prefix.iter().all(|u| matches!(u, 32..=126)) {
        return prefix.len();
    }
    String::from_utf16_lossy(&units[..column.saturating_sub(1).min(units.len())])
        .graphemes(true)
        .fold(0, |n, g| {
            n + width(g.chars().next().unwrap() as u32, n, tab)
        })
}
pub fn column_from_visible(units: &[u16], goal: usize, tab: usize) -> usize {
    let mut col = 1;
    let mut v = 0;
    for g in String::from_utf16_lossy(units).graphemes(true) {
        let w = width(g.chars().next().unwrap() as u32, v, tab);
        let n = g.encode_utf16().count();
        if v + w >= goal {
            return if goal.saturating_sub(v) <= v + w - goal {
                col
            } else {
                col + n
            };
        }
        col += n;
        v += w;
    }
    col
}
impl Context<'_> {
    pub(crate) fn total(&self, view: bool) -> usize {
        if view {
            self.rows.total(self.buffer.line_count())
        } else {
            self.buffer.line_count()
        }
    }
    pub fn bounds(&self, row: usize, view: bool) -> (usize, usize) {
        if !view {
            return (
                1,
                self.buffer.line_end(row) - self.buffer.line_start(row) + 1,
            );
        }
        let s = self.rows.segment(row);
        let end = self
            .rows
            .wrap
            .data(s.line)
            .and_then(|p| p.breaks.last().copied())
            .unwrap_or_else(|| self.buffer.line_end(s.line) - self.buffer.line_start(s.line))
            .min(s.end);
        (s.indent + 1, s.indent + end - s.start + 1)
    }
    pub fn content(&self, row: usize, view: bool) -> Vec<u16> {
        if !view {
            return self
                .buffer
                .slice(self.buffer.line_start(row)..self.buffer.line_end(row));
        }
        let s = self.rows.segment(row);
        let start = self.buffer.line_start(s.line);
        let mut text = vec![32; s.indent];
        if let Some(p) = self.rows.wrap.data(s.line) {
            text.extend(p.render_slice(self.buffer, s.line, s.start..s.end));
        } else {
            text.extend(self.buffer.slice(start..self.buffer.line_end(s.line)));
        }
        text
    }
    fn clip(&self, p: Position, view: bool) -> Position {
        let line = p.line.clamp(1, self.total(view));
        let (a, z) = self.bounds(line, view);
        Position::new(line, p.column.clamp(a, z))
    }
    pub fn input(&self, p: Position) -> usize {
        let p = self.clip(p, true);
        self.buffer
            .offset_at(self.rows.input(p.line, p.column - 1, self.buffer))
    }
    fn view_position(&self, offset: usize) -> Position {
        let (r, c) = self.rows.output(self.buffer.position_at(offset));
        Position::new(r, c + 1)
    }
    fn first_nonblank(&self, line: usize, view: bool) -> usize {
        self.content(line, view)
            .iter()
            .position(|u| !matches!(u, 9 | 32))
            .map_or(self.bounds(line, view).0, |i| i + 1)
    }
    fn blank(&self, line: usize, view: bool) -> bool {
        self.content(line, view).iter().all(|u| matches!(u, 9 | 32))
    }
    fn vertical(
        &self,
        p: Position,
        leftover: isize,
        target: isize,
        view: bool,
        allow_edge: bool,
    ) -> (Position, isize) {
        let (line, col) = (p.line, p.column);
        let max = self.total(view);
        let before = visible(&self.content(line, view), col, self.tab) as isize + leftover;
        let edge = if target < line as isize {
            line == 1 && col == 1
        } else {
            line == max && col == self.bounds(max, view).1
        };
        let line = target.clamp(1, max as isize) as usize;
        let (a, z) = self.bounds(line, view);
        let text = self.content(line, view);
        let col = if target < 1 {
            if allow_edge {
                a
            } else {
                col.clamp(a, z)
            }
        } else if target > max as isize {
            if allow_edge {
                z
            } else {
                col.clamp(a, z)
            }
        } else {
            column_from_visible(&text, before.max(0) as usize, self.tab).clamp(a, z)
        };
        (
            Position::new(line, col),
            if edge {
                0
            } else {
                before - visible(&text, col, self.tab) as isize
            },
        )
    }
    fn horizontal(&self, from: Position, right: bool, amount: usize) -> Position {
        let (a, z) = self.bounds(from.line, true);
        let col = from
            .column
            .saturating_add_signed(if right {
                amount.saturating_sub(1) as isize
            } else {
                -(amount.saturating_sub(1) as isize)
            })
            .clamp(a, z);
        if right && col == z {
            return if from.line < self.total(true) {
                let n = from.line + 1;
                Position::new(n, self.bounds(n, true).0)
            } else {
                Position::new(from.line, z)
            };
        }
        if !right && col == a {
            return if from.line > 1 {
                Position::new(from.line - 1, self.bounds(from.line - 1, true).1)
            } else {
                Position::new(1, a)
            };
        }
        let at = col - 1;
        let segment = self.rows.segment(from.line);
        if !self.sticky_tabs
            && self
                .rows
                .wrap
                .data(segment.line)
                .is_none_or(|p| p.chunks.is_empty())
        {
            let base = self.buffer.line_start(segment.line) + segment.start;
            let local = at.saturating_sub(segment.indent);
            let ascii = |i| self.buffer.unit(i).is_none_or(|u| u < 128);
            if right && ascii(base + local) && ascii(base + local + 1) {
                return Position::new(from.line, col + 1);
            }
            if !right
                && local > 0
                && ascii(base + local - 1)
                && (local == 1 || ascii(base + local - 2))
            {
                return Position::new(from.line, col - 1);
            }
        }
        let text = self.content(from.line, true);
        if self.sticky_tabs {
            let direction = if right {
                TabDirection::Right
            } else {
                TabDirection::Left
            };
            if let Some(next) =
                atomic_position(&text, at, self.tab, direction).filter(|next| *next + 1 >= a)
            {
                return Position::new(from.line, next + 1);
            }
        }
        let delta = if right {
            String::from_utf16_lossy(&text[at..])
                .graphemes(true)
                .next()
                .map_or(1, |s| s.encode_utf16().count()) as isize
        } else {
            -(String::from_utf16_lossy(&text[..at])
                .graphemes(true)
                .next_back()
                .map_or(1, |s| s.encode_utf16().count()) as isize)
        };
        self.clip(
            Position::new(from.line, col.saturating_add_signed(delta)),
            true,
        )
    }
    fn move_one(&self, state: State, a: &Arguments) -> State {
        let count = a.value.max(1);
        let c = state.cursor;
        let bp = self.buffer.position_at(c.active);
        let vp = self.clip(state.view, true);
        let mut view = true;
        let mut extra = 0isize;
        let mut dest = vp;
        match a.to.as_str() {
            "left" | "right" => {
                let right = a.to == "right";
                if !a.select && !c.range().is_empty() {
                    dest = self.view_position(if right {
                        c.range().end
                    } else {
                        c.range().start
                    })
                } else {
                    let n = if a.by == "halfLine" {
                        (self.bounds(vp.line, true).1 - 1).div_ceil(2)
                    } else {
                        count
                    };
                    dest = self.horizontal(vp, right, n);
                }
            }
            "up" | "down" => {
                let down = a.to == "down";
                view = a.by == "wrappedLine";
                let off = if !a.select && !c.range().is_empty() {
                    if down {
                        c.range().end
                    } else {
                        c.range().start
                    }
                } else {
                    c.active
                };
                let p = if view {
                    if off == c.active {
                        vp
                    } else {
                        self.view_position(off)
                    }
                } else {
                    self.buffer.position_at(off)
                };
                let delta = if down {
                    count as isize
                } else {
                    -(count as isize)
                };
                let mut target = (p.line as isize).saturating_add(delta);
                if a.by == "foldedLine" {
                    let visible = self.rows.model_to_folded_line(p.line);
                    let limit = self.rows.model_to_folded_line(self.buffer.line_count());
                    target = self
                        .rows
                        .folded_to_model_line(visible.saturating_add_signed(delta).clamp(1, limit))
                        as isize;
                    if target == p.line as isize {
                        return state;
                    }
                }
                (dest, extra) = self.vertical(
                    p,
                    if view {
                        state.view_leftover
                    } else {
                        state.leftover
                    },
                    target,
                    view,
                    true,
                );
            }
            "prevBlankLine" | "nextBlankLine" => {
                view = a.by == "wrappedLine";
                let p = if view { vp } else { bp };
                let n = self.total(view);
                let mut l = p.line;
                if a.to == "prevBlankLine" {
                    while l > 1 && self.blank(l, view) {
                        l -= 1
                    }
                    while l > 1 && !self.blank(l, view) {
                        l -= 1
                    }
                } else {
                    while l < n && self.blank(l, view) {
                        l += 1
                    }
                    while l < n && !self.blank(l, view) {
                        l += 1
                    }
                }
                dest = Position::new(l, self.bounds(l, view).0);
            }
            "wrappedLineStart" => dest.column = self.bounds(vp.line, true).0,
            "wrappedLineEnd" => dest.column = self.bounds(vp.line, true).1,
            "wrappedLineColumnCenter" => {
                let (a, z) = self.bounds(vp.line, true);
                dest.column = (a + z).div_ceil(2);
            }
            "wrappedLineFirstNonWhitespaceCharacter" => {
                dest.column = self.first_nonblank(vp.line, true)
            }
            "wrappedLineLastNonWhitespaceCharacter" => {
                dest.column = self
                    .content(vp.line, true)
                    .iter()
                    .rposition(|u| !matches!(u, 9 | 32))
                    .map_or(1, |i| i + 2)
            }
            "viewPortTop" | "viewPortBottom" | "viewPortCenter" => {
                view = false;
                let top = self.buffer.position_at(self.input(self.first));
                let z = self.buffer.position_at(self.input(self.last));
                let first = top.line + usize::from(top.column != 1);
                let line = match a.to.as_str() {
                    "viewPortTop" => (first + count - 1).min(z.line),
                    "viewPortBottom" => first.max((z.line + 1).saturating_sub(count)),
                    _ => (top.line + z.line).div_ceil(2),
                };
                dest = Position::new(line, self.first_nonblank(line, false));
            }
            "viewPortIfOutside" => {
                let top = self.first.line;
                let bottom = self.last.line.saturating_sub(1).max(1);
                if vp.line >= top && vp.line <= bottom {
                    return state;
                }
                let t = if vp.line > bottom { bottom } else { top };
                (dest, extra) = self.vertical(vp, state.view_leftover, t as isize, true, false);
            }
            "home" => {
                let first = self.first_nonblank(vp.line, true);
                view = vp.column != bp.column && vp.column != first;
                let p = if view { vp } else { bp };
                let first = self.first_nonblank(p.line, view);
                dest = Position::new(
                    p.line,
                    if p.column == first {
                        self.bounds(p.line, view).0
                    } else {
                        first
                    },
                );
            }
            "end" => {
                let vz = self.bounds(vp.line, true).1;
                let bz = self.bounds(bp.line, false).1;
                view = vp.column != vz && vz - vp.column != bz - bp.column;
                let p = if view { vp } else { bp };
                dest = Position::new(p.line, self.bounds(p.line, view).1);
            }
            "lineStart" | "lineEnd" | "top" | "bottom" => {
                view = false;
                dest = match a.to.as_str() {
                    "lineStart" => Position::new(bp.line, 1),
                    "lineEnd" => Position::new(bp.line, self.bounds(bp.line, false).1),
                    "top" => Position::new(1, 1),
                    _ => self.buffer.position_at(self.buffer.len()),
                };
            }
            _ => return state,
        }
        dest = self.clip(dest, view);
        let offset = if view {
            self.input(dest)
        } else {
            self.buffer.offset_at(dest)
        };
        let out = if view {
            dest
        } else {
            self.view_position(offset)
        };
        State {
            cursor: Cursor {
                anchor: if a.select { c.anchor } else { offset },
                active: offset,
            },
            view: out,
            leftover: extra,
            view_leftover: extra,
        }
    }
    pub fn move_states(&self, states: &mut Vec<State>, a: &Arguments) {
        if matches!(
            a.to.as_str(),
            "viewPortTop" | "viewPortBottom" | "viewPortCenter"
        ) {
            states.truncate(1);
        }
        for state in states.iter_mut() {
            *state = self.move_one(*state, a);
        }
    }
    pub fn move_to(&self, state: State, position: Position, select: bool) -> State {
        let active = self.buffer.offset_at(position);
        State::new(
            self.buffer,
            self.rows,
            Cursor {
                anchor: if select { state.cursor.anchor } else { active },
                active,
            },
        )
    }
}
