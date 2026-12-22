//! Settings › Library data: the page behind the row of that name, with what
//! the background check found about the online links (`link_check`,
//! `matches.json`) and the owner's own covers (`your_covers`). Its dialogs
//! are the Album match review with a pager (`entry::review`), the broken
//! links ([`broken`]), and the two lists here: what Libri relinked by
//! itself, and the albums it suggests nothing for.

pub mod broken;

use std::collections::{BTreeSet, HashMap};

use iced::widget::{
    Column, Row, button, column, container, operation, row, scrollable, space, text,
};
use iced::{Background, Center, Element, Fill, Padding, Task};

use super::entry::{self, review};
use super::settings::{self, rail, section, setting};
use super::shell::shell;
use crate::album_match::count_of;
use crate::app::{App, Message as AppMessage};
use crate::artwork::Wants;
use crate::link_check::{compare, snapshot};
use crate::matches::{Edit, Reason, Relinked};
use crate::model::{Date, Entry, EntryKind, MediaType};
use crate::theme::{self, Tokens, font, size};
use crate::ui::{self, ButtonKind, Icon};

/// The page's scroll area, for the rail's jumps.
pub const SCROLL_ID: &str = "library-data-scroll";
pub const SECTIONS: [&str; 2] = ["Online links", "Your covers"];

/// The width of the dialogs, and the room kept around one.
const WIDTH: f32 = 800.0;
const MARGIN: f32 = 30.0;
/// How far a dialog's first lines run into its right padding.
const HEAD_PAST: f32 = 12.0;
/// A row of the two lists.
const ROW_H: f32 = 66.0;
const COVER_W: f32 = 30.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub place: settings::Place,
    pub dialog: Option<Dialog>,
    /// The links relinked that were not seen before the page was opened:
    /// its badge counts them until the page is left.
    pub fresh: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    Broken(broken::State),
    /// What the tracks say for each album relinked, read once.
    Relinked(HashMap<String, String>),
    Stopped,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// A rail link: scrolls to the section.
    Jump(usize),
    Scrolled {
        offset: f32,
        at_end: bool,
    },
    Measured(Vec<f32>),
    /// "Settings", back to it.
    Back,
    /// The buttons of the four rows.
    Suggestions,
    Broken,
    Relinked,
    Stopped,
    /// Done, the X or a click beside a dialog.
    Close,
    OnBroken(broken::Message),
    /// "Undo" on a link Libri replaced.
    Undo(String),
    /// "Review season split".
    ReviewSplit(String),
    /// "Suggest again".
    Resume(String),
}

fn msg(message: Message) -> AppMessage {
    AppMessage::Settings(settings::Message::Data(message))
}

/// Opens the page: what it lists counts as seen from now on.
pub fn open(app: &mut App) {
    let library = app.repo.library();
    let fresh = app.matches.matches.relinked(library).into_iter();
    let fresh = fresh.filter(|(_, row)| !row.seen);
    app.settings_page.data = Some(State {
        fresh: fresh.map(|(entry, _)| entry.id.clone()).collect(),
        ..State::default()
    });
    app.links_seen();
}

