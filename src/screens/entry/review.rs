//! An album's online match: the "Possible online match" card in the details
//! and the Review dialog, "Is this the same album?" (design: Details › Album,
//! possible match; Dialogs › Album match review). Libri suggests one match
//! (`album_match`) and asks; Connect here is the one place that links an
//! album saved without a match.
//!
//! "Find online match…" in the title menu looks now and opens the dialog on
//! the best match, or the lookup when there is no clear one. "Look for
//! another…" opens the same lookup: the Edit form's, on its own
//! (`Form::matching`), whose pick comes back here as the candidate.

use iced::widget::{Column, Row, button, column, container, row, space, text};
use iced::{Background, Border, Center, Element, Fill, Padding, Task};

use super::{Dialog, Form, Message as EntryMessage, form_update};
use crate::album_match::{self, Candidate, Differs};
use crate::app::{App, Message as AppMessage};
use crate::artwork::Wants;
use crate::clock::Timestamp;
use crate::covers;
use crate::discs;
use crate::link_check;
use crate::lookup::{self, FailureKind};
use crate::matches::Edit;
use crate::model::{DiscNames, Entry, Track};
use crate::music;
use crate::repo::Operation;
use crate::screens::library_data;
use crate::theme::{self, Tokens, font, size};
use crate::ui::{self, ButtonKind, Icon};

/// The dialog, and the room kept around it in the window.
const WIDTH: f32 = 800.0;
const MARGIN: f32 = 30.0;
/// The dialog without its two columns, at its tallest.
const AROUND: f32 = 310.0;
/// The covers' row, a track's row, and how many tracks show at first.
const COVER: f32 = 96.0;
const TRACK_H: f32 = 26.0;
const FIRST_TRACKS: usize = 6;
/// The same on a disc of several.
const FIRST_OF_DISC: usize = 3;
/// The card's cover.
const THUMB: f32 = 44.0;
/// The card's lines, tighter than the text's own.
const LINE: f32 = 1.2;

#[derive(Debug, Clone)]
pub enum Message {
    /// "Review…" on the card of the album.
    Open(String),
    /// The title menu's "Find online match…".
    Find(String),
    /// What the look "Find online match…" started came back with.
    Looked(Box<album_match::Answer>),
    /// The tracks (and the date) of the candidate `source` came.
    Filled {
        source: String,
        result: Result<Box<Candidate>, lookup::Failure>,
    },
    /// Retry on "Couldn't load the track list.".
    Retry,
    /// "… 10 more tracks", and back to the first six.
    Expand,
    KeepCover,
    KeepTracks,
    /// "Look for another…", and Cancel in the lookup it opens.
    Another,
    Back,
    /// "Not this one" of the card and of the dialog: the album and the match.
    Decline {
        id: String,
        source: String,
    },
    /// "Stop suggesting for this album".
    Stop(String),
    Connect,
    /// Library data's Suggestions: the dialog on every suggestion, one
    /// after the other.
    Queue,
    /// The pager's buttons there, and Skip.
    Step(isize),
    Skip,
    /// The match of a suggestion another computer found: none any more, or
    /// it could not be read.
    Fetched {
        id: String,
        source: String,
        result: Result<Option<Box<Candidate>>, lookup::Failure>,
    },
}

/// Where the candidate's own tracks are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tracks {
    Loading,
    Ready,
    Failed,
}

/// The Review dialog on an album.
#[derive(Debug, Clone)]
pub struct Review {
    pub id: String,
    /// The match to compare; none while "Find online match…" looks.
    pub candidate: Option<Candidate>,
    pub tracks: Tracks,
    pub keep_cover: bool,
    pub keep_tracks: bool,
    /// Every track shows, not the first six.
    pub expanded: bool,
    /// Opened from Library data: a pager through the suggestions, and an
    /// answer goes on to the next.
    pub queue: bool,
}

impl Review {
    fn new(album: &Entry, candidate: Option<Candidate>) -> Review {
        Review {
            id: album.id.clone(),
            candidate,
            tracks: Tracks::Ready,
            keep_cover: album
                .cover_from
                .as_deref()
                .is_some_and(|from| covers::repo_path(from).is_some()),
            keep_tracks: true,
            expanded: false,
            queue: false,
        }
    }

    /// What Connect does to the album: nothing yet while what replaces its
    /// list has not come.
    fn connect(&self, album: &Entry) -> Option<Operation> {
        let candidate = self.candidate.as_ref()?;
        let tracks = self.replaces_tracks(album).then(|| match self.tracks {
            Tracks::Ready => Some(album_match::move_ratings(album, candidate).tracks),
            _ => None,
        });
        let tracks = match tracks {
            Some(None) => return None,
            Some(tracks) => tracks,
            None => None,
        };
        Some(Operation::ConnectAlbum {
            id: self.id.clone(),
            source: candidate.source.clone(),
            replaces: album.source.clone(),
            keep_cover: has_own_cover(album) && self.keep_cover,
            tracks,
        })
    }

    /// Whether Connect puts the fetched list in place of the album's
    /// stored tracks: a hand-made list that is not kept, or rated tracks,
    /// which take the fetched ones' titles and ids.
    fn replaces_tracks(&self, album: &Entry) -> bool {
        album.tracks.is_some() && !(music::has_own_list(album) && self.keep_tracks)
    }
}

/// The lookup opened for an album's match: the album, and the dialog to go
/// back to, when it was opened from it.
#[derive(Debug, Clone)]
pub struct Search {
    pub id: String,
    pub back: Option<Box<Review>>,
}

/// Whether the album has a cover of its own that Connect could replace.
fn has_own_cover(album: &Entry) -> bool {
    album.cover_from.is_some()
}

fn msg(message: Message) -> AppMessage {
    AppMessage::Entry(EntryMessage::Review(message))
}

