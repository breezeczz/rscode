pub mod debounce;
pub mod decoration;
pub mod indent;
pub mod model;
pub mod regions;
pub mod syntax;

use super::piece_tree::PieceTree;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub enabled: bool,
    pub indentation_only: bool,
    pub maximum_regions: usize,
    pub fold_imports: bool,
    pub unfold_after_line: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            indentation_only: false,
            maximum_regions: 5000,
            fold_imports: false,
            unfold_after_line: false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Indent,
    IndentWithMarkers,
    Syntax,
}
impl Provider {
    pub fn for_extension(extension: &str, indentation_only: bool) -> Self {
        let canonical = crate::languages::canonical_id(extension);
        match canonical {
            "json" | "jsonc" if !indentation_only => Self::Syntax,
            "rust" | "json" | "jsonc" => Self::IndentWithMarkers,
            _ => {
                if crate::languages::by_id(canonical)
                    .is_some_and(|l| !l.config["folding"]["markers"].is_null())
                {
                    Self::IndentWithMarkers
                } else {
                    Self::Indent
                }
            }
        }
    }
    pub fn id(self) -> &'static str {
        if self == Self::Syntax {
            "syntax"
        } else {
            "indent"
        }
    }
    pub fn compute(self, text: &PieceTree, limit: usize) -> regions::FoldingRegions {
        self.compute_while(text, limit, || true).unwrap()
    }
    pub fn compute_while(
        self,
        text: &PieceTree,
        limit: usize,
        keep: impl Fn() -> bool,
    ) -> Option<regions::FoldingRegions> {
        self.compute_with_tab(text, limit, 4, keep)
    }
    pub fn compute_with_tab(
        self,
        text: &PieceTree,
        limit: usize,
        tab: usize,
        keep: impl Fn() -> bool,
    ) -> Option<regions::FoldingRegions> {
        if self == Self::Syntax {
            return syntax::json_folding_while(text, limit, keep);
        }
        let markers = (self == Self::IndentWithMarkers).then(default_markers);
        indent::compute_while(text, tab, false, markers, limit, keep)
    }
    pub fn compute_for_language(
        self,
        lang: &str,
        text: &PieceTree,
        limit: usize,
        tab: usize,
        keep: impl Fn() -> bool,
    ) -> Option<regions::FoldingRegions> {
        if self == Self::Syntax {
            return syntax::json_folding_while(text, limit, keep);
        }
        let (off_side, lang_markers) = language_folding(lang);
        let markers =
            lang_markers.or_else(|| (self == Self::IndentWithMarkers).then(default_markers));
        indent::compute_while(text, tab, off_side, markers, limit, keep)
    }
}

fn default_markers() -> &'static indent::Markers {
    static MARKERS: OnceLock<indent::Markers> = OnceLock::new();
    MARKERS.get_or_init(|| {
        indent::Markers::compile(r"^\s*//\s*#?region\b", "", r"^\s*//\s*#?endregion\b", "").unwrap()
    })
}

fn language_folding(lang: &str) -> (bool, Option<&'static indent::Markers>) {
    type Entry = (bool, Option<indent::Markers>);
    static CACHE: OnceLock<Vec<OnceLock<Entry>>> = OnceLock::new();
    let Some(info) = crate::languages::by_id(lang) else {
        return (false, None);
    };
    let slots = CACHE.get_or_init(|| {
        (0..crate::languages::all().len())
            .map(|_| OnceLock::new())
            .collect()
    });
    let (off_side, markers) = slots[info.index].get_or_init(|| {
        let folding = &info.config["folding"];
        let off_side = folding["offSide"].as_bool().unwrap_or(false);
        let markers = folding["markers"]["start"]
            .as_str()
            .zip(folding["markers"]["end"].as_str())
            .and_then(|(start, end)| indent::Markers::compile(start, "", end, "").ok());
        (off_side, markers)
    });
    (*off_side, markers.as_ref())
}
/// Shape returned by FoldingController.saveViewState. An empty object is valid for a disabled controller.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FoldingState {
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "model::read_mementos"
    )]
    pub collapsed_regions: Vec<model::Memento>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folded_imports: Option<bool>,
}
impl FoldingState {
    pub fn capture(
        model: &model::FoldingModel,
        text: &PieceTree,
        provider: Option<Provider>,
        imports: bool,
    ) -> Self {
        Self {
            collapsed_regions: model.memento(text),
            line_count: Some(text.line_count()),
            provider: provider.map(|p| p.id().to_owned()),
            folded_imports: Some(imports),
        }
    }
}
