use super::*;
use rscode::{
    editor::{core::Selection, group::EditorGroup},
    session::{self, EditorPart, EditorView, Profile, SessionStore, Workspace},
};
use std::collections::BTreeMap;

impl App {
    pub(super) fn initialize_session(&mut self, dir: Option<PathBuf>, paths: &[PathBuf]) {
        self.session = SessionStore::new(dir);
        let p = self
            .session
            .as_ref()
            .and_then(|s| s.profile().transpose())
            .transpose();
        match p {
            Ok(Some(profile)) => {
                self.preview_disabled = profile.preview_disabled;
                self.column_mode = profile.column_selection;
                if let Some(v) = profile
                    .side_bar_size
                    .filter(|v| v.is_finite() && *v >= 170.)
                {
                    self.side_width = v;
                    self.loaded_sidebar_size = true;
                }
                if let Some(v) = profile.panel_size.filter(|v| v.is_finite() && *v >= 70.) {
                    self.panel_height = v;
                }
                if let Some((w, h)) = profile
                    .window
                    .filter(|&(w, h)| w.is_finite() && h.is_finite() && w >= 590. && h >= 350.)
                {
                    self.size = (w, h);
                }
                self.start_maximized = profile.maximized;
                self.recent_workspaces = profile
                    .recent_workspaces
                    .into_iter()
                    .filter(|p| p.is_dir())
                    .collect();
                if paths.is_empty() {
                    self.root = profile
                        .last_workspace
                        .filter(|p| p.is_dir())
                        .and_then(|p| p.canonicalize().ok());
                }
            }
            Ok(None) => {}
            Err(e) => self.notice(format!("Cannot read layout profile: {e}")),
        }
        if let Some(p) = paths.iter().rev().find(|p| p.is_dir()) {
            self.root = p.canonicalize().ok();
        }
        self.refresh_files();
        self.reload_settings();
        self.load_workspace_state();
    }
    fn capture_session(&self) -> Workspace {
        let mut editors = BTreeMap::new();
        let active = self.views[self.group].tabs.id;
        let grid_size = self
            .part_bounds
            .get("workbench.parts.editor")
            .map(|r| (r[2] - 2., r[3] - 2.))
            .unwrap_or((self.size.0 - 52., self.size.1 - 67.));
        let grid = self.grid.serialize(
            grid_size.0.max(1.) as f64,
            grid_size.1.max(1.) as f64,
            |group| {
                let view = &self.views[group];
                let mut states = BTreeMap::new();
                for &id in &view.tabs.editors {
                    let Some(doc) = self.docs[id].as_ref() else {
                        continue;
                    };
                    if doc.path.is_none() && !self.include_untitled(doc) {
                        continue;
                    }
                    let path = doc.view_key();
                    let model = &doc.model;
                    let cursors = if group == self.group && view.doc == id {
                        &model.cursors
                    } else {
                        view.selections
                            .get(&id)
                            .map(|(_, c)| c)
                            .unwrap_or(&model.cursors)
                    };
                    let selections = cursors
                        .iter()
                        .map(|c| Selection {
                            anchor: model.buffer.position_at(c.anchor),
                            active: model.buffer.position_at(c.active),
                        })
                        .collect();
                    let (top, top_delta, left) = if view.doc == id {
                        let (top, delta) = view.saved_top();
                        (top, delta, view.left)
                    } else {
                        view.positions.get(&id).copied().unwrap_or_default()
                    };
                    let folding = if !self.view_settings(id).folding.enabled || model.large {
                        Some(Default::default())
                    } else {
                        view.folds
                            .get(&id)
                            .map(|f| f.save_state(model, &self.fold_cache))
                    };
                    states.insert(
                        path,
                        EditorView {
                            top,
                            top_delta,
                            left,
                            selections,
                            word_wrap: self.effective_wrap(id),
                            word_wrap_override: Some(self.wrapped.get(&model.identity).copied()),
                            first_position: view.first_positions.get(&id).map(|p| {
                                session::FirstPosition::from_offset(&model.buffer, p.offset)
                            }),
                            first_position_delta_top: view
                                .first_positions
                                .get(&id)
                                .map_or(0, |p| p.delta_top),
                            folded: vec![],
                            contributions_state: session::EditorContributions { folding },
                        },
                    );
                }
                editors.insert(view.tabs.id, states);
                view.tabs.serialize(|id| {
                    let d = self.docs[id].as_ref()?;
                    if let Some(p) = &d.path {
                        session::serialize_file(p)
                    } else {
                        self.include_untitled(d).then(|| {
                            session::serialize_untitled(
                                d.untitled_number,
                                None,
                                if d.model.buffer.bom {
                                    "utf8bom"
                                } else {
                                    "utf8"
                                },
                            )
                        })
                    }
                })
            },
        );
        let mut mru = vec![active];
        for &g in &self.group_mru {
            if self.views.iter().any(|v| v.tabs.id == g) && !mru.contains(&g) {
                mru.push(g);
            }
        }
        for v in &self.views {
            if !mru.contains(&v.tabs.id) {
                mru.push(v.tabs.id);
            }
        }
        let multiple_documents = self.docs.iter().flatten().take(2).count() == 2;
        let editor_part = self
            .docs
            .iter()
            .flatten()
            .any(|d| {
                d.path.is_some()
                    || self.include_untitled(d)
                        && (d.modified() || multiple_documents || self.views.len() > 1)
            })
            .then_some(EditorPart {
                serialized_grid: grid,
                active_group: active,
                most_recent_active_groups: mru,
            });
        Workspace {
            workspace: self.root.clone(),
            editor_part,
            sidebar_hidden: self.side.is_none(),
            panel_hidden: !self.panel,
            viewlet: if self.side == Some(Side::Search) {
                "workbench.view.search"
            } else {
                "workbench.view.explorer"
            }
            .into(),
            expanded: {
                let mut paths: Vec<_> = self.expanded.iter().cloned().collect();
                paths.sort();
                paths
            },
            explorer_scroll: self.side_scroll,
            editors,
        }
    }
    pub(super) fn persist_session(&mut self) -> Result<(), String> {
        let Some(store) = &self.session else {
            return Ok(());
        };
        if self.recovery.tracker.is_none() {
            return Ok(());
        }
        let old = store.profile().ok().flatten().unwrap_or_default();
        let maximized = self.window.as_ref().is_some_and(|w| w.is_maximized());
        let profile = Profile {
            preview_disabled: self.preview_disabled,
            column_selection: self.column_mode,
            last_workspace: self.root.clone(),
            recent_workspaces: self.recent_workspaces.clone(),
            window: if maximized {
                old.window.or(Some(self.size))
            } else {
                Some(self.size)
            },
            maximized,
            side_bar_size: Some(self.side_width),
            panel_size: Some(self.panel_height),
        };
        store.save(&profile, &self.capture_session())
    }
    pub(super) fn load_workspace_state(&mut self) {
        use crate::backup::Identifier;
        if self.session.is_none() {
            return;
        }
        let records = self.attach_backups();
        if self.recovery.tracker.is_none() {
            return;
        }
        let state = self
            .session
            .as_ref()
            .unwrap()
            .workspace(self.root.as_deref());
        match state {
            Ok(Some(state)) => {
                if let Err(e) = self.restore_workspace(state, &records) {
                    self.notice(format!("Cannot restore workspace layout: {e}"));
                }
            }
            Ok(None) => {}
            Err(e) => self.notice(format!("Cannot read workspace layout: {e}")),
        }
        for record in &records {
            if self.docs.iter().flatten().any(|d| {
                d.modified()
                    && d.resource()
                        .is_some_and(|r| Identifier::text(r).same(&record.id))
            }) {
                continue;
            }
            match Self::restore_backup(record) {
                Ok(d) => {
                    // If no saved grid mentions a backup, recover it as an inactive, pinned tab.
                    let empty = self.docs.iter().flatten().count() == 1
                        && self.doc().path.is_none()
                        && !self.doc().modified();
                    if empty {
                        let i = self.id();
                        self.docs[i] = Some(d);
                    } else if let Some(i) = self.docs.iter().position(|d| {
                        d.as_ref()
                            .and_then(Document::resource)
                            .is_some_and(|r| Identifier::text(r).same(&record.id))
                    }) {
                        self.docs[i] = Some(d);
                    } else {
                        let i = self.docs.len();
                        self.docs.push(Some(d));
                        self.views[self.group]
                            .tabs
                            .apply(crate::editor::group::Operation::Open(
                                i,
                                crate::editor::group::OpenOptions {
                                    pinned: true,
                                    ..Default::default()
                                },
                            ));
                    }
                }
                Err(e) => self.notice(format!(
                    "Could not recover {}: {e}",
                    record.id.resource.uri()
                )),
            }
        }
        self.configure_models();
        self.adopt_restored(&records);
    }
    fn restore_workspace(
        &mut self,
        state: Workspace,
        records: &[crate::backup::Record],
    ) -> Result<(), String> {
        use crate::backup::{Identifier, Resource};
        let mut docs: Vec<Option<Document>> = vec![];
        let mut views = vec![];
        let mut paths = HashMap::new();
        let mut wrapped = HashMap::new();
        let mut notices = vec![];
        let mut ids = HashSet::new();
        if let Some(part) = state.editor_part {
            let grid = grid::Node::deserialize(&part.serialized_grid, |group| {
                if !ids.insert(group.id) {
                    return Err("Duplicate editor group id".into());
                }
                let tabs = EditorGroup::deserialize(group, |input| {
                    let number = session::deserialize_untitled(input);
                    let resource = if let Some(n) = number {
                        Resource::untitled(n)
                    } else {
                        Resource::file(&session::deserialize_file(input)?)?
                    };
                    let identity = Identifier::text(resource.clone());
                    let key = if cfg!(windows) && resource.scheme == "file" {
                        resource.uri().to_lowercase()
                    } else {
                        resource.uri()
                    };
                    if let Some(&id) = paths.get(&key) {
                        return Some(id);
                    }
                    let doc = if let Some(r) = records.iter().find(|r| r.id.same(&identity)) {
                        match Self::restore_backup(r) {
                            Ok(d) => d,
                            Err(e) => {
                                notices.push(format!("Could not recover {}: {e}", resource.uri()));
                                return None;
                            }
                        }
                    } else if let Some(n) = number {
                        let mut d = Document::untitled();
                        d.untitled_number = n;
                        d
                    } else {
                        let path = resource.file_path()?;
                        match Document::open(&path) {
                            Ok(d) => d,
                            Err(e) => {
                                notices.push(format!("{}: {e}", path.display()));
                                return None;
                            }
                        }
                    };
                    let id = docs.len();
                    paths.insert(key, id);
                    docs.push(Some(doc));
                    Some(id)
                });
                let mut tabs = tabs;
                let active = tabs.active().unwrap_or_else(|| {
                    let id = docs.len();
                    let mut d = Document::untitled();
                    d.untitled_number = 0;
                    docs.push(Some(d));
                    tabs.open(id);
                    id
                });
                let mut view = View::new(active);
                view.tabs = tabs;
                if let Some(saved) = state.editors.get(&group.id) {
                    for &id in &view.tabs.editors {
                        let doc = docs[id].as_ref().unwrap();
                        let Some(st) = saved.get(&doc.view_key()).or_else(|| {
                            doc.path.as_ref().and_then(|p| {
                                saved
                                    .iter()
                                    .find(|(f, _)| {
                                        rscode::backup::Resource::file(f)
                                            .zip(rscode::backup::Resource::file(p))
                                            .is_some_and(|(a, b)| {
                                                Identifier::text(a).same(&Identifier::text(b))
                                            })
                                    })
                                    .map(|(_, v)| v)
                            })
                        }) else {
                            continue;
                        };
                        let m = &doc.model;
                        let mut selections: Vec<_> = st
                            .selections
                            .iter()
                            .map(|s| Cursor {
                                anchor: m.buffer.offset_at(s.anchor),
                                active: m.buffer.offset_at(s.active),
                            })
                            .collect();
                        if selections.is_empty() {
                            selections.push(Cursor::default())
                        }
                        if let Some(pos) = st.first_position {
                            view.first_positions.insert(
                                id,
                                vertical::FirstVisible {
                                    offset: pos.offset(&m.buffer),
                                    version: m.version,
                                    delta_top: st.first_position_delta_top,
                                },
                            );
                        }
                        view.selections.insert(id, (m.version, selections));
                        view.positions
                            .insert(id, (st.top, st.top_delta, st.left.min(m.buffer.len())));
                        if let Some(mode) = st
                            .word_wrap_override
                            .unwrap_or_else(|| st.word_wrap.then_some(true))
                        {
                            wrapped.insert(m.identity, mode);
                        }
                        let (folded, imports) = st
                            .contributions_state
                            .folding
                            .as_ref()
                            .map_or((&st.folded, false), |s| {
                                (&s.collapsed_regions, s.folded_imports.unwrap_or(false))
                            });
                        if !folded.is_empty() || imports {
                            view.folds
                                .insert(id, folding::ViewFolds::restore(m, folded, imports));
                        }
                    }
                }
                (view.top, view.top_delta, view.left) =
                    view.positions.get(&active).copied().unwrap_or_default();
                let i = views.len();
                views.push(view);
                Ok(i)
            })?;
            let mut numbers: HashSet<_> = docs
                .iter()
                .flatten()
                .filter(|d| d.path.is_none() && d.untitled_number > 0)
                .map(|d| d.untitled_number)
                .chain(
                    records
                        .iter()
                        .filter_map(|r| r.id.resource.untitled_number()),
                )
                .collect();
            for d in docs
                .iter_mut()
                .flatten()
                .filter(|d| d.path.is_none() && d.untitled_number == 0)
            {
                let n = (1..).find(|n| !numbers.contains(n)).unwrap();
                d.untitled_number = n;
                numbers.insert(n);
            }
            if views.is_empty() {
                return Err("Restored grid contains no editor groups".into());
            }
            self.group = views
                .iter()
                .position(|v| v.tabs.id == part.active_group)
                .unwrap_or(0);
            self.group_mru = part
                .most_recent_active_groups
                .into_iter()
                .filter(|i| ids.contains(i))
                .collect();
            self.fonts = Default::default();
            self.tokens.forget_documents();
            self.docs = docs;
            self.views = views;
            self.wrapped = wrapped;
            self.grid = grid;
            self.restore();
        }
        let preferred_side = if state.viewlet == "workbench.view.search" {
            Side::Search
        } else {
            Side::Explorer
        };
        self.last_side = preferred_side;
        self.side = if state.sidebar_hidden {
            None
        } else {
            Some(preferred_side)
        };
        self.panel = !state.panel_hidden;
        self.expanded = state
            .expanded
            .into_iter()
            .filter(|p| self.root.as_ref().is_some_and(|root| p.starts_with(root)) && p.is_dir())
            .collect();
        self.refresh_files();
        self.side_scroll = state
            .explorer_scroll
            .min(self.files.len().saturating_sub(1));
        for n in notices {
            self.notice(n);
        }
        Ok(())
    }
    pub(super) fn switch_workspace(&mut self, p: PathBuf) {
        let root = match p.canonicalize() {
            Ok(root) => root,
            Err(e) => {
                self.notice(e.to_string());
                return;
            }
        };
        if self.root.as_ref() == Some(&root) {
            return;
        }
        if !self.finish_window(crate::backup::tracker::Shutdown::Load) {
            return;
        }
        self.recovery.tracker.take();
        self.fonts = Default::default();
        self.tokens.forget_documents();
        self.docs = vec![Some(Document::untitled())];
        self.views = vec![View::new(0)];
        self.grid = grid::Node::Leaf(0);
        self.group = 0;
        self.group_mru.clear();
        self.wrapped.clear();
        self.fold_cache = Default::default();
        self.tokens = Default::default();
        self.preview = None;
        self.project_seq += 1;
        self.find_seq += 1;
        self.clear_hits();
        self.pending_search = None;
        self.widget = false;
        self.palette = false;
        self.focus = None;
        self.menu = None;
        self.selection_scope = None;
        self.root = Some(root.clone());
        self.record_recent_workspace(&root);
        self.expanded.clear();
        self.side_scroll = 0;
        self.refresh_files();
        self.sync_fs_watcher();
        self.reload_settings();
        self.load_workspace_state();
    }
}