pub fn update(app: &mut App, message: Message) -> Task<AppMessage> {
    // Where the dialog is among the suggestions, before an answer takes its
    // own off the list.
    let at = match &app.dialog {
        Some(Dialog::Review(review)) if review.queue => {
            queue(app).iter().position(|(id, _)| *id == review.id)
        }
        _ => None,
    };
    match message {
        Message::Open(id) => {
            let library = app.repo.library();
            if let Some(album) = library.entry(&id)
                && let Some(found) = app.album_matches.suggestion(album, &app.matches.matches)
            {
                let review = Review::new(album, Some(found.candidate.clone()));
                app.dialog = Some(Dialog::Review(Box::new(review)));
            }
        }
        Message::Find(id) => return find(app, id),
        Message::Looked(answer) => return looked(app, *answer),
        Message::Filled { source, result } => {
            if let Some(Dialog::Review(review)) = &mut app.dialog
                && review
                    .candidate
                    .as_ref()
                    .is_some_and(|candidate| candidate.source == source)
            {
                match result {
                    Ok(candidate) => {
                        review.candidate = Some(*candidate);
                        review.tracks = Tracks::Ready;
                    }
                    Err(_) => review.tracks = Tracks::Failed,
                }
            }
        }
        Message::Retry => return fill(app),
        Message::Expand => {
            if let Some(Dialog::Review(review)) = &mut app.dialog {
                review.expanded = !review.expanded;
            }
        }
        Message::KeepCover => {
            if let Some(Dialog::Review(review)) = &mut app.dialog {
                review.keep_cover = !review.keep_cover;
            }
        }
        Message::KeepTracks => {
            if let Some(Dialog::Review(review)) = &mut app.dialog {
                review.keep_tracks = !review.keep_tracks;
            }
        }
        Message::Another => {
            if let Some(Dialog::Review(review)) = &app.dialog {
                let (id, back) = (review.id.clone(), review.clone());
                return search(app, &id, Some(back));
            }
        }
        Message::Back => back(app),
        Message::Decline { id, source } => {
            let summary = summary(app, &id, |title| {
                format!("Decline an online match for {title}")
            });
            app.change_matches(
                Edit::Decline {
                    id: id.clone(),
                    source,
                    date: Some(app.today),
                },
                summary,
            );
            // No other match takes its place at once: the next look is
            // when the details are opened again.
            app.album_matches.hold(&id);
            return answered(app, at);
        }
        Message::Stop(id) => {
            let summary = summary(app, &id, |title| {
                format!("Stop suggesting online matches for {title}")
            });
            let date = Some(app.today);
            app.change_matches(Edit::Stop { id, date }, summary);
            return answered(app, at);
        }
        Message::Connect => return connect(app, at),
        Message::Queue => return show(app, 0),
        Message::Step(by) => {
            let count = queue(app).len();
            return show(app, library_data::paged(at.unwrap_or(0), by, count));
        }
        // Past the last one there is nothing left to skip to.
        Message::Skip => {
            let next = at.map_or(0, |at| at + 1);
            if next < queue(app).len() {
                return show(app, next);
            }
            close(app);
        }
        Message::Fetched { id, source, result } => {
            return fetched(app, &id, &source, result);
        }
    }
    Task::none()
}

/// The commit's words for a change to `matches.json` alone.
fn summary(app: &App, id: &str, words: impl Fn(&str) -> String) -> Option<String> {
    let entry = app.repo.library().entry(id)?;
    Some(words(&entry.title))
}

/// The suggestions in the pager's order: the album and the match's id.
fn queue(app: &App) -> Vec<(String, String)> {
    let rows = app.matches.matches.suggestions(app.repo.library());
    rows.into_iter()
        .map(|(album, row)| (album.id.clone(), row.source.clone()))
        .collect()
}

/// The dialog on the suggestion at `index`; closed when there is none. A
/// match found on another computer is asked for first.
fn show(app: &mut App, index: usize) -> Task<AppMessage> {
    let queue = queue(app);
    let next = queue.get(index);
    let next = next.and_then(|(id, source)| Some((app.repo.library().entry(id)?, source)));
    let Some((album, source)) = next else {
        close(app);
        return Task::none();
    };
    let found = app.album_matches.found(album, &app.matches.matches);
    let found = found.map(|found| found.candidate.clone());
    let found = found.filter(|candidate| candidate.source == *source);
    let mut review = Review::new(album, found);
    review.queue = true;
    let (id, source) = (album.id.clone(), source.clone());
    let known = review.candidate.is_some();
    app.dialog = Some(Dialog::Review(Box::new(review)));
    if known {
        return Task::none();
    }
    let service = app.lookups.clone();
    let asked = source.clone();
    let ask = move || {
        let candidate = link_check::candidate(&service, &asked)?;
        Ok(candidate.map(Box::new))
    };
    if app.lookups.is_instant() {
        let result = ask();
        return fetched(app, &id, &source, result);
    }
    Task::perform(crate::app::blocking(move || Ok(ask())), move |result| {
        msg(Message::Fetched {
            id: id.clone(),
            source: source.clone(),
            result: result.unwrap_or_else(|e| Err(lookup::Failure::other(e))),
        })
    })
}

/// The match of a suggestion found elsewhere came. One that is gone is no
/// suggestion any more; one that could not be read shows by its id, to try
/// again.
fn fetched(
    app: &mut App,
    id: &str,
    source: &str,
    result: Result<Option<Box<Candidate>>, lookup::Failure>,
) -> Task<AppMessage> {
    let at = queue(app).iter().position(|(album, _)| album == id);
    if matches!(result, Ok(None)) {
        app.change_links(Edit::Unsuggest { id: id.to_owned() });
    }
    let title = app
        .repo
        .library()
        .entry(id)
        .map(|album| album.title.clone());
    let Some(Dialog::Review(review)) = &mut app.dialog else {
        return Task::none();
    };
    if review.id != id || review.candidate.is_some() {
        return Task::none();
    }
    match result {
        Ok(Some(candidate)) => review.candidate = Some(*candidate),
        Ok(None) => return show(app, at.unwrap_or(0)),
        Err(_) => {
            let bare = link_check::Snapshot::new(source, title.unwrap_or_default());
            review.candidate = Some(bare.candidate());
            review.tracks = Tracks::Failed;
        }
    }
    Task::none()
}

/// After an answer: the suggestion that took the place `at` of the one
/// answered, else the first; closed when none is left, and in a dialog that
/// was not opened from Library data.
fn answered(app: &mut App, at: Option<usize>) -> Task<AppMessage> {
    let count = queue(app).len();
    match at {
        Some(at) if count > 0 => show(app, if at < count { at } else { 0 }),
        _ => {
            close(app);
            Task::none()
        }
    }
}

/// Closes the dialog, when it is this one.
fn close(app: &mut App) {
    if matches!(app.dialog, Some(Dialog::Review(_))) {
        app.dialog = None;
    }
}

/// "Find online match…": the match already found, else a look now, also for
/// an album that is suggested none.
fn find(app: &mut App, id: String) -> Task<AppMessage> {
    let Some(album) = app.repo.library().entry(&id) else {
        return Task::none();
    };
    if !music::is_unlinked_album(album) {
        return Task::none();
    }
    let found = app.album_matches.found(album, &app.matches.matches);
    let review = Review::new(album, found.map(|found| found.candidate.clone()));
    let looks = review.candidate.is_none();
    let album = album.clone();
    app.dialog = Some(Dialog::Review(Box::new(review)));
    if !looks {
        return Task::none();
    }
    let service = app.lookups.clone();
    let key = app.album_matches.key_of(&album, &app.matches.matches);
    let declined = app.matches.matches.declined(&id).to_vec();
    if service.is_instant() {
        let outcome = album_match::look(&service, &album, &declined);
        let outcome = outcome.map_err(|failure| failure.kind);
        return looked(app, album_match::Answer { id, key, outcome });
    }
    let failed = album_match::Answer {
        id: id.clone(),
        key: key.clone(),
        outcome: Err(FailureKind::Other),
    };
    Task::perform(
        crate::app::blocking(move || {
            let outcome = album_match::look(&service, &album, &declined);
            Ok(album_match::Answer {
                id,
                key,
                outcome: outcome.map_err(|failure| failure.kind),
            })
        }),
        move |answer| msg(Message::Looked(Box::new(answer.unwrap_or(failed.clone())))),
    )
}

