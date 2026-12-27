//! The right-click menu on a title, a series or an artist (mockup
//! revision of 2026-11-17), in every view of the lists and on Home. It
//! opens at the pointer without selecting or opening what is under it,
//! and every item runs an action the app already has: the menu is one
//! more way to reach them. The Menu key or Shift+F10 opens it for the
//! selected title.
//!
//! On Coming soon a title of the library has the same menu, and one that
//! Discover found has its own (mockup revision of 2026-11-19): Preview,
//! Add to library, View cover, Unfollow and Not interested. Unfollow names the follow
//! the title was found for, or opens a submenu when there are several,
//! and writes the same setting as the Following window.
//!
//! A row of a plan page has the title's menu too (2026-12-22), under the
//! plan's own section or, for a title outside the plan, "Add to <plan>";
//! the plan screen draws this same layer over itself. A plan in All plans
//! has a menu of its own (2026-12-27): Open, Edit plan, Finish plan (or
//! Reopen plan) and Delete plan.
//!
//! A wanted title that is out has "Hide from Coming soon" in its menu on
//! Coming soon and in Home's Coming soon.

use iced::{Element, Point, Task};

use super::{Message, MusicTab, OpenSeries};
use crate::app::{App, Message as AppMessage};
use crate::browse;
use crate::follows::{self, Kind};
use crate::model::{Entry, EntryStatus, MediaType, Series};
use crate::music;
use crate::screens::{entry, following, plans};
use crate::ui::context::{self, Layer, RowLook};

fn msg(message: Message) -> AppMessage {
    AppMessage::Library(message)
}

/// What a menu is open on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Entry(String),
    Series {
        media: MediaType,
        name: String,
    },
    Artist(String),
    /// A title Discover found, by its key.
    Found(String),
    /// A later part of a season on the Coming soon page, by its key
    /// ("id#season.part"): the title's own menu, with Not interested
    /// (or Restore).
    Part(String),
    /// A wanted title that is out, on Coming soon or in Home's Coming
    /// soon, by its row's key (the entry's id, "id#season" or
    /// "id#season.part"): the title's own menu, with Hide from Coming
    /// soon.
    Out(String),
    /// A plan in All plans, by its id.
    Plan(String),
    /// A row of Home's Just released, by its item key (the entry's id,
    /// or "id#season"): the title's own menu, with Dismiss and Dismiss
    /// all.
    Released(String),
    /// A row of a plan page, on This plan or All: the title's own menu
    /// under the plan's section (the tick, Rewatch, the plan note, the
    /// dates, Move to plan, Remove from this plan), or under "Add to
    /// <plan>" for a title All lists from outside the plan.
    PlanRow {
        plan: String,
        entry: String,
    },
}

impl Target {
    /// The entry the menu is for: a title's own, or the one a Just
    /// released row names.
    pub fn entry_id(&self) -> Option<&str> {
        match self {
            Target::Entry(id) | Target::PlanRow { entry: id, .. } => Some(id),
            Target::Released(key) | Target::Part(key) | Target::Out(key) => {
                Some(key.split('#').next().unwrap_or(key))
            }
            _ => None,
        }
    }
}

/// The rows that open a submenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sub {
    Status,
    Plan,
    /// The follows a found title can be unfollowed by.
    Unfollow,
    /// The other plans a plan's item can move to.
    Move,
}

impl Sub {
    /// Whether the pointer over its row opens the submenu, without a
    /// click (the mockup's Unfollow).
    pub fn opens_on_hover(self) -> bool {
        self == Sub::Unfollow
    }
}

/// The open menu: what it is for, where the pointer was (in the window)
/// and the submenu open beside it.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub target: Target,
    pub at: Point,
    pub sub: Option<Sub>,
}

/// Where the Menu key opens the menu when the selected title's row is
/// not on screen (Home, or a list scrolled away from it).
pub const KEY_POINT: Point = Point::new(320.0, 220.0);
/// How far into the selected title's row the Menu key opens the menu.
pub const KEY_INSET: f32 = 28.0;

/// An item of the menu, for the target it is open on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// "Open details", "Open series", an artist's "Show albums".
    Open,
    Edit,
    ViewCover,
    ChangeCover,
    /// An album's "Find online match…", while it has none.
    FindMatch,
    Status(EntryStatus),
    /// "Rate…": the details with the rating picker open.
    Rate,
    /// A plan of the Add to plan submenu, by its id.
    TogglePlan(String),
    NewPlan,
    GoToArtist,
    GoToAlbum,
    /// An artist's "Show songs".
    ShowSongs,
    /// "Copy title" or "Copy name".
    Copy,
    Delete,
    /// An artist's "Follow" or "Unfollow".
    Follow(bool),
    /// A found title's "Add to library".
    AddFound,
    /// A found title's "Unfollow …", for one of its reasons.
    Unfollow(Kind, String),
    NotInterested,
    /// A hidden title's "Restore".
    Restore,
    /// "Hide from Coming soon" on a wanted title that is out.
    HideReleased,
    /// A plan's "Finish plan", or "Reopen plan" with false.
    FinishPlan(bool),
    /// A Just released row's "Dismiss" and "Dismiss all".
    Dismiss,
    DismissAll,
    /// A plan row's "Mark as done" or "Mark as not done".
    PlanDone,
    /// Its "Rewatch" (Reread, Replay, Relisten), on or off.
    PlanRepeat,
    /// "Plan note…" and "Dates…": the details, at that field.
    PlanNote,
    PlanDates,
    /// A plan of the Move to plan submenu, by its id.
    MoveToPlan(String),
    /// "Remove from this plan", and "Add to <plan>" for a title outside.
    PlanRemove,
    PlanAdd,
}

/// A row of the menu, or the line between two groups.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Separator,
    Row { look: RowLook, does: Does },
}

/// What a row does: an action, or a submenu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Does {
    Run(Action),
    Opens(Sub),
}

/// A row of a submenu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubItem {
    Separator,
    Row {
        label: String,
        on: bool,
        action: Action,
    },
}

fn row(label: &str, hint: impl Into<String>, action: Action) -> Item {
    Item::Row {
        look: RowLook {
            label: label.to_owned(),
            hint: hint.into(),
            ..RowLook::default()
        },
        does: Does::Run(action),
    }
}

/// A row in red, at the foot of its menu.
fn danger(label: &str, action: Action) -> Item {
    Item::Row {
        look: RowLook {
            label: label.to_owned(),
            danger: true,
            ..RowLook::default()
        },
        does: Does::Run(action),
    }
}

fn opens(label: &str, hint: impl Into<String>, sub: Sub) -> Item {
    Item::Row {
        look: RowLook {
            label: label.to_owned(),
            hint: hint.into(),
            arrow: true,
            ..RowLook::default()
        },
        does: Does::Opens(sub),
    }
}

/// Whether the entry's status is its own to set: a show with several
/// seasons has it from them.
fn sets_status(entry: &Entry) -> bool {
    entry.season_list().len() <= 1
}

