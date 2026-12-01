use super::*;
use crate::editor::commands::multicursor::{self, Action, Context, Find, Session};
pub(super) struct SavedSession {
    identity: u64,
    version: u64,
    group: u64,
    cursors: Vec<Cursor>,
    session: Session,
    widget_search: bool,
}
impl App {
    pub(super) fn multi_command(&mut self, action: Action) {
        let doc = self.doc();
        let id = self.id();
        let uid = self.views[self.group].tabs.id;
        let find = Find {
            shown: self.widget,
            query: self.fields[&Field::Query].s.clone(),
            case: self.opts.case,
            whole: self.opts.word,
            regex: self.opts.regex,
            scope: self
                .selection_scope
                .as_ref()
                .map(|r| vec![[r.start, r.end]]),
        };
        let focused = self.focus.is_none() || self.focus == Some(Field::Palette);
        let widget_search = !focused && find.shown && !find.query.is_empty();
        let keep = self.multi.as_ref().is_some_and(|s| {
            s.identity == doc.model.identity
                && s.version == doc.model.version
                && s.group == uid
                && s.cursors == doc.model.cursors
                && (!widget_search || s.widget_search)
        });
        let mut session = self.multi.take().filter(|_| keep).map(|s| s.session);
        let rows = self.views[self.group].projection.lines.clone();
        let ctx = Context {
            find: &find,
            focused,
            mode: "findOptions",
            logical_line: true,
            rows: &rows,
        };
        let m = &mut self.docs[id].as_mut().unwrap().model;
        if let Err(e) = multicursor::run(m, action, &mut session, &ctx) {
            self.notice(e);
            return;
        }
        if let Some(s) = session {
            if self.fields[&Field::Query].s != s.query {
                self.fields
                    .get_mut(&Field::Query)
                    .unwrap()
                    .set(s.query.clone());
            }
            self.multi = Some(SavedSession {
                identity: m.identity,
                version: m.version,
                group: uid,
                cursors: m.cursors.clone(),
                session: s,
                widget_search,
            });
        }
        let offset = if matches!(
            action,
            Action::FocusNext
                | Action::FocusPrevious
                | Action::SelectHighlights
                | Action::ChangeAll
        ) {
            m.cursors[0].active
        } else {
            m.cursors.last().unwrap().active
        };
        self.reveal_at(offset);
    }
}
