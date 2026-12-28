//! The Tracks dialog: an album's own track list, made by hand. An album
//! without an online match has one, and one that was connected to its match
//! may keep it: it wins over the fetched list, which is never stored.
//! Numbered rows (a title, an optional length, ✕, the grip to drag a row to
//! another place), "+ Add track", "+ Add work heading" for the works of
//! classical music, "+ Add disc", and Paste a list (`track_paste`). With two
//! discs or more each is a section with a heading row that opens and closes
//! it and a menu (Rename…, Move up, Move down, Remove disc). Nothing reaches
//! the library until Save; a row keeps its rating through a rename and a
//! move.
//!
//! A work heading holds the tracks under it up to the next heading. An empty
//! one ends the work above it, for the tracks that belong to none; it is how
//! a stored list with such tracks opens.

use std::time::Instant;

use iced::widget::{
    Column, button, column, container, mouse_area, operation, row, rule, space, text, text_editor,
};
use iced::{Background, Border, Center, Element, Fill, Padding, Task};

use super::{Dialog, Message as EntryMessage};
use crate::app::{App, Message as AppMessage};
use crate::discs;
use crate::model::{DiscNames, Entry, Track};
use crate::repo::Operation;
use crate::screens::undo::TOAST_TIME;
use crate::theme::{Tokens, font};
use crate::track_paste::{self, Pasted};
use crate::ui::context::{self, RowLook};
use crate::ui::{self, Align, ButtonKind, FocusExt, Icon, Popover};

/// A row's field, and the gap to the next row.
const ROW_H: f32 = 34.0;
const ROW_GAP: f32 = 6.0;
/// A disc's heading row, and the line with its "+ Add track".
const HEAD_H: f32 = 40.0;
const ACTIONS_H: f32 = 30.0;
/// The rows of a one-disc album scroll past this height; those of several
/// take what the window leaves beside the rest of the dialog.
const ROWS_MAX_H: f32 = 360.0;
const AROUND: f32 = 500.0;
const ROWS_MIN_H: f32 = 200.0;
/// The grip, the number, and the gap between a row's parts.
const GRIP_W: f32 = 18.0;
const NUMBER_W: f32 = 24.0;
const PART_GAP: f32 = 8.0;
/// The longest length kept: "1:02:03".
const LENGTH_MAX: usize = 8;
const MENU_W: f32 = 200.0;
const WIDTH: f32 = 640.0;

/// Rows and discs are named by their keys, which stay theirs when they move.
#[derive(Debug, Clone)]
pub enum Message {
    Title(u64, String),
    Length(u64, String),
    Remove(u64),
    /// "+ Add track" and "+ Add work heading" of a disc.
    Add(u64),
    AddWork(u64),
    AddDisc,
    /// Enter in a title: on to the next row, a new one after the disc's
    /// last.
    Next(u64),
    /// A disc's heading row: opens or closes it.
    ToggleDisc(u64),
    /// The "···" of a disc, and its menu closing.
    Menu(Option<u64>),
    /// "Rename…": the name is a field in the heading row until Enter.
    Rename(u64),
    DiscName(u64, String),
    RenameDone,
    MoveUp(u64),
    MoveDown(u64),
    RemoveDisc(u64),
    /// Undo on the toast: the disc comes back where it was.
    Undo,
    Paste(text_editor::Action),
    AddPasted,
    /// The grip of a row is pressed; the pointer's height over the rows
    /// then moves it, until the button is let go.
    Grab(u64),
    DragTo(f32),
    Drop,
    Save,
}

/// One row: a track or a work heading, what is typed, and what a track
/// carries unseen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    pub key: u64,
    /// A work heading: its title alone counts.
    pub work: bool,
    pub title: String,
    pub length: String,
    id: Option<String>,
    rating: Option<u8>,
}

impl Row {
    fn is_empty(&self) -> bool {
        self.title.trim().is_empty() && self.length.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Disc {
    pub key: u64,
    pub name: String,
    pub open: bool,
    pub rows: Vec<Row>,
}

impl Disc {
    /// Its titled tracks, each with its work heading.
    fn tracks(&self) -> Vec<(&Row, Option<String>)> {
        let mut work = None;
        let mut tracks = Vec::new();
        for row in &self.rows {
            if row.work {
                work = discs::heading(&row.title);
            } else if !row.title.trim().is_empty() {
                tracks.push((row, work.clone()));
            }
        }
        tracks
    }

    /// The works that have tracks, in one short line.
    fn works(&self) -> Option<String> {
        let tracks = self.tracks();
        let works: Vec<Option<&str>> = tracks.iter().map(|(_, work)| work.as_deref()).collect();
        let named = discs::groups(&works)
            .into_iter()
            .filter_map(|(_, work)| work);
        discs::works_line(named)
    }
}

/// A removed disc, until Undo or the toast's time is up.
#[derive(Debug, Clone)]
pub struct Removed {
    pub text: String,
    disc: Disc,
    at: usize,
    until: Instant,
}

#[derive(Debug)]
pub struct Form {
    /// The album.
    pub id: String,
    /// At least one. One alone is the album's whole list, without a
    /// heading row.
    pub discs: Vec<Disc>,
    pub paste: text_editor::Content,
    /// The row being dragged.
    pub dragging: Option<u64>,
    /// The disc whose menu is open, and the one whose name is typed.
    pub menu: Option<u64>,
    pub renaming: Option<u64>,
    pub removed: Option<Removed>,
    next_key: u64,
}

/// What stands on top of what in the list of several discs, each `height`
/// px tall: the view draws them so and a drag reads its place from them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Head(usize),
    Row(usize, usize),
    /// "+ Add track" under a disc's rows.
    Actions(usize),
}

impl Slot {
    fn height(self) -> f32 {
        match self {
            Slot::Head(_) => HEAD_H,
            Slot::Row(..) => ROW_H + ROW_GAP,
            Slot::Actions(_) => ACTIONS_H,
        }
    }
}

impl Form {
    fn empty(id: &str) -> Form {
        let mut form = Form {
            id: id.to_owned(),
            discs: Vec::new(),
            paste: text_editor::Content::new(),
            dragging: None,
            menu: None,
            renaming: None,
            removed: None,
            next_key: 0,
        };
        form.add_disc(true);
        form
    }

