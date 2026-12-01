use super::*;
use serde_json::{json, Value};
use winit::{event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows};

fn snapshot(app: &App) -> Value {
    Value::Array(app.views.iter().map(|v|json!({"editors":v.tabs.editors,"mru":v.tabs.mru,"selected":v.tabs.selection,"sticky":v.tabs.sticky.map_or(-1,|s|s as isize)})).collect())
}
#[test]
fn upstream_tab_gestures() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/tab-gestures.json")).unwrap();
    let events = EventLoop::<Job>::with_user_event()
        .with_any_thread(true)
        .build()
        .unwrap();
    let mut app = App::new(events.create_proxy());
    app.docs = (0..6).map(|_| Some(Document::untitled())).collect();
    app.views = vec![View::new(0), View::new(4)];
    for (v, ids) in app.views.iter_mut().zip([vec![1, 2, 3], vec![5]]) {
        let first = v.doc;
        for id in ids {
            v.tabs.open(id);
            v.doc = id;
        }
        v.tabs.apply(Operation::Stick(first));
    }
    app.grid.split(0, 1, grid::Axis::Horizontal, false);
    assert_eq!(snapshot(&app), fixture["initial"]);
    for s in fixture["steps"].as_array().unwrap() {
        let op = &s["op"];
        let g = op[1].as_u64().unwrap() as usize;
        let n = op[2].as_u64().unwrap() as usize;
        app.focus_group(g);
        if op[0] == "drop" {
            let uid = app.views[g].tabs.id;
            let ids = app.views[g].tabs.selected_editors().collect();
            app.drop_editors(
                uid,
                ids,
                n,
                op[3].as_u64().unwrap() as usize,
                op[4].as_bool().unwrap(),
            );
        } else {
            app.mods = if op[0] == "ctrl" {
                ModifiersState::CONTROL
            } else {
                ModifiersState::SHIFT
            };
            app.tab_click(g, n, false);
            app.mods = ModifiersState::empty();
        }
        assert_eq!(snapshot(&app), s["after"], "{op}");
    }
}
