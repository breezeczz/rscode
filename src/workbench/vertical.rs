// Code - OSS viewLayout.ts: projected line heights, viewport anchors, scroll dimensions and hit tests.
use super::*;
use crate::editor::{
    core::Range,
    line_heights::HeightRange,
    lines_layout::{LinesLayout, Viewport},
    view_lines::ViewLines,
    view_settings::ViewSettings,
    wrapping::Affinity,
};
use std::{collections::BTreeMap, rc::Rc, sync::Arc};

#[derive(Clone, Copy)]
struct Anchor {
    model: u64,
    version: u64,
    generation: u64,
    offset: usize,
    delta: i64,
    top: usize,
    top_delta: i64,
}
#[derive(Clone, Copy)]
pub(super) struct FirstVisible {
    pub offset: usize,
    pub delta_top: i64,
    pub version: u64,
}
#[derive(Clone, Copy)]
enum Restore {
    Model,
    Visual(usize, i64),
}
#[derive(Clone, Default)]
pub(super) struct Cache {
    anchor: Option<Anchor>,
    model: Option<u64>,
    restore: Option<Restore>,
    key: Option<(u64, u64, u64, u64, u64, i64, bool)>,
    ranges: Rc<BTreeMap<u64, HeightRange>>,
    layout: Option<Rc<LinesLayout>>,
    beyond: bool,
    pub zones: crate::editor::view_zones::ViewZones,
    zone_key: Option<(u64, u64, u64)>,
    zone_ids: BTreeMap<u64, (String, crate::editor::view_zones::Properties)>,
}
impl Cache {
    fn update(
        &mut self,
        m: &TextModel,
        owner: u64,
        lines: &ViewLines,
        generation: u64,
        cfg: &ViewSettings,
        base: i64,
    ) {
        let key = (
            m.identity,
            m.version,
            m.decorations.height_revision,
            owner,
            generation,
            base,
            cfg.allow_variable_fonts,
        );
        if self.key.is_some_and(|old| old.0 != m.identity) {
            self.zones = Default::default();
            self.zone_key = None;
            self.zone_ids.clear();
        }
        self.beyond = cfg.scroll_beyond;
        if self.key == Some(key)
            && self.zone_key == Some((generation, self.zones.revision, m.version))
            && self.layout.as_ref().is_some_and(|l| {
                l.padding_top == cfg.padding_top && l.padding_bottom == cfg.padding_bottom
            })
        {
            return;
        }
        let count = lines.total(m.buffer.line_count()) as i64;
        if self.key != Some(key) {
            let mut next = BTreeMap::new();
            for d in m.decorations.height_decorations(owner) {
                if !cfg.allow_variable_fonts && d.options.affects_font {
                    continue;
                }
                let (a, z) = lines.decoration_rows(
                    &m.buffer,
                    Range::new(
                        m.buffer.position_at(d.range.start),
                        m.buffer.position_at(d.range.end),
                    ),
                    false,
                    Affinity::Left,
                );
                let height = d.options.attributes()["lineHeight"].as_f64().unwrap() * base as f64;
                let id = self
                    .ranges
                    .get(&d.id.local)
                    .map(|r| r.id.clone())
                    .unwrap_or_else(|| Arc::from(d.id.local.to_string()));
                next.insert(d.id.local, HeightRange::new(id, a as i64, z as i64, height));
            }
            let replace = self
                .key
                .is_none_or(|k| k.0 != m.identity || k.3 != owner || k.5 != base)
                || self.layout.as_ref().is_none_or(|l| l.count() != count);
            if replace {
                self.zone_key = None;
                self.zone_ids.clear();
                self.layout = Some(Rc::new(LinesLayout::new(
                    count,
                    base,
                    cfg.padding_top,
                    cfg.padding_bottom,
                    next.values().cloned(),
                )));
            } else if self.ranges.as_ref() != &next {
                let layout = Rc::make_mut(self.layout.as_mut().unwrap());
                for (k, r) in self.ranges.iter() {
                    if !next.contains_key(k) {
                        layout.heights.remove(r.id.clone());
                    }
                }
                for (k, r) in &next {
                    if self.ranges.get(k) != Some(r) {
                        layout.heights.set(r.clone());
                    }
                }
            }
            self.ranges = Rc::new(next);
            self.key = Some(key);
        }
        let layout = self.layout.as_mut().unwrap();
        if layout.padding_top != cfg.padding_top || layout.padding_bottom != cfg.padding_bottom {
            let l = Rc::make_mut(layout);
            l.padding_top = cfg.padding_top;
            l.padding_bottom = cfg.padding_bottom;
        }
    }
    fn sync_zones(&mut self, m: &TextModel, lines: &ViewLines, generation: u64) {
        let key = (generation, self.zones.revision, m.version);
        if self.zone_key == Some(key) {
            return;
        }
        if self.zones.iter().next().is_some() || !self.zone_ids.is_empty() {
            let layout = Rc::make_mut(self.layout.as_mut().unwrap());
            let base = layout.heights.base();
            let mut old = std::mem::take(&mut self.zone_ids);
            layout.change_whitespace(|tx| {
                for (id, z) in self.zones.iter() {
                    let props = z.project(&m.buffer, lines, base);
                    let sid = if let Some((sid, prev)) = old.remove(&id) {
                        if props.ordinal != prev.ordinal || props.min_width != prev.min_width {
                            tx.remove(&sid);
                            tx.insert(
                                props.after,
                                props.ordinal,
                                props.height as i64,
                                props.min_width as i64,
                            )
                        } else {
                            if props != prev {
                                tx.change(&sid, props.after, props.height as i64);
                            }
                            sid
                        }
                    } else {
                        tx.insert(
                            props.after,
                            props.ordinal,
                            props.height as i64,
                            props.min_width as i64,
                        )
                    };
                    self.zone_ids.insert(id, (sid, props));
                }
                for (sid, _) in old.into_values() {
                    tx.remove(&sid);
                }
            });
        }
        self.zone_key = Some(key);
    }
    pub fn suppresses_mouse(&self, sid: &str) -> bool {
        self.zones.iter().any(|(id, z)| {
            z.suppress_mouse && self.zone_ids.get(&id).is_some_and(|(s, _)| s == sid)
        })
    }
    pub fn track_inactive(&mut self, ev: &crate::editor::model::ContentChanged) {
        let Some(a) = self.anchor.as_mut() else {
            return;
        };
        if a.version + 1 != ev.version {
            return;
        }
        let mut range = crate::editor::decorations::TrackedRange {
            range: a.offset..a.offset,
            stickiness: crate::editor::decorations::Stickiness::Never,
            collapse_on_replace: false,
        };
        for c in &ev.changes {
            range.accept_edit(
                c.range_offset..c.range_offset + c.range_length,
                c.text.len(),
                c.force_move_markers,
            );
        }
        a.offset = range.range.start;
        a.version = ev.version;
    }
    pub fn ready(&self) -> bool {
        self.layout.is_some()
    }
    pub fn lines(&self) -> &LinesLayout {
        self.layout
            .as_deref()
            .expect("prepare vertical layout before reading")
    }
    pub fn scroll_height(&self, h: f32) -> i64 {
        let layout = self.lines();
        let h = h.ceil() as i64;
        let extra = if self.beyond {
            (h - layout.heights.base() - layout.padding_bottom).max(0)
        } else {
            0
        };
        (layout.total() + extra).max(h)
    }
    fn row_anchor(&self, top: usize) -> i64 {
        if top == 0 {
            0
        } else {
            self.lines().top(top as i64 + 1, false)
        }
    }
}
impl View {
    pub(super) fn use_first_position(&mut self, id: usize, first: FirstVisible) {
        self.first_positions.insert(id, first);
        if self.doc == id {
            self.vertical.model = None;
        }
    }
    pub(super) fn remember_viewport(&mut self, m: &TextModel) {
        if self.projection.waiting() || self.vertical.restore.is_some() {
            return;
        }
        let top = self.scroll_y();
        let (first, delta_top) = rscode::session::FirstPosition::capture(
            &m.buffer,
            &self.projection.lines,
            self.vertical.lines(),
            top,
        );
        let offset = first.offset(&m.buffer);
        self.first_positions.insert(
            self.doc,
            FirstVisible {
                offset,
                delta_top,
                version: m.version,
            },
        );
        self.vertical.anchor = (top > 0).then(|| Anchor {
            model: m.identity,
            version: m.version,
            generation: self.projection.generation,
            top: self.top,
            top_delta: self.top_delta,
            offset,
            delta: -delta_top,
        });
    }
    pub(super) fn scrollbar(&self, height: f32) -> crate::editor::scrollbar::Scrollbar {
        crate::editor::scrollbar::Scrollbar::new(
            0,
            14,
            0,
            height.round() as i64,
            self.vertical.scroll_height(height),
            self.scroll_y(),
        )
    }
    pub(super) fn h_scrollbar(&self, viewport_w: f32) -> crate::editor::scrollbar::Scrollbar {
        let half = self.metrics.half.max(1.) as f64;
        let visible = viewport_w.round().max(1.) as i64;
        let scroll = ((self.left as f64) * half).round() as i64;
        let content = if self.projection.lines.wrap.columns() > 0 {
            if self.wrap_scroll_limit > 0 {
                visible + ((self.wrap_scroll_limit as f64) * half).round() as i64
            } else {
                visible
            }
        } else {
            let visible_cols = (viewport_w as f64 / half).floor() as usize;
            if self.max_cols > visible_cols || self.left > 0 {
                let total_cols = self.max_cols.max(self.left + visible_cols);
                ((total_cols as f64) * half).round() as i64
            } else {
                visible
            }
        };
        crate::editor::scrollbar::Scrollbar::new(0, 12, 0, visible, content, scroll)
    }
    pub(super) fn max_left(&self, viewport_w: f32) -> usize {
        let half = self.metrics.half.max(1.);
        if self.projection.lines.wrap.columns() > 0 {
            self.wrap_scroll_limit
        } else {
            let visible_cols = (viewport_w / half).floor() as usize;
            self.max_cols.saturating_sub(visible_cols)
        }
    }
    pub(super) fn scroll_y(&self) -> i64 {
        self.vertical
            .row_anchor(self.top)
            .saturating_add(self.top_delta)
    }
    pub(super) fn request_reveal(&mut self, m: &TextModel, offset: usize) {
        self.vertical.restore = None;
        self.projection.reveal_intent = self
            .projection
            .waiting()
            .then_some((m.identity, m.version, offset));
    }
    pub(super) fn restoring_viewport(&self) -> bool {
        self.vertical.restore.is_some()
    }
    pub(super) fn saved_top(&self) -> (usize, i64) {
        if let Some(Restore::Visual(top, delta)) = self.vertical.restore {
            (top, delta)
        } else {
            (self.top, self.top_delta)
        }
    }
    pub(super) fn scroll_to_y(&mut self, y: i64, height: f32) {
        self.vertical.restore = None;
        self.projection.reveal_intent = None;
        self.set_scroll_y(y, height);
    }
    pub(super) fn set_scroll_y(&mut self, y: i64, height: f32) {
        let l = self.vertical.lines();
        let y = y.clamp(
            0,
            self.vertical.scroll_height(height) - height.ceil() as i64,
        );
        self.top = (l.line_at(y).max(1) - 1) as usize;
        self.top_delta = y - self.vertical.row_anchor(self.top);
    }
    pub(super) fn screen_row(&self, local_y: f32) -> usize {
        self.vertical
            .lines()
            .line_at(self.scroll_y() + local_y.floor() as i64)
            .max(1) as usize
    }
    pub(super) fn viewport(&self, height: f32) -> Viewport {
        let y = self.scroll_y();
        self.vertical.lines().viewport(y, y + height.ceil() as i64)
    }
    pub(super) fn page_rows(&self, height: f32) -> usize {
        let v = self.viewport(height);
        (v.completely_visible_end_line_number - v.completely_visible_start_line_number + 1).max(1)
            as usize
    }
}
impl App {
    pub(super) fn prepare_projection(&mut self, g: usize, width: f32) {
        if let Some(r) = &self.renderer {
            self.views[g].metrics = r.metrics_for(&self.view_settings(self.views[g].doc).font);
        }
        self.sync_token_fonts(g);
        self.prepare_line_breaks(g, width);
        let settings = self.view_settings(self.views[g].doc);
        let v = &mut self.views[g];
        let m = &self.docs[v.doc].as_ref().unwrap().model;
        if v.vertical.model != Some(m.identity) {
            v.vertical.model = Some(m.identity);
            v.vertical.anchor = None;
            v.vertical.restore = if v.first_positions.contains_key(&v.doc) {
                Some(Restore::Model)
            } else if v.top != 0 || v.top_delta != 0 {
                Some(Restore::Visual(v.top, v.top_delta))
            } else {
                None
            };
        }
        v.vertical.update(
            m,
            v.tabs.id,
            &v.projection.lines,
            v.projection.generation,
            &settings,
            settings.row_height,
        );
        v.vertical
            .sync_zones(m, &v.projection.lines, v.projection.generation);
        if v.projection.waiting() {
            return;
        }
        if let Some(restore) = v.vertical.restore.take() {
            let height = self
                .panes
                .get(g)
                .map_or((self.size.1 - 89.).max(1.), |p| p.h);
            let y = match restore {
                Restore::Model => v.first_positions.get(&v.doc).map_or(0, |p| {
                    rscode::session::FirstPosition::from_offset(&m.buffer, p.offset).restore(
                        p.delta_top,
                        &m.buffer,
                        &v.projection.lines,
                        v.vertical.lines(),
                    )
                }),
                Restore::Visual(top, delta) => v.vertical.row_anchor(top).saturating_add(delta),
            };
            v.set_scroll_y(y, height);
            v.vertical.anchor = None;
        }
        if let Some(a) = v.vertical.anchor.filter(|a| {
            a.model == m.identity
                && a.version == m.version
                && a.generation != v.projection.generation
                && a.top == v.top
                && a.top_delta == v.top_delta
        }) {
            let row = v.projection.lines.output(m.buffer.position_at(a.offset)).0;
            let y = v.vertical.lines().top(row as i64, false) + a.delta;
            let height = self
                .panes
                .get(g)
                .map_or((self.size.1 - 89.).max(1.), |p| p.h);
            v.scroll_to_y(y, height);
            v.vertical.anchor = None;
        }
    }
}
