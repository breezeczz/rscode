// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// editor/common/model/intervalTree.ts: adjustMarkerBeforeColumn and nodeAcceptEdit.
use std::ops::Range;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Stickiness {
    Always,
    Never,
    Before,
    After,
}
#[derive(Clone, Copy)]
enum Move {
    Defined,
    Force,
    Stay,
}
fn before(offset: usize, sticky: bool, boundary: usize, semantics: Move) -> bool {
    offset < boundary
        || (offset == boundary
            && match semantics {
                Move::Defined => sticky,
                Move::Force => false,
                Move::Stay => true,
            })
}
#[derive(Clone, Debug)]
pub struct TrackedRange {
    pub range: Range<usize>,
    pub stickiness: Stickiness,
    pub collapse_on_replace: bool,
}
impl TrackedRange {
    pub fn accept_edit(&mut self, edit: Range<usize>, inserted: usize, force: bool) {
        let start = edit.start;
        let end = edit.end;
        let removed = end - start;
        if self.collapse_on_replace && start <= self.range.start && self.range.end <= end {
            self.range = start..start;
            return;
        }
        let adjusted = |offset, sticky| {
            let first = if force {
                Move::Force
            } else if removed > 0 {
                Move::Stay
            } else {
                Move::Defined
            };
            if before(offset, sticky, start, first) {
                return offset;
            }
            let common = inserted.min(removed);
            if common > 0
                && !force
                && before(
                    offset,
                    sticky,
                    start + common,
                    if removed > inserted {
                        Move::Stay
                    } else {
                        Move::Defined
                    },
                )
            {
                return offset;
            }
            if before(
                offset,
                sticky,
                end,
                if force { Move::Force } else { Move::Defined },
            ) {
                return start + inserted;
            }
            offset.saturating_add_signed(inserted as isize - removed as isize)
        };
        let a = adjusted(
            self.range.start,
            matches!(self.stickiness, Stickiness::Always | Stickiness::Before),
        );
        let b = adjusted(
            self.range.end,
            matches!(self.stickiness, Stickiness::Never | Stickiness::Before),
        );
        self.range = a..a.max(b);
    }
}