/// The look's answer: the match to compare, or the lookup when there is no
/// clear one.
fn looked(app: &mut App, answer: album_match::Answer) -> Task<AppMessage> {
    let id = answer.id.clone();
    let candidate = answer.outcome.as_ref().ok().cloned().flatten();
    app.album_matches
        .finish(answer, app.repo.library(), Timestamp::now());
    let waiting = matches!(&app.dialog, Some(Dialog::Review(review))
        if review.id == id && review.candidate.is_none());
    if !waiting {
        return Task::none();
    }
    match candidate {
        Some(candidate) => {
            if let Some(Dialog::Review(review)) = &mut app.dialog {
                review.candidate = Some(candidate);
            }
            Task::none()
        }
        None => search(app, &id, None),
    }
}

/// The online lookup for albums, on its own, asked for the album.
pub fn search(app: &mut App, id: &str, back: Option<Box<Review>>) -> Task<AppMessage> {
    let Some(album) = app.repo.library().entry(id) else {
        return Task::none();
    };
    // The artist first, the order the catalog finds both in; a
    // compilation's "Various Artists" is no name to search for.
    let artist = album.creator.as_deref().map(str::trim);
    let artist = artist.filter(|artist| !album_match::is_various(artist));
    let query = [artist.unwrap_or_default(), album.title.trim()].join(" ");
    let mut form = Form::edit(album);
    form.again = true;
    form.matching = Some(Search {
        id: id.to_owned(),
        back,
    });
    app.dialog = Some(Dialog::Form(Box::new(form)));
    form_update(app, EntryMessage::Query(query.trim().to_owned()))
}

/// A row of the lookup was picked: it is the candidate now, and its tracks
/// are fetched.
pub fn picked(app: &mut App, index: usize) -> Task<AppMessage> {
    let Some(Dialog::Form(form)) = &app.dialog else {
        return Task::none();
    };
    let (Some(search), Some(found)) = (&form.matching, form.matches().get(index)) else {
        return Task::none();
    };
    let Some(album) = app.repo.library().entry(&search.id) else {
        return Task::none();
    };
    let mut candidate = Candidate::of(found, None);
    candidate.released = form.music.released(found).or(candidate.released);
    let mut review = Review::new(album, Some(candidate));
    // The boxes stay as they were set before "Look for another…".
    if let Some(back) = &search.back {
        review.keep_cover = back.keep_cover;
        review.keep_tracks = back.keep_tracks;
        review.queue = back.queue;
    }
    app.dialog = Some(Dialog::Review(Box::new(review)));
    fill(app)
}

/// Asks for the candidate's tracks and date.
fn fill(app: &mut App) -> Task<AppMessage> {
    let service = app.lookups.clone();
    let Some(Dialog::Review(review)) = &mut app.dialog else {
        return Task::none();
    };
    let Some(candidate) = review.candidate.clone() else {
        return Task::none();
    };
    review.tracks = Tracks::Loading;
    let source = candidate.source.clone();
    if service.is_instant() {
        let result = album_match::fill(&service, candidate).map(Box::new);
        return update(app, Message::Filled { source, result });
    }
    Task::perform(
        crate::app::blocking(move || Ok(album_match::fill(&service, candidate).map(Box::new))),
        move |result| {
            msg(Message::Filled {
                source: source.clone(),
                result: result.unwrap_or_else(|e| Err(lookup::Failure::other(e))),
            })
        },
    )
}

/// Cancel, or Esc, in the lookup: the dialog it was opened from, else
/// nothing.
pub fn back(app: &mut App) {
    if let Some(Dialog::Form(form)) = &mut app.dialog
        && let Some(search) = form.matching.take()
    {
        app.dialog = search.back.map(Dialog::Review);
    }
}

/// Connect: the one change that links the album, with what the boxes keep.
/// Nothing happens while what it needs is still on its way.
fn connect(app: &mut App, at: Option<usize>) -> Task<AppMessage> {
    let Some(Dialog::Review(review)) = &app.dialog else {
        return Task::none();
    };
    let Some(album) = app.repo.library().entry(&review.id) else {
        return Task::none();
    };
    let Some(operation) = review.connect(album) else {
        return Task::none();
    };
    let id = review.id.clone();
    app.dialog = None;
    app.library.track_rating_open = None;
    app.apply(operation);
    app.artwork.forget(&id);
    answered(app, at)
}

/// What the dialog draws: both covers, and their sizes in px.
pub fn wanted(app: &App, review: &Review, wants: &mut Wants) {
    wants.covers.push(review.id.clone());
    let own = app
        .repo
        .library()
        .entry(&review.id)
        .and_then(|album| app.artwork.cover_url(album));
    let theirs = review
        .candidate
        .as_ref()
        .and_then(|c| c.cover_url.as_deref());
    wants.images.extend(theirs.map(str::to_owned));
    for url in own.into_iter().chain(theirs) {
        wants.sizes.push(url.to_owned());
        wants.sizes.extend(lookup::viewer_urls(url));
        super::want_large(app, url, wants);
    }
}

/// The size of the picture at `url` at its sharpest: its larger copy's, once
/// that is here or known not to be.
fn best_size(app: &App, url: &str) -> Option<(u32, u32)> {
    let copies = lookup::viewer_urls(url);
    if let Some(size) = copies.iter().find_map(|url| app.artwork.image_size(url)) {
        return Some(size);
    }
    let settled = copies.iter().all(|url| app.artwork.image_failed(url));
    app.artwork.image_size(url).filter(|_| settled)
}

/// "14 of 16 tracks match", as the card says it. An album without tracks
/// goes by what it does have.
fn evidence(album: &Entry, matched: usize) -> String {
    let own = album.tracks.iter().flatten().count();
    let rated = if music::has_own_list(album) {
        ""
    } else {
        "rated "
    };
    match own {
        0 => "Title and artist match".to_owned(),
        1 => format!("{matched} of 1 {rated}track matches"),
        own => format!("{matched} of {own} {rated}tracks match"),
    }
}

/// The card's height in `card`, which the details' fit counts.
pub const CARD_H: f32 = 13.0 + 16.0 + 10.0 + CARD_LINES + 10.0 + 30.0 + 10.0 + 16.0 + 13.0;
const CARD_LINES: f32 = 13.5 * LINE + 2.0 * (12.0 * LINE + 2.0);

