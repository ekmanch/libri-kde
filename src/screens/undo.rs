//! The Undo toast at the foot of the library and of the plans: what was
//! just done and Undo, for six seconds or until the next one takes its
//! place. A title taken out of a plan or moved to another, a plan
//! finished, a title hidden from Coming soon or from Discover, and an
//! unfollow (2026-12-27). Ctrl+Z is its Undo.

use std::time::{Duration, Instant};

use iced::Element;
use iced::widget::space;

use super::library::panel::{self, Panel};
use super::{Screen, entry, plans, shell};
use crate::app::{App, Message};
use crate::model::PlanItem;
use crate::repo::Operation;
use crate::shared::{self, Edit};
use crate::ui;

/// How long the toast stays.
pub const TOAST_TIME: Duration = Duration::from_secs(6);

/// "Removed The Mummy from Halloween 2026", with Undo.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub text: String,
    pub undo: Undo,
    pub until: Instant,
}

/// What Undo takes back.
#[derive(Debug, Clone, PartialEq)]
pub enum Undo {
    /// An item taken out of `plan`: as it was, and the entry whose item
    /// it stood after (none: first). `moved_to` is the plan it moved to,
    /// which Undo takes it out of again; none after a removal.
    PlanItem {
        plan: String,
        item: PlanItem,
        after: Option<String>,
        moved_to: Option<String>,
    },
    /// A plan just finished, by its id.
    Finished(String),
    /// A change of `settings.json`: the edit that takes it back, and the
    /// name its summary goes by.
    Setting { edit: Edit, name: Option<String> },
}

/// Shows `text` with Undo, in the place of the toast there is.
pub fn show(app: &mut App, text: String, undo: Undo) {
    app.toast = Some(Toast {
        text,
        undo,
        until: app.now + TOAST_TIME,
    });
}

/// Takes the toast away once it has had its time.
pub fn settle(app: &mut App, now: Instant) {
    if app.toast.as_ref().is_some_and(|toast| now >= toast.until) {
        app.toast = None;
    }
}

/// Whether the toast is on screen, so Ctrl+Z is its Undo.
pub fn is_shown(app: &App) -> bool {
    app.toast.is_some() && matches!(app.screen, Screen::Library | Screen::Plans)
}

/// The toast's Undo.
pub fn undo(app: &mut App) {
    let Some(toast) = app.toast.take() else {
        return;
    };
    match toast.undo {
        Undo::PlanItem {
            plan,
            item,
            after,
            moved_to,
        } => plans::put_back(app, plan, item, after, moved_to),
        Undo::Finished(plan) => app.apply(Operation::SetPlanFinished {
            plan,
            finished: None,
        }),
        Undo::Setting { edit, name } => {
            let summary = shared::summary(&edit, name.as_deref(), &app.shared.settings);
            app.change_shared(edit, summary);
        }
    }
}

/// The toast in the middle of the screen's list (beside the pinned
/// panel, not under it), its words cut short where there is no room.
pub fn view(app: &App) -> Element<'_, Message> {
    let Some(toast) = app.toast.as_ref().filter(|_| is_shown(app)) else {
        return space().into();
    };
    let whole = shell::content_width(app, 0.0);
    let content = match app.screen {
        Screen::Plans if app.plans.plan_id().is_some() => plans::list_width(app),
        Screen::Library if panel::panel(app) == Panel::Pinned => whole - entry::details::WIDTH,
        _ => whole,
    };
    ui::toast(
        &toast.text,
        ("Undo", Message::Undo),
        None,
        (shell::SIDEBAR_WIDTH, content, whole - content),
        &app.tokens(),
    )
}
