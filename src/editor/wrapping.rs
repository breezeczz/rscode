// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// monospaceLineBreaksComputer.ts and modelLineProjectionData.ts
#[cfg(windows)]
pub mod advanced;
mod incremental;
pub use incremental::reflow;
use serde::Deserialize;
use std::{borrow::Cow, ops::Range};
const DEFAULT_BEFORE: &str = "([{‘“〈《「『【〔（［｛｢£¥＄￡￥+＋";
const DEFAULT_AFTER:&str=" \t})]?|/&.,;¢°′″‰℃、。｡､￠，．：；？！％・･ゝゞヽヾーァィゥェォッャュョヮヵヶぁぃぅぇぉっゃゅょゎゕゖㇰㇱㇲㇳㇴㇵㇶㇷㇸㇹㇺㇻㇼㇽㇾㇿ々〻ｧｨｩｪｫｬｭｮｯｰ”〉》」』】〕）］｝｣";
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    None,
    Before,
    After,
    Ideograph,
}
pub struct Classifier {
    ascii: [Class; 256],
    others: std::collections::HashMap<u16, Class>,
}
impl Default for Classifier {
    fn default() -> Self {
        Self::new(DEFAULT_BEFORE, DEFAULT_AFTER)
    }
}
impl Classifier {
    pub fn new(before: &str, after: &str) -> Self {
        let mut c = Self {
            ascii: [Class::None; 256],
            others: Default::default(),
        };
        for (s, style) in [(before, Class::Before), (after, Class::After)] {
            for u in s.encode_utf16() {
                if u < 256 {
                    c.ascii[u as usize] = style
                } else {
                    c.others.insert(u, style);
                }
            }
        }
        c
    }
    fn get(&self, u: u16) -> Class {
        if u < 256 {
            self.ascii[u as usize]
        } else if matches!(u,0x3040..=0x30ff|0x3400..=0x4dbf|0x4e00..=0x9fff) {
            Class::Ideograph
        } else {
            self.others.get(&u).copied().unwrap_or(Class::None)
        }
    }
}
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Injection {
    pub offset: usize,
    pub text: String,
    pub width: Option<f64>,
    #[serde(default)]
    pub stops: u8,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineBreakRules {
    pub tab_size: usize,
    pub indent: usize,
    pub keep_all: bool,
    pub escaped: bool,
    pub two_cell: bool,
    pub before: Option<std::sync::Arc<str>>,
    pub after: Option<std::sync::Arc<str>>,
}
impl Default for LineBreakRules {
    fn default() -> Self {
        Self {
            tab_size: 4,
            indent: 1,
            keep_all: false,
            escaped: false,
            two_cell: false,
            before: None,
            after: None,
        }
    }
}
impl LineBreakRules {
    pub fn classifier(&self) -> Classifier {
        Classifier::new(
            self.before.as_deref().unwrap_or(DEFAULT_BEFORE),
            self.after.as_deref().unwrap_or(DEFAULT_AFTER),
        )
    }
    pub fn options(&self, columns: usize, widths: [f64; 3]) -> Options {
        Options {
            columns: (columns > 0).then_some(columns),
            tab_size: self.tab_size,
            indent: self.indent,
            keep_all: self.keep_all,
            escaped: self.escaped,
            two_cell: self.two_cell,
            half_width: widths[0],
            full_width: widths[1],
            font_size: widths[2],
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub columns: Option<usize>,
    pub tab_size: usize,
    pub indent: usize,
    pub keep_all: bool,
    pub escaped: bool,
    pub two_cell: bool,
    pub half_width: f64,
    pub full_width: f64,
    pub font_size: f64,
}
impl Options {
    pub fn editor(columns: usize) -> Self {
        Self {
            columns: Some(columns.max(1)),
            tab_size: 4,
            indent: 1,
            keep_all: false,
            escaped: false,
            two_cell: false,
            half_width: 7.7,
            full_width: 15.4,
            font_size: 14.,
        }
    }
    fn char_width(self, c: u16, col: f64) -> f64 {
        match c {
            9 => self.tab_size as f64 - col % self.tab_size as f64,
            0x2e80..=0xd7af | 0xf900..=0xfaff | 0xff01..=0xff5e | 0xffe0..=0xffe6 => {
                if self.two_cell {
                    2.
                } else {
                    self.full_width / self.half_width
                }
            }
            0..=31 => self.full_width / self.half_width,
            _ => 1.,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct LineProjection {
    pub breaks: Vec<usize>,
    pub columns: Vec<f64>,
    pub indent: usize,
    injections: Vec<(usize, usize)>,
    pub chunks: std::sync::Arc<[Injection]>,
}
#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Affinity {
    None,
    Left,
    Right,
    LeftOfInjected,
    RightOfInjected,
}
impl LineProjection {
    pub fn plain(breaks: Vec<usize>, columns: Vec<f64>, indent: usize) -> Self {
        Self {
            breaks,
            columns,
            indent,
            injections: vec![],
            chunks: Default::default(),
        }
    }
    pub fn from_parts(
        breaks: Vec<usize>,
        columns: Vec<f64>,
        indent: usize,
        chunks: Vec<Injection>,
    ) -> Self {
        let injections = chunks
            .iter()
            .map(|i| (i.offset, i.text.encode_utf16().count()))
            .collect();
        Self {
            breaks,
            columns,
            indent,
            injections,
            chunks: chunks.into(),
        }
    }
    pub fn projected_offset(&self, offset: usize, affinity: Affinity) -> usize {
        let mut injected = offset;
        for &(at, len) in &self.injections {
            if offset < at || (offset == at && affinity != Affinity::Right) {
                break;
            }
            injected += len;
        }
        injected
    }
    pub fn output(&self, offset: usize, affinity: Affinity) -> (usize, usize) {
        self.output_projected(self.projected_offset(offset, affinity), affinity)
    }
    fn output_projected(&self, injected: usize, affinity: Affinity) -> (usize, usize) {
        let i = self
            .breaks
            .partition_point(|&b| {
                if affinity == Affinity::Left {
                    b < injected
                } else {
                    b <= injected
                }
            })
            .min(self.breaks.len() - 1);
        let start = if i == 0 { 0 } else { self.breaks[i - 1] };
        (i, injected - start + if i == 0 { 0 } else { self.indent })
    }
    pub fn input(&self, row: usize, column: usize) -> usize {
        let offset = if row == 0 {
            column
        } else {
            self.breaks[row - 1] + column.saturating_sub(self.indent)
        };
        self.original_offset(offset)
    }
    pub fn original_offset(&self, mut offset: usize) -> usize {
        for &(at, len) in &self.injections {
            if offset <= at {
                break;
            }
            offset = if offset < at + len { at } else { offset - len };
        }
        offset
    }
}
impl LineProjection {
    pub fn normalize(&self, row: usize, col: usize, affinity: Affinity) -> (usize, usize) {
        let start = if row == 0 { 0 } else { self.breaks[row - 1] };
        let virtual_indent = if row == 0 { 0 } else { self.indent };
        let projected = start + col.saturating_sub(virtual_indent);
        let mut skipped = 0;
        for (i, &(at, length)) in self.injections.iter().enumerate() {
            let left = at + skipped;
            let right = left + length;
            skipped += length;
            if projected < left {
                break;
            }
            if projected > right {
                continue;
            }
            let mut dest = projected;
            match affinity {
                Affinity::None => {
                    let stops = self.chunks[i].stops;
                    if !(projected == right && matches!(stops, 0 | 1)) {
                        dest = left;
                        if !matches!(stops, 0 | 2) {
                            for j in (0..i).rev() {
                                if self.injections[j].0 != at
                                    || matches!(self.chunks[j].stops, 0 | 1)
                                {
                                    break;
                                }
                                dest -= self.injections[j].1;
                                if matches!(self.chunks[j].stops, 0 | 2) {
                                    break;
                                }
                            }
                        }
                    }
                }
                Affinity::Left | Affinity::LeftOfInjected => {
                    dest = left
                        - self.injections[..i]
                            .iter()
                            .rev()
                            .take_while(|x| x.0 == at)
                            .map(|x| x.1)
                            .sum::<usize>();
                }
                Affinity::Right | Affinity::RightOfInjected => {
                    dest = right
                        + self.injections[i + 1..]
                            .iter()
                            .take_while(|x| x.0 == at)
                            .map(|x| x.1)
                            .sum::<usize>();
                }
            }
            if dest != projected {
                return self.output_projected(dest, affinity);
            }
            break;
        }
        if affinity == Affinity::Left && row > 0 && col == self.indent {
            let prev = row - 1;
            return (
                prev,
                self.breaks[prev] - if prev == 0 { 0 } else { self.breaks[prev - 1] }
                    + if prev == 0 { 0 } else { self.indent },
            );
        }
        if affinity == Affinity::Right
            && row + 1 < self.breaks.len()
            && projected == self.breaks[row]
        {
            return (row + 1, self.indent);
        }
        (row, col)
    }
    pub fn render_slice(
        &self,
        b: &crate::editor::piece_tree::PieceTree,
        line: usize,
        r: std::ops::Range<usize>,
    ) -> Vec<u16> {
        let base = b.line_start(line);
        let original_end = b.line_end(line) - base;
        let mut prev = 0;
        let mut shift = 0;
        let mut out = Vec::with_capacity(r.len().min(65536));
        for chunk in self.chunks.iter() {
            let at = chunk.offset.min(original_end);
            let a = (prev + shift).max(r.start);
            let z = (at + shift).min(r.end);
            if a < z {
                out.extend(b.slice(base + a - shift..base + z - shift));
            }
            if at + shift >= r.end {
                return out;
            }
            let units: Vec<_> = chunk.text.encode_utf16().collect();
            let first = r.start.saturating_sub(at + shift).min(units.len());
            let last = r.end.saturating_sub(at + shift).min(units.len());
            out.extend_from_slice(&units[first..last]);
            shift += units.len();
            prev = at;
        }
        let a = (prev + shift).max(r.start);
        let z = (original_end + shift).min(r.end);
        if a < z {
            out.extend(b.slice(base + a - shift..base + z - shift));
        }
        out
    }
}
pub fn visible_unit_width(u: u16) -> usize {
    1 + usize::from(matches!(u,0x2e80..=0xd7af|0xf900..=0xfaff|0xff01..=0xff5e|0xffe0..=0xffe6))
}
fn can_break(previous: Class, c: u16, class: Class, keep_all: bool) -> bool {
    c != 32
        && ((previous == Class::After && class != Class::After)
            || (previous != Class::Before && class == Class::Before)
            || (!keep_all && previous == Class::Ideograph && class != Class::After)
            || (!keep_all && class == Class::Ideograph && previous != Class::Before))
}
fn escaped_break(text: &[u16], i: usize) -> bool {
    if i < 2 || text[i - 1] != 110 {
        return false;
    }
    let slashes = text[..i - 1].iter().rev().take_while(|&&c| c == 92).count();
    slashes < i - 1 && slashes % 2 == 1
}
struct InjectedLine<'a> {
    text: Cow<'a, [u16]>,
    fixed: Vec<(Range<usize>, f64)>,
    offsets: Vec<(usize, usize)>,
}
impl<'a> InjectedLine<'a> {
    fn new(original: &'a [u16], injected: &[Injection]) -> Self {
        let mut fixed: Vec<(Range<usize>, f64)> = Vec::new();
        let mut offsets = Vec::with_capacity(injected.len());
        let text = if injected.is_empty() {
            Cow::Borrowed(original)
        } else {
            let mut units = Vec::new();
            let mut previous = 0;
            for part in injected {
                let at = part.offset.clamp(previous, original.len());
                units.extend_from_slice(&original[previous..at]);
                let start = units.len();
                units.extend(part.text.encode_utf16());
                if let Some(width) = part.width {
                    fixed.push((start..units.len(), width));
                }
                offsets.push((at, units.len() - start));
                previous = at;
            }
            units.extend_from_slice(&original[previous..]);
            Cow::Owned(units)
        };
        Self {
            text,
            fixed,
            offsets,
        }
    }
}
pub fn project(
    original: &[u16],
    injected: &[Injection],
    o: Options,
    classifier: &Classifier,
) -> Option<LineProjection> {
    let InjectedLine {
        text,
        fixed,
        offsets,
    } = InjectedLine::new(original, injected);
    let len = text.len();
    if o.columns.is_none() || len <= 1 {
        return (!offsets.is_empty()).then_some(LineProjection {
            breaks: vec![len],
            columns: vec![],
            indent: 0,
            injections: offsets,
            chunks: injected.into(),
        });
    }
    let cap = o.columns.unwrap() as f64;
    let indent = wrapped_indent(&text, o, cap, fixed.first().map(|(r, _)| r.start));
    let wrapped = (cap - indent as f64) * o.half_width;
    let mut ceiling = cap * o.half_width;
    let span_width = |r: &Range<usize>, start: f64| {
        text[r.clone()]
            .iter()
            .fold(0., |w, &c| w + o.char_width(c, start + w))
    };
    let (mut i, mut fi, mut col, mut pixels, mut prev) =
        if let Some((r, em)) = fixed.first().filter(|(r, _)| r.start == 0) {
            (r.end, 1, span_width(r, 0.), em * o.font_size, Class::None)
        } else if (0xd800..=0xdbff).contains(&text[0]) {
            (2, 0, 2., 2. * o.half_width, classifier.get(text[1]))
        } else {
            let w = o.char_width(text[0], 0.);
            (1, 0, w, w * o.half_width, classifier.get(text[0]))
        };
    let escaped =
        o.escaped && original.contains(&34) && original.windows(2).any(|s| s == [92, 110]);
    let (mut last, mut last_col, mut last_pixel) = (0, 0., 0.);
    let mut breaks = vec![];
    let mut columns = vec![];
    while i < len {
        let from = i;
        let mut code = text[i];
        let (class, width, pixel_width) =
            if let Some((r, em)) = fixed.get(fi).filter(|(r, _)| r.start == i) {
                i = r.end;
                fi += 1;
                code = 0;
                (Class::None, span_width(r, col), em * o.font_size)
            } else if (0xd800..=0xdbff).contains(&code) {
                i += 2;
                (Class::None, 2., 2. * o.half_width)
            } else {
                i += 1;
                let w = o.char_width(code, col);
                (classifier.get(code), w, w * o.half_width)
            };
        let force = escaped && escaped_break(&text, from);
        if force || can_break(prev, code, class, o.keep_all) {
            last = from;
            last_col = col;
            last_pixel = pixels;
        }
        col += width;
        pixels += pixel_width;
        if pixels > ceiling || force {
            if last == 0 || pixels - last_pixel > wrapped {
                last = from;
                last_col = col - width;
                last_pixel = pixels - pixel_width;
            }
            if last > breaks.last().copied().unwrap_or(0) {
                breaks.push(last);
                columns.push(last_col);
                ceiling = last_pixel + wrapped;
                last = 0;
            }
        }
        prev = class;
    }
    if breaks.is_empty() && offsets.is_empty() {
        return None;
    }
    breaks.push(len);
    columns.push(col);
    Some(LineProjection {
        breaks,
        columns,
        indent,
        injections: offsets,
        chunks: injected.into(),
    })
}

fn wrapped_indent(text: &[u16], o: Options, cap: f64, first_fixed: Option<usize>) -> usize {
    let mut indent = 0usize;
    if o.indent != 0 {
        if let Some(first) = text.iter().position(|c| !matches!(c, 9 | 32)) {
            for (i, &c) in text[..first].iter().enumerate() {
                if first_fixed == Some(i) {
                    break;
                }
                indent += if c == 9 {
                    o.tab_size - indent % o.tab_size
                } else {
                    1
                };
            }
            for _ in 1..o.indent {
                indent += o.tab_size - indent % o.tab_size;
            }
            if indent as f64
                + if o.two_cell {
                    2.
                } else {
                    o.full_width / o.half_width
                }
                > cap
            {
                indent = 0
            }
        }
    }
    indent
}
