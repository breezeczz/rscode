use super::*;
use std::path::{Component, Path, PathBuf};
use winit::keyboard::{Key, NamedKey};

const VISIBLE_ROWS: usize = 14;
const MAX_INDEX_FILES: usize = 20_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum QuickKind {
    Files,
    Recent,
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
}

pub(super) struct QuickOpen {
    pub kind: QuickKind,
    pub selected: usize,
    pub scroll: usize,
    pub bounds: Rect,
}

#[derive(Clone)]
pub(super) struct QuickItem {
    pub label: String,
    pub detail: String,
    pub target: QuickTarget,
}

#[derive(Clone)]
pub(super) enum QuickTarget {
    OpenDoc(usize),
    File(PathBuf),
    Workspace(PathBuf),
    GoLine(usize, usize),
}

fn clean_display_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned()
}

pub(super) fn fuzzy_score(query: &str, label: &str, full: &str) -> Option<u32> {
    if query.is_empty() {
        return Some(0);
    }
    let q = query.to_lowercase();
    let l = label.to_lowercase();
    let f = full.to_lowercase();
    if l == q {
        return Some(10_000);
    }
    if l.starts_with(&q) {
        return Some(9_000u32.saturating_sub(l.len() as u32));
    }
    if let Some(pos) = l.find(&q) {
        return Some(8_000u32.saturating_sub(pos as u32 * 8 + l.len() as u32));
    }
    if let Some(pos) = f.find(&q) {
        return Some(6_500u32.saturating_sub((pos as u32).min(500) * 4 + f.len() as u32));
    }
    // Subsequence match on full path with boundary & consecutive run bonuses
    let q_chars: Vec<char> = q.chars().collect();
    let f_chars: Vec<char> = f.chars().collect();
    let mut qi = 0usize;
    let mut score = 2_000i32;
    let mut prev_match: Option<usize> = None;
    let basename_start = f_chars
        .iter()
        .rposition(|&c| c == '/' || c == '\\')
        .map_or(0, |p| p + 1);
    for (fi, &ch) in f_chars.iter().enumerate() {
        if qi < q_chars.len() && ch == q_chars[qi] {
            if fi >= basename_start {
                score += 40;
            }
            if prev_match == Some(fi.saturating_sub(1)) {
                score += 35;
            } else if fi == 0 || matches!(f_chars[fi - 1], '/' | '\\' | '_' | '-' | '.' | ' ') {
                score += 30;
            } else if let Some(prev) = prev_match {
                score -= ((fi - prev) as i32).min(20);
            }
            prev_match = Some(fi);
            qi += 1;
        }
    }
    if qi == q_chars.len() {
        Some(score.max(1) as u32)
    } else {
        None
    }
}

fn split_line_suffix(query: &str) -> (&str, Option<(usize, usize)>) {
    let trimmed = query.trim();
    if let Some(rest) = trimmed.strip_prefix(':') {
        let mut parts = rest.split([':', ',']);
        let line = parts.next().and_then(|s| s.trim().parse::<usize>().ok());
        let col = parts
            .next()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(1);
        return ("", line.map(|l| (l.max(1), col.max(1))));
    }
    if let Some((head, tail)) = trimmed.rsplit_once(':') {
        if !head.is_empty()
            && !tail.is_empty()
            && tail.chars().all(|c| c.is_ascii_digit() || c == ',')
        {
            if let Some((head2, line_str)) = head.rsplit_once(':') {
                if !head2.is_empty()
                    && !line_str.is_empty()
                    && line_str.chars().all(|c| c.is_ascii_digit())
                    && tail.chars().all(|c| c.is_ascii_digit())
                {
                    if let (Ok(line), Ok(col)) = (line_str.parse::<usize>(), tail.parse::<usize>())
                    {
                        return (head2.trim(), Some((line.max(1), col.max(1))));
                    }
                }
            }
            let mut parts = tail.split(',');
            if let Some(line) = parts.next().and_then(|s| s.parse::<usize>().ok()) {
                let col = parts
                    .next()
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1);
                return (head.trim(), Some((line.max(1), col.max(1))));
            }
        }
    }
    (trimmed, None)
}

