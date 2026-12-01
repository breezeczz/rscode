// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// SelectionAnchorController, src/vs/editor/contrib/anchorSelect/browser/anchorSelect.ts.
use crate::editor::{
    core::Range,
    decoration_store::{DecorationId, Delta, Options},
    model::TextModel,
};
use std::sync::{Arc, LazyLock};
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Set,
    GoTo,
    Select,
    Cancel,
}
pub const ACTIONS: &[(Action, &str, &str)] = &[
    (
        Action::Set,
        "Set Selection Anchor",
        "editor.action.setSelectionAnchor",
    ),
    (
        Action::GoTo,
        "Go to Selection Anchor",
        "editor.action.goToSelectionAnchor",
    ),
    (
        Action::Select,
        "Select from Anchor to Cursor",
        "editor.action.selectFromAnchorToCursor",
    ),
    (
        Action::Cancel,
        "Cancel Selection Anchor",
        "editor.action.cancelSelectionAnchor",
    ),
];
static OPTIONS: LazyLock<Arc<Options>> = LazyLock::new(|| {
    Arc::new(Options::new(
        serde_json::json!({"description":"selection-anchor","stickiness":1,"className":"selection-anchor","hoverMessage":{"value":"Selection Anchor"}}),
    ))
});
#[derive(Default, Clone, Copy)]
pub struct Anchor(Option<DecorationId>);
impl Anchor {
    pub fn position(&self, m: &TextModel) -> Option<usize> {
        m.decorations.get(self.0?).map(|d| d.range.start)
    }
    pub fn run(&mut self, action: Action, m: &mut TextModel, owner: u64) {
        match action {
            Action::Set => {
                let p = m.buffer.position_at(m.cursors[0].active);
                let old = self.0.into_iter().collect::<Vec<_>>();
                m.decorations.change(|store| {
                    store.delta(&m.buffer, owner, &old, &[], false);
                    self.0 = store
                        .delta(
                            &m.buffer,
                            owner,
                            &[],
                            &[Delta {
                                range: Range::new(p, p),
                                options: OPTIONS.clone(),
                            }],
                            false,
                        )
                        .first()
                        .copied();
                });
            }
            Action::GoTo => {
                if let Some(p) = self.position(m) {
                    m.select(p, p);
                }
            }
            Action::Select => {
                if let Some(start) = self.position(m) {
                    let end = m.cursors[0].active;
                    m.select(start, end);
                    self.run(Action::Cancel, m, owner);
                }
            }
            Action::Cancel => {
                if let Some(id) = self.0.take() {
                    m.decorations.delta(&m.buffer, owner, &[id], &[], false);
                }
            }
        }
    }
}
