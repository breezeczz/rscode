use super::*;
use winit::keyboard::{Key, NamedKey};
impl App {
    pub(super) fn command(&mut self, cmd: Cmd) {
        self.menu = None;
        self.tab_menu = None;
        self.explorer_menu = None;
        self.editor_menu = None;
        self.pref_menu = None;
        self.indent_picker = None;
        let keep_status = self.focus == Some(Field::StatusPicker)
            && matches!(cmd, Cmd::Copy | Cmd::Cut | Cmd::Paste | Cmd::All);
        if !keep_status {
            self.status_picker = None;
            if self.focus == Some(Field::StatusPicker) {
                self.focus = None;
            }
        }
        let keep_quick = self.focus == Some(Field::QuickOpen)
            && matches!(cmd, Cmd::Copy | Cmd::Cut | Cmd::Paste | Cmd::All);
        if !keep_quick {
            self.quick_open = None;
            if self.focus == Some(Field::QuickOpen) {
                self.focus = None;
            }
        }
        if !matches!(cmd, Cmd::Multi(_)) {
            self.multi = None;
        }
        let keep_palette = self.focus == Some(Field::Palette)
            && matches!(cmd, Cmd::Copy | Cmd::Cut | Cmd::Paste | Cmd::All);
        if self.palette && cmd != Cmd::Palette && !keep_palette {
            self.palette = false;
            self.focus = None;
        }
        match cmd {
            Cmd::IndentEdit(action) => self.indent_edit(action),
            Cmd::Line(crate::editor::commands::LineAction::Indent) => {
                self.indent_edit(crate::editor::commands::indentation::Action::Indent)
            }
            Cmd::Line(crate::editor::commands::LineAction::Outdent) => {
                self.indent_edit(crate::editor::commands::indentation::Action::Outdent)
            }
            Cmd::Line(crate::editor::commands::LineAction::InsertBefore) => {
                self.indent_edit(crate::editor::commands::indentation::Action::LineBefore)
            }
            Cmd::Line(crate::editor::commands::LineAction::InsertAfter) => {
                self.indent_edit(crate::editor::commands::indentation::Action::LineAfter)
            }
            Cmd::IndentSize(mode) => self.open_indent_picker(Some(mode)),
            Cmd::StatusPicker(kind) => self.open_status_picker(kind),
            Cmd::Delete(right) => self.delete_character(right),
            Cmd::DetectIndent => {
                let cfg = self.view_settings(self.id()).indentation;
                self.model().detect_indentation(cfg);
                self.reveal();
            }
            Cmd::ValueReplace(next) => self.replace_value(next),
            Cmd::SmartSelect(forward) => self.smart_selection(forward),
            Cmd::FontZoom(delta) => {
                self.font_zoom = if delta == 0 {
                    0
                } else {
                    (self.font_zoom + delta).clamp(-5, 20)
                };
                self.reveal();
            }
            Cmd::OpenSettings(workspace) => self.open_settings(workspace),
            Cmd::Comment(action) => {
                let ext = self.doc().language_ext().to_owned();
                let settings = crate::editor::commands::Settings::for_language(Some(&ext))
                    .model_options(self.doc().model.indentation);
                let config =
                    crate::editor::commands::comment::Comments::language(&settings.language_rules);
                if let Err(e) = crate::editor::commands::comment::run(
                    self.model(),
                    action,
                    &config,
                    settings.indent_size,
                    true,
                    true,
                    false,
                ) {
                    self.notice(e);
                } else {
                    self.changed();
                }
            }
            Cmd::Bracket(action) => {
                let id = self.id();
                let doc = self.docs[id].as_mut().unwrap();
                let ext = doc.language_ext().to_owned();
                let result =
                    if doc.model.buffer.len() > crate::editor::brackets::legacy::MAX_AST_LENGTH {
                        crate::editor::brackets::legacy::run(&mut doc.model, action, |m, p, u| {
                            self.tokens.bracket_allowed(m, &ext, p, u)
                        })
                    } else {
                        self.brackets
                            .run(&mut doc.model, &ext, action, |m, first, index| {
                                self.tokens.scan_brackets(m, &ext, first, index)
                            })
                    };
                match result {
                    Ok(events) => {
                        let edited = !events.is_empty();
                        for event in events {
                            self.track_event(id, &event)
                        }
                        self.reveal();
                        if edited && self.widget {
                            self.find()
                        }
                    }
                    Err(e) => self.notice(e),
                }
            }
            Cmd::Anchor(action) => {
                let v = &mut self.views[self.group];
                let m = &mut self.docs[v.doc].as_mut().unwrap().model;
                v.anchor.run(action, m, v.tabs.id);
                self.focus = None;
                self.reveal();
            }
            Cmd::WordEdit(action) => {
                self.validate_closed_pairs();
                let cfg = self.view_settings(self.id());
                let pairs = self.word_pair_deletion(&cfg.pair_settings);
                let word = &cfg.word_separators;
                if let Err(e) = crate::editor::commands::word::run(
                    self.model(),
                    action,
                    word,
                    None,
                    false,
                    &pairs,
                ) {
                    self.notice(e);
                } else {
                    self.changed();
                }
            }
            Cmd::Line(action) => {
                let language = self.doc().language_ext().to_owned();
                let settings = crate::editor::commands::Settings::for_language(Some(&language))
                    .model_options(self.doc().model.indentation);
                if let Err(e) = crate::editor::commands::execute(self.model(), action, &settings) {
                    self.notice(e);
                } else {
                    self.changed();
                }
            }
            Cmd::ToggleWrap => self.toggle_wrap(),
            Cmd::Folding(f) => self.run_fold(f, None),
            Cmd::New => {
                let d = self.new_untitled();
                self.add(d);
            }
            Cmd::Open => {
                if let Some(p) = rfd::FileDialog::new().pick_file() {
                    if let Err(e) = self.open(&p) {
                        self.notice(e);
                    }
                }
            }
            Cmd::Folder => {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.folder(p);
                }
            }
            Cmd::SaveAll(scope) => self.save_all(scope),
            Cmd::Save | Cmd::SaveAs | Cmd::SaveWithoutFormatting => {
                self.save(self.id(), cmd == Cmd::SaveAs);
            }
            Cmd::Close => self.close_selected(),
            Cmd::Tabs(a) => self.tab_command(a),
            Cmd::Undo => {
                self.model().undo();
                self.changed()
            }
            Cmd::Redo => {
                self.model().redo();
                self.changed()
            }
            Cmd::All => {
                if let Some(f) = self.focus {
                    self.fields.get_mut(&f).unwrap().select_all();
                } else {
                    let n = self.doc().model.buffer.len();
                    self.model().select(0, n);
                }
            }
            Cmd::Copy | Cmd::Cut => self.copy_or_cut(cmd == Cmd::Cut),
            Cmd::Paste => self.paste_clipboard(),
            Cmd::Find | Cmd::Replace => {
                self.widget = true;
                self.replace = cmd == Cmd::Replace;
                self.focus = Some(Field::Query);
                self.seed_query();
                self.find();
            }
            Cmd::ProjectFind | Cmd::ProjectReplace => {
                self.project_seq += 1;
                self.side = Some(Side::Search);
                self.last_side = Side::Search;
                self.replace = cmd == Cmd::ProjectReplace;
                self.widget = false;
                self.focus = Some(Field::Query);
                if !self.doc().model.cursors[0].range().is_empty() {
                    self.seed_query();
                } else {
                    self.fields.get_mut(&Field::Query).unwrap().select_all();
                }
                self.side_scroll = 0;
                if !self.fields[&Field::Query].s.is_empty() {
                    self.project_find();
                }
            }
            Cmd::Next => self.next(false),
            Cmd::Previous => self.next(true),
            Cmd::One | Cmd::AllHits => {
                let replacement = self.fields[&Field::Replacement].s.clone();
                let eol = self.doc().model.buffer.eol;
                let mut edits: Vec<_> = if cmd == Cmd::One {
                    let range = self.doc().model.cursors[0].range();
                    self.hits
                        .iter()
                        .find(|h| h.range == range)
                        .or_else(|| self.hits.iter().find(|h| h.range.start >= range.end))
                        .or(self.hits.first())
                        .into_iter()
                        .map(|h| edit_for(h, &replacement, &self.opts, eol))
                        .collect()
                } else {
                    // The editor's visible decoration limit does not cap Replace All.
                    if self.hits.len() >= 20000 {
                        let b = &self.doc().model.buffer;
                        let Ok(search) = Search::compile(&self.opts) else {
                            return;
                        };
                        search
                            .find(
                                b,
                                self.selection_scope.clone().unwrap_or(0..b.len()),
                                usize::MAX,
                            )
                            .iter()
                            .map(|h| edit_for(h, &replacement, &self.opts, eol))
                            .collect()
                    } else {
                        self.hits
                            .iter()
                            .map(|h| edit_for(h, &replacement, &self.opts, eol))
                            .collect()
                    }
                };
                if !edits.is_empty() {
                    match self.model().apply(std::mem::take(&mut edits), false) {
                        Ok(()) => {
                            self.model().cursors.truncate(1);
                            self.model().record_final_selection();
                            self.changed()
                        }
                        Err(e) => self.notice(e),
                    }
                }
            }
            Cmd::Format => self.format(),
            Cmd::Sidebar => {
                if let Some(current) = self.side {
                    self.last_side = current;
                    self.side = None;
                    if matches!(
                        self.focus,
                        Some(Field::Query | Field::Replacement | Field::Include | Field::Exclude)
                    ) && !self.widget
                    {
                        self.focus = None;
                    }
                } else {
                    self.side = Some(self.last_side);
                    if self.last_side == Side::Search && !self.widget {
                        self.focus = Some(Field::Query);
                    }
                }
            }
            Cmd::Output => self.panel = !self.panel,
            Cmd::Split | Cmd::SplitDown | Cmd::SplitLeft | Cmd::SplitUp => {
                let v = &self.views[self.group];
                let mut new = View::new(v.doc);
                new.top = v.top;
                new.top_delta = v.top_delta;
                new.left = v.left;
                let axis = if matches!(cmd, Cmd::SplitUp | Cmd::SplitDown) {
                    grid::Axis::Vertical
                } else {
                    grid::Axis::Horizontal
                };
                self.grid.split(
                    self.group,
                    self.views.len(),
                    axis,
                    matches!(cmd, Cmd::SplitUp | Cmd::SplitLeft),
                );
                self.remember();
                let previous = self.views[self.group].tabs.id;
                self.group_mru.retain(|&id| id != previous);
                self.group_mru.insert(0, previous);
                self.group = self.views.len();
                self.group_mru.insert(0, new.tabs.id);
                self.views.push(new);
                self.focus = None;
            }
            Cmd::GoLine => {
                self.focus = Some(Field::Line);
                self.fields
                    .get_mut(&Field::Line)
                    .unwrap()
                    .set(String::new());
            }
            Cmd::SelectLine => {
                let b = &self.doc().model.buffer;
                let cur = self.doc().model.cursors[0];
                let p = b.position_at(cur.range().start);
                let q = b.position_at(cur.range().end);
                let a = b.line_start(p.line);
                let z = b.line_start(q.line + 1);
                self.model().select(a, z);
                self.focus = None;
                self.reveal();
            }
            Cmd::Column(a) => self.step_column(a),
            Cmd::ToggleColumn => self.toggle_column_mode(),
            Cmd::Navigate(m, select) => self.navigate(m, select),
            Cmd::Multi(a) => self.multi_command(a),
            Cmd::Palette => {
                self.palette = true;
                self.focus = Some(Field::Palette);
                self.fields
                    .get_mut(&Field::Palette)
                    .unwrap()
                    .set(String::new());
            }
            Cmd::QuickOpen => self.open_quick_open(quick_open::QuickKind::Files),
            Cmd::OpenRecent => self.open_quick_open(quick_open::QuickKind::Recent),
            Cmd::ExplorerNewFile => {
                if let Some(root) = self.root.clone() {
                    self.open_quick_open(quick_open::QuickKind::NewFile(root));
                }
            }
            Cmd::ExplorerNewFolder => {
                if let Some(root) = self.root.clone() {
                    self.open_quick_open(quick_open::QuickKind::NewFolder(root));
                }
            }
            Cmd::ExplorerRefresh => {
                self.refresh_files();
                self.notice("Refreshed Explorer".into());
            }
            Cmd::Explorer => {
                self.side = Some(Side::Explorer);
                self.last_side = Side::Explorer;
                self.focus = None;
                self.side_scroll = 0;
            }
            Cmd::MatchCase | Cmd::Word | Cmd::Regex | Cmd::Preserve => {
                match cmd {
                    Cmd::MatchCase => self.opts.case = !self.opts.case,
                    Cmd::Word => self.opts.word = !self.opts.word,
                    Cmd::Regex => self.opts.regex = !self.opts.regex,
                    _ => self.opts.preserve = !self.opts.preserve,
                }
                if self.widget {
                    self.find()
                } else {
                    self.project_find()
                }
            }
            Cmd::SelectionOnly => {
                self.selection_scope = if self.selection_scope.is_some() {
                    None
                } else {
                    Some(self.doc().model.cursors[0].range())
                };
                self.find();
            }
            Cmd::Run => self.project_find(),
            Cmd::Apply => self.replace_project(None),
            Cmd::Details => self.details = !self.details,
            Cmd::Minimize => {
                if let Some(w) = &self.window {
                    w.set_minimized(true);
                }
            }
            Cmd::Maximize => {
                if let Some(w) = &self.window {
                    w.set_maximized(!w.is_maximized());
                }
            }
            Cmd::Exit => self.close = self.finish_window(crate::backup::tracker::Shutdown::Quit),
        }
    }
    fn seed_query(&mut self) {
        let b = &self.doc().model.buffer;
        let cur = self.doc().model.cursors[0];
        let mut rg = cur.range();
        if rg.is_empty() {
            let word =
                |u: u16| char::from_u32(u as u32).is_some_and(|c| c.is_alphanumeric() || c == '_');
            while rg.start > 0
                && cur.active - rg.start < 1024
                && b.unit(rg.start - 1).is_some_and(word)
            {
                rg.start -= 1;
            }
            while rg.end - cur.active < 1024 && b.unit(rg.end).is_some_and(word) {
                rg.end += 1;
            }
        }
        if !rg.is_empty() && rg.len() < 65536 {
            let s = String::from_utf16_lossy(&b.slice(rg));
            self.fields.get_mut(&Field::Query).unwrap().set(s);
        }
        self.fields.get_mut(&Field::Query).unwrap().select_all();
    }
    pub(super) fn put(&mut self, text: &str, typing: bool) {
        if self.indent_picker.is_some() {
            return;
        }
        if let Some(f) = self.focus {
            self.fields.get_mut(&f).unwrap().put(text);
            if f == Field::StatusPicker {
                self.sync_status_picker_filter();
                return;
            }
            if f == Field::QuickOpen {
                self.sync_quick_open_filter();
                return;
            }
            if self.widget && f == Field::Query {
                self.find();
            }
            if self.side == Some(Side::Search)
                && !self.widget
                && matches!(f, Field::Query | Field::Exclude | Field::Include)
            {
                self.preview = None;
                self.project_seq += 1;
                self.pending_search = Some(Instant::now() + std::time::Duration::from_millis(220));
            }
            return;
        }
        if typing && text.len() == 1 && self.pair_trigger(text.as_bytes()[0]) {
            match self.type_pair_or_indent(text) {
                Ok(true) => {
                    self.changed();
                    return;
                }
                Err(e) => {
                    self.notice(e);
                    return;
                }
                Ok(false) => {}
            }
        }
        if let Err(e) = self.model().insert(text, typing) {
            self.notice(e);
        }
        self.changed();
    }
    fn motion(&mut self, key: NamedKey, shift: bool, ctrl: bool) {
        use navigation::Motion::*;
        let motion = match key {
            NamedKey::ArrowLeft => Left,
            NamedKey::ArrowRight => Right,
            NamedKey::ArrowUp => Up,
            NamedKey::ArrowDown => Down,
            NamedKey::PageUp => PageUp,
            NamedKey::PageDown => PageDown,
            NamedKey::Home => {
                if ctrl {
                    Top
                } else {
                    Home
                }
            }
            NamedKey::End => {
                if ctrl {
                    Bottom
                } else {
                    End
                }
            }
            _ => return,
        };
        self.navigate(motion, shift);
    }
    pub(super) fn keyboard(&mut self, event: winit::event::KeyEvent) {
        if event.state != ElementState::Pressed {
            return;
        }

        if self.indent_picker_key(&event)
            || self.status_picker_key(&event)
            || self.quick_open_key(&event)
        {
            return;
        }
        let ctrl = self.mods.control_key();
        let shift = self.mods.shift_key();
        let alt = self.mods.alt_key();
        let ch = match &event.logical_key {
            Key::Character(s) => s.to_lowercase(),
            _ => String::new(),
        };
        if self.tab_binding(ctrl, shift, alt, &event) {
            return;
        }
        if alt && !ctrl && !shift && ch == "z" {
            self.command(Cmd::ToggleWrap);
            return;
        }
        if ctrl && ch == "d" && !alt && !shift {
            let moving = self
                .fold_chord
                .take()
                .is_some_and(|t| t.elapsed().as_secs() < 5);
            self.command(Cmd::Multi(if moving {
                crate::editor::commands::multicursor::Action::MoveNext
            } else {
                crate::editor::commands::multicursor::Action::AddNext
            }));
            return;
        }
        if ctrl && shift && ch == "l" && self.fold_chord.is_none() {
            self.command(Cmd::Multi(
                crate::editor::commands::multicursor::Action::SelectHighlights,
            ));
            return;
        }
        if self.focus.is_none() {
            use crate::editor::commands::multicursor::Action;
            use winit::keyboard::{KeyCode, PhysicalKey};
            if !ctrl
                && alt
                && shift
                && matches!(
                    event.physical_key,
                    PhysicalKey::Code(KeyCode::ArrowLeft | KeyCode::ArrowRight)
                )
            {
                self.command(Cmd::SmartSelect(
                    event.physical_key == PhysicalKey::Code(KeyCode::ArrowRight),
                ));
                return;
            }
            if ctrl
                && shift
                && !alt
                && matches!(
                    event.physical_key,
                    PhysicalKey::Code(KeyCode::Comma | KeyCode::Period)
                )
            {
                self.command(Cmd::ValueReplace(
                    event.physical_key == PhysicalKey::Code(KeyCode::Period),
                ));
                return;
            }
            let bracket = match (event.physical_key, ctrl, alt, shift) {
                (PhysicalKey::Code(KeyCode::Backslash), true, false, true) => {
                    Some(crate::editor::brackets::Action::Jump)
                }
                (PhysicalKey::Code(KeyCode::Backspace), true, true, false) => {
                    Some(crate::editor::brackets::Action::Remove)
                }
                _ => None,
            };
            if let Some(a) = bracket {
                self.command(Cmd::Bracket(a));
                return;
            }
            let multi = match (event.physical_key, ctrl, alt, shift) {
                (PhysicalKey::Code(KeyCode::ArrowUp), true, true, false) => Some(Action::Above),
                (PhysicalKey::Code(KeyCode::ArrowDown), true, true, false) => Some(Action::Below),
                (PhysicalKey::Code(KeyCode::KeyI), false, true, true) => {
                    Some(Action::EndOfSelectedLines)
                }
                (PhysicalKey::Code(KeyCode::F2), true, false, false) => Some(Action::ChangeAll),
                _ => None,
            };
            if let Some(a) = multi {
                self.command(Cmd::Multi(a));
                return;
            }
        }
        if self.focus.is_none() {
            use crate::editor::commands::word::{Boundary, WordAction};
            use crate::editor::commands::LineAction::*;
            use winit::keyboard::{KeyCode, PhysicalKey};
            if ctrl && !alt {
                let action = match event.physical_key {
                    PhysicalKey::Code(KeyCode::ArrowLeft) => Some(WordAction::Move {
                        right: false,
                        kind: Boundary::Fast,
                        select: shift,
                    }),
                    PhysicalKey::Code(KeyCode::ArrowRight) => Some(WordAction::Move {
                        right: true,
                        kind: Boundary::End,
                        select: shift,
                    }),
                    PhysicalKey::Code(KeyCode::Backspace) if !shift => Some(WordAction::Delete {
                        right: false,
                        kind: Boundary::Start,
                        whitespace: true,
                    }),
                    PhysicalKey::Code(KeyCode::Delete) if !shift => Some(WordAction::Delete {
                        right: true,
                        kind: Boundary::End,
                        whitespace: true,
                    }),
                    _ => None,
                };
                if let Some(a) = action {
                    self.command(Cmd::WordEdit(a));
                    return;
                }
            }
            let cmd = match (event.physical_key, ctrl, alt, shift) {
                (PhysicalKey::Code(KeyCode::ArrowUp), false, true, false) => Some(MoveUp),
                (PhysicalKey::Code(KeyCode::ArrowDown), false, true, false) => Some(MoveDown),
                (PhysicalKey::Code(KeyCode::ArrowUp), false, true, true) => Some(CopyUp),
                (PhysicalKey::Code(KeyCode::ArrowDown), false, true, true) => Some(CopyDown),
                (PhysicalKey::Code(KeyCode::KeyK), true, false, true) => Some(Delete),
                (PhysicalKey::Code(KeyCode::Enter), true, false, true) => Some(InsertBefore),
                (PhysicalKey::Code(KeyCode::Enter), true, false, false) => Some(InsertAfter),
                (PhysicalKey::Code(KeyCode::BracketRight), true, false, false)
                    if self.fold_chord.is_none() =>
                {
                    Some(Indent)
                }
                (PhysicalKey::Code(KeyCode::BracketLeft), true, false, false)
                    if self.fold_chord.is_none() =>
                {
                    Some(Outdent)
                }
                (PhysicalKey::Code(KeyCode::KeyX), true, false, false)
                    if self
                        .fold_chord
                        .take()
                        .is_some_and(|t| t.elapsed().as_secs() < 5) =>
                {
                    Some(Trim)
                }
                _ => None,
            };
            if let Some(a) = cmd {
                self.command(Cmd::Line(a));
                return;
            }
        }
        if self.focus.is_none() {
            use crate::editor::commands::comment::Action;
            use winit::keyboard::{KeyCode, PhysicalKey};
            let cmd = match (event.physical_key, ctrl, alt, shift) {
                (PhysicalKey::Code(KeyCode::Slash), true, false, false)
                    if self.fold_chord.is_none() =>
                {
                    Some(Action::Toggle)
                }
                (PhysicalKey::Code(KeyCode::KeyA), false, true, true) => Some(Action::Block),
                (PhysicalKey::Code(KeyCode::KeyC), true, false, false)
                    if self
                        .fold_chord
                        .take()
                        .is_some_and(|t| t.elapsed().as_secs() < 5) =>
                {
                    Some(Action::Add)
                }
                (PhysicalKey::Code(KeyCode::KeyU), true, false, false)
                    if self
                        .fold_chord
                        .take()
                        .is_some_and(|t| t.elapsed().as_secs() < 5) =>
                {
                    Some(Action::Remove)
                }
                _ => None,
            };
            if let Some(a) = cmd {
                self.command(Cmd::Comment(a));
                return;
            }
        }
        if ctrl
            && !alt
            && !shift
            && matches!(ch.as_str(), "b" | "k")
            && self.fold_chord.is_some_and(|t| t.elapsed().as_secs() < 5)
        {
            self.fold_chord = None;
            self.command(Cmd::Anchor(if ch == "b" {
                crate::editor::commands::anchor::Action::Set
            } else {
                crate::editor::commands::anchor::Action::Select
            }));
            return;
        }
        if self.focus.is_none() && shift && ((ctrl && alt) || (self.column_mode && !ctrl && !alt)) {
            use crate::editor::column_selection::Action;
            use winit::keyboard::{KeyCode, PhysicalKey};
            let step = match event.physical_key {
                PhysicalKey::Code(KeyCode::ArrowLeft) => Some(Action::Left),
                PhysicalKey::Code(KeyCode::ArrowRight) => Some(Action::Right),
                PhysicalKey::Code(KeyCode::ArrowUp) => Some(Action::Up),
                PhysicalKey::Code(KeyCode::ArrowDown) => Some(Action::Down),
                PhysicalKey::Code(KeyCode::PageUp) => Some(Action::PageUp),
                PhysicalKey::Code(KeyCode::PageDown) => Some(Action::PageDown),
                _ => None,
            };
            if let Some(a) = step {
                self.command(Cmd::Column(a));
                return;
            }
        }
        if self.fold_binding(ctrl, shift, alt, &ch, &event) {
            return;
        }
        if ctrl && !alt {
            let cmd = match (shift, ch.as_str()) {
                (true, "f") => Some(Cmd::ProjectFind),
                (true, "h") => Some(Cmd::ProjectReplace),
                (true, "p") => Some(Cmd::Palette),
                (false, "p") => Some(Cmd::QuickOpen),
                (false, "r") => Some(Cmd::OpenRecent),
                (_, "g") => Some(Cmd::GoLine),
                (_, "l") => Some(Cmd::SelectLine),
                (true, "s") => Some(Cmd::SaveAs),
                (true, "z") => Some(Cmd::Redo),
                (_, "n") => Some(Cmd::New),
                (_, "o") => Some(Cmd::Open),
                (_, "s") => Some(Cmd::Save),
                (_, "w") => Some(Cmd::Close),
                (_, "z") => Some(Cmd::Undo),
                (_, "y") => Some(Cmd::Redo),
                (_, "c") => Some(Cmd::Copy),
                (_, "x") => Some(Cmd::Cut),
                (_, "v") => Some(Cmd::Paste),
                (_, "a") => Some(Cmd::All),
                (_, "f") => Some(Cmd::Find),
                (_, "h") => Some(Cmd::Replace),
                (_, "b") => Some(Cmd::Sidebar),
                (_, "j") => Some(Cmd::Output),
                (_, "\\") => Some(Cmd::Split),
                _ => None,
            };
            if let Some(cmd) = cmd {
                self.command(cmd);
                return;
            }
        }
        if alt
            && shift
            && !ctrl
            && (ch == "f"
                || matches!(
                    event.physical_key,
                    winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::KeyF)
                ))
        {
            self.command(Cmd::Format);
            return;
        }
        if let Key::Named(key) = event.logical_key {
            match key {
                NamedKey::Escape => {
                    if !self.widget && !self.palette && self.focus.is_none() {
                        self.cancel_view_anchor(self.group);
                    }
                    self.palette = false;
                    self.widget = false;
                    self.menu = None;
                    self.tab_menu = None;
                    self.explorer_menu = None;
                    self.editor_menu = None;
                    self.pref_menu = None;
                    self.focus = None;
                    self.selection_scope = None;
                    self.clear_hits();
                    self.find_seq += 1;
                    return;
                }
                NamedKey::F3 => {
                    self.next(shift);
                    return;
                }
                NamedKey::Tab if ctrl => {
                    let live = self.views[self.group].tabs.editors.clone();
                    let k = live.iter().position(|&i| i == self.id()).unwrap();
                    self.activate(live[(k + 1) % live.len()]);
                    return;
                }
                _ => {}
            }
            if let Some(f) = self.focus {
                let input = self.fields.get_mut(&f).unwrap();
                match key {
                    NamedKey::Enter if ctrl && matches!(f, Field::Query | Field::Replacement) => {
                        self.put("\n", false)
                    }
                    NamedKey::Enter if f == Field::Line => {
                        let mut parts = input.s.trim().trim_start_matches(':').split([':', ',']);
                        let line = parts.next().and_then(|v| v.trim().parse::<usize>().ok());
                        let column = parts
                            .next()
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(1);
                        if let Some(line) = line {
                            let at = self
                                .doc()
                                .model
                                .buffer
                                .offset_at(crate::editor::core::Position::new(line, column));
                            self.model().select(at, at);
                            self.focus = None;
                            self.reveal();
                        }
                    }
                    NamedKey::Enter if f == Field::Palette => {
                        let q = input.s.to_lowercase();
                        let matched =
                            palette_commands(&q, self.view_settings(self.id()).folding.enabled)
                                .next();
                        if let Some(&(cmd, _, _)) = matched {
                            self.command(cmd);
                        }
                    }
                    NamedKey::Enter => {
                        if !self.widget {
                            self.project_find()
                        } else if f == Field::Replacement {
                            self.command(Cmd::One)
                        } else {
                            self.next(shift)
                        }
                    }
                    NamedKey::Tab => {
                        self.focus = Some(if f == Field::Query && self.replace {
                            Field::Replacement
                        } else {
                            Field::Query
                        });
                    }
                    NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::Home | NamedKey::End => {
                        input.at = match key {
                            NamedKey::Home => 0,
                            NamedKey::End => input.s.len(),
                            _ => input.step(key == NamedKey::ArrowRight),
                        };
                        if !shift {
                            input.anchor = input.at;
                        }
                    }
                    NamedKey::Backspace | NamedKey::Delete => {
                        if input.range().is_empty() {
                            input.anchor = input.step(key == NamedKey::Delete);
                        }
                        self.put("", false);
                    }
                    NamedKey::Space => self.put(" ", false),
                    _ => {}
                }
                return;
            }
            match key {
                NamedKey::ArrowLeft
                | NamedKey::ArrowRight
                | NamedKey::ArrowUp
                | NamedKey::ArrowDown
                | NamedKey::PageUp
                | NamedKey::PageDown
                | NamedKey::Home
                | NamedKey::End => self.motion(key, shift, ctrl),
                NamedKey::Backspace | NamedKey::Delete => {
                    self.command(Cmd::Delete(key == NamedKey::Delete))
                }
                NamedKey::Enter => {
                    self.indent_edit(crate::editor::commands::indentation::Action::Enter(false))
                }
                NamedKey::Tab => self.indent_edit(if shift {
                    crate::editor::commands::indentation::Action::Outdent
                } else {
                    crate::editor::commands::indentation::Action::Tab
                }),
                NamedKey::Space => self.put(" ", true),
                _ => {}
            }
            return;
        }
        if !ctrl && !alt {
            if let Some(text) = event.text {
                if !text.chars().any(char::is_control) {
                    self.put(&text, true);
                }
            }
        }
    }
    fn offset_at_mouse(&self) -> Option<(usize, usize)> {
        let (x, y) = self.mouse;
        let row = self.lines.iter().find(|l| l.r.hit(x, y));
        if let Some(l) = row {
            let local = l.layout.index((x - l.x).max(0.)).min(l.len);
            let v = &self.views[l.group];
            let doc = self.docs[v.doc].as_ref()?;
            let m = &doc.model;
            if self.settings.for_doc(doc).sticky_tab_stops {
                use crate::editor::navigation::{atomic_position, TabDirection};
                let lines = &v.projection.lines;
                let segment = lines.segment(l.row);
                let at = segment.indent + l.text.from + local - segment.start;
                let end = (l.text.from + local + m.indentation.tab_size).min(segment.end);
                let mut text = vec![32; segment.indent];
                if let Some(p) = lines.wrap.data(segment.line) {
                    text.extend(p.render_slice(&m.buffer, segment.line, segment.start..end));
                } else {
                    text.extend(m.buffer.slice(
                        l.text.base + segment.start
                            ..l.text.base + end.min(m.buffer.line_end(segment.line) - l.text.base),
                    ));
                }
                if let Some(col) =
                    atomic_position(&text, at, m.indentation.tab_size, TabDirection::Nearest)
                {
                    return Some((
                        l.group,
                        m.buffer.offset_at(lines.input(l.row, col, &m.buffer)),
                    ));
                }
            }
            return Some((l.group, l.text.model_offset(local)));
        }
        let g = self.panes.iter().position(|r| r.hit(x, y))?;
        let v = &self.views[g];
        let m = &self.docs[v.doc].as_ref()?.model;
        let layout = v.vertical.lines();
        let offset = v.scroll_y() + (y - self.panes[g].y).floor() as i64;
        if offset < layout.padding_top {
            return Some((g, 0));
        }
        if let Some(zone) = layout.space_at(offset) {
            if v.vertical.suppresses_mouse(zone.id) {
                return None;
            }
            let before = zone.after_line_number;
            let position = if before == 0
                || (before < layout.count() && offset >= zone.vertical_offset + zone.height / 2)
            {
                v.projection
                    .lines
                    .input((before + 1) as usize, 0, &m.buffer)
            } else {
                v.projection
                    .lines
                    .input(before as usize, usize::MAX, &m.buffer)
            };
            return Some((g, m.buffer.offset_at(position)));
        }
        Some((g, m.buffer.len()))
    }
    pub(super) fn down(&mut self) {
        let (x, y) = self.mouse;
        self.tab_menu = None;
        let double = self.last_click.is_some_and(|(t, px, py)| {
            t.elapsed().as_millis() < 420 && (px - x).abs() < 4. && (py - y).abs() < 4.
        });
        self.last_click = Some((Instant::now(), x, y));
        if let Some(a) = self
            .zones
            .iter()
            .rev()
            .find(|(r, _)| r.hit(x, y))
            .map(|(_, a)| a.clone())
        {
            if !matches!(a, Action::IndentChoice(_)) {
                self.indent_picker = None;
            }
            if !matches!(
                a,
                Action::StatusChoice(_) | Action::Field(Field::StatusPicker)
            ) {
                self.status_picker = None;
                if self.focus == Some(Field::StatusPicker) {
                    self.focus = None;
                }
            }
            if !matches!(
                a,
                Action::QuickOpenChoice(_) | Action::Field(Field::QuickOpen)
            ) {
                self.quick_open = None;
                if self.focus == Some(Field::QuickOpen) {
                    self.focus = None;
                }
            }
            if !matches!(a, Action::ExplorerCmd(_)) {
                self.explorer_menu = None;
            }
            self.editor_menu = None;
            if !matches!(a, Action::PreferenceChoice(_)) {
                self.pref_menu = None;
            }
            match a {
                Action::IndentOptions => self.open_indent_picker(None),
                Action::IndentChoice(i) => self.accept_indent_choice(i),
                Action::StatusChoice(i) => self.accept_status_choice(i),
                Action::QuickOpenChoice(i) => self.accept_quick_open(Some(i)),
                Action::ExplorerCmd(cmd) => self.run_explorer_cmd(cmd),
                Action::MarginRow(g, row) => self.margin_down(g, row),
                Action::PreferenceChoice(i) => self.choose_preference(i),
                Action::FoldGutter(g, line) | Action::FoldPlaceholder(g, line) => {
                    self.arm_fold(g, line, matches!(a, Action::FoldGutter(..)), false);
                }
                Action::Scrollbar(g) => {
                    let pane = self.panes[g];
                    let v = &mut self.views[g];
                    let s = v.scrollbar(pane.h);
                    let offset = (y - pane.y) as f64;
                    if offset < s.position as f64 || offset > (s.position + s.size) as f64 {
                        v.scroll_to_y(s.from_offset(offset), pane.h);
                    }
                    self.drag = Some(Action::ScrollDrag(g, x, y, v.scrollbar(pane.h)));
                }
                Action::ScrollDrag(..) => {}
                Action::HScrollbar(g) => {
                    let pane = self.panes[g];
                    let v = &mut self.views[g];
                    let gutter = v.margin.geometry.content_left;
                    let half = v.metrics.half.max(1.) as f64;
                    let text_w = (pane.w
                        - gutter
                        - 14.
                        - minimap::width(pane.w - gutter, v.metrics.half) as f32)
                        .max(1.);
                    let s = v.h_scrollbar(text_w);
                    let offset = (x - (pane.x + gutter)) as f64;
                    if offset < s.position as f64 || offset > (s.position + s.size) as f64 {
                        let max_l = v.max_left(text_w);
                        v.left = ((s.from_offset(offset).max(0) as f64 / half).round() as usize)
                            .min(max_l);
                    }
                    self.drag = Some(Action::HScrollDrag(g, x, y, v.h_scrollbar(text_w)));
                }
                Action::HScrollDrag(..) => {}
                Action::Minimap(g, first, top) => {
                    let height = self.panes[g].h;
                    let v = &mut self.views[g];
                    let row = (first as i64 + ((y - top) / 2.).floor().max(0.) as i64)
                        .min(v.vertical.lines().count());
                    v.scroll_to_y(
                        v.vertical.lines().top(row, false) - (height / 2.) as i64,
                        height,
                    );
                    self.drag = Some(Action::Minimap(g, first, top));
                }
                Action::Title => {
                    if double {
                        self.command(Cmd::Maximize)
                    } else if let Some(w) = &self.window {
                        let _ = w.drag_window();
                    }
                }
                Action::Menu(i) => {
                    self.menu = if self.menu == Some(i) { None } else { Some(i) };
                    self.palette = false;
                }
                Action::Field(f) => {
                    self.focus = Some(f);
                    self.fields.get_mut(&f).unwrap().select_all();
                }
                Action::Cmd(cmd) => {
                    if cmd == Cmd::Find && self.widget && self.menu.is_none() && !self.palette {
                        self.widget = false;
                        self.focus = None;
                        self.clear_hits();
                        self.find_seq += 1;
                    } else {
                        self.command(cmd);
                    }
                }
                Action::File(p) => {
                    if p.is_dir() {
                        if !self.expanded.remove(&p) {
                            self.expanded.insert(p);
                        }
                        self.refresh_files();
                    } else if let Err(e) = self.open_with(&p, double) {
                        self.notice(e);
                    }
                }
                Action::Result(fi, hi) => {
                    if let Some((path, range)) = self
                        .preview
                        .as_ref()
                        .and_then(|p| p.files.get(fi))
                        .and_then(|f| Some((f.path.clone(), f.hits.get(hi)?.range.clone())))
                    {
                        if self.open_with(&path, double).is_ok() {
                            self.model().select(range.start, range.end);
                            self.reveal();
                        }
                    }
                }
                Action::ApplyResult(fi, hi) => self.replace_project(Some((fi, hi))),
                Action::Tab(g, id) => {
                    self.tab_click(g, id, double);
                    self.arm_tab_drag(g);
                }
                Action::TabEmpty(g) => {
                    self.focus_group(g);
                    self.focus = None;
                    if double {
                        self.last_click = None;
                        self.command(Cmd::New);
                    }
                }
                Action::TabContext(g, id, cmd) => {
                    self.focus_group(g);
                    self.tab_command_for(cmd, Some(id));
                }
                Action::UnstickTab(g, id) => {
                    self.views[g]
                        .tabs
                        .apply(crate::editor::group::Operation::Unstick(id));
                }
                Action::CloseTab(g, id) => {
                    self.focus_group(g);
                    self.close_doc(id);
                }
                Action::SideSash | Action::PanelSash | Action::GroupSash(_) => self.drag = Some(a),
            }
            return;
        }
        self.menu = None;
        self.tab_menu = None;
        self.explorer_menu = None;
        self.editor_menu = None;
        self.pref_menu = None;
        self.indent_picker = None;
        self.status_picker = None;
        if self.focus == Some(Field::StatusPicker) {
            self.focus = None;
        }
        self.quick_open = None;
        if self.focus == Some(Field::QuickOpen) {
            self.focus = None;
        }
        self.palette = false;
        self.focus = None;
        if let Some((g, at)) = self.offset_at_mouse() {
            self.focus_group(g);
            let anchor = if self.mods.shift_key() {
                self.doc().model.cursors[0].anchor
            } else {
                at
            };
            if self.mods.shift_key() && (self.mods.alt_key() || self.column_mode) {
                self.column_pointer(true);
                return;
            }
            self.views[self.group].rectangle = None;
            if self.mods.alt_key() {
                self.model().cursors.push(Cursor::at(at));
                self.model().stop_group();
            } else {
                self.model().select(anchor, at);
                self.selecting = true;
            }
            if double {
                self.seed_query();
                let word = self.fields[&Field::Query].s.clone();
                let b = &self.doc().model.buffer;
                let p = b.position_at(at);
                let from = b.line_start(p.line);
                let to = b.line_end(p.line);
                if to - from < 65535 && !word.is_empty() {
                    let s = String::from_utf16_lossy(&b.slice(from..to));
                    for (off, token) in s.unicode_word_indices() {
                        let a = from + s[..off].encode_utf16().count();
                        let z = a + token.encode_utf16().count();
                        if at >= a && at < z {
                            self.model().select(a, z);
                            break;
                        }
                    }
                }
            }
        }
    }
    pub(super) fn pointer(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        if self.drag_margin_row() {
            return;
        }
        if self.move_tab_pointer(x, y) {
            return;
        }
        if self.column_drag || self.column_mode && self.selecting {
            self.column_pointer(true);
            return;
        }
        match self.drag {
            Some(Action::ScrollDrag(g, sx, sy, s)) => {
                let target = if (x - sx).abs() > 140. {
                    s.original()
                } else {
                    s.from_delta((y - sy) as f64)
                };
                self.views[g].scroll_to_y(target, self.panes[g].h);
            }
            Some(Action::Minimap(g, first, top)) => {
                let height = self.panes[g].h;
                let v = &mut self.views[g];
                let row = (first as i64 + ((y - top) / 2.).floor().max(0.) as i64)
                    .clamp(1, v.vertical.lines().count().max(1));
                v.scroll_to_y(
                    v.vertical.lines().top(row, false) - (height / 2.) as i64,
                    height,
                );
            }
            Some(Action::HScrollDrag(g, sx, sy, s)) => {
                let target = if (y - sy).abs() > 140. {
                    s.original()
                } else {
                    s.from_delta((x - sx) as f64)
                };
                let pane = self.panes[g];
                let v = &mut self.views[g];
                let gutter = v.margin.geometry.content_left;
                let half = v.metrics.half.max(1.) as f64;
                let text_w = (pane.w
                    - gutter
                    - 14.
                    - minimap::width(pane.w - gutter, v.metrics.half) as f32)
                    .max(1.);
                let max_l = v.max_left(text_w);
                v.left = ((target.max(0) as f64 / half).round() as usize).min(max_l);
            }
            Some(Action::SideSash) => {
                if x - 48. < 85. {
                    if let Some(current) = self.side.take() {
                        self.last_side = current;
                    }
                    self.drag = None;
                } else {
                    self.side_width = (x - 48.).clamp(170., (self.size.0 - 268.).max(170.));
                }
            }
            Some(Action::PanelSash) => {
                self.panel_height =
                    (self.size.1 - 22. - y).clamp(70., (self.size.1 - 110.).max(70.))
            }
            Some(Action::GroupSash(ref sash)) => self.grid.resize(sash, x, y),
            _ if self.selecting => {
                if self.update_drag_selection() {
                    self.drag_scroll_due =
                        Some(Instant::now() + std::time::Duration::from_millis(30));
                } else {
                    self.drag_scroll_due = None;
                }
            }
            _ => {}
        }
    }
    fn update_drag_selection(&mut self) -> bool {
        let g = self.group;
        let Some(&pane) = self.panes.get(g) else {
            return false;
        };
        let (x, y) = self.mouse;
        let gutter = self.views[g].margin.geometry.content_left;
        let half = self.views[g].metrics.half.max(1.);
        let minimap_w = minimap::width(pane.w - gutter, half) as f32;
        let text_left = pane.x + gutter;
        let text_right = (pane.x + pane.w - 14. - minimap_w).max(text_left + 10.);
        let text_w = (text_right - text_left).max(1.);
        let mut outside = false;

        if x < text_left {
            if self.views[g].left > 0 {
                let step = (((text_left - x) / half).ceil() as usize).clamp(1, 16);
                self.views[g].left = self.views[g].left.saturating_sub(step);
                outside = self.views[g].left > 0;
            }
        } else if x > text_right {
            let max_l = self.views[g].max_left(text_w);
            if self.views[g].left < max_l {
                let step = (((x - text_right) / half).ceil() as usize).clamp(1, 16);
                self.views[g].left = (self.views[g].left + step).min(max_l);
                outside = self.views[g].left < max_l;
            }
        }

        if y < pane.y {
            let dy = ((pane.y - y) * 0.5).clamp(4., 60.) as i64;
            let before = self.views[g].scroll_y();
            self.views[g].scroll_to_y(before - dy, pane.h);
            if self.views[g].scroll_y() < before {
                outside = true;
            }
        } else if y > pane.y + pane.h {
            let dy = ((y - (pane.y + pane.h)) * 0.5).clamp(4., 60.) as i64;
            let before = self.views[g].scroll_y();
            self.views[g].scroll_to_y(before + dy, pane.h);
            if self.views[g].scroll_y() > before {
                outside = true;
            }
        }

        let target = if x >= text_left && x <= text_right && y >= pane.y && y <= pane.y + pane.h {
            self.offset_at_mouse()
                .filter(|(og, _)| *og == g)
                .map(|(_, at)| at)
        } else {
            let mut group_lines = self.lines.iter().filter(|l| l.group == g);
            let first = group_lines.next();
            let chosen = if let Some(first_row) = first {
                if y < first_row.r.y {
                    Some(first_row)
                } else {
                    let mut picked = first_row;
                    for l in self.lines.iter().filter(|l| l.group == g) {
                        picked = l;
                        if y >= l.r.y && y < l.r.y + l.r.h {
                            break;
                        }
                    }
                    Some(picked)
                }
            } else {
                None
            };
            chosen.and_then(|l| {
                let v = &self.views[g];
                let doc = self.docs[v.doc].as_ref()?;
                let buf = &doc.model.buffer;
                let lines = &v.projection.lines;
                if x < text_left {
                    let pos = lines.input(l.row, v.left, buf);
                    Some(buf.offset_at(pos))
                } else if x > text_right {
                    let vis_cols = (text_w / half).floor() as usize;
                    let pos = lines.input(l.row, v.left.saturating_add(vis_cols), buf);
                    Some(buf.offset_at(pos))
                } else {
                    let local = l.layout.index((x - l.x).max(0.)).min(l.len);
                    Some(l.text.model_offset(local))
                }
            })
        };
        if let Some(at) = target {
            self.model().cursors[0].active = at;
        }
        outside
    }
    pub(super) fn poll_drag_scroll(&mut self, now: Instant) -> Option<Instant> {
        if !self.selecting {
            self.drag_scroll_due = None;
            return None;
        }
        let due = self.drag_scroll_due?;
        if due > now {
            return Some(due);
        }
        if self.update_drag_selection() {
            self.redraw();
            let next = now + std::time::Duration::from_millis(30);
            self.drag_scroll_due = Some(next);
            Some(next)
        } else {
            self.redraw();
            self.drag_scroll_due = None;
            None
        }
    }
    pub(super) fn scroll(&mut self, dx: f32, dy: f32) {
        if self.scroll_status_picker(dy) || self.scroll_quick_open(dy) {
            return;
        }
        if let Some(g) = self.panes.iter().position(|r| {
            self.mouse.0 >= r.x
                && self.mouse.0 < r.x + r.w
                && self.mouse.1 >= r.y - 54.
                && self.mouse.1 < r.y - 22.
        }) {
            if self.mods.shift_key() && dy != 0. {
                self.focus_group(g);
                self.tab_command(if dy > 0. {
                    tabs::TabCommand::Previous
                } else {
                    tabs::TabCommand::Next
                });
            } else {
                let delta = if dx.abs() > dy.abs() { dx } else { dy };
                self.views[g].tab_strip.scroll_by(-50. * delta);
            }
            return;
        }
        if let Some(g) = self
            .panes
            .iter()
            .position(|b| b.hit(self.mouse.0, self.mouse.1))
        {
            let b = &self.docs[self.views[g].doc].as_ref().unwrap().model.buffer;
            let v = &mut self.views[g];
            if self.mods.shift_key() || dx.abs() > dy.abs() {
                let pane = self.panes[g];
                let gutter = v.margin.geometry.content_left;
                let text_w = (pane.w
                    - gutter
                    - 14.
                    - minimap::width(pane.w - gutter, v.metrics.half) as f32)
                    .max(1.);
                let limit = v.max_left(text_w).max(b.len().min(v.left));
                v.left = v
                    .left
                    .saturating_add_signed((-if dx != 0. { dx } else { dy } * 5.) as isize)
                    .min(limit);
            } else {
                let delta =
                    (-f64::from(dy) * 3. * v.vertical.lines().heights.base() as f64).round() as i64;
                v.scroll_to_y(v.scroll_y() + delta, self.panes[g].h);
            }
        } else if self.side.is_some() {
            let max = if self.side == Some(Side::Explorer) {
                self.files.len()
            } else {
                self.preview
                    .as_ref()
                    .map_or(0, |p| p.files.iter().map(|f| 1 + f.hits.len()).sum())
            };
            self.side_scroll = self
                .side_scroll
                .saturating_add_signed((-dy * 3.) as isize)
                .min(max.saturating_sub(1));
        }
    }
}
