//! "This link stopped working": what the dead link last showed beside a
//! possible replacement, one broken link at a time (design: Library data ›
//! Broken link). What differs is orange, inside a line too. Nothing is
//! changed until one of the four buttons is pressed.

use std::collections::BTreeSet;

use iced::widget::{Column, Row, button, column, container, rich_text, row, space, span, text};
use iced::{Border, Center, Element, Fill, Padding, Task};

use super::{Dialog, MARGIN, Message as PageMessage, head, paged, pager, surface};
use crate::app::{App, Message as AppMessage};
use crate::artwork::Wants;
use crate::link_check::compare::{self, Details, Line, Run, SeasonLine};
use crate::link_check::{Snapshot, snapshot};
use crate::matches::{Broken, Edit};
use crate::model::{Date, Entry, MediaType};
use crate::screens::entry::{self, review};
use crate::theme::{self, Tokens, font, size};
use crate::ui::{self, ButtonKind, FocusExt, Icon};

/// The covers' height, a line of the details, and how wide a day is.
const COVER: f32 = 96.0;
const LINE_H: f32 = 22.0;
const DAY_W: f32 = 42.0;
/// The dialog without its columns.
const AROUND: f32 = 200.0;

#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub id: String,
    /// "Show details", in both columns at once.
    pub details: bool,
    /// The seasons whose episodes show, in both columns.
    pub seasons: BTreeSet<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The pager's buttons.
    Step(isize),
    Details,
    Season(u32),
    Unlink,
    Keep,
    /// "Find a new match…".
    Find,
    Use,
}

fn msg(message: Message) -> AppMessage {
    super::msg(PageMessage::OnBroken(message))
}

impl State {
    pub fn new(id: &str) -> State {
        State {
            id: id.to_owned(),
            details: false,
            seasons: BTreeSet::new(),
        }
    }
}

/// The broken links in the order the pager goes, and which one shows.
fn shown<'a>(app: &'a App, state: &State) -> (Vec<(&'a Entry, &'a Broken)>, usize) {
    let rows = app.matches.matches.broken(app.repo.library());
    let at = rows.iter().position(|(entry, _)| entry.id == state.id);
    (rows, at.unwrap_or_default())
}

fn state(app: &mut App) -> Option<&mut State> {
    match app.settings_page.data.as_mut()?.dialog.as_mut()? {
        Dialog::Broken(state) => Some(state),
        _ => None,
    }
}

pub fn update(app: &mut App, message: Message) -> Task<AppMessage> {
    let Some(open) = state(app).cloned() else {
        return Task::none();
    };
    let (rows, at) = shown(app, &open);
    let count = rows.len();
    let id = open.id.clone();
    match message {
        Message::Step(by) => {
            let next = rows.get(paged(at, by, count));
            if let Some(next) = next.map(|(entry, _)| State::new(&entry.id))
                && let Some(state) = state(app)
            {
                *state = next;
            }
            return Task::none();
        }
        Message::Details => {
            if let Some(state) = state(app) {
                state.details = !state.details;
            }
            return Task::none();
        }
        Message::Season(number) => {
            if let Some(state) = state(app)
                && !state.seasons.remove(&number)
            {
                state.seasons.insert(number);
            }
            return Task::none();
        }
        // The lookup opens over the page; the dialog is there again when
        // it is left, or shows the next link once the match is saved.
        Message::Find => {
            let entry = rows.get(at).map(|(entry, _)| *entry);
            let album =
                entry.is_some_and(|e| e.media == MediaType::Music && !crate::music::is_song(e));
            return if album {
                review::search(app, &id, None)
            } else {
                let form = entry::update(app, entry::Message::Edit(id));
                Task::batch([form, entry::update(app, entry::Message::LookAgain)])
            };
        }
        Message::Unlink => app.unlink(&id),
        Message::Use => app.use_replacement(&id),
        Message::Keep => {
            if let Some((_, row)) = rows.get(at) {
                let source = row.source.clone();
                app.change_links(Edit::Keep { id, source });
            }
        }
    }
    settle(app, at);
    Task::none()
}

