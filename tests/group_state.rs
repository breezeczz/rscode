use rscode::editor::group::{EditorGroup, SerializedGroup, SerializedInput};
use serde::Deserialize;
#[derive(Deserialize)]
struct Case {
    name: String,
    order: Vec<usize>,
    inputs: Vec<Option<SerializedInput>>,
    preview: Option<isize>,
    sticky: isize,
    locked: bool,
    state: SerializedGroup,
}
#[test]
fn replay_upstream_group_storage() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("fixtures/editor-groups.json")).unwrap();
    for c in cases {
        let mut group = EditorGroup::new(0);
        group.id = c.state.id;
        group.editors = (0..c.inputs.len()).collect();
        group.mru = c.order;
        group.preview = c.preview.and_then(|p| usize::try_from(p).ok());
        group.sticky = usize::try_from(c.sticky).ok();
        group.locked = c.locked;
        let state = group.serialize(|i| c.inputs[i].clone());
        assert_eq!(state, c.state, "{}", c.name);
        let mut next = 0;
        let copy = EditorGroup::deserialize(&state, |_| {
            let id = next;
            next += 1;
            Some(id)
        });
        assert_eq!(copy.serialize(|i| Some(state.editors[i].clone())), state);
    }
}
