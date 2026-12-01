// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// MouseTargetFactory._hitTestMargin and CursorMoveCommands.line.
use super::{
    margin::{GlyphLanes, Lane, Layout},
    model::Cursor,
    piece_tree::PieceTree,
    view_lines::ViewLines,
};
use std::ops::Range;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Glyph(Option<Lane>),
    LineNumber,
    LineDecoration,
    Content,
}
impl Layout {
    pub fn hit(
        &self,
        x: f32,
        height: f32,
        lanes: &GlyphLanes,
        line: usize,
        decoration: bool,
        after_lines: bool,
    ) -> Hit {
        let local = x.abs() - self.glyph_left;
        if local <= self.glyph_width {
            let index = (local / height).floor() as isize;
            return Hit::Glyph(
                usize::try_from(index)
                    .ok()
                    .and_then(|n| lanes.at(line).nth(n)),
            );
        }
        if local - self.glyph_width <= self.number_width {
            return Hit::LineNumber;
        }
        if decoration || after_lines {
            Hit::LineDecoration
        } else {
            Hit::Content
        }
    }
}
pub fn select_line(
    b: &PieceTree,
    view: &ViewLines,
    row: usize,
    origin: Option<Range<usize>>,
) -> (Range<usize>, Cursor) {
    let total = view.total(b.line_count());
    let row = row.clamp(1, total);
    let line = view.segment(row).line;
    let origin = origin.unwrap_or_else(|| {
        b.line_start(line)..if line == b.line_count() {
            b.len()
        } else {
            b.line_start(line + 1)
        }
    });
    let entered = b.position_at(origin.start).line;
    let active = if line < entered {
        b.offset_at(view.input(row, 0, b))
    } else if line > entered {
        if row < total {
            b.offset_at(view.input(row + 1, 0, b))
        } else {
            b.len()
        }
    } else {
        origin.end
    };
    let anchor = if !origin.is_empty() && active <= origin.start {
        origin.end
    } else {
        origin.start
    };
    (origin, Cursor { anchor, active })
}