/// After the link on show was dealt with: the one that took its place in the
/// list, or no dialog when none is left.
fn settle(app: &mut App, at: usize) {
    let rows = app.matches.matches.broken(app.repo.library());
    let next = rows.get(at).or(rows.first());
    let next = next.map(|(entry, _)| Dialog::Broken(State::new(&entry.id)));
    if let Some(page) = &mut app.settings_page.data {
        page.dialog = next;
    }
}

/// A new match was saved for a broken link in the lookup opened from here:
/// its row went, so the dialog goes on to the next.
pub fn follow(app: &mut App) {
    let Some(open) = state(app).cloned() else {
        return;
    };
    let rows = app.matches.matches.broken(app.repo.library());
    if !rows.iter().any(|(entry, _)| entry.id == open.id) {
        settle(app, 0);
    }
}

pub fn wanted(app: &App, state: &State, wants: &mut Wants) {
    let (rows, at) = shown(app, state);
    let Some((entry, row)) = rows.get(at) else {
        return;
    };
    wants.covers.push(entry.id.clone());
    let covers = [Some(&row.last_seen), row.replacement.as_ref()];
    let covers = covers.into_iter().flatten().filter_map(|s| s.cover.clone());
    wants.images.extend(covers);
}

/// "Dec 14, Dec 18 and Dec 21".
fn days(days: &[Date], today: Date) -> String {
    let days: Vec<String> = days.iter().map(|day| snapshot::day(*day, today)).collect();
    match days.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

pub fn view<'a>(app: &'a App, state: &State, tokens: &Tokens) -> Element<'a, AppMessage> {
    let (rows, at) = shown(app, state);
    let Some(&(entry, row)) = rows.get(at) else {
        return space().into();
    };
    let source = snapshot::source_name(&row.source);
    let checked = days(&row.not_found, app.today);
    let line = format!(
        "{source} says this {} no longer exists{}. Your entry is unchanged.",
        snapshot::noun(entry),
        if checked.is_empty() {
            String::new()
        } else {
            format!(" (checked {checked})")
        }
    );
    let pages = pager(
        format!("{} of {}", at + 1, rows.len()),
        rows.len(),
        |by| msg(Message::Step(by)),
        tokens,
    );
    let head = head("This link stopped working", Some(pages), line, tokens);

    let last = &row.last_seen;
    let their = row.replacement.as_ref();
    let until = row.not_found.first().copied().or(last.seen);
    let until = until.map_or(format!("On {source}"), |day| {
        format!("On {source} until {}", snapshot::day(day, app.today))
    });
    let own = last.cover.as_deref().and_then(|url| app.artwork.image(url));
    let mut columns = Row::new().spacing(14).push(side(
        Side {
            label: "Last seen on the link",
            cover: own.or_else(|| app.artwork.cover(entry)),
            shown: last,
            other: their,
            marks: false,
            line: until,
        },
        entry,
        state,
        tokens,
    ));
    if let Some(their) = their {
        let source = snapshot::source_name(&their.source);
        let found = their.seen.map_or(format!("On {source}"), |day| {
            format!("On {source} · found {}", snapshot::day(day, app.today))
        });
        columns = columns.push(side(
            Side {
                label: "Possible replacement",
                cover: their
                    .cover
                    .as_deref()
                    .and_then(|url| app.artwork.image(url)),
                shown: their,
                other: Some(last),
                marks: true,
                line: found,
            },
            entry,
            state,
            tokens,
        ));
    }
    let room = (app.window.height - 2.0 * MARGIN - AROUND).max(200.0);
    let columns = container(ui::scroll(columns)).max_height(room);
    let evidence = match their {
        Some(their) => compare::evidence(entry, last, their),
        None => "Libri found no replacement. Find a new match… searches for one.".to_owned(),
    };
    let quiet = |label: &'a str, message: Message| {
        ui::dialog_button(label, ButtonKind::Neutral, tokens, Some(msg(message)))
    };
    let mut footer = row![
        quiet("Unlink", Message::Unlink),
        quiet("Keep anyway", Message::Keep),
        space::horizontal(),
        quiet("Find a new match…", Message::Find),
    ]
    .spacing(8);
    if their.is_some() {
        footer = footer.push(ui::dialog_button(
            "Use replacement",
            ButtonKind::Primary,
            tokens,
            Some(msg(Message::Use)),
        ));
    }
    let body: Column<'a, AppMessage> =
        column![columns, text(evidence).size(12.5).color(tokens.sub), footer];
    surface(head, body, tokens)
}