pub fn update(app: &mut App, message: Message) -> Task<AppMessage> {
    let Some(page) = &mut app.settings_page.data else {
        return Task::none();
    };
    match message {
        Message::Jump(index) => {
            if let Some(&top) = page.place.tops.get(index) {
                let offset = scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(top),
                };
                return operation::scroll_to(SCROLL_ID, offset);
            }
        }
        Message::Scrolled { offset, at_end } => {
            page.place.offset = offset;
            page.place.at_end = at_end;
        }
        Message::Measured(tops) => page.place.tops = tops,
        Message::Back => app.settings_page.data = None,
        Message::Suggestions => return review::update(app, review::Message::Queue),
        Message::Broken => {
            let library = app.repo.library();
            let first = app.matches.matches.broken(library);
            let first = first
                .first()
                .map(|(entry, _)| broken::State::new(&entry.id));
            page.dialog = first.map(Dialog::Broken);
        }
        Message::Relinked => {
            let tracks = tracks_said(app);
            if let Some(page) = &mut app.settings_page.data {
                page.dialog = Some(Dialog::Relinked(tracks));
            }
        }
        Message::Stopped => page.dialog = Some(Dialog::Stopped),
        Message::Close => page.dialog = None,
        Message::OnBroken(message) => return broken::update(app, message),
        Message::Undo(id) => {
            app.undo_relink(&id);
            close_empty(app);
        }
        Message::ReviewSplit(id) => {
            let form = entry::update(app, entry::Message::Edit(id));
            let split = entry::update(app, entry::Message::OpenSplit);
            return Task::batch([form, split]);
        }
        Message::Resume(id) => {
            app.change_links(Edit::Resume { id });
            close_empty(app);
        }
    }
    Task::none()
}

/// Closes a list the last row of which went.
fn close_empty(app: &mut App) {
    let (library, matches) = (app.repo.library(), &app.matches.matches);
    let empty = match app
        .settings_page
        .data
        .as_ref()
        .and_then(|p| p.dialog.as_ref())
    {
        Some(Dialog::Relinked(_)) => matches.relinked(library).is_empty(),
        Some(Dialog::Stopped) => matches.quiet(library).is_empty(),
        _ => false,
    };
    if empty && let Some(page) = &mut app.settings_page.data {
        page.dialog = None;
    }
}

/// Esc: the dialog, else the page. False when the page is not open.
pub fn dismiss(app: &mut App) -> bool {
    let Some(page) = &mut app.settings_page.data else {
        return false;
    };
    if page.dialog.take().is_none() {
        app.settings_page.data = None;
    }
    true
}

/// For each album relinked, what its tracks said for it: "All 11 tracks
/// match." Known where the relink was made.
fn tracks_said(app: &App) -> HashMap<String, String> {
    let rows = app.matches.matches.relinked(app.repo.library());
    let said = rows.into_iter().filter_map(|(entry, row)| {
        let (last, now) = app.relinked_records(entry, row)?;
        let all = last.tracks.len();
        let matched = compare::matched_tracks(&last, &now);
        let said = match all {
            0 => return None,
            1 => "The one track matches.".to_owned(),
            all if all == matched => format!("All {all} tracks match."),
            all => format!("{matched} of {all} tracks match."),
        };
        Some((entry.id.clone(), said))
    });
    said.collect()
}

/// The counts the Settings row and the page's rows go by.
pub struct Counts {
    pub suggestions: usize,
    pub broken: usize,
    pub relinked: usize,
    /// Of those, the ones not seen yet.
    pub fresh: usize,
    pub stopped: usize,
}

impl Counts {
    pub fn of(app: &App) -> Counts {
        let (library, matches) = (app.repo.library(), &app.matches.matches);
        let relinked = matches.relinked(library);
        Counts {
            suggestions: matches.suggestions(library).len(),
            broken: matches.broken(library).len(),
            fresh: relinked.iter().filter(|(_, row)| !row.seen).count(),
            relinked: relinked.len(),
            stopped: matches.quiet(library).len(),
        }
    }

    /// "5 suggestions and 2 broken links to review".
    fn waiting(&self) -> String {
        let some = |count: usize, what: &str| (count > 0).then(|| count_of(count, what));
        let review = [
            some(self.suggestions, "suggestion"),
            some(self.broken, "broken link"),
        ];
        let review: Vec<String> = review.into_iter().flatten().collect();
        match (review.is_empty(), self.fresh) {
            (false, _) => format!("{} to review", review.join(" and ")),
            (true, 0) => "Nothing to review".to_owned(),
            (true, 1) => "1 link relinked automatically".to_owned(),
            (true, fresh) => format!("{fresh} links relinked automatically"),
        }
    }
}

