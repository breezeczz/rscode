use rscode::editor::{
    core::Position,
    folding::model::HiddenLines,
    model::Cursor,
    navigation::{self, Arguments, Context},
    piece_tree::PieceTree,
    view_lines::{ViewLines, WrapIndex},
};
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    anchor: usize,
    active: usize,
    view: [usize; 2],
    preferred: isize,
    view_preferred: isize,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    name: String,
    id: String,
    args: serde_json::Value,
    before: Vec<State>,
    after: Vec<State>,
    text: String,
    tab: usize,
    wrap: isize,
    hidden: Vec<[usize; 2]>,
    viewport: [usize; 2],
    sticky_tab_stops: bool,
    stop_count: usize,
}
#[test]
fn upstream_cursor_move_ranges_and_preferred_columns() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("fixtures/navigation.json")).unwrap();
    let mut errors = vec![];
    for c in cases {
        let b = PieceTree::new(&c.text);
        let wrap = if c.wrap < 0 {
            WrapIndex::default()
        } else {
            WrapIndex::compute(&b, c.wrap as usize, || true).unwrap()
        };
        let rows = ViewLines::new(
            wrap.into(),
            &HiddenLines::from_intervals(c.hidden.iter().map(|&[a, z]| (a, z))),
        );
        let mut states: Vec<_> = c
            .before
            .iter()
            .map(|s| navigation::State {
                cursor: Cursor {
                    anchor: s.anchor,
                    active: s.active,
                },
                view: Position::new(s.view[0], s.view[1]),
                leftover: s.preferred,
                view_leftover: s.view_preferred,
            })
            .collect();
        let ctx = Context {
            buffer: &b,
            rows: &rows,
            first: Position::new(c.viewport[0], 1),
            last: Position::new(c.viewport[1], 1),
            tab: c.tab,
            sticky_tabs: c.sticky_tab_stops,
            page: c.stop_count,
        };
        match c.id.as_str() {
            "cursorMove" => {
                let args: Arguments = serde_json::from_value(c.args.clone()).unwrap();
                ctx.move_states(&mut states, &args);
            }
            "cursorEnd" => ctx.move_states(
                &mut states,
                &Arguments {
                    to: "end".into(),
                    ..Default::default()
                },
            ),
            "_moveTo" | "_moveToSelect" => {
                let p = &c.args["position"];
                states = vec![ctx.move_to(
                    states[0],
                    Position::new(
                        p["lineNumber"].as_u64().unwrap() as usize,
                        p["column"].as_u64().unwrap() as usize,
                    ),
                    c.id == "_moveToSelect",
                )]
            }
            _ => panic!("{}", c.id),
        }
        assert_eq!(states.len(), c.after.len());
        for (s, z) in states.iter().zip(&c.after) {
            let a = (
                s.cursor.anchor,
                s.cursor.active,
                [s.view.line, s.view.column],
                s.leftover,
                s.view_leftover,
            );
            let expected = (z.anchor, z.active, z.view, z.preferred, z.view_preferred);
            if a != expected {
                errors.push(format!(
                    "{} {} {}: {:?}, expected {:?}",
                    c.name, c.id, c.args, a, expected
                ));
            }
        }
    }
    assert!(
        errors.is_empty(),
        "{} differences:\n{}",
        errors.len(),
        errors.join("\n")
    );
}