    /// The dialog on the album's stored tracks.
    pub fn open(album: &Entry) -> Form {
        let mut form = Form::empty(&album.id);
        let tracks = album.tracks.as_deref().unwrap_or_default();
        let parts = discs::split(tracks.iter().map(|track| track.disc));
        let count = parts.len();
        for (at, (number, places)) in parts.into_iter().enumerate() {
            if at > 0 {
                form.add_disc(true);
            }
            form.discs[at].open = discs::starts_open(at as u32 + 1, count);
            let name = album
                .disc_names
                .as_ref()
                .and_then(|names| names.get(&number));
            form.discs[at].name = name.cloned().unwrap_or_default();
            for place in places {
                let track = &tracks[place];
                let key = form.push(
                    at,
                    track.title.clone(),
                    track.length.clone().unwrap_or_default(),
                    track.work.as_deref(),
                );
                if let Some(row) = form.row_mut(key) {
                    row.id = track.id.clone();
                    row.rating = track.rating;
                }
            }
        }
        form
    }

    fn key(&mut self) -> u64 {
        self.next_key += 1;
        self.next_key
    }

    fn add_disc(&mut self, open: bool) -> u64 {
        let key = self.key();
        self.discs.push(Disc {
            key,
            open,
            ..Disc::default()
        });
        key
    }

    /// Whether the discs have heading rows.
    pub fn several(&self) -> bool {
        self.discs.len() > 1
    }

    /// Adds a track at the end of a disc, under `work`: with a heading row
    /// of its own when the one above is another, an empty one after a work
    /// for a track that has none.
    fn push(&mut self, disc: usize, title: String, length: String, work: Option<&str>) -> u64 {
        let above = self.discs[disc].rows.iter().rev().find(|row| row.work);
        let above = above.and_then(|row| discs::heading(&row.title));
        if above.as_deref() != work {
            let key = self.key();
            self.discs[disc].rows.push(Row {
                key,
                work: true,
                title: work.unwrap_or_default().to_owned(),
                ..Row::default()
            });
        }
        let key = self.key();
        self.discs[disc].rows.push(Row {
            key,
            title,
            length,
            ..Row::default()
        });
        key
    }

    /// Where a row is: its disc and its place on it.
    fn place(&self, key: u64) -> Option<(usize, usize)> {
        self.discs.iter().enumerate().find_map(|(disc, of)| {
            let at = of.rows.iter().position(|row| row.key == key)?;
            Some((disc, at))
        })
    }

    /// Whether the work heading at `at` on `disc` keeps the tracks under it
    /// from the heading above: without its row they would be under that one.
    fn parts(&self, disc: usize, at: usize) -> bool {
        let rows = &self.discs[disc].rows;
        let above = rows[..at].iter().rev().find(|row| row.work);
        rows[at].work
            && above.is_some_and(|row| discs::heading(&row.title).is_some())
            && rows.get(at + 1).is_some_and(|row| !row.work)
    }

    /// Takes a row away. The tracks of a removed work heading are under
    /// none, as on the phone, never under the heading above: there an empty
    /// one stays in its place.
    fn remove(&mut self, key: u64) {
        let Some((disc, at)) = self.place(key) else {
            return;
        };
        if self.parts(disc, at) {
            self.discs[disc].rows[at].title.clear();
        } else {
            self.discs[disc].rows.remove(at);
        }
    }

    fn row_mut(&mut self, key: u64) -> Option<&mut Row> {
        let (disc, at) = self.place(key)?;
        self.discs[disc].rows.get_mut(at)
    }

    fn disc_at(&self, key: u64) -> Option<usize> {
        self.discs.iter().position(|disc| disc.key == key)
    }

    /// The rows of every disc, in order.
    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.discs.iter().flat_map(|disc| &disc.rows)
    }

    /// What the paste field holds.
    fn pasted(&self) -> Pasted {
        track_paste::parse(&self.paste.text())
    }

