use rscode::editor::overview::{Geometry, Groups};
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    width: i32,
    height: i32,
    dpi: f64,
    lanes: usize,
    line_height: f64,
    outer_height: f64,
    first_offset: f64,
    dec: Vec<(u32, i32, usize, usize, usize)>,
    cursors: Vec<(usize, u32)>,
    rects: Vec<(u32, i32, i32, i32, i32)>,
}
#[test]
fn original_canvas_draw_calls() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("fixtures/overview.json")).unwrap();
    for c in cases {
        let mut groups = Groups::default();
        for (color, z, start, end, lane) in c.dec {
            groups.accept(color, z, start, end, lane)
        }
        let geo = Geometry {
            width: c.width,
            height: c.height,
            pixel_ratio: c.dpi,
            line_height: c.line_height,
            outer_height: c.outer_height,
            lanes: c.lanes,
        };
        let actual: Vec<_> = geo
            .render(&groups, &c.cursors, |n| {
                c.first_offset + (n - 1) as f64 * c.line_height
            })
            .into_iter()
            .map(|s| (s.color, s.x, s.y, s.width, s.height))
            .collect();
        assert_eq!(actual, c.rects, "{} lanes at {} DPI scale", c.lanes, c.dpi);
    }
}
