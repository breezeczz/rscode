// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// cursorWordOperations.ts, wordCharacterClassifier.ts, wordOperations.ts and wordPartOperations.ts
use super::{Cursor, PieceTree, Position, Target, TextModel, Transaction};
use std::ops::Range;
mod registry;
pub use registry::ACTIONS;
pub const DEFAULT_SEPARATORS: &str = "`~!@#$%^&*()-=+[{]}\\|;:'\",.<>/?";
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Boundary {
    Start,
    End,
    Fast,
    Accessibility,
    Part,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WordAction {
    Move {
        right: bool,
        kind: Boundary,
        select: bool,
    },
    Delete {
        right: bool,
        kind: Boundary,
        whitespace: bool,
    },
    Inside,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Punct,
}
struct Word {
    a: usize,
    z: usize,
    kind: Class,
    adjacent: Class,
}
struct Line<'a> {
    units: Vec<u16>,
    separators: &'a [u16],
    segments: Vec<Range<usize>>,
    base: usize,
}
#[cfg(windows)]
fn intl_words(text: &[u16], locale: &str) -> Vec<Range<usize>> {
    use std::{
        ffi::{c_char, c_void, CString},
        ptr::null_mut,
    };
    #[link(name = "icu")]
    extern "C" {
        fn ubrk_open(
            kind: i32,
            locale: *const c_char,
            text: *const u16,
            len: i32,
            error: *mut i32,
        ) -> *mut c_void;
        fn ubrk_first(it: *mut c_void) -> i32;
        fn ubrk_next(it: *mut c_void) -> i32;
        fn ubrk_getRuleStatus(it: *mut c_void) -> i32;
        fn ubrk_close(it: *mut c_void);
    }
    let Ok(locale) = CString::new(locale) else {
        return vec![];
    };
    let Ok(len) = i32::try_from(text.len()) else {
        return vec![];
    };
    let mut status = 0;
    let mut out = Vec::new();
    unsafe {
        let it = ubrk_open(
            1,
            locale.as_ptr(),
            if text.is_empty() {
                null_mut()
            } else {
                text.as_ptr()
            },
            len,
            &mut status,
        );
        if it.is_null() {
            return out;
        }
        if status <= 0 {
            let mut prev = ubrk_first(it);
            loop {
                let next = ubrk_next(it);
                if next < 0 {
                    break;
                }
                if ubrk_getRuleStatus(it) >= 100 {
                    out.push(prev as usize..next as usize);
                }
                prev = next;
            }
        }
        ubrk_close(it);
    }
    out
}
#[cfg(not(windows))]
fn intl_words(text: &[u16], _: &str) -> Vec<Range<usize>> {
    use unicode_segmentation::UnicodeSegmentation;
    let s = String::from_utf16_lossy(text);
    s.unicode_word_indices()
        .map(|(i, w)| {
            let a = s[..i].encode_utf16().count();
            a..a + w.encode_utf16().count()
        })
        .collect()
}
impl<'a> Line<'a> {
    fn new(b: &PieceTree, n: usize, separators: &'a [u16], locale: Option<&str>) -> Self {
        let base = b.line_start(n);
        let units = b.slice(base..b.line_end(n));
        let segments = locale.map_or_else(Vec::new, |l| intl_words(&units, l));
        Self {
            units,
            separators,
            segments,
            base,
        }
    }
    fn class(&self, i: usize) -> Class {
        let c = self.units[i];
        if matches!(c, 9 | 32) {
            Class::Space
        } else if self.separators.contains(&c) {
            Class::Punct
        } else {
            Class::Word
        }
    }
    fn previous(&self, at: usize) -> Option<Word> {
        let intl = self.segments.iter().rev().find(|s| s.start < at);
        let mut word = None;
        for i in (0..at).rev() {
            let class = self.class(i);
            if let Some(s) = intl.filter(|s| s.start == i) {
                return Some(Word {
                    a: s.start,
                    z: s.end,
                    kind: Class::Word,
                    adjacent: class,
                });
            }
            if let Some(kind) = word {
                if class != kind {
                    return Some(self.word_starting_at(i + 1, kind, class));
                }
            }
            if class != Class::Space {
                word = Some(class);
            }
        }
        word.map(|kind| self.word_starting_at(0, kind, Class::Space))
    }
    fn word_starting_at(&self, a: usize, kind: Class, adjacent: Class) -> Word {
        let stop = self.segments.iter().find(|s| s.start >= a).map(|s| s.end);
        let z = (a..self.units.len())
            .find(|&i| Some(i) == stop || self.class(i) != kind)
            .unwrap_or(self.units.len());
        Word {
            a,
            z,
            kind,
            adjacent,
        }
    }
    fn next(&self, at: usize) -> Option<Word> {
        let intl = self.segments.iter().find(|s| s.start >= at);
        let mut word = None;
        for i in at..self.units.len() {
            let class = self.class(i);
            if let Some(s) = intl.filter(|s| s.start == i) {
                return Some(Word {
                    a: s.start,
                    z: s.end,
                    kind: Class::Word,
                    adjacent: class,
                });
            }
            if let Some(kind) = word {
                if class != kind {
                    return Some(self.word_ending_at(i, kind, class));
                }
            }
            if class != Class::Space {
                word = Some(class);
            }
        }
        word.map(|kind| self.word_ending_at(self.units.len(), kind, Class::Space))
    }
    fn word_ending_at(&self, z: usize, kind: Class, adjacent: Class) -> Word {
        let stop = self
            .segments
            .iter()
            .rev()
            .find(|s| s.start < z)
            .map(|s| s.start);
        let mut a = z;
        while a > 0 {
            if self.class(a - 1) != kind {
                break;
            }
            a -= 1;
            if Some(a) == stop {
                break;
            }
        }
        Word {
            a,
            z,
            kind,
            adjacent,
        }
    }
    fn part_break(&self, i: usize, right: bool) -> bool {
        let (a, b) = (self.units[i - 1], self.units[i]);
        let alpha = |u| matches!(u,97..=122|48..=57);
        let upper = |u| matches!(u, 65..=90);
        [95, 45].into_iter().any(|c| {
            if right {
                a != c && b == c
            } else {
                a == c && b != c
            }
        }) || (alpha(a) && upper(b))
            || (upper(a) && upper(b) && self.units.get(i + 1).copied().is_some_and(alpha))
    }
    fn delete_inside(&self, b: &PieceTree, n: usize, at: usize, only_word: bool) -> Range<usize> {
        let len = self.units.len();
        if len == 0 {
            return if n > 1 {
                b.line_end(n - 1)..self.base
            } else {
                self.base..b.line_start(n + 1)
            };
        }
        let left = at.saturating_sub(1);
        let right = at.min(len - 1);
        let space = |i| self.class(i) == Class::Space;
        if space(left) && space(right) {
            let mut a = left;
            let mut z = right + 1;
            while a > 0 && space(a - 1) {
                a -= 1
            }
            while z < len && space(z) {
                z += 1
            }
            return self.base + a..self.base + z;
        }
        let prev = self.previous(at);
        let next = self.next(at);
        let hit = prev
            .as_ref()
            .filter(|w| w.a <= at && at <= w.z)
            .or_else(|| next.as_ref().filter(|w| w.a <= at && at <= w.z));
        let (a, z) = if let Some(w) = hit {
            let (mut a, mut z) = (w.a, w.z);
            if !only_word {
                while z < len && space(z) {
                    z += 1
                }
                if z == w.z {
                    while a > 0 && space(a - 1) {
                        a -= 1;
                    }
                }
            }
            (a, z)
        } else {
            match (prev, next) {
                (Some(p), Some(q)) => (p.z, q.a),
                (Some(w), _) | (_, Some(w)) => (w.a, w.z),
                _ => (0, len),
            }
        };
        self.base + a.min(at)..self.base + z.max(at)
    }
}
struct Context<'a> {
    b: &'a PieceTree,
    sep: Vec<u16>,
    locale: Option<&'a str>,
    multi: bool,
}
impl Context<'_> {
    fn part(&self, at: usize, right: bool) -> usize {
        let p = self.b.position_at(at);
        let l = Line::new(self.b, p.line, &self.sep, None);
        let i = p.column - 1;
        if right {
            if i == l.units.len() {
                self.b.line_start(p.line + 1)
            } else {
                l.base
                    + (i + 1..l.units.len())
                        .find(|&k| l.part_break(k, true))
                        .unwrap_or(l.units.len())
            }
        } else if i == 0 {
            if p.line > 1 {
                self.b.line_end(p.line - 1)
            } else {
                0
            }
        } else {
            l.base + (1..i).rev().find(|&k| l.part_break(k, false)).unwrap_or(0)
        }
    }
    fn movement(&self, at: usize, right: bool, kind: Boundary) -> usize {
        use Boundary::*;
        if kind == Part {
            let a = self.movement(at, right, Start);
            let z = self.movement(at, right, End);
            let p = self.part(at, right);
            return if right {
                a.min(z).min(p)
            } else {
                a.max(z).max(p)
            };
        }
        let mut pos = self.b.position_at(at);
        let mut crossed = false;
        if right && at == self.b.line_end(pos.line) && pos.line < self.b.line_count() {
            pos = Position::new(pos.line + 1, 1);
            crossed = true;
        } else if !right && pos.column == 1 && pos.line > 1 {
            pos = self.b.position_at(self.b.line_end(pos.line - 1));
        }
        let l = Line::new(self.b, pos.line, &self.sep, self.locale);
        let i = pos.column - 1;
        let end = l.units.len();
        if !right {
            let mut w = l.previous(i);
            match kind {
                Fast if !self.multi
                    && w.as_ref().is_some_and(|w| {
                        w.kind == Class::Punct && w.z - w.a == 1 && w.adjacent == Class::Word
                    }) =>
                {
                    w = l.previous(w.unwrap().a)
                }
                Accessibility => {
                    while let Some(a) = w.as_ref().filter(|w| w.kind == Class::Punct).map(|w| w.a) {
                        w = l.previous(a);
                    }
                }
                End if w.as_ref().is_some_and(|w| i <= w.z) => w = l.previous(w.unwrap().a),
                _ => {}
            }
            l.base + w.map_or(0, |w| if kind == End { w.z } else { w.a })
        } else {
            let mut w = l.next(i);
            match kind {
                End if w.as_ref().is_some_and(|w| {
                    w.kind == Class::Punct && w.z - w.a == 1 && w.adjacent == Class::Word
                }) =>
                {
                    w = l.next(w.unwrap().z)
                }
                Accessibility => {
                    while let Some(z) = w
                        .as_ref()
                        .filter(|w| w.kind == Class::Punct || (!crossed && w.a <= i))
                        .map(|w| w.z)
                    {
                        w = l.next(z)
                    }
                }
                Start | Fast if !crossed && w.as_ref().is_some_and(|w| i >= w.a) => {
                    w = l.next(w.unwrap().z)
                }
                _ => {}
            }
            l.base + w.map_or(end, |w| if kind == End { w.z } else { w.a })
        }
    }
    fn delete(&self, at: usize, right: bool, kind: Boundary, whitespace: bool) -> Range<usize> {
        if kind == Boundary::Part {
            let a = self.delete(at, right, Boundary::Start, whitespace);
            let z = self.delete(at, right, Boundary::End, whitespace);
            let p = self.part(at, right);
            return if right {
                at..a.end.min(z.end).min(p)
            } else {
                a.start.max(z.start).max(p)..at
            };
        }
        let p = self.b.position_at(at);
        let l = Line::new(self.b, p.line, &self.sep, self.locale);
        let i = p.column - 1;
        if right {
            let len = l.units.len();
            if whitespace {
                let z = (i..len)
                    .find(|&k| l.class(k) != Class::Space)
                    .unwrap_or(len);
                if z > i {
                    return at..l.base + z;
                }
            }
            let mut w = l.next(i);
            if kind == Boundary::Start && w.as_ref().is_some_and(|w| i >= w.a) {
                w = l.next(w.unwrap().z);
            }
            let z = if let Some(w) = w {
                l.base + if kind == Boundary::End { w.z } else { w.a }
            } else if i < len || p.line == self.b.line_count() {
                l.base + len
            } else {
                let next = Line::new(self.b, p.line + 1, &self.sep, self.locale);
                next.base + next.next(0).map_or(next.units.len(), |w| w.a)
            };
            at..z
        } else {
            if whitespace {
                let a = (0..i)
                    .rev()
                    .find(|&k| l.class(k) != Class::Space)
                    .map_or(0, |k| k + 1);
                if i - a > 1 {
                    return l.base + a..at;
                }
            }
            let mut w = l.previous(i);
            if kind == Boundary::End && w.as_ref().is_some_and(|w| i <= w.z) {
                w = l.previous(w.unwrap().a);
            }
            let a = if let Some(w) = w {
                l.base + if kind == Boundary::Start { w.a } else { w.z }
            } else if i == 0 && p.line > 1 {
                self.b.line_end(p.line - 1)
            } else {
                l.base
            };
            a..at
        }
    }
}
#[derive(Default, serde::Deserialize)]
pub struct PairDeletion {
    pub mode: String,
    pub quotes: String,
    pub brackets: String,
    pub pairs: Vec<(String, String)>,
    pub closed: Vec<usize>,
}
impl PairDeletion {
    pub fn accepts(&self, b: &PieceTree, at: usize) -> bool {
        if at == 0
            || self.mode == "never"
            || self.mode.is_empty()
            || self.mode == "auto" && !self.closed.contains(&at)
        {
            return false;
        }
        let Some(a) = b.unit(at - 1) else {
            return false;
        };
        let Some(z) = b.unit(at) else { return false };
        if matches!(a, 34 | 39 | 96) {
            if self.quotes == "never" {
                return false;
            }
        } else if self.brackets == "never" {
            return false;
        }
        self.pairs
            .iter()
            .any(|(x, y)| x.encode_utf16().eq([a]) && y.encode_utf16().eq([z]))
    }
}
pub fn run(
    m: &mut TextModel,
    action: WordAction,
    separators: &str,
    locale: Option<&str>,
    only_word: bool,
    pairs: &PairDeletion,
) -> Result<(), String> {
    let b = &m.buffer;
    let ctx = Context {
        b,
        sep: separators.encode_utf16().collect(),
        locale,
        multi: m.cursors.len() > 1,
    };
    if let WordAction::Move {
        right,
        kind,
        select,
    } = action
    {
        let mut result = vec![];
        for c in &m.cursors {
            let dest = ctx.movement(c.active, right, kind);
            let c = Cursor {
                anchor: if select { c.anchor } else { dest },
                active: dest,
            };
            if !result.contains(&c) {
                result.push(c);
            }
        }
        m.cursors = result;
        m.stop_group();
        return Ok(());
    }
    let mut tx = Transaction::default();
    let mut ranges = vec![];
    for c in &m.cursors {
        let r = if !c.range().is_empty() {
            c.range()
        } else {
            match action {
                WordAction::Delete {
                    right,
                    kind,
                    whitespace,
                } => {
                    if !right && kind != Boundary::Part && pairs.accepts(b, c.active) {
                        c.active - 1..c.active + 1
                    } else {
                        ctx.delete(c.active, right, kind, whitespace)
                    }
                }
                WordAction::Inside => {
                    let p = b.position_at(c.active);
                    Line::new(b, p.line, &ctx.sep, locale).delete_inside(
                        b,
                        p.line,
                        p.column - 1,
                        only_word,
                    )
                }
                _ => unreachable!(),
            }
        };
        ranges.push(r);
    }
    // Overlapping deletion commands share the portion of the document they remove.
    let mut sorted = ranges.clone();
    sorted.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = vec![];
    for r in sorted {
        if let Some(last) = merged.last_mut() {
            if r.start < last.end {
                last.end = last.end.max(r.end);
                continue;
            }
        }
        merged.push(r);
    }
    for r in merged {
        tx.edit(b, r, "");
    }
    for r in ranges {
        tx.targets
            .push(Target::Track(Cursor::at(r.start), super::Stickiness::After));
    }
    tx.apply(m)
}