/// "Possible online match" in the album's details, under the header.
pub fn card<'a>(
    album: &'a Entry,
    app: &App,
    found: &'a album_match::Found,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let candidate = &found.candidate;
    let handle = candidate
        .cover_url
        .as_deref()
        .and_then(|url| app.artwork.image(url));
    let cover = ui::plain_cover(
        handle,
        theme::cover_color(&candidate.source),
        THUMB,
        THUMB,
        4.0,
    );
    let line = |words: String, text_size: f32, face, color| {
        container(ui::music::cut_line(
            &words,
            text_size,
            face,
            Some(color),
            tokens,
        ))
        .height(text_size * LINE)
    };
    let words = column![
        line(candidate.title.clone(), 13.5, font::SEMIBOLD, tokens.text),
        line(candidate.summary(), 12.0, font::REGULAR, tokens.sub),
        line(
            evidence(album, found.matched),
            12.0,
            font::SEMIBOLD,
            tokens.ink
        ),
    ]
    .spacing(2)
    .width(Fill);
    let buttons = row![
        ui::card_button(
            "Review…",
            ButtonKind::Primary,
            tokens,
            Some(msg(Message::Open(album.id.clone()))),
        ),
        ui::card_button(
            "Not this one",
            ButtonKind::Neutral,
            tokens,
            Some(msg(Message::Decline {
                id: album.id.clone(),
                source: candidate.source.clone(),
            })),
        ),
    ]
    .spacing(8);
    let (field, edge) = (tokens.field, tokens.line);
    container(
        column![
            container(
                text("Possible online match")
                    .size(size::SMALL)
                    .font(font::SEMIBOLD)
                    .line_height(1.2)
            )
            .height(16),
            row![cover, words].spacing(10).align_y(Center),
            buttons,
            ui::quiet_link(
                "Stop suggesting for this album",
                16.0,
                tokens,
                msg(Message::Stop(album.id.clone())),
            ),
        ]
        .spacing(10),
    )
    .width(Fill)
    .height(CARD_H)
    .padding(13)
    .style(move |_| {
        container::background(field).border(Border::default().rounded(10).width(1).color(edge))
    })
    .into()
}

/// One row of a track list in the dialog.
struct TrackRow<'a> {
    number: String,
    title: &'a str,
    length: Option<&'a str>,
    differs: Differs,
    /// One of the owner's that the match has just so.
    matches: bool,
}

/// The tracks of a disc in the dialog, under its row when the albums are
/// compared disc by disc or the list is on several.
struct Section<'a> {
    /// "Disc 2 · The Fame", "14 tracks · 51:30".
    head: Option<(String, String)>,
    /// Only this side has the disc.
    extra: bool,
    tracks: Vec<TrackRow<'a>>,
}

/// `rows` by disc. `discs` is each row's, `extra` those the other side does
/// not have.
fn sections<'a>(
    rows: Vec<TrackRow<'a>>,
    discs: &[Option<u32>],
    by_disc: bool,
    extra: &[u32],
    names: Option<&DiscNames>,
) -> Vec<Section<'a>> {
    let mut rows: Vec<Option<TrackRow<'a>>> = rows.into_iter().map(Some).collect();
    let parts = discs::split(discs.iter().copied());
    let headed = by_disc || parts.len() > 1;
    let section = |(disc, places): (u32, Vec<usize>)| {
        let tracks: Vec<_> = places.iter().filter_map(|at| rows[*at].take()).collect();
        let head = headed.then(|| {
            let name = names.and_then(|names| names.get(&disc));
            let count = discs::tracks_text(tracks.len());
            let total = discs::total(tracks.iter().map(|track| track.length));
            let aside = count_and_total(count, total);
            (discs::disc_title(disc, name.map(String::as_str)), aside)
        });
        Section {
            head,
            extra: extra.contains(&disc),
            tracks,
        }
    };
    parts.into_iter().map(section).collect()
}

/// "8 tracks · 34:13".
fn count_and_total(count: String, total: Option<String>) -> String {
    match total {
        Some(total) => format!("{count} · {total}"),
        None => count,
    }
}

