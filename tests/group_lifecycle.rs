use rscode::editor::group::{
    CloseContext, EditorGroup, Event, OpenOptions, OpenPosition, Operation,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
#[derive(Deserialize, Debug, PartialEq)]
struct State {
    editors: Vec<usize>,
    mru: Vec<usize>,
    selection: Vec<usize>,
    sticky: isize,
    preview: Option<usize>,
    transient: BTreeSet<usize>,
    locked: bool,
}
impl State {
    fn restore(self) -> EditorGroup {
        let mut g = EditorGroup::new(0);
        g.editors = self.editors;
        g.mru = self.mru;
        g.selection = self.selection;
        g.sticky = self.sticky.try_into().ok();
        g.preview = self.preview;
        g.transient = self.transient;
        g.locked = self.locked;
        g
    }
    fn from(g: EditorGroup) -> Self {
        Self {
            editors: g.editors,
            mru: g.mru,
            selection: g.selection,
            sticky: g.sticky.map_or(-1, |i| i as isize),
            preview: g.preview,
            transient: g.transient,
            locked: g.locked,
        }
    }
}
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Args {
    editor: Option<usize>,
    index: Option<isize>,
    sticky: bool,
    pinned: bool,
    transient: bool,
    active: bool,
    inactive: Vec<usize>,
    context: u8,
    open_next: bool,
    value: bool,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    op: String,
    args: Args,
    position: String,
    recent: bool,
    before: State,
    after: State,
    events: Vec<Value>,
}
fn event(e: Event) -> Value {
    let (kind, editor, index) = match e {
        Event::GroupActive => return json!({"kind":0}),
        Event::GroupIndex => return json!({"kind":1}),
        Event::GroupLabel => return json!({"kind":2}),
        Event::Locked => return json!({"kind":3}),
        Event::Selection => return json!({"kind":4}),
        Event::Opened(id, i) => (5, id, i),
        Event::Closed {
            editor,
            index,
            sticky,
            context,
        } => {
            return json!({"kind":6,"editor":editor,"index":index,"sticky":sticky,"context":context as u8})
        }
        Event::Moved { editor, from, to } => {
            return json!({"kind":7,"editor":editor,"index":to,"old":from})
        }
        Event::Active(id, i) => (8, id, i as isize),
        Event::Pinned(id, i) => (11, id, i as isize),
        Event::Transient(id, i) => (12, id, i),
        Event::Sticky(id, i) => (13, id, i as isize),
    };
    json!({"kind":kind,"editor":editor,"index":index})
}
#[test]
fn upstream_tab_reveal() {
    use rscode::editor::group::tab_strip::TabStrip;
    let data: Value = serde_json::from_str(include_str!("fixtures/tab-gestures.json")).unwrap();
    let mut strip = TabStrip::default();
    for c in data["strip"].as_array().unwrap() {
        let n = |key: &str| c[key].as_f64().unwrap() as f32;
        strip.scroll_by(n("delta"));
        strip.reveal = c["force"].as_bool().unwrap();
        strip.layout(n("width"), n("total"), n("left")..n("left") + n("tab"));
        assert_eq!(strip.left, n("scroll"), "{c}");
    }
}
#[test]
fn upstream_group_transitions_and_events() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("fixtures/group-actions.json")).unwrap();
    for c in cases {
        let mut g = c.before.restore();
        g.positioning = match c.position.as_str() {
            "left" => OpenPosition::Left,
            "first" => OpenPosition::First,
            "last" => OpenPosition::Last,
            "right" => OpenPosition::Right,
            p => panic!("{p}"),
        };
        g.focus_recent = c.recent;
        let a = c.args;
        let id = a.editor.unwrap_or(0);
        let op = match c.op.as_str() {
            "openEditor" => Operation::Open(
                id,
                OpenOptions {
                    index: a.index,
                    active: a.active,
                    pinned: a.pinned,
                    sticky: a.sticky,
                    transient: a.transient,
                    inactive: a.inactive,
                },
            ),
            "closeEditor" => Operation::Close(
                id,
                [
                    CloseContext::Unknown,
                    CloseContext::Replace,
                    CloseContext::Move,
                    CloseContext::Unpin,
                ][a.context as usize],
                a.open_next,
            ),
            "moveEditor" => Operation::Move(id, a.index.unwrap()),
            "setActive" => Operation::SetActive(a.editor),
            "setSelection" => Operation::Select(id, a.inactive),
            "pin" => Operation::Pin(id),
            "unpin" => Operation::Unpin(id),
            "stick" => Operation::Stick(id),
            "unstick" => Operation::Unstick(id),
            "setTransient" => Operation::Transient(id, a.value),
            "lock" => Operation::Lock(a.value),
            "setLabel" => Operation::Label,
            "setIndex" => Operation::Index,
            p => panic!("{p}"),
        };
        let events: Vec<_> = g.apply(op).into_iter().map(event).collect();
        assert_eq!(events, c.events, "{} {} event sequence", c.name, c.op);
        assert_eq!(State::from(g), c.after, "{} {}", c.name, c.op);
    }
}