/// The menu's header and items for `target`, or `None` when what it was
/// opened on is gone from the library. The shortcuts that already do the
/// same show at the right of their item, and Status, Rate and Add to plan
/// show what is set now.
pub fn items(app: &App, target: &Target) -> Option<(String, Vec<Item>)> {
    let library = app.repo.library();
    match target {
        Target::Entry(id) => {
            let entry = library.entry(id)?;
            let mut items = vec![
                row("Open details", "Click", Action::Open),
                row("Edit…", "Ctrl+Shift+click", Action::Edit),
                Item::Separator,
                row("View cover", "Ctrl+click", Action::ViewCover),
                row("Change cover…", "", Action::ChangeCover),
            ];
            if music::is_unlinked_album(entry) {
                items.push(row("Find online match…", "", Action::FindMatch));
            }
            items.push(Item::Separator);
            if sets_status(entry) {
                let status = browse::status_label(Some(entry.media), entry.status);
                items.push(opens("Status", status, Sub::Status));
            }
            let rating = entry
                .rating
                .map_or("Not rated".to_owned(), |r| format!("{r}/10"));
            items.push(row("Rate…", rating, Action::Rate));
            let in_plans: Vec<_> = library
                .plans
                .iter()
                .filter(|plan| plan.item_for(id).is_some())
                .collect();
            let plans = match in_plans.as_slice() {
                [] => String::new(),
                [only] => only.title(),
                several => format!("{} plans", several.len()),
            };
            items.push(opens("Add to plan", plans, Sub::Plan));
            if entry.media == MediaType::Music {
                let artist = music::artist_of(entry);
                let album = music::is_song(entry)
                    .then(|| music::album_of_song(&library.entries, entry))
                    .flatten();
                if artist != music::VARIOUS_ARTISTS || album.is_some() {
                    items.push(Item::Separator);
                }
                if artist != music::VARIOUS_ARTISTS {
                    items.push(row("Go to artist", artist, Action::GoToArtist));
                }
                if let Some(album) = album {
                    items.push(row("Go to album", album.title.as_str(), Action::GoToAlbum));
                }
            }
            items.push(Item::Separator);
            items.push(row("Copy title", "", Action::Copy));
            items.push(Item::Separator);
            items.push(danger("Delete…", Action::Delete));
            Some((entry.title.clone(), items))
        }
        Target::Out(key) => {
            // The usual title menu, with the way off the page in its
            // first group.
            let entry = Target::Entry(target.entry_id()?.to_owned());
            let (_, mut items) = items(app, &entry)?;
            let title = super::soon::released_title(app, key)?;
            let at = items.iter().position(|item| *item == Item::Separator)?;
            let hide = row(
                "Hide from Coming soon",
                "Stays as Want",
                Action::HideReleased,
            );
            items.insert(at, hide);
            Some((title, items))
        }
        Target::Plan(id) => {
            let plan = library.plan(id)?;
            let finished = plan.finished.is_some();
            let items = vec![
                row("Open", "Click", Action::Open),
                row("Edit plan…", "", Action::Edit),
                row(
                    crate::plans::finish_label(plan),
                    "",
                    Action::FinishPlan(!finished),
                ),
                Item::Separator,
                danger("Delete plan…", Action::Delete),
            ];
            Some((plan.title(), items))
        }
        Target::Part(key) => {
            // The usual title menu, with the way to hide the row (or
            // bring it back) before Copy title.
            let entry = Target::Entry(target.entry_id()?.to_owned());
            let (title, mut items) = items(app, &entry)?;
            let (_, part) = key.split_once('#')?;
            let (label, hides) = match part.split_once('.') {
                Some((season, part)) => (
                    crate::season_parts::label(season.parse().ok()?, part.parse().ok()?),
                    "Hides this part",
                ),
                // "<id>#new": episodes the split has no season for.
                None => (
                    crate::season_parts::NEW_EPISODES.to_owned(),
                    "Hides these episodes",
                ),
            };
            let hide = if app.shared.settings.not_interested.contains(key) {
                row("Restore", "", Action::Restore)
            } else {
                row("Not interested", hides, Action::NotInterested)
            };
            let at = items.len().saturating_sub(3);
            items.splice(at..at, [Item::Separator, hide]);
            Some((format!("{title} · {label}"), items))
        }
        Target::PlanRow { plan, entry } => {
            // The plan's section, then the usual title menu.
            let (title, rest) = items(app, &Target::Entry(entry.clone()))?;
            let plan = library.plan(plan)?;
            let Some(item) = plan.item_for(entry) else {
                let add = row(&format!("Add to {}", plan.title()), "Ins", Action::PlanAdd);
                let items = [add, Item::Separator].into_iter().chain(rest).collect();
                return Some((title, items));
            };
            let media = library.entry(entry)?.media;
            let done = if item.done {
                "Mark as not done"
            } else {
                "Mark as done"
            };
            let repeat = if item.repeat { "On" } else { "Off" };
            let mut items = vec![
                row(done, "Space", Action::PlanDone),
                row(
                    crate::plans::repeat_label(media),
                    repeat,
                    Action::PlanRepeat,
                ),
                row("Plan note…", "", Action::PlanNote),
                row("Dates…", "", Action::PlanDates),
            ];
            if !move_targets(app, &plan.id, entry).is_empty() {
                items.push(opens("Move to plan", "", Sub::Move));
            }
            items.push(Item::Row {
                look: RowLook {
                    label: "Remove from this plan".into(),
                    hint: "Del".into(),
                    danger: true,
                    ..RowLook::default()
                },
                does: Does::Run(Action::PlanRemove),
            });
            items.push(Item::Separator);
            items.extend(rest);
            Some((format!("{title} · {}", plan.title()), items))
        }
        Target::Released(key) => {
            // The usual title menu, with the two ways out of the list
            // before Copy title.
            let entry = Target::Entry(target.entry_id()?.to_owned());
            let (_, mut items) = items(app, &entry)?;
            let listed = super::released::titles(app);
            let title = listed.iter().find(|title| title.key() == *key)?;
            let at = items.len().saturating_sub(3);
            items.splice(
                at..at,
                [
                    Item::Separator,
                    row("Dismiss", "", Action::Dismiss),
                    row("Dismiss all", listed.len().to_string(), Action::DismissAll),
                ],
            );
            Some((title.title(), items))
        }
        Target::Series { media, name } => {
            let parts = crate::series::entries_in(library, *media, name);
            if parts.is_empty() {
                return None;
            }
            let items = vec![
                row("Open series", "Click", Action::Open),
                Item::Separator,
                row("View cover", "Ctrl+click", Action::ViewCover),
                Item::Separator,
                row("Copy name", "", Action::Copy),
            ];
            Some((name.clone(), items))
        }
        Target::Artist(name) => {
            let (albums, songs) = saved_by(app, name);
            if albums + songs == 0 {
                return None;
            }
            let count = |n: usize| if n == 0 { String::new() } else { n.to_string() };
            let mut items = vec![row("Show albums", count(albums), Action::Open)];
            if songs > 0 {
                items.push(row("Show songs", count(songs), Action::ShowSongs));
            }
            items.extend([
                Item::Separator,
                row("View photo", "Ctrl+click", Action::ViewCover),
                row("Change photo…", "", Action::ChangeCover),
            ]);
            // Follow or Unfollow, for an artist Discover can follow, while
            // the check is on.
            let follow = app.follows.find(Kind::Artists, &follows::artist_id(name));
            if let Some(follow) = follow.filter(|_| app.shared.settings.enabled) {
                let label = if follow.followed {
                    "Unfollow"
                } else {
                    "Follow"
                };
                items.push(Item::Separator);
                items.push(row(
                    label,
                    "New albums in Discover",
                    Action::Follow(!follow.followed),
                ));
            }
            items.extend([Item::Separator, row("Copy name", "", Action::Copy)]);
            Some((name.clone(), items))
        }
        Target::Found(key) => {
            let settings = &app.shared.settings;
            let found = app.discover.item(key)?;
            if found.in_library(library) {
                return None;
            }
            let add = match found.kind {
                // A season goes onto its show at once, and a title in the
                // library is set Want.
                crate::discover::Kind::Season { .. } | crate::discover::Kind::Entry { .. } => {
                    "Add to library"
                }
                _ => "Add to library…",
            };
            let interest = if settings.not_interested.contains(key) {
                row("Restore", "", Action::Restore)
            } else {
                row("Not interested", "Hides this title", Action::NotInterested)
            };
            // Not interested is about the title and stands with it;
            // Unfollow is about whom it was found for, in a group of its
            // own.
            let mut items = vec![
                row("Preview", "Click", Action::Open),
                row(add, "", Action::AddFound),
                interest,
                Item::Separator,
                row("View cover", "Ctrl+click", Action::ViewCover),
            ];
            let reasons = app.discover.live_reasons(settings, found);
            if !reasons.is_empty() {
                items.push(Item::Separator);
            }
            match reasons.as_slice() {
                [] => {}
                [only] => items.push(row(
                    &format!("Unfollow {}", only.name),
                    only.kind.role(),
                    Action::Unfollow(only.kind, only.id.clone()),
                )),
                several => items.push(opens(
                    "Unfollow",
                    format!("{} follows", several.len()),
                    Sub::Unfollow,
                )),
            }
            items.extend([Item::Separator, row("Copy title", "", Action::Copy)]);
            Some((found.full_title(), items))
        }
    }
}

/// The plans an item of `plan` can move to: the others, less those that
/// have the entry already.
fn move_targets<'a>(app: &'a App, plan: &str, entry: &str) -> Vec<&'a crate::model::Plan> {
    let plans = &app.repo.library().plans;
    plans
        .iter()
        .filter(|other| other.id != plan && other.item_for(entry).is_none())
        .collect()
}

/// How many albums and songs of the artist are saved.
fn saved_by(app: &App, name: &str) -> (usize, usize) {
    let mine = app
        .repo
        .library()
        .entries_of(MediaType::Music)
        .filter(|e| music::artist_of(e).eq_ignore_ascii_case(name));
    let (songs, albums): (Vec<_>, Vec<_>) = mine.partition(|e| music::is_song(e));
    (albums.len(), songs.len())
}