    /// Adds a pasted list: a disc it names goes to the dialog's disc of that
    /// number, new ones after the last; tracks without a disc to the last.
    fn add_pasted(&mut self, pasted: Pasted) {
        // Rows left empty make way for the list.
        for disc in &mut self.discs {
            disc.rows.retain(|row| row.work || !row.is_empty());
            if disc.rows.iter().all(|row| row.is_empty()) {
                disc.rows.clear();
            }
        }
        let known = self.discs.len();
        let mut discs = pasted.discs;
        discs.sort_by_key(|disc| disc.number.unwrap_or(0));
        for disc in discs {
            let at = match disc.number {
                Some(number) => (number as usize - 1).min(self.discs.len()),
                None => known - 1,
            };
            if at == self.discs.len() {
                self.add_disc(true);
            }
            if let Some(name) = disc.name.filter(|_| self.discs[at].name.trim().is_empty()) {
                self.discs[at].name = name;
            }
            for track in disc.tracks {
                self.push(at, track.title, track.length, track.work.as_deref());
            }
        }
        let count = self.discs.len();
        for (disc, number) in self.discs.iter_mut().zip(1..).skip(known) {
            disc.open = discs::starts_open(number, count);
        }
    }

    /// What Save stores: the rows with a title in order, with their works,
    /// and the discs' names. Discs without tracks are left out.
    pub fn tracks(&self) -> (Vec<Track>, Option<DiscNames>) {
        let mut names = DiscNames::new();
        let mut tracks = Vec::new();
        for (disc, number) in self.discs.iter().zip(1..) {
            names.insert(number, disc.name.clone());
            for (row, work) in disc.tracks() {
                tracks.push(Track {
                    disc: Some(number),
                    n: None,
                    title: row.title.trim().to_owned(),
                    work,
                    length: Some(row.length.trim().to_owned()).filter(|l| !l.is_empty()),
                    id: row.id.clone(),
                    rating: row.rating,
                });
            }
        }
        discs::numbered(tracks, &names)
    }

    /// The list as it stands, top to bottom. A closed disc shows only the
    /// row that is being dragged into it.
    fn slots(&self) -> Vec<Slot> {
        let mut slots = Vec::new();
        for (at, disc) in self.discs.iter().enumerate() {
            if self.several() {
                slots.push(Slot::Head(at));
            }
            let open = disc.open || !self.several();
            for (row, of) in disc.rows.iter().enumerate() {
                if open || self.dragging == Some(of.key) {
                    slots.push(Slot::Row(at, row));
                }
            }
            if open && self.several() {
                slots.push(Slot::Actions(at));
            }
        }
        slots
    }

    /// Moves the row in hand to where the pointer is, `y` px down the list:
    /// into the place of the row there, to the top of a disc from its
    /// heading row, to its end from the line under it or from the heading
    /// of a closed one.
    fn drag_to(&mut self, y: f32) {
        let Some((from_disc, from)) = self.dragging.and_then(|key| self.place(key)) else {
            return;
        };
        let slots = self.slots();
        let mut top = 0.0;
        let under = slots.iter().find(|slot| {
            top += slot.height();
            y < top
        });
        let Some(slot) = under.or(slots.last()) else {
            return;
        };
        let (disc, at) = match *slot {
            Slot::Row(disc, at) => (disc, at),
            Slot::Head(disc) if self.discs[disc].open => (disc, 0),
            Slot::Head(disc) | Slot::Actions(disc) => (disc, usize::MAX),
        };
        if (disc, at) == (from_disc, from) {
            return;
        }
        let row = self.discs[from_disc].rows.remove(from);
        let rows = &mut self.discs[disc].rows;
        rows.insert(at.min(rows.len()), row);
    }

    /// Esc: the menu or the name being typed closes before the dialog.
    pub fn dismiss_inner(&mut self) -> bool {
        self.menu.take().is_some() || self.renaming.take().is_some()
    }
}

fn title_id(key: u64) -> String {
    format!("track-title-{key}")
}

fn name_id(key: u64) -> String {
    format!("disc-name-{key}")
}

/// Opens the dialog on the album.
pub fn open(app: &mut App, id: &str) {
    if let Some(album) = app.repo.library().entry(id) {
        app.library.track_rating_open = None;
        app.dialog = Some(Dialog::Tracks(Box::new(Form::open(album))));
    }
}

/// The key of the open dialog's row at a place in the whole list, and of the
/// disc at one, for the tests, the captures and the tour. 0, which no row
/// and no disc has, when there is none.
pub fn row_key(app: &App, at: usize) -> u64 {
    match &app.dialog {
        Some(Dialog::Tracks(form)) => form.rows().nth(at).map_or(0, |row| row.key),
        _ => 0,
    }
}

pub fn disc_key(app: &App, at: usize) -> u64 {
    match &app.dialog {
        Some(Dialog::Tracks(form)) => form.discs.get(at).map_or(0, |disc| disc.key),
        _ => 0,
    }
}

/// Whether a row of the open dialog is being dragged.
pub fn dragging(app: &App) -> bool {
    matches!(&app.dialog, Some(Dialog::Tracks(form)) if form.dragging.is_some())
}

/// Whether a removed disc can come back: its toast shows.
pub fn can_undo(app: &App) -> bool {
    matches!(&app.dialog, Some(Dialog::Tracks(form)) if form.removed.is_some())
}

/// Takes the toast away once it has had its time.
pub fn settle(app: &mut App, now: Instant) {
    if let Some(Dialog::Tracks(form)) = &mut app.dialog
        && form
            .removed
            .as_ref()
            .is_some_and(|removed| now >= removed.until)
    {
        form.removed = None;
    }
}

