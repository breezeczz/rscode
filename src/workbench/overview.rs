use super::*;
use crate::editor::{
    decoration_store::Filter,
    overview::{Geometry, Groups},
};
use std::sync::Arc;
#[derive(Clone, Default)]
pub(super) struct Cache {
    key: Option<(u64, u64, u64, u64, u64)>,
    groups: Arc<Groups>,
}
fn rgba(value: &serde_json::Value) -> Option<u32> {
    if let Some(id) = value.get("id").and_then(|v| v.as_str()) {
        return match id {
            "editorOverviewRuler.bracketMatchForeground" => Some(0xa0a0a0ff),
            "editorOverviewRuler.findMatchForeground" => Some(0xd186167e),
            _ => None,
        };
    }
    let s = value.as_str()?.strip_prefix('#')?;
    match s.len() {
        6 => u32::from_str_radix(s, 16).ok().map(|c| c << 8 | 255),
        8 => u32::from_str_radix(s, 16).ok(),
        _ => None,
    }
}
impl Cache {
    pub fn update(&mut self, m: &TextModel, owner: u64, projection: &projection::Projection) {
        let key = (
            m.identity,
            m.version,
            m.decorations.revision,
            owner,
            projection.generation,
        );
        if self.key == Some(key) {
            return;
        }
        let mut groups = Groups::default();
        for d in m.decorations.query(
            0..m.buffer.len(),
            Filter {
                owner,
                overview_only: true,
                ..Default::default()
            },
        ) {
            let options = d.options.attributes();
            let ruler = &options["overviewRuler"];
            let Some(color) = rgba(&ruler["color"]) else {
                continue;
            };
            let line = |at| projection.lines.output(m.buffer.position_at(at)).0;
            groups.accept(
                color,
                options["zIndex"].as_i64().unwrap_or(0) as i32,
                line(d.range.start),
                line(d.range.end),
                ruler["position"].as_u64().unwrap_or(7) as usize,
            );
        }
        self.groups = Arc::new(groups);
        self.key = Some(key);
    }
    pub fn draw(
        &self,
        r: &renderer::Renderer,
        body: renderer::Rect,
        scale: f64,
        vertical: &super::vertical::Cache,
        mut cursors: Vec<(usize, u32)>,
    ) {
        cursors.sort_by_key(|c| c.0);
        let geo = Geometry {
            width: (14. * scale) as i32,
            height: (f64::from(body.h) * scale) as i32,
            pixel_ratio: scale,
            line_height: vertical.lines().heights.base() as f64,
            outer_height: vertical.scroll_height(body.h) as f64,
            lanes: 3,
        };
        let to_dip = |v: i32| (f64::from(v) / scale) as f32;
        for s in geo.render(&self.groups, &cursors, |line| {
            vertical.lines().top(line as i64, false) as f64
        }) {
            r.fill_rgba(
                renderer::Rect::new(
                    body.x + body.w - 14. + to_dip(s.x),
                    body.y + to_dip(s.y),
                    to_dip(s.width),
                    to_dip(s.height),
                ),
                s.color,
            );
        }
    }
}
