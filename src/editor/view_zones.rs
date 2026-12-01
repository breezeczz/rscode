// src/vs/editor/browser/viewParts/viewZones/viewZones.ts: computed whitespace properties.
use super::{
    core::{Position, Range},
    piece_tree::PieceTree,
    view_lines::ViewLines,
    wrapping::Affinity,
};
use std::collections::BTreeMap;
#[derive(Clone)]
pub struct Zone {
    pub after_line: usize,
    pub after_column: Option<usize>,
    pub affinity: Affinity,
    pub ordinal: Option<i64>,
    pub height_px: Option<f64>,
    pub height_lines: Option<f64>,
    pub min_width: f64,
    pub show_in_hidden: bool,
    pub suppress_mouse: bool,
}
impl Default for Zone {
    fn default() -> Self {
        Self {
            after_line: 0,
            after_column: None,
            affinity: Affinity::None,
            ordinal: None,
            height_px: None,
            height_lines: None,
            min_width: 0.,
            show_in_hidden: false,
            suppress_mouse: false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Properties {
    pub after: i64,
    pub height: f64,
    pub ordinal: i64,
    pub min_width: f64,
    pub hidden: bool,
}
impl Zone {
    pub fn project(&self, b: &PieceTree, view: &ViewLines, base: i64) -> Properties {
        let ordinal = self
            .ordinal
            .or(self.after_column.map(|c| c as i64))
            .unwrap_or(10000);
        let height = self
            .height_px
            .unwrap_or_else(|| self.height_lines.unwrap_or(1.) * base as f64);
        let (after, hidden) = if self.after_line == 0 {
            (0, false)
        } else {
            let line = self.after_line.clamp(1, b.line_count());
            let pos = self.after_column.map_or_else(
                || b.position_at(b.line_end(line)),
                |c| b.position_at(b.offset_at(Position::new(line, c.max(1)))),
            );
            let next = if pos.column == b.position_at(b.line_end(pos.line)).column {
                (pos.line + 1).min(b.line_count())
            } else {
                pos.line
            };
            let row = view
                .decoration_rows(b, Range::new(pos, pos), false, self.affinity)
                .0;
            (
                row as i64,
                !self.show_in_hidden && view.model_hidden().hidden_header(next).is_some(),
            )
        };
        Properties {
            after,
            height: if hidden { 0. } else { height },
            ordinal,
            min_width: self.min_width,
            hidden,
        }
    }
}
#[derive(Clone, Default)]
pub struct ViewZones {
    next: u64,
    items: BTreeMap<u64, Zone>,
    pub revision: u64,
}
impl ViewZones {
    pub fn add(&mut self, zone: Zone) -> u64 {
        self.next += 1;
        self.revision += 1;
        self.items.insert(self.next, zone);
        self.next
    }
    pub fn change(&mut self, id: u64, zone: Zone) -> bool {
        if let Some(z) = self.items.get_mut(&id) {
            *z = zone;
            self.revision += 1;
            true
        } else {
            false
        }
    }
    pub fn remove(&mut self, id: u64) -> bool {
        if self.items.remove(&id).is_some() {
            self.revision += 1;
            true
        } else {
            false
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = (u64, &Zone)> {
        self.items.iter().map(|(&id, z)| (id, z))
    }
}
