// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// src/vs/editor/common/core/{position,range,selection}.ts
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl Position {
    pub const fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }
    pub fn delta(self, lines: isize, columns: isize) -> Self {
        Self::new(
            self.line.saturating_add_signed(lines).max(1),
            self.column.saturating_add_signed(columns).max(1),
        )
    }
}
impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({},{})", self.line, self.column)
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}
impl Range {
    pub fn new(a: Position, b: Position) -> Self {
        Self {
            start: a.min(b),
            end: a.max(b),
        }
    }
    pub fn is_empty(self) -> bool {
        self.start == self.end
    }
    pub fn contains(self, p: Position) -> bool {
        self.start <= p && p <= self.end
    }
    pub fn strict_contains(self, p: Position) -> bool {
        self.start < p && p < self.end
    }
    pub fn contains_range(self, r: Range) -> bool {
        self.start <= r.start && r.end <= self.end
    }
    pub fn strict_contains_range(self, r: Range) -> bool {
        self.start < r.start && r.end < self.end
    }
    pub fn union(self, r: Range) -> Self {
        Self::new(self.start.min(r.start), self.end.max(r.end))
    }
    pub fn intersect(self, r: Range) -> Option<Self> {
        let start = self.start.max(r.start);
        let end = self.end.min(r.end);
        (start <= end).then_some(Self { start, end })
    }
    pub fn collapse_to_start(self) -> Self {
        Self::new(self.start, self.start)
    }
    pub fn collapse_to_end(self) -> Self {
        Self::new(self.end, self.end)
    }
    pub fn are_intersecting(self, r: Self) -> bool {
        self.end > r.start && r.end > self.start
    }
    pub fn are_intersecting_or_touching(self, r: Self) -> bool {
        self.end >= r.start && r.end >= self.start
    }
    pub fn compare_using_starts(self, r: Self) -> std::cmp::Ordering {
        (self.start, self.end).cmp(&(r.start, r.end))
    }
    pub fn compare_using_ends(self, r: Self) -> std::cmp::Ordering {
        (self.end, self.start).cmp(&(r.end, r.start))
    }
    pub fn with_start(self, start: Position) -> Self {
        Self::new(start, self.end)
    }
    pub fn with_end(self, end: Position) -> Self {
        Self::new(self.start, end)
    }
    pub fn is_single_line(self) -> bool {
        self.start.line == self.end.line
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    pub anchor: Position,
    pub active: Position,
}
impl Default for Selection {
    fn default() -> Self {
        Self::at(Position::new(1, 1))
    }
}
impl Selection {
    pub fn at(p: Position) -> Self {
        Self {
            anchor: p,
            active: p,
        }
    }
    pub fn range(self) -> Range {
        Range::new(self.anchor, self.active)
    }
    pub fn reversed(self) -> bool {
        self.active < self.anchor
    }
    pub fn from_range(r: Range, reversed: bool) -> Self {
        if reversed {
            Self {
                anchor: r.end,
                active: r.start,
            }
        } else {
            Self {
                anchor: r.start,
                active: r.end,
            }
        }
    }
    pub fn set_end(self, p: Position) -> Self {
        let start = self.range().start;
        if self.reversed() {
            Self {
                anchor: p,
                active: start,
            }
        } else {
            Self {
                anchor: start,
                active: p,
            }
        }
    }
    pub fn set_start(self, p: Position) -> Self {
        let end = self.range().end;
        if self.reversed() {
            Self {
                anchor: end,
                active: p,
            }
        } else {
            Self {
                anchor: p,
                active: end,
            }
        }
    }
}
