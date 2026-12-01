use rscode::editor::{
    brackets::BracketPairs,
    core::{Position, Range},
    model::Cursor,
    piece_tree::PieceTree,
    smart_select::{self, json, Session},
};
use serde_json::Value;
use std::time::Duration;
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/smart-select.json")).unwrap()
}
fn n(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}
fn cursor_lists(v: &Value) -> Vec<Cursor> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| Cursor {
            anchor: n(&p[0]),
            active: n(&p[1]),
        })
        .collect()
}
fn decode(v: &Value) -> Range {
    Range::new(
        Position::new(n(&v[0]), n(&v[1])),
        Position::new(n(&v[2]), n(&v[3])),
    )
}
fn brackets(b: &PieceTree, indices: &Value) -> BracketPairs {
    let mut p = BracketPairs::default();
    for i in indices.as_array().unwrap() {
        p.token(n(i), b.unit(n(i)).unwrap());
    }
    p
}
#[test]
fn original_word_helper_window_and_offsets() {
    for c in fixture()["words"].as_array().unwrap() {
        let b = PieceTree::new(c["text"].as_str().unwrap());
        for s in c["items"].as_array().unwrap() {
            let at = n(&s[0]);
            let actual = rscode::editor::word_helper::word_at(&b, b.position_at(at), None)
                .map(|r| [r.start, r.end]);
            assert_eq!(serde_json::json!(actual), s[1], "{at}");
        }
    }
}
#[test]
fn upstream_smart_select_configuration() {
    for c in fixture()["settings"].as_array().unwrap() {
        let s = rscode::editor::view_settings::ViewSettings::read(
            &c["u"],
            &c["w"],
            c["lang"].as_str().unwrap(),
        )
        .smart_select;
        assert_eq!(
            serde_json::json!({"selectSubwords":s.subwords,"selectLeadingAndTrailingWhitespace":s.trivia}),
            c["out"]
        );
    }
}
#[test]
fn original_word_bracket_and_combined_ranges() {
    let pattern =
        regress::Regex::new(r#"(-?\d*\.\d\w*)|([^`~!@#$%^&*()=+\[\]{}\\;:'",.<>/?\s]+)"#).unwrap();
    for c in fixture()["original"].as_array().unwrap() {
        let b = PieceTree::new(c["text"].as_str().unwrap());
        let index = brackets(&b, &c["brackets"]);
        let at = n(&c["offset"]);
        let pos = b.position_at(at);
        let word =
            || smart_select::word_ranges(&b, pos, c["sub"].as_bool().unwrap(), Some(&pattern));
        let bracket =
            || smart_select::bracket_ranges(&b, at, &mut &index, Duration::from_secs(5), || true);
        let actual = match c["mode"].as_str().unwrap() {
            "word" => word(),
            "bracket" => bracket(),
            _ => {
                let mut raw = c["raw"]
                    .as_array()
                    .map_or_else(bracket, |v| v.iter().map(decode).collect());
                raw.extend(word());
                smart_select::combine(&b, pos, raw, c["trivia"].as_bool().unwrap())
            }
        };
        assert_eq!(
            actual,
            c["expected"]
                .as_array()
                .unwrap()
                .iter()
                .map(decode)
                .collect::<Vec<_>>(),
            "{c}"
        );
    }
}
#[test]
fn json_language_service_selection_ranges() {
    let f = fixture();
    for c in f["json"]
        .as_array()
        .unwrap()
        .iter()
        .chain(f["serviceTests"].as_array().unwrap())
    {
        let b = PieceTree::new(c["text"].as_str().unwrap());
        let pts: Vec<_> = c["pts"].as_array().unwrap().iter().map(n).collect();
        let result = json::selection_ranges(&b, &pts, || true).unwrap();
        for ((rs, expected), p) in result
            .iter()
            .zip(c["expected"].as_array().unwrap())
            .zip(pts)
        {
            let actual: Vec<_> = rs
                .iter()
                .map(|r| [b.offset_at(r.start), b.offset_at(r.end)])
                .collect();
            assert_eq!(serde_json::json!(actual), *expected, "{} at {p}", c["text"]);
        }
    }
}
#[test]
fn deeply_nested_json_and_cancelled_requests() {
    let depth = 8192;
    let b = PieceTree::new(&("[".repeat(depth) + "0" + &"]".repeat(depth)));
    let result = json::selection_ranges(&b, &[depth, depth], || true).unwrap();
    assert_eq!(result[0], result[1]);
    assert_eq!(result[0].len(), 2 * depth + 1);
    assert_eq!(result[0].last().unwrap().end, b.position_at(b.len()));
    let checks = std::cell::Cell::new(0);
    assert!(json::selection_ranges(&b, &[depth], || {
        checks.set(checks.get() + 1);
        checks.get() < 16
    })
    .is_none());
}
#[test]
fn upstream_controller_history_and_multiple_cursors() {
    for c in fixture()["controller"].as_array().unwrap() {
        let b = PieceTree::new(c["text"].as_str().unwrap());
        let pairs = brackets(&b, &c["brackets"]);
        let mut cursors = cursor_lists(&c["before"]);
        let mut history = None;
        for step in c["steps"].as_array().unwrap() {
            let expected = cursor_lists(&step[1]);
            if step[0] == "set" {
                cursors = expected;
                history = None;
                continue;
            }
            let session = history.get_or_insert_with(|| {
                let positions: Vec<_> = cursors.iter().map(|s| s.active).collect();
                let raw = if c["json"] == true {
                    json::selection_ranges(&b, &positions, || true).unwrap()
                } else {
                    positions
                        .iter()
                        .map(|&p| {
                            smart_select::bracket_ranges(
                                &b,
                                p,
                                &mut &pairs,
                                Duration::from_secs(5),
                                || true,
                            )
                        })
                        .collect()
                };
                let ranges = positions
                    .iter()
                    .zip(raw)
                    .map(|(&p, mut raw)| {
                        let pos = b.position_at(p);
                        raw.extend(smart_select::word_ranges(&b, pos, c["sub"] == true, None));
                        smart_select::combine(&b, pos, raw, c["trivia"] == true)
                    })
                    .collect();
                Session::new(&b, &cursors, ranges).unwrap()
            });
            cursors = session.step(&b, step[0] == "grow");
            assert_eq!(cursors, expected, "{} {:?}", c["text"], step);
        }
    }
}
