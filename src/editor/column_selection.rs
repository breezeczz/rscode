// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// cursorColumnSelection.ts and the column commands in coreCommands.ts.
use super::{
    core::Position,
    model::Cursor,
    navigation::{column_from_visible, visible, Context},
};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rectangle {
    pub is_real: bool,
    pub from_view_line_number: usize,
    pub from_view_visual_column: usize,
    pub to_view_line_number: usize,
    pub to_view_visual_column: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
}
pub const ACTIONS: &[(Action, &str, &str)] = &[
    (Action::Left, "Column Select Left", "cursorColumnSelectLeft"),
    (
        Action::Right,
        "Column Select Right",
        "cursorColumnSelectRight",
    ),
    (Action::Up, "Column Select Up", "cursorColumnSelectUp"),
    (Action::Down, "Column Select Down", "cursorColumnSelectDown"),
    (
        Action::PageUp,
        "Column Select Page Up",
        "cursorColumnSelectPageUp",
    ),
    (
        Action::PageDown,
        "Column Select Page Down",
        "cursorColumnSelectPageDown",
    ),
];
#[derive(Debug)]
pub struct RowSelection {
    pub model: Cursor,
    pub view_anchor: Position,
    pub view_active: Position,
}
impl Rectangle {
    pub fn from_cursor(ctx: &Context, cursor: Cursor, active: Option<Position>) -> Self {
        let project = |offset| {
            let (line, col) = ctx.rows.output(ctx.buffer.position_at(offset));
            Position::new(line, col + 1)
        };
        let from = project(cursor.anchor);
        let to = active.unwrap_or_else(|| project(cursor.active));
        Self {
            is_real: false,
            from_view_line_number: from.line,
            from_view_visual_column: visible(&ctx.content(from.line, true), from.column, ctx.tab),
            to_view_line_number: to.line,
            to_view_visual_column: visible(&ctx.content(to.line, true), to.column, ctx.tab),
        }
    }
    pub fn mouse(self, ctx: &Context, row: usize, visual: usize, extend: bool) -> Self {
        let row = row.clamp(1, ctx.total(true));
        Self {
            is_real: true,
            from_view_line_number: if extend {
                self.from_view_line_number
            } else {
                row
            },
            from_view_visual_column: if extend {
                self.from_view_visual_column
            } else {
                visual
            },
            to_view_line_number: row,
            to_view_visual_column: visual,
        }
    }
    pub fn step(mut self, ctx: &Context, action: Action) -> Self {
        self.is_real = true;
        let min = self.from_view_line_number.min(self.to_view_line_number);
        let max = self.from_view_line_number.max(self.to_view_line_number);
        match action {
            Action::Left => {
                self.to_view_visual_column = self.to_view_visual_column.saturating_sub(1)
            }
            Action::Right => {
                let widest = (min..=max)
                    .map(|r| visible(&ctx.content(r, true), ctx.bounds(r, true).1, ctx.tab))
                    .max()
                    .unwrap_or(0);
                if self.to_view_visual_column < widest {
                    self.to_view_visual_column += 1;
                }
            }
            Action::Up | Action::PageUp => {
                self.to_view_line_number = self
                    .to_view_line_number
                    .saturating_sub(if action == Action::PageUp {
                        ctx.page
                    } else {
                        1
                    })
                    .max(1)
            }
            Action::Down | Action::PageDown => {
                self.to_view_line_number = self
                    .to_view_line_number
                    .saturating_add(if action == Action::PageDown {
                        ctx.page
                    } else {
                        1
                    })
                    .min(ctx.total(true))
            }
        };
        self
    }
    pub fn rows(&self, ctx: &Context) -> Vec<RowSelection> {
        let a = self.from_view_line_number;
        let z = self.to_view_line_number;
        let left = self.from_view_visual_column;
        let right = self.to_view_visual_column;
        let each = |offset: usize| if a > z { a - offset } else { a + offset };
        let make = |line, first, last| {
            let anchor = Position::new(line, first);
            let active = Position::new(line, last);
            RowSelection {
                model: Cursor {
                    anchor: ctx.input(anchor),
                    active: ctx.input(active),
                },
                view_anchor: anchor,
                view_active: active,
            }
        };
        let mut out = Vec::new();
        for i in 0..=a.abs_diff(z) {
            let row = each(i);
            let line = ctx.content(row, true);
            let (min, max) = ctx.bounds(row, true);
            let start = column_from_visible(&line, left, ctx.tab).clamp(min, max);
            let end = column_from_visible(&line, right, ctx.tab).clamp(min, max);
            let x = visible(&line, start, ctx.tab);
            let y = visible(&line, end, ctx.tab);
            if left < right && (x > right || y < left) || left > right && (y > left || x < right) {
                continue;
            }
            out.push(make(row, start, end));
        }
        if out.is_empty() {
            for i in 0..=a.abs_diff(z) {
                let row = each(i);
                let end = ctx.bounds(row, true).1;
                out.push(make(row, end, end));
            }
        }
        out
    }
}