fn is_ignored_dir(name: &std::ffi::OsStr) -> bool {
    matches!(
        name.to_str(),
        Some(".git" | "target" | "node_modules" | "__pycache__" | ".idea" | ".vs")
    )
}

pub(super) fn collect_workspace_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if files.len() >= MAX_INDEX_FILES {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut subdirs = Vec::new();
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if ft.is_dir() {
                if !is_ignored_dir(&entry.file_name()) {
                    subdirs.push(path);
                }
            } else if ft.is_file() {
                files.push(path);
                if files.len() >= MAX_INDEX_FILES {
                    break;
                }
            }
        }
        subdirs.sort();
        for d in subdirs.into_iter().rev() {
            stack.push(d);
        }
    }
    files.sort();
    files
}

fn validate_relative_name(input: &str) -> Result<PathBuf, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Name cannot be empty".into());
    }
    let rel = PathBuf::from(trimmed);
    for comp in rel.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return Err("Use a relative path without '..' or drive prefixes".into()),
        }
    }
    Ok(rel)
}

impl App {
    pub(super) fn invalidate_workspace_index(&mut self) {
        self.workspace_index = None;
    }

    pub(super) fn record_recent_workspace(&mut self, dir: &Path) {
        let canonical = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        self.recent_workspaces.retain(|p| p != &canonical);
        self.recent_workspaces.insert(0, canonical);
        self.recent_workspaces.truncate(20);
    }

    fn ensure_workspace_index(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if self
            .workspace_index
            .as_ref()
            .is_some_and(|(r, _)| r == &root)
        {
            return;
        }
        let files = collect_workspace_files(&root);
        self.workspace_index = Some((root, files));
    }

    pub(super) fn open_quick_open(&mut self, kind: QuickKind) {
        let initial = match &kind {
            QuickKind::Rename(target) => target
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            _ => String::new(),
        };
        if kind == QuickKind::Files {
            self.ensure_workspace_index();
        }
        let f = self.fields.get_mut(&Field::QuickOpen).unwrap();
        f.set(initial);
        if matches!(kind, QuickKind::Rename(_)) {
            f.select_all();
        }
        self.quick_open = Some(QuickOpen {
            kind,
            selected: 0,
            scroll: 0,
            bounds: Rect::default(),
        });
        self.focus = Some(Field::QuickOpen);
        self.status_picker = None;
        self.indent_picker = None;
        self.palette = false;
        self.menu = None;
        self.tab_menu = None;
        self.explorer_menu = None;
        self.editor_menu = None;
        self.pref_menu = None;
    }