/// The rows of a submenu: the type's statuses with the current one
/// checked, or a row per plan with a check on those the title is in,
/// then "New plan…".
pub fn sub_items(app: &App, target: &Target, sub: Sub) -> Vec<SubItem> {
    let library = app.repo.library();
    if let Target::Found(key) = target {
        // One row per reason still followed: "Andy Serkis · Director".
        let Some(found) = app.discover.item(key) else {
            return Vec::new();
        };
        return app
            .discover
            .live_reasons(&app.shared.settings, found)
            .into_iter()
            .map(|reason| SubItem::Row {
                label: format!("{} · {}", reason.name, reason.kind.role()),
                on: false,
                action: Action::Unfollow(reason.kind, reason.id.clone()),
            })
            .collect();
    }
    let Some(entry) = target.entry_id().and_then(|id| library.entry(id)) else {
        return Vec::new();
    };
    if sub == Sub::Move {
        let Target::PlanRow { plan, .. } = target else {
            return Vec::new();
        };
        return move_targets(app, plan, &entry.id)
            .into_iter()
            .map(|other| SubItem::Row {
                label: other.title(),
                on: false,
                action: Action::MoveToPlan(other.id.clone()),
            })
            .collect();
    }
    match sub {
        Sub::Status => EntryStatus::options_for(entry.media)
            .iter()
            .map(|&status| SubItem::Row {
                label: browse::status_label(Some(entry.media), status).to_owned(),
                on: entry.status == status,
                action: Action::Status(status),
            })
            .collect(),
        Sub::Plan => {
            let mut rows: Vec<SubItem> = library
                .plans
                .iter()
                .map(|plan| SubItem::Row {
                    label: plan.title(),
                    on: plan.item_for(&entry.id).is_some(),
                    action: Action::TogglePlan(plan.id.clone()),
                })
                .collect();
            if !rows.is_empty() {
                rows.push(SubItem::Separator);
            }
            rows.push(SubItem::Row {
                label: "New plan…".into(),
                on: false,
                action: Action::NewPlan,
            });
            rows
        }
        Sub::Unfollow | Sub::Move => Vec::new(),
    }
}

/// `content` with the right-click menu for `target`: the press opens it
/// where the layer said the pointer was.
pub fn area<'a>(
    target: Target,
    content: impl Into<Element<'a, AppMessage>>,
) -> Element<'a, AppMessage> {
    iced::widget::mouse_area(content)
        .on_right_press(msg(Message::OpenMenu(target)))
        .into()
}

/// The layer over the library that draws the open menu, and reports
/// where the right button goes down outside it.
pub fn layer<'a>(app: &'a App) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let closed = || {
        Layer::new(None, Point::ORIGIN)
            .on_point(|point| msg(Message::Pointer(point)))
            .into()
    };
    let Some(menu) = &app.library.menu else {
        return closed();
    };
    let Some((head, items)) = items(app, &menu.target) else {
        return closed();
    };
    // How far down the menu the open submenu's row starts.
    let mut top = context::PADDING + context::HEADER;
    let mut sub_row = None;
    let rows: Vec<Element<'a, AppMessage>> = items
        .into_iter()
        .map(|item| match item {
            Item::Separator => {
                top += context::SEPARATOR;
                context::separator(&tokens)
            }
            Item::Row { mut look, does } => {
                let mut does_hover = None;
                let message = match does {
                    Does::Run(action) => Message::Menu(action),
                    Does::Opens(sub) => {
                        if menu.sub == Some(sub) {
                            look.active = true;
                            sub_row = Some(top);
                        }
                        // Open under the pointer already: a click leaves
                        // it open.
                        if sub.opens_on_hover() {
                            does_hover = Some(sub);
                            Message::MenuHover(sub)
                        } else {
                            Message::MenuSub(sub)
                        }
                    }
                };
                top += context::ROW;
                let line = context::menu_row(look, &tokens, msg(message));
                match does_hover {
                    Some(sub) => iced::widget::mouse_area(line)
                        .on_enter(msg(Message::MenuHover(sub)))
                        .into(),
                    None => line,
                }
            }
        })
        .collect();
    // "Hide from Coming soon" and its hint need more room side by side.
    let width = match menu.target {
        Target::Out(_) => context::WIDE,
        _ => context::WIDTH,
    };
    let panel = context::menu(Some(head), rows, width, &tokens);
    let mut layer = Layer::new(Some(panel), menu.at)
        .on_point(|point| msg(Message::Pointer(point)))
        .on_dismiss(msg(Message::CloseMenu));
    if let (Some(sub), Some(row)) = (menu.sub, sub_row) {
        let rows = sub_items(app, &menu.target, sub)
            .into_iter()
            .map(|item| match item {
                SubItem::Separator => context::separator(&tokens),
                SubItem::Row { label, on, action } => {
                    context::check_row(label, on, &tokens, msg(Message::Menu(action)))
                }
            });
        let panel = context::menu(None, rows, context::SUB_WIDTH, &tokens);
        layer = layer.sub(panel, row);
    }
    layer.into()
}

/// Runs an item of the open menu, which closes: each one sends what a
/// click or a button elsewhere already sends.
pub fn run(app: &mut App, action: Action) -> Task<AppMessage> {
    let Some(menu) = app.library.menu.take() else {
        return Task::none();
    };
    match menu.target {
        Target::Entry(id) => run_on_entry(app, id, action),
        Target::Series { media, name } => run_on_series(app, media, name, action),
        Target::Artist(name) => run_on_artist(app, name, action),
        Target::Found(key) => run_on_found(app, key, action),
        Target::Part(key) => match action {
            Action::NotInterested => app.act(msg(Message::HideFound(key))),
            Action::Restore => app.act(msg(Message::RestoreFound(key))),
            action => {
                let id = key.split('#').next().unwrap_or(&key).to_owned();
                run_on_entry(app, id, action)
            }
        },
        Target::Out(key) => match action {
            Action::HideReleased => app.act(msg(Message::HideReleased(key))),
            action => {
                let id = key.split('#').next().unwrap_or(&key).to_owned();
                run_on_entry(app, id, action)
            }
        },
        Target::Plan(id) => run_on_plan(app, id, action),
        Target::PlanRow { plan, entry } => run_on_plan_row(app, plan, entry, action),
        Target::Released(key) => match action {
            Action::Dismiss => app.act(msg(Message::ReleasedDismiss(vec![key]))),
            Action::DismissAll => {
                let titles = super::released::titles(app);
                let keys = titles.iter().map(|title| title.key()).collect();
                app.act(msg(Message::ReleasedDismiss(keys)))
            }
            action => {
                let id = key.split('#').next().unwrap_or(&key).to_owned();
                run_on_entry(app, id, action)
            }
        },
    }
}

/// A plan's items in All plans.
fn run_on_plan(app: &mut App, id: String, action: Action) -> Task<AppMessage> {
    let message = match action {
        Action::Open => plans::Message::ShowPlan(id),
        Action::Edit => plans::Message::Edit(id),
        Action::FinishPlan(on) => plans::Message::Finish(id, on),
        Action::Delete => plans::Message::AskDelete(id),
        _ => return Task::none(),
    };
    app.act(AppMessage::Plans(message))
}

/// A plan row's items: the plan's own, and the title's as they go on a
/// plan page, where the details are the plan's panel and Delete… asks
/// "this plan or everywhere" for a title in the plan.
fn run_on_plan_row(app: &mut App, plan: String, id: String, action: Action) -> Task<AppMessage> {
    let send = |app: &mut App, message: plans::Message| app.act(AppMessage::Plans(message));
    let in_plan = app
        .repo
        .library()
        .plan(&plan)
        .is_some_and(|p| p.item_for(&id).is_some());
    let details = |app: &mut App| {
        if app.plans.selected.as_deref() == Some(id.as_str()) {
            Task::none()
        } else {
            send(app, plans::Message::Select(id.clone()))
        }
    };
    match action {
        Action::PlanDone => send(app, plans::Message::ToggleDone(id)),
        Action::PlanRepeat => {
            plans::toggle_repeat(app, &plan, &id);
            Task::none()
        }
        Action::PlanNote => plans::edit_note(app, &id),
        Action::PlanDates => plans::edit_dates(app, &id),
        Action::MoveToPlan(to) => {
            plans::move_item(app, &plan, &to, &id);
            Task::none()
        }
        Action::PlanRemove => send(app, plans::Message::DropItem(id)),
        Action::PlanAdd => send(app, plans::Message::AddItem(id)),
        Action::Open => details(app),
        Action::Rate => {
            let shown = details(app);
            let open = if app.library.details_rating_open {
                Task::none()
            } else {
                app.act(AppMessage::Entry(entry::Message::ToggleDetailsRating))
            };
            Task::batch([shown, open])
        }
        Action::Delete if in_plan => send(app, plans::Message::RemoveItem(id)),
        action => run_on_entry(app, id, action),
    }
}

/// The Menu key or Shift+F10 on a plan page: the menu for the selected
/// row, at the row when the list shows it.
pub fn open_for_plan_row(app: &App) -> Task<AppMessage> {
    let (Some(plan), Some(entry)) = (app.plans.plan_id(), app.plans.selected.clone()) else {
        return Task::none();
    };
    let plan = plan.to_owned();
    let locate = super::reveal::Locate::new(plans::LIST_ID, &plans::row_id(&entry));
    iced::advanced::widget::operate(locate).map(move |at: Option<Point>| {
        let at = at.map(|corner| Point::new(corner.x + KEY_INSET, corner.y + KEY_INSET));
        let target = Target::PlanRow {
            plan: plan.clone(),
            entry: entry.clone(),
        };
        msg(Message::OpenMenuAt(target, at))
    })
}

