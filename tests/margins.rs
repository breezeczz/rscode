use rscode::editor::{
    folding::decoration::{self, Controls},
    margin::{self, Glyph, GlyphKind, GlyphLanes, Lane, Layout, LayoutOptions, Overlay},
    view_settings::WrapIndicator,
};
use serde_json::{json, Value};
fn data() -> Value {
    serde_json::from_str(include_str!("fixtures/margins.json")).unwrap()
}
fn num(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}
fn float(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
fn lane(v: &Value) -> Lane {
    Lane::from_number(v.as_u64().unwrap())
}
#[test]
fn upstream_glyph_lanes_and_layout() {
    let d = data();
    for trace in d["lanes"].as_array().unwrap() {
        let mut m = GlyphLanes::default();
        m.reset(10);
        for step in trace.as_array().unwrap() {
            let op = &step["op"];
            match op[0].as_str().unwrap() {
                "reset" => m.reset(num(&op[1])),
                "push" => m.push(lane(&op[1]), num(&op[2])..=num(&op[3]), op[4] == true),
                "get" => {}
                _ => unreachable!(),
            }
            let sample: Vec<_> = (0..13)
                .map(|i| m.at(i).map(|l| l as u8).collect::<Vec<_>>())
                .collect();
            assert_eq!(json!(sample), step["sample"]);
            assert_eq!(m.required, num(&step["required"]));
        }
    }
    for row in d["layout"].as_array().unwrap() {
        let i = &row["input"];
        let layout = LayoutOptions {
            glyph: i["showGlyph"] == true,
            numbers: i["showNumbers"] == true,
            min_digits: num(&i["minDigits"]),
            digit_width: float(&i["digitWidth"]),
            line_height: float(&i["lineHeight"]),
            base_decoration_width: float(&i["base"]),
            folding_controls: i["folding"] == true && i["controls"] != "never",
        }
        .compute(
            num(&i["digits"]),
            num(&i["laneCount"]),
            float(&i["minimapLeft"]),
        );
        let actual = [
            layout.glyph_left,
            layout.glyph_width,
            layout.number_left,
            layout.number_width,
            layout.decoration_left,
            layout.decoration_width,
            layout.content_left,
        ];
        let want: Vec<_> = row["out"].as_array().unwrap().iter().map(float).collect();
        assert_eq!(&actual[..], want.as_slice(), "{i}");
    }
}
#[test]
fn upstream_glyph_render_requests() {
    use rscode::editor::core::{Position, Range};
    for c in data()["glyphs"].as_array().unwrap() {
        let map: Vec<usize> = serde_json::from_value(c["map"].clone()).unwrap();
        let mut items = vec![];
        let mut sources = vec![];
        for (kind, rows) in [("dec", &c["dec"]), ("widget", &c["widgets"])] {
            for r in rows.as_array().unwrap() {
                let a = num(&r[0]);
                let b = num(&r[1]);
                let l = lane(&r[2]);
                let name = r[4].as_str().unwrap();
                sources.push((
                    Range::new(Position::new(a, 1), Position::new(b, 2)),
                    l,
                    kind == "dec" && r[5] == true,
                ));
                let start = map.iter().position(|&n| n == a).unwrap() + 1;
                let end = map.iter().rposition(|&n| n == b).unwrap() + 1;
                items.push(Glyph {
                    rows: start..=end,
                    lane: l,
                    z: r[3].as_i64().unwrap() as i32,
                    kind: if kind == "dec" {
                        GlyphKind::Decoration(name)
                    } else {
                        GlyphKind::Widget(name)
                    },
                });
            }
        }
        let mut lanes = GlyphLanes::default();
        lanes.recompute(sources);
        assert_eq!(lanes.required, num(&c["required"]));
        let first = num(&c["start"]);
        let visible = first..=num(&c["end"]);
        let mut dec = vec![];
        let mut widgets = vec![];
        for g in margin::glyphs(&lanes, visible, |row| map[row - 1], &items) {
            let geometry = Layout {
                glyph_left: 5.,
                glyph_width: 19. * lanes.required as f32,
                ..Default::default()
            };
            let rect = g
                .rect(
                    geometry,
                    lanes.required,
                    19.,
                    3. + 23. * (g.row - first) as f32,
                    if g.row == 3 { 31. } else { 19. },
                )
                .map(|x| x as i32);
            let record = json!([g.classes, rect[0], rect[1], rect[2], rect[3]]);
            if g.widget {
                widgets.push(record)
            } else {
                dec.push(record)
            }
        }
        assert_eq!(json!(dec), c["decOut"]);
        let mut expected = c["widgetOut"].as_array().unwrap().clone();
        expected.sort_by_key(|v| v[0].to_string());
        widgets.sort_by_key(|v| v[0].to_string());
        assert_eq!(widgets, expected);
    }
}
#[test]
fn upstream_folding_and_overlay_classes() {
    let d = data();
    for c in d["folds"].as_array().unwrap() {
        let controls = match c["controls"].as_str().unwrap() {
            "never" => Controls::Never,
            "always" => Controls::Always,
            _ => Controls::Mouseover,
        };
        let opts = decoration::options(
            controls,
            c["highlight"] == true,
            c["collapsed"] == true,
            c["hidden"] == true,
            c["manual"] == true,
        );
        let a = opts.attributes();
        assert_eq!(
            json!([
                a["description"],
                a["stickiness"],
                a["firstLineDecorationClassName"],
                a["afterContentClassName"],
                a["className"],
                a["linesDecorationsTooltip"],
                opts.flag("minimap"),
                opts.flag("isWholeLine")
            ]),
            c["out"],
            "{c}"
        );
    }
    for c in d["overlays"].as_array().unwrap() {
        let decorations = c["input"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| Overlay {
                rows: num(&i[0])..=num(&i[1]),
                class: i[2].as_str().unwrap().into(),
                tooltip: i[3].as_str().map(String::from),
                z: i[4].as_i64().unwrap() as i32,
            })
            .collect();
        let rows = margin::overlay_rows(num(&c["a"])..=num(&c["b"]), decorations);
        let actual: Vec<Vec<Value>> = rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|v| json!([v.class, v.z, v.tooltip]))
                    .collect()
            })
            .collect();
        assert_eq!(json!(actual), c["rows"]);
    }
}
#[test]
fn upstream_decoration_view_ranges() {
    use rscode::editor::{
        core::{Position, Range},
        folding::model::HiddenLines,
        piece_tree::PieceTree,
        view_lines::{ViewLines, WrapIndex},
        wrapping::Affinity,
    };
    let b = PieceTree::new("abcdefghijklmno\nhidden\ninvisible\nabcdefghijklmnopq\nend");
    let w = WrapIndex::with_metrics(&b, 8, None, &Default::default(), [10., 20.], || true).unwrap();
    let v = ViewLines::new(
        std::sync::Arc::new(w),
        &HiddenLines::from_intervals([(2, 3)]),
    );
    for sample in data()["projected"].as_array().unwrap() {
        let p = &sample["coords"];
        let range = Range::new(
            Position::new(num(&p[0]), num(&p[1])),
            Position::new(num(&p[2]), num(&p[3])),
        );
        let (a, z) = v.decoration_rows(&b, range, sample["whole"] == true, Affinity::Right);
        assert_eq!(json!([a, z]), sample["rows"], "{sample}");
    }
}
#[test]
fn upstream_margin_hits_and_widgets() {
    use rscode::editor::{
        core::{Position, Range},
        glyph_widgets::{GlyphWidgets, Widget, WidgetPosition},
        margin_selection::Hit,
    };
    let d = data();
    let mut m = GlyphLanes::default();
    m.reset(6);
    m.push(Lane::Left, 1..=2, false);
    m.push(Lane::Right, 2..=3, false);
    let l = Layout {
        glyph_width: 38.,
        number_width: 38.,
        ..Default::default()
    };
    for hit in d["hits"].as_array().unwrap() {
        let actual = l.hit(
            float(&hit["x"]),
            19.,
            &m,
            num(&hit["row"]),
            true,
            num(&hit["row"]) > 4,
        );
        let (k, lane) = match actual {
            Hit::Glyph(l) => (2, l.map(|v| v as usize)),
            Hit::LineNumber => (3, None),
            Hit::LineDecoration => (4, None),
            Hit::Content => (6, None),
        };
        assert_eq!(json!([k, lane]), json!([hit["type"], hit["lane"]]));
    }
    let mut registry = GlyphWidgets::default();
    let range = Range::new(Position::new(1, 1), Position::new(2, 1));
    for op in d["widgets"].as_array().unwrap() {
        match op[0].as_str().unwrap() {
            "add" => {
                registry.add(Widget {
                    id: "x".into(),
                    class: "file".into(),
                    position: WidgetPosition {
                        lane: Lane::Left,
                        z: 2,
                        range,
                    },
                });
                assert_eq!(registry.entries().len(), num(&op[1]));
                assert_eq!(registry.get("x").unwrap().id, op[3].as_str().unwrap());
            }
            "set" => assert_eq!(
                registry.set_position(
                    "x",
                    WidgetPosition {
                        range,
                        lane: lane(&op[1]),
                        z: op[2].as_i64().unwrap() as i32
                    }
                ),
                op[3] == true
            ),
            "remove" => {
                assert_eq!(registry.remove("x"), op[2] == true);
                assert_eq!(registry.entries().len(), num(&op[1]));
            }
            _ => unreachable!(),
        }
    }
}
#[test]
fn upstream_wrapped_gutter_selection() {
    use rscode::editor::{
        folding::model::HiddenLines,
        margin_selection::select_line,
        piece_tree::PieceTree,
        view_lines::{ViewLines, WrapIndex},
    };
    use std::sync::Arc;
    let d = data();
    for c in d["selection"].as_array().unwrap() {
        let b = PieceTree::new(c["text"].as_str().unwrap());
        let w =
            WrapIndex::with_metrics(&b, 8, None, &Default::default(), [10., 20.], || true).unwrap();
        let v = ViewLines::new(Arc::new(w), &HiddenLines::from_intervals([(4, 4)]));
        let base = &c["before"];
        let (range, cursor) = select_line(
            &b,
            &v,
            num(&c["row"]),
            (c["start"] == false).then(|| num(&base[0])..num(&base[1])),
        );
        assert_eq!(json!([cursor.anchor, cursor.active]), c["cursor"]);
        assert_eq!(json!([range.start, range.end]), c["origin"]);
    }
    let b = PieceTree::new("abcdefghijklmnopqrstuvwxyz1234567890\n");
    for widths in [[10., 20.], [7.6962890625, 15.392578125]] {
        let w =
            WrapIndex::with_metrics(&b, 14, None, &Default::default(), widths, || true).unwrap();
        let v = ViewLines::new(Arc::new(w), &HiddenLines::default());
        for (i, row) in d["fixedWrap"].as_array().unwrap().iter().enumerate() {
            let a = b.offset_at(v.input(i + 1, 0, &b));
            let end = b.offset_at(v.input(i + 1, usize::MAX, &b));
            assert_eq!(
                String::from_utf16_lossy(&b.slice(a..end)),
                row[0].as_str().unwrap()
            );
            assert_eq!(b.offset_at(v.input(i + 1, 1, &b)), num(&row[1]));
        }
    }
}
#[test]
fn upstream_wrap_indicators() {
    for f in data()["indicators"].as_array().unwrap() {
        for r in f["rows"].as_array().unwrap() {
            let result = WrapIndicator::for_row(
                f["enabled"] == true,
                f["column"].as_i64().unwrap().max(0) as usize,
                float(&f["half"]),
                r[0] == true,
                float(&r[1]),
            );
            let actual = result.map_or(String::new(), |g| {
                format!(
                    "<div class=\"wwi\" style=\"left:{}px;height:{}px;\">↩</div>",
                    g.left, g.height
                )
            });
            assert_eq!(actual, r[2].as_str().unwrap());
        }
    }
}
