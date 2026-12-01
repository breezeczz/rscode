// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// FoldingDecorationProvider.getDecorationOption and FoldingModel.updatePost.
use super::regions::{FoldSource, FoldingRegions};
use crate::editor::{
    core::{Position, Range},
    decoration_store::{Delta, Options},
    piece_tree::PieceTree,
};
use serde_json::json;
use std::sync::{Arc, LazyLock};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Controls {
    Always,
    Never,
    #[default]
    Mouseover,
}
pub fn options(
    controls: Controls,
    highlight: bool,
    collapsed: bool,
    hidden: bool,
    manual: bool,
) -> Arc<Options> {
    static STATES: LazyLock<Vec<Arc<Options>>> = LazyLock::new(|| {
        let mut states = vec![];
        for controls in [Controls::Always, Controls::Never, Controls::Mouseover] {
            for highlight in [false, true] {
                for collapsed in [false, true] {
                    for hidden in [false, true] {
                        for manual in [false, true] {
                            let mut raw = json!({});
                            let name = if hidden {
                                raw["stickiness"] = 1.into();
                                "hidden-range".into()
                            } else {
                                let visual = controls != Controls::Never;
                                raw["isWholeLine"] = true.into();
                                raw["stickiness"] =
                                    if collapsed || !visual || manual { 0 } else { 1 }.into();
                                let name = if !visual {
                                    "no-controls-range".to_owned()
                                } else {
                                    let stem = if collapsed { "collapsed" } else { "expanded" };
                                    let manual_prefix = if manual { "manually-" } else { "" };
                                    let suffix = if collapsed && highlight {
                                        "-highlighted"
                                    } else if !collapsed && controls == Controls::Mouseover {
                                        "-auto-hide"
                                    } else {
                                        ""
                                    };
                                    format!("{manual_prefix}{stem}{suffix}-visual")
                                };
                                if visual {
                                    let prefix = if !collapsed && controls == Controls::Always {
                                        "alwaysShowFoldIcons "
                                    } else {
                                        ""
                                    };
                                    raw["firstLineDecorationClassName"] = format!(
                                        "{prefix}codicon codicon-folding-{}{}",
                                        if manual { "manual-" } else { "" },
                                        if collapsed { "collapsed" } else { "expanded" }
                                    )
                                    .into();
                                }
                                if collapsed || visual {
                                    raw["linesDecorationsTooltip"] = if collapsed {
                                        "Click to expand the range."
                                    } else {
                                        "Click to collapse the range."
                                    }
                                    .into();
                                }
                                if collapsed {
                                    raw["afterContentClassName"] = "inline-folded".into();
                                    if highlight {
                                        raw["className"] = "folded-background".into();
                                        raw["minimap"] = json!({"color":{"id":"editor.foldBackground"},"position":1});
                                    }
                                }
                                name
                            };
                            raw["description"] = format!("folding-{name}-decoration").into();
                            states.push(Arc::new(Options::new(raw)));
                        }
                    }
                }
            }
        }
        states
    });
    let index = (controls as usize) * 16
        + (highlight as usize) * 8
        + (collapsed as usize) * 4
        + (hidden as usize) * 2
        + manual as usize;
    STATES[index].clone()
}
pub fn ranges(
    regions: &FoldingRegions,
    buffer: &PieceTree,
    controls: Controls,
    highlight: bool,
) -> Vec<Delta> {
    let mut last_hidden = 0;
    (0..regions.len())
        .map(|i| {
            let start = regions.start(i);
            let end = regions.end(i);
            let collapsed = regions.collapsed(i);
            let hidden = end <= last_hidden;
            if collapsed {
                last_hidden = last_hidden.max(end);
            }
            let line_end = |n| Position::new(n, buffer.line_end(n) - buffer.line_start(n) + 1);
            Delta {
                range: Range::new(line_end(start), line_end(end)),
                options: options(
                    controls,
                    highlight,
                    collapsed,
                    hidden,
                    regions.source(i) != FoldSource::Provider,
                ),
            }
        })
        .collect()
}
