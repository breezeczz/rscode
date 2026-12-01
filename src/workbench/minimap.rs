// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// editorOptions.ts EditorLayoutInfoComputer; minimapCharRenderer.ts / minimapPreBaked.ts.
use super::{renderer::Rect, syntax::Tokens};
use crate::editor::model::TextModel;
const GLYPHS: &[u8; 192] = include_bytes!("../../assets/minimap.bin");
pub fn width(remaining: f32, halfwidth: f32) -> usize {
    ((((remaining - 14. - 2.) / (halfwidth + 1.)).floor().max(0.) + 8.).min(120.)) as usize
}
pub struct Map<'a> {
    pub projection: &'a crate::editor::view_lines::ViewLines,
    pub generation: u64,
    pub rect: Rect,
    pub first: usize,
    pub lines: usize,
}
impl<'a> Map<'a> {
    pub fn new(
        body: Rect,
        gutter: f32,
        halfwidth: f32,
        viewport_rows: std::ops::Range<usize>,
        total: usize,
        projection: &'a crate::editor::view_lines::ViewLines,
        generation: u64,
    ) -> Self {
        let w = width(body.w - gutter, halfwidth) as f32;
        let lines = (body.h / 2.).floor().max(1.) as usize;
        let top = viewport_rows.start.saturating_sub(1);
        let viewport = viewport_rows.len();
        let first = if total <= lines {
            1
        } else {
            1 + top.min(total.saturating_sub(viewport)) * (total - lines)
                / total.saturating_sub(viewport).max(1)
        };
        Self {
            rect: Rect::new(body.x + body.w - w - 14., body.y, w, body.h),
            first,
            projection,
            generation,
            lines: lines.min(total),
        }
    }
    pub fn slider(&self, first_line: usize, line_count: usize) -> Option<Rect> {
        if self.rect.w <= 0. || self.rect.h <= 0. || self.lines == 0 {
            return None;
        }
        let max_h = (self.lines as f32 * 2.).min(self.rect.h);
        let h = ((line_count.max(1) as f32) * 2.).clamp(10., self.rect.h);
        let raw_y = (first_line.saturating_sub(self.first) as f32) * 2.;
        let y = self.rect.y + raw_y.clamp(0., (self.rect.h - h).max(0.));
        let clamped_h = h
            .min((self.rect.y + max_h.max(h) - y).max(0.))
            .min(self.rect.h);
        Some(Rect::new(self.rect.x, y, self.rect.w, clamped_h))
    }
    pub fn pixels(&self, m: &TextModel, tokens: &Tokens) -> Vec<u8> {
        let w = self.rect.w as usize;
        let h = self.lines * 2;
        let mut out = vec![0; w * h * 4];
        for p in out.chunks_exact_mut(4) {
            p.copy_from_slice(&[20, 19, 18, 255]);
        }
        for row in 0..self.lines {
            let view_line = self.first + row;
            let segment = self.projection.segment(view_line);
            let n = segment.line;
            if n > m.buffer.line_count() {
                break;
            }
            let fragment = crate::editor::row_text::RowText::visible(
                &m.buffer,
                segment,
                self.projection.wrap.data(n),
                0,
                w,
            );
            let spans = tokens.cached(m.identity, m.version, n);
            let mut col = 8 + segment.indent;
            let mut si = 0;
            for (i, u) in fragment.units(&m.buffer, n).into_iter().enumerate() {
                if col >= w {
                    break;
                }
                if u == 9 {
                    let tab = m.indentation.tab_size;
                    col += tab - (col - 8) % tab;
                    continue;
                }
                while si < spans.len() && spans[si].end <= fragment.model_offset(i) - fragment.base
                {
                    si += 1;
                }
                let color = spans
                    .get(si)
                    .filter(|s| s.start <= fragment.model_offset(i) - fragment.base)
                    .map_or(0xbfbfbf, |s| s.color);
                let glyph = ((i32::from(u) - 32).rem_euclid(96) as usize) * 2;
                for dy in 0..2 {
                    let v = GLYPHS[glyph + dy] as u32 * 12 / 15;
                    let p = ((2 * row + dy) * w + col) * 4;
                    for (k, bg) in [20u32, 19, 18].into_iter().enumerate() {
                        let fg = (color >> (8 * k)) & 255;
                        out[p + k] = ((fg * v + bg * (255 - v)) / 255) as u8;
                    }
                }
                col += 1;
            }
        }
        out
    }
}