pub fn update(app: &mut App, message: Message) -> Task<AppMessage> {
    let now = app.now;
    let Some(Dialog::Tracks(form)) = &mut app.dialog else {
        return Task::none();
    };
    match message {
        Message::Title(key, title) => {
            if let Some(row) = form.row_mut(key) {
                row.title = title;
            }
        }
        Message::Length(key, length) => {
            if let Some(row) = form.row_mut(key) {
                row.length = length
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == ':')
                    .take(LENGTH_MAX)
                    .collect();
            }
        }
        Message::Remove(key) => form.remove(key),
        Message::Add(disc) => {
            if let Some(at) = form.disc_at(disc) {
                let last = form.discs[at].rows.len();
                return add_row(form, at, last, false);
            }
        }
        Message::AddWork(disc) => {
            if let Some(at) = form.disc_at(disc) {
                let last = form.discs[at].rows.len();
                return add_row(form, at, last, true);
            }
        }
        Message::AddDisc => {
            form.add_disc(true);
        }
        Message::Next(key) => {
            if let Some((disc, at)) = form.place(key) {
                return match form.discs[disc].rows.get(at + 1) {
                    Some(row) => operation::focus(title_id(row.key)),
                    None => add_row(form, disc, at + 1, false),
                };
            }
        }
        Message::ToggleDisc(key) => {
            if let Some(at) = form.disc_at(key) {
                form.discs[at].open = !form.discs[at].open;
            }
        }
        Message::Menu(disc) => form.menu = disc,
        Message::Rename(key) => {
            form.menu = None;
            form.renaming = Some(key);
            return operation::focus(name_id(key));
        }
        Message::DiscName(key, name) => {
            if let Some(at) = form.disc_at(key) {
                form.discs[at].name = name;
            }
        }
        Message::RenameDone => form.renaming = None,
        Message::MoveUp(key) => {
            form.menu = None;
            if let Some(at) = form.disc_at(key).filter(|at| *at > 0) {
                form.discs.swap(at, at - 1);
            }
        }
        Message::MoveDown(key) => {
            form.menu = None;
            if let Some(at) = form.disc_at(key).filter(|at| at + 1 < form.discs.len()) {
                form.discs.swap(at, at + 1);
            }
        }
        Message::RemoveDisc(key) => {
            form.menu = None;
            if let Some(at) = form.disc_at(key).filter(|_| form.several()) {
                let disc = form.discs.remove(at);
                form.removed = Some(Removed {
                    text: format!(
                        "Removed {}",
                        discs::disc_title(at as u32 + 1, Some(&disc.name))
                    ),
                    disc,
                    at,
                    until: now + TOAST_TIME,
                });
            }
        }
        Message::Undo => {
            if let Some(Removed { disc, at, .. }) = form.removed.take() {
                form.discs.insert(at.min(form.discs.len()), disc);
            }
        }
        Message::Paste(action) => form.paste.perform(action),
        Message::AddPasted => {
            let pasted = form.pasted();
            if pasted.track_count() > 0 {
                form.add_pasted(pasted);
                form.paste = text_editor::Content::new();
            }
        }
        Message::Grab(key) => form.dragging = form.place(key).map(|_| key),
        Message::DragTo(y) => form.drag_to(y),
        Message::Drop => form.dragging = None,
        Message::Save => {
            let (tracks, names) = form.tracks();
            let album = form.id.clone();
            app.dialog = None;
            let changed = app.repo.library().entry(&album).is_some_and(|entry| {
                entry.tracks.as_deref().unwrap_or_default() != tracks || entry.disc_names != names
            });
            if changed {
                app.apply(Operation::SetTracks {
                    album,
                    tracks,
                    disc_names: names.unwrap_or_default(),
                });
            }
        }
    }
    Task::none()
}

/// A new row at a place on a disc, with the cursor in it.
fn add_row(form: &mut Form, disc: usize, at: usize, work: bool) -> Task<AppMessage> {
    let key = form.key();
    let row = Row {
        key,
        work,
        ..Row::default()
    };
    form.discs[disc].rows.insert(at, row);
    operation::focus(title_id(key))
}

fn msg(message: Message) -> AppMessage {
    AppMessage::Entry(EntryMessage::Tracks(message))
}

/// The toast over the dialog: "Removed Disc 2", with Undo.
pub fn toast<'a>(app: &'a App) -> Element<'a, AppMessage> {
    let removed = match &app.dialog {
        Some(Dialog::Tracks(form)) => form.removed.as_ref(),
        _ => None,
    };
    match removed {
        Some(removed) => ui::toast(
            &removed.text,
            ("Undo", msg(Message::Undo)),
            None,
            (0.0, app.window.width, 0.0),
            &app.tokens(),
        ),
        None => space().into(),
    }
}

