//! UTF-16 coordinates of the visible part of a projected line. Used by drawing and hit testing.
use super::{
    piece_tree::PieceTree,
    view_lines::Segment,
    wrapping::{Affinity, LineProjection},
};
use std::sync::Arc;
// strings.makeContainsRtl: R and AL code points from the pinned Unicode table.
fn contains_rtl(text: &[u16]) -> bool {
    if text.iter().all(|&u| u < 0x05be) {
        return false;
    }
    static RTL: std::sync::LazyLock<regress::Regex> = std::sync::LazyLock::new(|| {
        regress::Regex::new(r"(?:[\u05BE\u05C0\u05C3\u05C6\u05D0-\u05F4\u0608\u060B\u060D\u061B-\u064A\u066D-\u066F\u0671-\u06D5\u06E5\u06E6\u06EE\u06EF\u06FA-\u0710\u0712-\u072F\u074D-\u07A5\u07B1-\u07EA\u07F4\u07F5\u07FA\u07FE-\u0815\u081A\u0824\u0828\u0830-\u0858\u085E-\u088E\u08A0-\u08C9\u200F\uFB1D\uFB1F-\uFB28\uFB2A-\uFD3D\uFD50-\uFDC7\uFDF0-\uFDFC\uFE70-\uFEFC]|\uD802[\uDC00-\uDD1B\uDD20-\uDE00\uDE10-\uDE35\uDE40-\uDEE4\uDEEB-\uDF35\uDF40-\uDFFF]|\uD803[\uDC00-\uDD23\uDE80-\uDEA9\uDEAD-\uDF45\uDF51-\uDF81\uDF86-\uDFF6]|\uD83A[\uDC00-\uDCCF\uDD00-\uDD43\uDD4B-\uDFFF]|\uD83B[\uDC00-\uDEBB])").unwrap()
    });
    RTL.find_from_utf16(text, 0).next().is_some()
}
pub fn centered_cells(
    text: &[u16],
    tokens: impl IntoIterator<Item = std::ops::Range<usize>>,
    enabled: bool,
) -> Vec<bool> {
    if !enabled
        || !text
            .iter()
            .any(|&u| super::wrapping::visible_unit_width(u) == 2)
    {
        return vec![];
    }
    let mut centered: Vec<bool> = text
        .iter()
        .map(|&u| super::wrapping::visible_unit_width(u) == 2)
        .collect();
    if contains_rtl(text) {
        let mut at = 0;
        for r in tokens
            .into_iter()
            .chain(std::iter::once(text.len()..text.len()))
        {
            let start = r.start.min(text.len()).max(at);
            let end = r.end.min(text.len()).max(start);
            for part in [at..start, start..end] {
                if contains_rtl(&text[part.clone()]) {
                    centered[part].fill(false);
                }
            }
            at = end;
        }
    }
    centered
}
pub fn control(u: u16) -> bool {
    matches!(u,0..=8|10..=31|127|0x202a..=0x202e|0x2066..=0x2069|0x200e..=0x200f|0x061c)
}
pub fn display_unit(out: &mut Vec<u16>, u: u16, col: usize, tab: usize, controls: bool) -> usize {
    if u == 9 {
        let n = tab - col % tab;
        out.extend(std::iter::repeat_n(0xa0, n));
        return n;
    }
    match u {
        0 if !controls => out.push(0xfffd),
        0..=31 if controls => out.push(9216 + u),
        127 if controls => out.push(9249),
        0x85 | 0x2028 | 0x2029 | 0xfeff => out.push(0xfffd),
        _ if controls && control(u) => {
            out.extend(format!("[U+{u:04X}]").encode_utf16());
            return 8;
        }
        32 => out.push(0xa0),
        _ => out.push(u),
    }
    super::wrapping::visible_unit_width(u)
}
#[derive(Clone)]
pub struct RowText {
    pub base: usize,
    pub from: usize,
    pub to: usize,
    pub projection: Option<Arc<LineProjection>>,
    segment_start: usize,
    initial_column: usize,
    pub at_end: bool,
}
impl RowText {
    pub fn visible(
        b: &PieceTree,
        s: Segment,
        p: Option<&Arc<LineProjection>>,
        left: usize,
        columns: usize,
    ) -> Self {
        let base = b.line_start(s.line);
        let initial_column = p
            .and_then(|p| {
                p.breaks
                    .binary_search(&s.start)
                    .ok()
                    .and_then(|i| p.columns.get(i))
            })
            .copied()
            .unwrap_or(0.) as usize;
        let projection = p.filter(|p| !p.chunks.is_empty()).cloned();
        let end = s.end.min(
            projection
                .as_ref()
                .map_or_else(|| b.line_end(s.line) - base, |p| *p.breaks.last().unwrap()),
        );
        let mut from = s.start.saturating_add(left).min(end);
        if projection.is_none()
            && from > 0
            && b.unit(base + from)
                .is_some_and(|u| (0xdc00..=0xdfff).contains(&u))
        {
            from -= 1;
        }
        Self {
            segment_start: s.start,
            initial_column,
            at_end: from.saturating_add(columns) >= end
                && end
                    == p.and_then(|p| p.breaks.last().copied())
                        .unwrap_or_else(|| b.line_end(s.line) - base),
            base,
            from,
            to: from.saturating_add(columns).min(end),
            projection,
        }
    }
    pub fn tab_column(&self, b: &PieceTree, line: usize, tab: usize, controls: bool) -> usize {
        let mut col = 0;
        let mut end = self.from;
        while end > self.segment_start {
            let start = end.saturating_sub(256).max(self.segment_start);
            let chunk = if let Some(p) = &self.projection {
                p.render_slice(b, line, start..end)
            } else {
                b.slice(self.base + start..self.base + end)
            };
            for &u in chunk.iter().rev() {
                if u == 9 {
                    return col % tab;
                }
                col += if controls && u > 127 && control(u) {
                    8
                } else {
                    super::wrapping::visible_unit_width(u)
                };
            }
            end = start;
        }
        (col + self.initial_column) % tab
    }
    pub fn units(&self, b: &PieceTree, line: usize) -> Vec<u16> {
        if let Some(p) = &self.projection {
            p.render_slice(b, line, self.from..self.to)
        } else {
            b.slice(self.base + self.from..self.base + self.to)
        }
    }
    pub fn model_offset(&self, local: usize) -> usize {
        let u = (self.from + local).min(self.to);
        self.base + self.projection.as_ref().map_or(u, |p| p.original_offset(u))
    }
    pub fn local_offset(&self, absolute: usize) -> usize {
        let col = absolute.saturating_sub(self.base);
        self.projection
            .as_ref()
            .map_or(col, |p| p.projected_offset(col, Affinity::None))
            .clamp(self.from, self.to)
            - self.from
    }
}
