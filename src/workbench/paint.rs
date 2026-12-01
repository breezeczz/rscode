use super::*;
use renderer::{point, Rect, Renderer};
const FG: u32 = 0xbfbfbf;
const DIM: u32 = 0x8c8c8c;
const BORDER: u32 = 0x2a2b2c;
const CHROME: u32 = 0x191a1b;
const ACTIVE: u32 = 0x3994bc;
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x, y, w, h)
}
fn file_icon(name: &str) -> (&'static str, u32) {
    match name.rsplit('.').next() {
        Some("rs") => ("rust", 0x7298ad),
        Some("json") => ("json", 0xacc54b),
        _ => ("file", DIM),
    }
}
const MENU_X: [f32; 5] = [39., 77., 113., 181., 224.];
const MENU_W: [f32; 5] = [36., 34., 66., 41., 35.];
pub(super) const MENUS: &[(&str, &[(Cmd, &str)])] = &[
    (
        "File",
        &[
            (Cmd::New, "New Text File     Ctrl+N"),
            (Cmd::Open, "Open File…     Ctrl+O"),
            (Cmd::Folder, "Open Folder…"),
            (Cmd::Save, "Save     Ctrl+S"),
            (Cmd::SaveAs, "Save As…"),
            (Cmd::Close, "Close Editor     Ctrl+W"),
            (Cmd::Exit, "Exit"),
            (Cmd::SaveAll(save::SaveScope::All), "Save All    Ctrl+K S"),
            (Cmd::OpenRecent, "Open Recent…     Ctrl+R"),
        ],
    ),
    (
        "Edit",
        &[
            (Cmd::Undo, "Undo     Ctrl+Z"),
            (Cmd::Redo, "Redo     Ctrl+Y"),
            (Cmd::Cut, "Cut     Ctrl+X"),
            (Cmd::Copy, "Copy     Ctrl+C"),
            (Cmd::Paste, "Paste     Ctrl+V"),
            (Cmd::All, "Select All     Ctrl+A"),
            (Cmd::Find, "Find     Ctrl+F"),
            (Cmd::Replace, "Replace     Ctrl+H"),
            (Cmd::Format, "Format Document     Shift+Alt+F"),
            (
                Cmd::Comment(crate::editor::commands::comment::Action::Toggle),
                "Toggle Line Comment     Ctrl+/",
            ),
            (
                Cmd::Comment(crate::editor::commands::comment::Action::Block),
                "Toggle Block Comment     Shift+Alt+A",
            ),
        ],
    ),
    (
        "Selection",
        &[
            (Cmd::All, "Select All"),
            (Cmd::SmartSelect(true), "Expand Selection   Shift+Alt+→"),
            (Cmd::SmartSelect(false), "Shrink Selection   Shift+Alt+←"),
            (Cmd::SelectLine, "Expand Line Selection"),
            (
                Cmd::Multi(crate::editor::commands::multicursor::Action::Above),
                "Add Cursor Above",
            ),
            (
                Cmd::Multi(crate::editor::commands::multicursor::Action::Below),
                "Add Cursor Below",
            ),
            (
                Cmd::Multi(crate::editor::commands::multicursor::Action::AddNext),
                "Add Next Occurrence     Ctrl+D",
            ),
            (
                Cmd::Multi(crate::editor::commands::multicursor::Action::SelectHighlights),
                "Select All Occurrences",
            ),
            (Cmd::ToggleColumn, "Column Selection Mode"),
        ],
    ),
    (
        "View",
        &[
            (Cmd::Palette, "Command Palette…     Ctrl+Shift+P"),
            (Cmd::Explorer, "Explorer"),
            (Cmd::ProjectFind, "Search     Ctrl+Shift+F"),
            (Cmd::ProjectReplace, "Replace in Files"),
            (Cmd::Split, "Split Editor"),
            (Cmd::Sidebar, "Toggle Primary Side Bar"),
            (Cmd::Output, "Toggle Panel     Ctrl+J"),
            (Cmd::ToggleWrap, "Word Wrap     Alt+Z"),
        ],
    ),
    (
        "Go",
        &[
            (Cmd::GoLine, "Go to Line/Column…    Ctrl+G"),
            (Cmd::Next, "Next Match    F3"),
            (Cmd::Previous, "Previous Match    Shift+F3"),
            (
                Cmd::Bracket(crate::editor::brackets::Action::Jump),
                "Go to Bracket    Ctrl+Shift+\\",
            ),
            (Cmd::QuickOpen, "Go to File…    Ctrl+P"),
        ],
    ),
];
impl App {
    pub(super) fn button(
        &mut self,
        r: &Renderer,
        b: Rect,
        label: &str,
        action: Action,
        active: bool,
    ) {
        let hover = b.hit(self.mouse.0, self.mouse.1);
        if active || hover {
            r.fill(b, if active { 0x264f78 } else { 0x303030 });
        }
        r.label(
            rect(b.x + 5., b.y + (b.h - 18.) / 2., b.w - 6., 19.),
            label,
            FG,
            false,
        );
        self.zones.push((b, action));
    }
    pub(super) fn field(&mut self, r: &Renderer, b: Rect, f: Field, placeholder: &str) {
        let input = &self.fields[&f];
        let focused = self.focus == Some(f);
        r.fill(b, if focused { ACTIVE } else { 0x3c3c3c });
        r.fill(rect(b.x + 1., b.y + 1., b.w - 2., b.h - 2.), 0x272727);
        let display = if focused && !self.preedit.is_empty() {
            format!(
                "{}{}{}",
                &input.s[..input.at],
                self.preedit,
                &input.s[input.at..]
            )
        } else {
            input.s.clone()
        };
        let text = if display.is_empty() {
            placeholder
        } else {
            &display
        };
        if focused && !input.range().is_empty() {
            let rg = input.range();
            let sx = r.measure_ui(&input.s[..rg.start]).min(b.w - 12.);
            let ex = r.measure_ui(&input.s[..rg.end]).min(b.w - 12.);
            r.fill(
                rect(b.x + 6. + sx, b.y + 4., (ex - sx).max(2.), b.h - 8.),
                0x264f78,
            );
        }
        r.label(
            rect(b.x + 6., b.y + 4., b.w - 10., b.h - 6.),
            &text.replace('\n', "↵"),
            if display.is_empty() { DIM } else { FG },
            false,
        );
        if focused && input.range().is_empty() {
            let caret_end = input.at + self.preedit.len();
            let x = b.x + 6. + r.measure_ui(&display[..caret_end]).min(b.w - 12.);
            r.fill(rect(x, b.y + 5., 1., 16.), FG);
        }
        self.zones.push((b, Action::Field(f)));
    }
    fn options(&mut self, r: &Renderer, x: f32, y: f32, selection: bool) {
        for (i, (label, cmd, on)) in [
            ("Aa", Cmd::MatchCase, self.opts.case),
            ("ab", Cmd::Word, self.opts.word),
            (".*", Cmd::Regex, self.opts.regex),
            ("AB", Cmd::Preserve, self.opts.preserve),
        ]
        .into_iter()
        .enumerate()
        {
            self.button(
                r,
                rect(x + i as f32 * 29., y, 28., 23.),
                label,
                Action::Cmd(cmd),
                on,
            );
        }
        if selection {
            self.button(
                r,
                rect(x + 117., y, 64., 23.),
                "Selection",
                Action::Cmd(Cmd::SelectionOnly),
                self.selection_scope.is_some(),
            );
        }
    }
    fn part(&mut self, r: &Renderer, id: &'static str, b: Rect, radius: f32, color: u32) {
        self.part_bounds.insert(id, [b.x, b.y, b.w, b.h]);
        if radius > 0. {
            r.rounded(b, radius, color)
        } else {
            r.fill(b, color)
        }
    }
    pub(super) fn paint(&mut self, r: &Renderer) {
        let (w, h) = self.size;
        let status = h - 28.;
        self.part_bounds.clear();
        self.zones.clear();
        self.lines.clear();
        self.panes.clear();
        r.begin();
        self.part(
            r,
            "workbench.parts.titlebar",
            rect(0., 0., w, 35.),
            0.,
            CHROME,
        );
        self.zones.push((rect(0., 0., w, 35.), Action::Title));
        r.app_icon(rect(9., 8., 18., 18.));
        for (i, (name, _)) in MENUS.iter().enumerate() {
            self.button(
                r,
                rect(MENU_X[i], 3., MENU_W[i], 28.),
                name,
                Action::Menu(i),
                self.menu == Some(i),
            );
        }
        let center_x = (w * 0.333).max(270.);
        let center = rect(
            center_x,
            5.,
            (w * 0.382)
                .min(w - 395.)
                .min(475.)
                .min((w - 210. - center_x).max(0.)),
            25.,
        );
        let center_hover = center.hit(self.mouse.0, self.mouse.1);
        r.rounded(center, 5., if center_hover { 0x454545 } else { BORDER });
        r.rounded(
            rect(center.x + 1., center.y + 1., center.w - 2., center.h - 2.),
            5.,
            if center_hover { 0x262728 } else { CHROME },
        );
        let title = self
            .root
            .as_deref()
            .and_then(Path::file_name)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.name(self.id()));
        r.label(
            rect(center.x + 12., 8., center.w - 20., 20.),
            &title,
            FG,
            false,
        );
        self.zones.push((center, Action::Cmd(Cmd::Palette)));
        // VS Code titlebar layout controls: Toggle Primary Side Bar & Toggle Panel.
        for (i, (cmd, active, is_panel)) in [
            (Cmd::Sidebar, self.side.is_some(), false),
            (Cmd::Output, self.panel, true),
        ]
        .into_iter()
        .enumerate()
        {
            let b = rect(w - 202. + i as f32 * 30., 4., 26., 26.);
            let hover = b.hit(self.mouse.0, self.mouse.1);
            if hover {
                r.rounded(b, 4., 0x303030);
            }
            let c = if hover || active { 0xf1f1f1 } else { DIM };
            let ix = b.x + 6.;
            let iy = b.y + 7.;
            let iw = 14.;
            let ih = 12.;
            // Outer 1px frame
            r.fill(rect(ix, iy, iw, 1.), c);
            r.fill(rect(ix, iy + ih - 1., iw, 1.), c);
            r.fill(rect(ix, iy, 1., ih), c);
            r.fill(rect(ix + iw - 1., iy, 1., ih), c);
            if is_panel {
                if active {
                    r.fill(rect(ix + 1., iy + ih - 4., iw - 2., 3.), c);
                } else {
                    r.fill(rect(ix + 1., iy + ih - 4., iw - 2., 1.), c);
                }
            } else if active {
                r.fill(rect(ix + 1., iy + 1., 4., ih - 2.), c);
            } else {
                r.fill(rect(ix + 4., iy + 1., 1., ih - 2.), c);
            }
            self.zones.push((b, Action::Cmd(cmd)));
        }
        let maximized = self.window.as_ref().is_some_and(|w| w.is_maximized());
        for (i, (kind, cmd, close)) in [
            (0u8, Cmd::Minimize, false),
            (if maximized { 2 } else { 1 }, Cmd::Maximize, false),
            (3, Cmd::Exit, true),
        ]
        .into_iter()
        .enumerate()
        {
            let b = rect(w - 138. + i as f32 * 46., 0., 46., 35.);
            let hover = b.hit(self.mouse.0, self.mouse.1);
            if hover {
                r.fill(b, if close { 0xe81123 } else { 0x303030 });
            }
            r.caption_icon(kind, b, if hover && close { 0xffffff } else { FG });
            self.zones.push((b, Action::Cmd(cmd)));
        }
        self.part(
            r,
            "workbench.parts.activitybar",
            rect(4., 35., 44., status - 39.),
            0.,
            CHROME,
        );
        // Activity bar icons use the 24px menu and search silhouettes.
        for (i, (side, cmd)) in [
            (Side::Explorer, Cmd::Explorer),
            (Side::Search, Cmd::ProjectFind),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 39. + 44. * i as f32;
            let box_r = rect(8., y, 36., 36.);
            let active = self.side == Some(side);
            let hover = box_r.hit(self.mouse.0, self.mouse.1);
            let c = if active || hover { 0xf1f1f1 } else { 0x8c8c8c };
            if active {
                r.fill(rect(4., y + 4., 2., 28.), 0xf1f1f1);
            }
            if active || hover {
                r.rounded(box_r, 5., if active { 0x303132 } else { 0x262728 });
            }
            r.icon(if i == 0 { "files" } else { "search" }, 14., y + 6., 24., c);
            self.zones
                .push((box_r, Action::Cmd(if active { Cmd::Sidebar } else { cmd })));
        }
        let gear_r = rect(7., status - 48., 38., 38.);
        let gear_hover = gear_r.hit(self.mouse.0, self.mouse.1);
        if gear_hover {
            r.rounded(gear_r, 5., 0x262728);
        }
        r.icon(
            "settings-gear",
            14.,
            status - 43.,
            24.,
            if gear_hover { 0xf1f1f1 } else { DIM },
        );
        self.zones.push((gear_r, Action::Cmd(Cmd::Palette)));
        let side_w = if self.side.is_some() {
            self.side_width.min((w - 270.).max(130.))
        } else {
            0.
        };
        let left = 48. + side_w + 4.;
        if let Some(side) = self.side {
            self.part(
                r,
                "workbench.parts.sidebar",
                rect(48., 35., side_w, status - 39.),
                0.,
                CHROME,
            );
            r.fill(rect(47., 35., 1., status - 35.), BORDER);
            r.label(
                rect(61., 44., side_w - 30., 20.),
                if side == Side::Explorer {
                    "Explorer"
                } else {
                    "Search"
                },
                FG,
                false,
            );
            if side == Side::Explorer && self.root.is_some() && side_w >= 145. {
                let actions = [
                    (48. + side_w - 68., Cmd::ExplorerNewFile, "+F"),
                    (48. + side_w - 46., Cmd::ExplorerNewFolder, "+D"),
                    (48. + side_w - 24., Cmd::ExplorerRefresh, "↻"),
                ];
                for (ax, cmd, glyph) in actions {
                    let ar = rect(ax, 42., 20., 20.);
                    let hover = ar.hit(self.mouse.0, self.mouse.1);
                    if hover {
                        r.rounded(ar, 3., 0x2b2c2d);
                    }
                    r.label(
                        rect(ax + 2., 43., 20., 18.),
                        glyph,
                        if hover { 0xf1f1f1 } else { DIM },
                        true,
                    );
                    self.zones.push((ar, Action::Cmd(cmd)));
                }
            }
            if side == Side::Explorer {
                self.draw_explorer(r, side_w, status);
            } else {
                self.draw_search(r, side_w, status);
            }
            r.fill(rect(left - 1., 35., 1., status - 35.), BORDER);
            self.zones
                .push((rect(left - 3., 35., 6., status - 35.), Action::SideSash));
        }
        let bottom = if self.panel {
            (status - 4. - self.panel_height).max(100.)
        } else {
            status - 4.
        };
        let n = self.views.len();
        self.part(
            r,
            "workbench.parts.editor",
            rect(left, 35., w - 4. - left, bottom - 35.),
            8.,
            BORDER,
        );
        r.rounded(
            rect(left + 1., 36., w - left - 6., bottom - 37.),
            7.,
            0x121314,
        );
        let mut groups = vec![Rect::default(); n];
        let mut sashes = vec![];
        self.grid.layout(
            rect(left + 1., 36., w - left - 6., bottom - 37.),
            &mut groups,
            &mut sashes,
            &mut vec![],
        );
        for (group, b) in groups.into_iter().enumerate() {
            self.draw_pane(r, group, b);
        }
        for sash in sashes {
            let a = sash.area;
            let (border, hit) = if sash.axis == grid::Axis::Horizontal {
                let x = a.x + sash.offset;
                (rect(x, a.y, 1., a.h), rect(x - 2., a.y, 4., a.h))
            } else {
                let y = a.y + sash.offset;
                (rect(a.x, y, a.w, 1.), rect(a.x, y - 2., a.w, 4.))
            };
            r.fill(border, BORDER);
            self.zones.push((hit, Action::GroupSash(sash)));
        }
        if self.panel {
            r.fill(rect(left, bottom, w - left, status - bottom), CHROME);
            r.fill(rect(left, bottom, w - left, 1.), BORDER);
            r.label(rect(left + 18., bottom + 7., 90., 22.), "OUTPUT", FG, true);
            r.fill(rect(left + 17., bottom + 26., 47., 1.), ACTIVE);
            self.button(
                r,
                rect(w - 28., bottom + 2., 26., 24.),
                "×",
                Action::Cmd(Cmd::Output),
                false,
            );
            let count = ((status - bottom - 34.) / 18.).max(0.) as usize;
            for (i, line) in self
                .output
                .iter()
                .skip(self.output.len().saturating_sub(count))
                .enumerate()
            {
                r.label(
                    rect(
                        left + 15.,
                        bottom + 34. + 18. * i as f32,
                        w - left - 22.,
                        18.,
                    ),
                    line,
                    FG,
                    false,
                );
            }
            self.zones
                .push((rect(left, bottom - 3., w - left, 6.), Action::PanelSash));
        }
        if self.widget {
            self.draw_find(r);
        }
        self.part(
            r,
            "workbench.parts.statusbar",
            rect(0., status, w, 28.),
            0.,
            CHROME,
        );
        let doc = self.doc();
        let model = &doc.model;
        let pos = model.buffer.position_at(model.cursors[0].active);
        let lang = doc.language_info().label.as_str();
        let eol = if model.buffer.eol == "\r\n" {
            "CRLF"
        } else {
            "LF"
        };
        let encoding = doc.encoding.label_short;
        let indentation = model.indentation.status();
        let pos_text = format!("Ln {}, Col {}", pos.line, pos.column);
        let items = [
            (
                lang.to_owned(),
                Action::Cmd(Cmd::StatusPicker(status::StatusKind::Language)),
            ),
            (
                eol.to_owned(),
                Action::Cmd(Cmd::StatusPicker(status::StatusKind::Eol)),
            ),
            (
                encoding.to_owned(),
                Action::Cmd(Cmd::StatusPicker(status::StatusKind::Encoding)),
            ),
            (indentation, Action::IndentOptions),
            (pos_text, Action::Cmd(Cmd::GoLine)),
        ];
        let mut cursor_x = w - 6.;
        for (label, action) in items {
            let bw = (r.measure_ui(&label) + 14.).max(28.);
            cursor_x -= bw;
            let b = rect(cursor_x, status, bw, 28.);
            if b.hit(self.mouse.0, self.mouse.1) {
                r.fill(b, 0x303030);
            }
            r.label(
                rect(b.x + 7., status + 5., bw - 14., 20.),
                &label,
                FG,
                false,
            );
            self.zones.push((b, action));
            cursor_x -= 2.;
        }
        r.label(
            rect(12., status + 5., (cursor_x - 20.).max(40.), 20.),
            &self.status,
            DIM,
            false,
        );
        if let Some((g, x)) = self.tab_drop_marker() {
            r.fill(rect(x - 1., self.panes[g].y - 53., 2., 31.), ACTIVE);
        }
        if let Some(i) = self.menu {
            let x = MENU_X[i];
            let options = MENUS[i].1;
            r.fill(
                rect(x, 33., 237., options.len() as f32 * 26. + 8.),
                0x303030,
            );
            for (j, &(cmd, label)) in options.iter().enumerate() {
                self.button(
                    r,
                    rect(x + 3., 37. + 26. * j as f32, 231., 25.),
                    label,
                    Action::Cmd(cmd),
                    false,
                );
            }
        }
        if let Some(menu) = &self.pref_menu {
            let labels: Vec<String> = if let Some(i) = menu.selected {
                (0..menu.entries[i].choices().len())
                    .filter_map(|choice| menu.entries[i].replacement(choice))
                    .collect()
            } else {
                menu.entries.iter().map(|p| p.key.clone()).collect()
            };
            let height = labels.len() as f32 * 26. + 8.;
            let x = menu.pos.0.clamp(0., (w - 231.).max(0.));
            let y = menu.pos.1.clamp(0., (h - height).max(0.));
            r.fill(rect(x, y, 231., height), 0x303030);
            for (i, label) in labels.iter().enumerate() {
                self.button(
                    r,
                    rect(x + 3., y + 4. + 26. * i as f32, 225., 25.),
                    label,
                    Action::PreferenceChoice(i),
                    false,
                );
            }
        }
        if let Some((g, id, mouse_x, mouse_y)) = self.tab_menu {
            use tabs::TabCommand::*;
            if let Some(view) = self.views.get(g).filter(|v| v.tabs.editors.contains(&id)) {
                let sticky = view.tabs.is_sticky(id);
                let preview = view.tabs.preview == Some(id);
                let mut items = vec![
                    (ClosePinned, "Close"),
                    (CloseOthers, "Close Others"),
                    (CloseRight, "Close to the Right"),
                    (CloseSaved, "Close Saved"),
                    (CloseAll, "Close All"),
                ];
                if preview {
                    items.push((Keep, "Keep Open"));
                }
                items.push(if sticky {
                    (Unpin, "Unpin")
                } else {
                    (Pin, "Pin")
                });
                let height = items.len() as f32 * 26. + 8.;
                let x = mouse_x.clamp(0., (w - 201.).max(0.));
                let y = mouse_y.clamp(0., (h - height).max(0.));
                r.fill(rect(x, y, 201., height), 0x303030);
                for (i, (cmd, label)) in items.into_iter().enumerate() {
                    self.button(
                        r,
                        rect(x + 3., y + 4. + 26. * i as f32, 195., 25.),
                        label,
                        Action::TabContext(g, id, cmd),
                        false,
                    );
                }
            }
        }
        if self.focus == Some(Field::Line) {
            let width = (w - 40.).min(470.);
            self.field(
                r,
                rect((w - width) / 2., 9., width, 27.),
                Field::Line,
                "Go to line:column",
            );
        }
        if self.palette {
            let ww = 500f32.min(w - 40.);
            let x = (w - ww) / 2.;
            let query = self.fields[&Field::Palette].s.to_lowercase();
            let rows: Vec<_> =
                palette_commands(&query, self.view_settings(self.id()).folding.enabled)
                    .take(11)
                    .collect();
            r.fill(rect(x, 4., ww, 41. + 25. * rows.len() as f32), 0x262626);
            self.field(
                r,
                rect(x + 6., 9., ww - 12., 27.),
                Field::Palette,
                "Type a command",
            );
            for (i, &&(cmd, name, _)) in rows.iter().enumerate() {
                self.button(
                    r,
                    rect(x + 5., 39. + i as f32 * 25., ww - 10., 24.),
                    name,
                    Action::Cmd(cmd),
                    i == 0,
                );
            }
        }
        self.draw_indent_picker(r, w);
        self.draw_status_picker(r, w);
        self.draw_explorer_menu(r, w, h);
        self.draw_editor_menu(r, w, h);
        self.draw_quick_open(r, w);
    }
    fn draw_explorer(&mut self, r: &Renderer, w: f32, bottom: f32) {
        if self.root.is_none() {
            self.button(
                r,
                rect(62., 87., w - 28., 29.),
                "Open Folder…",
                Action::Cmd(Cmd::Folder),
                true,
            );
            let mut y = 141.;
            for (i, d) in self.docs.iter().enumerate() {
                if d.is_some() {
                    r.label(rect(72., y, w - 30., 21.), &self.name(i), FG, false);
                    self.zones
                        .push((rect(48., y - 2., w, 22.), Action::Tab(self.group, i)));
                    y += 22.;
                }
            }
            return;
        }
        let root = self.root.as_ref().unwrap();
        r.label(
            rect(56., 70., w - 12., 18.),
            &format!(
                "⌄  {}",
                root.file_name().unwrap_or_default().to_string_lossy()
            ),
            FG,
            true,
        );
        for (i, (p, depth, is_dir)) in self.files.iter().skip(self.side_scroll).enumerate() {
            let y = 97. + i as f32 * 22.;
            if y + 14. > bottom {
                break;
            }
            let active = self.doc().path.as_deref() == Some(p);
            if active {
                r.rounded(rect(53., y - 1., w - 12., 22.), 4., 0x2b2c2d);
            }
            let indent = 64. + *depth as f32 * 12.;
            let icon = if *is_dir {
                if self.expanded.contains(p) {
                    "⌄"
                } else {
                    "›"
                }
            } else {
                "·"
            };
            if *is_dir {
                r.label(rect(indent, y, 14., 18.), icon, DIM, false);
            } else {
                let (icon, c) = file_icon(&p.to_string_lossy());
                r.icon(icon, indent, y + 3., 14., c);
            }
            r.label(
                rect(indent + 16., y, 48. + w - indent - 17., 20.),
                &p.file_name().unwrap_or_default().to_string_lossy(),
                FG,
                false,
            );
            self.zones
                .push((rect(48., y - 2., w, 22.), Action::File(p.clone())));
        }
    }
    fn draw_search(&mut self, r: &Renderer, w: f32, bottom: f32) {
        let x = 69.;
        let width = w - 31.;
        self.field(r, rect(x, 74., width, 26.), Field::Query, "Search");
        let mut y = 106.;
        for (i, (icon, cmd, active)) in [
            ("case-sensitive", Cmd::MatchCase, self.opts.case),
            ("whole-word", Cmd::Word, self.opts.word),
            ("regex", Cmd::Regex, self.opts.regex),
        ]
        .into_iter()
        .enumerate()
        {
            let b = rect(x + width - 66. + i as f32 * 21., 77., 20., 20.);
            r.fill(b, if active { 0x264f78 } else { CHROME });
            r.icon(icon, b.x + 3., b.y + 3., 14., FG);
            self.zones.push((b, Action::Cmd(cmd)));
        }
        let toggle = rect(51., 81., 17., 35.);
        r.icon(
            if self.replace {
                "chevron-down"
            } else {
                "chevron-right"
            },
            52.,
            94.,
            13.,
            FG,
        );
        self.zones.push((
            toggle,
            Action::Cmd(if self.replace {
                Cmd::ProjectFind
            } else {
                Cmd::ProjectReplace
            }),
        ));
        if self.replace {
            self.field(
                r,
                rect(x, y, width - 28., 26.),
                Field::Replacement,
                "Replace",
            );
            self.button(
                r,
                rect(x + width - 55., y + 3., 25., 20.),
                "AB",
                Action::Cmd(Cmd::Preserve),
                self.opts.preserve,
            );
            r.icon("replace-all", x + width - 21., y + 5., 16., DIM);
            self.zones
                .push((rect(x + width - 26., y, 26., 26.), Action::Cmd(Cmd::Apply)));
            y += 28.;
        }
        r.icon("ellipsis", x + width - 18., y, 16., DIM);
        self.zones.push((
            rect(x + width - 26., y - 2., 26., 20.),
            Action::Cmd(Cmd::Details),
        ));
        y += 20.;
        if self.details {
            self.field(
                r,
                rect(x, y, width, 25.),
                Field::Include,
                "files to include",
            );
            y += 28.;
            self.field(
                r,
                rect(x, y, width, 25.),
                Field::Exclude,
                "files to exclude",
            );
            y += 28.;
        }
        r.icon("search", x + width - 23., 46., 14., DIM);
        self.zones
            .push((rect(x + width - 28., 42., 26., 22.), Action::Cmd(Cmd::Run)));
        if let Some(preview) = &self.preview {
            let n: usize = preview.files.iter().map(|f| f.hits.len()).sum();
            r.label(
                rect(x, y, width, 21.),
                &format!(
                    "{n} results in {} files{}",
                    preview.files.len(),
                    if preview.truncated { " (limited)" } else { "" }
                ),
                DIM,
                false,
            );
            y += 26.;
            let mut row = 0;
            for (fi, f) in preview.files.iter().enumerate() {
                if row >= self.side_scroll {
                    r.label(
                        rect(x, y, width - 22., 20.),
                        &f.path.file_name().unwrap_or_default().to_string_lossy(),
                        FG,
                        false,
                    );
                    if self.replace {
                        r.icon("replace-all", x + width - 18., y, 15., DIM);
                        self.zones.push((
                            rect(x + width - 22., y, 22., 20.),
                            Action::ApplyResult(fi, None),
                        ));
                    }
                    y += 21.;
                }
                row += 1;
                for (hi, (line, text)) in f.lines.iter().enumerate() {
                    if row >= self.side_scroll {
                        if y > bottom - 18. {
                            return;
                        }
                        let label = if self.replace {
                            let rep = crate::editor::search::replacement(
                                &self.fields[&Field::Replacement].s,
                                &f.hits[hi].groups,
                                &preview.options,
                            );
                            format!("{}   {} → {}", line, f.hits[hi].groups[0], rep)
                        } else {
                            format!("{}   {}", line, text.trim_start())
                        };
                        r.label(rect(x + 10., y, width - 10., 20.), &label, DIM, false);
                        self.zones
                            .push((rect(x, y, width, 21.), Action::Result(fi, hi)));
                        if self.replace {
                            r.icon("replace", x + width - 17., y, 14., DIM);
                            self.zones.push((
                                rect(x + width - 21., y, 21., 20.),
                                Action::ApplyResult(fi, Some(hi)),
                            ));
                        }
                        y += 21.;
                    }
                    row += 1;
                }
            }
        }
    }
    fn draw_pane(&mut self, r: &Renderer, group: usize, b: Rect) {
        self.views[group].metrics = r.metrics_for(&self.view_settings(self.views[group].doc).font);
        self.ensure_folds(group);
        self.prepare_preference(group, b);
        self.prepare_projection(group, b.w);
        self.panes.push(rect(b.x, b.y + 54., b.w, b.h - 54.));
        let view = &mut self.views[group];
        let model = &self.docs[view.doc].as_ref().unwrap().model;
        view.set_scroll_y(view.scroll_y(), self.panes[group].h);
        view.remember_viewport(model);
        view.ruler.update(model, view.tabs.id, &view.projection);
        let mut total = 0.;
        let mut active_range = 0.0..0.0;
        let mut entries = vec![];
        for &id in &self.views[group].tabs.editors {
            let name = self.name(id);
            let width = Self::label_width(&name);
            if id == self.views[group].doc {
                active_range = total..total + width;
            }
            entries.push((id, name, width));
            total += width;
        }
        let tab_width = (b.w - 54.).max(1.);
        self.views[group]
            .tab_strip
            .layout(tab_width, total, active_range);
        let v = self.views[group].clone();
        r.rounded(rect(b.x, b.y, b.w, 32.), 7., 0x202122);
        self.zones
            .push((rect(b.x, b.y, tab_width, 32.), Action::TabEmpty(group)));
        let mut x = b.x - v.tab_strip.left;
        let right = b.x + tab_width;
        r.clip(rect(b.x, b.y, tab_width, 32.));
        for (id, name, width) in entries {
            if x >= right {
                break;
            }
            if x + width <= b.x {
                x += width;
                continue;
            }
            let active = id == v.doc;
            r.rounded(
                rect(x, b.y, width - 1., 32.),
                6.,
                if active { 0x121314 } else { 0x202122 },
            );
            let (icon, ink) = file_icon(&name);
            r.icon(icon, x + 9., b.y + 9., 14., ink);
            r.tab_label(
                rect(x + 28., b.y + 6., width - 50., 21.),
                &name,
                if active || v.tabs.selection.contains(&id) {
                    0xf0f0f0
                } else {
                    DIM
                },
                v.tabs.preview == Some(id),
            );
            self.zones.push((
                rect(x.max(b.x), b.y, (x + width).min(right) - x.max(b.x), 32.),
                Action::Tab(group, id),
            ));
            let mark = if self.docs[id].as_ref().unwrap().modified() {
                "●"
            } else {
                "×"
            };
            let action_rect = rect(x + width - 25., b.y + 6., 23., 22.);
            let left = action_rect.x.max(b.x);
            let end = (action_rect.x + action_rect.w).min(right);
            if end <= left {
                x += width;
                continue;
            }
            let hit_rect = rect(left, action_rect.y, end - left, action_rect.h);
            if v.tabs.is_sticky(id) {
                r.icon(
                    if self.docs[id].as_ref().unwrap().modified() {
                        "pinned-dirty"
                    } else {
                        "pinned"
                    },
                    action_rect.x + 3.,
                    action_rect.y + 3.,
                    16.,
                    FG,
                );
                self.zones.push((hit_rect, Action::UnstickTab(group, id)));
            } else {
                self.button(r, hit_rect, mark, Action::CloseTab(group, id), false);
            }
            x += width;
        }
        r.pop();
        if b.w >= 54. {
            r.icon("split-horizontal", b.x + b.w - 48., b.y + 9., 15., DIM);
            self.zones.push((
                rect(b.x + b.w - 52., b.y + 4., 24., 24.),
                Action::Cmd(Cmd::Split),
            ));
            r.icon("ellipsis", b.x + b.w - 22., b.y + 9., 16., DIM);
            self.zones.push((
                rect(b.x + b.w - 25., b.y + 4., 24., 24.),
                Action::Cmd(Cmd::Palette),
            ));
        }
        let doc = self.docs[v.doc].as_ref().unwrap();
        let model = &doc.model;
        let buf = &model.buffer;
        let cursors = if group == self.group {
            &model.cursors
        } else {
            v.selections
                .get(&v.doc)
                .map(|(_, c)| c)
                .unwrap_or(&model.cursors)
        };
        let path = doc
            .path
            .as_deref()
            .map(|p| {
                p.strip_prefix(
                    self.root
                        .as_deref()
                        .unwrap_or_else(|| p.parent().unwrap_or(p)),
                )
                .unwrap_or(p)
                .to_string_lossy()
                .replace(['\\', '/'], "  ›  ")
            })
            .unwrap_or_else(|| self.name(v.doc));
        r.label(
            rect(b.x + 32., b.y + 33., b.w - 40., 21.),
            &path,
            DIM,
            false,
        );
        let (icon, ink) = file_icon(&self.name(v.doc));
        r.icon(icon, b.x + 12., b.y + 36., 14., ink);
        let body = self.panes[group];
        let settings = self.view_settings(v.doc);
        let gutter = v.margin.geometry.content_left;
        let geometry = v.margin.geometry;
        let origin = b.x + gutter;
        let projection = &v.projection.lines;
        let visible = projection.total(buf.line_count());
        let vertical = v.vertical.lines();
        let scroll_y = v.scroll_y();
        let viewport = v.viewport(body.h);
        let base_height = vertical.heights.base() as f32;
        let first = viewport.start_line_number as usize;
        let last = viewport.end_line_number as usize;
        let map = minimap::Map::new(
            body,
            gutter,
            v.metrics.half,
            first..last + 1,
            visible,
            projection,
            v.projection.generation,
        );
        let cols = (body.w / 6.).ceil() as usize + 40;
        let wrapping = projection.wrap.columns() > 0;
        let mut max_row_width = 0_f32;
        let mut visible_max_cols = 0usize;
        let decorations = v
            .margin
            .viewport(model, projection, v.tabs.id, first..=last);
        let cursor_line = buf.position_at(cursors[0].active).line;
        let pane_active = group == self.group && self.focus.is_none();
        let occ_word = if settings.occurrences_highlight
            && pane_active
            && self.hits.is_empty()
            && cursors.len() == 1
        {
            occurrence_target(buf, &cursors[0])
        } else {
            None
        };
        let bracket_json = matches!(
            rscode::languages::canonical_id(doc.language_id()),
            "json" | "jsonc" | "jsonl"
        );
        let mut bracket_stack = if settings.bracket_pair_colorization && !model.large {
            let first_doc_line = projection.segment(first.min(visible)).line;
            if first_doc_line > 1 && first_doc_line <= 2000 {
                self.tokens
                    .get(model, doc.language_id(), first_doc_line - 1);
                bracket_depth_before(
                    buf,
                    &self.tokens,
                    model.identity,
                    model.version,
                    first_doc_line,
                    bracket_json,
                )
            } else {
                vec![]
            }
        } else {
            vec![]
        };
        let mut bracket_line = 0usize;
        let mut bracket_colors: Vec<(usize, u32)> = vec![];
        r.clip(body);
        for (row, &relative) in viewport.relative_vertical_offset.iter().enumerate() {
            let view_line = first + row;
            let segment = projection.segment(view_line);
            let line = segment.line;
            if view_line > visible || line > buf.line_count() {
                break;
            }
            let y = body.y + (relative + viewport.big_numbers_delta - scroll_y) as f32;
            let row_height = vertical.heights.height(view_line as i64) as f32;
            let text_x = origin + segment.indent as f32 * v.metrics.space
                - if wrapping {
                    v.left as f32 * v.metrics.half
                } else {
                    0.
                };
            let fragment = crate::editor::row_text::RowText::visible(
                buf,
                segment,
                projection.wrap.data(line),
                if wrapping { 0 } else { v.left },
                if wrapping && settings.advanced_wrap {
                    usize::MAX
                } else if wrapping {
                    cols.saturating_add(v.left)
                } else {
                    cols
                },
            );
            let units = fragment.units(buf, line);
            let from = fragment.model_offset(0);
            let to = fragment.model_offset(units.len());
            let spans = self.tokens.get(model, doc.language_id(), line);
            let marks = model.decorations.query(
                from..to,
                crate::editor::decoration_store::Filter {
                    owner: v.tabs.id,
                    exclude_font: !settings.allow_variable_fonts,
                    ..Default::default()
                },
            );
            let mut runs = renderer::font_runs(&fragment, spans, &marks, &settings);
            if settings.bracket_pair_colorization && !model.large {
                if line != bracket_line {
                    let ls = buf.line_start(line);
                    let le = buf.line_end(line);
                    let full_units = buf.slice(ls..le);
                    let ignored = self
                        .tokens
                        .ignored_brackets(model.identity, model.version, line);
                    bracket_colors = bracket_colors_for_line(
                        &full_units,
                        ignored,
                        &mut bracket_stack,
                        bracket_json,
                    );
                    bracket_line = line;
                }
                let ls = buf.line_start(line);
                for &(col, rgb) in &bracket_colors {
                    let abs = ls + col;
                    if abs >= from && abs < to {
                        let a = fragment.local_offset(abs);
                        let z = fragment.local_offset(abs + 1);
                        if a < z {
                            runs.push(renderer::TextRun::color_only(a, z, rgb));
                        }
                    }
                }
            }
            let Ok(layout) = r.row_layout(&fragment, buf, line, &units, &settings, runs) else {
                continue;
            };
            let text_y = renderer::text_top(&layout.native, y, row_height);
            if wrapping {
                max_row_width =
                    max_row_width.max(segment.indent as f32 * v.metrics.space + layout.width());
            } else {
                let half = v.metrics.half.max(1.);
                let vis_cols = v.left + (layout.width() / half).ceil() as usize;
                let line_len = buf.line_end(line) - buf.line_start(line);
                let row_cols = if to < buf.line_end(line) {
                    line_len.max(vis_cols) + 6
                } else {
                    vis_cols
                };
                visible_max_cols = visible_max_cols.max(row_cols);
            }
            let active = pane_active;
            if active
                && settings.render_line_highlight > 0
                && model.cursors.iter().any(|c| {
                    c.range().is_empty()
                        && c.active >= from
                        && c.active <= to
                        && v.navigation
                            .position(model, v.projection.generation, c.active)
                            .map_or_else(
                                || projection.output(buf.position_at(c.active)).0,
                                |p| p.line,
                            )
                            == view_line
                })
            {
                if settings.render_line_highlight == 1 || settings.render_line_highlight == 3 {
                    r.fill(rect(b.x, y, origin - b.x, row_height), 0x242526);
                }
                if settings.render_line_highlight >= 2 {
                    r.fill(rect(origin, y, map.rect.x - origin, row_height), 0x242526);
                }
            }
            let row_index = view_line - first;
            if decorations.folded[row_index] {
                r.fill_rgba(
                    rect(origin, y, (map.rect.x - origin).max(0.), row_height),
                    0x264f784d,
                );
            }
            use crate::editor::view_settings::Numbers;
            let number = match settings.numbers {
                Numbers::Off => None,
                _ if !segment.first => None,
                Numbers::On => Some(line),
                Numbers::Relative => Some(if line == cursor_line {
                    line
                } else {
                    line.abs_diff(cursor_line)
                }),
                Numbers::Interval => {
                    (line == cursor_line || line.is_multiple_of(10) || line == visible)
                        .then_some(line)
                }
            };
            if let Some(number) = number {
                let units: Vec<_> = number.to_string().encode_utf16().collect();
                if let Ok(layout) = r.editor_layout(&units, &settings.font, vec![]) {
                    r.draw_layout(
                        &layout,
                        b.x + geometry.number_left + geometry.number_width
                            - point(&layout, units.len()),
                        renderer::text_top(&layout, y, row_height),
                        if line == cursor_line { FG } else { DIM },
                    );
                }
            }
            for overlay in &decorations.margin[row_index] {
                r.margin_icon(&overlay.class, b.x, y, row_height, DIM);
            }
            for overlay in &decorations.lines[row_index] {
                let fold = overlay
                    .class
                    .split_whitespace()
                    .any(|c| c.starts_with("codicon-folding-"));
                let center = b.x + geometry.decoration_left + (geometry.decoration_width + 2.) / 2.;
                if fold {
                    let hovered = body.hit(self.mouse.0, self.mouse.1) && self.mouse.0 < origin;
                    if hovered
                        || overlay.class.contains("collapsed")
                        || overlay.class.contains("alwaysShowFoldIcons")
                    {
                        r.margin_icon(
                            &overlay.class,
                            center - settings.font.size * 0.7,
                            y + (row_height - settings.font.size * 1.4) * 0.5,
                            settings.font.size * 1.4,
                            0xc5c5c5,
                        );
                    }
                    let hit = settings.font.size * 1.4 * 0.625;
                    self.zones.push((
                        rect(center - hit / 2., y, hit, row_height),
                        Action::FoldGutter(group, line),
                    ));
                } else {
                    r.margin_icon(
                        &overlay.class,
                        b.x + geometry.decoration_left,
                        y,
                        row_height,
                        DIM,
                    );
                }
            }
            if decorations.placeholder[row_index] && to == buf.line_end(line) {
                let x = text_x + layout.point(units.len()) + 3.;
                r.label(rect(x, y, 18., row_height), "⋯", 0x808080, false);
                self.zones.push((
                    rect(
                        x,
                        y,
                        if settings.folding.unfold_after_line {
                            (map.rect.x - x).max(0.)
                        } else {
                            18.
                        },
                        row_height,
                    ),
                    Action::FoldPlaceholder(group, line),
                ));
            }
            if geometry.glyph_width + geometry.number_width > 0. {
                self.zones.push((
                    rect(
                        b.x + geometry.glyph_left,
                        y,
                        geometry.glyph_width + geometry.number_width + f32::EPSILON,
                        row_height,
                    ),
                    Action::MarginRow(group, view_line),
                ));
            }
            r.clip(rect(origin, y, map.rect.x - origin, row_height));
            if settings.indent_guides && !wrapping {
                let step = model
                    .indentation
                    .indent_size
                    .unwrap_or(model.indentation.tab_size)
                    .max(1);
                let indent_cols =
                    effective_indent_cols(buf, line, model.indentation.tab_size.max(1));
                let mut col = step;
                while col < indent_cols {
                    let gx = origin + (col as f32 - v.left as f32) * v.metrics.space;
                    if gx >= origin && gx < map.rect.x {
                        r.fill(rect(gx, y, 1., row_height), 0x2b2d30);
                    }
                    col += step;
                }
            }
            if let Some((word, active_range)) = &occ_word {
                let line_start = buf.line_start(line);
                let line_end = buf.line_end(line);
                let has_sel = !cursors[0].range().is_empty();
                let mut i = 0usize;
                while i + word.len() <= units.len() {
                    if units[i..i + word.len()] == word[..] {
                        let m_start = fragment.model_offset(i);
                        let m_end = fragment.model_offset(i + word.len());
                        let left_ok = m_start == line_start
                            || buf
                                .slice(m_start - 1..m_start)
                                .first()
                                .is_none_or(|&u| !is_word_unit(u));
                        let right_ok = m_end == line_end
                            || buf
                                .slice(m_end..m_end + 1)
                                .first()
                                .is_none_or(|&u| !is_word_unit(u));
                        if left_ok
                            && right_ok
                            && !(has_sel
                                && m_start == active_range.start
                                && m_end == active_range.end)
                        {
                            let xx = layout.point(i);
                            r.fill_rgba(
                                rect(
                                    text_x + xx,
                                    y,
                                    (layout.point(i + word.len()) - xx).max(1.),
                                    row_height,
                                ),
                                0x3a3d4199,
                            );
                        }
                        i += word.len();
                    } else {
                        i += 1;
                    }
                }
            }
            let highlight = |range: std::ops::Range<usize>, color| {
                if range.end > from && range.start < to {
                    let a = fragment.local_offset(range.start);
                    let z = fragment.local_offset(range.end);
                    let xx = layout.point(a);
                    r.fill(
                        rect(text_x + xx, y, (layout.point(z) - xx).max(1.), row_height),
                        color,
                    );
                }
            };
            for decoration in &marks {
                match decoration.options.class() {
                    Some("bracket-match")
                        if decoration.range.end > from && decoration.range.start < to =>
                    {
                        let left = layout.point(fragment.local_offset(decoration.range.start));
                        let right = layout.point(fragment.local_offset(decoration.range.end));
                        r.bracket_box(rect(text_x + left, y, (right - left).max(1.), row_height));
                    }
                    Some("selection-anchor") => {
                        let x =
                            text_x + layout.point(fragment.local_offset(decoration.range.start));
                        r.fill(rect(x, y, 2., row_height), 0x007acc);
                    }
                    Some("findMatch") => highlight(decoration.range.clone(), 0x613214),
                    Some("currentFindMatch") => highlight(decoration.range.clone(), 0x9e6a03),
                    Some("rangeHighlight") => {
                        r.fill(rect(origin, y, map.rect.x - origin, 1.), 0x474747)
                    }
                    Some("findScope") => r.fill(
                        rect(origin, y + row_height - 1., map.rect.x - origin, 1.),
                        0x264f78,
                    ),
                    _ => {}
                }
            }
            for c in cursors {
                highlight(c.range(), 0x264f78);
            }
            if settings.render_whitespace > 0 {
                let show_all = settings.render_whitespace >= 2;
                for (i, &u) in units.iter().enumerate() {
                    if u != 32 && u != 9 {
                        continue;
                    }
                    let pos = fragment.model_offset(i);
                    if !show_all
                        && !cursors.iter().any(|c| {
                            let rg = c.range();
                            !rg.is_empty() && pos >= rg.start && pos < rg.end
                        })
                    {
                        continue;
                    }
                    let x0 = text_x + layout.point(i);
                    let x1 = text_x + layout.point(i + 1);
                    if u == 32 {
                        r.fill(
                            rect((x0 + x1) * 0.5 - 1., y + row_height * 0.5 - 1., 2., 2.),
                            0x505356,
                        );
                    } else {
                        let tw = (x1 - x0 - 4.).max(3.);
                        r.fill(rect(x0 + 2., y + row_height * 0.5, tw, 1.), 0x505356);
                        r.fill(
                            rect(x0 + 2. + tw - 2., y + row_height * 0.5 - 2., 1., 5.),
                            0x505356,
                        );
                    }
                }
            }
            for &i in &layout.controls {
                let a = layout.point(i);
                let z = layout.point(i + 1);
                r.fill(
                    rect(text_x + a.min(z), y, (z - a).abs().max(1.), row_height),
                    0x960000,
                );
            }
            r.draw_layout(&layout.native, text_x, text_y, 0xbfbfbf);
            if let Some(ind) = crate::editor::view_settings::WrapIndicator::for_row(
                settings.wrap_indicator,
                projection.wrap.columns(),
                projection
                    .wrap
                    .measured_half_width()
                    .unwrap_or(v.metrics.half),
                view_line < visible && projection.segment(view_line + 1).line == line,
                row_height,
            ) {
                r.code_glyph(
                    rect(
                        origin + ind.left - v.left as f32 * v.metrics.half,
                        text_y,
                        v.metrics.half * 2.,
                        ind.height,
                    ),
                    0x21a9,
                    0xe3e4e229,
                    &settings.font,
                );
            }
            if active {
                for c in &model.cursors {
                    if c.active >= from
                        && c.active <= to
                        && v.navigation
                            .position(model, v.projection.generation, c.active)
                            .map_or_else(
                                || projection.output(buf.position_at(c.active)).0,
                                |p| p.line,
                            )
                            == view_line
                    {
                        let xx = text_x + layout.point(fragment.local_offset(c.active));
                        if self.caret_visible
                            || self.layout_check.is_some()
                            || self.benchmark.is_some()
                        {
                            r.fill(rect(xx, y, 1.5, row_height), 0xe0e0e0);
                        }
                        if !self.preedit.is_empty() {
                            r.fill(rect(xx, y, 170., 20.), 0x282828);
                            r.label(rect(xx, y, 170., 20.), &self.preedit, FG, false);
                        }
                        if let Some(w) = &self.window {
                            w.set_ime_cursor_area(
                                LogicalPosition::new(xx, y + 18.),
                                LogicalSize::new(2., 20.),
                            );
                        }
                    }
                }
            }
            r.pop();
            self.lines.push(Line {
                row: view_line,
                r: rect(b.x, y, b.w, row_height),
                x: text_x,
                text: fragment,
                len: units.len(),
                group,
                layout,
            });
        }
        if settings.glyph {
            for glyph in &decorations.glyphs {
                let [left, top, width, height] = glyph.rect(
                    geometry,
                    v.margin.required(),
                    base_height,
                    (vertical.top(glyph.row as i64, false) - scroll_y) as f32,
                    vertical.heights.height(glyph.row as i64) as f32,
                );
                r.margin_icon(
                    if glyph.widget {
                        v.margin
                            .widgets
                            .get(&glyph.classes)
                            .map_or("", |w| w.class.as_str())
                    } else {
                        &glyph.classes
                    },
                    b.x + left + (width - 16.) / 2.,
                    body.y + top + (height - 16.) / 2.,
                    16.,
                    FG,
                );
            }
        }
        self.views[group].wrap_scroll_limit = ((max_row_width
            + if settings.wrap_indicator {
                v.metrics.half
            } else {
                0.
            }
            - (map.rect.x - origin - 2.))
            / v.metrics.half)
            .ceil()
            .max(0.) as usize;
        let mc_key = (model.identity, model.version);
        if self.views[group].max_cols_key != mc_key {
            self.views[group].max_cols_key = mc_key;
            self.views[group].max_cols = visible_max_cols;
        } else {
            self.views[group].max_cols = self.views[group].max_cols.max(visible_max_cols);
        }
        let text_w = (map.rect.x - origin).max(1.);
        let h_bar = self.views[group].h_scrollbar(text_w);
        r.minimap(&map, model, &self.tokens);
        if let Some(slider) = map.slider(first, last.saturating_sub(first) + 1) {
            let dragging = matches!(self.drag, Some(Action::Minimap(g, ..)) if g == group);
            let hovered = map.rect.hit(self.mouse.0, self.mouse.1);
            r.fill_rgba(
                slider,
                if dragging {
                    0xbfbfbf66
                } else if hovered {
                    0x79797955
                } else {
                    0x79797933
                },
            );
        }
        let dpi = self
            .layout_check
            .as_ref()
            .map(|l| l.scale)
            .or_else(|| self.window.as_ref().map(Window::scale_factor))
            .unwrap_or(1.);
        let marks = cursors
            .iter()
            .map(|c| (projection.output(buf.position_at(c.active)).0, 0xaeafadb3))
            .collect();
        v.ruler.draw(r, body, dpi, &v.vertical, marks);
        self.zones
            .push((map.rect, Action::Minimap(group, map.first, body.y)));
        r.pop();
        let scrollbar = v.scrollbar(body.h);
        if scrollbar.needed && body.h > 0. {
            let track = rect(b.x + b.w - 14., body.y, 14., body.h);
            self.zones.push((track, Action::Scrollbar(group)));
            let dragging = matches!(self.drag,Some(Action::ScrollDrag(g,..)) if g==group);
            if dragging || track.hit(self.mouse.0, self.mouse.1) {
                r.fill_rgba(
                    rect(
                        track.x,
                        track.y + scrollbar.position as f32,
                        track.w,
                        scrollbar.size as f32,
                    ),
                    if dragging { 0xbfbfbf66 } else { 0x646464b3 },
                );
            }
        }
        if h_bar.needed && text_w > 24. && body.h > 24. {
            let h_track = rect(origin, body.y + body.h - 12., text_w, 12.);
            self.zones.push((h_track, Action::HScrollbar(group)));
            let dragging = matches!(self.drag, Some(Action::HScrollDrag(g, ..)) if g == group);
            let hovered = h_track.hit(self.mouse.0, self.mouse.1);
            r.fill_rgba(
                rect(
                    h_track.x + h_bar.position as f32,
                    h_track.y + 1.,
                    h_bar.size as f32,
                    h_track.h - 2.,
                ),
                if dragging {
                    0xbfbfbf88
                } else if hovered {
                    0x797979b3
                } else {
                    0x64646473
                },
            );
        }
    }
    fn draw_find(&mut self, r: &Renderer) {
        let body = self.panes[self.group];
        let width = (body.w - 12.).clamp(180., 442.);
        let x = body.x + body.w - width - 8.;
        let y = body.y - 19.;
        let height = if self.replace { 94. } else { 64. };
        r.fill(rect(x, y, width, height), 0x252526);
        self.field(
            r,
            rect(x + 5., y + 5., width - 115., 26.),
            Field::Query,
            "Find",
        );
        self.button(
            r,
            rect(x + width - 107., y + 5., 29., 25.),
            "↑",
            Action::Cmd(Cmd::Previous),
            false,
        );
        self.button(
            r,
            rect(x + width - 76., y + 5., 29., 25.),
            "↓",
            Action::Cmd(Cmd::Next),
            false,
        );
        self.button(
            r,
            rect(x + width - 44., y + 5., 32., 25.),
            "×",
            Action::Cmd(Cmd::Find),
            false,
        );
        self.options(r, x + 5., y + 34., true);
        r.label(
            rect(x + 193., y + 37., width - 196., 18.),
            &format!("{} matches", self.hits.len()),
            DIM,
            true,
        );
        if self.replace {
            self.field(
                r,
                rect(x + 5., y + 63., width - 145., 25.),
                Field::Replacement,
                "Replace",
            );
            self.button(
                r,
                rect(x + width - 135., y + 63., 68., 23.),
                "Replace",
                Action::Cmd(Cmd::One),
                false,
            );
            self.button(
                r,
                rect(x + width - 66., y + 63., 60., 23.),
                "All",
                Action::Cmd(Cmd::AllHits),
                false,
            );
        }
    }
}

