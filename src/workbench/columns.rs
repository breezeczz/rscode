use super::*;
use crate::editor::{
    column_selection::{Action, Rectangle},
    core::Position,
    navigation::{column_from_visible, visible, Context, State},
};
#[derive(Clone)]
pub(super) struct Saved {
    identity: u64,
    version: u64,
    generation: u64,
    cursors: Vec<Cursor>,
    rect: Rectangle,
}
impl Saved {
    fn matches(&self, v: &View, m: &TextModel) -> bool {
        (self.identity, self.version, self.generation)
            == (m.identity, m.version, v.projection.generation)
            && self.cursors == m.cursors
    }
}
impl App {
    pub(super) fn has_rectangle(&self) -> bool {
        let v = &self.views[self.group];
        v.rectangle
            .as_ref()
            .is_some_and(|s| s.matches(v, &self.doc().model))
    }
    fn change_rectangle(&mut self, request: impl FnOnce(Rectangle, &Context) -> Rectangle) {
        let g = self.group;
        let pane = self
            .panes
            .get(g)
            .copied()
            .unwrap_or(Rect::new(0., 0., 700., 500.));
        self.ensure_folds(g);
        self.prepare_projection(g, pane.w);
        let view = &mut self.views[g];
        let m = &mut self.docs[view.doc].as_mut().unwrap().model;
        let ctx = Context {
            buffer: &m.buffer,
            rows: &view.projection.lines,
            first: Position::new(view.top + 1, 1),
            last: Position::new(view.top + 1, 1),
            tab: m.indentation.tab_size,
            sticky_tabs: false,
            page: view.page_rows(pane.h).saturating_sub(2).max(1),
        };
        let old = view
            .rectangle
            .as_ref()
            .filter(|s| s.matches(view, m))
            .map(|s| s.rect)
            .unwrap_or_else(|| {
                Rectangle::from_cursor(
                    &ctx,
                    m.cursors[0],
                    view.navigation
                        .position(m, view.projection.generation, m.cursors[0].active),
                )
            });
        let rect = request(old, &ctx);
        let rows = rect.rows(&ctx);
        let mut states = vec![];
        for row in &rows {
            let mut s = State::new(&m.buffer, ctx.rows, row.model);
            s.view = row.view_active;
            states.push(s);
        }
        let low = rows.last().map(|s| s.model.active).unwrap_or(0);
        m.cursors = crate::editor::commands::multicursor::normalize(
            rows.into_iter().map(|s| s.model).collect(),
        );
        m.stop_group();
        let key = (m.identity, m.version, view.projection.generation);
        view.navigation.replace(key, states);
        view.rectangle = Some(Saved {
            identity: m.identity,
            version: m.version,
            generation: view.projection.generation,
            cursors: m.cursors.clone(),
            rect,
        });
        self.multi = None;
        self.focus = None;
        self.reveal_at(low);
    }
    pub(super) fn step_column(&mut self, action: Action) {
        self.change_rectangle(|r, ctx| r.step(ctx, action))
    }
    pub(super) fn toggle_column_mode(&mut self) {
        self.column_mode = !self.column_mode;
        if self.column_mode {
            self.change_rectangle(|r, ctx| {
                r.mouse(ctx, r.to_view_line_number, r.to_view_visual_column, true)
            });
        } else if self.has_rectangle() {
            let v = &self.views[self.group];
            let rect = v.rectangle.as_ref().unwrap().rect;
            let model = &self.doc().model;
            let rows = &v.projection.lines;
            let ctx = Context {
                buffer: &model.buffer,
                rows,
                first: Position::new(1, 1),
                last: Position::new(1, 1),
                tab: model.indentation.tab_size,
                sticky_tabs: false,
                page: 1,
            };
            let at = |l, col| {
                let (a, z) = ctx.bounds(l, true);
                ctx.input(Position::new(
                    l,
                    column_from_visible(&ctx.content(l, true), col, ctx.tab).clamp(a, z),
                ))
            };
            let (a, z) = (
                at(rect.from_view_line_number, rect.from_view_visual_column),
                at(rect.to_view_line_number, rect.to_view_visual_column),
            );
            self.views[self.group].rectangle = None;
            self.model().select(a, z);
            self.reveal();
        }
    }
    pub(super) fn column_pointer(&mut self, extend: bool) -> bool {
        let (x, y) = self.mouse;
        let Some(g) = self.panes.iter().position(|b| b.hit(x, y)) else {
            return false;
        };
        let Some(line) = self
            .lines
            .iter()
            .find(|r| r.group == g && r.r.hit(x, y))
            .or_else(|| self.lines.iter().rev().find(|r| r.group == g))
        else {
            return false;
        };
        let row = line.row;
        let last = line.layout.width();
        let local = (x - line.x).max(0.);
        let click = line
            .text
            .model_offset(line.layout.index(local).min(line.len));
        let beyond = local >= last;
        let extra = ((local - last).max(0.) / self.views[g].metrics.half).round() as usize;
        self.focus_group(g);
        self.change_rectangle(|r, ctx| {
            let content = ctx.content(row, true);
            let minmax = ctx.bounds(row, true);
            let col = if beyond {
                visible(&content, minmax.1, ctx.tab) + extra
            } else {
                let pos = ctx.buffer.position_at(click);
                let (row_of_pos, column) = ctx.rows.output(pos);
                let c = if row_of_pos == row {
                    column + 1
                } else {
                    minmax.1
                };
                visible(&content, c, ctx.tab)
            };
            r.mouse(ctx, row, col, extend)
        });
        self.column_drag = true;
        self.selecting = false;
        true
    }
}
