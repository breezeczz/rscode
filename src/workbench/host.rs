use super::*;
use std::time::Duration;
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{CursorIcon, Icon, ResizeDirection};

fn load_window_icon() -> Option<Icon> {
    let mut decoder = png::Decoder::new(include_bytes!("../../assets/app-icon-64.png").as_slice());
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let bytes = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => bytes
            .chunks_exact(3)
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        _ => return None,
    };
    Icon::from_rgba(rgba, info.width, info.height).ok()
}
pub(super) struct Benchmark {
    report: PathBuf,
    start: Instant,
    first: Option<Duration>,
    start_frame: Option<Instant>,
    input: Vec<f64>,
    scroll: Vec<f64>,
    baseline: u64,
    stable: u64,
    step: usize,
}
fn memory() -> u64 {
    use windows_sys::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
        Threading::GetCurrentProcess,
    };
    unsafe {
        let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        m.cb = std::mem::size_of_val(&m) as u32;
        GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, m.cb);
        m.PrivateUsage as u64
    }
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmFlush() -> i32;
}
impl Benchmark {
    pub(super) fn new(report: PathBuf) -> Self {
        Self {
            report,
            start: Instant::now(),
            first: None,
            start_frame: None,
            input: vec![],
            scroll: vec![],
            baseline: memory(),
            stable: 0,
            step: 0,
        }
    }
    fn displayed(&mut self) -> bool {
        unsafe {
            DwmFlush();
        }
        if self.first.is_none() {
            self.first = Some(self.start.elapsed());
            self.stable = memory();
            return false;
        }
        let Some(t) = self.start_frame.take() else {
            return false;
        };
        let ms = t.elapsed().as_secs_f64() * 1000.;
        if self.step <= 60 {
            self.input.push(ms);
        } else {
            self.scroll.push(ms);
        }
        if self.step < 120 {
            return false;
        }
        fn p95(v: &[f64]) -> f64 {
            let mut sorted = v.to_vec();
            sorted.sort_by(f64::total_cmp);
            sorted[(v.len() * 95).div_ceil(100) - 1]
        }
        let report = serde_json::json!({"first_frame_ms":self.first.unwrap().as_secs_f64()*1000.,"input_frame_p95_ms":p95(&self.input),"scroll_frame_p95_ms":p95(&self.scroll),"process_private_first_frame":self.stable,"process_private_after_scroll":memory(),"process_private_before_window":self.baseline,"samples_per_operation":60,"timing":"winit dispatch through Direct2D EndDraw and DwmFlush"});
        if let Err(e) = std::fs::write(&self.report, serde_json::to_vec_pretty(&report).unwrap()) {
            eprintln!("{e}");
        }
        true
    }
}
impl App {
    fn edge(&self) -> Option<ResizeDirection> {
        if self.window.as_ref().is_some_and(|w| w.is_maximized()) {
            return None;
        }
        let (x, y) = self.mouse;
        let (w, h) = self.size;
        match (x < 4., x > w - 4., y < 3., y > h - 4.) {
            (true, _, true, _) => Some(ResizeDirection::NorthWest),
            (_, true, true, _) => Some(ResizeDirection::NorthEast),
            (true, _, _, true) => Some(ResizeDirection::SouthWest),
            (_, true, _, true) => Some(ResizeDirection::SouthEast),
            (true, _, _, _) => Some(ResizeDirection::West),
            (_, true, _, _) => Some(ResizeDirection::East),
            (_, _, true, _) => Some(ResizeDirection::North),
            (_, _, _, true) => Some(ResizeDirection::South),
            _ => None,
        }
    }
    fn cursor_icon(&self, x: f32, y: f32) -> CursorIcon {
        if let Some(dir) = self.edge() {
            return match dir {
                ResizeDirection::NorthWest => CursorIcon::NwResize,
                ResizeDirection::NorthEast => CursorIcon::NeResize,
                ResizeDirection::SouthWest => CursorIcon::SwResize,
                ResizeDirection::SouthEast => CursorIcon::SeResize,
                ResizeDirection::West | ResizeDirection::East => CursorIcon::EwResize,
                ResizeDirection::North | ResizeDirection::South => CursorIcon::NsResize,
            };
        }
        if let Some((_, action)) = self.zones.iter().rev().find(|(r, _)| r.hit(x, y)) {
            return match action {
                Action::Field(_) => CursorIcon::Text,
                Action::SideSash => CursorIcon::EwResize,
                Action::PanelSash => CursorIcon::NsResize,
                Action::GroupSash(sash) => {
                    if sash.axis == grid::Axis::Horizontal {
                        CursorIcon::EwResize
                    } else {
                        CursorIcon::NsResize
                    }
                }
                Action::Title
                | Action::TabEmpty(_)
                | Action::Scrollbar(_)
                | Action::ScrollDrag(..)
                | Action::HScrollbar(_)
                | Action::HScrollDrag(..)
                | Action::Minimap(..)
                | Action::MarginRow(..) => CursorIcon::Default,
                _ => CursorIcon::Pointer,
            };
        }
        if self.lines.iter().any(|l| l.r.hit(x, y)) || self.panes.iter().any(|p| p.hit(x, y)) {
            CursorIcon::Text
        } else {
            CursorIcon::Default
        }
    }
    fn reset_caret_blink(&mut self) {
        self.caret_visible = true;
        if self.layout_check.is_none() && self.benchmark.is_none() {
            self.caret_blink_due = Some(Instant::now() + Duration::from_millis(530));
        }
    }
    fn poll_caret_blink(&mut self, now: Instant) -> Option<Instant> {
        if self.layout_check.is_some()
            || self.benchmark.is_some()
            || !self.window.as_ref().is_some_and(Window::has_focus)
            || self.focus.is_some()
            || self.selecting
        {
            self.caret_visible = true;
            self.caret_blink_due = None;
            return None;
        }
        let due = self.caret_blink_due.unwrap_or_else(|| {
            let next = now + Duration::from_millis(530);
            self.caret_blink_due = Some(next);
            next
        });
        if due > now {
            return Some(due);
        }
        self.caret_visible = !self.caret_visible;
        let next = now + Duration::from_millis(530);
        self.caret_blink_due = Some(next);
        self.redraw();
        Some(next)
    }
}
impl ApplicationHandler<Job> for App {
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        self.retire_advanced_layout();
        if self.pending_search.is_some_and(|at| at <= now) {
            self.project_find();
            self.redraw();
        }
        let next = self
            .poll_brackets(now)
            .into_iter()
            .chain(self.poll_folds(now))
            .chain(self.poll_value_marks(now))
            .chain(self.poll_recovery(now))
            .chain(self.poll_drag_scroll(now))
            .chain(self.poll_auto_save(now))
            .chain(self.poll_caret_blink(now))
            .chain(self.pending_search)
            .min();
        event_loop.set_control_flow(next.map_or(
            winit::event_loop::ControlFlow::Wait,
            winit::event_loop::ControlFlow::WaitUntil,
        ));
    }
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let icon = load_window_icon();
        let attrs = Window::default_attributes()
            .with_title("rsCode")
            .with_window_icon(icon.clone())
            .with_taskbar_icon(icon)
            .with_theme(Some(Theme::Dark))
            .with_decorations(false)
            .with_inner_size(LogicalSize::new(self.size.0, self.size.1))
            .with_maximized(self.start_maximized)
            .with_min_inner_size(LogicalSize::new(590, 350))
            .with_active(self.benchmark.is_none());
        let attrs = if let Some(c) = &self.layout_check {
            attrs
                .with_min_inner_size(winit::dpi::PhysicalSize::new(500, 300))
                .with_inner_size(winit::dpi::PhysicalSize::new(
                    (1100. * c.scale) as u32,
                    (740. * c.scale) as u32,
                ))
        } else {
            attrs
        };
        match event_loop.create_window(attrs) {
            Ok(w) => {
                w.set_ime_allowed(true);
                let dpi = self
                    .layout_check
                    .as_ref()
                    .map_or(w.scale_factor(), |c| c.scale);
                let size = w.inner_size().to_logical::<f32>(dpi);
                self.size = (size.width, size.height);
                if !self.loaded_sidebar_size {
                    self.side_width = (size.width / 4.).min(300.);
                }
                match Renderer::new(&w) {
                    Ok(r) => {
                        self.views[self.group].metrics =
                            r.metrics_for(&self.view_settings(self.id()).font);
                        let sz = w.inner_size();
                        r.resize(sz.width, sz.height, dpi);
                        self.renderer = Some(r)
                    }
                    Err(e) => {
                        rfd::MessageDialog::new()
                            .set_description(e.to_string())
                            .show();
                        event_loop.exit();
                        return;
                    }
                }
                w.request_redraw();
                self.window = Some(w);
            }
            Err(e) => {
                eprintln!("{e}");
                event_loop.exit();
            }
        }
    }
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Job) {
        match event {
            Job::ValueReplacement(v) => self.receive_value(v),
            Job::SelectionRanges(r) => self.receive_selection_ranges(r),
            Job::FsChanged(seq) => self.handle_fs_changed(seq),
            Job::BackupProgress => self.backup_progress(),
            Job::TokenFonts(id, key, runs) => self.receive_fonts(id, key, runs),
            Job::BracketMarks(revision, marks) => self.receive_brackets(revision, marks),
            Job::Measured(key, ticket, result) => self.receive_measured(key, ticket, result),
            Job::Wrapped(key, index) => self.receive_wrap(key, index),
            Job::Folds(result) => self.receive_folds(result),
            Job::Find(seq, id, version, res)
                if seq == self.find_seq
                    && id == self.id()
                    && version == self.doc().model.version =>
            {
                match res {
                    Ok(h) => {
                        self.install_hits(h);
                    }
                    Err(e) => self.notice(e),
                }
            }
            Job::Project(seq, res) if seq == self.project_seq => match res {
                Ok(p) => {
                    self.notice(format!("{} files matched", p.files.len()));
                    self.preview = Some(p);
                    self.side_scroll = 0;
                }
                Err(e) => self.notice(e),
            },
            Job::Format(id, version, res) => {
                if let Some(doc) = self.docs.get_mut(id).and_then(Option::as_mut) {
                    let result = res.and_then(|s| apply_result(&mut doc.model, version, s));
                    match result {
                        Ok(()) => {
                            self.track_inactive(id);
                            for v in &mut self.views {
                                if v.doc == id {
                                    v.left = 0;
                                }
                            }
                            if id == self.id() {
                                self.reveal();
                            }
                            self.notice("Formatted document".into());
                            if self.widget {
                                self.find();
                            }
                        }
                        Err(e) => {
                            self.notice(e);
                            self.panel = true;
                        }
                    }
                }
            }
            Job::Bench => {
                if let Some(b) = self.benchmark.as_mut() {
                    if b.start_frame.is_some() {
                        return;
                    }
                    b.step += 1;
                    let step = b.step;
                    b.start_frame = Some(Instant::now());
                    if step <= 60 {
                        if matches!(step, 1 | 21 | 41) {
                            let buffer = &self.doc().model.buffer;
                            let at = if step == 1 {
                                0
                            } else if buffer.line_end(1) >= 1024 * 1024 {
                                if step == 21 {
                                    buffer.line_end(1) / 2
                                } else {
                                    buffer.line_end(1) - 1
                                }
                            } else if step == 21 {
                                buffer.len() / 2
                            } else {
                                buffer.len().saturating_sub(1)
                            };
                            self.model().select(at, at);
                        }
                        if step % 2 == 1 {
                            self.put("x", false);
                        } else {
                            self.model().undo();
                            self.changed();
                        }
                    } else if let Some(body) = self.panes.first() {
                        self.mouse = (body.x + 110., body.y + 15.);
                        self.scroll(0., if step % 20 < 10 { -1. } else { 1. });
                    }
                }
            }
            _ => return,
        }
        self.validate_closed_pairs();
        self.observe_smart_selections();
        if self.close {
            event_loop.exit();
        }
        self.redraw();
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let checkpoint = match &event {
            WindowEvent::CursorMoved { .. } => {
                self.selecting || self.drag.is_some() || self.column_drag
            }
            WindowEvent::KeyboardInput { .. }
            | WindowEvent::Ime(_)
            | WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::Resized(_)
            | WindowEvent::DroppedFile(_) => true,
            _ => false,
        };
        if checkpoint {
            self.schedule_checkpoint(Instant::now());
        }
        let Some(w) = self.window.as_ref() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                self.close = self.finish_window(crate::backup::tracker::Shutdown::Close);
            }
            WindowEvent::DroppedFile(p) => {
                if p.is_dir() {
                    self.folder(p)
                } else if let Err(e) = self.open_with(&p, true) {
                    self.notice(e);
                }
            }
            WindowEvent::Resized(size) => {
                let scale = self
                    .layout_check
                    .as_ref()
                    .map_or(w.scale_factor(), |c| c.scale);
                let logical = size.to_logical::<f32>(scale);
                self.size = (logical.width, logical.height);
                if let Some(r) = &self.renderer {
                    r.resize(size.width, size.height, scale);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let sz = w.inner_size();
                if let Some(r) = &self.renderer {
                    r.resize(sz.width, sz.height, scale_factor);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some(r) = self.renderer.take() {
                    self.paint(&r);
                    if r.end().is_ok() {
                        self.renderer = Some(r)
                    } else if let Some(w) = &self.window {
                        self.renderer = Renderer::new(w).ok();
                    }
                }
                if self.check_layout() {
                    event_loop.exit();
                    return;
                }
                if let Some(b) = self.benchmark.as_mut() {
                    if b.displayed() {
                        event_loop.exit();
                    } else {
                        let _ = self.proxy.send_event(Job::Bench);
                    }
                }
                return;
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                self.reset_caret_blink();
                self.keyboard(event);
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::Ime(Ime::Commit(s)) => {
                self.reset_caret_blink();
                self.preedit.clear();
                self.commit_text(&s);
            }
            WindowEvent::Ime(Ime::Preedit(s, _)) => self.preedit = s,
            WindowEvent::Ime(Ime::Disabled) => self.preedit.clear(),
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.pointer(p.x, p.y);
                let icon = self.cursor_icon(p.x, p.y);
                if let Some(w) = &self.window {
                    w.set_cursor(icon);
                }
            }
            WindowEvent::MouseInput {
                state,
                button: button @ (MouseButton::Left | MouseButton::Middle | MouseButton::Right),
                ..
            } => {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                if let Some((hwnd, x, y)) = self.click.take() {
                    if matches!(w.window_handle().map(|h|h.as_raw()),Ok(RawWindowHandle::Win32(h)) if h.hwnd.get()==hwnd)
                    {
                        let scale = w.scale_factor() as f32;
                        self.mouse = (x as f32 / scale, y as f32 / scale);
                    }
                }
                if state == ElementState::Pressed {
                    self.reset_caret_blink();
                    if button == MouseButton::Right {
                        self.open_tab_menu();
                        if self.tab_menu.is_none() && !self.open_explorer_menu() {
                            self.open_editor_menu();
                        }
                    } else if button == MouseButton::Middle {
                        if let Some((g, line, icon)) = self.fold_target() {
                            self.arm_fold(g, line, icon, true);
                        } else if !self.middle_tab() {
                            self.column_pointer(false);
                        }
                    } else if let Some(dir) = self.edge() {
                        if let Some(w) = &self.window {
                            let _ = w.drag_resize_window(dir);
                        }
                    } else {
                        self.down();
                    }
                } else {
                    if matches!(button, MouseButton::Left | MouseButton::Middle) {
                        self.release_fold();
                    }
                    if button == MouseButton::Left {
                        self.release_tab_pointer();
                        if let Some(s) = &mut self.line_drag {
                            s.held = false;
                        }
                    }
                    self.drag = None;
                    self.drag_scroll_due = None;
                    self.column_drag = false;
                    self.selecting = false;
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let MouseScrollDelta::PixelDelta(delta) = delta {
                    if self.status_picker.is_none()
                        && self.quick_open.is_none()
                        && !self.mods.shift_key()
                        && delta.y.abs() > delta.x.abs()
                    {
                        if let Some(g) = self
                            .panes
                            .iter()
                            .position(|p| p.hit(self.mouse.0, self.mouse.1))
                        {
                            let v = &mut self.views[g];
                            v.scroll_to_y(
                                v.scroll_y() - (delta.y / w.scale_factor()).round() as i64,
                                self.panes[g].h,
                            );
                            self.redraw();
                            return;
                        }
                    }
                }
                let (x, y) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x, y),
                    MouseScrollDelta::PixelDelta(p) => (p.x as f32 / 40., p.y as f32 / 40.),
                };
                self.scroll(x, y);
            }
            WindowEvent::Focused(true) => {
                self.reload_settings();
                self.reset_caret_blink();
            }
            WindowEvent::Focused(false) => {
                if self.auto_save == explorer::AutoSave::OnWindowChange {
                    self.save_modified_named_docs();
                }
                self.caret_visible = true;
                self.caret_blink_due = None;
                self.indent_picker = None;
                self.status_picker = None;
                if self.focus == Some(Field::StatusPicker) {
                    self.focus = None;
                }
                self.quick_open = None;
                if self.focus == Some(Field::QuickOpen) {
                    self.focus = None;
                }
                self.explorer_menu = None;
                self.editor_menu = None;
                self.line_drag = None;
                self.fold_press = None;
                self.pref_menu = None;
                self.tab_drag = None;
                self.tab_menu = None;
                self.column_drag = false;
                self.drag = None;
                self.drag_scroll_due = None;
                self.multi = None;
                self.selecting = false;
                self.mods = ModifiersState::empty();
            }
            _ => return,
        }
        self.validate_closed_pairs();
        self.observe_smart_selections();
        if self.close {
            event_loop.exit();
        }
        self.redraw();
    }
}