pub fn view<'a>(app: &'a App, review: &'a Review) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let Some(album) = app.repo.library().entry(&review.id) else {
        return space().into();
    };
    let own = album.tracks.as_deref().unwrap_or_default();
    let close = || AppMessage::Entry(EntryMessage::Close);
    let mut first = Row::new().spacing(14).align_y(Center);
    first = first.push(
        text("Is this the same album?")
            .size(size::TITLE)
            .font(font::BOLD),
    );
    if review.queue {
        let queue = queue(app);
        let at = queue.iter().position(|(id, _)| *id == review.id);
        first = first.push(library_data::pager(
            format!("Suggestion {} of {}", at.unwrap_or(0) + 1, queue.len()),
            queue.len(),
            |by| msg(Message::Step(by)),
            &tokens,
        ));
    }
    let header = column![
        first
            .push(space::horizontal())
            .push(ui::icon_button(Icon::Close, 12.0, &tokens, close())),
        text("Libri found this album online. Compare it with yours before you connect them.")
            .size(12.5)
            .color(tokens.sub),
    ]
    .spacing(4);

    let Some(candidate) = &review.candidate else {
        let looking = row![
            ui::spinner(16.0, tokens.sub, app.splash_phase),
            text(format!("Looking for {} online…", album.title))
                .size(13.5)
                .color(tokens.sub),
        ]
        .spacing(10)
        .align_y(Center);
        let title = row![
            text("Find online match").size(size::TITLE).font(font::BOLD),
            space::horizontal(),
            ui::icon_button(Icon::Close, 12.0, &tokens, close()),
        ]
        .align_y(Center);
        let body = container(looking).padding([10, 0]);
        return surface(column![title, body].spacing(14).into(), 460.0, &tokens);
    };

    let fit = album_match::fit(album, candidate);
    let matched = fit.matched();
    let differs = album_match::compare(own, &candidate.tracks, &fit.tracks);
    let own_discs: Vec<Option<u32>> = own.iter().map(|track| track.disc).collect();
    let their_discs = candidate.tracks.iter().map(|track| track.disc);
    let their_discs: Vec<Option<u32>> = their_discs.collect();
    let missing = fit.discs.iter().filter(|(_, their)| their.is_none());
    let missing: Vec<u32> = missing.map(|(disc, _)| *disc).collect();
    let artist = album.creator.as_deref().unwrap_or_default();
    let title_differs = !album_match::same_text(&album.title, &candidate.title);
    let artist_differs = !artist.is_empty()
        && !album_match::same_text(artist, &candidate.artist)
        && !(album_match::is_various(artist) && album_match::is_various(&candidate.artist));

    // The two albums side by side.
    let own_list = music::has_own_list(album);
    let rated = own.iter().filter(|track| track.rating.is_some()).count();
    // "2 discs" beside the tracks, once either has more than one.
    let with_discs = |mut facts: Vec<String>, year: bool, discs: &[Option<u32>]| {
        let several = discs::count(own_discs.iter().copied()) > 1
            || discs::count(their_discs.iter().copied()) > 1;
        if several && !discs.is_empty() {
            let discs = discs::count(discs.iter().copied());
            facts.insert(usize::from(year), album_match::count_of(discs, "disc"));
        }
        facts
    };
    let mut facts = album_match::year_and_tracks(album.year(), own_list.then_some(own.len()));
    if own_list {
        facts = with_discs(facts, album.year().is_some(), &own_discs);
    }
    if rated > 0 {
        facts.push(format!("{rated} rated"));
    }
    let own_url = app.artwork.cover_url(album);
    let own_size = own_url.and_then(|url| best_size(app, url));
    let own_cover = match own_url {
        Some(_) => sized("Your cover", own_size),
        None => "No cover".to_owned(),
    };
    let marked = |on: bool| on.then_some(tokens.differs);
    let own_rows = own.iter().enumerate().map(|(at, track)| {
        let extra = missing.contains(&track.disc.unwrap_or(1));
        TrackRow {
            number: track.n.map(|n| n.to_string()).unwrap_or_default(),
            title: &track.title,
            length: track.length.as_deref(),
            differs: Differs {
                title: extra,
                length: extra,
            },
            matches: fit.tracks[at].is_some_and(|their| differs[their] == Differs::default()),
        }
    });
    let own_names = album.disc_names.as_ref();
    let mine = column_card(
        "Your album",
        info(
            ui::titled_cover(
                app.artwork.cover(album),
                theme::cover_color(&album.id),
                &album.title,
                cover_width(own_size),
                COVER,
                10.0,
            ),
            [
                (album.title.clone(), None),
                (artist.to_owned(), None),
                (facts.join(" · "), marked(!missing.is_empty())),
                (own_cover, None),
            ],
            &tokens,
        ),
        track_list(
            sections(
                own_rows.collect(),
                &own_discs,
                fit.by_disc(),
                &missing,
                own_names,
            ),
            review.expanded,
            &tokens,
        ),
        &tokens,
    );
    let their_url = candidate.cover_url.as_deref();
    let their_cover = match their_url {
        Some(url) => sized("Cover", best_size(app, url)),
        None => "No cover".to_owned(),
    };
    let their_rows = candidate.tracks.iter().zip(&differs);
    let their_rows = discs::split(their_discs.iter().copied())
        .into_iter()
        .flat_map(|(_, places)| (1..=places.len()).collect::<Vec<_>>())
        .zip(their_rows)
        .map(|(n, (track, differs))| TrackRow {
            number: n.to_string(),
            title: &track.title,
            length: track.length.as_deref(),
            differs: *differs,
            matches: false,
        });
    let list: Element<'a, AppMessage> = match review.tracks {
        Tracks::Loading => row![
            ui::spinner(12.0, tokens.sub, app.splash_phase),
            text("Loading the track list…")
                .size(size::SMALL)
                .color(tokens.sub)
        ]
        .spacing(8)
        .align_y(Center)
        .into(),
        Tracks::Failed => row![
            text("Couldn’t load the track list.")
                .size(size::SMALL)
                .color(tokens.sub),
            ui::header_link("Retry", false, &tokens, msg(Message::Retry)),
        ]
        .spacing(10)
        .align_y(Center)
        .into(),
        Tracks::Ready => track_list(
            sections(
                their_rows.collect(),
                &their_discs,
                fit.by_disc(),
                &fit.extra,
                None,
            ),
            review.expanded,
            &tokens,
        ),
    };
    let theirs = column_card(
        "Online match",
        info(
            ui::plain_cover(
                their_url.and_then(|url| app.artwork.image(url)),
                theme::cover_color(&candidate.source),
                COVER,
                COVER,
                4.0,
            ),
            [
                (candidate.title.clone(), marked(title_differs)),
                (candidate.artist.clone(), marked(artist_differs)),
                (
                    with_discs(
                        album_match::year_and_tracks(candidate.year(), candidate.track_count()),
                        candidate.year().is_some(),
                        &their_discs,
                    )
                    .join(" · "),
                    marked(!fit.extra.is_empty()),
                ),
                (their_cover, None),
            ],
            &tokens,
        ),
        list,
        &tokens,
    );
    let room = (app.window.height - 2.0 * MARGIN - AROUND).max(260.0);
    // The whole lists scroll as one, with room for the scrollbar.
    let side = if review.expanded { 12.0 } else { 0.0 };
    let both = row![mine, theirs]
        .spacing(14)
        .padding(Padding::ZERO.right(side));
    let columns = container(ui::scroll(both)).max_height(room);

    // What the comparison comes to, and what Connect leaves as it is.
    let any_difference = title_differs
        || artist_differs
        || !missing.is_empty()
        || (review.tracks == Tracks::Ready
            && candidate.tracks.iter().zip(&differs).any(|(track, d)| {
                (d.title || d.length) && !fit.extra.contains(&track.disc.unwrap_or(1))
            }));
    let mut lines = Vec::new();
    let mut only_online = None;
    if review.tracks == Tracks::Ready {
        if own.is_empty() {
            lines.push("Your album has no tracks to compare.".to_owned());
        } else if fit.by_disc() {
            (lines, only_online) = album_match::disc_evidence(&own_discs, &fit, "the online album");
        } else {
            lines.push(format!("{}.", evidence(album, matched)));
        }
    }
    lines.extend(only_online.map(|discs| {
        let marked = if any_difference {
            ""
        } else {
            ", marked in orange"
        };
        format!("{discs}{marked}.")
    }));
    if any_difference {
        lines.push("Differences are marked in orange.".to_owned());
    }
    let mut body = Column::new().spacing(14).push(header).push(columns);
    if !lines.is_empty() {
        body = body.push(text(lines.join(" ")).size(12.5).color(tokens.sub));
    }
    let mut options = Column::new().spacing(12);
    if has_own_cover(album) {
        let cover = match own_size {
            Some((w, h)) => format!("Your {w} × {h} cover"),
            None => "Your cover".to_owned(),
        };
        options = options.push(keep_option(
            "Keep my cover",
            format!("{cover} stays. The link is saved either way."),
            review.keep_cover,
            Message::KeepCover,
            &tokens,
        ));
    }
    if own_list {
        options = options.push(keep_option(
            "Keep my track list and ratings",
            tracks_stay(own, &fit.extra),
            review.keep_tracks,
            Message::KeepTracks,
            &tokens,
        ));
    }
    if has_own_cover(album) || own_list {
        body = body.push(options);
    }
    if own_list
        && !review.keep_tracks
        && review.tracks == Tracks::Ready
        && let Some(lost) =
            album_match::lost_ratings(&album_match::move_ratings(album, candidate).lost)
    {
        body = body.push(text(lost).size(size::SMALL).color(tokens.differs));
    }

    let mut left = Row::new().spacing(8).push(ui::dialog_button(
        "Look for another…",
        ButtonKind::Neutral,
        &tokens,
        Some(msg(Message::Another)),
    ));
    if !app.matches.matches.is_stopped(&album.id) {
        left = left.push(ui::dialog_button(
            "Stop suggesting for this album",
            ButtonKind::Neutral,
            &tokens,
            Some(msg(Message::Stop(album.id.clone()))),
        ));
    }
    let ready = review.connect(album).is_some();
    let mut footer = row![left, space::horizontal()].spacing(8);
    if review.queue {
        footer = footer.push(ui::dialog_button(
            "Skip",
            ButtonKind::Neutral,
            &tokens,
            Some(msg(Message::Skip)),
        ));
    }
    let footer = footer
        .push(ui::dialog_button(
            "Not this one",
            ButtonKind::Neutral,
            &tokens,
            Some(msg(Message::Decline {
                id: album.id.clone(),
                source: candidate.source.clone(),
            })),
        ))
        .push(ui::dialog_button(
            "Connect",
            ButtonKind::Primary,
            &tokens,
            ready.then_some(msg(Message::Connect)),
        ));
    surface(body.push(footer).into(), WIDTH, &tokens)
}