struct Side<'a> {
    label: &'a str,
    cover: Option<iced::widget::image::Handle>,
    shown: &'a Snapshot,
    other: Option<&'a Snapshot>,
    /// Whether the title and the facts are marked where they differ: on
    /// the replacement, which is compared with what the link showed.
    marks: bool,
    line: String,
}

fn side<'a>(
    side: Side<'a>,
    entry: &Entry,
    state: &State,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let shown = side.shown;
    let other = side.other.filter(|_| side.marks);
    let against = |ours: &str, theirs: Option<&str>| match theirs {
        Some(theirs) => compare::words(ours, theirs),
        None => vec![(ours.to_owned(), false)],
    };
    let title = against(&shown.title, other.map(|o| o.title.as_str()));
    let mut lines = column![runs(title, 15.0, font::BOLD, tokens.text, tokens)].spacing(3);
    if let Some(creator) = &shown.creator {
        let theirs = other.and_then(|o| o.creator.as_deref());
        let creator = against(creator, theirs);
        lines = lines.push(runs(creator, 13.0, font::REGULAR, tokens.sub, tokens));
    }
    let facts = compare::facts_line(shown, other);
    if !facts.is_empty() {
        lines = lines.push(runs(facts, 12.5, font::REGULAR, tokens.sub, tokens));
    }
    lines = lines.push(text(side.line).size(12.5).color(tokens.sub));
    let square = entry.media == MediaType::Music;
    let cover = ui::plain_cover(
        side.cover,
        theme::cover_color(&shown.source),
        if square { COVER } else { COVER * 2.0 / 3.0 },
        COVER,
        4.0,
    );
    let info = row![cover, lines.width(Fill)].spacing(12).height(COVER);

    let mut body = column![
        text(side.label.to_uppercase())
            .size(11.5)
            .font(font::BOLD)
            .color(tokens.sub),
        info,
    ]
    .spacing(12);
    let details = compare::details(shown, side.other, entry.media);
    if !details.is_empty() {
        body = body.push(toggle(state.details, tokens));
        if state.details {
            body = body.push(details_view(details, state, tokens));
        }
    }
    ui::inset(body, 14, tokens).width(Fill).into()
}

/// A line of runs, those that differ in the difference color.
fn runs<'a>(
    runs: Vec<Run>,
    text_size: f32,
    face: iced::Font,
    color: iced::Color,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let differs = tokens.differs;
    let spans: Vec<iced::widget::text::Span<'a, ()>> = runs
        .into_iter()
        .map(|(words, marked)| {
            span(words)
                .font(face)
                .color(if marked { differs } else { color })
        })
        .collect();
    rich_text(spans).size(text_size).into()
}

/// "Show details" and "Hide details", with the chevron right and down.
fn toggle<'a>(open: bool, tokens: &Tokens) -> Element<'a, AppMessage> {
    let (icon, label) = if open {
        (Icon::ChevronDown, "Hide details")
    } else {
        (Icon::ChevronRight, "Show details")
    };
    let content = row![
        ui::icon(icon, 10.0, tokens.sub),
        text(label).size(12.5).font(font::SEMIBOLD)
    ]
    .spacing(5)
    .align_y(Center);
    press(content.height(23), tokens, msg(Message::Details))
}

/// A line that takes a press: the hover's fill reaches a little past it.
fn press<'a>(
    content: Row<'a, AppMessage>,
    tokens: &Tokens,
    on_press: AppMessage,
) -> Element<'a, AppMessage> {
    let (sub, fill) = (tokens.sub, tokens.selection);
    button(content)
        .padding(0)
        .on_press(on_press)
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(iced::Background::Color(fill)),
            text_color: sub,
            border: Border::default().rounded(4),
            ..button::Style::default()
        })
        .focusable(4.0, tokens)
}