fn is_word_unit(u: u16) -> bool {
    matches!(u, 48..=57 | 65..=90 | 95 | 97..=122)
        || (u >= 0x80 && char::from_u32(u as u32).is_some_and(|c| c.is_alphanumeric() || c == '_'))
}

fn occurrence_target(
    buf: &crate::editor::piece_tree::PieceTree,
    c: &Cursor,
) -> Option<(Vec<u16>, std::ops::Range<usize>)> {
    let range = c.range();
    if !range.is_empty() {
        let len = range.end - range.start;
        if !(2..=128).contains(&len) {
            return None;
        }
        let line = buf.position_at(range.start).line;
        let ls = buf.line_start(line);
        let le = buf.line_end(line);
        if range.end > le {
            return None;
        }
        let word = buf.slice(range.clone());
        if !word.iter().all(|&u| is_word_unit(u)) {
            return None;
        }
        let left_ok = range.start == ls
            || buf
                .slice(range.start - 1..range.start)
                .first()
                .is_none_or(|&u| !is_word_unit(u));
        let right_ok = range.end == le
            || buf
                .slice(range.end..range.end + 1)
                .first()
                .is_none_or(|&u| !is_word_unit(u));
        return (left_ok && right_ok).then_some((word, range));
    }
    let pos = buf.position_at(c.active);
    let ls = buf.line_start(pos.line);
    let le = buf.line_end(pos.line);
    if le - ls > 10_000 {
        return None;
    }
    let units = buf.slice(ls..le);
    let col = c.active.saturating_sub(ls).min(units.len());
    let anchor = if col < units.len() && is_word_unit(units[col]) {
        col
    } else if col > 0 && is_word_unit(units[col - 1]) {
        col - 1
    } else {
        return None;
    };
    let mut start = anchor;
    while start > 0 && is_word_unit(units[start - 1]) {
        start -= 1;
    }
    let mut end = anchor + 1;
    while end < units.len() && is_word_unit(units[end]) {
        end += 1;
    }
    let len = end - start;
    if !(2..=128).contains(&len) {
        return None;
    }
    let word = units[start..end].to_vec();
    if !word.iter().any(|&u| !(48..=57).contains(&u)) {
        return None;
    }
    Some((word, (ls + start)..(ls + end)))
}