    pub(super) fn quick_open_items(&self) -> Vec<QuickItem> {
        let Some(q) = &self.quick_open else {
            return vec![];
        };
        let raw_query = self.fields[&Field::QuickOpen].s.as_str();
        match &q.kind {
            QuickKind::Files => {
                let (file_query, line_pos) = split_line_suffix(raw_query);
                if raw_query.trim().starts_with(':') {
                    if let Some((line, col)) = line_pos {
                        return vec![QuickItem {
                            label: format!("Go to Line {line}, Column {col}"),
                            detail: self.name(self.id()),
                            target: QuickTarget::GoLine(line, col),
                        }];
                    }
                    return vec![];
                }
                let root = self.root.as_deref();
                let mut seen: HashSet<PathBuf> = HashSet::new();
                let mut scored: Vec<(u32, usize, QuickItem)> = Vec::new();
                let mut order = 0usize;

                // 1. Open editors first (MRU order of active group, then other open docs)
                let mut open_ids: Vec<usize> = self.views[self.group].tabs.mru.clone();
                for i in 0..self.docs.len() {
                    if self.docs[i].is_some() && !open_ids.contains(&i) {
                        open_ids.push(i);
                    }
                }
                for id in open_ids {
                    let Some(doc) = self.docs[id].as_ref() else {
                        continue;
                    };
                    let label = self.name(id);
                    let detail = doc
                        .path
                        .as_deref()
                        .map(|p| {
                            if let Some(p) = doc.path.clone() {
                                seen.insert(p);
                            }
                            let rel = root.and_then(|r| p.strip_prefix(r).ok()).unwrap_or(p);
                            rel.parent()
                                .map(|d| d.to_string_lossy().into_owned())
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "Open Editor".into())
                        })
                        .unwrap_or_else(|| "Open Editor".into());
                    let full = doc
                        .path
                        .as_deref()
                        .and_then(|p| root.and_then(|r| p.strip_prefix(r).ok()))
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|| label.clone());
                    if let Some(score) = fuzzy_score(file_query, &label, &full) {
                        // Give open editors a gentle tie-breaker bonus
                        let bonus = if file_query.is_empty() { 100 } else { 50 };
                        scored.push((
                            score + bonus,
                            order,
                            QuickItem {
                                label,
                                detail,
                                target: QuickTarget::OpenDoc(id),
                            },
                        ));
                        order += 1;
                    }
                }

                // 2. Workspace files
                if let Some((idx_root, files)) = &self.workspace_index {
                    for p in files {
                        if seen.contains(p) {
                            continue;
                        }
                        let label = p
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let rel = p.strip_prefix(idx_root).unwrap_or(p);
                        let rel_str = rel.to_string_lossy().into_owned();
                        let detail = rel
                            .parent()
                            .map(|d| d.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        if let Some(score) = fuzzy_score(file_query, &label, &rel_str) {
                            scored.push((
                                score,
                                order,
                                QuickItem {
                                    label,
                                    detail,
                                    target: QuickTarget::File(p.clone()),
                                },
                            ));
                            order += 1;
                        }
                    }
                }

                if !file_query.is_empty() {
                    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
                }
                scored.truncate(200);
                scored.into_iter().map(|(_, _, item)| item).collect()
            }
            QuickKind::Recent => {
                let query = raw_query.trim();
                let mut scored: Vec<(u32, usize, QuickItem)> = Vec::new();
                for (order, p) in self.recent_workspaces.iter().enumerate() {
                    if !p.is_dir() {
                        continue;
                    }
                    let label = p
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| clean_display_path(p));
                    let detail = clean_display_path(p);
                    if let Some(score) = fuzzy_score(query, &label, &detail) {
                        scored.push((
                            score,
                            order,
                            QuickItem {
                                label,
                                detail,
                                target: QuickTarget::Workspace(p.clone()),
                            },
                        ));
                    }
                }
                if !query.is_empty() {
                    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
                }
                scored.into_iter().map(|(_, _, item)| item).collect()
            }
            QuickKind::NewFile(_) | QuickKind::NewFolder(_) | QuickKind::Rename(_) => vec![],
        }
    }

    pub(super) fn sync_quick_open_filter(&mut self) {
        let Some(q) = &self.quick_open else {
            return;
        };
        if q.kind == QuickKind::Files {
            let text = self.fields[&Field::QuickOpen].s.clone();
            if let Some(rest) = text.strip_prefix('>') {
                self.quick_open = None;
                self.palette = true;
                self.focus = Some(Field::Palette);
                self.fields
                    .get_mut(&Field::Palette)
                    .unwrap()
                    .set(rest.to_owned());
                return;
            }
        }
        if let Some(q) = self.quick_open.as_mut() {
            q.selected = 0;
            q.scroll = 0;
        }
    }

    pub(super) fn scroll_quick_open(&mut self, dy: f32) -> bool {
        let Some(q) = &self.quick_open else {
            return false;
        };
        if !q.bounds.hit(self.mouse.0, self.mouse.1) {
            return false;
        }
        if q.kind == QuickKind::Files {
            self.ensure_workspace_index();
        }
        let count = self.quick_open_items().len();
        let max_scroll = count.saturating_sub(VISIBLE_ROWS);
        let delta = if dy > 0. { -3isize } else { 3isize };
        if let Some(q) = self.quick_open.as_mut() {
            q.scroll = q.scroll.saturating_add_signed(delta).min(max_scroll);
        }
        true
    }

    pub(super) fn accept_quick_open(&mut self, index: Option<usize>) {
        let Some(q) = self.quick_open.take() else {
            return;
        };
        if self.focus == Some(Field::QuickOpen) {
            self.focus = None;
        }
        let input = self.fields[&Field::QuickOpen].s.clone();
        match q.kind {
            QuickKind::Files | QuickKind::Recent => {
                if q.kind == QuickKind::Files {
                    self.ensure_workspace_index();
                }
                let (_, line_pos) = split_line_suffix(&input);
                // Re-attach temporarily to compute items cleanly
                self.quick_open = Some(q);
                let items = self.quick_open_items();
                let picked_idx =
                    index.unwrap_or_else(|| self.quick_open.as_ref().unwrap().selected);
                self.quick_open = None;
                let Some(item) = items.get(picked_idx) else {
                    return;
                };
                match &item.target {
                    QuickTarget::GoLine(line, col) => {
                        let at = self
                            .doc()
                            .model
                            .buffer
                            .offset_at(crate::editor::core::Position::new(*line, *col));
                        self.model().select(at, at);
                        self.reveal();
                    }
                    QuickTarget::OpenDoc(id) => {
                        let id = *id;
                        self.route_open(id, true);
                        if let Some((line, col)) = line_pos {
                            let at = self
                                .doc()
                                .model
                                .buffer
                                .offset_at(crate::editor::core::Position::new(line, col));
                            self.model().select(at, at);
                        }
                        self.reveal();
                    }
                    QuickTarget::File(path) => match self.open_with(path, true) {
                        Ok(()) => {
                            if let Some((line, col)) = line_pos {
                                let at = self
                                    .doc()
                                    .model
                                    .buffer
                                    .offset_at(crate::editor::core::Position::new(line, col));
                                self.model().select(at, at);
                                self.reveal();
                            }
                        }
                        Err(e) => self.notice(e),
                    },
                    QuickTarget::Workspace(dir) => {
                        self.folder(dir.clone());
                    }
                }
            }
            QuickKind::NewFile(dir) => match validate_relative_name(&input) {
                Ok(rel) => {
                    let target = dir.join(rel);
                    if let Some(parent) = target.parent() {
                        if let Err(e) = std::fs::create_dir_all(parent) {
                            self.notice(format!("Create folder failed: {e}"));
                            return;
                        }
                    }
                    if !target.exists() {
                        if let Err(e) = std::fs::write(&target, b"") {
                            self.notice(format!("Create file failed: {e}"));
                            return;
                        }
                    }
                    self.expand_ancestors(&target);
                    self.refresh_files();
                    if let Err(e) = self.open_with(&target, true) {
                        self.notice(e);
                    }
                }
                Err(e) => self.notice(e),
            },
            QuickKind::NewFolder(dir) => match validate_relative_name(&input) {
                Ok(rel) => {
                    let target = dir.join(rel);
                    if let Err(e) = std::fs::create_dir_all(&target) {
                        self.notice(format!("Create folder failed: {e}"));
                        return;
                    }
                    self.expand_ancestors(&target);
                    if let Ok(canon) = target.canonicalize() {
                        self.expanded.insert(canon);
                    }
                    self.refresh_files();
                }
                Err(e) => self.notice(e),
            },
            QuickKind::Rename(old_path) => match validate_relative_name(&input) {
                Ok(rel) => {
                    let Some(parent) = old_path.parent() else {
                        return;
                    };
                    let new_path = parent.join(rel);
                    if new_path == old_path {
                        return;
                    }
                    if new_path.exists() {
                        self.notice("Target already exists".into());
                        return;
                    }
                    if let Some(np) = new_path.parent() {
                        let _ = std::fs::create_dir_all(np);
                    }
                    if let Err(e) = std::fs::rename(&old_path, &new_path) {
                        self.notice(format!("Rename failed: {e}"));
                        return;
                    }
                    let new_canon = new_path.canonicalize().unwrap_or(new_path);
                    self.update_renamed_paths(&old_path, &new_canon);
                    self.refresh_files();
                }
                Err(e) => self.notice(e),
            },
        }
    }

    pub(super) fn quick_open_key(&mut self, event: &winit::event::KeyEvent) -> bool {
        let Some(q) = &self.quick_open else {
            return false;
        };
        let is_list = matches!(q.kind, QuickKind::Files | QuickKind::Recent);
        let is_files = q.kind == QuickKind::Files;
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                self.quick_open = None;
                if self.focus == Some(Field::QuickOpen) {
                    self.focus = None;
                }
                true
            }
            Key::Named(NamedKey::Enter) => {
                self.accept_quick_open(None);
                true
            }
            Key::Named(
                key @ (NamedKey::ArrowDown
                | NamedKey::ArrowUp
                | NamedKey::PageDown
                | NamedKey::PageUp),
            ) if is_list => {
                if is_files {
                    self.ensure_workspace_index();
                }
                let count = self.quick_open_items().len();
                if count > 0 {
                    if let Some(q) = self.quick_open.as_mut() {
                        q.selected = match key {
                            NamedKey::ArrowDown => (q.selected + 1) % count,
                            NamedKey::ArrowUp => (q.selected + count - 1) % count,
                            NamedKey::PageDown => (q.selected + VISIBLE_ROWS).min(count - 1),
                            _ => q.selected.saturating_sub(VISIBLE_ROWS),
                        };
                        if q.selected < q.scroll {
                            q.scroll = q.selected;
                        } else if q.selected >= q.scroll + VISIBLE_ROWS {
                            q.scroll = q.selected + 1 - VISIBLE_ROWS;
                        }
                        q.scroll = q.scroll.min(count.saturating_sub(VISIBLE_ROWS));
                    }
                }
                true
            }
            _ => {
                self.focus = Some(Field::QuickOpen);
                false
            }
        }
    }

    pub(super) fn draw_quick_open(&mut self, r: &Renderer, width: f32) {
        let Some(kind) = self.quick_open.as_ref().map(|q| q.kind.clone()) else {
            return;
        };
        let is_list = matches!(kind, QuickKind::Files | QuickKind::Recent);
        if kind == QuickKind::Files {
            self.ensure_workspace_index();
        }
        let items = if is_list {
            self.quick_open_items()
        } else {
            vec![]
        };
        let placeholder = match &kind {
            QuickKind::Files => "Search files by name (prefix '>' for commands, ':' for line)",
            QuickKind::Recent => "Select a recent workspace to open",
            QuickKind::NewFile(_) => "Enter new file name (e.g. src/app.rs)",
            QuickKind::NewFolder(_) => "Enter new folder name",
            QuickKind::Rename(_) => "Enter new name",
        };
        let w = 560f32.min(width - 40.);
        let x = (width - w) / 2.;
        let visible = if is_list {
            items.len().clamp(1, VISIBLE_ROWS)
        } else {
            1
        };
        let total_h = 41. + 25. * visible as f32;
        let bounds = Rect::new(x, 4., w, total_h);
        let (selected, scroll) = {
            let q = self.quick_open.as_mut().unwrap();
            let max_scroll = items.len().saturating_sub(VISIBLE_ROWS);
            q.scroll = q.scroll.min(max_scroll);
            if is_list && !items.is_empty() && q.selected >= items.len() {
                q.selected = 0;
            }
            q.bounds = bounds;
            (q.selected, q.scroll)
        };
        r.fill(
            Rect::new(bounds.x - 1., bounds.y - 1., bounds.w + 2., bounds.h + 2.),
            0x454545,
        );
        r.fill(bounds, 0x262626);
        self.zones.push((bounds, Action::Field(Field::QuickOpen)));
        self.field(
            r,
            Rect::new(x + 6., 9., w - 12., 27.),
            Field::QuickOpen,
            placeholder,
        );
        if !is_list {
            let hint = match &kind {
                QuickKind::NewFile(dir) => {
                    format!("New file in {} (Enter to create)", clean_display_path(dir))
                }
                QuickKind::NewFolder(dir) => format!(
                    "New folder in {} (Enter to create)",
                    clean_display_path(dir)
                ),
                QuickKind::Rename(target) => format!(
                    "Rename {} (Enter to confirm, Esc to cancel)",
                    target.file_name().unwrap_or_default().to_string_lossy()
                ),
                _ => String::new(),
            };
            r.label(
                Rect::new(x + 12., 43., w - 24., 20.),
                &hint,
                0x9a9a9a,
                false,
            );
            return;
        }
        if items.is_empty() {
            r.label(
                Rect::new(x + 12., 43., w - 24., 20.),
                "No matching results",
                0x8c8c8c,
                false,
            );
            return;
        }
        let scrollable = items.len() > VISIBLE_ROWS;
        let btn_w = w - 10. - if scrollable { 8. } else { 0. };
        let mut y = 39.;
        for (offset, item) in items.iter().skip(scroll).take(VISIBLE_ROWS).enumerate() {
            let idx = scroll + offset;
            self.button(
                r,
                Rect::new(x + 5., y, btn_w, 24.),
                &item.label,
                Action::QuickOpenChoice(idx),
                idx == selected,
            );
            if !item.detail.is_empty() {
                let dw = r.measure_ui(&item.detail).min(btn_w * 0.55);
                r.label(
                    Rect::new(x + 5. + btn_w - dw - 8., y + 3., dw + 4., 18.),
                    &item.detail,
                    0x9a9a9a,
                    false,
                );
            }
            y += 25.;
        }
        if scrollable {
            let track_y = 39.;
            let track_h = VISIBLE_ROWS as f32 * 25. - 1.;
            let thumb_h = (track_h * VISIBLE_ROWS as f32 / items.len() as f32).max(20.);
            let max_scroll = (items.len() - VISIBLE_ROWS) as f32;
            let thumb_y = track_y + (track_h - thumb_h) * (scroll as f32 / max_scroll);
            r.fill(Rect::new(x + w - 8., track_y, 5., track_h), 0x1e1e1e);
            r.fill(Rect::new(x + w - 8., thumb_y, 5., thumb_h), 0x555555);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fuzzy_score, split_line_suffix};

    #[test]
    fn quick_open_parses_line_and_col_suffix() {
        assert_eq!(
            split_line_suffix("src/main.rs:42"),
            ("src/main.rs", Some((42, 1)))
        );
        assert_eq!(
            split_line_suffix("src/main.rs:42:7"),
            ("src/main.rs", Some((42, 7)))
        );
        assert_eq!(split_line_suffix(":15:3"), ("", Some((15, 3))));
        assert_eq!(split_line_suffix("src/main.rs"), ("src/main.rs", None));
        assert_eq!(
            split_line_suffix("C:\\foo\\bar.rs"),
            ("C:\\foo\\bar.rs", None)
        );
    }

    #[test]
    fn quick_open_fuzzy_scoring_prefers_exact_and_filename_matches() {
        let exact = fuzzy_score("main.rs", "main.rs", "src/main.rs").unwrap();
        let subseq = fuzzy_score("mrs", "main.rs", "src/main.rs").unwrap();
        let path_only = fuzzy_score("src", "main.rs", "src/main.rs").unwrap();
        assert!(exact > subseq);
        assert!(exact > path_only);
        assert!(fuzzy_score("zzz", "main.rs", "src/main.rs").is_none());
    }
}
