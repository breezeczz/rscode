use super::*;
use std::{
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AutoSave {
    Off,
    AfterDelay,
    OnFocusChange,
    OnWindowChange,
}

impl AutoSave {
    pub(super) fn parse(s: Option<&str>) -> Self {
        match s {
            Some("afterDelay") => Self::AfterDelay,
            Some("onFocusChange") => Self::OnFocusChange,
            Some("onWindowChange") => Self::OnWindowChange,
            _ => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExplorerCmd {
    NewFile,
    NewFolder,
    Rename,
    Delete,
    CopyPath,
    CopyRelativePath,
    RevealInExplorer,
    Refresh,
}

pub(super) struct ExplorerMenu {
    pub target: Option<(PathBuf, bool)>,
    pub pos: (f32, f32),
}

pub(super) struct FsWatcher {
    pub root: PathBuf,
    stop: Arc<AtomicBool>,
}

impl Drop for FsWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn clean_win_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned()
}

fn spawn_watcher(root: PathBuf, seq: u64, proxy: EventLoopProxy<Job>) -> FsWatcher {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = stop.clone();
    let watch_root = root.clone();
    std::thread::spawn(move || {
        use windows_sys::Win32::{
            Foundation::INVALID_HANDLE_VALUE,
            Storage::FileSystem::{
                FindCloseChangeNotification, FindFirstChangeNotificationW,
                FindNextChangeNotification, FILE_NOTIFY_CHANGE_DIR_NAME,
                FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
            },
            System::Threading::WaitForSingleObject,
        };
        let wide: Vec<u16> = watch_root
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let handle = unsafe { FindFirstChangeNotificationW(wide.as_ptr(), 1, filter) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return;
        }
        while !stop_bg.load(Ordering::Acquire) {
            let status = unsafe { WaitForSingleObject(handle, 400) };
            if stop_bg.load(Ordering::Acquire) {
                break;
            }
            if status == 0 {
                // Coalesce rapid filesystem bursts before notifying the UI thread.
                std::thread::sleep(Duration::from_millis(220));
                if stop_bg.load(Ordering::Acquire) {
                    break;
                }
                if unsafe { FindNextChangeNotification(handle) } == 0 {
                    break;
                }
                if proxy.send_event(Job::FsChanged(seq)).is_err() {
                    break;
                }
            }
        }
        unsafe {
            FindCloseChangeNotification(handle);
        }
    });
    FsWatcher { root, stop }
}

impl App {
    pub(super) fn sync_fs_watcher(&mut self) {
        let Some(root) = self.root.clone() else {
            self.fs_watcher = None;
            return;
        };
        if self.fs_watcher.as_ref().is_some_and(|w| w.root == root) {
            return;
        }
        self.fs_watch_seq += 1;
        let seq = self.fs_watch_seq;
        self.fs_watcher = Some(spawn_watcher(root, seq, self.proxy.clone()));
    }

    pub(super) fn handle_fs_changed(&mut self, seq: u64) {
        if seq != self.fs_watch_seq {
            return;
        }
        self.refresh_files();
        // Reload unmodified named documents whose on-disk contents changed externally.
        let mut reloaded = 0usize;
        for id in 0..self.docs.len() {
            let Some(doc) = self.docs[id].as_ref() else {
                continue;
            };
            let Some(path) = doc.path.clone() else {
                continue;
            };
            if doc.modified() || !path.is_file() {
                continue;
            }
            let Ok(disk) = std::fs::read(&path) else {
                continue;
            };
            let enc = rscode::encoding::detect(&disk).unwrap_or(doc.encoding);
            let Ok(decoded) = rscode::encoding::decode(enc, &disk) else {
                continue;
            };
            let bom = enc.has_utf8_bom();
            let disk_norm = decoded.replace("\r\n", "\n").replace('\r', "\n");
            let cur_text = doc.model.buffer.text();
            let cur_norm = cur_text.replace("\r\n", "\n").replace('\r', "\n");
            if disk_norm == cur_norm && bom == doc.model.buffer.bom {
                continue;
            }
            let old_identity = doc.model.identity;
            let old_cursor = doc.model.cursors[0];
            if let Ok(mut fresh) = Document::open(&path) {
                let len = fresh.model.buffer.len();
                fresh.model.cursors = vec![Cursor {
                    anchor: old_cursor.anchor.min(len),
                    active: old_cursor.active.min(len),
                }];
                let cfg = self.settings.for_doc(&fresh).indentation;
                fresh.model.configure_indentation(cfg);
                self.docs[id] = Some(fresh);
                self.tokens.forget(old_identity);
                self.fonts.forget(old_identity);
                self.forget_folds(id, old_identity);
                self.wrapped.remove(&old_identity);
                reloaded += 1;
            }
        }
        if reloaded > 0 {
            self.brackets = Default::default();
            self.notice(if reloaded == 1 {
                "Reloaded externally modified file".into()
            } else {
                format!("Reloaded {reloaded} externally modified files")
            });
        }
    }

    pub(super) fn schedule_auto_save(&mut self) {
        if self.auto_save == AutoSave::AfterDelay {
            self.auto_save_due = Some(Instant::now() + Duration::from_millis(self.auto_save_delay));
        }
    }

    pub(super) fn poll_auto_save(&mut self, now: Instant) -> Option<Instant> {
        if self.auto_save != AutoSave::AfterDelay {
            self.auto_save_due = None;
            return None;
        }
        let due = self.auto_save_due?;
        if due > now {
            return Some(due);
        }
        self.auto_save_due = None;
        self.save_modified_named_docs();
        None
    }

    pub(super) fn save_modified_named_docs(&mut self) {
        let ids: Vec<usize> = (0..self.docs.len())
            .filter(|&i| {
                self.docs[i]
                    .as_ref()
                    .is_some_and(|d| d.path.is_some() && d.modified())
            })
            .collect();
        for id in ids {
            let _ = self.save(id, false);
        }
    }

    pub(super) fn auto_save_doc_on_focus_change(&mut self, old_id: usize) {
        if self.auto_save != AutoSave::OnFocusChange {
            return;
        }
        if self
            .docs
            .get(old_id)
            .and_then(Option::as_ref)
            .is_some_and(|d| d.path.is_some() && d.modified())
        {
            let _ = self.save(old_id, false);
        }
    }

    pub(super) fn expand_ancestors(&mut self, path: &Path) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let mut cur = path.parent();
        while let Some(dir) = cur {
            if let Ok(canon) = dir.canonicalize() {
                if canon == root || !canon.starts_with(&root) {
                    break;
                }
                self.expanded.insert(canon);
            }
            cur = dir.parent();
        }
    }

    pub(super) fn update_renamed_paths(&mut self, old_path: &Path, new_path: &Path) {
        let old_canon = old_path
            .canonicalize()
            .unwrap_or_else(|_| old_path.to_path_buf());
        for doc in self.docs.iter_mut().flatten() {
            let Some(p) = doc.path.clone() else {
                continue;
            };
            if p == old_path || p == old_canon {
                doc.path = Some(new_path.to_path_buf());
                let id = doc.model.identity;
                self.tokens.forget(id);
                self.fonts.forget(id);
            } else if let Ok(rel) = p
                .strip_prefix(&old_canon)
                .or_else(|_| p.strip_prefix(old_path))
            {
                doc.path = Some(new_path.join(rel));
            }
        }
        let updated_expanded: HashSet<PathBuf> = self
            .expanded
            .iter()
            .map(|p| {
                if p == old_path || p == &old_canon {
                    new_path.to_path_buf()
                } else if let Ok(rel) = p
                    .strip_prefix(&old_canon)
                    .or_else(|_| p.strip_prefix(old_path))
                {
                    new_path.join(rel)
                } else {
                    p.clone()
                }
            })
            .collect();
        self.expanded = updated_expanded;
    }

    pub(super) fn open_explorer_menu(&mut self) -> bool {
        if self.side != Some(Side::Explorer) || self.root.is_none() {
            return false;
        }
        let (x, y) = self.mouse;
        let side_w = self.side_width.min((self.size.0 - 270.).max(130.));
        let status = self.size.1 - 28.;
        if x < 48. || x > 48. + side_w || y < 35. || y >= status {
            return false;
        }
        let target =
            self.zones
                .iter()
                .rev()
                .find(|(r, _)| r.hit(x, y))
                .and_then(|(_, a)| match a {
                    Action::File(p) => Some((p.clone(), p.is_dir())),
                    _ => None,
                });
        self.explorer_menu = Some(ExplorerMenu {
            target,
            pos: (x, y),
        });
        self.editor_menu = None;
        self.tab_menu = None;
        self.menu = None;
        self.pref_menu = None;
        self.status_picker = None;
        self.quick_open = None;
        self.palette = false;
        true
    }

    pub(super) fn run_explorer_cmd(&mut self, cmd: ExplorerCmd) {
        let menu = self.explorer_menu.take();
        let Some(root) = self.root.clone() else {
            return;
        };
        let target = menu.and_then(|m| m.target);
        let target_dir = match &target {
            Some((p, true)) => p.clone(),
            Some((p, false)) => p.parent().map_or_else(|| root.clone(), Path::to_path_buf),
            None => root.clone(),
        };
        match cmd {
            ExplorerCmd::NewFile => {
                self.open_quick_open(quick_open::QuickKind::NewFile(target_dir))
            }
            ExplorerCmd::NewFolder => {
                self.open_quick_open(quick_open::QuickKind::NewFolder(target_dir))
            }
            ExplorerCmd::Rename => {
                if let Some((p, _)) = target {
                    self.open_quick_open(quick_open::QuickKind::Rename(p));
                }
            }
            ExplorerCmd::Delete => {
                let Some((p, is_dir)) = target else {
                    return;
                };
                let name = p
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| clean_win_path(&p));
                let desc = if is_dir {
                    format!("Delete folder '{name}' and all of its contents?")
                } else {
                    format!("Delete file '{name}'?")
                };
                if rfd::MessageDialog::new()
                    .set_title("Delete")
                    .set_description(&desc)
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    != rfd::MessageDialogResult::Yes
                {
                    return;
                }
                let res = if is_dir {
                    std::fs::remove_dir_all(&p)
                } else {
                    std::fs::remove_file(&p)
                };
                if let Err(e) = res {
                    self.notice(format!("Delete failed: {e}"));
                    return;
                }
                // Detach or close open documents pointing to the deleted path.
                let canon = p.canonicalize().unwrap_or_else(|_| p.clone());
                let open_matches: Vec<usize> = (0..self.docs.len())
                    .filter(|&i| {
                        self.docs[i]
                            .as_ref()
                            .and_then(|d| d.path.as_deref())
                            .is_some_and(|dp| {
                                dp == p
                                    || dp == canon
                                    || dp.starts_with(&p)
                                    || dp.starts_with(&canon)
                            })
                    })
                    .collect();
                for id in open_matches {
                    if self.docs[id].as_ref().is_some_and(|d| !d.modified()) {
                        self.close_doc(id);
                    }
                }
                self.expanded.retain(|ep| ep != &p && !ep.starts_with(&p));
                self.refresh_files();
                self.notice(format!("Deleted {name}"));
            }
            ExplorerCmd::CopyPath => {
                let p = target.map_or(root, |(p, _)| p);
                let _ = clipboard_win::set_clipboard_string(&clean_win_path(&p));
                self.notice("Copied path to clipboard".into());
            }
            ExplorerCmd::CopyRelativePath => {
                let p = target.map_or_else(|| root.clone(), |(p, _)| p);
                let rel = p
                    .strip_prefix(&root)
                    .map(|r| r.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| clean_win_path(&p));
                let _ = clipboard_win::set_clipboard_string(&rel);
                self.notice("Copied relative path to clipboard".into());
            }
            ExplorerCmd::RevealInExplorer => {
                let p = target.map_or(root, |(p, _)| p);
                let cleaned = clean_win_path(&p);
                let _ = std::process::Command::new("explorer.exe")
                    .arg(format!("/select,{cleaned}"))
                    .spawn();
            }
            ExplorerCmd::Refresh => {
                self.refresh_files();
                self.notice("Refreshed Explorer".into());
            }
        }
    }

    pub(super) fn draw_explorer_menu(&mut self, r: &Renderer, w: f32, h: f32) {
        let Some(menu) = &self.explorer_menu else {
            return;
        };
        let has_target = menu.target.is_some();
        let (mx, my) = menu.pos;
        let mut items: Vec<(ExplorerCmd, &str)> = vec![
            (ExplorerCmd::NewFile, "New File…"),
            (ExplorerCmd::NewFolder, "New Folder…"),
        ];
        if has_target {
            items.push((ExplorerCmd::Rename, "Rename…"));
            items.push((ExplorerCmd::Delete, "Delete"));
            items.push((ExplorerCmd::CopyPath, "Copy Path"));
            items.push((ExplorerCmd::CopyRelativePath, "Copy Relative Path"));
            items.push((ExplorerCmd::RevealInExplorer, "Reveal in File Explorer"));
        } else {
            items.push((ExplorerCmd::RevealInExplorer, "Reveal in File Explorer"));
        }
        items.push((ExplorerCmd::Refresh, "Refresh Explorer"));
        let menu_w = 210.;
        let menu_h = items.len() as f32 * 26. + 8.;
        let x = mx.clamp(0., (w - menu_w).max(0.));
        let y = my.clamp(0., (h - menu_h).max(0.));
        r.fill(
            Rect::new(x - 1., y - 1., menu_w + 2., menu_h + 2.),
            0x454545,
        );
        r.fill(Rect::new(x, y, menu_w, menu_h), 0x303030);
        for (i, (cmd, label)) in items.into_iter().enumerate() {
            self.button(
                r,
                Rect::new(x + 3., y + 4. + 26. * i as f32, menu_w - 6., 25.),
                label,
                Action::ExplorerCmd(cmd),
                false,
            );
        }
    }

    pub(super) fn open_editor_menu(&mut self) -> bool {
        let (x, y) = self.mouse;
        let Some(g) = self.panes.iter().position(|p| p.hit(x, y)) else {
            return false;
        };
        self.focus_group(g);
        self.focus = None;
        self.editor_menu = Some((g, x, y));
        self.explorer_menu = None;
        self.tab_menu = None;
        self.menu = None;
        self.pref_menu = None;
        self.status_picker = None;
        self.quick_open = None;
        self.palette = false;
        true
    }

    pub(super) fn draw_editor_menu(&mut self, r: &Renderer, w: f32, h: f32) {
        let Some((_, mx, my)) = self.editor_menu else {
            return;
        };
        let items: &[(Cmd, &str)] = &[
            (Cmd::Cut, "Cut     Ctrl+X"),
            (Cmd::Copy, "Copy     Ctrl+C"),
            (Cmd::Paste, "Paste     Ctrl+V"),
            (Cmd::All, "Select All     Ctrl+A"),
            (Cmd::Format, "Format Document     Shift+Alt+F"),
            (
                Cmd::Comment(crate::editor::commands::comment::Action::Toggle),
                "Toggle Line Comment     Ctrl+/",
            ),
            (
                Cmd::StatusPicker(status::StatusKind::Language),
                "Change Language Mode…",
            ),
            (Cmd::Palette, "Command Palette…     Ctrl+Shift+P"),
        ];
        let menu_w = 246.;
        let menu_h = items.len() as f32 * 26. + 8.;
        let x = mx.clamp(0., (w - menu_w).max(0.));
        let y = my.clamp(0., (h - menu_h).max(0.));
        r.fill(
            Rect::new(x - 1., y - 1., menu_w + 2., menu_h + 2.),
            0x454545,
        );
        r.fill(Rect::new(x, y, menu_w, menu_h), 0x303030);
        for (i, &(cmd, label)) in items.iter().enumerate() {
            self.button(
                r,
                Rect::new(x + 3., y + 4. + 26. * i as f32, menu_w - 6., 25.),
                label,
                Action::Cmd(cmd),
                false,
            );
        }
    }
}
