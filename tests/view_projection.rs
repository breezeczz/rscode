use rscode::editor::{
    piece_tree::PieceTree,
    wrapping::{Affinity, Injection, LineProjection},
};
use serde::Deserialize;
#[derive(Deserialize)]
struct Row {
    min: usize,
    max: usize,
    body: String,
    coordinates: Vec<serde_json::Value>,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    text: String,
    injections: Vec<Injection>,
    breaks: Vec<usize>,
    columns: Vec<f64>,
    indent: usize,
    rows: Vec<Row>,
}
#[test]
fn upstream_projected_rows_and_cursor_affinities() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("fixtures/view-projection.json")).unwrap();
    for c in cases {
        let buffer = PieceTree::new(&c.text);
        let p = LineProjection::from_parts(c.breaks, c.columns, c.indent, c.injections);
        let mut start = 0;
        for (row, expected) in c.rows.into_iter().enumerate() {
            let end = p.breaks[row];
            let indent = if row == 0 { 0 } else { p.indent };
            assert_eq!(indent, expected.min);
            assert_eq!(end - start + indent, expected.max);
            let content = " ".repeat(indent)
                + &String::from_utf16_lossy(&p.render_slice(&buffer, 1, start..end));
            assert_eq!(content, expected.body, "{} row {row}", c.name);
            for sample in expected.coordinates {
                let col = sample[0].as_u64().unwrap() as usize;
                assert_eq!(p.input(row, col), sample[1].as_u64().unwrap() as usize);
                for (i, aff) in [
                    Affinity::Left,
                    Affinity::Right,
                    Affinity::None,
                    Affinity::LeftOfInjected,
                    Affinity::RightOfInjected,
                ]
                .into_iter()
                .enumerate()
                {
                    let actual = p.normalize(row, col, aff);
                    assert_eq!(
                        serde_json::json!([actual.0, actual.1]),
                        sample[i + 2],
                        "{} row {row} col {col} affinity {i}",
                        c.name
                    );
                }
            }
            start = end;
        }
    }
}