fn leading_indent_cols(
    buf: &crate::editor::piece_tree::PieceTree,
    line: usize,
    tab_size: usize,
) -> Option<usize> {
    let ls = buf.line_start(line);
    let le = buf.line_end(line);
    let units = buf.slice(ls..le.min(ls + 256));
    let mut cols = 0usize;
    for &u in &units {
        match u {
            32 => cols += 1,
            9 => cols += tab_size - (cols % tab_size),
            _ => return Some(cols),
        }
    }
    None
}

fn effective_indent_cols(
    buf: &crate::editor::piece_tree::PieceTree,
    line: usize,
    tab_size: usize,
) -> usize {
    if let Some(cols) = leading_indent_cols(buf, line, tab_size) {
        return cols;
    }
    let total = buf.line_count();
    let mut next = 0usize;
    for l in (line + 1)..=(line + 8).min(total) {
        if let Some(c) = leading_indent_cols(buf, l, tab_size) {
            next = c;
            break;
        }
    }
    if next == 0 {
        return 0;
    }
    let mut prev = 0usize;
    for l in (line.saturating_sub(8).max(1)..line).rev() {
        if let Some(c) = leading_indent_cols(buf, l, tab_size) {
            prev = c;
            break;
        }
    }
    prev.min(next)
}

const BRACKET_PALETTE: [u32; 3] = [0xffd700, 0xda70d6, 0x179fff];
const BRACKET_UNMATCHED: u32 = 0xf44747;