/// A found title's items: what a click, + Add or the preview's buttons
/// send, and Unfollow as the Following window ticks it off.
fn run_on_found(app: &mut App, key: String, action: Action) -> Task<AppMessage> {
    match action {
        // A click on the previewed title would close its preview.
        Action::Open if app.library.found.as_deref() == Some(key.as_str()) => Task::none(),
        Action::Open => app.act(msg(Message::SelectFound(key))),
        Action::AddFound => app.act(msg(Message::AddFound(key))),
        Action::ViewCover => app.act(AppMessage::Entry(entry::Message::ViewFoundCover(key))),
        Action::Unfollow(kind, id) => {
            let reasons = app
                .discover
                .item(&key)
                .map(|found| found.reasons.as_slice());
            let mut reasons = reasons.unwrap_or_default().iter();
            let name = reasons
                .find(|reason| reason.kind == kind && reason.id == id)
                .map_or_else(|| id.clone(), |reason| reason.name.clone());
            following::unfollow(app, kind, &id, &name);
            Task::none()
        }
        Action::NotInterested => app.act(msg(Message::HideFound(key))),
        Action::Restore => app.act(msg(Message::RestoreFound(key))),
        Action::Copy => match app.discover.item(&key) {
            Some(found) => iced::clipboard::write(found.title.clone()),
            None => Task::none(),
        },
        _ => Task::none(),
    }
}

/// Selects `id` unless it is selected: a click on the selected title
/// would close its details.
fn select(app: &mut App, id: &str) -> Task<AppMessage> {
    if app.library.selected.as_deref() == Some(id) {
        return Task::none();
    }
    app.act(msg(Message::Select(id.to_owned())))
}

/// Shows Music's own list, with the search emptied so the artist or the
/// album gone to is not narrowed away.
fn show_music(app: &mut App) -> Task<AppMessage> {
    let mut steps = Vec::new();
    if app.library.single() != Some(MediaType::Music) || app.library.is_overview() {
        steps.push(app.act(msg(Message::ShowType(Some(MediaType::Music)))));
    }
    if !app.library.query.is_empty() {
        steps.push(app.act(msg(Message::Search(String::new()))));
    }
    Task::batch(steps)
}

fn run_on_entry(app: &mut App, id: String, action: Action) -> Task<AppMessage> {
    let Some(entry) = app.repo.library().entry(&id) else {
        return Task::none();
    };
    let message = |message: entry::Message| AppMessage::Entry(message);
    match action {
        Action::Open => select(app, &id),
        Action::Edit => app.act(message(entry::Message::Edit(id))),
        Action::ViewCover => app.act(message(entry::Message::ViewCover(id))),
        Action::ChangeCover => {
            let view = app.act(message(entry::Message::ViewCover(id)));
            let change = app.act(message(entry::Message::ChangeCover));
            Task::batch([view, change])
        }
        Action::FindMatch => {
            let find = entry::review::Message::Find(id);
            app.act(message(entry::Message::Review(find)))
        }
        // With one season the status is that season's, as in details.
        Action::Status(status) if sets_status(entry) => match entry.season_list() {
            [only] => {
                let season = only.season;
                app.act(message(entry::Message::SetSeasonStatus {
                    id,
                    season,
                    status: Some(status),
                }))
            }
            _ => app.act(message(entry::Message::SetStatus(id, status))),
        },
        Action::Rate => {
            let selected = select(app, &id);
            let open = if app.library.details_rating_open {
                Task::none()
            } else {
                app.act(message(entry::Message::ToggleDetailsRating))
            };
            Task::batch([selected, open])
        }
        Action::TogglePlan(plan) => {
            entry::toggle_plan(app, id, plan);
            Task::none()
        }
        Action::NewPlan => app.act(AppMessage::Plans(plans::Message::NewPlan)),
        Action::GoToArtist => {
            let artist = music::artist_of(entry).to_owned();
            let music = show_music(app);
            let open = app.act(msg(Message::OpenArtist(artist)));
            Task::batch([music, open])
        }
        Action::GoToAlbum => {
            let entries = &app.repo.library().entries;
            let Some(album) = music::album_of_song(entries, entry).map(|album| album.id.clone())
            else {
                return Task::none();
            };
            let mut steps = vec![show_music(app)];
            if app.library.artist.is_some() {
                steps.push(app.act(msg(Message::CloseArtist)));
            }
            if app.library.music_tab != MusicTab::Albums {
                steps.push(app.act(msg(Message::MusicTab(MusicTab::Albums))));
            }
            steps.push(select(app, &album));
            Task::batch(steps).chain(super::reveal(app, &album))
        }
        Action::Copy => iced::clipboard::write(entry.title.clone()),
        Action::Delete => app.act(message(entry::Message::Delete(id))),
        _ => Task::none(),
    }
}

fn run_on_series(
    app: &mut App,
    media: MediaType,
    name: String,
    action: Action,
) -> Task<AppMessage> {
    match action {
        Action::Open => {
            // A click on the row of the open series would close it.
            let state = &app.library;
            let shows = |m: MediaType, n: &str| m == media && Series::same(n, &name);
            let open = state.open_series().is_some_and(|s| shows(s.media, &s.name))
                || state.back_series().is_some_and(|b| shows(b.media, &b.name));
            if open {
                return Task::none();
            }
            app.act(msg(Message::OpenSeries(OpenSeries {
                media,
                name,
                highlight: None,
            })))
        }
        Action::ViewCover => {
            let parts = crate::series::entries_in(app.repo.library(), media, &name);
            match crate::series::cover_entry(&parts).map(|cover| cover.id.clone()) {
                Some(id) => app.act(AppMessage::Entry(entry::Message::ViewSeriesCover {
                    id,
                    media,
                    name,
                })),
                None => Task::none(),
            }
        }
        Action::Copy => iced::clipboard::write(name),
        _ => Task::none(),
    }
}

fn run_on_artist(app: &mut App, name: String, action: Action) -> Task<AppMessage> {
    let artist =
        |message: entry::artist::Message| AppMessage::Entry(entry::Message::Artist(message));
    match action {
        Action::Open => app.act(msg(Message::OpenArtist(name))),
        // The artist's page lists the albums and then the songs: it opens
        // with the songs in view.
        Action::ShowSongs => {
            let open = app.act(msg(Message::OpenArtist(name)));
            open.chain(super::reveal_songs())
        }
        Action::ViewCover => app.act(artist(entry::artist::Message::View(name))),
        Action::ChangeCover => {
            let view = app.act(artist(entry::artist::Message::View(name)));
            let change = app.act(artist(entry::artist::Message::Change));
            Task::batch([view, change])
        }
        Action::Copy => iced::clipboard::write(name),
        Action::Follow(on) => {
            let id = follows::artist_id(&name);
            if on {
                following::set(app, Kind::Artists, &id, true);
            } else {
                following::unfollow(app, Kind::Artists, &id, &name);
            }
            Task::none()
        }
        _ => Task::none(),
    }
}

