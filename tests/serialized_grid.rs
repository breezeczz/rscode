use rscode::editor::layout::{Node, SerializedGrid};
use serde::Deserialize;
use serde_json::Value;
#[derive(Deserialize)]
struct Case {
    name: String,
    grid: SerializedGrid<Value>,
    restored: Option<SerializedGrid<Value>>,
    width: Option<f64>,
    height: Option<f64>,
}
#[test]
fn replay_serializable_grid() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("fixtures/serialized-grid.json")).unwrap();
    assert!(cases.len() > 10);
    for c in cases {
        let mut data = vec![];
        let tree = Node::deserialize(&c.grid, |leaf| {
            data.push(leaf.clone());
            Ok(data.len() - 1)
        })
        .unwrap();
        let result = tree.serialize(
            c.width.unwrap_or(c.grid.width),
            c.height.unwrap_or(c.grid.height),
            |i| data[i].clone(),
        );
        assert_eq!(result, c.restored.unwrap_or(c.grid), "{}", c.name);
    }
}
