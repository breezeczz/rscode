use super::*;
use crate::editor::clipboard::{self, LastCopy, Metadata, PasteOptions};
use clipboard_win::{raw, Clipboard};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[derive(Default)]
pub(super) struct NativeClipboard {
    memory: LastCopy,
}
fn open(window: Option<&Window>) -> Result<Clipboard, String> {
    let hwnd = window
        .and_then(|w| w.window_handle().ok())
        .and_then(|h| match h.as_raw() {
            RawWindowHandle::Win32(w) => Some(w.hwnd.get() as _),
            _ => None,
        })
        .unwrap_or(std::ptr::null_mut());
    Clipboard::new_attempts_for(hwnd, 10).map_err(|e| format!("Cannot open clipboard: {e}"))
}
impl NativeClipboard {
    fn write(
        &mut self,
        w: Option<&Window>,
        s: &str,
        metadata: Option<Metadata>,
    ) -> Result<(), String> {
        let _clipboard = open(w)?;
        raw::set_string(s).map_err(|e| format!("Cannot copy text: {e}"))?;
        if let Some(meta) = metadata {
            self.memory.set(s.to_owned(), meta.clone());
            if let Some(fmt) = raw::register_format("vscode-editor-data") {
                let mut bytes = serde_json::to_vec(&meta).map_err(|e| e.to_string())?;
                bytes.push(0);
                raw::set_without_clear(fmt.get(), &bytes)
                    .map_err(|e| format!("Cannot copy editor metadata: {e}"))?;
            }
        } else {
            self.memory = LastCopy::default();
        }
        Ok(())
    }
    fn read(&mut self, w: Option<&Window>) -> Result<(String, Option<Metadata>), String> {
        let _clipboard = open(w)?;
        let mut bytes = vec![];
        if raw::is_format_avail(clipboard_win::formats::CF_UNICODETEXT) {
            raw::get_string(&mut bytes).map_err(|e| format!("Cannot read clipboard text: {e}"))?;
        }
        let mut text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
        let metadata = raw::register_format("vscode-editor-data")
            .filter(|f| raw::is_format_avail(f.get()))
            .and_then(|f| {
                let mut data = vec![];
                raw::get_vec(f.get(), &mut data).ok()?;
                Metadata::decode(&data)
            });
        if text.is_empty()
            && metadata.is_none()
            && raw::is_format_avail(clipboard_win::formats::CF_HDROP)
        {
            let mut paths = Vec::new();
            raw::get_file_list(&mut paths)
                .map_err(|e| format!("Cannot read clipboard paths: {e}"))?;
            text = clipboard::file_list_text(&paths);
        }
        let metadata = metadata.or_else(|| self.memory.lookup(&text));
        Ok((text, metadata))
    }
}
impl App {
    pub(super) fn copy_or_cut(&mut self, cut: bool) {
        let (data, meta) = if let Some(f) = self.focus {
            let input = &self.fields[&f];
            (input.s[input.range()].to_string(), None)
        } else {
            let m = &self.doc().model;
            let copy = clipboard::copy(&m.buffer, &m.cursors, true, self.has_rectangle(), true);
            (copy.text, Some(copy.metadata))
        };
        if data.is_empty() {
            return;
        }
        match self.clipboard.write(self.window.as_ref(), &data, meta) {
            Err(e) => self.notice(e),
            Ok(()) if cut => {
                if self.focus.is_some() {
                    self.put("", false);
                } else {
                    if let Err(e) = clipboard::cut(self.model(), true) {
                        self.notice(e)
                    }
                    self.changed();
                }
            }
            Ok(()) => {}
        }
    }
    pub(super) fn paste_document(&mut self, text: &str, meta: Option<&clipboard::Metadata>) {
        use crate::editor::{
            commands::{indentation::paste, Settings},
            core::Range,
        };
        let id = self.id();
        let view = self.view_settings(id);
        let d = self.docs[id].as_mut().unwrap();
        let ext = d.language_ext().to_owned();
        let m = &mut d.model;
        let start = m.buffer.position_at(m.cursors[0].range().start);
        let version = m.version;
        let cfg = PasteOptions {
            tab: m.indentation.tab_size,
            ..Default::default()
        };
        if let Err(e) = clipboard::paste(m, text, meta, &cfg) {
            self.notice(e);
            return;
        }
        if m.version == version {
            return;
        }
        let pasted = m.last_event.clone().unwrap();
        if view.auto_indent_on_paste && view.auto_indent >= 4 {
            let end = m.buffer.position_at(m.cursors[0].range().start);
            let opts = Settings::for_language(Some(&ext)).model_options(m.indentation);
            let cheap = self.tokens.cheap_line(m, &ext, start.line.min(end.line));
            let result = paste::adjust(
                m,
                Range::new(start, end),
                &opts,
                view.auto_indent,
                view.paste_within_string,
                cheap,
                |m, n| self.tokens.indentation_tokens(m, &ext, n),
            );
            if m.version != pasted.version {
                self.track_event(id, &pasted);
            }
            if let Err(e) = result {
                self.notice(e);
            }
        }
        self.changed();
    }
    pub(super) fn paste_clipboard(&mut self) {
        match self.clipboard.read(self.window.as_ref()) {
            Ok((text, _)) if text.is_empty() => {}
            Ok((text, meta)) if self.focus.is_none() => self.paste_document(&text, meta.as_ref()),
            Ok((text, _)) => self.put(&text, false),
            Err(e) => self.notice(e),
        }
    }
}