/// The Menu key or Shift+F10: the menu for the selected title, at its
/// row or card when the list shows it.
pub fn open_for_selected(app: &App) -> Task<AppMessage> {
    let Some(id) = app.library.selected.clone() else {
        return Task::none();
    };
    // On Coming soon the row may be that of a title that is out.
    let target = (app.library.soon)
        .then(|| super::soon::released_key(app, &id))
        .flatten()
        .map_or(Target::Entry(id.clone()), Target::Out);
    let locate = super::reveal::Locate::new(super::LIST_ID, &super::entries::row_id(&id));
    iced::advanced::widget::operate(locate).map(move |at: Option<Point>| {
        let at = at.map(|corner| Point::new(corner.x + KEY_INSET, corner.y + KEY_INSET));
        msg(Message::OpenMenuAt(target.clone(), at))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::Screen;

    const MOVIE: &str = "movies/the-mummy-1999";
    const SONG: &str = "music/bad-moon-rising-creedence-clearwater-revival";

    fn app() -> App {
        App::new(Screen::Library)
    }

    fn send(app: &mut App, message: Message) {
        let _ = app.update(msg(message));
    }

    fn labels(app: &App, target: &Target) -> Vec<String> {
        let (_, items) = items(app, target).expect("the target is in the library");
        items
            .into_iter()
            .map(|item| match item {
                Item::Separator => "-".to_owned(),
                Item::Row { look, .. } => look.label,
            })
            .collect()
    }

    fn hint(app: &App, target: &Target, label: &str) -> String {
        let (_, items) = items(app, target).unwrap();
        items
            .into_iter()
            .find_map(|item| match item {
                Item::Row { look, .. } if look.label == label => Some(look.hint),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no {label}"))
    }

    #[test]
    fn a_title_lists_its_actions_with_their_shortcuts_and_values() {
        let app = app();
        let target = Target::Entry(MOVIE.into());
        assert_eq!(
            labels(&app, &target),
            [
                "Open details",
                "Edit…",
                "-",
                "View cover",
                "Change cover…",
                "-",
                "Status",
                "Rate…",
                "Add to plan",
                "-",
                "Copy title",
                "-",
                "Delete…"
            ]
        );
        assert_eq!(hint(&app, &target, "Open details"), "Click");
        assert_eq!(hint(&app, &target, "Edit…"), "Ctrl+Shift+click");
        assert_eq!(hint(&app, &target, "View cover"), "Ctrl+click");
        let entry = app.repo.library().entry(MOVIE).unwrap();
        let status = browse::status_label(Some(MediaType::Movies), entry.status);
        assert_eq!(hint(&app, &target, "Status"), status);
        let rating = entry
            .rating
            .map_or("Not rated".into(), |r| format!("{r}/10"));
        assert_eq!(hint(&app, &target, "Rate…"), rating);
    }

    #[test]
    fn an_album_without_a_match_can_be_given_one() {
        let mut app = app();
        let album = crate::lookup::fake::irish_pub_songs();
        let target = Target::Entry(album.id.clone());
        app.apply(crate::repo::Operation::AddEntry(album));
        assert_eq!(
            &labels(&app, &target)[3..6],
            ["View cover", "Change cover…", "Find online match…"]
        );
        run_item(&mut app, target.clone(), Action::FindMatch);
        assert!(matches!(app.dialog, Some(entry::Dialog::Review(_))));
        let connect = entry::review::Message::Connect;
        let _ = app.update(AppMessage::Entry(entry::Message::Review(connect)));
        let after = labels(&app, &target);
        assert!(!after.contains(&"Find online match…".to_owned()));
        // A song is matched through its own lookup, and has no such item.
        let song = app.repo.library().entries.iter();
        let song = song
            .filter(|entry| entry.media == MediaType::Music)
            .find(|entry| music::is_song(entry) && entry.source.is_none())
            .map(|entry| Target::Entry(entry.id.clone()));
        let song = labels(&app, &song.expect("a song"));
        assert!(!song.contains(&"Find online match…".to_owned()));
    }

    #[test]
    fn a_show_with_several_seasons_has_no_status_item() {
        let app = app();
        let several = labels(&app, &Target::Entry("shows/severance-2022".into()));
        assert!(!several.contains(&"Status".to_owned()));
        let one = labels(&app, &Target::Entry("shows/the-bear-2022".into()));
        assert!(one.contains(&"Status".to_owned()));
    }

    #[test]
    fn music_adds_its_artist_and_a_song_its_album() {
        let mut app = app();
        let song = labels(&app, &Target::Entry(SONG.into()));
        assert!(song.contains(&"Go to artist".to_owned()));
        assert!(!song.contains(&"Go to album".to_owned()), "not saved");
        // With the song's album in the library, the song leads to it.
        let mut entry = app.repo.library().entry(SONG).unwrap().clone();
        entry.album = Some("Dirt".into());
        entry.creator = Some("Alice in Chains".into());
        app.apply(crate::repo::Operation::UpdateEntry(entry));
        let target = Target::Entry(SONG.into());
        let song = labels(&app, &target);
        let at = song.iter().position(|l| l == "Go to artist").unwrap();
        assert_eq!(
            &song[at - 1..at + 3],
            ["-", "Go to artist", "Go to album", "-"]
        );
        assert_eq!(hint(&app, &target, "Go to album"), "Dirt");
        // Various Artists is nobody's page.
        let various = "music/now-thats-what-i-call-christmas-various-artists";
        let album = labels(&app, &Target::Entry(various.into()));
        assert!(!album.contains(&"Go to artist".to_owned()));
        assert!(
            !album.join(" ").contains("- -"),
            "no empty group: {album:?}"
        );
    }

    #[test]
    fn a_series_and_an_artist_have_their_own_items() {
        let app = app();
        let series = Target::Series {
            media: MediaType::Books,
            name: "Berserk".into(),
        };
        assert_eq!(
            labels(&app, &series),
            ["Open series", "-", "View cover", "-", "Copy name"]
        );
        // Songs alone, or albums alone: Show songs only with songs.
        let albums = labels(&app, &Target::Artist("Metallica".into()));
        assert_eq!(
            albums,
            [
                "Show albums",
                "-",
                "View photo",
                "Change photo…",
                "-",
                "Unfollow",
                "-",
                "Copy name"
            ]
        );
        let songs = labels(&app, &Target::Artist("The Pogues".into()));
        assert_eq!(&songs[..2], ["Show albums", "Show songs"]);
        assert_eq!(
            hint(&app, &Target::Artist("The Pogues".into()), "Show songs"),
            "1"
        );
    }

    #[test]
    fn the_menu_opens_at_the_pointer_without_selecting_and_esc_closes_it() {
        let mut app = app();
        send(&mut app, Message::ShowType(Some(MediaType::Movies)));
        send(&mut app, Message::Toggle(super::super::Popup::Sort));
        send(&mut app, Message::Pointer(Point::new(548.0, 236.0)));
        send(&mut app, Message::OpenMenu(Target::Entry(MOVIE.into())));
        let menu = app.library.menu.clone().expect("the menu is open");
        assert_eq!(menu.at, Point::new(548.0, 236.0));
        assert_eq!(app.library.selected, None, "nothing is selected");
        assert_eq!(app.library.popup, None, "the Sort menu closed");
        send(&mut app, Message::MenuSub(Sub::Status));
        assert_eq!(app.library.menu.as_ref().unwrap().sub, Some(Sub::Status));
        send(&mut app, Message::MenuSub(Sub::Plan));
        assert_eq!(app.library.menu.as_ref().unwrap().sub, Some(Sub::Plan));
        send(&mut app, Message::MenuSub(Sub::Plan));
        assert_eq!(app.library.menu.as_ref().unwrap().sub, None);
        let _ = app.update(AppMessage::Key(crate::app::KeyPress::Escape));
        assert_eq!(app.library.menu, None);
        // Not under a dialog.
        let _ = app.update(AppMessage::Entry(entry::Message::Delete(MOVIE.into())));
        send(&mut app, Message::OpenMenu(Target::Entry(MOVIE.into())));
        assert_eq!(app.library.menu, None);
    }

    fn open(app: &mut App, target: Target) {
        send(app, Message::OpenMenu(target));
        assert!(app.library.menu.is_some());
    }

    #[test]
    fn the_items_run_what_a_click_or_a_button_already_does() {
        let mut app = app();
        send(&mut app, Message::ShowType(Some(MediaType::Movies)));
        let movie = || Target::Entry(MOVIE.into());

        open(&mut app, movie());
        send(&mut app, Message::Menu(Action::Open));
        assert_eq!(app.library.selected.as_deref(), Some(MOVIE));
        assert_eq!(app.library.menu, None, "an item closes the menu");
        // Open details on the open title keeps it open.
        open(&mut app, movie());
        send(&mut app, Message::Menu(Action::Open));
        assert_eq!(app.library.selected.as_deref(), Some(MOVIE));

        open(&mut app, movie());
        send(&mut app, Message::Menu(Action::Rate));
        assert!(app.library.details_rating_open);

        open(&mut app, movie());
        send(&mut app, Message::Menu(Action::Status(EntryStatus::Dnf)));
        let status = |app: &App, id: &str| app.repo.library().entry(id).unwrap().status;
        assert_eq!(status(&app, MOVIE), EntryStatus::Dnf);

        let in_plan = |app: &App| {
            let plan = app.repo.library().plan("christmas-2026").unwrap();
            plan.item_for(MOVIE).is_some()
        };
        let was = in_plan(&app);
        open(&mut app, movie());
        send(
            &mut app,
            Message::Menu(Action::TogglePlan("christmas-2026".into())),
        );
        assert_eq!(in_plan(&app), !was);

        open(&mut app, movie());
        send(&mut app, Message::Menu(Action::Edit));
        assert!(matches!(app.dialog, Some(entry::Dialog::Form(_))));
        app.dialog = None;

        open(&mut app, movie());
        send(&mut app, Message::Menu(Action::ChangeCover));
        assert!(matches!(&app.dialog, Some(entry::Dialog::Cover(view)) if view.changing));
        app.dialog = None;

        open(&mut app, movie());
        send(&mut app, Message::Menu(Action::Delete));
        assert!(matches!(app.dialog, Some(entry::Dialog::Delete { .. })));
        assert!(app.repo.library().entry(MOVIE).is_some(), "it asks first");
    }

    #[test]
    fn one_season_takes_the_status_and_several_seasons_refuse_it() {
        let mut app = app();
        let bear = "shows/the-bear-2022";
        open(&mut app, Target::Entry(bear.into()));
        send(&mut app, Message::Menu(Action::Status(EntryStatus::Dnf)));
        let entry = app.repo.library().entry(bear).unwrap();
        assert_eq!(entry.season_list()[0].status, Some(EntryStatus::Dnf));

        let severance = "shows/severance-2022";
        let was = app.repo.library().entry(severance).unwrap().clone();
        open(&mut app, Target::Entry(severance.into()));
        send(&mut app, Message::Menu(Action::Status(EntryStatus::Dnf)));
        assert_eq!(app.repo.library().entry(severance), Some(&was));
    }

    #[test]
    fn go_to_artist_opens_their_page_from_anywhere_with_the_search_emptied() {
        let mut app = app();
        send(&mut app, Message::Search("moon".into()));
        open(&mut app, Target::Entry(SONG.into()));
        send(&mut app, Message::Menu(Action::GoToArtist));
        assert_eq!(app.library.single(), Some(MediaType::Music));
        assert_eq!(
            app.library.artist.as_deref(),
            Some("Creedence Clearwater Revival")
        );
        assert_eq!(app.library.query, "");
    }

    #[test]
    fn a_series_and_an_artist_open_as_a_click_opens_them() {
        let mut app = app();
        let series = Target::Series {
            media: MediaType::Books,
            name: "Berserk".into(),
        };
        open(&mut app, series.clone());
        send(&mut app, Message::Menu(Action::Open));
        let shown = |app: &App| app.library.open_series().map(|s| s.name.clone());
        assert_eq!(shown(&app).as_deref(), Some("Berserk"));
        // Again on the open series: it stays open.
        open(&mut app, series.clone());
        send(&mut app, Message::Menu(Action::Open));
        assert_eq!(shown(&app).as_deref(), Some("Berserk"));
        open(&mut app, series);
        send(&mut app, Message::Menu(Action::ViewCover));
        assert!(matches!(app.dialog, Some(entry::Dialog::Cover(_))));
        app.dialog = None;

        send(&mut app, Message::ShowType(Some(MediaType::Music)));
        open(&mut app, Target::Artist("The Pogues".into()));
        send(&mut app, Message::Menu(Action::ShowSongs));
        assert_eq!(app.library.artist.as_deref(), Some("The Pogues"));
        send(&mut app, Message::CloseArtist);
        open(&mut app, Target::Artist("The Pogues".into()));
        send(&mut app, Message::Menu(Action::ViewCover));
        assert!(matches!(app.dialog, Some(entry::Dialog::Artist(_))));
    }

    /// One round of the window: the view, `button` pressed and let go at
    /// `at`, and the messages that came of it.
    fn press(app: &App, at: Point, button: iced::mouse::Button) -> Vec<AppMessage> {
        use iced::mouse::Event::{ButtonPressed, ButtonReleased};
        happen(
            app,
            at,
            [
                iced::Event::Mouse(ButtonPressed(button)),
                iced::Event::Mouse(ButtonReleased(button)),
            ],
        )
    }

    /// The same for any events, with the pointer at `at`.
    fn happen<const N: usize>(app: &App, at: Point, events: [iced::Event; N]) -> Vec<AppMessage> {
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        ui.point_at(at);
        let _ = ui.simulate(events);
        // The list measures itself on any event; that is not the press's.
        let measured = |message: &AppMessage| {
            matches!(message, AppMessage::Library(Message::GroupsMeasured(_)))
        };
        ui.into_messages().filter(|m| !measured(m)).collect()
    }

    /// `press`, with what came of it done.
    fn click(app: &mut App, at: Point, button: iced::mouse::Button) -> Vec<AppMessage> {
        let messages = press(app, at, button);
        for message in messages.clone() {
            let _ = app.update(message);
        }
        messages
    }

    /// The middle of the first text that reads `words`.
    fn middle_of(app: &App, words: &str) -> Point {
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let found = ui.find(words).unwrap_or_else(|_| panic!("no {words}"));
        found.visible_bounds().expect("it is on screen").center()
    }

    #[test]
    fn a_right_click_opens_the_menu_at_the_pointer_and_a_click_outside_only_closes_it() {
        let mut app = app();
        send(&mut app, Message::ShowType(Some(MediaType::Movies)));
        send(&mut app, Message::SetView(super::super::View::Text));
        send(&mut app, Message::TogglePanel);
        let at = middle_of(&app, "The Mummy");
        let messages = press(&app, at, iced::mouse::Button::Right);
        assert!(
            matches!(
                messages.as_slice(),
                [
                    AppMessage::Library(Message::Pointer(point)),
                    AppMessage::Library(Message::OpenMenu(Target::Entry(id)))
                ] if *point == at && id == MOVIE
            ),
            "{messages:?}"
        );
        for message in messages {
            let _ = app.update(message);
        }
        assert_eq!(app.library.menu.as_ref().map(|menu| menu.at), Some(at));
        assert_eq!(app.library.selected, None);
        // The menu shows, with the shortcuts at the right of their items.
        for words in ["Open details", "Ctrl+Shift+click", "Add to plan", "Delete…"] {
            let _ = middle_of(&app, words);
        }
        // A click on another row while it is open closes it and selects
        // nothing.
        let other = Point::new(at.x - 40.0, at.y + 3.0 * 43.0);
        let messages = press(&app, other, iced::mouse::Button::Left);
        assert!(
            matches!(
                messages.as_slice(),
                [AppMessage::Library(Message::CloseMenu)]
            ),
            "{messages:?}"
        );
        // An item sends its action.
        let delete = middle_of(&app, "Delete…");
        let messages = press(&app, delete, iced::mouse::Button::Left);
        assert!(
            matches!(
                messages.as_slice(),
                [AppMessage::Library(Message::Menu(Action::Delete))]
            ),
            "{messages:?}"
        );
        // And a submenu opens beside its row.
        send(&mut app, Message::MenuSub(Sub::Plan));
        let plan = middle_of(&app, "New plan…");
        assert!(plan.x > at.x + context::WIDTH - 8.0, "at the menu's right");
    }

    use iced::mouse::Button::{Left, Right};

    fn target_of(app: &App) -> Option<Target> {
        app.library.menu.as_ref().map(|menu| menu.target.clone())
    }

    /// Where each of `names` that is on screen stands in the content.
    fn spots(app: &App, names: &[String]) -> Vec<Point> {
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let window = iced::Rectangle::with_size(crate::app::WINDOW_SIZE);
        names
            .iter()
            .filter_map(|name| ui.find(name.as_str()).ok()?.visible_bounds())
            .map(|bounds| bounds.center())
            .filter(|at| at.x > crate::screens::shell::SIDEBAR_WIDTH && window.contains(*at))
            .collect()
    }

    /// `app` with the menu open on one of `names` on screen, where the
    /// pointer was, and another of them that the menu does not cover.
    fn opened_on(app: &mut App, names: &[String]) -> (Point, Point) {
        let mut spots = spots(app, names);
        // The lowest first, so its menu leaves those above and to the left.
        spots.sort_by(|a, b| (b.x + b.y).total_cmp(&(a.x + a.y)));
        let (at, other) = (spots[0], *spots.last().unwrap());
        click(app, at, Right);
        let menu = app.library.menu.as_ref().expect("the menu is open");
        assert_eq!(menu.at, at);
        assert!(
            other.x
                < at.x
                    .min(crate::app::WINDOW_SIZE.width - context::WIDTH - 8.0),
            "the menu is not over it"
        );
        (at, other)
    }

    /// Movies in `view` with a menu open: its spot and another title's.
    fn on_a_movie(view: super::super::View) -> (App, Point, Point) {
        let mut app = app();
        send(&mut app, Message::ShowType(Some(MediaType::Movies)));
        send(&mut app, Message::SetView(view));
        send(&mut app, Message::TogglePanel);
        let titles: Vec<String> = app
            .repo
            .library()
            .entries_of(MediaType::Movies)
            .map(|entry| entry.title.clone())
            .collect();
        let (at, other) = opened_on(&mut app, &titles);
        (app, at, other)
    }

    #[test]
    fn a_right_click_on_another_title_moves_the_menu_there_at_once() {
        use super::super::View;
        for view in [View::Grid, View::List, View::Text] {
            let (mut app, _, other) = on_a_movie(view);
            let first = app.library.menu.clone().unwrap().target;
            let first = first.entry_id().unwrap().to_owned();
            send(&mut app, Message::MenuSub(Sub::Status));
            let messages = click(&mut app, other, Right);
            assert!(
                matches!(
                    messages.as_slice(),
                    [
                        AppMessage::Library(Message::CloseMenu),
                        AppMessage::Library(Message::Pointer(point)),
                        AppMessage::Library(Message::OpenMenu(Target::Entry(id)))
                    ] if *point == other && *id != first
                ),
                "{view:?}: {messages:?}"
            );
            let menu = app.library.menu.clone().expect("the other title's menu");
            assert_eq!((menu.at, menu.sub), (other, None));
            let id = menu.target.entry_id().unwrap();
            assert!(app.library.menu_on_entry(id), "its row is marked");
            assert!(!app.library.menu_on_entry(&first), "the first is not");
            assert_eq!(app.library.selected, None);
        }
    }

    #[test]
    fn a_right_click_elsewhere_on_the_same_title_moves_its_menu() {
        let (mut app, at, _) = on_a_movie(super::super::View::Text);
        let was = target_of(&app);
        let spot = Point::new(at.x - 24.0, at.y + 4.0);
        click(&mut app, spot, Right);
        let menu = app.library.menu.clone().expect("the menu, moved");
        assert_eq!(Some(&menu.target), was.as_ref());
        assert_eq!(menu.at, spot);
        // On the menu itself it does nothing.
        let row = middle_of(&app, "Copy title");
        assert!(click(&mut app, row, Right).is_empty());
        assert_eq!(app.library.menu, Some(menu));
    }

    #[test]
    fn a_left_click_on_another_title_only_closes_the_menu() {
        use super::super::View;
        for view in [View::Grid, View::List, View::Text] {
            let (mut app, _, other) = on_a_movie(view);
            let messages = click(&mut app, other, Left);
            assert!(
                matches!(
                    messages.as_slice(),
                    [AppMessage::Library(Message::CloseMenu)]
                ),
                "{view:?}: {messages:?}"
            );
            assert_eq!(app.library.menu, None);
            assert_eq!(app.library.selected, None, "{view:?}: nothing opened");
            // The next click is the title's again.
            click(&mut app, other, Left);
            assert!(app.library.selected.is_some(), "{view:?}");
        }
    }

    #[test]
    fn a_right_click_where_there_is_no_menu_closes_the_open_one() {
        let (mut app, ..) = on_a_movie(super::super::View::Text);
        let sidebar = middle_of(&app, "Coming soon");
        let messages = click(&mut app, sidebar, Right);
        assert!(
            matches!(
                messages.as_slice(),
                [
                    AppMessage::Library(Message::CloseMenu),
                    AppMessage::Library(Message::Pointer(_))
                ]
            ),
            "{messages:?}"
        );
        assert_eq!(app.library.menu, None);
        assert!(!app.library.soon, "and goes nowhere");
    }

    #[test]
    fn esc_the_wheel_and_a_resized_window_close_the_menu() {
        use iced::keyboard::{Key, key::Named};
        let (app, at, other) = on_a_movie(super::super::View::Text);
        let closes = |messages: &[AppMessage]| {
            matches!(
                messages.first(),
                Some(AppMessage::Library(Message::CloseMenu))
            )
        };
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        // Esc goes no further, so it closes nothing else.
        let status = ui.tap_key(Key::Named(Named::Escape));
        assert_eq!(status, iced::event::Status::Captured);
        assert!(closes(&ui.into_messages().collect::<Vec<_>>()));

        let wheel = || {
            iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
                delta: iced::mouse::ScrollDelta::Lines { x: 0.0, y: -3.0 },
            })
        };
        assert!(closes(&happen(&app, other, [wheel()])));
        let on_it = Point::new(at.x + 40.0, at.y + 60.0);
        assert!(happen(&app, on_it, [wheel()]).is_empty(), "over the menu");

        let size = iced::Size::new(1500.0, 850.0);
        let resized = iced::Event::Window(iced::window::Event::Resized(size));
        assert!(closes(&happen(&app, other, [resized])));

        // As a key of the app's, Esc closes the menu alone: the details
        // open beside it stay.
        let mut app = app;
        send(&mut app, Message::CloseMenu);
        send(&mut app, Message::Select(MOVIE.into()));
        send(&mut app, Message::OpenMenu(Target::Entry(MOVIE.into())));
        let _ = app.update(AppMessage::Key(crate::app::KeyPress::Escape));
        assert_eq!(app.library.menu, None);
        assert_eq!(app.library.selected.as_deref(), Some(MOVIE));
    }

    #[test]
    fn the_menus_of_musics_rows_move_the_same_way() {
        let mut app = app();
        send(&mut app, Message::ShowType(Some(MediaType::Music)));
        let artists: Vec<String> = app
            .repo
            .library()
            .entries_of(MediaType::Music)
            .map(|entry| music::artist_of(entry).to_owned())
            .collect();
        let (_, other) = opened_on(&mut app, &artists);
        let Some(Target::Artist(first)) = target_of(&app) else {
            panic!("an artist's menu");
        };
        click(&mut app, other, Right);
        let Some(Target::Artist(second)) = target_of(&app) else {
            panic!("another artist's menu");
        };
        assert_ne!(first, second);
        assert_eq!(app.library.menu.as_ref().map(|menu| menu.at), Some(other));
        assert!(!app.library.menu_on_artist(&first));
    }

    #[test]
    fn the_menu_key_opens_the_selected_titles_menu() {
        let mut app = app();
        send(&mut app, Message::ShowType(Some(MediaType::Movies)));
        let key = iced::keyboard::Key::Named(iced::keyboard::key::Named::ContextMenu);
        let press = |app: &mut App, key: &iced::keyboard::Key, modifiers| {
            let _ = app.update(AppMessage::KeyPressed(key.clone(), modifiers, None));
        };
        press(&mut app, &key, iced::keyboard::Modifiers::empty());
        assert_eq!(app.library.menu, None, "nothing is selected");
        send(&mut app, Message::Select(MOVIE.into()));
        // The row's place comes back from the list; here it is given.
        send(
            &mut app,
            Message::OpenMenuAt(Target::Entry(MOVIE.into()), None),
        );
        assert_eq!(app.library.menu.as_ref().unwrap().at, KEY_POINT);
        // The arrow keys leave the selection alone under the menu.
        let _ = app.update(AppMessage::Key(crate::app::KeyPress::Down));
        assert_eq!(app.library.selected.as_deref(), Some(MOVIE));
    }

    const KING: &str = "fake:book:king-2027";

    /// The app on Coming soon › Discover, with the fake's check run.
    fn with_discover() -> App {
        let mut app = app();
        let _ = app.update(AppMessage::Discover(crate::discover::Message::Check));
        send(&mut app, Message::ShowSoon);
        send(
            &mut app,
            Message::SoonSlice(crate::screens::library::Slice::Discover),
        );
        app
    }

    fn listed(app: &App, key: &str) -> bool {
        app.discover
            .visible(app.repo.library(), &app.shared.settings)
            .iter()
            .any(|item| item.key == key)
    }

    fn run_item(app: &mut App, target: Target, action: Action) {
        send(app, Message::OpenMenu(target));
        send(app, Message::Menu(action));
        assert_eq!(app.library.menu, None, "an item closes the menu");
    }

    #[test]
    fn an_artist_is_followed_or_unfollowed_from_the_menu() {
        let mut app = app();
        let target = Target::Artist("Metallica".into());
        assert_eq!(hint(&app, &target, "Unfollow"), "New albums in Discover");
        let total = app.follows.total();
        run_item(&mut app, target.clone(), Action::Follow(false));
        assert_eq!(app.follows.total(), total - 1);
        assert!(
            !app.shared
                .settings
                .is_followed(Kind::Artists, "metallica", true)
        );
        assert!(labels(&app, &target).contains(&"Follow".to_owned()));
        run_item(&mut app, target.clone(), Action::Follow(true));
        assert_eq!(app.follows.total(), total);
        // Nobody to follow under Various Artists, and no item with the
        // check switched off.
        let various = labels(&app, &Target::Artist(music::VARIOUS_ARTISTS.into()));
        assert!(!various.iter().any(|l| l == "Follow" || l == "Unfollow"));
        app.change_shared(crate::shared::Edit::Enabled(false), String::new());
        assert!(!labels(&app, &target).contains(&"Unfollow".to_owned()));
    }

    #[test]
    fn a_found_title_with_one_reason_names_who_to_unfollow() {
        let mut app = with_discover();
        let target = Target::Found(KING.into());
        let found = app.discover.item(KING).expect("the fake's book").clone();
        let [reason] = found.reasons.as_slice() else {
            panic!("one reason: {:?}", found.reasons);
        };
        assert_eq!(reason.kind, Kind::Authors);
        let unfollow = format!("Unfollow {}", reason.name);
        assert_eq!(
            labels(&app, &target),
            [
                "Preview",
                "Add to library…",
                "Not interested",
                "-",
                "View cover",
                "-",
                unfollow.as_str(),
                "-",
                "Copy title"
            ]
        );
        assert_eq!(hint(&app, &target, "Preview"), "Click");
        assert_eq!(hint(&app, &target, &unfollow), "Author");
        assert_eq!(hint(&app, &target, "Not interested"), "Hides this title");
        // Preview is what a click does.
        run_item(&mut app, target.clone(), Action::Open);
        assert_eq!(app.library.found.as_deref(), Some(KING));
        // Unfollowing writes the Following window's setting, and the
        // title leaves the page at once, its preview with it.
        let action = Action::Unfollow(reason.kind, reason.id.clone());
        run_item(&mut app, target.clone(), action);
        assert!(
            !app.shared
                .settings
                .is_followed(Kind::Authors, &reason.id, true)
        );
        assert!(
            !app.follows
                .find(Kind::Authors, &reason.id)
                .unwrap()
                .followed
        );
        assert!(!listed(&app, KING));
        assert_eq!(app.library.found, None);
        assert!(app.shared.settings.not_interested.is_empty(), "not hidden");
        // Undo follows them again and the title is straight back.
        let toast = app.toast.clone().expect("the toast");
        assert_eq!(toast.text, format!("Unfollowed {}", reason.name));
        let _ = app.update(AppMessage::Undo);
        let follow = app.follows.find(Kind::Authors, &reason.id).unwrap();
        assert!(follow.followed);
        assert!(listed(&app, KING));
        assert_eq!(app.shared.settings, crate::shared::Settings::default());
        assert_eq!(app.toast, None);
    }

    #[test]
    fn unfollowing_an_artist_has_the_undo_toast_and_following_one_has_none() {
        let mut app = app();
        let target = Target::Artist("Metallica".into());
        let id = follows::artist_id("Metallica");
        run_item(&mut app, target.clone(), Action::Follow(false));
        assert_eq!(app.toast.as_ref().unwrap().text, "Unfollowed Metallica");
        let _ = app.update(AppMessage::Undo);
        assert!(app.follows.find(Kind::Artists, &id).unwrap().followed);
        run_item(&mut app, target.clone(), Action::Follow(false));
        app.toast = None;
        run_item(&mut app, target, Action::Follow(true));
        assert_eq!(app.toast, None);
    }

    #[test]
    fn not_interested_hides_only_the_title_and_keeps_the_follow() {
        let mut app = with_discover();
        let target = Target::Found(KING.into());
        let follows = app.follows.clone();
        run_item(&mut app, target.clone(), Action::NotInterested);
        assert!(app.shared.settings.not_interested.contains(KING));
        assert!(!listed(&app, KING));
        assert_eq!(app.follows, follows, "nobody is unfollowed");
        let title = app.discover.item(KING).unwrap().full_title();
        let toast = app.toast.clone().expect("the toast");
        assert_eq!(toast.text, format!("{title} won't show again"));
        let _ = app.update(AppMessage::Undo);
        assert!(listed(&app, KING));
        run_item(&mut app, target.clone(), Action::NotInterested);
        // Under Hidden its menu offers Restore.
        let hidden = labels(&app, &target);
        assert!(hidden.contains(&"Restore".to_owned()), "{hidden:?}");
        run_item(&mut app, target, Action::Restore);
        assert!(listed(&app, KING));
    }

    #[test]
    fn a_found_title_with_several_reasons_lists_them_in_a_submenu() {
        let mut app = with_discover();
        // Every actor ticked and a full check: a movie is then found for
        // its director and for an actor in it.
        send_app(&mut app, following::Message::Open(Some(Kind::Actors)));
        send_app(&mut app, following::Message::All);
        let _ = app.update(AppMessage::Discover(crate::discover::Message::Now));
        let found = app
            .discover
            .visible(app.repo.library(), &app.shared.settings)
            .into_iter()
            .find(|item| item.reasons.len() > 1)
            .expect("a title found for two follows")
            .clone();
        let target = Target::Found(found.key.clone());
        let n = found.reasons.len();
        assert_eq!(
            labels(&app, &target),
            [
                "Preview",
                "Add to library…",
                "Not interested",
                "-",
                "View cover",
                "-",
                "Unfollow",
                "-",
                "Copy title"
            ]
        );
        assert_eq!(hint(&app, &target, "Unfollow"), format!("{n} follows"));
        let rows: Vec<String> = sub_items(&app, &target, Sub::Unfollow)
            .into_iter()
            .map(|item| match item {
                SubItem::Row { label, .. } => label,
                SubItem::Separator => "-".into(),
            })
            .collect();
        let expected: Vec<String> = found
            .reasons
            .iter()
            .map(|r| format!("{} · {}", r.name, r.kind.role()))
            .collect();
        assert_eq!(rows, expected);
        // The pointer over the row opens the submenu, and a click on the
        // row leaves it open.
        send(&mut app, Message::OpenMenu(target.clone()));
        send(&mut app, Message::MenuHover(Sub::Unfollow));
        send(&mut app, Message::MenuHover(Sub::Unfollow));
        assert_eq!(app.library.menu.as_ref().unwrap().sub, Some(Sub::Unfollow));
        // One unfollowed: the title stays for the others, and names the
        // one that is left.
        let first = &found.reasons[0];
        send(
            &mut app,
            Message::Menu(Action::Unfollow(first.kind, first.id.clone())),
        );
        assert!(listed(&app, &found.key));
        if n == 2 {
            let left = &found.reasons[1];
            let label = format!("Unfollow {}", left.name);
            assert_eq!(hint(&app, &target, &label), left.kind.role());
        }
        // The rest too: it leaves Discover.
        for reason in &found.reasons[1..] {
            run_item(
                &mut app,
                target.clone(),
                Action::Unfollow(reason.kind, reason.id.clone()),
            );
        }
        assert!(!listed(&app, &found.key));
        assert_eq!(items(&app, &target).map(|(_, items)| items.len()), Some(7));
    }

    #[test]
    fn a_title_of_the_library_keeps_its_own_menu_on_coming_soon() {
        use iced_test::simulator;
        let mut app = with_discover();
        send(
            &mut app,
            Message::SoonSlice(crate::screens::library::Slice::All),
        );
        let lists = crate::screens::library::soon::Lists::of(&app);
        let rows = lists.pool(crate::screens::library::Slice::All);
        let mine = rows
            .iter()
            .find_map(|row| match row {
                crate::screens::library::soon::SoonRow::Library(upcoming) => {
                    Some(upcoming.entry.id.clone())
                }
                _ => None,
            })
            .expect("a title of the library on its way");
        drop(rows);
        drop(lists);
        send(&mut app, Message::OpenMenu(Target::Entry(mine)));
        let view = app.view();
        let mut ui = simulator(view);
        assert!(ui.find("Open details").is_ok());
        assert!(ui.find("Not interested").is_err());
        drop(ui);
        send(&mut app, Message::OpenMenu(Target::Found(KING.into())));
        let view = app.view();
        let mut ui = simulator(view);
        assert!(ui.find("Not interested").is_ok());
        assert!(ui.find("Open details").is_err());
    }

    #[test]
    fn a_found_titles_cover_opens_large_without_change_cover() {
        use iced::keyboard::Modifiers;
        use iced_test::simulator;
        let mut app = with_discover();
        let target = Target::Found(KING.into());
        assert_eq!(hint(&app, &target, "View cover"), "Ctrl+click");
        run_item(&mut app, target, Action::ViewCover);
        assert!(matches!(&app.dialog, Some(entry::Dialog::FoundCover(key)) if key == KING));
        assert_eq!(app.library.found, None, "nothing is previewed");
        {
            let view = app.view();
            let mut ui = simulator(view);
            assert!(ui.find("Upcoming · Book · 2027").is_ok());
            assert!(ui.find("Change cover…").is_err());
            assert!(ui.find("Add a cover…").is_err());
        }
        let _ = app.update(AppMessage::Key(crate::app::KeyPress::Escape));
        assert!(app.dialog.is_none());

        // Ctrl+click on its row, and on its row in the panel, without
        // previewing it or leaving the slice; a title with no date has
        // no year.
        const UNDATED: &str = "fake:book:doors-of-stone";
        let _ = app.update(AppMessage::Modifiers(Modifiers::CTRL));
        for click in [
            Message::SelectFound(UNDATED.into()),
            Message::OpenFound(UNDATED.into()),
        ] {
            let _ = app.update(msg(click));
            assert!(matches!(&app.dialog, Some(entry::Dialog::FoundCover(key)) if key == UNDATED));
            assert_eq!(app.library.found, None);
            let _ = app.update(AppMessage::Entry(entry::Message::Close));
        }
        let _ = app.update(msg(Message::SelectFound(UNDATED.into())));
        let view = app.view();
        let mut ui = simulator(view);
        assert!(ui.find("Upcoming · Book").is_ok());
    }

    fn send_app(app: &mut App, message: following::Message) {
        let _ = app.update(AppMessage::Following(message));
    }
}
