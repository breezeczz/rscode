//! Native storage adapter for workbench layout, editorpart.state, and per-editor view mementos.
//! The workspace identity is checked on load; a profile never reads or writes the project folder.
use crate::editor::{
    core::{Position, Selection},
    folding::model::Memento,
    group::{SerializedGroup, SerializedInput},
    layout::SerializedGrid,
    lines_layout::LinesLayout,
    piece_tree::PieceTree,
    view_lines::ViewLines,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub preview_disabled: bool,
    pub column_selection: bool,
    pub side_bar_size: Option<f32>,
    pub panel_size: Option<f32>,
    pub last_workspace: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_workspaces: Vec<PathBuf>,
    pub window: Option<(f32, f32)>,
    pub maximized: bool,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FirstPosition {
    pub line_number: usize,
    pub column: usize,
}
impl FirstPosition {
    pub fn from_offset(b: &PieceTree, offset: usize) -> Self {
        let p = b.position_at(offset);
        Self {
            line_number: p.line,
            column: p.column,
        }
    }
    pub fn offset(&self, b: &PieceTree) -> usize {
        b.valid_cursor_offset(b.offset_at(Position::new(self.line_number, self.column)))
    }
    pub fn capture(b: &PieceTree, view: &ViewLines, layout: &LinesLayout, y: i64) -> (Self, i64) {
        let row = layout.line_at(y).max(1);
        let p = view.input(row as usize, 0, b);
        (
            Self {
                line_number: p.line,
                column: p.column,
            },
            layout.top(row, false) - y,
        )
    }
    pub fn restore(
        &self,
        delta: i64,
        b: &PieceTree,
        view: &ViewLines,
        layout: &LinesLayout,
    ) -> i64 {
        let row = view.output(b.position_at(self.offset(b))).0;
        layout.top(row as i64, false).saturating_sub(delta)
    }
}
#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct EditorView {
    pub selections: Vec<Selection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_position: Option<FirstPosition>,
    pub first_position_delta_top: i64,
    pub top: usize,
    #[serde(default)]
    pub top_delta: i64,
    pub left: usize,
    #[serde(
        skip_serializing,
        deserialize_with = "crate::editor::folding::model::read_mementos"
    )]
    pub folded: Vec<Memento>,
    pub contributions_state: EditorContributions,
    pub word_wrap: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_wrap_override"
    )]
    pub word_wrap_override: Option<Option<bool>>,
}
#[derive(Default, Serialize, Deserialize)]
pub struct EditorContributions {
    #[serde(
        default,
        rename = "editor.contrib.folding",
        skip_serializing_if = "Option::is_none"
    )]
    pub folding: Option<crate::editor::folding::FoldingState>,
}
fn read_wrap_override<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Option<bool>>, D::Error> {
    Ok(Some(Option::<bool>::deserialize(d)?))
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorPart {
    pub serialized_grid: SerializedGrid<SerializedGroup>,
    pub active_group: u64,
    pub most_recent_active_groups: Vec<u64>,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Workspace {
    pub workspace: Option<PathBuf>,
    #[serde(rename = "editorpart.state")]
    pub editor_part: Option<EditorPart>,
    #[serde(rename = "workbench.sideBar.hidden")]
    pub sidebar_hidden: bool,
    #[serde(rename = "workbench.panel.hidden")]
    pub panel_hidden: bool,
    pub viewlet: String,
    pub expanded: Vec<PathBuf>,
    pub explorer_scroll: usize,
    pub editors: BTreeMap<u64, BTreeMap<PathBuf, EditorView>>,
}
mod window_slot;
fn workspace_key(root: Option<&Path>) -> String {
    root.map_or_else(
        || "empty-window".to_string(),
        |p| {
            let path = p.to_string_lossy().to_lowercase();
            let mut hash = 0xcbf29ce484222325u64;
            for b in path.as_bytes() {
                hash = (hash ^ *b as u64).wrapping_mul(0x100000001b3);
            }
            format!("{hash:016x}")
        },
    )
}
pub struct SessionStore {
    slot: Option<window_slot::Slot>,
    pub data_dir: PathBuf,
}
impl SessionStore {
    pub fn new(dir: Option<PathBuf>) -> Option<Self> {
        let data_dir = dir.or_else(|| {
            std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("rsCode"))
        })?;
        Some(Self {
            data_dir,
            slot: None,
        })
    }
    pub fn attach(&mut self, root: Option<&Path>) -> io::Result<PathBuf> {
        let slot = window_slot::Slot::acquire(&self.data_dir, root)?;
        let path = slot.backups.clone();
        self.slot = Some(slot);
        Ok(path)
    }
    pub fn window_count(&self) -> io::Result<usize> {
        self.slot
            .as_ref()
            .map_or(Ok(1), |s| s.window_count(&self.data_dir))
    }
    fn profile_path(&self) -> PathBuf {
        self.data_dir.join("User/globalStorage/layout.json")
    }
    fn workspace_path(&self, root: Option<&Path>) -> PathBuf {
        if let Some(s) = self.slot.as_ref().filter(|s| s.root.as_deref() == root) {
            return s.layout.clone();
        }
        let key = workspace_key(root);
        self.data_dir
            .join("User/workspaceStorage")
            .join(key)
            .join("layout.json")
    }
    pub fn profile(&self) -> Result<Option<Profile>, String> {
        read(&self.profile_path())
    }
    pub fn workspace(&self, root: Option<&Path>) -> Result<Option<Workspace>, String> {
        let state: Option<Workspace> = read(&self.workspace_path(root))?;
        if state
            .as_ref()
            .is_some_and(|s| s.workspace.as_deref() != root)
        {
            return Err("Workspace identity differs".into());
        }
        Ok(state)
    }
    pub fn save(&self, p: &Profile, w: &Workspace) -> Result<(), String> {
        write(&self.workspace_path(w.workspace.as_deref()), w)?;
        write(&self.profile_path(), p)
    }
}
fn read<T: DeserializeOwned>(p: &Path) -> Result<Option<T>, String> {
    match std::fs::read(p) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| format!("{}: {e}", p.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}
fn write<T: Serialize>(p: &Path, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    if std::fs::read(p).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    crate::platform::write_state(p, &bytes).map_err(|e| e.to_string())
}
pub const UNTITLED_ID: &str = "workbench.editors.untitledEditorInput";
pub fn serialize_untitled(n: u64, lang: Option<&str>, encoding: &str) -> SerializedInput {
    let mut v = serde_json::json!({"resourceJSON":{"$mid":1,"path":format!("Untitled-{n}"),"scheme":"untitled"}});
    if let Some(mode) = lang {
        v["modeId"] = mode.into();
    }
    v["encoding"] = encoding.into();
    SerializedInput {
        id: UNTITLED_ID.into(),
        value: v.to_string(),
    }
}
pub fn deserialize_untitled(input: &SerializedInput) -> Option<u64> {
    if input.id != UNTITLED_ID {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(&input.value).ok()?;
    serde_json::from_value::<crate::backup::Resource>(v["resourceJSON"].clone())
        .ok()?
        .untitled_number()
}
const FILE_ID: &str = "workbench.editors.files.fileEditorInput";
pub fn serialize_file(path: &Path) -> Option<SerializedInput> {
    let raw = path.to_str()?;
    let raw = raw.strip_prefix(r"\\?\").unwrap_or(raw).replace('\\', "/");
    let (authority, path) =
        if let Some(unc) = raw.strip_prefix("UNC/").or_else(|| raw.strip_prefix("//")) {
            let (host, rest) = unc.split_once('/')?;
            (Some(host.to_string()), format!("/{rest}"))
        } else {
            (
                None,
                if raw.starts_with('/') {
                    raw
                } else {
                    format!("/{raw}")
                },
            )
        };
    let mut resource = serde_json::json!({"scheme":"file","path":path});
    if let Some(host) = authority {
        resource["authority"] = host.into();
    }
    Some(SerializedInput {
        id: FILE_ID.into(),
        value: serde_json::json!({"resourceJSON":resource}).to_string(),
    })
}
pub fn deserialize_file(input: &SerializedInput) -> Option<PathBuf> {
    if input.id != FILE_ID {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(&input.value).ok()?;
    let u = &v["resourceJSON"];
    if u["scheme"].as_str()? != "file" {
        return None;
    }
    let path = u["path"].as_str()?;
    let p = if let Some(host) = u["authority"].as_str().filter(|s| !s.is_empty()) {
        PathBuf::from(format!("//{host}{path}"))
    } else {
        let path =
            if cfg!(windows) && path.starts_with('/') && path.as_bytes().get(2) == Some(&b':') {
                &path[1..]
            } else {
                path
            };
        PathBuf::from(path)
    };
    p.is_absolute().then_some(p)
}
