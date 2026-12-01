// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// UserSettingsRenderer, EditSettingRenderer and EditPreferenceWidget.
use super::*;
use crate::editor::{
    decoration_store::{DecorationId, Filter},
    model::Edit,
    preferences::{preferences, Preference},
};
use std::{io::Write, sync::Arc};

#[derive(Clone, Default)]
pub(super) struct PreferenceState {
    doc: Option<(usize, u64, u64)>,
    version: u64,
    entries: Arc<Vec<Preference>>,
    ids: Vec<DecorationId>,
    caret: Option<usize>,
    hover: Option<usize>,
    shown: Option<usize>,
}
pub(super) struct PreferenceMenu {
    pub group: u64,
    pub doc: usize,
    pub version: u64,
    pub pos: (f32, f32),
    pub entries: Vec<Preference>,
    pub selected: Option<usize>,
}
impl App {
    pub(super) fn open_settings(&mut self, workspace: bool) {
        let path = if workspace {
            self.root.as_ref().map(|p| p.join(".vscode/settings.json"))
        } else {
            self.session
                .as_ref()
                .map(|s| s.data_dir.join("User/settings.json"))
        };
        let Some(path) = path else {
            self.notice(
                if workspace {
                    "Open a folder to edit workspace settings"
                } else {
                    "No user profile is available"
                }
                .into(),
            );
            return;
        };
        let result = (|| -> Result<(), String> {
            if !path.exists() {
                std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
                match std::fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&path)
                {
                    Ok(mut file) => file.write_all(b"{\n}").map_err(|e| e.to_string())?,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e.to_string()),
                }
            }
            self.reload_settings();
            self.open(&path)
        })();
        if let Err(e) = result {
            self.notice(e);
        }
    }
    pub(super) fn prepare_preference(&mut self, g: usize, b: renderer::Rect) {
        let doc = self.views[g].doc;
        let d = self.docs[doc].as_ref().unwrap();
        let uid = self.views[g].tabs.id;
        let key = self
            .settings_file(d.path.as_deref())
            .then_some((doc, d.model.identity, uid));
        let enabled = self.view_settings(doc).glyph;
        let v = &mut self.views[g];
        let body = renderer::Rect::new(b.x, b.y + 54., b.w, (b.h - 54.).max(0.));
        let hover = if v.vertical.ready()
            && body.hit(self.mouse.0, self.mouse.1)
            && v.scroll_y() + ((self.mouse.1 - body.y) as i64) < v.vertical.lines().total()
        {
            let row = v.screen_row(self.mouse.1 - body.y);
            (row <= v.projection.lines.total(d.model.buffer.line_count()))
                .then(|| v.projection.lines.segment(row).line)
        } else {
            None
        };
        let state = &mut v.pref;
        if state.doc != key {
            if let Some((old, _, owner)) = state.doc {
                if let Some(m) = self
                    .docs
                    .get_mut(old)
                    .and_then(Option::as_mut)
                    .map(|d| &mut d.model)
                {
                    m.decorations
                        .delta(&m.buffer, owner, &state.ids, &[], false);
                }
            }
            *state = PreferenceState {
                doc: key,
                ..Default::default()
            };
        }
        if key.is_none() {
            return;
        }
        let m = &mut self.docs[doc].as_mut().unwrap().model;
        let changed = state.version != m.version;
        if changed {
            state.entries = Arc::new(preferences(&m.buffer));
            state.version = m.version;
        }
        let cursor = if g == self.group {
            m.cursors.first()
        } else {
            v.selections.get(&doc).and_then(|(_, c)| c.first())
        };
        let caret = cursor.map(|c| m.buffer.position_at(c.active).line);
        let find = |line: Option<usize>| {
            line.and_then(|n| {
                state
                    .entries
                    .iter()
                    .find(|p| p.key_line <= n && n <= p.last_line)
            })
            .map(|p| p.value_line)
        };
        let mut shown = if !enabled {
            None
        } else if changed || state.caret != caret {
            find(caret)
        } else if state.hover != hover {
            find(hover).or_else(|| find(caret))
        } else {
            state.shown.or_else(|| find(caret))
        };
        if let Some(line) = shown {
            let free = m
                .decorations
                .query(
                    m.buffer.line_start(line)..m.buffer.line_end(line),
                    Filter {
                        owner: uid,
                        margin_only: true,
                        ..Default::default()
                    },
                )
                .into_iter()
                .all(|d| {
                    d.options.attributes()["glyphMarginClassName"]
                        .as_str()
                        .is_none_or(|s| s.contains("codicon codicon-settings-edit"))
                });
            if !free {
                shown = None;
            }
        }
        if changed || shown != state.shown {
            let new: Vec<_> = shown
                .into_iter()
                .map(crate::editor::preferences::edit_icon)
                .collect();
            state.ids = m.decorations.delta(&m.buffer, uid, &state.ids, &new, false);
        }
        state.caret = caret;
        state.hover = hover;
        state.shown = shown;
    }
    pub(super) fn preference_menu_at(&mut self, g: usize, line: usize) {
        self.focus_group(g);
        self.focus = None;
        let v = &self.views[g];
        if v.pref.shown != Some(line) {
            return;
        }
        let entries: Vec<_> = v
            .pref
            .entries
            .iter()
            .filter(|p| p.key_line <= line && line <= p.last_line)
            .cloned()
            .collect();
        if entries.is_empty() {
            return;
        }
        let selected = (entries.len() == 1).then_some(0);
        self.pref_menu = Some(PreferenceMenu {
            group: v.tabs.id,
            doc: v.doc,
            version: self.doc().model.version,
            pos: self.mouse,
            selected,
            entries,
        });
    }
    pub(super) fn choose_preference(&mut self, i: usize) {
        let Some(menu) = self.pref_menu.take() else {
            return;
        };
        if self.views[self.group].tabs.id != menu.group
            || self.id() != menu.doc
            || self.doc().model.version != menu.version
        {
            return;
        }
        let Some(selected) = menu.selected else {
            if i < menu.entries.len() {
                self.pref_menu = Some(PreferenceMenu {
                    selected: Some(i),
                    ..menu
                });
            }
            return;
        };
        if crate::editor::view_settings::parse_jsonc(&self.doc().model.buffer.text()).is_err() {
            self.notice("Fix the JSON errors before updating settings.".into());
            return;
        }
        if self.doc().model.dirty() {
            let answer = rfd::MessageDialog::new()
                .set_title("Settings")
                .set_description("Save your pending settings edits and apply this change?")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show();
            if answer != rfd::MessageDialogResult::Yes || !self.save(menu.doc, false) {
                return;
            }
        }
        let p = &menu.entries[selected];
        let Some(value) = p.replacement(i) else {
            return;
        };
        let text: Vec<_> = value.encode_utf16().collect();
        let end = p.value.start + text.len();
        let m = self.model();
        if let Err(e) = m.apply(
            vec![Edit {
                range: p.value.clone(),
                text,
            }],
            false,
        ) {
            self.notice(e);
            return;
        }
        m.select(p.value.start, end);
        m.record_final_selection();
        self.changed();
        self.save(menu.doc, false);
    }
}