/// The row on Settings that opens the page.
pub fn settings_row<'a>(app: &App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let counts = Counts::of(app);
    ui::page_row(
        "Covers, photos and online links",
        counts.suggestions + counts.broken + counts.fresh,
        counts.waiting(),
        tokens,
        AppMessage::Settings(settings::Message::OpenLibraryData),
    )
}

pub fn view<'a>(app: &'a App, page: &'a State) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let header = container(
        row![
            ui::back_to("Settings", tokens, msg(Message::Back)),
            ui::heading("Library data", &tokens),
            space::horizontal(),
            text("Changes apply right away").size(13).color(tokens.sub),
        ]
        .spacing(14)
        .align_y(Center),
    )
    .height(64)
    .padding(Padding::new(0.0).left(40).right(28));
    let sections = ui::Groups::new(
        [
            online_links(app, page, &tokens),
            section(
                SECTIONS[1],
                vec![setting(
                    "Covers you uploaded",
                    "They live in `covers/<type>/`, next to library.json. Artist photos are in `covers/artists/`."
                        .into(),
                    super::your_covers::group(app, &tokens),
                    &tokens,
                )],
                22.0,
                0.0,
                44.0,
            ),
        ],
        |measure| msg(Message::Measured(measure.tops)),
    );
    let scroll = ui::scroll(
        container(container(sections).max_width(860))
            .width(Fill)
            .padding(Padding::new(0.0).left(40).right(40).bottom(48)),
    )
    .id(SCROLL_ID)
    .on_scroll(|viewport| {
        let offset = viewport.absolute_offset().y;
        let at_end = offset + viewport.bounds().height >= viewport.content_bounds().height - 1.0;
        msg(Message::Scrolled { offset, at_end })
    })
    .height(Fill);
    let links = rail(
        SECTIONS,
        page.place.current_section(),
        |index| msg(Message::Jump(index)),
        &tokens,
    );
    let content = column![header, row![scroll, links]];
    // A dialog of the library's own (the review, a lookup, the form) takes
    // the place of the page's until it closes.
    let dialog = page.dialog.as_ref().filter(|_| app.dialog.is_none());
    let (dialog, close) = match dialog {
        Some(dialog) => {
            let view = match dialog {
                Dialog::Broken(state) => broken::view(app, state, &tokens),
                Dialog::Relinked(tracks) => relinked_dialog(app, tracks, &tokens),
                Dialog::Stopped => stopped_dialog(app, &tokens),
            };
            (Some(view), msg(Message::Close))
        }
        None => match super::your_covers::dialog(app, &tokens) {
            Some((dialog, close)) => (Some(dialog), close),
            None => (None, msg(Message::Close)),
        },
    };
    ui::modal(shell(app, content), dialog, close, &tokens)
}