/// The dialog's panel: the dialogs' surface in the opaque dialog color, as
/// the Edit dialog has it, so the chips and columns on it show.
fn surface<'a>(
    body: Element<'a, AppMessage>,
    width: f32,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let tokens = *tokens;
    container(body)
        .width(width)
        .padding(20)
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.dialog)),
            ..ui::panel_style(&tokens, 14.0)
        })
        .into()
}

/// "Your cover · 1400 × 1400"; the label alone until the size is known.
fn sized(label: &str, size: Option<(u32, u32)>) -> String {
    match size {
        Some((w, h)) => format!("{label} · {w} × {h}"),
        None => label.to_owned(),
    }
}

/// The owner's cover in the image's own shape, `COVER` tall; square until it
/// is measured.
fn cover_width(size: Option<(u32, u32)>) -> f32 {
    size.map_or(COVER, |(w, h)| {
        (COVER * w as f32 / h.max(1) as f32).clamp(COVER / 2.0, COVER)
    })
}

/// "Your 16 tracks and 1 rating stay as you entered them.", and what of the
/// online album stays out: with discs of its own (`extra`), "Your 8 tracks
/// and 2 ratings stay as they are. Disc 2 isn't added."
fn tracks_stay(own: &[Track], extra: &[u32]) -> String {
    let rated = own.iter().filter(|track| track.rating.is_some()).count();
    let tracks = album_match::count_of(own.len(), "track");
    if !extra.is_empty() {
        let stay = match (own.len(), rated) {
            (1, 0) => "Your 1 track stays as it is".to_owned(),
            (_, 0) => format!("Your {tracks} stay as they are"),
            _ => {
                let ratings = album_match::count_of(rated, "rating");
                format!("Your {tracks} and {ratings} stay as they are")
            }
        };
        let (discs, one) = album_match::discs_named(extra);
        let verb = if one { "isn't" } else { "aren't" };
        return format!("{stay}. {discs} {verb} added.");
    }
    match (own.len(), rated) {
        (1, 0) => "Your 1 track stays as you entered it.".to_owned(),
        (_, 0) => format!("Your {tracks} stay as you entered them."),
        (_, rated) => format!(
            "Your {tracks} and {} stay as you entered them.",
            album_match::count_of(rated, "rating")
        ),
    }
}

/// One of the two albums: its caps label, its cover and facts, its tracks.
fn column_card<'a>(
    label: &str,
    info: Element<'a, AppMessage>,
    list: Element<'a, AppMessage>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let body = column![
        text(label.to_uppercase())
            .size(11.5)
            .font(font::BOLD)
            .color(tokens.sub),
        info,
        list
    ]
    .spacing(10);
    ui::inset(body, 14, tokens).width(Fill).into()
}

/// The cover, and beside it the title, the artist, the year and tracks, and
/// the cover's size; a color marks what differs.
fn info<'a>(
    cover: Element<'a, AppMessage>,
    lines: [(String, Option<iced::Color>); 4],
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let looks = [
        (15.0, font::BOLD, tokens.text),
        (13.0, font::REGULAR, tokens.sub),
        (12.5, font::REGULAR, tokens.sub),
        (12.5, font::REGULAR, tokens.sub),
    ];
    let lines = lines
        .into_iter()
        .zip(looks)
        .filter(|((words, _), _)| !words.is_empty())
        .map(|((words, marked), (text_size, face, color))| {
            let color = Some(marked.unwrap_or(color));
            ui::music::cut_line(&words, text_size, face, color, tokens)
        });
    row![cover, Column::with_children(lines).spacing(3).width(Fill)]
        .spacing(12)
        .align_y(Center)
        .height(COVER)
        .into()
}

/// The first tracks of each disc, or all of them, with the lines that show
/// the rest: six of a one-disc album, three of a disc, one of a disc only
/// this side has or of a box of many.
fn track_list<'a>(
    sections: Vec<Section<'a>>,
    expanded: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    if sections.iter().all(|section| section.tracks.is_empty()) {
        return text("No tracks.")
            .size(size::SMALL)
            .color(tokens.sub)
            .into();
    }
    let many = sections.len() > 3;
    let mut any_folds = false;
    let mut list = Column::new();
    for (at, section) in sections.into_iter().enumerate() {
        let first = match &section.head {
            None => FIRST_TRACKS,
            Some(_) if section.extra || many => 1,
            Some(_) => FIRST_OF_DISC,
        };
        let headed = section.head.is_some();
        if let Some((title, aside)) = section.head {
            let color = |plain| if section.extra { tokens.differs } else { plain };
            let height = if at == 0 { TRACK_H } else { TRACK_H + 6.0 };
            list = list.push(
                row![
                    ui::music::cut_line(&title, 12.5, font::BOLD, Some(color(tokens.text)), tokens),
                    ui::figure(aside, 12.0, color(tokens.sub)),
                ]
                .spacing(10)
                .align_y(iced::Bottom)
                .height(height)
                .padding(Padding::ZERO.bottom(4)),
            );
        }
        // One more is shown rather than counted.
        let more = section.tracks.len().saturating_sub(first);
        let folds = more > 1;
        any_folds |= folds;
        let shown = if folds && !expanded {
            first
        } else {
            section.tracks.len()
        };
        let all_match = section.tracks[shown..].iter().all(|track| track.matches);
        list = section_rows(list, section.tracks, shown, section.extra, tokens);
        if folds && !expanded {
            let label = match (headed, all_match) {
                (false, _) => format!("… {more} more tracks"),
                (true, true) => format!("… {more} more, all matching"),
                (true, false) => format!("… {more} more"),
            };
            let link = if section.extra {
                ui::colored_link(label, 20.0, tokens.differs, tokens, msg(Message::Expand))
            } else {
                ui::quiet_link(label, 20.0, tokens, msg(Message::Expand))
            };
            list = list.push(container(link).center_y(TRACK_H));
        }
    }
    if any_folds && expanded {
        let link = ui::quiet_link("Show fewer tracks", 20.0, tokens, msg(Message::Expand));
        list = list.push(container(link).center_y(TRACK_H));
    }
    list.into()
}

fn section_rows<'a>(
    mut list: Column<'a, AppMessage>,
    tracks: Vec<TrackRow<'a>>,
    shown: usize,
    extra: bool,
    tokens: &Tokens,
) -> Column<'a, AppMessage> {
    for track in tracks.into_iter().take(shown) {
        let color = |differs: bool, plain| if differs { tokens.differs } else { plain };
        let mut line = row![
            container(ui::figure(track.number, 12.0, color(extra, tokens.sub))).width(16),
            ui::music::cut_line(
                track.title,
                13.0,
                font::REGULAR,
                Some(color(track.differs.title, tokens.text)),
                tokens
            ),
        ]
        .spacing(10)
        .align_y(Center)
        .height(TRACK_H);
        if let Some(length) = track.length {
            let color = color(track.differs.length, tokens.sub);
            line = line.push(ui::figure(length.to_owned(), 12.0, color));
        }
        list = list.push(line);
    }
    list
}