/// A track's row: the grip, its number on the disc, its title and length, ✕.
fn track_row<'a>(track: &'a Row, number: usize, tokens: &Tokens) -> Element<'a, AppMessage> {
    let key = track.key;
    let title = ui::text_field(
        "Title",
        &track.title,
        move |title| msg(Message::Title(key, title)),
        font::REGULAR,
        tokens,
    )
    .id(title_id(key))
    .on_submit(msg(Message::Next(key)))
    .size(14)
    .padding([7, 10]);
    let length = ui::text_field(
        "0:00",
        &track.length,
        move |length| msg(Message::Length(key, length)),
        font::REGULAR,
        tokens,
    )
    .on_submit(msg(Message::Next(key)))
    .align_x(iced::alignment::Horizontal::Right)
    .size(13)
    .padding([7, 10])
    .width(70);
    let number = ui::figure(number.to_string(), 12.0, tokens.sub);
    let fields = row![title, length].spacing(PART_GAP);
    row_frame(key, Some(number.into()), fields.into(), true, tokens)
}

/// A work heading's row: one wide field, and no number.
fn work_row<'a>(heading: &'a Row, removable: bool, tokens: &Tokens) -> Element<'a, AppMessage> {
    let key = heading.key;
    let title = ui::text_field(
        "Work heading (empty: the tracks below are under none)",
        &heading.title,
        move |title| msg(Message::Title(key, title)),
        font::SEMIBOLD,
        tokens,
    )
    .id(title_id(key))
    .on_submit(msg(Message::Next(key)))
    .size(14)
    .padding([7, 10]);
    row_frame(key, None, title.into(), removable, tokens)
}

fn row_frame<'a>(
    key: u64,
    number: Option<Element<'a, AppMessage>>,
    fields: Element<'a, AppMessage>,
    removable: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let remove: Element<'a, AppMessage> = if removable {
        ui::icon_button(Icon::Close, 14.0, tokens, msg(Message::Remove(key)))
    } else {
        // As wide as the button, so the fields stay in one column.
        space().width(30).into()
    };
    let grip = mouse_area(
        container(ui::icon(Icon::Grip, 14.0, tokens.sub))
            .center_y(ROW_H)
            .center_x(GRIP_W),
    )
    .on_press(msg(Message::Grab(key)));
    row![
        grip,
        container(number.unwrap_or_else(|| space().into()))
            .width(NUMBER_W)
            .align_x(iced::alignment::Horizontal::Right),
        fields,
        remove,
    ]
    .spacing(PART_GAP)
    .align_y(Center)
    .height(ROW_H)
    .into()
}

/// "+ Add track" and "+ Add work heading" of a disc.
fn add_links<'a>(disc: u64, tokens: &Tokens) -> iced::widget::Row<'a, AppMessage> {
    row![
        ui::header_link("+ Add track", false, tokens, msg(Message::Add(disc))),
        ui::header_link(
            "+ Add work heading",
            false,
            tokens,
            msg(Message::AddWork(disc))
        ),
    ]
    .spacing(18)
    .align_y(Center)
}

/// A disc's heading row: the chevron, its number and name (or the field that
/// changes it), what is on it, and its menu.
fn disc_head<'a>(form: &'a Form, at: usize, tokens: &Tokens) -> Element<'a, AppMessage> {
    let disc = &form.discs[at];
    let key = disc.key;
    let number = at as u32 + 1;
    let tracks = disc.tracks();
    let total = discs::total(tracks.iter().map(|(row, _)| Some(row.length.as_str())));
    let mut about = discs::tracks_text(tracks.len());
    if let Some(total) = total {
        about = format!("{about} · {total}");
    }
    let works = disc.works().filter(|_| !disc.open);
    let chevron = if disc.open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let (sub, plain) = (tokens.sub, tokens.text);
    let heading: Element<'a, AppMessage> = if form.renaming == Some(key) {
        let name = ui::text_field(
            "Name, for example Bonus tracks",
            &disc.name,
            move |name| msg(Message::DiscName(key, name)),
            font::BOLD,
            tokens,
        )
        .id(name_id(key))
        .on_submit(msg(Message::RenameDone))
        .size(14)
        .padding([4, 8]);
        row![
            row![
                ui::icon(chevron, 13.0, sub),
                text(format!("Disc {number} ·")).size(14).font(font::BOLD),
            ]
            .spacing(4)
            .align_y(Center),
            name,
        ]
        .spacing(7)
        .align_y(Center)
        .padding([0, 4])
        .height(Fill)
        .into()
    } else {
        let title = discs::disc_title(number, Some(&disc.name));
        // A long name leaves room for the counts, and the works are cut
        // before the counts are.
        let words = iced::widget::responsive(move |room| {
            let title = ui::one_line(&title, "", 14.0, font::BOLD, room.width * 0.6, false);
            let left = room.width - ui::text_width(&title, 14.0, font::BOLD) - 10.0;
            let about = match &works {
                Some(works) => {
                    let tail = format!(" · {about}");
                    ui::one_line(works, &tail, 12.5, font::REGULAR, left, false)
                }
                None => ui::one_line(&about, "", 12.5, font::REGULAR, left, false),
            };
            row![
                text(title)
                    .size(14)
                    .font(font::BOLD)
                    .color(plain)
                    .wrapping(text::Wrapping::None),
                ui::figure(about, 12.5, sub).wrapping(text::Wrapping::None),
            ]
            .spacing(10)
            .align_y(Center)
            .height(Fill)
            .into()
        });
        let fill = tokens.selection;
        button(
            row![ui::icon(chevron, 13.0, sub), words]
                .spacing(4)
                .align_y(Center)
                .height(Fill),
        )
        .width(Fill)
        .height(Fill)
        .padding([0, 4])
        .on_press(msg(Message::ToggleDisc(key)))
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(Background::Color(fill)),
            border: Border::default().rounded(6),
            ..button::Style::default()
        })
        .focusable(6.0, tokens)
    };
    let open = form.menu == Some(key);
    let toggled = (!open).then_some(key);
    let menu = open.then(|| disc_menu(key, at, form.discs.len(), tokens));
    let more = Popover::new(
        ui::icon_button(Icon::More, 16.0, tokens, msg(Message::Menu(toggled))),
        menu,
    )
    .align(Align::End)
    .on_dismiss(msg(Message::Menu(None)));
    let line = tokens.line;
    let top = container(space())
        .width(Fill)
        .height(1)
        .style(move |_| container::Style {
            background: (at > 0).then_some(Background::Color(line)),
            ..container::Style::default()
        });
    column![
        top,
        container(row![heading, more].spacing(PART_GAP).align_y(Center))
            .height(HEAD_H - 1.0)
            .padding([4, 0]),
    ]
    .into()
}