fn bracket_close_for(open: u16) -> u16 {
    match open {
        40 => 41,
        91 => 93,
        123 => 125,
        _ => 0,
    }
}

fn bracket_depth_before(
    buf: &crate::editor::piece_tree::PieceTree,
    tokens: &syntax::Tokens,
    id: u64,
    version: u64,
    first_line: usize,
    json: bool,
) -> Vec<u16> {
    let mut stack = Vec::new();
    for line in 1..first_line {
        let ls = buf.line_start(line);
        let le = buf.line_end(line);
        if le - ls > 20_000 {
            continue;
        }
        let units = buf.slice(ls..le);
        let mut ignored = tokens.ignored_brackets(id, version, line);
        for (i, &u) in units.iter().enumerate() {
            if !matches!(u, 40 | 41 | 91 | 93 | 123 | 125) || (json && matches!(u, 40 | 41)) {
                continue;
            }
            while ignored.first().is_some_and(|r| r.end <= i) {
                ignored = &ignored[1..];
            }
            if ignored.first().is_some_and(|r| r.contains(&i)) {
                continue;
            }
            match u {
                40 | 91 | 123 => stack.push(u),
                41 | 93 | 125 => {
                    if stack.last().is_some_and(|&o| bracket_close_for(o) == u) {
                        stack.pop();
                    }
                }
                _ => {}
            }
        }
    }
    stack
}

fn bracket_colors_for_line(
    units: &[u16],
    mut ignored: &[std::ops::Range<usize>],
    stack: &mut Vec<u16>,
    json: bool,
) -> Vec<(usize, u32)> {
    let mut out = Vec::new();
    for (i, &u) in units.iter().enumerate() {
        if !matches!(u, 40 | 41 | 91 | 93 | 123 | 125) || (json && matches!(u, 40 | 41)) {
            continue;
        }
        while ignored.first().is_some_and(|r| r.end <= i) {
            ignored = &ignored[1..];
        }
        if ignored.first().is_some_and(|r| r.contains(&i)) {
            continue;
        }
        match u {
            40 | 91 | 123 => {
                let color = BRACKET_PALETTE[stack.len() % BRACKET_PALETTE.len()];
                stack.push(u);
                out.push((i, color));
            }
            41 | 93 | 125 => {
                if stack.last().is_some_and(|&o| bracket_close_for(o) == u) {
                    stack.pop();
                    let color = BRACKET_PALETTE[stack.len() % BRACKET_PALETTE.len()];
                    out.push((i, color));
                } else {
                    out.push((i, BRACKET_UNMATCHED));
                }
            }
            _ => {}
        }
    }
    out
}