fn details_view<'a>(details: Details, state: &State, tokens: &Tokens) -> Element<'a, AppMessage> {
    let mut list = Column::new();
    match details {
        Details::Tracks(discs) => {
            for disc in discs {
                if let Some((title, aside)) = disc.head {
                    list = list.push(disc_row(title, aside, tokens));
                }
                for track in disc.tracks {
                    list = list.push(line_row(track, false, tokens));
                }
            }
        }
        Details::Seasons(seasons) => {
            for season in seasons {
                let open = state.seasons.contains(&season.number);
                let SeasonLine {
                    number,
                    name,
                    count,
                    episodes,
                } = season;
                list = list.push(season_row(
                    number,
                    name,
                    count,
                    open,
                    !episodes.is_empty(),
                    tokens,
                ));
                if open {
                    for episode in episodes {
                        list = list.push(line_row(episode, true, tokens));
                    }
                }
            }
        }
        Details::Facts(facts) => {
            list = list.spacing(4);
            for (label, (value, differs)) in facts {
                let color = if differs { tokens.differs } else { tokens.text };
                list = list.push(
                    row![
                        text(label).size(12).color(tokens.sub).width(78),
                        text(value).size(size::SMALL).color(color).width(Fill),
                    ]
                    .spacing(10)
                    .align_y(Center),
                );
            }
        }
    }
    list.width(Fill).into()
}

/// A disc's row on top of its tracks.
fn disc_row<'a>(
    (title, title_differs): Run,
    (aside, aside_differs): Run,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let color = |differs: bool, plain| if differs { tokens.differs } else { plain };
    row![
        text(title)
            .size(size::SMALL)
            .font(font::BOLD)
            .color(color(title_differs, tokens.text))
            .width(Fill),
        ui::figure(aside, 12.0, color(aside_differs, tokens.sub)),
    ]
    .spacing(12)
    .align_y(Center)
    .height(LINE_H)
    .into()
}

fn season_row<'a>(
    number: u32,
    (name, name_differs): Run,
    (count, count_differs): Run,
    open: bool,
    opens: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let color = |differs: bool, plain| if differs { tokens.differs } else { plain };
    let icon = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let content = row![
        ui::icon(icon, 10.0, color(name_differs, tokens.sub)),
        text(name)
            .size(size::SMALL)
            .font(font::SEMIBOLD)
            .color(color(name_differs, tokens.text))
            .width(Fill),
        ui::figure(count, 12.0, color(count_differs, tokens.sub)),
    ]
    .spacing(12)
    .align_y(Center)
    .height(LINE_H)
    .padding(Padding::ZERO.left(2));
    if opens {
        press(content, tokens, msg(Message::Season(number)))
    } else {
        content.into()
    }
}

/// A track, or an episode under its season.
fn line_row<'a>(line: Line, episode: bool, tokens: &Tokens) -> Element<'a, AppMessage> {
    let color = |differs: bool, plain| if differs { tokens.differs } else { plain };
    let (title, title_differs) = line.title;
    let (aside, aside_differs) = line.aside;
    // A line the other side does not have is marked whole.
    let extra = title_differs && (aside_differs || aside.is_empty());
    let title = ui::music::cut_line(
        &title,
        size::SMALL,
        font::REGULAR,
        Some(color(title_differs, tokens.text)),
        tokens,
    );
    let mut content = row![
        container(ui::figure(
            line.number.to_string(),
            12.0,
            color(extra, tokens.sub)
        ))
        .width(20),
        title,
    ]
    .spacing(6)
    .align_y(Center)
    .height(LINE_H);
    if !aside.is_empty() {
        let aside = ui::figure(aside, 12.0, color(aside_differs, tokens.sub));
        content = content.push(if episode {
            container(aside).width(DAY_W)
        } else {
            container(aside)
        });
    }
    content
        .padding(Padding::ZERO.left(if episode { 22.0 } else { 0.0 }))
        .into()
}
