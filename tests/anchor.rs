use rscode::editor::{
    commands::anchor::{Action, Anchor},
    decorations::{Stickiness, TrackedRange},
    model::{Edit, TextModel},
};
#[test]
fn upstream_anchor_controller() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/anchor.json")).unwrap();
    let mut m = TextModel::new("one\ntwo 😀 words");
    let mut anchor = Anchor::default();
    for t in cases.as_array().unwrap() {
        let op = &t["op"];
        match op[0].as_str().unwrap() {
            "pos" => {
                let i = op[1].as_u64().unwrap() as usize;
                m.select(i, i)
            }
            "insert" => {
                let i = op[1].as_u64().unwrap() as usize;
                let text: Vec<_> = op[2].as_str().unwrap().encode_utf16().collect();
                let mut selection = TrackedRange {
                    range: m.cursors[0].range(),
                    stickiness: Stickiness::Always,
                    collapse_on_replace: false,
                };
                selection.accept_edit(i..i, text.len(), false);
                m.apply(vec![Edit { range: i..i, text }], false).unwrap();
                m.select(selection.range.end, selection.range.end);
            }
            a => anchor.run(
                match a {
                    "set" => Action::Set,
                    "goto" => Action::GoTo,
                    "select" => Action::Select,
                    "cancel" => Action::Cancel,
                    _ => panic!("{a}"),
                },
                &mut m,
                1,
            ),
        }
        assert_eq!(m.buffer.text(), t["text"]);
        assert_eq!(
            anchor.position(&m),
            t["anchor"].as_u64().map(|n| n as usize)
        );
        assert_eq!(
            serde_json::json!([m.cursors[0].anchor, m.cursors[0].active]),
            t["selection"],
            "{op}"
        );
    }
}
