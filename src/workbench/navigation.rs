use super::*;
use crate::editor::{
    core::Position,
    navigation::{Arguments, Context, State},
};
#[derive(Clone, Default)]
pub(super) struct Saved {
    key: (u64, u64, u64),
    states: Vec<State>,
}
impl Saved {
    pub(super) fn replace(&mut self, key: (u64, u64, u64), states: Vec<State>) {
        self.key = key;
        self.states = states;
    }
    pub fn position(&self, m: &TextModel, generation: u64, offset: usize) -> Option<Position> {
        if self.key != (m.identity, m.version, generation) {
            return None;
        }
        self.states
            .iter()
            .find(|s| s.cursor.active == offset && m.cursors.contains(&s.cursor))
            .map(|s| s.view)
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Motion {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    LineStart,
    LineEnd,
    PageUp,
    PageDown,
    Top,
    Bottom,
}
pub(super) const COMMANDS: &[(Motion, bool, &str, &str)] = &[
    (Motion::Left, false, "Cursor Left", "cursorLeft"),
    (Motion::Left, true, "Select Left", "cursorLeftSelect"),
    (Motion::Right, false, "Cursor Right", "cursorRight"),
    (Motion::Right, true, "Select Right", "cursorRightSelect"),
    (Motion::Up, false, "Cursor Up", "cursorUp"),
    (Motion::Up, true, "Select Up", "cursorUpSelect"),
    (Motion::Down, false, "Cursor Down", "cursorDown"),
    (Motion::Down, true, "Select Down", "cursorDownSelect"),
    (Motion::Home, false, "Cursor Home", "cursorHome"),
    (Motion::Home, true, "Select Home", "cursorHomeSelect"),
    (Motion::End, false, "Cursor End", "cursorEnd"),
    (Motion::End, true, "Select End", "cursorEndSelect"),
    (
        Motion::LineStart,
        false,
        "Cursor Line Start",
        "cursorLineStart",
    ),
    (
        Motion::LineStart,
        true,
        "Select Line Start",
        "cursorLineStartSelect",
    ),
    (Motion::LineEnd, false, "Cursor Line End", "cursorLineEnd"),
    (
        Motion::LineEnd,
        true,
        "Select Line End",
        "cursorLineEndSelect",
    ),
    (Motion::PageUp, false, "Cursor Page Up", "cursorPageUp"),
    (Motion::PageUp, true, "Select Page Up", "cursorPageUpSelect"),
    (
        Motion::PageDown,
        false,
        "Cursor Page Down",
        "cursorPageDown",
    ),
    (
        Motion::PageDown,
        true,
        "Select Page Down",
        "cursorPageDownSelect",
    ),
    (Motion::Top, false, "Cursor Top", "cursorTop"),
    (Motion::Top, true, "Select Top", "cursorTopSelect"),
    (Motion::Bottom, false, "Cursor Bottom", "cursorBottom"),
    (Motion::Bottom, true, "Select Bottom", "cursorBottomSelect"),
];
impl App {
    pub(super) fn navigate(&mut self, motion: Motion, select: bool) {
        use Motion::*;
        let group = self.group;
        let pane = self
            .panes
            .get(group)
            .copied()
            .unwrap_or(Rect::new(0., 0., 700., 500.));
        self.ensure_folds(group);
        self.prepare_projection(group, pane.w);
        let rows = self.views[group].page_rows(pane.h);
        let page = rows.saturating_sub(2).max(1);
        let (to, by, n) = match motion {
            Left => ("left", "character", 1),
            Right => ("right", "character", 1),
            Up => ("up", "wrappedLine", 1),
            Down => ("down", "wrappedLine", 1),
            PageUp => ("up", "wrappedLine", page),
            PageDown => ("down", "wrappedLine", page),
            Home => ("home", "", 1),
            End => ("end", "", 1),
            LineStart => ("lineStart", "", 1),
            LineEnd => ("lineEnd", "", 1),
            Top => ("top", "", 1),
            Bottom => ("bottom", "", 1),
        };
        let sticky = self.view_settings(self.views[group].doc).sticky_tab_stops;
        let view = &mut self.views[group];
        let m = &mut self.docs[view.doc].as_mut().unwrap().model;
        let geom = &view.projection.lines;
        let key = (m.identity, m.version, view.projection.generation);
        let mut states = if view.navigation.key == key
            && view
                .navigation
                .states
                .iter()
                .map(|s| s.cursor)
                .eq(m.cursors.iter().copied())
        {
            std::mem::take(&mut view.navigation.states)
        } else {
            m.cursors
                .iter()
                .map(|&c| State::new(&m.buffer, geom, c))
                .collect()
        };
        let ctx = Context {
            buffer: &m.buffer,
            rows: geom,
            first: Position::new(view.top + 1, 1),
            last: Position::new(
                (view.top + 1 + rows).min(geom.total(m.buffer.line_count())),
                1,
            ),
            tab: m.indentation.tab_size,
            sticky_tabs: sticky,
            page,
        };
        ctx.move_states(
            &mut states,
            &Arguments {
                to: to.into(),
                by: by.into(),
                value: n,
                select,
            },
        );
        m.cursors = crate::editor::commands::multicursor::normalize(
            states.iter().map(|s| s.cursor).collect(),
        );
        m.stop_group();
        view.navigation = Saved { key, states };
        self.multi = None;
        self.reveal();
    }
}
