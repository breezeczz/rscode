// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// GlyphMarginWidgets.addWidget, setWidgetPosition and removeWidget.
use super::{core::Range, margin::Lane};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WidgetPosition {
    pub lane: Lane,
    pub z: i32,
    pub range: Range,
}
#[derive(Clone, Debug)]
pub struct Widget {
    pub id: String,
    pub class: String,
    pub position: WidgetPosition,
}
#[derive(Clone, Debug, Default)]
pub struct GlyphWidgets {
    entries: Vec<Widget>,
    pub revision: u64,
}
impl GlyphWidgets {
    pub fn entries(&self) -> &[Widget] {
        &self.entries
    }
    pub fn get(&self, id: &str) -> Option<&Widget> {
        self.entries.iter().find(|w| w.id == id)
    }
    pub fn add(&mut self, widget: Widget) {
        if let Some(old) = self.entries.iter_mut().find(|w| w.id == widget.id) {
            *old = widget;
        } else {
            self.entries.push(widget);
        }
        self.revision += 1;
    }
    pub fn set_position(&mut self, id: &str, position: WidgetPosition) -> bool {
        if let Some(w) = self.entries.iter_mut().find(|w| w.id == id) {
            if w.position != position {
                w.position = position;
                self.revision += 1;
                return true;
            }
        }
        false
    }
    pub fn remove(&mut self, id: &str) -> bool {
        if let Some(i) = self.entries.iter().position(|w| w.id == id) {
            self.entries.remove(i);
            self.revision += 1;
            true
        } else {
            false
        }
    }
}
