use rscode::editor::{
    line_heights::{HeightRange, LineHeights},
    lines_layout::{LinesLayout, Whitespace},
};
use serde_json::{json, Value};
use std::collections::HashMap;
fn data() -> Value {
    serde_json::from_str(include_str!("fixtures/line-heights.json")).unwrap()
}
fn n(v: &Value) -> i64 {
    v.as_i64().unwrap()
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap()
}
fn ranges(list: &Value) -> Vec<HeightRange> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|v| {
            HeightRange::new(
                s(&v["decorationId"]),
                n(&v["startLineNumber"]),
                n(&v["endLineNumber"]),
                v["lineHeight"].as_f64().unwrap(),
            )
        })
        .collect()
}
fn update(m: &mut LineHeights, op: &str, a: &Value) {
    match op {
        "default" => m.set_default(n(&a[0])),
        "insertOrChangeCustomLineHeight" => m.set(HeightRange::new(
            s(&a[0]),
            n(&a[1]),
            n(&a[2]),
            a[3].as_f64().unwrap(),
        )),
        "removeCustomLineHeight" => m.remove(s(&a[0])),
        "onLinesInserted" => m.lines_inserted(n(&a[0]), n(&a[1])),
        "onLinesDeleted" => m.lines_deleted(n(&a[0]), n(&a[1])),
        _ => panic!("{op}"),
    }
}
#[test]
fn upstream_custom_heights() {
    for t in data()["heights"].as_array().unwrap() {
        let mut m = LineHeights::new(n(&t["args"][0]), ranges(&t["args"][1]));
        for step in t["steps"].as_array().unwrap() {
            let op = s(&step[0]);
            let args = &step[1];
            let actual = match op {
                "heightForLineNumber" => json!(m.height(n(&args[0]))),
                "getAccumulatedLineHeightsIncludingLineNumber" => json!(m.accumulated(n(&args[0]))),
                _ => {
                    update(&mut m, op, args);
                    Value::Null
                }
            };
            assert_eq!(actual, step[2], "{} {op} {args}", t["name"]);
        }
    }
}
#[test]
fn upstream_vertical_layout() {
    for trace in data()["layouts"].as_array().unwrap() {
        let ctor = &trace["args"];
        let mut m = LinesLayout::new(
            n(&ctor[0]),
            n(&ctor[1]),
            n(&ctor[2]),
            n(&ctor[3]),
            ranges(&ctor[4]),
        );
        let mut ids = HashMap::<String, String>::new();
        for step in trace["steps"].as_array().unwrap() {
            let op = s(&step[0]);
            let a = &step[1];
            let line = || n(&a[0]);
            let idx = || line() as usize;
            let zones = || a.get(1).is_some_and(|v| v == true);
            let value = match op {
                "changeWhitespace" => json!(m.change_whitespace(|b| {
                    for action in a.as_array().unwrap() {
                        let v = &action[1];
                        match s(&action[0]) {
                            "insertWhitespace" => {
                                let id = b.insert(n(&v[0]), n(&v[1]), n(&v[2]), n(&v[3]));
                                ids.insert(s(&action[2]).into(), id);
                            }
                            "changeOneWhitespace" => b.change(
                                ids.get(s(&v[0])).map_or(s(&v[0]), String::as_str),
                                n(&v[1]),
                                n(&v[2]),
                            ),
                            "removeWhitespace" => {
                                b.remove(ids.get(s(&v[0])).map_or(s(&v[0]), String::as_str))
                            }
                            other => panic!("{other}"),
                        }
                    }
                })),
                "changeLineHeights" => {
                    for action in a.as_array().unwrap() {
                        update(&mut m.heights, s(&action[0]), &action[1]);
                    }
                    json!(!a.as_array().unwrap().is_empty())
                }
                "setDefaultLineHeight" => {
                    m.heights.set_default(line());
                    Value::Null
                }
                "setPadding" => {
                    m.padding_top = line();
                    m.padding_bottom = n(&a[1]);
                    Value::Null
                }
                "onLinesDeleted" => {
                    m.lines_deleted(line(), n(&a[1]));
                    Value::Null
                }
                "onLinesInserted" => {
                    m.lines_inserted(line(), n(&a[1]));
                    Value::Null
                }
                "onFlushed" => {
                    m.flushed(line(), ranges(&a[1]));
                    Value::Null
                }
                "getVerticalOffsetForLineNumber" => json!(m.top(line(), zones())),
                "getVerticalOffsetAfterLineNumber" => json!(m.bottom(line(), zones())),
                "getLineNumberAtOrAfterVerticalOffset" => json!(m.line_at(line())),
                "getLinesViewportData" => json!(m.viewport(line(), n(&a[1]))),
                "getWhitespaceAccumulatedHeightBeforeLineNumber" => json!(m.spaces_before(line())),
                "getIdForWhitespaceIndex" => json!(m.spaces()[idx()].id),
                "getAfterLineNumberForWhitespaceIndex" => {
                    json!(m.spaces()[idx()].after_line_number)
                }
                "getFirstWhitespaceIndexAfterLineNumber" => {
                    json!(m.first_space_after(line()).map_or(-1, |i| i as i64))
                }
                "getWhitespaceIndexAtOrAfterVerticallOffset" => {
                    json!(m.space_at_or_after(line()).map_or(-1, |i| i as i64))
                }
                "getHeightForWhitespaceIndex" => json!(m.spaces()[idx()].height),
                "getWhitespacesAccumulatedHeight" => json!(m.space_sum(idx())),
                "getWhitespaceAtVerticalOffset" => json!(m.space_at(line())),
                "getWhitespaceViewportData" => json!(m.space_viewport(line(), n(&a[1]))),
                "getLinesTotalHeight" => json!(m.total()),
                "getLineHeightForLineNumber" => json!(m.heights.height(line())),
                "getWhitespaces" => json!(m.spaces()),
                "getWhitespaceMinWidth" => json!(m.min_width()),
                "hasWhitespace" => json!(!m.spaces().is_empty()),
                "isAfterLines" => json!(line() > m.total()),
                "isInTopPadding" => json!(m.padding_top != 0 && line() < m.padding_top),
                "isInBottomPadding" => {
                    json!(m.padding_bottom != 0 && line() >= m.total() - m.padding_bottom)
                }
                "getWhitespacesCount" => json!(m.spaces().len()),
                "getWhitespacesTotalHeight" => json!(m.spaces_height()),
                "getVerticalOffsetForWhitespaceIndex" => json!(m.space_top(idx())),
                _ => panic!("{op}"),
            };
            fn convert(v: &mut Value, ids: &HashMap<String, String>) {
                match v {
                    Value::String(s) => {
                        if let Some(target) = ids.get(s) {
                            *s = target.clone()
                        }
                    }
                    Value::Object(m) => m.values_mut().for_each(|v| convert(v, ids)),
                    Value::Array(a) => a.iter_mut().for_each(|v| convert(v, ids)),
                    _ => {}
                }
            }
            let mut want = step[2].clone();
            convert(&mut want, &ids);
            assert_eq!(value, want, "{} {op} {a}", trace["name"]);
        }
    }
}
#[test]
fn upstream_projected_view_zones() {
    use rscode::editor::{
        folding::model::HiddenLines,
        piece_tree::PieceTree,
        view_lines::{ViewLines, WrapIndex},
        view_zones::Zone,
        wrapping::Affinity,
    };
    let b = PieceTree::new("abcdefghijklmno\nhidden\nhidden\nabcdefghijklmnopq\nend");
    let w = WrapIndex::with_metrics(&b, 8, None, &Default::default(), [10., 20.], || true).unwrap();
    let lines = ViewLines::new(
        std::sync::Arc::new(w),
        &HiddenLines::from_intervals([(2, 3)]),
    );
    for c in data()["zones"].as_array().unwrap() {
        let z = &c["zone"];
        let zone = Zone {
            after_line: n(&z["afterLineNumber"]) as usize,
            after_column: z["afterColumn"].as_u64().map(|n| n as usize),
            ordinal: z["ordinal"].as_i64(),
            height_px: z["heightInPx"].as_f64(),
            height_lines: z["heightInLines"].as_f64(),
            min_width: z["minWidthInPx"].as_f64().unwrap_or(0.),
            show_in_hidden: z["showInHiddenAreas"] == true,
            affinity: match z["afterColumnAffinity"].as_u64() {
                Some(0) => Affinity::Left,
                Some(1) => Affinity::Right,
                _ => Affinity::None,
            },
            ..Default::default()
        };
        let p = zone.project(&b, &lines, 19);
        let expected = &c["props"];
        assert_eq!(p.after, n(&expected["afterViewLineNumber"]), "{z}");
        assert_eq!(p.height, expected["heightInPx"].as_f64().unwrap());
        assert_eq!(p.min_width, expected["minWidthInPx"].as_f64().unwrap());
        assert_eq!(p.hidden, expected["isInHiddenArea"] == true);
        assert_eq!(p.ordinal, n(&c["ordinal"]));
    }
}
#[test]
fn scrollbar_and_editor_zoom() {
    use rscode::editor::{scrollbar::Scrollbar, view_settings::ViewSettings};
    let d = data();
    for c in d["scrollbars"].as_array().unwrap() {
        let a = &c["args"];
        let bar = Scrollbar::new(n(&a[0]), n(&a[1]), n(&a[2]), n(&a[3]), n(&a[4]), n(&a[5]));
        assert_eq!(
            json!([
                bar.available,
                bar.thickness,
                bar.needed,
                bar.size,
                bar.position
            ]),
            c["measure"]
        );
        for p in c["points"].as_array().unwrap() {
            let x = p[0].as_f64().unwrap();
            assert_eq!(
                json!([
                    bar.from_offset(x),
                    bar.from_paged_offset(x),
                    bar.from_delta(x)
                ]),
                json!([p[1], p[2], p[3]])
            );
        }
    }
    for c in d["zoom"].as_array().unwrap() {
        let cfg = ViewSettings::read(
            &json!({"editor.fontSize":c["size"],"editor.lineHeight":c["h"]}),
            &Value::Null,
            "rust",
        )
        .zoomed(n(&c["level"]) as i8);
        assert_eq!(cfg.row_height, n(&c["height"]));
        assert!((f64::from(cfg.font.size) - c["font"].as_f64().unwrap()).abs() < 0.00001);
    }
}
#[test]
fn upstream_whitespace_order() {
    for c in data()["insertions"].as_array().unwrap() {
        let spaces: Vec<_> = c[0]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| Whitespace::new(String::new(), n(&s[0]), n(&s[1]), 0, 0))
            .collect();
        assert_eq!(
            LinesLayout::find_insertion_index(&spaces, n(&c[1]), n(&c[2])),
            n(&c[3]) as usize
        );
    }
}