/// A box to keep something, with what it means under its label. The whole
/// row takes the press.
fn keep_option<'a>(
    label: &'a str,
    help: String,
    on: bool,
    message: Message,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    use ui::FocusExt;
    button(
        row![
            container(ui::tick_box(on, 16.0, 4.0, 10.0, tokens)).padding(Padding::ZERO.top(1)),
            column![
                text(label).size(13.5).font(font::MEDIUM).color(tokens.text),
                text(help).size(12).color(tokens.sub),
            ]
            .spacing(2),
        ]
        .spacing(10),
    )
    .padding(0)
    .on_press(msg(message))
    .style(|_, _| button::Style::default())
    .focusable(6.0, tokens)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup::fake;
    use crate::screens::Screen;
    use iced_test::simulator;

    const ID: &str = "music/irish-pub-songs-various-artists";
    const MATCH: &str = "fake:album:irish-pub-songs";

    /// The library with the design's album in it, its details open.
    fn with_album(change: impl Fn(&mut Entry)) -> App {
        let mut app = App::new(Screen::Library);
        let mut album = fake::irish_pub_songs();
        change(&mut album);
        app.apply(Operation::AddEntry(album));
        app.library.selected = Some(ID.into());
        // Any update looks for what the screen wants.
        let _ = app.update(AppMessage::Entry(EntryMessage::Close));
        app
    }

    fn send(app: &mut App, message: Message) {
        let _ = app.update(msg(message));
    }

    fn album(app: &App) -> &Entry {
        app.repo.library().entry(ID).unwrap()
    }

    fn review(app: &App) -> &Review {
        match &app.dialog {
            Some(Dialog::Review(review)) => review,
            other => panic!("no review: {other:?}"),
        }
    }

    fn shows(app: &App, words: &str) -> bool {
        let view = app.view();
        let mut ui = simulator(view);
        ui.find(words).is_ok()
    }

    fn own_cover(album: &mut Entry) {
        album.cover_from = Some("repo:music/irish-pub-songs-various-artists.jpg".into());
    }

    #[test]
    fn a_match_with_a_disc_more_is_compared_per_disc() {
        let mut app = App::new(Screen::Library);
        app.show_album(fake::fame_monster(), true);
        for words in [
            "Disc 1",
            "8 tracks · 34:13",
            "Disc 2",
            "14 tracks · 50:21",
            "… 13 more",
            "Disc 1: 8 of 8 tracks match. Disc 2 is only in the online album, marked in orange.",
            "Your 8 tracks and 2 ratings stay as they are. Disc 2 isn't added.",
        ] {
            let size = crate::app::WINDOW_SIZE;
            let mut ui = iced_test::Simulator::with_size(crate::app::settings(), size, app.view());
            assert!(ui.find(words).is_ok(), "{words}");
        }
        // Kept, the list is still the one disc's.
        send(&mut app, Message::Connect);
        let id = fake::fame_monster().id;
        let entry = app.repo.library().entry(&id).unwrap();
        assert_eq!(
            entry.source.as_deref(),
            Some("fake:album:the-fame-monster-deluxe")
        );
        assert_eq!(entry.tracks, fake::fame_monster().tracks);
    }

    #[test]
    fn the_card_suggests_and_looking_writes_nothing() {
        let app = with_album(|_| {});
        let before = album(&app).clone();
        assert_eq!(before, fake::irish_pub_songs(), "nothing is written");
        let known = &app.matches.matches;
        assert_eq!(known.suggestion(ID).unwrap().source, MATCH, "for the phone");
        assert!(known.declined(ID).is_empty() && !known.is_stopped(ID));
        // The lines beside the cover are cut to its width as they are laid
        // out, where the simulator does not look for them.
        let found = app.album_matches.suggestion(&before, &app.matches.matches);
        let found = found.expect("a suggestion");
        assert_eq!(
            found.candidate.summary(),
            "Various Artists · 1999 · 16 tracks"
        );
        assert_eq!(evidence(&before, found.matched), "14 of 16 tracks match");
        for words in [
            "Possible online match",
            "Review…",
            "Not this one",
            "Stop suggesting for this album",
        ] {
            assert!(shows(&app, words), "{words}");
        }
        // The match's cover is never the album's.
        assert_eq!(app.artwork.cover_url(&before), None);
        assert_eq!(app.artwork.source_of(&before), None);
    }

    #[test]
    fn not_this_one_is_remembered_and_the_card_goes() {
        let mut app = with_album(|_| {});
        send(
            &mut app,
            Message::Decline {
                id: ID.into(),
                source: MATCH.into(),
            },
        );
        assert_eq!(app.matches.matches.declined(ID), [MATCH]);
        assert!(!shows(&app, "Possible online match"));
        // Opened again, the other compilation is no match either, and the
        // declined one never comes back.
        app.library.selected = None;
        let _ = app.update(AppMessage::Entry(EntryMessage::Close));
        app.library.selected = Some(ID.into());
        let _ = app.update(AppMessage::Entry(EntryMessage::Close));
        assert!(!shows(&app, "Possible online match"));
        assert_eq!(album(&app).source, None);
    }

    #[test]
    fn after_stop_suggesting_the_menu_is_the_way_back() {
        let mut app = with_album(|_| {});
        send(&mut app, Message::Stop(ID.into()));
        assert!(app.matches.matches.is_stopped(ID));
        assert!(!shows(&app, "Possible online match"));
        send(&mut app, Message::Find(ID.into()));
        assert_eq!(review(&app).candidate.as_ref().unwrap().source, MATCH);
        assert!(!shows(&app, "Stop suggesting for this album"), "it has");
        assert!(shows(&app, "Not this one"));
        // The close icon only closes.
        let _ = app.update(AppMessage::Entry(EntryMessage::Close));
        assert!(app.dialog.is_none());
        assert_eq!(album(&app).source, None);
        assert!(app.matches.matches.declined(ID).is_empty());
    }

    #[test]
    fn without_a_clear_match_the_menu_opens_the_lookup_and_a_pick_comes_back() {
        let mut app = with_album(|album| album.title = "Irish Pub Songs II".into());
        assert!(!shows(&app, "Possible online match"));
        send(&mut app, Message::Find(ID.into()));
        let Some(Dialog::Form(form)) = &app.dialog else {
            panic!("the lookup");
        };
        assert!(form.matching.is_some());
        assert_eq!(form.query, "Irish Pub Songs II");
        assert!(form.offers_extended() || !form.matches().is_empty());
        let at = form
            .matches()
            .iter()
            .position(|m| m.source == MATCH)
            .expect("the compilation");
        // The arrows mark, Enter picks, and neither saves the form.
        let _ = app.update(AppMessage::Key(crate::app::KeyPress::Down));
        let _ = app.update(AppMessage::Key(crate::app::KeyPress::Save));
        assert!(matches!(&app.dialog, Some(Dialog::Form(form)) if form.picked == Some(0)));
        let _ = app.update(AppMessage::Entry(EntryMessage::Pick(at)));
        let review = review(&app);
        assert_eq!(review.tracks, Tracks::Ready);
        assert_eq!(review.candidate.as_ref().unwrap().tracks.len(), 16);
        assert_eq!(album(&app).source, None, "a pick connects nothing");
    }

    #[test]
    fn look_for_another_goes_back_to_the_dialog_it_came_from() {
        let mut app = with_album(own_cover);
        send(&mut app, Message::Open(ID.into()));
        send(&mut app, Message::KeepTracks);
        send(&mut app, Message::Another);
        assert!(matches!(&app.dialog, Some(Dialog::Form(form)) if form.matching.is_some()));
        assert!(!shows(&app, "Songs") || shows(&app, "Find online match"));
        let _ = app.update(AppMessage::Key(crate::app::KeyPress::Escape));
        assert!(!review(&app).keep_tracks, "as it was left");
        send(&mut app, Message::Another);
        let _ = app.update(AppMessage::Entry(EntryMessage::Pick(1)));
        assert!(!review(&app).keep_tracks && review(&app).keep_cover);
        assert_eq!(
            review(&app).candidate.as_ref().unwrap().source,
            "fake:album:irish-pub-songs-2012"
        );
    }

    #[test]
    fn connect_with_both_boxes_only_stores_the_link() {
        let mut app = with_album(own_cover);
        let before = album(&app).clone();
        send(&mut app, Message::Open(ID.into()));
        assert!(review(&app).keep_cover && review(&app).keep_tracks);
        for words in [
            "Is this the same album?",
            "14 of 16 tracks match. Differences are marked in orange.",
            "Keep my cover",
            "Your cover stays. The link is saved either way.",
            "Keep my track list and ratings",
            "Your 16 tracks and 1 rating stay as you entered them.",
            "1999 · 16 tracks · 1 rated",
        ] {
            assert!(shows(&app, words), "{words}");
        }
        send(&mut app, Message::Connect);
        assert!(app.dialog.is_none());
        let expected = Entry {
            source: Some(MATCH.into()),
            cover_keep_mine: Some(true),
            ..before
        };
        assert_eq!(album(&app), &expected);
        assert!(!shows(&app, "Possible online match"));
        assert!(shows(&app, "Edit tracks"), "the list is still the owner's");
    }

    #[test]
    fn connect_without_the_cover_takes_the_matchs() {
        let mut app = with_album(own_cover);
        let before = album(&app).clone();
        send(&mut app, Message::Open(ID.into()));
        send(&mut app, Message::KeepCover);
        send(&mut app, Message::Connect);
        let expected = Entry {
            source: Some(MATCH.into()),
            cover_from: None,
            ..before
        };
        assert_eq!(album(&app), &expected);
    }

    #[test]
    fn connect_without_the_track_list_moves_the_ratings_by_title() {
        let mut app = with_album(|album| {
            own_cover(album);
            let tracks = album.tracks.as_mut().unwrap();
            // "Dirty Old Town", spelled otherwise online, and a track that
            // is not on the match.
            tracks[3].rating = Some(8);
            tracks[15].rating = Some(10);
        });
        send(&mut app, Message::Open(ID.into()));
        assert!(!shows(&app, "1 rating can't be moved: The Parting Glass"));
        send(&mut app, Message::KeepTracks);
        assert!(shows(&app, "1 rating can't be moved: The Parting Glass"));
        send(&mut app, Message::Connect);
        let saved = album(&app);
        assert_eq!(saved.source.as_deref(), Some(MATCH));
        assert!(saved.cover_from.is_some() && saved.cover_keep_mine == Some(true));
        let id = |n: usize| Some(format!("fake:track:fake-album-irish-pub-songs:{n}"));
        assert_eq!(
            saved.tracks.as_deref().unwrap(),
            [
                Track::rated("Whiskey in the Jar", id(2), 9),
                Track::rated("Dirty Ol' Town", id(4), 8),
            ]
        );
    }

    #[test]
    fn connect_with_neither_box_takes_the_cover_and_the_list() {
        let mut app = with_album(|album| {
            own_cover(album);
            for track in album.tracks.iter_mut().flatten() {
                track.rating = None;
            }
        });
        send(&mut app, Message::Open(ID.into()));
        assert!(shows(&app, "Your 16 tracks stay as you entered them."));
        send(&mut app, Message::KeepCover);
        send(&mut app, Message::KeepTracks);
        send(&mut app, Message::Connect);
        let saved = album(&app);
        assert_eq!(saved.source.as_deref(), Some(MATCH));
        assert_eq!(saved.cover_from, None);
        assert_eq!(saved.cover_keep_mine, None);
        assert_eq!(saved.tracks, None, "nothing rated, so nothing stored");
    }

    #[test]
    fn a_box_shows_only_for_what_the_album_has() {
        let mut app = with_album(|_| {});
        send(&mut app, Message::Open(ID.into()));
        assert!(!shows(&app, "Keep my cover"));
        assert!(shows(&app, "Keep my track list and ratings"));
        // Another match's cover, picked: offered, and not kept by itself.
        let mut app = with_album(|album| album.cover_from = Some("fake:album:other".into()));
        send(&mut app, Message::Open(ID.into()));
        assert!(shows(&app, "Keep my cover") && !review(&app).keep_cover);
        send(&mut app, Message::KeepCover);
        send(&mut app, Message::Connect);
        assert_eq!(album(&app).cover_from.as_deref(), Some("fake:album:other"));
        assert_eq!(album(&app).cover_keep_mine, None);
    }

    #[test]
    fn connect_waits_for_the_tracks_that_replace_the_albums() {
        let mut app = with_album(|_| {});
        send(&mut app, Message::Open(ID.into()));
        let Some(Dialog::Review(open)) = &mut app.dialog else {
            panic!("the dialog");
        };
        open.tracks = Tracks::Loading;
        open.keep_tracks = false;
        let _ = app.update(AppMessage::Key(crate::app::KeyPress::Enter));
        assert!(app.dialog.is_some() && album(&app).source.is_none());
        // With the album's own list kept there is nothing to wait for.
        send(&mut app, Message::KeepTracks);
        let _ = app.update(AppMessage::Key(crate::app::KeyPress::Enter));
        assert_eq!(album(&app).source.as_deref(), Some(MATCH));
        assert_eq!(album(&app).tracks, fake::irish_pub_songs().tracks);
    }

    #[test]
    fn the_list_unfolds_past_six_tracks() {
        let mut app = with_album(|_| {});
        send(&mut app, Message::Open(ID.into()));
        assert!(shows(&app, "… 10 more tracks"));
        assert!(!shows(&app, "Galway Bay"));
        send(&mut app, Message::Expand);
        assert!(shows(&app, "Galway Bay"));
        assert!(shows(&app, "Show fewer tracks"));
    }
}