/// Rename…, Move up, Move down, and Remove disc in the danger color.
fn disc_menu<'a>(key: u64, at: usize, count: usize, tokens: &Tokens) -> Element<'a, AppMessage> {
    let item = |label: &str, disabled: bool, danger: bool, message: Message| {
        let look = RowLook {
            label: label.to_owned(),
            danger,
            disabled,
            ..RowLook::default()
        };
        context::menu_row(look, tokens, msg(message))
    };
    let rows = [
        item("Rename…", false, false, Message::Rename(key)),
        item("Move up", at == 0, false, Message::MoveUp(key)),
        item("Move down", at + 1 == count, false, Message::MoveDown(key)),
        context::separator(tokens),
        item("Remove disc", false, true, Message::RemoveDisc(key)),
    ];
    context::menu(None, rows, MENU_W, tokens)
}

/// The rows, with the heading rows of several discs, in the order and the
/// heights of `Form::slots`.
fn list<'a>(form: &'a Form, tokens: &Tokens) -> Element<'a, AppMessage> {
    let hover = tokens.hover;
    let mut rows = Column::new();
    let mut number = 0;
    for slot in form.slots() {
        let content = match slot {
            Slot::Head(at) => {
                number = 0;
                disc_head(form, at, tokens)
            }
            Slot::Row(disc, at) => {
                let of = &form.discs[disc].rows[at];
                let row = if of.work {
                    // An empty heading that parts the tracks under it from
                    // the work above has nothing left to take away.
                    let empty = discs::heading(&of.title).is_none();
                    work_row(of, !(empty && form.parts(disc, at)), tokens)
                } else {
                    number += 1;
                    track_row(of, number, tokens)
                };
                // The row in hand stands out from the ones it passes.
                let held = form.dragging == Some(of.key);
                container(row)
                    .style(move |_| container::Style {
                        background: held.then_some(Background::Color(hover)),
                        border: Border::default().rounded(8),
                        ..container::Style::default()
                    })
                    .into()
            }
            Slot::Actions(at) => add_links(form.discs[at].key, tokens)
                .padding(Padding::ZERO.left(GRIP_W + NUMBER_W + 2.0 * PART_GAP - 2.0))
                .into(),
        };
        rows = rows.push(container(content).height(slot.height()));
    }
    let mut area = mouse_area(rows);
    if form.dragging.is_some() {
        area = area.on_move(|point| msg(Message::DragTo(point.y)));
    }
    ui::scroll(container(area).padding(Padding::ZERO.right(10))).into()
}

