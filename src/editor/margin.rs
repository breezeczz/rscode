// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// glyphLanesModel.ts, glyphMargin.ts, linesDecorations.ts and EditorLayoutInfoComputer.computeLayout.
use super::core::Range;
use std::cmp::Ordering;
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Lane {
    Left = 1,
    #[default]
    Center = 2,
    Right = 3,
}
impl Lane {
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];
    pub fn from_number(i: u64) -> Self {
        match i {
            1 => Self::Left,
            3 => Self::Right,
            _ => Self::Center,
        }
    }
    fn bit(self) -> u8 {
        1 << (self as u8 - 1)
    }
}
#[derive(Clone, Debug)]
pub struct GlyphLanes {
    bits: Vec<u8>,
    persist: u8,
    pub required: usize,
}
impl Default for GlyphLanes {
    fn default() -> Self {
        Self {
            bits: vec![],
            persist: 0,
            required: 1,
        }
    }
}
impl GlyphLanes {
    pub fn reset(&mut self, max_line: usize) {
        let bytes = ((max_line + 1) * 3).div_ceil(8);
        if self.bits.len() < bytes {
            self.bits = vec![0; bytes]
        } else {
            self.bits.fill(0);
        }
        // Persisted lanes belong to the view model and survive a recomputation.
        self.required = 1;
    }
    fn mask(&self, line: usize) -> u8 {
        let bit = line * 3;
        let word = u16::from(*self.bits.get(bit / 8).unwrap_or(&0))
            | (u16::from(*self.bits.get(bit / 8 + 1).unwrap_or(&0)) << 8);
        ((word >> (bit % 8)) as u8 & 7) | self.persist
    }
    pub fn push(&mut self, lane: Lane, range: RangeInclusive<usize>, persist: bool) {
        if persist {
            self.persist |= lane.bit();
        }
        for n in range {
            let bit = 3 * n + lane as usize - 1;
            if let Some(byte) = self.bits.get_mut(bit / 8) {
                *byte |= 1 << (bit % 8);
            }
            self.required = self.required.max(self.mask(n).count_ones() as usize);
        }
    }
    pub fn at(&self, line: usize) -> impl Iterator<Item = Lane> {
        let mask = self.mask(line);
        let bits = if mask == 0 { Lane::Center.bit() } else { mask };
        Lane::ALL.into_iter().filter(move |l| bits & l.bit() != 0)
    }
    pub fn recompute(&mut self, mut sources: Vec<(Range, Lane, bool)>) {
        sources.sort_by_key(|(r, ..)| (r.start, r.end));
        self.reset(sources.iter().map(|(r, ..)| r.end.line).max().unwrap_or(0));
        for (r, l, p) in sources {
            self.push(l, r.start.line..=r.end.line, p);
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Layout {
    pub glyph_left: f32,
    pub glyph_width: f32,
    pub number_left: f32,
    pub number_width: f32,
    pub decoration_left: f32,
    pub decoration_width: f32,
    pub content_left: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct LayoutOptions {
    pub glyph: bool,
    pub numbers: bool,
    pub min_digits: usize,
    pub digit_width: f32,
    pub line_height: f32,
    pub base_decoration_width: f32,
    pub folding_controls: bool,
}
impl LayoutOptions {
    pub fn compute(self, digits: usize, lanes: usize, minimap_left_width: f32) -> Layout {
        let glyph_width = if self.glyph {
            self.line_height.trunc() * lanes as f32
        } else {
            0.
        };
        let number_width = if self.numbers {
            (digits.max(self.min_digits) as f32 * self.digit_width).round()
        } else {
            0.
        };
        let decoration_width =
            self.base_decoration_width + if self.folding_controls { 16. } else { 0. };
        let number_left = minimap_left_width + glyph_width;
        let decoration_left = number_left + number_width;
        Layout {
            glyph_left: minimap_left_width,
            glyph_width,
            number_left,
            number_width,
            decoration_left,
            decoration_width,
            content_left: decoration_left + decoration_width,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Glyph<'a> {
    pub rows: RangeInclusive<usize>,
    pub lane: Lane,
    pub z: i32,
    pub kind: GlyphKind<'a>,
}
#[derive(Clone, Copy, Debug)]
pub enum GlyphKind<'a> {
    Decoration(&'a str),
    Widget(&'a str),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedGlyph {
    pub row: usize,
    pub slot: isize,
    pub classes: String,
    pub widget: bool,
}
struct Request<'a> {
    row: usize,
    slot: isize,
    z: i32,
    kind: GlyphKind<'a>,
}
fn class_order(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}
pub fn glyphs(
    lanes: &GlyphLanes,
    visible: RangeInclusive<usize>,
    mut model_line: impl FnMut(usize) -> usize,
    items: &[Glyph<'_>],
) -> Vec<PlacedGlyph> {
    let mut requests = vec![];
    for glyph in items {
        let first = (*glyph.rows.start()).max(*visible.start());
        let last = (*glyph.rows.end()).min(*visible.end());
        for row in first..=last {
            let slot = lanes
                .at(model_line(row))
                .position(|l| l == glyph.lane)
                .map_or(-1, |i| i as isize);
            requests.push(Request {
                row,
                slot,
                z: glyph.z,
                kind: glyph.kind,
            });
            if matches!(glyph.kind, GlyphKind::Widget(_)) {
                break;
            }
        }
    }
    requests.sort_by(|a, b| {
        (a.row, a.slot)
            .cmp(&(b.row, b.slot))
            .then(b.z.cmp(&a.z))
            .then_with(|| match (a.kind, b.kind) {
                (GlyphKind::Widget(_), GlyphKind::Decoration(_)) => Ordering::Less,
                (GlyphKind::Decoration(_), GlyphKind::Widget(_)) => Ordering::Greater,
                (GlyphKind::Decoration(a), GlyphKind::Decoration(b)) => class_order(a, b),
                _ => Ordering::Equal,
            })
    });
    requests
        .chunk_by(|a, b| (a.row, a.slot) == (b.row, b.slot))
        .map(|group| {
            let winner = &group[0];
            let (classes, widget) = match winner.kind {
                GlyphKind::Widget(id) => (id.to_owned(), true),
                GlyphKind::Decoration(_) => {
                    let mut names = vec![];
                    for r in group.iter().take_while(|r| r.z == winner.z) {
                        let GlyphKind::Decoration(class) = r.kind else {
                            break;
                        };
                        if names.last() != Some(&class) {
                            names.push(class);
                        }
                    }
                    (names.join(" "), false)
                }
            };
            PlacedGlyph {
                row: winner.row,
                slot: winner.slot,
                classes,
                widget,
            }
        })
        .collect()
}
impl PlacedGlyph {
    pub fn rect(
        &self,
        layout: Layout,
        lanes: usize,
        line_height: f32,
        top: f32,
        row_height: f32,
    ) -> [f32; 4] {
        [
            layout.glyph_left + self.slot as f32 * line_height,
            top,
            (layout.glyph_width / lanes as f32).round(),
            if self.widget { line_height } else { row_height },
        ]
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overlay {
    pub rows: RangeInclusive<usize>,
    pub class: String,
    pub tooltip: Option<String>,
    pub z: i32,
}
pub fn overlay_rows(
    visible: RangeInclusive<usize>,
    mut decorations: Vec<Overlay>,
) -> Vec<Vec<Overlay>> {
    let mut rows = vec![vec![]; visible.clone().count()];
    decorations.sort_by(|a, b| {
        class_order(&a.class, &b.class)
            .then_with(|| (a.rows.start(), a.rows.end()).cmp(&(b.rows.start(), b.rows.end())))
    });
    for group in decorations.chunk_by(|a, b| a.class == b.class) {
        let mut next = *visible.start();
        for d in group {
            let start = next.max(*d.rows.start());
            let end = (*visible.end()).min(*d.rows.end());
            for n in start..=end {
                rows[n - visible.start()].push(d.clone());
            }
            next = next.max(end.saturating_add(1));
        }
    }
    rows
}