fn online_links<'a>(app: &'a App, page: &State, tokens: &Tokens) -> Element<'a, AppMessage> {
    let counts = Counts::of(app);
    let action = |label: &'a str, count: usize, message: Message| {
        ui::sized_button(
            label,
            ButtonKind::Outline,
            32.0,
            *tokens,
            (count > 0).then(|| msg(message)),
        )
    };
    let suggestions = match counts.suggestions {
        0 => "No album without a link has a likely online match.".to_owned(),
        1 => "1 album without a link has a likely online match.".to_owned(),
        n => format!("{n} albums without a link have a likely online match."),
    };
    let broken = match counts.broken {
        0 => "No link needs you.".to_owned(),
        1 => "1 link stopped working and needs you. Your entry is unchanged.".to_owned(),
        n => format!("{n} links stopped working and need you. Your entries are unchanged."),
    };
    let relinked = match counts.relinked {
        0 => "No dead link was replaced.".to_owned(),
        1 => "1 dead link replaced with an identical match. It can be undone.".to_owned(),
        n => format!("{n} dead links replaced with identical matches. Each can be undone."),
    };
    let stopped = match counts.stopped {
        0 => "No album you asked Libri to stop suggesting matches for.".to_owned(),
        n => format!(
            "{} you asked Libri to stop suggesting matches for.",
            count_of(n, "album")
        ),
    };
    let library = app.repo.library();
    let matches = &app.matches.matches;
    let shown = matches.relinked(library).into_iter();
    let fresh = shown.filter(|(entry, _)| page.fresh.contains(&entry.id));
    let rows = ui::setting_rows(
        [
            ui::counted_row(
                "Suggestions",
                counts.suggestions,
                suggestions,
                Some(action("Review", counts.suggestions, Message::Suggestions)),
                tokens,
            )
            .into(),
            ui::counted_row(
                "Broken links",
                counts.broken,
                broken,
                Some(action("Review", counts.broken, Message::Broken)),
                tokens,
            )
            .into(),
            ui::counted_row(
                "Relinked automatically",
                fresh.count(),
                relinked,
                Some(action("Review", counts.relinked, Message::Relinked)),
                tokens,
            )
            .into(),
            ui::counted_row(
                "Not suggesting",
                0,
                stopped,
                Some(action("Show", counts.stopped, Message::Stopped)),
                tokens,
            )
            .into(),
        ],
        tokens,
    );
    let checked = app.links.line(library, matches, &app.lookups, app.today);
    section(
        SECTIONS[0],
        vec![setting(
            "Checking in the background",
            "Libri looks for online matches for albums without a link, and checks that existing \
             links still work, a few at a time. Nothing in your library changes until you decide."
                .into(),
            column![rows, text(checked).size(12.5).color(tokens.sub)].spacing(12),
            tokens,
        )],
        22.0,
        0.0,
        44.0,
    )
}

/// What the page and its dialogs draw.
pub fn wanted(app: &App, wants: &mut Wants) {
    let Some(page) = &app.settings_page.data else {
        return;
    };
    let (library, matches) = (app.repo.library(), &app.matches.matches);
    match &page.dialog {
        Some(Dialog::Broken(state)) => broken::wanted(app, state, wants),
        Some(Dialog::Relinked(_)) => {
            let rows = matches.relinked(library).into_iter();
            wants.covers.extend(rows.map(|(entry, _)| entry.id.clone()));
        }
        Some(Dialog::Stopped) => {
            let rows = matches.quiet(library).into_iter();
            wants.covers.extend(rows.map(|(entry, _)| entry.id.clone()));
        }
        None => {}
    }
}

// The dialogs' shared parts.

/// The panel of the page's dialogs, in the opaque dialog color: the head,
/// whose line runs a little further to the right than the rest, so the
/// longest stays on one line, and the body.
fn surface<'a>(
    head: Element<'a, AppMessage>,
    body: Column<'a, AppMessage>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let tokens = *tokens;
    let body = container(body.spacing(14)).padding(Padding::ZERO.right(HEAD_PAST));
    container(column![head, body].spacing(14))
        .width(WIDTH)
        .padding(Padding::new(20.0).right(20.0 - HEAD_PAST))
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.dialog)),
            ..ui::panel_style(&tokens, 14.0)
        })
        .into()
}

/// A dialog's title, what stands beside it, its X, and the line under it.
fn head<'a>(
    title: &'a str,
    pager: Option<Element<'a, AppMessage>>,
    line: String,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let mut first = Row::new().spacing(14).align_y(Center);
    first = first.push(text(title).size(size::TITLE).font(font::BOLD));
    if let Some(pager) = pager {
        first = first.push(pager);
    }
    let first = first.push(space::horizontal()).push(ui::icon_button(
        Icon::Close,
        12.0,
        tokens,
        msg(Message::Close),
    ));
    column![
        container(first).padding(Padding::ZERO.right(HEAD_PAST)),
        text(line).size(12.5).color(tokens.sub)
    ]
    .spacing(4)
    .into()
}