pub fn view<'a>(app: &'a App, form: &'a Form) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let album = app.repo.library().entry(&form.id);
    let name = album.map_or(String::new(), |album| match album.creator.as_deref() {
        Some(artist) => format!("{} · {artist}. ", album.title),
        None => format!("{}. ", album.title),
    });
    let why = if album.is_some_and(|album| album.source.is_some()) {
        "This list is your own, so it shows instead of the online one."
    } else {
        "This album has no online match, so the list is yours to keep."
    };
    let lead = text(format!("{name}{why} Saved with the album in library.json."))
        .size(13.5)
        .line_height(1.45)
        .color(tokens.sub);

    let several = form.several();
    let rows: Element<'a, AppMessage> = if !several && form.rows().next().is_none() {
        text("No tracks yet. Add them one by one, or paste a whole list below.")
            .size(13)
            .color(tokens.sub)
            .into()
    } else {
        let most = if several {
            (app.window.height - AROUND).max(ROWS_MIN_H)
        } else {
            ROWS_MAX_H
        };
        container(list(form, &tokens)).max_height(most).into()
    };
    let add_disc = ui::header_link("+ Add disc", false, &tokens, msg(Message::AddDisc));
    let add = if several {
        row![add_disc]
    } else {
        add_links(form.discs[0].key, &tokens).push(add_disc)
    };

    let pasted = form.pasted();
    let count = pasted.track_count();
    let paste_label = match count {
        0 => "Add from paste".to_owned(),
        1 => "Add 1 track".to_owned(),
        n => format!("Add {n} tracks"),
    };
    let help = "Disc numbers (2-5, CD2), work headings and lengths are picked up; credit lines like “Piano – …” are left out.";
    let help = match pasted.found() {
        Some(found) => format!("{help} {found}"),
        None => help.to_owned(),
    };
    let editor = text_editor(&form.paste)
        .placeholder(
            "One track per line, e.g. from Wikipedia or Discogs:\n1. Hometown Glory 4:31\n2. I'll Be Waiting 4:07",
        )
        .on_action(|action| msg(Message::Paste(action)))
        .font(font::REGULAR)
        .height(84)
        .padding([8, 10])
        .size(13)
        .style(move |_, status| text_editor::Style {
            background: Background::Color(tokens.field),
            border: Border::default().rounded(8).width(1).color(match status {
                text_editor::Status::Focused { .. } => tokens.accent,
                _ => tokens.line,
            }),
            placeholder: tokens.sub,
            value: tokens.text,
            selection: tokens.selection,
        });
    let paste = column![
        text("Paste a list")
            .size(12.5)
            .font(font::SEMIBOLD)
            .color(tokens.sub),
        editor,
        row![
            text(help).size(12).color(tokens.sub).width(Fill),
            ui::sized_button(
                paste_label,
                ButtonKind::Outline,
                32.0,
                tokens,
                (count > 0).then(|| msg(Message::AddPasted)),
            ),
        ]
        .spacing(10)
        .align_y(Center),
    ]
    .spacing(6);

    let line = tokens.line;
    let divider = rule::horizontal(1).style(move |_| rule::Style {
        color: line,
        radius: 0.0.into(),
        fill_mode: rule::FillMode::Full,
        snap: true,
    });
    let body = column![lead, rows, add, divider, paste].spacing(14);
    let footer = row![
        space::horizontal(),
        ui::labeled_button(
            "Cancel",
            ButtonKind::Outline,
            tokens,
            Some(AppMessage::Entry(EntryMessage::Close)),
        ),
        ui::labeled_button(
            "Save",
            ButtonKind::Primary,
            tokens,
            Some(msg(Message::Save))
        ),
    ]
    .spacing(10);
    ui::dialog(
        "Tracks",
        body,
        footer,
        WIDTH,
        &tokens,
        AppMessage::Entry(EntryMessage::Close),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(titles: &[&str]) -> Form {
        let mut form = Form::empty("music/album");
        for title in titles {
            form.push(0, (*title).to_owned(), String::new(), None);
        }
        form
    }

    /// Each disc's rows, a work heading in brackets.
    fn shown(form: &Form) -> Vec<Vec<String>> {
        let rows = |disc: &Disc| {
            let rows = disc.rows.iter().map(|row| match row.work {
                true => format!("[{}]", row.title),
                false => row.title.clone(),
            });
            rows.collect()
        };
        form.discs.iter().map(rows).collect()
    }

    fn key_of(form: &Form, title: &str) -> u64 {
        form.rows().find(|row| row.title == title).unwrap().key
    }

    /// The cases both apps run (`tracks.json`): a removed heading leaves
    /// its tracks under none.
    #[test]
    fn a_removed_work_heading_leaves_its_tracks_without_one() {
        let cases = crate::fixtures::shared_cases("tracks.json");
        for case in cases["headings"].as_array().unwrap() {
            let name = &case["name"];
            let library = crate::model::codec::decode(crate::fixtures::LIBRARY_JSON).unwrap();
            let mut album = library.entry("music/dirt-alice-in-chains").unwrap().clone();
            album.tracks = serde_json::from_value(case["before"].clone()).unwrap();
            let mut form = Form::open(&album);
            for heading in case["remove"].as_array().unwrap() {
                form.remove(key_of(&form, heading.as_str().unwrap()));
            }
            let works: Vec<_> = form
                .tracks()
                .0
                .into_iter()
                .map(|track| track.work)
                .collect();
            let expected: Vec<Option<String>> =
                serde_json::from_value(case["works"].clone()).unwrap();
            assert_eq!(works, expected, "{name}");
        }
    }

    #[test]
    fn saving_numbers_the_titled_rows_and_keeps_their_ratings() {
        let mut form = form(&["  One ", "", "Three"]);
        form.discs[0].rows[2].rating = Some(9);
        form.discs[0].rows[2].length = "3:05".into();
        form.discs[0].name = "Alone".into();
        let (tracks, names) = form.tracks();
        assert_eq!(tracks.len(), 2);
        assert_eq!((tracks[0].n, tracks[0].title.as_str()), (Some(1), "One"));
        assert_eq!(tracks[0].length, None);
        assert_eq!(
            (tracks[1].n, tracks[1].length.as_deref(), tracks[1].rating),
            (Some(2), Some("3:05"), Some(9))
        );
        // One disc is not written, nor its name.
        assert!(tracks.iter().all(|track| track.disc.is_none()));
        assert_eq!(names, None);
    }

    #[test]
    fn saving_numbers_each_disc_and_drops_what_is_empty() {
        let mut form = form(&["One", "Two"]);
        for _ in 0..3 {
            form.add_disc(true);
        }
        // Disc 2 stays empty; Disc 3 has a heading without tracks alone.
        let empty = form.key();
        form.discs[2].rows.push(Row {
            key: empty,
            work: true,
            title: "Nothing".into(),
            ..Row::default()
        });
        form.push(3, "Three".into(), String::new(), Some("Suite"));
        form.push(3, "Four".into(), String::new(), None);
        form.discs[3].name = " Bonus tracks ".into();
        assert_eq!(shown(&form)[3], ["[Suite]", "Three", "[]", "Four"]);
        let (tracks, names) = form.tracks();
        let saved: Vec<_> = tracks
            .iter()
            .map(|t| (t.disc, t.n, t.title.as_str(), t.work.as_deref()))
            .collect();
        assert_eq!(
            saved,
            [
                (Some(1), Some(1), "One", None),
                (Some(1), Some(2), "Two", None),
                (Some(2), Some(1), "Three", Some("Suite")),
                (Some(2), Some(2), "Four", None),
            ]
        );
        assert_eq!(names, Some(DiscNames::from([(2, "Bonus tracks".into())])));
    }

    #[test]
    fn a_stored_list_opens_as_it_is_and_saves_the_same() {
        let mut album = crate::lookup::fake::karajan();
        let form = Form::open(&album);
        assert_eq!(form.discs.len(), 13);
        let open: Vec<bool> = form.discs.iter().map(|disc| disc.open).collect();
        assert!(open[0] && !open[1..].contains(&true), "only Disc 1");
        assert_eq!(form.tracks(), (album.tracks.clone().unwrap(), None));
        // Two discs both start open.
        album.tracks.as_mut().unwrap().retain(|t| t.disc < Some(3));
        assert!(Form::open(&album).discs.iter().all(|disc| disc.open));
    }

    #[test]
    fn a_row_is_dragged_within_a_disc_and_to_another() {
        let mut form = form(&["One", "Two", "Three"]);
        form.add_disc(true);
        form.push(1, "Four".into(), String::new(), Some("Suite"));
        // Down the list: 40 for the heading, 40 a row, 30 for the links.
        form.dragging = Some(key_of(&form, "One"));
        form.drag_to(40.0 + 2.5 * 40.0);
        assert_eq!(shown(&form)[0], ["Two", "Three", "One"]);
        // Over Disc 2's heading: the top of the disc, before its work.
        form.drag_to(40.0 + 3.0 * 40.0 + 30.0 + 20.0);
        assert_eq!(
            shown(&form),
            [vec!["Two", "Three"], vec!["One", "[Suite]", "Four"]]
        );
        // The same place again changes nothing.
        form.drag_to(40.0 + 3.0 * 40.0 + 30.0 + 20.0);
        assert_eq!(shown(&form)[1], ["One", "[Suite]", "Four"]);
        // Past the end, and back to the first disc's end from its links.
        form.drag_to(9000.0);
        assert_eq!(shown(&form)[1], ["[Suite]", "Four", "One"]);
        form.drag_to(40.0 + 2.0 * 40.0 + 10.0);
        assert_eq!(shown(&form)[0], ["Two", "Three", "One"]);
        // A work heading goes the same way.
        form.dragging = Some(key_of(&form, "Suite"));
        form.drag_to(45.0);
        assert_eq!(
            shown(&form),
            [vec!["[Suite]", "Two", "Three", "One"], vec!["Four"]]
        );
    }

    #[test]
    fn a_row_dragged_onto_a_closed_disc_goes_to_its_end() {
        let mut form = form(&["One", "Two"]);
        for disc in 1..3 {
            form.add_disc(false);
            form.push(disc, format!("On {disc}"), String::new(), None);
        }
        form.dragging = Some(key_of(&form, "One"));
        let heading = 40.0 + 2.0 * 40.0 + 30.0 + 20.0;
        form.drag_to(heading);
        assert_eq!(shown(&form)[1], ["On 1", "One"]);
        // It shows under the heading while it is held, so the pointer is
        // over it and not over the disc after.
        form.drag_to(heading);
        assert_eq!(shown(&form)[1], ["On 1", "One"]);
        assert!(form.slots().contains(&Slot::Row(1, 1)));
        form.dragging = None;
        assert!(!form.slots().contains(&Slot::Row(1, 1)));
    }

    #[test]
    fn a_pasted_list_goes_to_its_discs() {
        // Without discs: after the tracks of the last one.
        let mut own = form(&["One", ""]);
        own.add_pasted(track_paste::parse("1. Two\n2. Three"));
        assert_eq!(shown(&own), [["One", "Two", "Three"]]);
        // With them: each to the disc of its number, made when it is new.
        own.add_pasted(track_paste::parse("Disc 1\nFour\nDisc 2: Live\nFive\nSix"));
        assert_eq!(
            shown(&own),
            [vec!["One", "Two", "Three", "Four"], vec!["Five", "Six"]]
        );
        assert_eq!(own.discs[1].name, "Live");
        assert!(own.discs.iter().all(|disc| disc.open));
        // Only a disc the list calls 5: the next one here.
        own.add_pasted(track_paste::parse("CD5-1 Seven\nCD5-2 Eight"));
        assert_eq!(shown(&own)[2], ["Seven", "Eight"]);
        assert!(!own.discs[2].open, "of three only the first starts open");
    }
}
