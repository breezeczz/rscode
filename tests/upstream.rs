use rscode::editor::{core::Position, piece_tree::PieceTree};
use serde::Deserialize;
#[derive(Deserialize)]
struct Trace {
    name: String,
    initial: String,
    edits: Vec<Edit>,
}
#[derive(Deserialize)]
struct Edit {
    offset: usize,
    remove: usize,
    insert: String,
    text: String,
    lines: Vec<usize>,
    pos: Vec<[usize; 2]>,
}
#[test]
fn replay_microsoft_piece_tree_tests() {
    let traces: Vec<Trace> =
        serde_json::from_str(include_str!("fixtures/piece_tree.json")).unwrap();
    assert!(traces.len() > 20);
    for t in traces {
        let mut tree = PieceTree::new("");
        tree.replace(0..0, &t.initial.encode_utf16().collect::<Vec<_>>());
        for (step, e) in t.edits.into_iter().enumerate() {
            tree.replace(
                e.offset..e.offset + e.remove,
                &e.insert.encode_utf16().collect::<Vec<_>>(),
            );
            assert_eq!(tree.text(), e.text, "{} edit {}", t.name, step);
            assert_eq!(tree.line_count(), e.lines.len(), "{} edit {}", t.name, step);
            for (i, start) in e.lines.into_iter().enumerate() {
                assert_eq!(tree.line_start(i + 1), start, "{} edit {}", t.name, step);
            }
            for (i, [l, c]) in e.pos.into_iter().enumerate() {
                assert_eq!(
                    tree.position_at(i),
                    Position::new(l, c),
                    "{} edit {} offset {}",
                    t.name,
                    step,
                    i
                );
            }
        }
    }
}