/// A list of rows on the field color, a line between them, scrolling when
/// they are many, and Done under it.
fn list_dialog<'a>(
    app: &App,
    head: Element<'a, AppMessage>,
    rows: Vec<Element<'a, AppMessage>>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let between = tokens.group_line;
    let mut list = Column::new().padding([4, 14]);
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            list = list.push(
                container(space())
                    .width(Fill)
                    .height(1)
                    .style(move |_| container::background(between)),
            );
        }
        list = list.push(row);
    }
    let room = (app.window.height - 2.0 * MARGIN - 180.0).max(ROW_H * 2.0);
    let list = ui::inset(ui::scroll(list), 0, tokens).max_height(room);
    let done = ui::dialog_button(
        "Done",
        ButtonKind::Primary,
        tokens,
        Some(msg(Message::Close)),
    );
    let done = row![space::horizontal(), done];
    surface(head, column![list, done], tokens)
}

/// A row: the cover, the title with its lines, a date and a button.
fn list_row<'a>(
    app: &App,
    entry: &Entry,
    lines: Column<'a, AppMessage>,
    date: String,
    action: Element<'a, AppMessage>,
    tokens: &Tokens,
) -> Row<'a, AppMessage> {
    let cover = ui::cover::thumb(
        app.artwork.cover(entry),
        theme::cover_color(&entry.id),
        COVER_W,
        entry.media,
        3.0,
    );
    row![
        container(cover).center_x(COVER_W),
        lines.spacing(3).width(Fill),
        text(date).size(size::SMALL).color(tokens.sub),
        action
    ]
    .spacing(14)
    .align_y(Center)
}

fn title_line<'a>(entry: &Entry, tokens: &Tokens) -> Element<'a, AppMessage> {
    ui::music::cut_line(
        &entry.title,
        size::BODY,
        font::SEMIBOLD,
        Some(tokens.text),
        tokens,
    )
}

fn stopped_dialog<'a>(app: &'a App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let rows = app.matches.matches.quiet(app.repo.library()).into_iter();
    let rows = rows.map(|(album, since)| {
        let artist = album.creator.as_deref().unwrap_or_default().trim();
        let line = if artist.is_empty() {
            "Album".to_owned()
        } else {
            format!("Album · {artist}")
        };
        let lines = column![
            title_line(album, tokens),
            ui::music::cut_line(&line, size::SMALL, font::REGULAR, Some(tokens.sub), tokens)
        ];
        let since = since.map(|day| format!("Since {}", snapshot::day(day, app.today)));
        let again = ui::card_button(
            "Suggest again",
            ButtonKind::Neutral,
            tokens,
            Some(msg(Message::Resume(album.id.clone()))),
        );
        list_row(app, album, lines, since.unwrap_or_default(), again, tokens)
            .height(ROW_H)
            .into()
    });
    let head = head(
        "Not suggesting",
        None,
        "You asked Libri to stop suggesting online matches for these albums. Suggest again lets \
         the background check look for a match next time."
            .to_owned(),
        tokens,
    );
    list_dialog(app, head, rows.collect(), tokens)
}

/// "Movie", "Album": the type a row names before what happened.
fn type_name(entry: &Entry) -> &'static str {
    match (entry.media, entry.kind) {
        (MediaType::Movies, _) => "Movie",
        (MediaType::Shows, _) => "Show",
        (MediaType::Books, _) => "Book",
        (MediaType::Games, _) => "Game",
        (MediaType::Music, Some(EntryKind::Song)) => "Song",
        (MediaType::Music, _) => "Album",
        (MediaType::Anime, _) => "Anime",
    }
}

/// "Album · Deezer re-released it under a new link. All 11 tracks match."
fn what_happened(entry: &Entry, row: &Relinked, tracks: Option<&String>) -> String {
    let source = snapshot::source_name(&row.from);
    let mut said = vec![match row.reason {
        Reason::Reissued => format!("{source} re-released it under a new link."),
        Reason::Merged if entry.media == MediaType::Anime => {
            format!("{source} merged two records.")
        }
        Reason::Merged => format!("{source} merged two records into one."),
    }];
    if row.from.starts_with("tmdb:") {
        said.push("Same IMDb ID.".to_owned());
    }
    said.extend(tracks.cloned());
    if row.split {
        said.push("Your seasons were kept, but the split changed.".to_owned());
    } else if !entry.season_list().is_empty() {
        said.push("Your seasons were kept.".to_owned());
    }
    format!("{} · {}", type_name(entry), said.join(" "))
}

