mod advanced_wrap;
mod bracket_matching;
mod edit_pairs;
mod explorer;
mod find_decorations;
mod folding;
mod indentation;
mod layout_check;
mod quick_open;
mod tab_drag;
mod tabs;
mod token_fonts;
mod vertical;
use crate::editor::folding::model::FoldCommand;
mod clipboard;
mod columns;
mod margins;
mod minimap;
mod multi;
mod navigation;
mod overview;
mod preferences;
mod projection;
mod recovery;
mod renderer;
mod save;
mod session_state;
mod smart_select;
mod status;
mod syntax;
mod value_replace;
pub use layout_check::CheckOptions;
mod grid;
use grid::GridLayout;
mod host;
mod input;
mod paint;
use crate::{
    editor::{
        format::{apply_result, FormatResult},
        model::{Cursor, TextModel},
        search::{edit_for, Hit, Search, SearchOptions},
    },
    platform::{format_document, Document},
    workspace_search::{self, OpenBuffers, Preview},
};
use host::Benchmark;
use renderer::{Rect, Renderer};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::Instant,
};
use unicode_segmentation::UnicodeSegmentation;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize},
    event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    keyboard::ModifiersState,
    window::{Theme, Window, WindowId},
};
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Explorer,
    Search,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Field {
    Line,
    Query,
    Replacement,
    Include,
    Exclude,
    Palette,
    StatusPicker,
    QuickOpen,
}
#[derive(Default)]
struct Input {
    s: String,
    at: usize,
    anchor: usize,
}
impl Input {
    fn select_all(&mut self) {
        self.anchor = 0;
        self.at = self.s.len();
    }
    fn set(&mut self, s: String) {
        self.s = s;
        self.at = self.s.len();
        self.anchor = 0;
    }
    fn range(&self) -> std::ops::Range<usize> {
        self.at.min(self.anchor)..self.at.max(self.anchor)
    }
    fn put(&mut self, text: &str) {
        let r = self.range();
        self.at = r.start + text.len();
        self.anchor = self.at;
        self.s.replace_range(r, text);
    }
    fn step(&self, right: bool) -> usize {
        if right {
            self.s[self.at..]
                .graphemes(true)
                .next()
                .map_or(self.at, |s| self.at + s.len())
        } else {
            self.s[..self.at]
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i)
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cmd {
    OpenSettings(bool),
    FontZoom(i8),
    Tabs(tabs::TabCommand),
    Bracket(crate::editor::brackets::Action),
    Column(crate::editor::column_selection::Action),
    ToggleColumn,
    Anchor(crate::editor::commands::anchor::Action),
    Comment(crate::editor::commands::comment::Action),
    Navigate(navigation::Motion, bool),
    WordEdit(crate::editor::commands::word::WordAction),
    Line(crate::editor::commands::LineAction),
    IndentEdit(crate::editor::commands::indentation::Action),
    IndentSize(crate::editor::indentation::PickMode),
    StatusPicker(status::StatusKind),
    DetectIndent,
    Delete(bool),
    ValueReplace(bool),
    SmartSelect(bool),
    ToggleWrap,
    Folding(FoldCommand),
    GoLine,
    SelectLine,
    Multi(crate::editor::commands::multicursor::Action),
    New,
    Open,
    Folder,
    Save,
    SaveAs,
    SaveAll(save::SaveScope),
    SaveWithoutFormatting,
    Close,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    All,
    Find,
    Replace,
    ProjectFind,
    ProjectReplace,
    Next,
    Previous,
    One,
    AllHits,
    Format,
    Sidebar,
    Output,
    Split,
    SplitDown,
    SplitLeft,
    SplitUp,
    Palette,
    QuickOpen,
    OpenRecent,
    Explorer,
    ExplorerNewFile,
    ExplorerNewFolder,
    ExplorerRefresh,
    MatchCase,
    Word,
    Regex,
    Preserve,
    SelectionOnly,
    Run,
    Apply,
    Details,
    Minimize,
    Maximize,
    Exit,
}
static COMMANDS: std::sync::LazyLock<Vec<(Cmd, &'static str, &'static str)>> =
    std::sync::LazyLock::new(|| {
        let mut commands = BASE_COMMANDS.to_vec();
        commands.extend([
            (
                Cmd::FontZoom(1),
                "Increase Editor Font Size",
                "editor.action.fontZoomIn",
            ),
            (
                Cmd::FontZoom(-1),
                "Decrease Editor Font Size",
                "editor.action.fontZoomOut",
            ),
            (
                Cmd::FontZoom(0),
                "Reset Editor Font Size",
                "editor.action.fontZoomReset",
            ),
        ]);
        commands.push((
            Cmd::OpenSettings(false),
            "Preferences: Open User Settings (JSON)",
            "workbench.action.openSettingsJson",
        ));
        commands.push((
            Cmd::OpenSettings(true),
            "Preferences: Open Workspace Settings (JSON)",
            "workbench.action.openWorkspaceSettingsFile",
        ));
        commands.extend(
            tabs::COMMANDS
                .iter()
                .map(|&(a, l, id)| (Cmd::Tabs(a), l, id)),
        );
        commands.extend(
            crate::editor::commands::ACTIONS
                .iter()
                .map(|&(a, label, id)| (Cmd::Line(a), label, id)),
        );
        commands.extend(
            crate::editor::commands::word::ACTIONS
                .iter()
                .map(|&(a, l, id)| (Cmd::WordEdit(a), l, id)),
        );
        commands.extend(
            crate::editor::commands::multicursor::ACTIONS
                .iter()
                .map(|&(a, l, id)| (Cmd::Multi(a), l, id)),
        );
        commands.extend(
            navigation::COMMANDS
                .iter()
                .map(|&(m, select, l, id)| (Cmd::Navigate(m, select), l, id)),
        );
        commands.extend(
            crate::editor::commands::comment::ACTIONS
                .iter()
                .map(|&(a, l, id)| (Cmd::Comment(a), l, id)),
        );
        commands.extend(
            crate::editor::brackets::ACTIONS
                .iter()
                .map(|&(a, l, id)| (Cmd::Bracket(a), l, id)),
        );
        commands.extend(
            crate::editor::commands::anchor::ACTIONS
                .iter()
                .map(|&(a, l, id)| (Cmd::Anchor(a), l, id)),
        );
        commands.extend(
            crate::editor::column_selection::ACTIONS
                .iter()
                .map(|&(a, l, id)| (Cmd::Column(a), l, id)),
        );
        commands
    });
fn palette_commands(
    query: &str,
    folding_enabled: bool,
) -> impl Iterator<Item = &'static (Cmd, &'static str, &'static str)> + '_ {
    let query = if query == "editor.action.smartselect.grow" {
        "editor.action.smartselect.expand"
    } else {
        query
    };
    let exact = COMMANDS
        .iter()
        .filter(move |(_, _, id)| id.eq_ignore_ascii_case(query));
    let partial = COMMANDS.iter().filter(move |(_, label, id)| {
        !id.eq_ignore_ascii_case(query)
            && (label.to_lowercase().contains(query) || id.to_lowercase().contains(query))
    });
    exact
        .chain(partial)
        .filter(move |(cmd, _, _)| folding_enabled || !matches!(cmd, Cmd::Folding(_)))
}
pub fn command_ids() -> Vec<&'static str> {
    let mut ids: Vec<_> = COMMANDS.iter().map(|c| c.2).collect();
    ids.push("editor.action.smartSelect.grow");
    ids.sort_unstable();
    ids
}
const BASE_COMMANDS: &[(Cmd, &str, &str)] = &[
    (
        Cmd::ToggleColumn,
        "Column Selection Mode",
        "editor.action.toggleColumnSelection",
    ),
    (Cmd::Cut, "Cut", "editor.action.clipboardCutAction"),
    (Cmd::Copy, "Copy", "editor.action.clipboardCopyAction"),
    (Cmd::Paste, "Paste", "editor.action.clipboardPasteAction"),
    (Cmd::All, "Select All", "editor.action.selectAll"),
    (Cmd::Next, "Find Next", "editor.action.nextMatchFindAction"),
    (
        Cmd::Previous,
        "Find Previous",
        "editor.action.previousMatchFindAction",
    ),
    (Cmd::One, "Replace One", "editor.action.replaceOne"),
    (Cmd::AllHits, "Replace All", "editor.action.replaceAll"),
    (
        Cmd::MatchCase,
        "Toggle Find Match Case",
        "toggleFindCaseSensitive",
    ),
    (Cmd::Word, "Toggle Find Whole Word", "toggleFindWholeWord"),
    (Cmd::Regex, "Toggle Find Regex", "toggleFindRegex"),
    (Cmd::Preserve, "Toggle Preserve Case", "togglePreserveCase"),
    (
        Cmd::SelectionOnly,
        "Toggle Find in Selection",
        "toggleFindInSelection",
    ),
    (
        Cmd::ToggleWrap,
        "View: Toggle Word Wrap",
        "editor.action.toggleWordWrap",
    ),
    (
        Cmd::SmartSelect(true),
        "Expand Selection",
        "editor.action.smartSelect.expand",
    ),
    (
        Cmd::SmartSelect(false),
        "Shrink Selection",
        "editor.action.smartSelect.shrink",
    ),
    (
        Cmd::ValueReplace(false),
        "Replace with Previous Value",
        "editor.action.inPlaceReplace.up",
    ),
    (
        Cmd::ValueReplace(true),
        "Replace with Next Value",
        "editor.action.inPlaceReplace.down",
    ),
    (
        Cmd::IndentEdit(crate::editor::commands::indentation::Action::Tab),
        "Tab",
        "tab",
    ),
    (
        Cmd::IndentEdit(crate::editor::commands::indentation::Action::Outdent),
        "Outdent",
        "outdent",
    ),
    (
        Cmd::IndentEdit(crate::editor::commands::indentation::Action::Enter(true)),
        "Insert Line Break",
        "lineBreakInsert",
    ),
    (
        Cmd::IndentEdit(crate::editor::commands::indentation::Action::Convert(true)),
        "Convert Indentation to Spaces",
        "editor.action.indentationToSpaces",
    ),
    (
        Cmd::IndentEdit(crate::editor::commands::indentation::Action::Convert(false)),
        "Convert Indentation to Tabs",
        "editor.action.indentationToTabs",
    ),
    (
        Cmd::IndentEdit(crate::editor::commands::indentation::Action::Reindent(
            false,
        )),
        "Reindent Lines",
        "editor.action.reindentlines",
    ),
    (
        Cmd::IndentEdit(crate::editor::commands::indentation::Action::Reindent(true)),
        "Reindent Selected Lines",
        "editor.action.reindentselectedlines",
    ),
    (
        Cmd::IndentSize(crate::editor::indentation::PickMode::Spaces),
        "Indent Using Spaces",
        "editor.action.indentUsingSpaces",
    ),
    (
        Cmd::IndentSize(crate::editor::indentation::PickMode::Tabs),
        "Indent Using Tabs",
        "editor.action.indentUsingTabs",
    ),
    (
        Cmd::IndentSize(crate::editor::indentation::PickMode::Display),
        "Change Tab Display Size",
        "editor.action.changeTabDisplaySize",
    ),
    (
        Cmd::StatusPicker(status::StatusKind::Eol),
        "Change End of Line Sequence",
        "workbench.action.editor.changeEOL",
    ),
    (
        Cmd::StatusPicker(status::StatusKind::Encoding),
        "Change File Encoding",
        "workbench.action.editor.changeEncoding",
    ),
    (
        Cmd::StatusPicker(status::StatusKind::Language),
        "Change Language Mode",
        "workbench.action.editor.changeLanguageMode",
    ),
    (
        Cmd::DetectIndent,
        "Detect Indentation from Content",
        "editor.action.detectIndentation",
    ),
    (Cmd::Folding(FoldCommand::Fold), "Fold", "editor.fold"),
    (Cmd::Folding(FoldCommand::Unfold), "Unfold", "editor.unfold"),
    (
        Cmd::Folding(FoldCommand::Toggle),
        "Toggle Fold",
        "editor.toggleFold",
    ),
    (
        Cmd::Folding(FoldCommand::ToggleRecursive),
        "Toggle Fold Recursively",
        "editor.toggleFoldRecursively",
    ),
    (
        Cmd::Folding(FoldCommand::Recursive(true)),
        "Fold Recursively",
        "editor.foldRecursively",
    ),
    (
        Cmd::Folding(FoldCommand::Recursive(false)),
        "Unfold Recursively",
        "editor.unfoldRecursively",
    ),
    (
        Cmd::Folding(FoldCommand::All(true)),
        "Fold All",
        "editor.foldAll",
    ),
    (
        Cmd::Folding(FoldCommand::All(false)),
        "Unfold All",
        "editor.unfoldAll",
    ),
    (
        Cmd::Folding(FoldCommand::Except(true)),
        "Fold All Except Selected",
        "editor.foldAllExcept",
    ),
    (
        Cmd::Folding(FoldCommand::Except(false)),
        "Unfold All Except Selected",
        "editor.unfoldAllExcept",
    ),
    (
        Cmd::Folding(FoldCommand::Comments),
        "Fold All Block Comments",
        "editor.foldAllBlockComments",
    ),
    (
        Cmd::Folding(FoldCommand::Regions(true)),
        "Fold All Regions",
        "editor.foldAllMarkerRegions",
    ),
    (
        Cmd::Folding(FoldCommand::Regions(false)),
        "Unfold All Regions",
        "editor.unfoldAllMarkerRegions",
    ),
    (
        Cmd::Folding(FoldCommand::Parent),
        "Go to Parent Fold",
        "editor.gotoParentFold",
    ),
    (
        Cmd::Folding(FoldCommand::Previous),
        "Go to Previous Fold",
        "editor.gotoPreviousFold",
    ),
    (
        Cmd::Folding(FoldCommand::Next),
        "Go to Next Fold",
        "editor.gotoNextFold",
    ),
    (
        Cmd::Folding(FoldCommand::Create),
        "Create Folding Range from Selection",
        "editor.createFoldingRangeFromSelection",
    ),
    (
        Cmd::Folding(FoldCommand::Remove),
        "Remove Manual Folding Ranges",
        "editor.removeManualFoldingRanges",
    ),
    (
        Cmd::Folding(FoldCommand::Imports),
        "Toggle Import Fold",
        "editor.toggleImportFold",
    ),
    (
        Cmd::Folding(FoldCommand::Level(1)),
        "Fold Level 1",
        "editor.foldLevel1",
    ),
    (
        Cmd::Folding(FoldCommand::Level(2)),
        "Fold Level 2",
        "editor.foldLevel2",
    ),
    (
        Cmd::Folding(FoldCommand::Level(3)),
        "Fold Level 3",
        "editor.foldLevel3",
    ),
    (
        Cmd::Folding(FoldCommand::Level(4)),
        "Fold Level 4",
        "editor.foldLevel4",
    ),
    (
        Cmd::Folding(FoldCommand::Level(5)),
        "Fold Level 5",
        "editor.foldLevel5",
    ),
    (
        Cmd::Folding(FoldCommand::Level(6)),
        "Fold Level 6",
        "editor.foldLevel6",
    ),
    (
        Cmd::Folding(FoldCommand::Level(7)),
        "Fold Level 7",
        "editor.foldLevel7",
    ),
    (
        Cmd::GoLine,
        "Go to Line/Column…",
        "workbench.action.gotoLine",
    ),
    (
        Cmd::SelectLine,
        "Expand Line Selection",
        "expandLineSelection",
    ),
    (
        Cmd::New,
        "File: New Text File",
        "workbench.action.files.newUntitledFile",
    ),
    (
        Cmd::Open,
        "File: Open File…",
        "workbench.action.files.openFile",
    ),
    (
        Cmd::Folder,
        "File: Open Folder…",
        "workbench.action.files.openFolder",
    ),
    (Cmd::Save, "File: Save", "workbench.action.files.save"),
    (
        Cmd::SaveAll(save::SaveScope::All),
        "File: Save All",
        "saveAll",
    ),
    (
        Cmd::SaveAll(save::SaveScope::Group),
        "File: Save All in Group",
        "workbench.files.action.saveAllInGroup",
    ),
    (
        Cmd::SaveAll(save::SaveScope::Files),
        "File: Save Files",
        "workbench.action.files.saveFiles",
    ),
    (
        Cmd::SaveWithoutFormatting,
        "File: Save without Formatting",
        "workbench.action.files.saveWithoutFormatting",
    ),
    (
        Cmd::SaveAs,
        "File: Save As…",
        "workbench.action.files.saveAs",
    ),
    (
        Cmd::Close,
        "View: Close Editor",
        "workbench.action.closeActiveEditor",
    ),
    (Cmd::Delete(false), "Delete Left", "deleteLeft"),
    (Cmd::Delete(true), "Delete Right", "deleteRight"),
    (Cmd::Undo, "Undo", "undo"),
    (Cmd::Redo, "Redo", "redo"),
    (Cmd::Find, "Find", "actions.find"),
    (
        Cmd::Replace,
        "Replace",
        "editor.action.startFindReplaceAction",
    ),
    (
        Cmd::ProjectFind,
        "Search: Find in Files",
        "workbench.action.findInFiles",
    ),
    (
        Cmd::ProjectReplace,
        "Search: Replace in Files",
        "workbench.action.replaceInFiles",
    ),
    (
        Cmd::Format,
        "Format Document",
        "editor.action.formatDocument",
    ),
    (
        Cmd::Split,
        "View: Split Editor Right",
        "workbench.action.splitEditor",
    ),
    (
        Cmd::SplitDown,
        "View: Split Editor Down",
        "workbench.action.splitEditorDown",
    ),
    (
        Cmd::SplitLeft,
        "View: Split Editor Left",
        "workbench.action.splitEditorLeft",
    ),
    (
        Cmd::SplitUp,
        "View: Split Editor Up",
        "workbench.action.splitEditorUp",
    ),
    (
        Cmd::Output,
        "View: Toggle Panel Visibility",
        "workbench.action.togglePanel",
    ),
    (
        Cmd::Sidebar,
        "View: Toggle Primary Side Bar Visibility",
        "workbench.action.toggleSidebarVisibility",
    ),
    (
        Cmd::Explorer,
        "View: Show Explorer",
        "workbench.view.explorer",
    ),
    (Cmd::QuickOpen, "Go to File…", "workbench.action.quickOpen"),
    (
        Cmd::OpenRecent,
        "File: Open Recent…",
        "workbench.action.openRecent",
    ),
    (
        Cmd::ExplorerRefresh,
        "File: Refresh Explorer",
        "workbench.files.action.refreshFilesExplorer",
    ),
];
#[derive(Clone)]
enum Action {
    Cmd(Cmd),
    Field(Field),
    File(PathBuf),
    Tab(usize, usize),
    TabEmpty(usize),
    CloseTab(usize, usize),
    UnstickTab(usize, usize),
    TabContext(usize, usize, tabs::TabCommand),
    Result(usize, usize),
    ApplyResult(usize, Option<usize>),
    Menu(usize),
    Minimap(usize, usize, f32),
    Scrollbar(usize),
    ScrollDrag(usize, f32, f32, crate::editor::scrollbar::Scrollbar),
    HScrollbar(usize),
    HScrollDrag(usize, f32, f32, crate::editor::scrollbar::Scrollbar),
    Title,
    SideSash,
    PanelSash,
    GroupSash(grid::Sash),
    FoldGutter(usize, usize),
    FoldPlaceholder(usize, usize),
    MarginRow(usize, usize),
    PreferenceChoice(usize),
    IndentOptions,
    IndentChoice(usize),
    StatusChoice(usize),
    QuickOpenChoice(usize),
    ExplorerCmd(explorer::ExplorerCmd),
}
struct Line {
    row: usize,
    text: crate::editor::row_text::RowText,
    r: Rect,
    x: f32,
    len: usize,
    group: usize,
    layout: renderer::RowLayout,
}
#[derive(Clone)]
struct View {
    metrics: crate::editor::font::Metrics,
    vertical: vertical::Cache,
    top_delta: i64,
    pref: preferences::PreferenceState,
    closed: crate::editor::commands::pairs::Closed,
    margin: margins::Cache,
    tab_strip: crate::editor::group::tab_strip::TabStrip,
    last_selected_tab: Option<usize>,
    wrap_scroll_limit: usize,
    max_cols: usize,
    max_cols_key: (u64, u64),
    ruler: overview::Cache,
    rectangle: Option<columns::Saved>,
    anchor: crate::editor::commands::anchor::Anchor,
    navigation: navigation::Saved,
    projection: projection::Projection,
    folds: HashMap<usize, folding::ViewFolds>,
    doc: usize,
    top: usize,
    left: usize,
    selections: HashMap<usize, (u64, Vec<Cursor>)>,
    tabs: crate::editor::group::EditorGroup,
    positions: HashMap<usize, (usize, i64, usize)>,
    first_positions: HashMap<usize, vertical::FirstVisible>,
}
impl View {
    fn new(id: usize) -> Self {
        Self {
            doc: id,
            top: 0,
            top_delta: 0,
            vertical: Default::default(),
            metrics: Default::default(),
            left: 0,
            pref: Default::default(),
            closed: Default::default(),
            margin: Default::default(),
            tab_strip: Default::default(),
            last_selected_tab: None,
            wrap_scroll_limit: 0,
            max_cols: 0,
            max_cols_key: (0, 0),
            ruler: Default::default(),
            rectangle: None,
            anchor: Default::default(),
            navigation: Default::default(),
            folds: HashMap::new(),
            projection: Default::default(),
            selections: HashMap::new(),
            tabs: crate::editor::group::EditorGroup::new(id),
            positions: HashMap::new(),
            first_positions: HashMap::new(),
        }
    }
}
enum Job {
    BackupProgress,
    SelectionRanges(smart_select::Computed),
    ValueReplacement(value_replace::Computed),
    TokenFonts(usize, token_fonts::Key, Vec<token_fonts::FontRun>),
    BracketMarks(u64, Vec<crate::editor::brackets::highlights::Mark>),
    Wrapped(
        projection::WrapKey,
        std::sync::Arc<crate::editor::view_lines::WrapIndex>,
    ),
    Measured(
        projection::WrapKey,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
        Result<std::sync::Arc<crate::editor::view_lines::WrapIndex>, String>,
    ),
    Folds(folding::ComputedFolds),
    Bench,
    Find(u64, usize, u64, Result<Vec<Hit>, String>),
    Project(u64, Result<Preview, String>),
    Format(usize, u64, Result<FormatResult, String>),
    FsChanged(u64),
}
pub fn run(
    paths: Vec<PathBuf>,
    report: Option<PathBuf>,
    check: Option<CheckOptions>,
    user_data: Option<PathBuf>,
) -> Result<(), String> {
    use winit::platform::windows::EventLoopBuilderExtWindows;
    let click = std::rc::Rc::new(std::cell::Cell::new(None));
    let mouse = click.clone();
    let mut builder = EventLoop::<Job>::with_user_event();
    builder.with_msg_hook(move |message| {
        // WM_LBUTTONDOWN carries the client coordinates at the instant of the click.
        let msg = unsafe { &*message.cast::<windows_sys::Win32::UI::WindowsAndMessaging::MSG>() };
        if matches!(
            msg.message,
            windows_sys::Win32::UI::WindowsAndMessaging::WM_LBUTTONDOWN
                | windows_sys::Win32::UI::WindowsAndMessaging::WM_LBUTTONUP
                | windows_sys::Win32::UI::WindowsAndMessaging::WM_MBUTTONUP
                | windows_sys::Win32::UI::WindowsAndMessaging::WM_RBUTTONUP
                | windows_sys::Win32::UI::WindowsAndMessaging::WM_MBUTTONDOWN
                | windows_sys::Win32::UI::WindowsAndMessaging::WM_RBUTTONDOWN
        ) {
            mouse.set(Some((
                msg.hwnd as isize,
                msg.lParam as i16,
                (msg.lParam >> 16) as i16,
            )));
        }
        false
    });
    let events = builder.build().map_err(|e| e.to_string())?;
    let mut app = App::new(events.create_proxy());
    app.click = click;
    let persist = report.is_none() && check.is_none();
    if persist {
        app.initialize_session(user_data, &paths);
        if let Some(root) = app.root.clone() {
            app.record_recent_workspace(&root);
            app.sync_fs_watcher();
        }
    }
    app.benchmark = report.map(Benchmark::new);
    for p in paths {
        if p.is_dir() {
            if !persist {
                app.folder(p)
            }
        } else if let Err(e) = app.open(&p) {
            app.notice(e);
        }
    }
    if let Some(c) = check {
        if c.scene == "height-zones" {
            app.zone_capture_sample();
        }
        if c.scene == "height-split" {
            app.command(Cmd::Split);
            if let Some(p) = app.root.as_ref().map(|r| r.join("side.json")) {
                app.open(&p)?;
            }
        }
        if c.scene == "height-zoom" {
            app.command(Cmd::FontZoom(1));
        }
        if c.scene == "height-decor" {
            app.height_capture_sample();
        }
        if c.scene == "advanced-boxes" {
            app.advanced_injection_sample();
        }
        if c.scene == "margins" {
            app.margin_capture_sample();
        }
        if c.scene == "split" {
            app.command(Cmd::Split);
        } else if c.scene == "search" {
            app.command(Cmd::ProjectReplace);
        }
        app.layout_check = Some(layout_check::LayoutCheck {
            scale: c.scale,
            scene: c.scene,
            output: c.output,
            frames: 0,
            before_resize: None,
            paste_trace: None,
        });
    }
    if !persist {
        app.reload_settings();
    }
    events.run_app(&mut app).map_err(|e| e.to_string())
}
struct App {
    recovery: recovery::Recovery,
    font_zoom: i8,
    pref_menu: Option<preferences::PreferenceMenu>,
    indent_picker: Option<indentation::Picker>,
    status_picker: Option<status::Picker>,
    quick_open: Option<quick_open::QuickOpen>,
    workspace_index: Option<(PathBuf, Vec<PathBuf>)>,
    recent_workspaces: Vec<PathBuf>,
    explorer_menu: Option<explorer::ExplorerMenu>,
    editor_menu: Option<(usize, f32, f32)>,
    fs_watcher: Option<explorer::FsWatcher>,
    fs_watch_seq: u64,
    auto_save: explorer::AutoSave,
    auto_save_delay: u64,
    auto_save_due: Option<Instant>,
    caret_visible: bool,
    caret_blink_due: Option<Instant>,
    tab_drag: Option<tab_drag::Drag>,
    preview_disabled: bool,
    column_mode: bool,
    column_drag: bool,
    clipboard: clipboard::NativeClipboard,
    click: std::rc::Rc<std::cell::Cell<Option<(isize, i16, i16)>>>,
    multi: Option<multi::SavedSession>,
    session: Option<rscode::session::SessionStore>,
    group_mru: Vec<u64>,
    loaded_sidebar_size: bool,
    start_maximized: bool,
    layout_check: Option<layout_check::LayoutCheck>,
    advanced_wrap: advanced_wrap::Worker,
    fold_cache: folding::ProviderCache,
    wrapped: HashMap<u64, bool>,
    settings: margins::Settings,
    line_drag: Option<margins::LineDrag>,
    fold_chord: Option<Instant>,
    fold_press: Option<(u64, u64, usize, bool, bool)>,
    bracket_marks: bracket_matching::BracketMarks,
    smart: smart_select::State,
    values: value_replace::State,
    brackets: crate::editor::brackets::Controller,
    tokens: syntax::Tokens,
    fonts: token_fonts::Fonts,
    window: Option<Window>,
    renderer: Option<Renderer>,
    proxy: EventLoopProxy<Job>,
    size: (f32, f32),
    docs: Vec<Option<Document>>,
    views: Vec<View>,
    group: usize,
    root: Option<PathBuf>,
    expanded: HashSet<PathBuf>,
    files: Vec<(PathBuf, usize, bool)>,
    side: Option<Side>,
    last_side: Side,
    side_width: f32,
    side_scroll: usize,
    panel: bool,
    panel_height: f32,
    grid: grid::Node,
    fields: HashMap<Field, Input>,
    focus: Option<Field>,
    widget: bool,
    replace: bool,
    details: bool,
    selection_scope: Option<std::ops::Range<usize>>,
    opts: SearchOptions,
    find_generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
    pending_search: Option<Instant>,
    find_marks: find_decorations::FindDecorations,
    hits: Vec<Hit>,
    find_seq: u64,
    project_seq: u64,
    preview: Option<Preview>,
    palette: bool,
    menu: Option<usize>,
    tab_menu: Option<(usize, usize, f32, f32)>,
    output: Vec<String>,
    status: String,
    part_bounds: HashMap<&'static str, [f32; 4]>,
    zones: Vec<(Rect, Action)>,
    lines: Vec<Line>,
    panes: Vec<Rect>,
    mouse: (f32, f32),
    mods: ModifiersState,
    drag: Option<Action>,
    drag_scroll_due: Option<Instant>,
    selecting: bool,
    preedit: String,
    close: bool,
    last_click: Option<(Instant, f32, f32)>,
    benchmark: Option<Benchmark>,
}
impl App {
    fn new(proxy: EventLoopProxy<Job>) -> Self {
        let fields = [
            Field::Query,
            Field::Replacement,
            Field::Include,
            Field::Exclude,
            Field::Palette,
            Field::Line,
            Field::StatusPicker,
            Field::QuickOpen,
        ]
        .into_iter()
        .map(|f| (f, Input::default()))
        .collect();
        Self {
            click: Default::default(),
            tab_drag: None,
            recovery: Default::default(),
            font_zoom: 0,
            pref_menu: None,
            indent_picker: None,
            status_picker: None,
            quick_open: None,
            workspace_index: None,
            recent_workspaces: vec![],
            explorer_menu: None,
            editor_menu: None,
            fs_watcher: None,
            fs_watch_seq: 0,
            auto_save: explorer::AutoSave::Off,
            auto_save_delay: 1000,
            auto_save_due: None,
            caret_visible: true,
            caret_blink_due: None,
            preview_disabled: false,
            column_mode: false,
            column_drag: false,
            clipboard: Default::default(),
            session: None,
            multi: None,
            group_mru: vec![],
            loaded_sidebar_size: false,
            start_maximized: false,
            layout_check: None,
            advanced_wrap: Default::default(),
            fold_cache: Default::default(),
            wrapped: HashMap::new(),
            settings: Default::default(),
            line_drag: None,
            fold_chord: None,
            fold_press: None,
            bracket_marks: Default::default(),
            smart: Default::default(),
            values: Default::default(),
            brackets: Default::default(),
            tokens: Default::default(),
            fonts: Default::default(),
            window: None,
            renderer: None,
            proxy,
            size: (1100., 760.),
            docs: vec![Some(Document::untitled())],
            views: vec![View::new(0)],
            group: 0,
            root: None,
            expanded: HashSet::new(),
            files: vec![],
            side: Some(Side::Explorer),
            last_side: Side::Explorer,
            side_width: 275.,
            side_scroll: 0,
            panel: false,
            panel_height: 150.,
            grid: grid::Node::Leaf(0),
            fields,
            focus: None,
            widget: false,
            replace: false,
            details: false,
            selection_scope: None,
            opts: SearchOptions::default(),
            find_generation: Default::default(),
            pending_search: None,
            find_marks: Default::default(),
            hits: vec![],
            find_seq: 0,
            project_seq: 0,
            preview: None,
            palette: false,
            menu: None,
            tab_menu: None,
            output: vec![],
            status: String::new(),
            part_bounds: HashMap::new(),
            zones: vec![],
            lines: vec![],
            panes: vec![],
            mouse: (0., 0.),
            mods: ModifiersState::empty(),
            drag: None,
            drag_scroll_due: None,
            selecting: false,
            preedit: String::new(),
            close: false,
            last_click: None,
            benchmark: None,
        }
    }
    fn id(&self) -> usize {
        self.views[self.group].doc
    }
    fn doc(&self) -> &Document {
        self.docs[self.id()].as_ref().unwrap()
    }
    fn model(&mut self) -> &mut TextModel {
        let i = self.id();
        &mut self.docs[i].as_mut().unwrap().model
    }
    fn notice(&mut self, s: String) {
        self.status = s.lines().next().unwrap_or("").into();
        self.output.extend(s.lines().map(String::from));
        if self.output.len() > 200 {
            self.output.drain(..self.output.len() - 200);
        }
    }
    fn redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
    fn name(&self, i: usize) -> String {
        self.docs[i]
            .as_ref()
            .and_then(|d| d.path.as_ref())
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                format!(
                    "Untitled-{}",
                    self.docs[i].as_ref().map_or(1, |d| d.untitled_number)
                )
            })
    }
    fn tab_width(&self, id: usize) -> f32 {
        Self::label_width(&self.name(id))
    }
    fn label_width(name: &str) -> f32 {
        (name.chars().count() as f32 * 7. + 51.).clamp(98., 175.)
    }
    fn new_untitled(&self) -> Document {
        let mut d = Document::untitled();
        d.untitled_number = (1..)
            .find(|n| {
                !self
                    .docs
                    .iter()
                    .flatten()
                    .any(|d| d.path.is_none() && d.untitled_number == *n)
            })
            .unwrap();
        d.model
            .configure_indentation(self.settings.for_file(None).indentation);
        d
    }
    fn add(&mut self, d: Document) {
        self.add_with(d, true);
    }
    fn add_with(&mut self, mut d: Document, pinned: bool) {
        d.model
            .configure_indentation(self.settings.for_file(d.path.as_deref()).indentation);
        let reuse = self.views.len() == 1
            && self.docs.len() == 1
            && self.docs[0]
                .as_ref()
                .is_some_and(|x| x.path.is_none() && x.model.buffer.is_empty() && !x.model.dirty())
            && d.path.is_some();
        let i = if reuse {
            self.docs[0] = Some(d);
            0
        } else {
            self.docs.push(Some(d));
            self.docs.len() - 1
        };
        if reuse && !pinned {
            self.views[self.group]
                .tabs
                .apply(crate::editor::group::Operation::Unpin(i));
        }
        self.route_open(i, pinned);
    }
    fn remember(&mut self) {
        let id = self.id();
        if let Some(d) = &self.docs[id] {
            self.views[self.group]
                .selections
                .insert(id, (d.model.version, d.model.cursors.clone()));
        }
    }
    fn restore(&mut self) {
        let id = self.id();
        if let Some((_, mut saved)) = self.views[self.group].selections.get(&id).cloned() {
            let m = self.model();
            let len = m.buffer.len();
            for c in &mut saved {
                c.anchor = c.anchor.min(len);
                c.active = c.active.min(len);
            }
            m.cursors = saved;
            m.stop_group();
        }
    }
    fn focus_group(&mut self, group: usize) {
        if group != self.group {
            let prev_doc = self.id();
            self.auto_save_doc_on_focus_change(prev_doc);
            self.remember();
            self.group = group;
            let gid = self.views[group].tabs.id;
            self.group_mru.retain(|&id| id != gid);
            self.group_mru.insert(0, gid);
            self.restore();
            self.selection_scope = None;
            self.find_seq += 1;
            self.clear_hits();
            if self.widget {
                self.find();
            }
        }
    }
    fn activate(&mut self, id: usize) {
        self.activate_with(id, false, vec![]);
    }
    fn activate_with(&mut self, id: usize, pinned: bool, inactive: Vec<usize>) {
        let prev = self.id();
        if prev != id {
            self.auto_save_doc_on_focus_change(prev);
        }
        self.open_tab(
            id,
            crate::editor::group::OpenOptions {
                pinned,
                active: true,
                inactive,
                ..Default::default()
            },
        );
    }
    fn open_tab(&mut self, id: usize, mut options: crate::editor::group::OpenOptions) {
        use crate::editor::group::{Event, Operation};
        if self.id() != id {
            self.detach_view_marks(self.group);
        }
        self.remember();
        if let Some(old) = self.views[self.group]
            .tabs
            .preview
            .filter(|&old| self.docs[old].as_ref().is_some_and(|d| d.model.dirty()))
        {
            self.views[self.group].tabs.apply(Operation::Pin(old));
        }
        options.pinned |= self.docs[id].as_ref().unwrap().model.dirty() || self.preview_disabled;
        let v = &mut self.views[self.group];
        let returning = v.positions.contains_key(&id) || v.first_positions.contains_key(&id);
        let (top, delta) = v.saved_top();
        v.positions.insert(v.doc, (top, delta, v.left));
        v.tab_strip.reveal = true;
        v.doc = id;
        let events = v.tabs.apply(Operation::Open(id, options));
        (v.top, v.top_delta, v.left) = v.positions.get(&id).copied().unwrap_or_default();
        for event in events {
            if let Event::Closed { editor, .. } = event {
                self.release_tab(self.group, editor);
            }
        }
        self.restore();
        self.focus = None;
        self.selection_scope = None;
        self.find_seq += 1;
        self.clear_hits();
        if self.widget {
            self.find();
        }
        if !returning {
            self.reveal();
        }
    }
    fn open(&mut self, p: &Path) -> Result<(), String> {
        self.open_with(p, true)
    }
    fn open_with(&mut self, p: &Path, pinned: bool) -> Result<(), String> {
        let p = p.canonicalize().map_err(|e| e.to_string())?;
        if let Some(i) = self
            .docs
            .iter()
            .position(|d| d.as_ref().is_some_and(|d| d.path.as_deref() == Some(&p)))
        {
            self.route_open(i, pinned);
        } else {
            self.add_with(Document::open(&p)?, pinned);
        }
        Ok(())
    }
    fn folder(&mut self, p: PathBuf) {
        if self.session.is_some() {
            self.switch_workspace(p);
            return;
        }
        self.project_seq += 1;
        self.preview = None;
        self.pending_search = None;
        self.root = p.canonicalize().ok();
        if let Some(r) = self.root.clone() {
            self.record_recent_workspace(&r);
        }
        self.expanded.clear();
        self.side_scroll = 0;
        self.refresh_files();
        self.sync_fs_watcher();
    }
    fn refresh_files(&mut self) {
        self.invalidate_workspace_index();
        fn list(
            dir: &Path,
            depth: usize,
            expanded: &HashSet<PathBuf>,
            out: &mut Vec<(PathBuf, usize, bool)>,
        ) {
            let Ok(rd) = std::fs::read_dir(dir) else {
                return;
            };
            let mut items: Vec<_> = rd
                .flatten()
                .filter(|e| e.file_name() != ".git")
                .map(|e| {
                    let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
                    (e.path(), is_dir)
                })
                .collect();
            items.sort_by_cached_key(|(p, d)| {
                (
                    !d,
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase(),
                )
            });
            for (p, d) in items {
                out.push((p.clone(), depth, d));
                if d && expanded.contains(&p) {
                    list(&p, depth + 1, expanded, out);
                }
            }
        }
        self.files.clear();
        if let Some(p) = &self.root {
            list(p, 0, &self.expanded, &mut self.files)
        }
    }
    fn save(&mut self, id: usize, as_new: bool) -> bool {
        let d = self.docs[id].as_ref().unwrap();
        let dest = if as_new || d.path.is_none() {
            rfd::FileDialog::new()
                .set_file_name(self.name(id))
                .save_file()
        } else {
            d.path.clone()
        };
        let Some(path) = dest else { return false };
        let target = path
            .canonicalize()
            .ok()
            .and_then(|p| {
                self.docs
                    .iter()
                    .position(|d| d.as_ref().and_then(|d| d.path.as_deref()) == Some(&p))
            })
            .filter(|&other| other != id);
        if target.is_some_and(|i| self.docs[i].as_ref().is_some_and(Document::modified))
            && rfd::MessageDialog::new()
                .set_title("Save As")
                .set_description(format!(
                    "Replace the unsaved changes in {}?",
                    path.display()
                ))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
        {
            return false;
        }
        self.save_to_path(id, &path, target)
    }
    fn save_to_path(&mut self, id: usize, path: &Path, target: Option<usize>) -> bool {
        self.views[self.group]
            .tabs
            .apply(crate::editor::group::Operation::Pin(id));
        let old_resource = self.docs[id].as_ref().and_then(Document::resource);
        match self.docs[id].as_mut().unwrap().save(path) {
            Ok(()) => {
                let doc = self.docs[id].as_mut().unwrap();
                doc.model
                    .configure_indentation(self.settings.for_doc(doc).indentation);
                self.discard_saved_backup(old_resource);
                if let Some(old) = target {
                    self.combine_saved_tabs(old, id);
                }
                if self.settings_file(self.docs[id].as_ref().and_then(|d| d.path.as_deref())) {
                    self.reload_settings();
                }
                self.notice(format!("Saved {}", self.name(id)));
                self.refresh_files();
                self.schedule_checkpoint(Instant::now());
                true
            }
            Err(e) => {
                self.notice(e);
                self.panel = true;
                false
            }
        }
    }
    fn combine_saved_tabs(&mut self, old: usize, id: usize) {
        let old_resource = self.docs[old].as_ref().and_then(Document::resource);
        self.discard_saved_backup(old_resource);
        for g in 0..self.views.len() {
            if self.views[g].doc == old {
                self.detach_view_marks(g);
            }
        }
        let old_doc = self.docs[old].take().unwrap();
        self.forget_folds(old, old_doc.model.identity);
        self.tokens.forget(old_doc.model.identity);
        self.fonts.forget(old_doc.model.identity);
        self.wrapped.remove(&old_doc.model.identity);
        let m = &self.docs[id].as_ref().unwrap().model;
        for v in &mut self.views {
            if !v.tabs.editors.contains(&old) {
                continue;
            }
            v.tabs.replace_handle(old, id);
            if let Some((_, mut cursors)) = v.selections.remove(&old) {
                for c in &mut cursors {
                    for at in [&mut c.anchor, &mut c.active] {
                        *at = m.buffer.offset_at(old_doc.model.buffer.position_at(*at));
                    }
                }
                v.selections.entry(id).or_insert((m.version, cursors));
            }
            if let Some(mut p) = v.first_positions.remove(&old) {
                p.offset = m
                    .buffer
                    .offset_at(old_doc.model.buffer.position_at(p.offset));
                p.version = m.version;
                v.first_positions.entry(id).or_insert(p);
            }
            if let Some(p) = v.positions.remove(&old) {
                v.positions.entry(id).or_insert(p);
            }
            if v.last_selected_tab == Some(old) {
                v.last_selected_tab = Some(id);
            }
            if v.doc == old {
                v.doc = id;
            }
        }
        self.clear_hits();
        if self.widget {
            self.find();
        }
    }
    fn confirm_close(&mut self, id: usize) -> bool {
        if !self.docs[id].as_ref().is_some_and(Document::modified) {
            return true;
        }
        match rfd::MessageDialog::new()
            .set_title("rsCode")
            .set_description(format!("Save changes to {}?", self.name(id)))
            .set_buttons(rfd::MessageButtons::YesNoCancel)
            .show()
        {
            rfd::MessageDialogResult::Yes => self.save(id, false),
            rfd::MessageDialogResult::No => true,
            _ => false,
        }
    }
    fn detach_view_marks(&mut self, g: usize) {
        let v = &mut self.views[g];
        if let Some(d) = self.docs.get_mut(v.doc).and_then(Option::as_mut) {
            v.closed.clear(&mut d.model);
        }
        self.cancel_view_anchor(g);
    }
    fn cancel_view_anchor(&mut self, g: usize) {
        let v = &mut self.views[g];
        if let Some(m) = self.docs.get_mut(v.doc).and_then(Option::as_mut) {
            v.anchor.run(
                crate::editor::commands::anchor::Action::Cancel,
                &mut m.model,
                v.tabs.id,
            );
        }
    }
    fn release_tab(&mut self, group: usize, id: usize) {
        let v = &mut self.views[group];
        if let Some(d) = self.docs[id].as_mut() {
            d.model.decorations.remove_owner(&d.model.buffer, v.tabs.id);
        }
        v.folds.remove(&id);
        v.positions.remove(&id);
        v.first_positions.remove(&id);
        v.selections.remove(&id);
        if !self.views.iter().any(|v| v.tabs.editors.contains(&id)) {
            if let Some(d) = self.docs[id].take() {
                self.discard_saved_backup(d.resource());
                let identity = d.model.identity;
                self.wrapped.remove(&identity);
                self.forget_folds(id, identity);
                self.tokens.forget(identity);
                self.fonts.forget(identity);
            }
        }
    }
    fn close_doc(&mut self, id: usize) {
        if self.can_close_tab(id) {
            self.close_confirmed(id);
        }
    }
    fn can_close_tab(&mut self, id: usize) -> bool {
        let shared = self
            .views
            .iter()
            .enumerate()
            .any(|(i, v)| i != self.group && v.tabs.editors.contains(&id));
        self.views[self.group].tabs.editors.contains(&id) && (shared || self.confirm_close(id))
    }
    fn close_confirmed(&mut self, id: usize) {
        self.remove_tab(self.group, id, crate::editor::group::CloseContext::Unknown);
    }
    fn remove_tab(&mut self, g: usize, id: usize, context: crate::editor::group::CloseContext) {
        let focused = g == self.group;
        let active_group = self.views[self.group].tabs.id;
        if self.views[g].doc == id {
            self.detach_view_marks(g);
        }
        self.views[g]
            .tabs
            .apply(crate::editor::group::Operation::Close(id, context, true));
        self.release_tab(g, id);
        if let Some(next) = self.views[g].tabs.active() {
            let v = &mut self.views[g];
            if v.doc != next {
                v.tab_strip.reveal = true;
                v.doc = next;
                (v.top, v.top_delta, v.left) = v.positions.get(&next).copied().unwrap_or_default();
                if focused {
                    self.restore();
                }
            }
        } else if self.views.len() > 1 {
            let removed = self.views.remove(g);
            self.group_mru.retain(|&id| id != removed.tabs.id);
            self.grid = self.grid.clone().remove(g).unwrap();
            self.group = self
                .views
                .iter()
                .position(|v| v.tabs.id == active_group)
                .or_else(|| {
                    self.group_mru
                        .iter()
                        .find_map(|id| self.views.iter().position(|v| v.tabs.id == *id))
                })
                .unwrap_or(0);
            if focused {
                self.restore();
            }
        } else {
            self.docs.push(Some(self.new_untitled()));
            self.views[0] = View::new(self.docs.len() - 1);
        }
        if !focused {
            return;
        }
        self.find_seq += 1;
        self.clear_hits();
        self.selection_scope = None;
        if self.widget {
            self.find();
        }
    }
    fn find(&mut self) {
        self.find_seq += 1;
        let generation = self.find_generation.clone();
        generation.store(self.find_seq, std::sync::atomic::Ordering::Relaxed);
        self.clear_hits();
        self.opts.query = self.fields[&Field::Query].s.clone();
        if self.opts.query.is_empty() {
            return;
        }
        let id = self.id();
        let version = self.doc().model.version;
        let buf = self.doc().model.buffer.clone();
        let scope = self.selection_scope.clone().unwrap_or(0..buf.len());
        let scope = scope.start.min(buf.len())..scope.end.min(buf.len());
        let opts = self.opts.clone();
        let seq = self.find_seq;
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let found = Search::compile(&opts).map(|s| {
                s.find_while(&buf, scope, 20000, || {
                    generation.load(std::sync::atomic::Ordering::Relaxed) == seq
                })
            });
            let _ = proxy.send_event(Job::Find(seq, id, version, found));
        });
    }
    fn next(&mut self, back: bool) {
        let cursor = self.doc().model.cursors[0];
        let r = cursor.range();
        let hit = if back {
            self.hits
                .iter()
                .rev()
                .find(|h| h.range.end <= r.start && h.range != r)
                .or(self.hits.last())
        } else {
            self.hits
                .iter()
                .find(|h| h.range.start >= r.end && h.range != r)
                .or(self.hits.first())
        };
        if let Some(hit) = hit {
            let r = hit.range.clone();
            self.model().select(r.start, r.end);
            self.mark_current_hit(r);
            self.reveal();
        }
    }
    fn project_find(&mut self) {
        self.pending_search = None;
        self.project_seq += 1;
        self.preview = None;
        self.opts.query = self.fields[&Field::Query].s.clone();
        let Some(root) = self.root.clone() else {
            self.notice("Open a folder to search in files".into());
            return;
        };
        if self.opts.query.is_empty() {
            return;
        }
        let open: OpenBuffers = self
            .docs
            .iter()
            .flatten()
            .filter_map(|d| {
                Some((
                    d.path.clone()?,
                    (d.model.identity, d.model.version, d.model.buffer.clone()),
                ))
            })
            .collect();
        let (inc, exc) = (
            self.fields[&Field::Include].s.clone(),
            self.fields[&Field::Exclude].s.clone(),
        );
        let seq = self.project_seq;
        let opts = self.opts.clone();
        let proxy = self.proxy.clone();
        self.notice("Searching…".into());
        std::thread::spawn(move || {
            let result = workspace_search::search(&root, opts, &inc, &exc, open);
            let _ = proxy.send_event(Job::Project(seq, result));
        });
    }
    fn replace_project(&mut self, only: Option<(usize, Option<usize>)>) {
        let Some(mut p) = self.preview.take() else {
            return;
        };
        if let Some((fi, hi)) = only {
            let Some(mut file) = p.files.get(fi).cloned() else {
                return;
            };
            if let Some(i) = hi {
                let Some(hit) = file.hits.get(i).cloned() else {
                    return;
                };
                file.hits = vec![hit];
            }
            p.files = vec![file];
            p.truncated = false;
        }
        if p.truncated {
            self.notice("Narrow the search before replacing the truncated results".into());
            return;
        }
        let replacement = self.fields[&Field::Replacement].s.clone();
        let n: usize = p.files.iter().map(|f| f.hits.len()).sum();
        if n == 0 {
            return;
        }
        if only.is_none()
            && rfd::MessageDialog::new()
                .set_title("Replace in Files")
                .set_description(format!(
                    "Replace {n} matches in {} files with {:?}?",
                    p.files.len(),
                    replacement
                ))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
        {
            self.preview = Some(p);
            return;
        }
        let mut changed = 0;
        for f in &p.files {
            let open = self.docs.iter().position(|d| {
                d.as_ref()
                    .is_some_and(|d| d.path.as_deref() == Some(&f.path))
            });
            let result = if let Some(id) = open {
                workspace_search::replace_file(
                    self.docs[id].as_mut().unwrap(),
                    f,
                    &p.options,
                    &replacement,
                )
            } else {
                Document::open(&f.path).and_then(|mut d| {
                    if matches!(f.revision, workspace_search::Revision::Open(..)) {
                        return Err("Buffer was closed since preview".into());
                    }
                    workspace_search::replace_file(&mut d, f, &p.options, &replacement)?;
                    d.save(&f.path)
                })
            };
            match result {
                Ok(()) => {
                    changed += 1;
                    if let Some(id) = open {
                        self.track_inactive(id);
                    }
                }
                Err(e) => {
                    self.notice(format!("{}: {e}", f.path.display()));
                    self.panel = true;
                }
            }
        }
        self.notice(format!("Replaced in {changed} of {} files", p.files.len()));
        self.project_find();
    }
    fn format(&mut self) {
        let id = self.id();
        let doc = self.doc();
        let path = doc.path.clone();
        let ext = doc.language_id().to_owned();
        let buf = doc.model.buffer.clone();
        let indentation = doc.model.indentation;
        let version = doc.model.version;
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let text = buf.text();
            let result = format_document(
                &ext,
                &text,
                path.as_deref(),
                buf.eol,
                indentation.indent(),
                indentation.insert_spaces,
            );
            let _ = proxy.send_event(Job::Format(id, version, result));
        });
    }
    fn track_inactive(&mut self, id: usize) {
        if let Some(ev) = self.docs[id]
            .as_ref()
            .and_then(|d| d.model.last_event.clone())
        {
            self.track_event(id, &ev);
        }
    }
    fn track_event(&mut self, id: usize, ev: &crate::editor::model::ContentChanged) {
        self.schedule_checkpoint(Instant::now());
        self.schedule_auto_save();
        if self.docs[id].as_ref().is_some_and(|d| d.model.dirty()) {
            for v in &mut self.views {
                if v.tabs.preview == Some(id) {
                    v.tabs.apply(crate::editor::group::Operation::Pin(id));
                }
            }
        }
        self.observe_fold_edit(id, ev);
        let shared = self.views.iter().filter(|v| v.doc == id).count() >= 2;
        for (g, view) in self.views.iter_mut().enumerate() {
            if let Some(first) = view
                .first_positions
                .get_mut(&id)
                .filter(|f| f.version + 1 == ev.version)
            {
                let mut cursor = Cursor::at(first.offset);
                ev.track_cursors(std::slice::from_mut(&mut cursor));
                first.offset = cursor.active;
                first.version = ev.version;
            }
            if g == self.group && view.doc == id {
                continue;
            }
            if shared && view.doc == id {
                view.vertical.track_inactive(ev);
            }
            if let Some((version, cursors)) = view.selections.get_mut(&id) {
                if *version + 1 == ev.version {
                    ev.track_cursors(cursors);
                    *version = ev.version;
                }
            }
        }
    }
    fn reveal(&mut self) {
        self.reveal_at(self.doc().model.cursors[0].active);
    }
    fn reveal_at(&mut self, offset: usize) {
        let pos = self.doc().model.buffer.position_at(offset);
        let r = self
            .panes
            .get(self.group)
            .copied()
            .unwrap_or(Rect::new(0., 0., 700., 500.));
        self.reveal_folded_selections();
        self.prepare_projection(self.group, r.w);
        let m = &self.docs[self.views[self.group].doc]
            .as_ref()
            .unwrap()
            .model;
        let v = &mut self.views[self.group];
        v.request_reveal(m, offset);
        let metrics = self.views[self.group].metrics;
        let settings = self.view_settings(self.id());
        let gutter = self.views[self.group].margin.geometry.content_left;
        let width = r.w - gutter - 14. - minimap::width(r.w - gutter, metrics.half) as f32;
        let cols = (width / metrics.half).max(2.) as usize;
        let lines = &self.views[self.group].projection.lines;
        let view = &self.views[self.group];
        let line = view
            .navigation
            .position(
                &self.docs[view.doc].as_ref().unwrap().model,
                view.projection.generation,
                offset,
            )
            .map_or_else(|| lines.output(pos).0, |p| p.line)
            - 1;
        let wrap_width = lines.wrap.columns();
        let wrapped_column = lines.output(pos).1;
        let v = &mut self.views[self.group];
        let column = pos.column - 1;
        let row = line as i64 + 1;
        let y = v.vertical.lines().top(row, false);
        let bottom = v.vertical.lines().bottom(row, false);
        let scroll = v.scroll_y();
        if y < scroll || bottom - y >= r.h as i64 {
            v.set_scroll_y(y, r.h);
        } else if bottom > scroll + r.h as i64 {
            v.set_scroll_y(bottom - r.h as i64, r.h);
        }
        if wrap_width == 0 {
            if column < v.left {
                v.left = column;
            } else if column >= v.left + cols {
                v.left = (column + 2).saturating_sub(cols);
            }
        }
        if let Some(renderer) = &self.renderer {
            let doc = self.docs[v.doc].as_ref().unwrap();
            let model = &doc.model;
            let segment = v.projection.lines.segment(line + 1);
            let data = v.projection.lines.wrap.data(segment.line);
            let fragment = crate::editor::row_text::RowText::visible(
                &model.buffer,
                segment,
                data,
                if wrap_width > 0 { 0 } else { v.left },
                if wrap_width > 0 {
                    wrapped_column + 2
                } else {
                    column - v.left + 2
                },
            );
            let text = fragment.units(&model.buffer, segment.line);
            let caret = fragment.local_offset(offset);
            let marks = model.decorations.query(
                fragment.model_offset(0)..fragment.model_offset(text.len()),
                crate::editor::decoration_store::Filter {
                    owner: v.tabs.id,
                    exclude_font: !settings.allow_variable_fonts,
                    ..Default::default()
                },
            );
            let spans = self.tokens.get(model, doc.language_id(), segment.line);
            if let Ok(layout) = renderer.row_layout(
                &fragment,
                &model.buffer,
                segment.line,
                &text,
                &settings,
                renderer::font_runs(&fragment, spans, &marks, &settings),
            ) {
                let x = layout.point(caret);
                let room = (width - 2.).max(metrics.half);
                if wrap_width > 0 {
                    let px = x + segment.indent as f32 * metrics.space;
                    let left = v.left as f32 * metrics.half;
                    if px < left {
                        v.left = (px / metrics.half).floor().max(0.) as usize;
                    } else if px > left + room {
                        v.left = ((px - room) / metrics.half).ceil() as usize;
                    }
                } else if x > room {
                    v.left += layout.index(x - room).min(caret);
                }
                return;
            }
        }
        if wrap_width > 0 {
            if wrapped_column < v.left {
                v.left = wrapped_column;
            } else if wrapped_column >= v.left + cols {
                v.left = (wrapped_column + 1).saturating_sub(cols);
            }
            v.left = v.left.min(wrap_width.saturating_sub(cols));
        }
    }
    fn changed(&mut self) {
        self.track_inactive(self.id());
        self.reveal();
        if self.widget {
            self.find();
        }
    }
}