fn relinked_dialog<'a>(
    app: &'a App,
    tracks: &HashMap<String, String>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let rows = app.matches.matches.relinked(app.repo.library()).into_iter();
    let rows = rows.map(|(entry, relinked)| {
        let what = what_happened(entry, relinked, tracks.get(&entry.id));
        let mut lines = column![
            title_line(entry, tokens),
            ui::music::cut_line(&what, size::SMALL, font::REGULAR, Some(tokens.sub), tokens)
        ];
        if relinked.split {
            let review = Message::ReviewSplit(entry.id.clone());
            lines = lines.push(link("Review season split", tokens, msg(review)));
        }
        let undo = ui::card_button(
            "Undo",
            ButtonKind::Neutral,
            tokens,
            Some(msg(Message::Undo(entry.id.clone()))),
        );
        let day: Date = relinked.date;
        list_row(
            app,
            entry,
            lines,
            snapshot::day(day, app.today),
            undo,
            tokens,
        )
        .height(if relinked.split { ROW_H + 10.0 } else { ROW_H })
        .into()
    });
    let head = head(
        "Relinked automatically",
        None,
        "These links stopped working and Libri found an identical match for each. Undo puts the \
         old link back and lists it under Broken links."
            .to_owned(),
        tokens,
    );
    list_dialog(app, head, rows.collect(), tokens)
}

/// A link in a row, in the ink, as tall as its text.
fn link<'a>(label: &'a str, tokens: &Tokens, on_press: AppMessage) -> Element<'a, AppMessage> {
    use ui::FocusExt;
    let ink = tokens.ink;
    button(text(label).size(size::SMALL).font(font::SEMIBOLD))
        .padding(0)
        .on_press(on_press)
        .style(move |_, _| button::Style {
            text_color: ink,
            ..button::Style::default()
        })
        .focusable(4.0, tokens)
}

/// The pager beside a dialog's title: "1 of 2" and its two buttons, which
/// go around; a single page has none.
pub fn pager<'a>(
    label: String,
    count: usize,
    to: impl Fn(isize) -> AppMessage,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let mut parts = Row::new().spacing(6).align_y(Center);
    parts = parts.push(
        text(label)
            .size(size::SMALL)
            .font(font::SEMIBOLD)
            .color(tokens.sub),
    );
    if count > 1 {
        let step = |icon, by| ui::pager_button(icon, tokens, to(by));
        parts = parts.push(step(Icon::ChevronLeft, -1));
        parts = parts.push(step(Icon::ChevronRight, 1));
    }
    parts.into()
}

/// The place `by` pages from `at`, around the ends of `count`.
pub fn paged(at: usize, by: isize, count: usize) -> usize {
    (at as isize + by).rem_euclid(count.max(1) as isize) as usize
}

/// Home's toast: how many online links changed since the owner last
/// looked.
pub fn nudge<'a>(app: &App) -> Element<'a, AppMessage> {
    use crate::app::LinksMessage;
    let count = app.unseen_links().len();
    if !app.links_nudge || count == 0 {
        return space().into();
    }
    let words = format!(
        "{} changed since you last looked",
        count_of(count, "online link")
    );
    let content = super::shell::content_width(app, 0.0);
    ui::toast(
        &words,
        ("Review", AppMessage::Links(LinksMessage::Review)),
        Some(AppMessage::Links(LinksMessage::Dismiss)),
        (super::shell::SIDEBAR_WIDTH, content, 0.0),
        &app.tokens(),
    )
}
