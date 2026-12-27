//! The Coming soon page (decided 2026-11-07, mockup "Coming soon"): the
//! one upcoming list (`crate::upcoming`) in full, in three slices.
//! Library is what the owner has on the way; Discover what the daily
//! check found for things the owner has (`crate::discover`); All both,
//! library rows marked Want and Discover rows with "+ Add". A segmented
//! control beside the title switches them (Shift+← and Shift+→, and a
//! side-scroll or Shift+wheel anywhere on the page, too), and the list slides like a Plasma
//! desktop switch while the header, the chips, the rail and the panel
//! stay. Type chips narrow a slice, remembered per slice. The rows are
//! grouped by month, then year, then "Date not set", in the text, cover
//! and grid views, remembered for the page. The text and cover views have
//! pinned month headers; the grid is one continuous block, where the date
//! under each tile and the section rail are the only date cues. All three
//! have the section rail on the right.
//!
//! The panel is the type screens' (pinned by default, key "soon"): with
//! nothing selected a glance of Next up, New in Discover, By type and
//! Hidden; a library row selected shows the entry's details; a Discover
//! row a preview with Add to library and Not interested. A later part of
//! a season ("Title · Season 3, Part 2") is a library row whose menu has
//! Not interested as well; hidden, it is in the Hidden group with the
//! hidden Discover titles. A library row that is out has Hide from Coming
//! soon instead, which takes it off the page and Home (`menu::Target::Out`). The type panel's
//! Coming soon › See all opens a popover over the panel with that type's
//! upcoming titles, and "Open Coming soon ›" at its bottom opens the page.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use iced::mouse::ScrollDelta;
use iced::widget::{Column, Row, Stack, button, column, container, row, space, stack, text};
use iced::{Background, Border, Center, Color, Element, Fill, FillPortion, Padding, Vector};

use super::{Message, State, View, entries, menu, panel, rail};
use crate::animation::Spring;
use crate::app::{App, Message as AppMessage};
use crate::artwork::Wants;
use crate::discover::Found;
use crate::model::{Date, Entry, Library, MediaType, Released};
use crate::public_rating::Ask;
use crate::screens::{entry, following};
use crate::theme::{self, Tokens, font};
use crate::ui::{self, ButtonKind, FocusExt, Icon};
use crate::upcoming::{self, GroupKey, SortKey, Upcoming};

fn msg(message: Message) -> AppMessage {
    AppMessage::Library(message)
}

/// Which titles the page lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Slice {
    #[default]
    Library,
    Discover,
    All,
}

impl Slice {
    pub const ALL: [Slice; 3] = [Slice::Library, Slice::Discover, Slice::All];

    pub fn label(self) -> &'static str {
        match self {
            Slice::Library => "Library",
            Slice::Discover => "Discover",
            Slice::All => "All",
        }
    }

    pub fn index(self) -> usize {
        Slice::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// The slice `by` steps on, wrapping at both ends.
    pub fn step(self, by: isize) -> Slice {
        let n = Slice::ALL.len() as isize;
        Slice::ALL[(self.index() as isize + by).rem_euclid(n) as usize]
    }

    /// Whether going from `self` to `to` reads as forward: the next
    /// segment, or the wrap from All to Library; the other way back.
    pub fn forward_to(self, to: Slice) -> bool {
        let n = Slice::ALL.len();
        (self.index() + 1) % n == to.index()
    }
}

/// How much longer the slide takes than KWin's desktop switch at the same
/// Plasma speed: three times (owner's request, 2026-11-07, after the KWin
/// copy felt quick next to the phone's swipe, which settles on Flutter's
/// softer scroll spring, and twice still did).
pub const SLOWER: f32 = 3.0;

/// The space between two slices as they pass, KWin's gap between desktops
/// (`HorizontalGap`, 45 px by default).
pub const GAP: f32 = 45.0;

/// The list on its way to another slice, moved as KWin moves the desktops:
/// the page is a row of slices, Library, Discover, All and round again
/// (Music's Artists, Albums and Songs tabs slide the same way, as a row of
/// their own), and the list's position along it (in slices) rides
/// `animation::Spring::desktop_switch`, slowed by `SLOWER`, toward the
/// slice picked. A switch
/// during a switch starts from where the list is, at the speed it has, as
/// KWin's does, so quick presses run on smoothly.
#[derive(Debug, Clone, PartialEq)]
pub struct SliceSlide {
    since: Instant,
    /// Where the list was at `since`, in slices from Library.
    start: f32,
    /// Its velocity then, in slices a second.
    velocity: f32,
    /// Where it comes to rest: the picked slice's place one step from the
    /// slice it was headed for, so All to Library wraps forward and
    /// Library to All back.
    pub anchor: f32,
    spring: Spring,
    end: Instant,
}

impl SliceSlide {
    /// A slide to `to` from `from` at rest (their places in a row of `n`),
    /// or from wherever `moving` has the list, keeping its speed. `slot` is a slice's width with the
    /// gap, in device pixels: the slide ends once the list is within half
    /// a device pixel of rest and slower than 30 a second, when the drawn
    /// offset (rounded to device pixels) has reached its last value, so
    /// no sub-pixel crawl is left; KWin waits for 1 px and 1 px a second.
    pub fn toward(
        moving: Option<&SliceSlide>,
        from: usize,
        to: usize,
        n: usize,
        spring: Spring,
        slot: f32,
        now: Instant,
    ) -> SliceSlide {
        let (start, velocity, heading) = match moving {
            Some(moving) => {
                let (start, velocity) = moving.at(now);
                (start, velocity, moving.anchor)
            }
            None => (from as f32, 0.0, from as f32),
        };
        // The step from the slice the list is headed for, so Discover to
        // All goes on forward even while the list is still nearer Library.
        let anchor = nearest(to, n, heading);
        SliceSlide::to_anchor(start, velocity, anchor, spring, slot, now)
    }

    /// A slide one place on (`step` 1) or back (-1) from `from` at rest,
    /// or from where `moving` is headed. A row of two has no nearer way
    /// round, so the plan page's This plan | All says which way it goes.
    pub fn step(
        moving: Option<&SliceSlide>,
        from: usize,
        step: isize,
        spring: Spring,
        slot: f32,
        now: Instant,
    ) -> SliceSlide {
        let (start, velocity, heading) = match moving {
            Some(moving) => {
                let (start, velocity) = moving.at(now);
                (start, velocity, moving.anchor)
            }
            None => (from as f32, 0.0, from as f32),
        };
        SliceSlide::to_anchor(start, velocity, heading + step as f32, spring, slot, now)
    }

    fn to_anchor(
        start: f32,
        velocity: f32,
        anchor: f32,
        spring: Spring,
        slot: f32,
        now: Instant,
    ) -> SliceSlide {
        let pixel = 1.0 / slot.max(1.0);
        SliceSlide {
            since: now,
            start,
            velocity,
            anchor,
            spring,
            end: now + spring.settle(start - anchor, velocity, 0.5 * pixel, 30.0 * pixel),
        }
    }

    fn at(&self, now: Instant) -> (f32, f32) {
        let t = now.saturating_duration_since(self.since).as_secs_f32();
        let (distance, velocity) = self.spring.at(self.start - self.anchor, self.velocity, t);
        (self.anchor + distance, velocity)
    }

    /// Where the list is at `now`, in slices from Library.
    pub fn position(&self, now: Instant) -> f32 {
        if self.done(now) {
            self.anchor
        } else {
            self.at(now).0
        }
    }

    /// Whether the slice it left lies ahead: the list moves left.
    pub fn forward(&self) -> bool {
        self.anchor > self.start
    }

    pub fn done(&self, now: Instant) -> bool {
        now >= self.end
    }
}

/// The place of the slice at `index` of `n` in the endless row nearest
/// `position`.
fn nearest(index: usize, n: usize, position: f32) -> f32 {
    let (index, n) = (index as f32, n as f32);
    index + ((position - index) / n).round() * n
}

/// One row of the page.
#[derive(Debug, Clone)]
pub enum SoonRow<'a> {
    Library(Upcoming<'a>),
    Found(&'a Found),
}

impl<'a> SoonRow<'a> {
    fn media(&self) -> MediaType {
        match self {
            SoonRow::Library(row) => row.entry.media,
            SoonRow::Found(found) => found.media,
        }
    }

    fn title(&self) -> &str {
        match self {
            SoonRow::Library(row) => &row.entry.title,
            SoonRow::Found(found) => &found.title,
        }
    }

    fn sub(&self) -> Option<String> {
        match self {
            SoonRow::Library(row) => row.sub(),
            SoonRow::Found(found) => found.sub.clone(),
        }
    }

    /// The line under the title: the kind and the creator, or why the
    /// item is here.
    fn line(&self) -> String {
        match self {
            SoonRow::Library(row) => row.line(),
            SoonRow::Found(found) => found.why.clone(),
        }
    }

    fn released(&self) -> Option<Released> {
        match self {
            SoonRow::Library(row) => row.released,
            SoonRow::Found(found) => found.date(),
        }
    }

    fn sort_key(&self, today: Date) -> SortKey {
        SortKey::of(self.released(), today)
    }

    /// What a right-click on the row opens the menu for: the title's own
    /// menu for one of the library, Discover's for one it found.
    fn menu_target(&self, today: Date) -> menu::Target {
        match self {
            SoonRow::Library(upcoming) => library_target(upcoming, today),
            SoonRow::Found(found) => menu::Target::Found(found.key.clone()),
        }
    }

    /// The key a click and the arrow keys go by.
    pub fn key(&self) -> String {
        match self {
            SoonRow::Library(row) => row.key(),
            SoonRow::Found(found) => found.key.clone(),
        }
    }

    /// "Title · Season 3, Part 2".
    fn full_title(&self) -> String {
        match self {
            SoonRow::Library(row) => row.full_title(),
            SoonRow::Found(found) => found.full_title(),
        }
    }
}

/// The right-click menu of a row of the library's, here and in Home's
/// Coming soon: with Hide from Coming soon once it is out, with Not
/// interested for a part still ahead.
pub fn library_target(row: &Upcoming<'_>, today: Date) -> menu::Target {
    if row.is_out(today) {
        menu::Target::Out(row.key())
    } else if row.part.is_some() {
        menu::Target::Part(row.key())
    } else {
        menu::Target::Entry(row.entry.id.clone())
    }
}

/// The library's rows as they are listed now.
fn listed(app: &App) -> Vec<Upcoming<'_>> {
    let state = &app.library;
    upcoming::library_upcoming(app.repo.library(), app.today, &state.picked, &state.coming)
}

/// "Severance · Season 3" of the listed row `key`, when it is out.
pub fn released_title(app: &App, key: &str) -> Option<String> {
    let rows = listed(app).into_iter().filter(|row| row.is_out(app.today));
    let mut rows = rows.filter(|row| row.key() == key);
    rows.next().map(|row| row.full_title())
}

/// The key of the first row of entry `id` when that one is out.
pub fn released_key(app: &App, id: &str) -> Option<String> {
    let row = listed(app).into_iter().find(|row| row.entry.id == id)?;
    row.is_out(app.today).then(|| row.key())
}

/// The widget id of a row, for `reveal`.
pub fn row_key(key: &str) -> String {
    entries::row_id(key)
}

/// A group of rows under one header.
pub struct Group<'a> {
    pub key: GroupKey,
    pub rows: Vec<SoonRow<'a>>,
    /// The last group of Discover and All once "Hidden · N ›" was pressed.
    pub hidden: bool,
}

impl Group<'_> {
    fn name(&self, today: Date) -> String {
        if self.hidden {
            "Hidden".into()
        } else {
            self.key.name(today)
        }
    }

    fn rail(&self, today: Date) -> String {
        if self.hidden {
            "Hidden".into()
        } else {
            self.key.rail(today)
        }
    }
}

/// The page's lists for `app`, worked out once per view.
pub struct Lists<'a> {
    today: Date,
    pub library: Vec<Upcoming<'a>>,
    pub discover: Vec<&'a Found>,
    /// What Not interested hides: Discover's titles, and the later parts
    /// of seasons.
    pub hidden: Vec<SoonRow<'a>>,
}

impl<'a> Lists<'a> {
    pub fn of(app: &'a App) -> Lists<'a> {
        let library = app.repo.library();
        let (discover, hidden) =
            app.discover
                .lists_at(library, app.repo.revision(), &app.shared.settings);
        let state = &app.library;
        let parts = upcoming::hidden_parts(library, app.today, &state.coming);
        let mut hidden: Vec<SoonRow<'a>> = hidden.into_iter().map(SoonRow::Found).collect();
        hidden.extend(parts.into_iter().map(SoonRow::Library));
        sort_rows(&mut hidden, app.today);
        Lists {
            today: app.today,
            library: upcoming::library_upcoming(library, app.today, &state.picked, &state.coming),
            discover,
            hidden,
        }
    }

    /// The rows of `slice`, before the type chips, in the lists' order.
    pub fn pool(&self, slice: Slice) -> Vec<SoonRow<'a>> {
        let mut rows: Vec<SoonRow<'a>> = Vec::new();
        if slice != Slice::Discover {
            rows.extend(self.library.iter().copied().map(SoonRow::Library));
        }
        if slice != Slice::Library {
            rows.extend(self.discover.iter().copied().map(SoonRow::Found));
        }
        sort_rows(&mut rows, self.today);
        rows
    }

    /// The panel's Next up: the first of the library's still ahead.
    fn next_up(&self) -> impl Iterator<Item = &Upcoming<'a>> {
        let ahead = (self.library.iter()).filter(|row| !row.is_out(self.today));
        ahead.take(NEXT_UP)
    }

    /// `rows` narrowed to `types` (every type with none picked).
    pub fn typed(rows: Vec<SoonRow<'a>>, types: &BTreeSet<MediaType>) -> Vec<SoonRow<'a>> {
        if types.is_empty() {
            return rows;
        }
        rows.into_iter()
            .filter(|row| types.contains(&row.media()))
            .collect()
    }

    /// The hidden items narrowed to `types`.
    fn typed_hidden(&self, types: &BTreeSet<MediaType>) -> Vec<SoonRow<'a>> {
        Lists::typed(self.hidden.clone(), types)
    }

    /// How many rows `slice` has with the chips of `types`.
    pub fn count(&self, slice: Slice, types: &BTreeSet<MediaType>) -> usize {
        Lists::typed(self.pool(slice), types).len()
    }
}

fn sort_rows(rows: &mut [SoonRow<'_>], today: Date) {
    rows.sort_by(|a, b| {
        upcoming::compare(a.sort_key(today), a.title(), b.sort_key(today), b.title())
    });
}

/// `rows` in their groups (out already, month, year, none), in order.
pub fn groups<'a>(rows: Vec<SoonRow<'a>>, today: Date) -> Vec<Group<'a>> {
    let mut groups: Vec<Group<'a>> = Vec::new();
    for row in rows {
        let key = GroupKey::of(row.released(), today);
        match groups.last_mut() {
            Some(group) if group.key == key => group.rows.push(row),
            _ => groups.push(Group {
                key,
                rows: vec![row],
                hidden: false,
            }),
        }
    }
    groups
}

/// The groups the page shows now: the slice's rows under the chips, and
/// the hidden items as a last group when asked for.
fn page_groups<'a>(state: &State, lists: &Lists<'a>, today: Date) -> Vec<Group<'a>> {
    let types = state.soon_types();
    let mut groups = groups(Lists::typed(lists.pool(state.slice), &types), today);
    if state.show_hidden && state.slice != Slice::Library {
        let hidden = lists.typed_hidden(&types);
        if !hidden.is_empty() {
            groups.push(Group {
                key: GroupKey::None,
                rows: hidden,
                hidden: true,
            });
        }
    }
    groups
}

/// The entries of the page's library rows in order, once each, for the
/// arrow keys.
pub fn entry_order(state: &State, library: &Library, today: Date) -> Vec<String> {
    if state.slice == Slice::Discover {
        return Vec::new();
    }
    let rows = upcoming::library_upcoming(library, today, &state.picked, &state.coming);
    let types = state.soon_types();
    let mut ids: Vec<String> = Vec::new();
    for row in rows {
        if (types.is_empty() || types.contains(&row.entry.media)) && !ids.contains(&row.entry.id) {
            ids.push(row.entry.id.clone());
        }
    }
    ids
}

/// What the page draws from the lookups: the covers of its library rows
/// and the images of its Discover rows (the text view wants none), the
/// panel's, and the open preview's.
pub fn wanted(app: &App, wants: &mut Wants) {
    let state = &app.library;
    let lists = Lists::of(app);
    if state.view_mode() != View::Text {
        let framed = state.view_mode() == View::Grid && frames_albums(state);
        for group in page_groups(state, &lists, app.today) {
            for row in group.rows {
                if framed
                    && ui::cover::is_square(row.media())
                    && let Some(url) = image_url(app, &row)
                {
                    wants.backdrops.push(url.to_owned());
                }
                match row {
                    SoonRow::Library(row) => wants.covers.push(row.entry.id.clone()),
                    SoonRow::Found(found) => want_found(found, wants),
                }
            }
        }
    }
    if let Some(found) = state
        .found
        .as_deref()
        .and_then(|key| app.discover.item(key))
    {
        want_found(found, wants);
        wants.found_ratings.extend(rating_ask(app, found));
    }
    if panel::panel(app) == panel::Panel::Pinned && !state.pane_open() {
        wants
            .covers
            .extend(lists.next_up().map(|row| row.entry.id.clone()));
    }
}

/// The pictures of `slice`'s rows scrolled as `scroll` says, the ones on
/// screen first, at most `limit`: the page's own slice, or one beside it
/// (`super::kept_beside`), under the chips picked there.
pub(super) fn slice_covers(
    app: &App,
    lists: &Lists<'_>,
    slice: Slice,
    scroll: super::Scroll,
    limit: usize,
    wants: &mut Wants,
) {
    let state = &app.library;
    let shown = State {
        slice,
        slice_types: state.slice_types.clone(),
        show_hidden: state.show_hidden && slice == state.slice,
        ..State::default()
    };
    let rows: Vec<SoonRow<'_>> = page_groups(&shown, lists, app.today)
        .into_iter()
        .flat_map(|group| group.rows)
        .collect();
    for i in super::covers_on_screen(rows.len(), scroll)
        .into_iter()
        .take(limit)
    {
        match &rows[i] {
            SoonRow::Library(row) => wants.covers.push(row.entry.id.clone()),
            SoonRow::Found(found) => want_found(found, wants),
        }
    }
}

/// Whether the grid sets its albums in poster frames: with every type,
/// or a pick of types that is not Music alone, so posters can share the
/// rows.
fn frames_albums(state: &State) -> bool {
    state.soon_types() != BTreeSet::from([MediaType::Music])
}

/// The URL of a row's picture, once known.
fn image_url<'a>(app: &'a App, row: &SoonRow<'a>) -> Option<&'a str> {
    match row {
        SoonRow::Library(upcoming) => app.artwork.cover_url(upcoming.entry),
        SoonRow::Found(found) => found_cover_url(app, found),
    }
}

/// The URL of a Discover item's picture, once known: its own, or for a
/// season its show's cover.
pub fn found_cover_url<'a>(app: &'a App, found: &'a Found) -> Option<&'a str> {
    match (&found.cover_url, found.entry_id()) {
        (Some(url), _) => Some(url.as_str()),
        (None, Some(id)) => app
            .repo
            .library()
            .entry(id)
            .and_then(|entry| app.artwork.cover_url(entry)),
        (None, None) => None,
    }
}

/// A Discover item's picture: its cover URL, or for a season its show's
/// cover.
pub fn want_found(found: &Found, wants: &mut Wants) {
    match (&found.cover_url, found.entry_id()) {
        (Some(url), _) => wants.images.push(url.clone()),
        (None, Some(id)) => wants.covers.push(id.to_owned()),
        (None, None) => {}
    }
}

/// The covers of the type panel's popover.
pub fn popover_wanted(app: &App, wants: &mut Wants) {
    let state = &app.library;
    let rows =
        upcoming::library_upcoming(app.repo.library(), app.today, &state.picked, &state.coming);
    let types = &app.library.types;
    wants.covers.extend(
        rows.iter()
            .filter(|row| types.is_empty() || types.contains(&row.entry.media))
            .map(|row| row.entry.id.clone()),
    );
}

/// A Discover item's image, once fetched: by its URL, or its show's cover.
fn found_image(app: &App, found: &Found) -> Option<iced::widget::image::Handle> {
    match (&found.cover_url, found.entry_id()) {
        (Some(url), _) => app.artwork.image(url),
        (None, Some(id)) => app
            .repo
            .library()
            .entry(id)
            .and_then(|entry| app.artwork.cover(entry)),
        (None, None) => None,
    }
}

/// The placeholder tint of a Discover item: its show's for a season, else
/// one picked from its key.
pub fn found_tint(found: &Found) -> Color {
    theme::cover_color(found.entry_id().unwrap_or(&found.key))
}

/// What the page says of the check while Settings › Discover has it off.
const CHECK_OFF: &str = "The check for new releases is switched off.";

/// The footer's line: when the check ran and whom it asked.
pub fn check_line(app: &App) -> String {
    if !app.shared.settings.enabled {
        return CHECK_OFF.into();
    }
    app.discover
        .check_line(crate::clock::Timestamp::now())
        .unwrap_or_else(|| "Libri checks for new releases and dates once a day.".into())
}

/// The page's two fixed rows (the header and the chips) and its list.
pub fn view<'a>(app: &'a App) -> (Element<'a, AppMessage>, Element<'a, AppMessage>) {
    let tokens = app.tokens();
    let state = &app.library;
    let lists = Lists::of(app);
    let types = state.soon_types();
    let top = column![
        header(app, &lists, &types, &tokens),
        chips(app, &lists, &types, &tokens)
    ];
    (top.into(), list_area(app, &lists, &tokens))
}

/// The header row: the title with the slice's count, the segmented
/// control, the Following button, the view switch and the panel button.
/// No Add, search or sort.
fn header<'a>(
    app: &'a App,
    lists: &Lists<'a>,
    types: &BTreeSet<MediaType>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let state = &app.library;
    let count = lists.count(state.slice, types);
    let segments = segmented(
        Slice::ALL.map(|slice| (slice, lists.count(slice, types), slice == state.slice)),
        tokens,
    );
    let current = state.view_mode();
    let views = ui::icon_switch(
        [
            (Icon::ViewGrid, View::Grid),
            (Icon::ViewList, View::List),
            (Icon::ViewTable, View::Text),
        ]
        .map(|(which, view)| (which, view == current, msg(Message::SetView(view)))),
        tokens,
    );
    let bar = row![
        text("Coming soon")
            .size(theme::size::HEADING)
            .font(font::EXTRABOLD),
        ui::figure(count.to_string(), 13.0, tokens.sub),
        container(segments).padding(Padding::new(0.0).left(4)),
        space::horizontal(),
    ]
    .spacing(10)
    .align_y(Center);
    // Following: what Discover checks, on every slice; not with the check
    // switched off, when nothing is followed.
    let bar = if app.shared.settings.enabled {
        bar.push(following::button_for(app, tokens))
    } else {
        bar
    };
    let bar = bar.push(views).push(row(panel::toggle(app)));
    container(bar)
        .height(64)
        .padding(Padding::new(0.0).left(24).right(20))
        .align_y(Center)
        .into()
}

/// The silence that ends a wheel gesture.
const WHEEL_QUIET: Duration = Duration::from_millis(150);
/// A notch of a wheel in the pixels of a high-resolution wheel or a
/// touchpad (15 logical pixels on Plasma, at a scale of 2).
const WHEEL_NOTCH_PIXELS: f32 = 30.0;

/// The wheel events towards the next slice switch: a side-scroll, or the
/// wheel with Shift held. One gesture is one step however long it runs, or
/// a held tilt wheel and a touchpad's swipe would race through the slices.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WheelGesture {
    notches: f32,
    last: Option<Instant>,
    spent: bool,
}

impl WheelGesture {
    /// Takes in a wheel event and says which way to step, if it should.
    pub fn feed(&mut self, delta: ScrollDelta, shift: bool, now: Instant) -> Option<isize> {
        let (x, y, per_notch) = match delta {
            ScrollDelta::Lines { x, y } => (x, y, 1.0),
            ScrollDelta::Pixels { x, y } => (x, y, WHEEL_NOTCH_PIXELS),
        };
        let quiet = self
            .last
            .is_none_or(|last| now.saturating_duration_since(last) >= WHEEL_QUIET);
        self.last = Some(now);
        if quiet {
            *self = WheelGesture {
                last: self.last,
                ..WheelGesture::default()
            };
        }
        let amount = match shift {
            true if y != 0.0 => y,
            true => x,
            // Mostly vertical is plain scrolling, whatever the drift.
            false if x.abs() > y.abs() => x,
            false => {
                self.notches = 0.0;
                return None;
            }
        } / per_notch;
        if self.spent {
            return None;
        }
        if self.notches * amount < 0.0 {
            self.notches = 0.0;
        }
        self.notches += amount;
        if self.notches.abs() < 1.0 {
            return None;
        }
        self.spent = true;
        // Scrolling towards the right or down (a negative delta) goes on.
        Some(if self.notches < 0.0 { 1 } else { -1 })
    }
}

/// Library N | Discover N | All N, in the view switch's shape, the picked
/// one filled as a text segment is (`Tokens::segment_selected`).
fn segmented<'a>(items: [(Slice, usize, bool); 3], tokens: &Tokens) -> Element<'a, AppMessage> {
    let t = *tokens;
    let last = items.len() - 1;
    let buttons = items
        .into_iter()
        .enumerate()
        .map(|(index, (slice, count, on))| {
            let radius = ui::segmented::segment_radius(index, last, 7.0);
            let color = if on { t.text } else { t.sub };
            let content = row![
                text(slice.label())
                    .size(13.5)
                    .font(font::SEMIBOLD)
                    .color(color),
                ui::figure(count.to_string(), 12.0, t.sub),
            ]
            .spacing(7)
            .align_y(Center)
            .height(Fill);
            let segment = button(content)
                .height(34)
                .padding([0, 14])
                .on_press(msg(Message::SoonSlice(slice)))
                .style(move |_, status| button::Style {
                    background: (on || matches!(status, button::Status::Hovered)).then_some(
                        Background::Color(if on { t.segment_selected } else { t.hover }),
                    ),
                    text_color: color,
                    border: Border {
                        radius,
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .focusable_inside(7.0, tokens);
            let line = t.line;
            let divider = container(space())
                .width(if index < last { 1 } else { 0 })
                .height(34)
                .style(move |_| container::background(line));
            Row::new().push(segment).push(divider).into()
        });
    let group = container(Row::with_children(buttons))
        .padding(1)
        .clip(true)
        .style(move |_| {
            container::Style::default().border(Border::default().rounded(8).width(1).color(t.line))
        });
    group.into()
}

/// The chips row: one chip per type present in the slice, with its dot
/// and count, and "All types" while any is picked.
fn chips<'a>(
    app: &'a App,
    lists: &Lists<'a>,
    types: &BTreeSet<MediaType>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let pool = lists.pool(app.library.slice);
    let mut chips = Row::new().spacing(8).align_y(Center);
    for media in MediaType::ALL {
        let count = pool.iter().filter(|row| row.media() == media).count();
        if count == 0 {
            continue;
        }
        chips = chips.push(ui::filter_chip(
            media.label().to_owned(),
            Some(tokens.type_color(media)),
            Some(count),
            types.contains(&media),
            tokens,
            msg(Message::SoonType(media)),
        ));
    }
    if !types.is_empty() {
        chips = chips.push(ui::header_link(
            "All types",
            false,
            tokens,
            msg(Message::SoonAllTypes),
        ));
    }
    container(chips)
        .height(44)
        .padding(Padding::new(0.0).left(24).right(20))
        .align_y(Center)
        .into()
}

/// The list, sliding between slices when a switch is under way: the
/// slices side by side with KWin's gap between them, the list's position
/// along the row from the spring, snapped to device pixels; only the list
/// moves, and nothing fades.
/// The picked slice is the live list, always the first layer so its
/// scroll state stays; the others pass as still copies at their own
/// scroll offsets.
fn list_area<'a>(app: &'a App, lists: &Lists<'a>, tokens: &Tokens) -> Element<'a, AppMessage> {
    let state = &app.library;
    let current = list(app, lists, state.slice, false, tokens);
    sliding(
        app,
        state.slide.as_ref(),
        state.slice.index(),
        Slice::ALL.len(),
        current,
        |index| list(app, lists, Slice::ALL[index], true, tokens),
    )
}

/// `current`, the live list of the slice at `at` of `n`, where `slide` has
/// it, with the still copies of the slices passing beside it (`still`
/// builds the one at an index). Music's tabs slide through it too.
pub(super) fn sliding<'a>(
    app: &'a App,
    slide: Option<&SliceSlide>,
    at: usize,
    n: usize,
    current: Element<'a, AppMessage>,
    still: impl FnMut(usize) -> Element<'a, AppMessage>,
) -> Element<'a, AppMessage> {
    let state = &app.library;
    let width = if state.list_width > 0.0 {
        state.list_width
    } else {
        crate::screens::shell::content_width(app, 0.0)
    };
    sliding_in(width, app.scale, slide, at, n, current, still)
}

/// `sliding` for a list `width` px wide at the window's `scale`: the plan
/// page slides between This plan and All through it.
pub fn sliding_in<'a>(
    width: f32,
    scale: f32,
    slide: Option<&SliceSlide>,
    at: usize,
    n: usize,
    current: Element<'a, AppMessage>,
    mut still: impl FnMut(usize) -> Element<'a, AppMessage>,
) -> Element<'a, AppMessage> {
    let slot = width + GAP;
    let position = slide.map_or(at as f32, |moving| moving.position(Instant::now()));
    let live = nearest(at, n, position);
    // On whole device pixels: at a fraction the text is laid out anew
    // between glyph positions on every frame and the covers resampled,
    // which reads as smudging while the list moves slowly.
    let scale = scale.max(1.0);
    let snap = |x: f32| (x * scale).round() / scale;
    let mut layers =
        vec![ui::slide_by(current, Vector::new(snap((live - position) * slot), 0.0)).into()];
    if slide.is_some() {
        let first = position.floor();
        for place in [first, first + 1.0] {
            let shift = snap((place - position) * slot);
            if place == live || shift.abs() >= slot {
                continue;
            }
            let index = (place as isize).rem_euclid(n as isize) as usize;
            layers.push(ui::slide_by(still(index), Vector::new(shift, 0.0)).into());
        }
    }
    container(Stack::with_children(layers).width(Fill).height(Fill))
        .width(Fill)
        .height(Fill)
        .clip(true)
        .into()
}

/// The rows of `slice` with the rail: in their groups with the pinned
/// header, or in the grid one continuous block; or the empty state. `still` builds the copy that slides out: a
/// plain column, since the scroll area is the incoming list's.
fn list<'a>(
    app: &'a App,
    lists: &Lists<'a>,
    slice: Slice,
    still: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let state = &app.library;
    let types = state.slice_types.get(&slice).cloned().unwrap_or_default();
    let shown = State {
        slice,
        slice_types: state.slice_types.clone(),
        show_hidden: state.show_hidden && slice == state.slice,
        ..State::default()
    };
    let groups = page_groups(&shown, lists, app.today);
    if groups.is_empty() {
        return empty(app, lists, slice, &types, tokens);
    }
    let view = state.view_mode();
    let on_rail = on_rail(app, &groups);
    let room = on_rail.as_ref().map_or(rail::LEFT, rail::Sections::room);
    let hidden = lists.typed_hidden(&types);
    let more = slice != Slice::Library && !hidden.is_empty() && !shown.show_hidden;
    // The rows to build, by where the list is scrolled: the still copy
    // where it was left.
    let left_at = still.then(|| state.slice_scroll.get(&slice).copied().unwrap_or(0.0));
    let places = Places::of(app, &groups, view, room, more);
    let span = entries::Span::shown(app, places.content, left_at, places.pitch);
    let mut children: Vec<Element<'a, AppMessage>> = if view == View::Grid {
        let span = span.seen_from(places.tops[0]);
        vec![tiles(app, &groups, slice, (places.lines, span), tokens)]
    } else {
        groups
            .iter()
            .zip(&places.tops)
            .map(|(group, &top)| {
                let span = span.seen_from(top);
                column![
                    entries::bar_header(
                        &group.name(app.today),
                        tokens.accent,
                        tokens.text,
                        group.rows.len(),
                        tokens
                    ),
                    block(app, group, slice, view == View::List, span, tokens)
                ]
                .into()
            })
            .collect()
    };
    if more {
        let t = *tokens;
        children.push(
            container(
                button(
                    row![
                        text(format!("Hidden · {}", hidden.len())).size(13),
                        ui::icon(Icon::ChevronRight, 12.0, t.sub),
                    ]
                    .spacing(6)
                    .align_y(Center)
                    .height(Fill),
                )
                .height(32)
                .padding([0, 8])
                .on_press(msg(Message::ShowHidden))
                .style(move |_, _| button::Style {
                    text_color: t.sub,
                    ..button::Style::default()
                })
                .focusable(8.0, tokens),
            )
            .padding(Padding::new(0.0).top(8))
            .into(),
        );
    }
    if let Some(scroll) = left_at {
        // At the offset it was left at, laid out as the scroll area lays
        // out the live list, so it starts to slide from where it was.
        let column = container(Column::with_children(children))
            .padding(Padding::new(rail::LEFT).top(4).right(room))
            .width(Fill);
        return ui::scrolled(column, scroll).into();
    }
    let mut pinned = None;
    if view != View::Grid
        && let Some(index) = entries::current_group(state)
        && state.scroll.offset > state.group_tops[index] + 0.5
        && let Some(group) = groups.get(index)
    {
        pinned = Some(entries::pinned_bar(
            entries::bar_header(
                &group.name(app.today),
                tokens.accent,
                tokens.text,
                group.rows.len(),
                tokens,
            ),
            tokens,
        ));
    }
    let on_rail = on_rail.map(|on_rail| {
        let on_rail = if view == View::Grid {
            let counts: Vec<usize> = groups.iter().map(|g| g.rows.len()).collect();
            on_rail.in_grid(state, &counts, grid_rows(state.list_width, room))
        } else {
            on_rail.in_list(state)
        };
        on_rail.view(state, tokens)
    });
    entries::scrolling(children, pinned, on_rail, room)
}

/// The section rail of `groups`, which two groups or more have.
fn on_rail(app: &App, groups: &[Group<'_>]) -> Option<rail::Sections> {
    let names: Vec<String> = groups.iter().map(|g| g.rail(app.today)).collect();
    (groups.len() >= 2).then(|| rail::Sections::new(names, false).wide())
}

/// A month's header (`entries::bar_header`): 18 px over its 24 px line
/// and 12 under.
const HEADER: f32 = 54.0;
/// A text row with the rule under it.
const TEXT_ROW: f32 = 43.0;
/// A cover row's cover, and what the row has over and under it.
const ROW_COVER: f32 = ui::cover::LIST_WIDTH;
const ROW_PAD: f32 = 8.0;
/// Over a group's first cover row.
const COVER_ROWS_TOP: f32 = 4.0;
/// Under a group's last row.
const ROWS_BOTTOM: f32 = 16.0;
/// The grid's padding over and under its tiles.
const TILES_TOP: f32 = 8.0;
const TILES_BOTTOM: f32 = 24.0;
/// "Hidden · N ›" with the room over it.
const MORE: f32 = 40.0;

/// How tall a row is in the text view, or with `covers` the cover view,
/// where an album's row is as tall as its square cover makes it.
fn row_height(row: &SoonRow<'_>, covers: bool) -> f32 {
    if covers {
        ui::cover::height_for(ROW_COVER, ui::cover::is_square(row.media())) + 2.0 * ROW_PAD
    } else {
        TEXT_ROW
    }
}

/// The top of each of a group's `rows` from the top of its block, and
/// how tall the block is.
fn row_tops(rows: &[SoonRow<'_>], covers: bool) -> (Vec<f32>, f32) {
    let mut y = if covers { COVER_ROWS_TOP } else { 0.0 };
    let tops = rows
        .iter()
        .map(|row| {
            let top = y;
            y += row_height(row, covers);
            top
        })
        .collect();
    (tops, y + ROWS_BOTTOM)
}

/// Where the page's rows are without laying them out, so that only the
/// ones near the view are built (`entries::Span`) and an entry's row is
/// found whether it is built or not (`row_span`).
struct Places {
    /// Where each group's rows start, from the top of the scroll area's
    /// content; in the grid, where its one block of tiles does.
    tops: Vec<f32>,
    /// How tall the scroll area's content is.
    content: f32,
    /// From one row to the next (the taller rows, where they differ).
    pitch: f32,
    /// The grid's rows.
    lines: rail::GridRows,
}

impl Places {
    /// Of `groups` in `view`, the list leaving `room` at its right, with
    /// "Hidden · N ›" under them (`more`) or not.
    fn of(app: &App, groups: &[Group<'_>], view: View, room: f32, more: bool) -> Places {
        let lines = grid_rows(entries::list_width(app), room);
        let mut top = entries::TOP;
        let mut tops = Vec::new();
        if view == View::Grid {
            let tiles = groups.iter().map(|group| group.rows.len()).sum();
            tops.push(top + TILES_TOP);
            top += TILES_TOP + lines.height(tiles) + TILES_BOTTOM;
        } else {
            for group in groups {
                top += HEADER;
                tops.push(top);
                top += row_tops(&group.rows, view == View::List).1;
            }
        }
        if more {
            top += MORE;
        }
        Places {
            tops,
            content: top + rail::LEFT,
            pitch: match view {
                View::Grid => lines.pitch,
                View::List => ROW_COVER * 1.5 + 2.0 * ROW_PAD,
                View::Text => TEXT_ROW,
            },
            lines,
        }
    }
}

/// Where the row or tile of entry `id` is on the page, built or not
/// (`entries::row_span`): its first, for a title with several.
pub(super) fn row_span(app: &App, id: &str) -> Option<((f32, f32), (f32, f32))> {
    let state = &app.library;
    let lists = Lists::of(app);
    let groups = page_groups(state, &lists, app.today);
    let view = state.view_mode();
    let room = on_rail(app, &groups)
        .as_ref()
        .map_or(rail::LEFT, rail::Sections::room);
    let hidden = lists.typed_hidden(&state.soon_types());
    let more = state.slice != Slice::Library && !hidden.is_empty() && !state.show_hidden;
    let places = Places::of(app, &groups, view, room, more);
    let is = |row: &SoonRow<'_>| matches!(row, SoonRow::Library(row) if row.entry.id == id);
    let found = if view == View::Grid {
        let index = groups.iter().flat_map(|group| &group.rows).position(is)?;
        let top = places.tops[0] + places.lines.top(index);
        (top, top + places.lines.cell)
    } else {
        let covers = view == View::List;
        groups.iter().zip(&places.tops).find_map(|(group, &top)| {
            let index = group.rows.iter().position(is)?;
            let from = top + row_tops(&group.rows, covers).0[index];
            Some((from, from + row_height(&group.rows[index], covers)))
        })?
    };
    Some((found, entries::scrolled(app, places.content, None)))
}

/// Which of `rows` has the keyboard focus, if one has: it is built
/// wherever the list is scrolled, with the one before it and the one
/// after, so it keeps the focus out of view and the next Tab goes on
/// from it.
fn held_among<'r, 'a: 'r>(
    state: &State,
    mut rows: impl Iterator<Item = &'r SoonRow<'a>>,
) -> Option<usize> {
    let key = state.focused_row.as_deref()?;
    rows.position(|row| row.key() == key)
}

/// A group's rows in the text view, or with `covers` the cover view: the
/// ones that touch `span` (from the top of the block), where they would
/// be among all of them (`ui::Rows`).
fn block<'a>(
    app: &'a App,
    group: &Group<'a>,
    slice: Slice,
    covers: bool,
    span: entries::Span,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let (tops, height) = row_tops(&group.rows, covers);
    let held = held_among(&app.library, group.rows.iter());
    let rows = group
        .rows
        .iter()
        .zip(tops)
        .enumerate()
        .filter(|(index, (row, top))| {
            let near = top + row_height(row, covers) >= span.from && *top <= span.to;
            near || held.is_some_and(|held| index.abs_diff(held) <= 1)
        })
        .map(|(_, (row, top))| {
            let look = Look::of(app, row, slice, group.hidden, tokens);
            let id = row_key(&row.key());
            let element = if covers {
                cover_row(app, row, look, tokens)
            } else {
                text_row(row, look, tokens)
            };
            let found = entries::watched(
                app,
                row.key(),
                menu::area(row.menu_target(app.today), element),
            );
            let key = entries::row_key(&id);
            (key, top, container(found).id(id).into())
        });
    ui::Rows::uneven(height, rows).into()
}

/// Every group's rows as one continuous grid, in date order: the tiles
/// of the rows of `lines` that touch `span` (from the grid's top).
fn tiles<'a>(
    app: &'a App,
    groups: &[Group<'a>],
    slice: Slice,
    (lines, span): (rail::GridRows, entries::Span),
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let rows: Vec<(&SoonRow<'a>, bool)> = groups
        .iter()
        .flat_map(|group| group.rows.iter().map(move |row| (row, group.hidden)))
        .collect();
    let held = held_among(&app.library, rows.iter().map(|(row, _)| *row));
    let shape = entries::Shape::Cells(entries::Cell {
        max_width: TILE_WIDTH,
        spacing: TILE_SPACING,
        ratio: TILE_WIDTH / TILE_HEIGHT,
    });
    let grid = entries::windowed(&rows, (shape, lines), span, held, |rows, built| {
        let cards = rows.iter().map(|&(row, hidden)| {
            let look = Look::of(app, row, slice, hidden, tokens);
            let id = row_key(&row.key());
            let card = tile(app, row, look, tokens);
            let found =
                entries::watched(app, row.key(), menu::area(row.menu_target(app.today), card));
            (entries::row_key(&id), container(found).id(id).into())
        });
        entries::in_rows(cards.collect(), built, shape)
    });
    container(grid)
        .padding(Padding::new(0.0).top(TILES_TOP).bottom(TILES_BOTTOM))
        .into()
}

/// The rows of the grid in a list `list_width` wide with `room` kept for
/// the rail at its right.
fn grid_rows(list_width: f32, room: f32) -> rail::GridRows {
    rail::GridRows::new(
        list_width - rail::LEFT - room,
        TILE_WIDTH,
        TILE_SPACING,
        TILE_WIDTH / TILE_HEIGHT,
    )
}

/// A grid tile's width at most (the mockup's tiles are at least 140 px
/// and grow; iced's grid shrinks from a largest), and its height: a 2:3
/// cover and the caption under it.
const TILE_WIDTH: f32 = 160.0;
const TILE_HEIGHT: f32 = TILE_WIDTH * 1.5 + 8.0 + CAPTION_HEIGHT;
/// The row under a tile: the mark and the date.
const CAPTION_HEIGHT: f32 = 24.0;
/// Between the mark and the date at the least, and the mark's own padding
/// under a tile: tight enough for "+ Add" beside "May 20, 2027".
const CAPTION_SPACING: f32 = 4.0;
const TILE_MARK_PAD: f32 = 8.0;
/// The date column of the text and cover rows, for "May 20, 2027".
const DATE_WIDTH: f32 = 80.0;
const TILE_SPACING: f32 = 16.0;

/// A row's date and its color: green once it is out ("Out Dec 4"), so it
/// stands out from those to come.
pub fn date_of(released: Option<Released>, today: Date, tokens: &Tokens) -> (String, Color) {
    let color = if upcoming::is_out(released, today) {
        tokens.success
    } else {
        tokens.sub
    };
    (upcoming::date_label(released, today), color)
}

/// What marks a row at its right: a library row's Want in All, a
/// Discover row's + Add, a hidden row's Restore, or nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    None,
    Want,
    Add,
    Restore,
}

/// What a row shows, worked out once for the three views.
struct Look {
    color: Color,
    selected: bool,
    dimmed: bool,
    mark: Mark,
    date: String,
    /// The date's color: a title that is out stands out from those to come.
    date_color: Color,
    on_press: AppMessage,
    /// The key the mark acts on, for a Discover row.
    key: String,
}

impl Look {
    fn of(app: &App, row: &SoonRow<'_>, slice: Slice, hidden: bool, tokens: &Tokens) -> Look {
        let state = &app.library;
        let (selected, mark, on_press) = match row {
            SoonRow::Library(upcoming) => (
                state.selected.as_deref() == Some(upcoming.entry.id.as_str())
                    || state.menu_on_entry(&upcoming.entry.id)
                    || state.menu_on_coming(&upcoming.key()),
                if hidden {
                    Mark::Restore
                } else if slice == Slice::All {
                    Mark::Want
                } else {
                    Mark::None
                },
                msg(Message::Select(upcoming.entry.id.clone())),
            ),
            SoonRow::Found(found) => (
                state.found.as_deref() == Some(found.key.as_str())
                    || state.menu_on_found(&found.key),
                if hidden { Mark::Restore } else { Mark::Add },
                msg(Message::SelectFound(found.key.clone())),
            ),
        };
        let (date, date_color) = date_of(row.released(), app.today, tokens);
        Look {
            color: tokens.type_color(row.media()),
            selected,
            dimmed: hidden || (state.pane_open() && !selected),
            mark,
            date,
            date_color,
            on_press,
            key: row.key(),
        }
    }
}

/// The mark as a control: the Want pill, the + Add button or the Restore
/// link, at `height` px; `plain` draws Want and Restore as words alone
/// (the text view). At 24 px (a grid tile's caption) the words are a
/// little smaller. The mockup's + Add is dashed; iced 0.14 draws only
/// solid borders.
fn mark<'a>(look: &Look, height: f32, plain: bool, tokens: &Tokens) -> Element<'a, AppMessage> {
    let t = *tokens;
    let small = plain || height <= 24.0;
    let (size, pad) = match (plain, small) {
        (true, _) => (12.5, 10.0),
        (false, true) => (12.5, TILE_MARK_PAD),
        (false, false) => (13.0, 12.0),
    };
    match look.mark {
        Mark::None => space().width(0).into(),
        Mark::Want if plain => text("Want").size(12.5).color(t.sub).into(),
        Mark::Want => container(
            text("Want")
                .size(if small { 12.0 } else { 12.5 })
                .font(font::SEMIBOLD)
                .color(t.sub),
        )
        .height(height - 2.0)
        .padding([0, if small { 9 } else { 10 }])
        .align_y(Center)
        .style(move |_| {
            container::Style::default().border(
                Border::default()
                    .rounded(height / 2.0)
                    .width(1)
                    .color(t.line),
            )
        })
        .into(),
        Mark::Add => button(
            text("+ Add")
                .size(size)
                .font(font::SEMIBOLD)
                .wrapping(text::Wrapping::None)
                .height(Fill)
                .align_y(Center),
        )
        .height(if plain { 24.0 } else { height })
        .padding([0.0, pad])
        .on_press(msg(Message::AddFound(look.key.clone())))
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered)
                .then_some(Background::Color(t.hover)),
            text_color: t.text,
            border: Border::default()
                .rounded(height / 2.0)
                .width(1)
                .color(t.line),
            ..button::Style::default()
        })
        .focusable(height / 2.0, tokens),
        Mark::Restore => button(
            text("Restore")
                .size(size)
                .font(font::SEMIBOLD)
                .wrapping(text::Wrapping::None)
                .height(Fill)
                .align_y(Center),
        )
        .height(if plain { 24.0 } else { height })
        .padding([0.0, if plain { 0.0 } else { pad }])
        .on_press(msg(Message::RestoreFound(look.key.clone())))
        .style(move |_, _| button::Style {
            text_color: t.ink,
            border: if plain {
                Border::default()
            } else {
                Border::default()
                    .rounded(height / 2.0)
                    .width(1)
                    .color(t.line)
            },
            ..button::Style::default()
        })
        .focusable(height / 2.0, tokens),
    }
}

/// A title with its sub after it in the secondary color: "Severance ·
/// Season 3".
fn titled<'a>(
    row: &SoonRow<'_>,
    size: f32,
    weight: iced::Font,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let mut line = row![text(row.title().to_owned()).size(size).font(weight)]
        .spacing(0)
        .align_y(iced::alignment::Vertical::Bottom);
    if let Some(sub) = row.sub() {
        line = line.push(
            text(format!(" · {sub}"))
                .size(size)
                .font(font::MEDIUM)
                .color(tokens.sub),
        );
    }
    container(line).clip(true).into()
}

/// The veil that dims a row of the hidden group, or the grid's other
/// tiles while one is selected.
fn dim<'a>(
    content: Element<'a, AppMessage>,
    dimmed: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    if !dimmed {
        return content;
    }
    let veil = tokens.content.scale_alpha(0.45);
    stack![
        content,
        container(space())
            .width(Fill)
            .height(Fill)
            .style(move |_| container::background(veil))
    ]
    .into()
}

/// A text row, 42 px: the type dot, the title, the line, the mark and
/// the date, with a rule under it.
fn text_row<'a>(row: &SoonRow<'a>, look: Look, tokens: &Tokens) -> Element<'a, AppMessage> {
    let content = row![
        row![
            ui::dot(look.color, 8.0, 3.0),
            titled(row, 14.0, font::REGULAR, tokens)
        ]
        .spacing(12)
        .align_y(Center)
        .width(FillPortion(16)),
        container(
            text(row.line())
                .size(13)
                .color(tokens.sub)
                .wrapping(text::Wrapping::None)
        )
        .width(FillPortion(14))
        .clip(true),
        container(mark(&look, 24.0, true, tokens))
            .width(70)
            .align_right(70),
        container(
            ui::figure(look.date.clone(), 12.5, look.date_color).wrapping(text::Wrapping::None)
        )
        .width(DATE_WIDTH)
        .align_right(DATE_WIDTH),
    ]
    .spacing(12)
    .align_y(Center)
    .height(Fill);
    let row_button = button(content)
        .width(Fill)
        .height(42)
        .padding([0, 12])
        .on_press(look.on_press.clone())
        .style(ui::row_style(tokens, look.selected, 0.0))
        .focusable(0.0, tokens);
    let dimmed = look.mark == Mark::Restore;
    column![
        dim(row_button, dimmed, tokens),
        ui::rule(tokens.line.scale_alpha(0.5))
    ]
    .into()
}

/// A cover row: a 56 × 84 cover (56 × 56 for an album), 16 px after it
/// the title and the line with the type dot, then the mark and the date.
fn cover_row<'a>(
    app: &'a App,
    row: &SoonRow<'a>,
    look: Look,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let (image, tint) = match row {
        SoonRow::Library(upcoming) => (
            app.artwork.cover(upcoming.entry),
            theme::cover_color(&upcoming.entry.id),
        ),
        SoonRow::Found(found) => (found_image(app, found), found_tint(found)),
    };
    let words = column![
        titled(row, 15.0, font::SEMIBOLD, tokens),
        row![
            ui::dot(look.color, 8.0, 3.0),
            text(row.line())
                .size(13)
                .color(tokens.sub)
                .wrapping(text::Wrapping::None)
        ]
        .spacing(7)
        .align_y(Center),
    ]
    .spacing(3)
    .width(Fill)
    .clip(true);
    let content = row![
        // 16 px to the words, where the row's other gaps are 14.
        container(ui::cover::thumb(image, tint, ROW_COVER, row.media(), 5.0))
            .padding(iced::Padding::new(0.0).right(2)),
        words,
        mark(&look, 28.0, false, tokens),
        container(
            ui::figure(look.date.clone(), 12.5, look.date_color).wrapping(text::Wrapping::None)
        )
        .width(DATE_WIDTH)
        .align_right(DATE_WIDTH),
    ]
    .spacing(14)
    .align_y(Center);
    let row_button = button(content)
        .width(Fill)
        .padding([8, 12])
        .on_press(look.on_press.clone())
        .style(ui::row_style(tokens, look.selected, 10.0))
        .focusable(10.0, tokens);
    dim(row_button, look.mark == Mark::Restore, tokens)
}

/// A grid tile: the 2:3 cover, with the title painted on a placeholder,
/// then one row: the mark at the left, the date at the right. The full
/// title and the date are its tooltip.
fn tile<'a>(
    app: &'a App,
    row: &SoonRow<'a>,
    look: Look,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let (image, tint) = match row {
        SoonRow::Library(upcoming) => (
            app.artwork.cover(upcoming.entry),
            theme::cover_color(&upcoming.entry.id),
        ),
        SoonRow::Found(found) => (found_image(app, found), found_tint(found)),
    };
    let white = Color::WHITE;
    let mut on_cover = column![space::vertical()].spacing(4);
    if image.is_none() {
        on_cover = on_cover.push(
            text(row.title().to_owned())
                .size(17)
                .font(font::EXTRABOLD)
                .color(white),
        );
        if let Some(sub) = row.sub() {
            on_cover = on_cover.push(text(sub).size(12.5).font(font::MEDIUM).color(white));
        }
    }
    let square = ui::cover::is_square(row.media());
    // Among posters an album without its image is a plain 2:3
    // placeholder, as a poster's: a flat color has no shape to keep.
    let shaped = square && !(frames_albums(&app.library) && image.is_none());
    let framed = shaped && frames_albums(&app.library);
    // Until the blurred copy is made the image itself stands in, faded
    // as a cover that is not light.
    let made = framed
        .then(|| image_url(app, row).and_then(|url| app.artwork.backdrop(url)))
        .flatten();
    let fade = ui::cover::Fade::of(
        made.as_ref().is_some_and(|made| made.is_light()),
        tokens.light,
    );
    let backdrop = if framed {
        made.map(|made| made.image).or_else(|| image.clone())
    } else {
        None
    };
    // A selected tile shows its accent ring instead of Light's shadow,
    // and on a poster frame the frame casts it, not the square.
    let lift = !look.selected;
    let face = if lift && backdrop.is_none() {
        ui::cover(image, tint, Fill, Fill, 8.0, None)
    } else {
        ui::flat_cover(image, tint, Fill, Fill, 8.0, None)
    };
    let ring = look.selected.then_some(tokens.accent);
    let layers = stack![
        face,
        container(on_cover).width(Fill).height(Fill).padding(14)
    ];
    // Among posters an album's square sits in a poster frame filling the
    // 2:3 slot; in a grid of albums only it sits at the bottom of the
    // slot, so the row under every tile stays on one line.
    let ringed = move |content: Element<'a, AppMessage>| {
        container(content).style(move |_| {
            container::Style::default().border(
                Border::default()
                    .rounded(8)
                    .width(if ring.is_some() { 3.0 } else { 0.0 })
                    .color(ring.unwrap_or(Color::TRANSPARENT)),
            )
        })
    };
    let cover = match backdrop {
        Some(backdrop) => ringed(ui::cover::poster_frame(layers, backdrop, fade, 8.0, lift)).into(),
        None => ui::cover::in_poster_slot(ringed(layers.into()), shaped),
    };
    // "Date not set" and + Add do not fit side by side under a tile of
    // 140 px, so an undated tile says "TBD", the rail's word (owner,
    // 2026-11-08); the tooltip keeps "Date not set".
    let tile_date = if row.released().is_some() {
        look.date.clone()
    } else {
        "TBD".to_owned()
    };
    let caption = row![
        mark(&look, CAPTION_HEIGHT, false, tokens),
        space::horizontal(),
        ui::figure(tile_date, 12.5, look.date_color).wrapping(text::Wrapping::None),
    ]
    .spacing(CAPTION_SPACING)
    .align_y(Center)
    .height(CAPTION_HEIGHT);
    let card = column![cover, caption].spacing(8);
    let text_color = tokens.text;
    let tip = format!("{} · {}", title_line(row), look.date);
    let tile = button(dim(card.into(), look.dimmed, tokens))
        .padding(0)
        .on_press(look.on_press.clone())
        .style(move |_, _| button::Style {
            text_color,
            ..button::Style::default()
        })
        .focusable(8.0, tokens);
    ui::tooltip(tile, tip, tokens)
}

/// A row's title with its sub: "Severance · Season 3".
fn title_line(row: &SoonRow<'_>) -> String {
    match row {
        SoonRow::Library(upcoming) => upcoming.full_title(),
        SoonRow::Found(found) => found.full_title(),
    }
}

/// The widget id of the filled part of `media`'s bar under By type.
fn bar_id(media: MediaType) -> iced::widget::Id {
    iced::widget::Id::from(format!("by-type/{}", media.key()))
}

/// Nothing to list: nothing at all on the way, or nothing in this slice
/// or for these types.
fn empty<'a>(
    app: &'a App,
    lists: &Lists<'a>,
    slice: Slice,
    types: &BTreeSet<MediaType>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let nothing_at_all = lists.library.is_empty() && lists.discover.is_empty();
    let on = app.shared.settings.enabled;
    let (title, body) = if !on && slice == Slice::Discover {
        (
            "Discover is switched off".to_owned(),
            "Nothing is followed and nothing is fetched. Turn on Check for new releases in Settings › Discover to see new seasons, next parts and new work by creators in your library here.".to_owned(),
        )
    } else if nothing_at_all && !on {
        (
            "Nothing coming up yet".to_owned(),
            "Add titles you’re waiting for as Want with a release date and they show up here."
                .to_owned(),
        )
    } else if nothing_at_all {
        (
            "Nothing coming up yet".to_owned(),
            "Add titles you’re waiting for as Want with a release date and they show up here. Libri also checks once a day for next seasons, next parts and new work by creators in your library, and lists what it finds under Discover.".to_owned(),
        )
    } else {
        let title = if !types.is_empty() {
            let names: Vec<String> = types.iter().map(|m| m.label().to_lowercase()).collect();
            format!("Nothing coming up for {}", names.join(", "))
        } else if slice == Slice::Discover {
            "Nothing new found".to_owned()
        } else {
            "Nothing in your library yet".to_owned()
        };
        let body = if slice == Slice::Discover {
            "Libri checks once a day. Hidden titles are under Hidden at the bottom."
        } else {
            "Titles you want that are on their way, or just out, show here."
        };
        (title, body.to_owned())
    };
    ui::empty_state(Icon::Clock, title, body, None, tokens)
}

// The panel on the page.

/// How many rows Next up and New in Discover show at most.
const NEXT_UP: usize = 3;
const NEW_ROWS: usize = 3;
/// An item found within this many days counts as new.
const NEW_DAYS: i64 = 7;
/// The glance's measures: a section's header, a cover row, a text row, a
/// By type row, the gaps.
const HEADER_H: f32 = 22.0;
const COVER_ROW_H: f32 = 50.0;
const TEXT_ROW_H: f32 = 34.0;
const TYPE_ROW_H: f32 = 26.0;
const SECTION_GAP: f32 = 24.0;
const LINE_H: f32 = 40.0;
const PANE_PAD: f32 = entry::details::PAD + 18.0;

/// Pinned with nothing selected: Next up, New in Discover, By type and
/// Hidden, the empty ones left out, dropped from the bottom when they do
/// not fit `height`, and the check line.
pub fn glance<'a>(app: &'a App, height: f32) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let t = tokens;
    let state = &app.library;
    let lists = Lists::of(app);
    let today = app.today;

    let next: Vec<&Upcoming<'a>> = lists.next_up().collect();
    let since = today.add_days(-NEW_DAYS);
    let mut fresh: Vec<&Found> = lists
        .discover
        .iter()
        .copied()
        .filter(|found| found.found >= since)
        .collect();
    fresh.sort_by_key(|found| std::cmp::Reverse(found.found));
    let pool = lists.pool(state.slice);
    let per_type: Vec<(MediaType, usize)> = MediaType::ALL
        .into_iter()
        .map(|media| {
            (
                media,
                pool.iter().filter(|row| row.media() == media).count(),
            )
        })
        .filter(|(_, n)| *n > 0)
        .collect();
    let most = per_type.iter().map(|(_, n)| *n).max().unwrap_or(1) as f32;
    let hidden = &lists.hidden;

    // The sections with their heights, dropped from the bottom while too
    // tall for the panel.
    let mut sections: Vec<(usize, f32)> = Vec::new();
    if !next.is_empty() {
        sections.push((0, HEADER_H + 4.0 + next.len() as f32 * COVER_ROW_H));
    }
    if !fresh.is_empty() {
        let rows = fresh.len().min(NEW_ROWS) as f32;
        sections.push((1, HEADER_H + 8.0 + 18.0 + 8.0 + rows * TEXT_ROW_H));
    }
    if !per_type.is_empty() {
        sections.push((2, HEADER_H + 8.0 + per_type.len() as f32 * TYPE_ROW_H));
    }
    if !hidden.is_empty() {
        sections.push((3, HEADER_H + 6.0 + hidden.len() as f32 * TEXT_ROW_H));
    }
    let avail = height - PANE_PAD - LINE_H - SECTION_GAP;
    let total = |parts: &[(usize, f32)]| {
        parts.iter().map(|(_, h)| h).sum::<f32>()
            + parts.len().saturating_sub(1) as f32 * SECTION_GAP
    };
    while !sections.is_empty() && total(&sections) > avail {
        sections.pop();
    }
    let shown = |which: usize| sections.iter().any(|(i, _)| *i == which);

    let mut items = Column::new().spacing(SECTION_GAP);
    if shown(0) {
        let rows = Column::with_children(next.iter().map(|row| {
            small_cover_row(
                row.entry,
                app.artwork.cover(row.entry),
                row.full_title(),
                row.line(),
                date_of(row.released, today, &tokens),
                msg(Message::Select(row.entry.id.clone())),
                &tokens,
            )
        }));
        items = items.push(
            column![
                container(ui::section_header("Next up", &tokens)).height(HEADER_H),
                rows
            ]
            .spacing(4),
        );
    }
    if shown(1) {
        let oldest = fresh.iter().map(|f| f.found).min().unwrap_or(today);
        let line = format!(
            "{} {} found since {}",
            fresh.len(),
            if fresh.len() == 1 { "title" } else { "titles" },
            since_label(oldest, today)
        );
        let rows = Column::with_children(fresh.iter().take(NEW_ROWS).map(|found| {
            dot_row(
                tokens.type_color(found.media),
                found.full_title(),
                date_of(found.date(), today, &tokens),
                Some(msg(Message::OpenFound(found.key.clone()))),
                None,
                &tokens,
            )
        }));
        items = items.push(
            column![
                row![
                    ui::section_header("New in Discover", &tokens),
                    space::horizontal(),
                    ui::header_link(
                        "Open",
                        true,
                        &tokens,
                        msg(Message::SoonSlice(Slice::Discover))
                    )
                ]
                .align_y(Center)
                .height(HEADER_H),
                text(line).size(13).color(t.sub),
                rows
            ]
            .spacing(8),
        );
    }
    if shown(2) {
        let rows = Column::with_children(per_type.iter().map(|&(media, n)| {
            let color = tokens.type_color(media);
            let (track, fill) = (t.line, color);
            let bar = row![container(space()).width(Fill).height(6).style(move |_| {
                container::background(fill).border(Border::default().rounded(3))
            }),];
            let filled = ((n as f32 / most * 1000.0) as u16).clamp(1, 1000);
            // The longest bar has no rest: a portion of 0 is laid out
            // before the others and takes the whole width from them.
            let rest = (filled < 1000).then(|| space().width(FillPortion(1000 - filled)));
            let bar = container(
                row![
                    container(bar).id(bar_id(media)).width(FillPortion(filled)),
                    rest
                ]
                .width(Fill),
            )
            .width(Fill)
            .height(6)
            .style(move |_| container::background(track).border(Border::default().rounded(3)));
            button(
                row![
                    container(
                        row![ui::dot(color, 8.0, 3.0), text(media.label()).size(13.5)]
                            .spacing(8)
                            .align_y(Center)
                    )
                    .width(90),
                    bar,
                    container(ui::figure(n.to_string(), 12.0, t.sub))
                        .width(36)
                        .align_right(36),
                ]
                .spacing(10)
                .align_y(Center)
                .height(Fill),
            )
            .width(Fill)
            .height(TYPE_ROW_H)
            .padding(0)
            .on_press(msg(Message::SoonType(media)))
            .style(ui::row_style(&tokens, false, 6.0))
            .focusable(6.0, &tokens)
        }));
        items = items.push(
            column![
                container(ui::section_header("By type", &tokens)).height(HEADER_H),
                rows
            ]
            .spacing(8),
        );
    }
    if shown(3) {
        let rows = Column::with_children(hidden.iter().map(|row| {
            dot_row(
                tokens.type_color(row.media()),
                row.full_title(),
                (String::new(), t.sub),
                None,
                Some(("Restore", msg(Message::RestoreFound(row.key())))),
                &tokens,
            )
        }));
        items = items.push(
            column![
                row![
                    ui::section_header("Hidden", &tokens),
                    space::horizontal(),
                    ui::figure(hidden.len().to_string(), 12.0, t.sub)
                ]
                .align_y(Center)
                .height(HEADER_H),
                rows
            ]
            .spacing(6),
        );
    }
    let last = match app.discover.record().checked {
        _ if !app.shared.settings.enabled => CHECK_OFF.into(),
        Some(checked) => format!(
            "Libri checks for new releases and dates once a day. Last check: {}.",
            checked.day_and_time(crate::clock::Timestamp::now())
        ),
        None => "Libri checks for new releases and dates once a day. Not checked yet.".into(),
    };
    items = items.push(text(last).size(12.5).line_height(1.5).color(t.sub));
    items.into()
}

/// "Tuesday" within the week, else "Nov 1".
fn since_label(day: Date, today: Date) -> String {
    const DAYS: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    let ago = day.days_until(today);
    if ago == 0 {
        "today".into()
    } else if ago == 1 {
        "yesterday".into()
    } else if (2..7).contains(&ago) {
        DAYS[day.weekday()].into()
    } else {
        format!("{} {}", &day.month_name()[..3], day.day)
    }
}

/// A 50 px row with a 26 × 39 cover (26 × 26 for an album), a title, a line under it and the
/// date, with a rule under it: Next up and the type popover's rows.
fn small_cover_row<'a>(
    entry: &Entry,
    image: Option<iced::widget::image::Handle>,
    title: String,
    line: String,
    (date, date_color): (String, Color),
    on_press: AppMessage,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let content = row![
        ui::cover::thumb(image, theme::cover_color(&entry.id), 26.0, entry.media, 4.0),
        column![
            text(title)
                .size(14)
                .font(font::SEMIBOLD)
                .wrapping(text::Wrapping::None),
            text(line)
                .size(12)
                .color(tokens.sub)
                .wrapping(text::Wrapping::None)
        ]
        .spacing(1)
        .width(Fill)
        .clip(true),
        ui::figure(date, 12.0, date_color),
    ]
    .spacing(12)
    .align_y(Center);
    let line_color = tokens.line;
    column![
        button(content.height(Fill))
            .width(Fill)
            .height(COVER_ROW_H - 1.0)
            .padding([0, 4])
            .on_press(on_press)
            .style(ui::row_style(tokens, false, 0.0))
            .focusable(0.0, tokens),
        container(space())
            .width(Fill)
            .height(1)
            .style(move |_| container::background(line_color))
    ]
    .into()
}

/// A 34 px row with a type dot, a title and a date or a link at the
/// right, with a rule under it: New in Discover and Hidden.
fn dot_row<'a>(
    color: Color,
    title: String,
    (date, date_color): (String, Color),
    on_press: Option<AppMessage>,
    link: Option<(&'a str, AppMessage)>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let t = *tokens;
    let dimmed = link.is_some();
    let mut content = row![
        ui::dot(color, 8.0, 3.0),
        container(
            text(title)
                .size(14)
                .color(if dimmed { t.sub } else { t.text })
                .wrapping(text::Wrapping::None)
        )
        .width(Fill)
        .clip(true),
    ]
    .spacing(10)
    .align_y(Center);
    if let Some((label, message)) = link {
        content = content.push(
            button(text(label).size(13).font(font::SEMIBOLD))
                .padding(0)
                .on_press(message)
                .style(move |_, _| button::Style {
                    text_color: t.ink,
                    ..button::Style::default()
                })
                .focusable(4.0, tokens),
        );
    } else {
        content = content.push(ui::figure(date, 12.0, date_color));
    }
    let body: Element<'a, AppMessage> = match on_press {
        Some(message) => button(content.height(Fill))
            .width(Fill)
            .height(TEXT_ROW_H - 1.0)
            .padding([0, 2])
            .on_press(message)
            .style(ui::row_style(tokens, false, 0.0))
            .focusable(0.0, tokens),
        None => container(content)
            .width(Fill)
            .height(TEXT_ROW_H - 1.0)
            .padding([0, 2])
            .align_y(Center)
            .into(),
    };
    let line = t.line;
    column![
        body,
        container(space())
            .width(Fill)
            .height(1)
            .style(move |_| container::background(line))
    ]
    .into()
}

/// What the open preview asks the rating sources about: a title that is
/// out, and no music, which has no public rating.
pub fn rating_ask(app: &App, found: &Found) -> Option<Ask> {
    if !upcoming::is_out(found.date(), app.today) {
        return None;
    }
    match found.entry_id() {
        // A season has its show's, as in the show's details.
        Some(id) => app.repo.library().entry(id).and_then(Ask::of),
        None => Ask::of_found(found),
    }
}

/// A Discover item in the panel: the cover, the kicker, the title, the
/// creator, the date, why it is here, About and the source, with Add to
/// library and Not interested at the bottom.
pub fn preview<'a>(app: &'a App, found: &'a Found) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let t = tokens;
    let color = tokens.type_text(found.media);
    let out = found.date().is_some_and(|r| r.is_released_on(app.today));
    let state = if out { "Out now" } else { "Upcoming" };
    let kicker = format!("{state} · {}", crate::browse::kind_label_of(found.media)).to_uppercase();
    let mut heading = column![
        text(found.title.clone())
            .size(22)
            .font(font::EXTRABOLD)
            .line_height(1.1)
    ]
    .spacing(2);
    if let Some(sub) = &found.sub {
        heading = heading.push(text(sub.clone()).size(15).font(font::SEMIBOLD).color(t.sub));
    }
    let mut facts = column![ui::kicker(kicker, 11.0, color), heading].spacing(6);
    if let Some(creator) = &found.creator {
        facts = facts.push(text(creator.clone()).size(14).color(t.sub));
    }
    let (date, date_color) = date_of(found.date(), app.today, &tokens);
    facts = facts.push(ui::figure(date, 12.5, date_color));
    // The public's score of a title that is out, as in the details.
    if let Some(rating) = rating_ask(app, found).and_then(|ask| app.public_ratings.of_ask(&ask)) {
        facts = facts.push(ui::public_rating(rating, &tokens));
    }
    let cover = ui::titled_cover(
        found_image(app, found),
        found_tint(found),
        &found.title,
        96.0,
        144.0,
        14.0,
    );
    let head = row![
        cover,
        container(facts)
            .width(Fill)
            .padding(Padding::new(0.0).top(2))
    ]
    .spacing(16);
    let section = |label: &str, body: Element<'a, AppMessage>| {
        column![ui::section_header(label, &tokens), body].spacing(6)
    };
    let mut body = column![
        head,
        section(
            "Why it's here",
            text(found.why_lines()).size(14).line_height(1.5).into()
        )
    ]
    .spacing(16);
    if !found.description.is_empty() {
        let (about, _) = ui::clamp(
            &found.description,
            14.0,
            1.55,
            font::REGULAR,
            entry::details::INNER,
            8,
        );
        body = body.push(section(
            "About",
            text(about).size(14).line_height(1.55).color(t.sub).into(),
        ));
    }
    body = body.push(
        text(format!("From {}", found.provider))
            .size(12.5)
            .color(t.sub),
    );
    let actions = row![
        container(ui::labeled_button(
            "Add to library",
            ButtonKind::Primary,
            tokens,
            Some(msg(Message::AddFound(found.key.clone()))),
        ))
        .width(Fill),
        ui::labeled_button(
            "Not interested",
            ButtonKind::Outline,
            tokens,
            Some(msg(Message::HideFound(found.key.clone()))),
        ),
    ]
    .spacing(8);
    entry::details::pane(body.into(), Some(actions.into()))
}

/// The type panel's Coming soon popover: that type's (or types')
/// upcoming titles by month as cover rows, and "Open Coming soon ›".
/// Laid over the glance; a click outside it, its X or Esc closes it.
pub fn type_popover<'a>(app: &'a App, height: f32) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let t = tokens;
    let state = &app.library;
    let rows: Vec<Upcoming<'a>> =
        upcoming::library_upcoming(app.repo.library(), app.today, &state.picked, &state.coming)
            .into_iter()
            .filter(|row| state.types.is_empty() || state.types.contains(&row.entry.media))
            .collect();
    let (label, color) = match state.single() {
        Some(media) => (media.label().to_owned(), tokens.type_text(media)),
        None => (state.title(), t.sub),
    };
    let head = row![
        text("Coming soon").size(18).font(font::EXTRABOLD),
        text(label).size(13).font(font::SEMIBOLD).color(color),
        ui::figure(rows.len().to_string(), 12.0, t.sub),
        space::horizontal(),
        button(container(ui::icon(Icon::Close, 15.0, t.sub)).center(Fill))
            .width(28)
            .height(28)
            .padding(0)
            .on_press(msg(Message::CloseTypePop))
            .style(ui::row_style(&tokens, false, 7.0))
            .focusable(7.0, &tokens),
    ]
    .spacing(8)
    .align_y(Center);
    let mut list = Column::new().spacing(6).push(head);
    for group in groups(rows.into_iter().map(SoonRow::Library).collect(), app.today) {
        list = list.push(
            container(ui::section_header(&group.key.name(app.today), &tokens))
                .padding(Padding::new(0.0).top(8).bottom(2)),
        );
        for row in group.rows {
            let SoonRow::Library(row) = row else {
                continue;
            };
            list = list.push(small_cover_row(
                row.entry,
                app.artwork.cover(row.entry),
                row.full_title(),
                row.line(),
                date_of(row.released, app.today, &tokens),
                msg(Message::PickFromTypePop(row.entry.id.clone())),
                &tokens,
            ));
        }
    }
    list = list.push(
        container(ui::header_link(
            "Open Coming soon",
            true,
            &tokens,
            msg(Message::OpenSoonForTypes),
        ))
        .padding(Padding::new(0.0).top(6)),
    );
    let dialog = container(ui::scroll(list).height(iced::Shrink))
        .padding(Padding::new(14.0).bottom(10))
        .max_height(height - 20.0)
        .width(Fill)
        .style(move |_| ui::panel_style(&t, 12.0));
    let outside = button(space().width(Fill).height(Fill))
        .width(Fill)
        .height(Fill)
        .padding(0)
        .on_press(msg(Message::CloseTypePop))
        .style(|_, _| button::Style::default());
    stack![
        outside,
        container(dialog)
            .width(Fill)
            .height(Fill)
            .padding(10)
            .align_y(iced::alignment::Vertical::Top)
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use iced::keyboard::{Key, Modifiers, key::Named};

    use super::*;
    use crate::app::{App, KeyPress};
    use crate::browse::Section;
    use crate::discover::Kind;
    use crate::model::EntryStatus;
    use crate::screens::Screen;

    fn lib(message: Message) -> AppMessage {
        AppMessage::Library(message)
    }

    /// The app on the page, with Discover's rows from the fake.
    fn on_page() -> App {
        let mut app = App::new(Screen::Library);
        app.today = Date::parse("2026-10-19").unwrap();
        app.window = crate::app::WINDOW_SIZE;
        let _ = app.update(AppMessage::Discover(crate::discover::Message::Check));
        let _ = app.update(lib(Message::ShowSoon));
        app
    }

    #[test]
    fn home_see_all_opens_the_page_and_the_sidebar_row_keeps_the_slice() {
        let mut app = App::new(Screen::Library);
        let _ = app.update(lib(Message::SeeAll(Section::ComingSoon)));
        let state = &app.library;
        assert!(state.soon && state.slice == Slice::Library);
        assert!(state.soon_types().is_empty());
        assert!(!state.is_overview());
        assert_eq!(state.title(), "Coming soon");
        assert!(state.place().soon);
        let _ = app.update(lib(Message::SoonSlice(Slice::Discover)));
        // Any list leaves the page; the row comes back to the slice left.
        let _ = app.update(lib(Message::ShowType(Some(MediaType::Movies))));
        assert!(!app.library.soon);
        assert_eq!(app.library.title(), "Movies");
        let _ = app.update(lib(Message::ShowSoon));
        assert!(app.library.soon && app.library.slice == Slice::Discover);
        // Back returns to Movies, Forward to the page.
        let _ = app.update(AppMessage::History(crate::history::Direction::Back));
        assert!(!app.library.soon);
        let _ = app.update(AppMessage::History(crate::history::Direction::Forward));
        assert!(app.library.soon);
    }

    #[test]
    fn type_chips_are_remembered_per_slice_and_ctrl_adds() {
        let mut app = on_page();
        let types = |app: &App| app.library.soon_types();
        let _ = app.update(lib(Message::SoonType(MediaType::Games)));
        assert_eq!(types(&app), BTreeSet::from([MediaType::Games]));
        let _ = app.update(lib(Message::SoonType(MediaType::Games)));
        assert!(types(&app).is_empty(), "the only chip clicked again clears");
        let _ = app.update(lib(Message::SoonType(MediaType::Movies)));
        let _ = app.update(AppMessage::Modifiers(Modifiers::CTRL));
        let _ = app.update(lib(Message::SoonType(MediaType::Shows)));
        let _ = app.update(AppMessage::Modifiers(Modifiers::empty()));
        assert_eq!(
            types(&app),
            BTreeSet::from([MediaType::Movies, MediaType::Shows]),
            "Ctrl+click adds"
        );
        let _ = app.update(lib(Message::SoonSlice(Slice::Discover)));
        assert!(types(&app).is_empty(), "each slice has its own chips");
        let _ = app.update(lib(Message::SoonSlice(Slice::Library)));
        assert_eq!(types(&app).len(), 2);
        let _ = app.update(lib(Message::SoonAllTypes));
        assert!(types(&app).is_empty());
    }

    #[test]
    fn slices_keep_their_scroll_and_leaving_discover_closes_the_preview() {
        let mut app = on_page();
        app.library.update(Message::Scrolled(super::super::Scroll {
            offset: 300.0,
            viewport: 500.0,
            content: 3000.0,
        }));
        let _ = app.update(lib(Message::SoonSlice(Slice::Discover)));
        assert_eq!(app.library.scroll.offset, 0.0);
        let _ = app.update(lib(Message::SelectFound("fake:book:king-2027".into())));
        assert!(app.library.found.is_some() && app.library.pane_open());
        let _ = app.update(lib(Message::SoonSlice(Slice::All)));
        assert_eq!(
            app.library.found, None,
            "leaving Discover closes the preview"
        );
        let _ = app.update(lib(Message::SoonSlice(Slice::Library)));
        assert_eq!(
            app.library.scroll.offset, 300.0,
            "Library is where it was left"
        );
        // A second click on the open item closes it; Esc too.
        let _ = app.update(lib(Message::SoonSlice(Slice::Discover)));
        let _ = app.update(lib(Message::SelectFound("fake:book:king-2027".into())));
        let _ = app.update(lib(Message::SelectFound("fake:book:king-2027".into())));
        assert_eq!(app.library.found, None);
        let _ = app.update(lib(Message::SelectFound("fake:book:king-2027".into())));
        let _ = app.update(AppMessage::Key(KeyPress::Escape));
        assert_eq!(app.library.found, None);
        assert!(app.library.soon, "Esc closes the preview, not the page");
    }

    #[test]
    fn the_keys_and_the_wheel_step_the_slices_only_on_the_page() {
        let mut app = on_page();
        let key = |app: &mut App, named: Named, modifiers: Modifiers| {
            let _ = app.update(AppMessage::KeyPressed(Key::Named(named), modifiers, None));
        };
        key(&mut app, Named::ArrowRight, Modifiers::SHIFT);
        assert_eq!(app.library.slice, Slice::Discover);
        key(&mut app, Named::ArrowRight, Modifiers::SHIFT);
        key(&mut app, Named::ArrowRight, Modifiers::SHIFT);
        assert_eq!(app.library.slice, Slice::Library, "wraps forward");
        key(&mut app, Named::ArrowLeft, Modifiers::SHIFT);
        assert_eq!(app.library.slice, Slice::All, "wraps back");
        // The wheel anywhere on the page: Shift, or sideways; plain
        // scrolling leaves the slice alone.
        let start = Instant::now();
        let wheel = |app: &mut App, x: f32, y: f32, after: u64| {
            let delta = ScrollDelta::Lines { x, y };
            let _ = app.update_at(
                lib(Message::Wheel(delta)),
                start + Duration::from_millis(after),
            );
        };
        wheel(&mut app, 0.0, -1.0, 0);
        assert_eq!(app.library.slice, Slice::All, "plain scrolling");
        let _ = app.update(AppMessage::Modifiers(Modifiers::SHIFT));
        wheel(&mut app, 0.0, -1.0, 1000);
        assert_eq!(app.library.slice, Slice::Library);
        wheel(&mut app, 0.0, 1.0, 2000);
        assert_eq!(app.library.slice, Slice::All);
        let _ = app.update(AppMessage::Modifiers(Modifiers::empty()));
        wheel(&mut app, -1.0, 0.0, 3000);
        assert_eq!(app.library.slice, Slice::Library, "sideways");
        wheel(&mut app, 1.0, 0.0, 4000);
        assert_eq!(app.library.slice, Slice::All);
        // Off the page the keys do nothing.
        let _ = app.update(lib(Message::ShowType(Some(MediaType::Movies))));
        key(&mut app, Named::ArrowRight, Modifiers::SHIFT);
        assert!(!app.library.soon && app.library.single() == Some(MediaType::Movies));
        let _ = app.update(lib(Message::ShowSoon));
        assert_eq!(app.library.slice, Slice::All, "kept meanwhile");
    }

    #[test]
    fn the_type_panel_popover_opens_from_see_all_and_opens_the_page_on_the_type() {
        let mut app = on_page();
        let _ = app.update(lib(Message::ShowType(Some(MediaType::Movies))));
        let _ = app.update(lib(Message::GlanceSeeAll(Section::ComingSoon)));
        assert!(app.library.type_pop && !app.library.soon);
        let _ = app.update(AppMessage::Key(KeyPress::Escape));
        assert!(!app.library.type_pop, "Esc closes it");
        let _ = app.update(lib(Message::OpenTypePop));
        let _ = app.update(lib(Message::PickFromTypePop(
            "movies/the-batman-part-ii-2027".into(),
        )));
        assert!(!app.library.type_pop);
        assert_eq!(
            app.library.selected.as_deref(),
            Some("movies/the-batman-part-ii-2027")
        );
        let _ = app.update(lib(Message::OpenTypePop));
        let _ = app.update(lib(Message::OpenSoonForTypes));
        assert!(app.library.soon && !app.library.type_pop);
        assert_eq!(app.library.slice, Slice::Library);
        assert_eq!(
            app.library.soon_types(),
            BTreeSet::from([MediaType::Movies])
        );
        // The in-progress link still narrows the list.
        let _ = app.update(lib(Message::ShowType(Some(MediaType::Shows))));
        let _ = app.update(lib(Message::GlanceSeeAll(Section::InProgress)));
        assert!(!app.library.type_pop && !app.library.soon);
        assert_eq!(app.library.status, Some(EntryStatus::InProgress));
    }

    /// The split the daily check told from a show's seasons is written
    /// with the next change to the show, once.
    #[test]
    fn a_shows_next_change_writes_the_split_its_seasons_were_found_in() {
        use crate::repo::Operation;
        let mut app = on_page();
        let id = "shows/severance-2022";
        let mut record = app.discover.record().clone();
        record
            .splits
            .insert(id.to_owned(), "tmdb:seasons".to_owned());
        record.splits.insert(
            "movies/the-thing-1982".to_owned(),
            "tmdb:seasons".to_owned(),
        );
        let mut outcome = crate::discover::Outcome::failed("test");
        outcome.record = Some(record);
        app.discover.finish(outcome, crate::clock::Timestamp::now());
        let from = |app: &App, id: &str| app.repo.library().entry(id).unwrap().seasons_from.clone();
        assert_eq!(from(&app, id), None);
        // A change to another entry writes nothing for the show.
        app.apply(Operation::SetNote {
            id: "movies/the-thing-1982".into(),
            note: "Again".into(),
        });
        assert_eq!(from(&app, id), None);
        assert_eq!(from(&app, "movies/the-thing-1982"), None, "not a show");
        app.apply(Operation::SetNote {
            id: id.into(),
            note: "Rewatch before season 3".into(),
        });
        assert_eq!(from(&app, id).as_deref(), Some("tmdb:seasons"));
        // Seasons all set by hand never get one.
        let frieren = "anime/frieren-beyond-journeys-end-2023";
        let mut record = app.discover.record().clone();
        record
            .splits
            .insert(frieren.to_owned(), "anilist".to_owned());
        let mut outcome = crate::discover::Outcome::failed("test");
        outcome.record = Some(record);
        app.discover.finish(outcome, crate::clock::Timestamp::now());
        let mut seasons = app
            .repo
            .library()
            .entry(frieren)
            .unwrap()
            .season_list()
            .to_vec();
        for season in &mut seasons {
            season.manual = Some(true);
        }
        app.apply(Operation::SetSeasons {
            id: frieren.into(),
            seasons,
            today: app.today,
        });
        app.apply(Operation::SetNote {
            id: frieren.into(),
            note: "By hand".into(),
        });
        assert_eq!(from(&app, frieren), None);
    }

    /// A wanted title that came out stays, first of all, until it is hidden
    /// or thirty days have gone; hidden, it is off the page and Home and
    /// still Want.
    #[test]
    fn a_wanted_title_that_is_out_stays_and_can_be_hidden() {
        use crate::browse::{Overview, Section};
        use crate::repo::Operation;
        let mut app = on_page();
        let id = "movies/the-mummy-1999";
        let mut entry = app.repo.library().entry(id).unwrap().clone();
        entry.status = EntryStatus::Want;
        entry.released = Released::parse(&app.today.add_days(-3).to_string());
        let title = entry.title.clone();
        app.apply(Operation::UpdateEntry(entry));
        let _ = app.update(lib(Message::SoonAllTypes));
        let keys = |app: &App| -> Vec<String> {
            Lists::of(app).library.iter().map(Upcoming::key).collect()
        };
        let on_home = |app: &App| {
            let library = app.repo.library();
            let state = &app.library;
            let home = Overview::of(library, app.today, &state.picked, &state.coming);
            let rows = home.list(Section::ComingSoon);
            rows.iter().any(|row| row.entry.id == id)
        };
        let count = Lists::of(&app).count(Slice::Library, &BTreeSet::new());
        assert_eq!(keys(&app)[0], id);
        assert!(on_home(&app));
        assert!(Lists::of(&app).next_up().all(|row| row.entry.id != id));

        // Released titles, and only those, have the item.
        let hide = "Hide from Coming soon".to_owned();
        let target = |app: &App, at: usize| library_target(&Lists::of(app).library[at], app.today);
        let first = target(&app, 0);
        assert_eq!(first, menu::Target::Out(id.into()));
        assert_eq!(menu_labels(&app, &first)[2], hide);
        assert!(!menu_labels(&app, &target(&app, 1)).contains(&hide));

        let _ = app.update(lib(Message::OpenMenu(first)));
        let _ = app.update(lib(Message::Menu(menu::Action::HideReleased)));
        assert!(!keys(&app).contains(&id.to_owned()));
        assert!(!on_home(&app));
        let after = Lists::of(&app).count(Slice::Library, &BTreeSet::new());
        assert_eq!(after, count - 1);
        let entry = app.repo.library().entry(id).unwrap();
        assert_eq!(entry.status, EntryStatus::Want);
        let toast = app.toast.clone().expect("the toast");
        assert_eq!(toast.text, format!("{title} hidden from Coming soon"));
        let _ = app.update(AppMessage::Undo);
        assert_eq!(keys(&app)[0], id);
        // Set in progress it leaves by itself.
        app.apply(Operation::SetStatus {
            id: id.into(),
            status: EntryStatus::InProgress,
        });
        assert!(!keys(&app).contains(&id.to_owned()));
    }

    /// The preview of a title that is out has the details' rating line,
    /// and one still ahead asks nobody.
    #[test]
    fn the_preview_shows_the_public_rating_once_the_title_is_out() {
        const KING: &str = "fake:book:king-2027";
        let mut app = on_page();
        let _ = app.update(lib(Message::SoonSlice(Slice::Discover)));
        let shows = |app: &App, words: &str| {
            let size = iced::Size::new(1600.0, 900.0);
            let mut ui = iced_test::Simulator::with_size(crate::app::settings(), size, app.view());
            ui.find(words).is_ok()
        };
        let _ = app.update(lib(Message::SelectFound(KING.into())));
        assert!(app.library.found.is_some());
        assert!(!shows(&app, "/ 5"));
        // Some months later it is out.
        let released = app.discover.item(KING).unwrap().released.unwrap();
        app.today = released.available_from().add_days(4);
        assert!(rating_ask(&app, app.discover.item(KING).unwrap()).is_some());
        let _ = app.update(lib(Message::SoonAllTypes));
        let ask = rating_ask(&app, app.discover.item(KING).unwrap()).unwrap();
        assert_eq!(ask.id, KING);
        let rating = app.public_ratings.of_ask(&ask).expect("the fake's score");
        assert!(shows(&app, &rating.score_text()));
        assert!(shows(&app, "/ 5"));
    }

    /// Every announced season of a show in the library is in one place:
    /// Discover until it is added, though the check never recorded it (a
    /// season typed in by hand, or added by the phone), then the
    /// library's own list. Dropped, unfollowed and hidden ones stay out.
    #[test]
    fn an_announced_season_is_in_discover_until_it_is_added() {
        use crate::repo::Operation;
        let mut app = on_page();
        let id = "shows/stranger-things-2016";
        let (third, fourth) = (format!("{id}#3"), format!("{id}#4"));
        let season = |n, released: &str, status| crate::model::Season {
            season: n,
            released: Released::parse(released),
            status,
            fresh: None,
            manual: Some(true),
        };
        let done = Some(EntryStatus::Done);
        app.apply(Operation::SetSeasons {
            id: id.into(),
            seasons: vec![
                season(1, "2016-07-15", done),
                season(3, "2027-03", None),
                season(4, "2028", None),
            ],
            today: app.today,
        });
        let nothing = || lib(Message::SoonAllTypes);
        let _ = app.update(nothing());
        let places = |app: &App, key: &str| {
            let lists = Lists::of(app);
            (
                lists.discover.iter().filter(|f| f.key == key).count(),
                lists.library.iter().filter(|r| r.key() == key).count(),
            )
        };
        assert_eq!(places(&app, &third), (1, 0));
        assert_eq!(places(&app, &fourth), (1, 0));
        // The later one added is listed though the one before it is not.
        let _ = app.update(lib(Message::AddFound(fourth.clone())));
        assert_eq!(places(&app, &third), (1, 0));
        assert_eq!(places(&app, &fourth), (0, 1));

        // Not interested, unfollowed and dropped: not shown.
        let _ = app.update(lib(Message::HideFound(third.clone())));
        assert_eq!(places(&app, &third), (0, 0));
        let _ = app.update(lib(Message::RestoreFound(third.clone())));
        assert_eq!(places(&app, &third), (1, 0));
        let followed = app.shared.settings.clone();
        let _ = app.update(lib(Message::OpenMenu(menu::Target::Found(third.clone()))));
        let unfollow = menu::Action::Unfollow(crate::follows::Kind::Shows, id.into());
        let _ = menu::run(&mut app, unfollow);
        assert_eq!(places(&app, &third), (0, 0));
        app.shared.settings = followed;
        app.apply(Operation::SetSeasonStatus {
            id: id.into(),
            season: 3,
            status: Some(EntryStatus::Dnf),
            today: app.today,
        });
        let _ = app.update(nothing());
        assert_eq!(places(&app, &third), (0, 0));
    }

    /// A season found before its show's split changed has another
    /// split's number: it is not listed, and Add puts no season on the
    /// show; what it dated is "New episodes" until the next check (One
    /// Punch Man's "season 5", 2026-12-05).
    #[test]
    fn a_season_found_before_the_shows_split_changed_is_never_added() {
        let mut app = on_page();
        let key = "shows/severance-2022#3";
        let offered = |app: &App| {
            let rows = app
                .discover
                .visible(app.repo.library(), &app.shared.settings);
            rows.iter().any(|f| f.key == key)
        };
        assert!(offered(&app));
        let before = app
            .repo
            .library()
            .entry("shows/severance-2022")
            .unwrap()
            .season_list()
            .to_vec();
        // The show's seasons are said to be in another split now.
        app.apply(crate::repo::Operation::SetSeasonsFrom {
            id: "shows/severance-2022".into(),
            from: "tmdb:group:arcs".into(),
        });
        assert!(!offered(&app), "stale: no longer listed");
        let _ = app.update(lib(Message::AddFound(key.into())));
        let show = app.repo.library().entry("shows/severance-2022").unwrap();
        assert_eq!(show.season_list(), before, "no season in another numbering");
        // Its date is kept in sight without a number.
        let episodes = app
            .season_parts
            .iter()
            .find(|part| part.entry_id == "shows/severance-2022")
            .unwrap();
        assert!(episodes.is_unplaced());
        assert_eq!(episodes.key(), "shows/severance-2022#new");
        assert_eq!(Some(episodes.released), Released::parse("2027"));
    }

    #[test]
    fn adding_a_found_season_puts_it_on_the_show_and_a_title_opens_the_add_form() {
        let mut app = on_page();
        let visible = app
            .discover
            .visible(app.repo.library(), &app.shared.settings)
            .len();
        let _ = app.update(lib(Message::AddFound("shows/severance-2022#3".into())));
        let show = app.repo.library().entry("shows/severance-2022").unwrap();
        let third = show.season_list().iter().find(|s| s.season == 3).unwrap();
        assert_eq!(third.status, Some(EntryStatus::Want));
        assert_eq!(third.released, Released::parse("2027"));
        assert_eq!(
            app.discover
                .visible(app.repo.library(), &app.shared.settings)
                .len(),
            visible - 1
        );
        assert!(app.dialog.is_none());
        // It is in the Library slice now.
        let rows = Lists::of(&app);
        assert!(
            rows.library
                .iter()
                .any(|r| r.key() == "shows/severance-2022#3")
        );

        // A season the daily check added already (no status yet) is
        // offered again, and adding it sets it Want.
        app.apply(crate::repo::Operation::SetSeasonStatus {
            id: "shows/severance-2022".into(),
            season: 3,
            status: None,
            today: app.today,
        });
        let offered = |app: &App| {
            let rows = app
                .discover
                .visible(app.repo.library(), &app.shared.settings);
            rows.iter().any(|f| f.key == "shows/severance-2022#3")
        };
        // Home lists it only once it is added.
        let on_home = |app: &App| {
            (super::super::overview::overview_of(app).coming.iter())
                .any(|row| row.key() == "shows/severance-2022#3")
        };
        assert!(offered(&app) && !on_home(&app));
        let _ = app.update(lib(Message::AddFound("shows/severance-2022#3".into())));
        assert!(on_home(&app));
        let show = app.repo.library().entry("shows/severance-2022").unwrap();
        assert_eq!(show.season_list().len(), 3, "not added twice");
        assert_eq!(show.season_list()[2].status, Some(EntryStatus::Want));
        assert!(!offered(&app));

        // The seasons the check found dropped are asked about one at a
        // time; one gone from the show by then is skipped.
        app.dropped = vec![
            ("shows/severance-2022".into(), 9),
            ("shows/severance-2022".into(), 3),
        ];
        app.ask_dropped();
        assert!(matches!(
            &app.dialog,
            Some(entry::Dialog::SeasonDropped { season: 3, .. })
        ));
        let _ = app.update(AppMessage::Entry(entry::Message::RemoveSeason));
        assert!(app.dialog.is_none() && app.dropped.is_empty());
        let show = app.repo.library().entry("shows/severance-2022").unwrap();
        assert_eq!(show.season_list().len(), 2);

        let _ = app.update(lib(Message::AddFound("fake:movie:hunt-for-gollum".into())));
        let Some(entry::Dialog::Form(form)) = &app.dialog else {
            panic!("the Add dialog");
        };
        assert_eq!(form.title, "The Lord of the Rings: The Hunt for Gollum");
        assert_eq!(form.media, MediaType::Movies);
        assert_eq!(form.creator, "Andy Serkis");
        assert_eq!(form.released, "2027-12-17");
        assert_eq!(form.source.as_deref(), Some("fake:movie:hunt-for-gollum"));
        assert_eq!(form.status, EntryStatus::Want);
        assert!(form.description.text().starts_with("Andy Serkis"));
    }

    #[test]
    fn not_interested_hides_an_item_and_restore_brings_it_back() {
        let mut app = on_page();
        let _ = app.update(lib(Message::SoonSlice(Slice::Discover)));
        let visible = app
            .discover
            .visible(app.repo.library(), &app.shared.settings)
            .len();
        let _ = app.update(lib(Message::SelectFound("fake:book:king-2027".into())));
        let _ = app.update(lib(Message::HideFound("fake:book:king-2027".into())));
        assert_eq!(app.library.found, None);
        assert!(
            app.shared
                .settings
                .not_interested
                .contains("fake:book:king-2027")
        );
        assert_eq!(
            app.discover
                .visible(app.repo.library(), &app.shared.settings)
                .len(),
            visible - 1
        );
        assert_eq!(
            app.discover
                .hidden_items(app.repo.library(), &app.shared.settings)
                .len(),
            1
        );
        let _ = app.update(lib(Message::ShowHidden));
        assert!(app.library.show_hidden);
        let _ = app.update(lib(Message::RestoreFound("fake:book:king-2027".into())));
        assert_eq!(
            app.discover
                .visible(app.repo.library(), &app.shared.settings)
                .len(),
            visible
        );
        assert!(app.shared.settings.not_interested.is_empty());
    }

    #[test]
    fn the_list_slides_at_plasmas_speed_and_swaps_at_instant() {
        use std::time::{Duration, Instant};

        use crate::animation::Speed;

        let mut app = on_page();
        assert_eq!(app.library.slide, None, "instant in the tests");
        app.speed = Speed::factor(0.5);
        let start = Instant::now();
        let _ = app.update_at(lib(Message::SoonStep(1)), start);
        let moving = app.library.slide.clone().expect("a slide");
        assert_eq!(moving.position(start), 0.0, "from Library");
        assert_eq!(moving.anchor, 1.0);
        assert!(moving.forward());
        // KWin's desktop-switch spring at Plasma's half speed, slowed by
        // `SLOWER`: well past a second to the last pixel.
        assert!(!moving.done(start + Duration::from_millis(1400)));
        assert!(moving.done(start + Duration::from_millis(2200)));
        let halfway = moving.position(start + Duration::from_millis(210));
        assert!((0.3..0.7).contains(&halfway), "{halfway}");
        // A switch on the way starts where the list is, at its speed.
        let mid = start + Duration::from_millis(210);
        let _ = app.update_at(lib(Message::SoonStep(1)), mid);
        let again = app.library.slide.clone().unwrap();
        assert!((again.position(mid) - halfway).abs() < 1e-4);
        assert_eq!(again.anchor, 2.0, "on along the row, not back round");
        assert!(again.position(mid + Duration::from_millis(16)) > halfway);
        let _ = app.update_at(AppMessage::Frame(start), mid + Duration::from_secs(3));
        assert_eq!(app.library.slide, None, "settled on a frame after it");
        // Back is the other way; All to Library wraps forward.
        let _ = app.update_at(lib(Message::SoonStep(-1)), start);
        assert_eq!(app.library.slice, Slice::Discover);
        assert!(!app.library.slide.as_ref().unwrap().forward());
        app.library.slide = None;
        let _ = app.update_at(lib(Message::SoonStep(-1)), start);
        app.library.slide = None;
        let _ = app.update_at(lib(Message::SoonStep(-1)), start);
        assert_eq!(app.library.slice, Slice::All);
        assert!(!app.library.slide.as_ref().unwrap().forward());
        app.library.slide = None;
        let _ = app.update_at(lib(Message::SoonStep(1)), start);
        assert_eq!(app.library.slice, Slice::Library);
        assert!(app.library.slide.as_ref().unwrap().forward());
        // A click on a segment swaps at once, also in the middle of a
        // slide.
        let _ = app.update_at(lib(Message::SoonSlice(Slice::All)), start);
        assert_eq!(app.library.slice, Slice::All);
        assert_eq!(app.library.slide, None, "a click on the way");
        let _ = app.update_at(lib(Message::SoonSlice(Slice::Library)), start);
        assert_eq!(app.library.slide, None, "a click");
        // The same slice again, and type chips, never slide.
        let _ = app.update_at(lib(Message::SoonSlice(Slice::Library)), start);
        let _ = app.update_at(lib(Message::SoonType(MediaType::Games)), start);
        assert_eq!(app.library.slide, None);
    }

    #[test]
    fn the_page_renders_its_rows_with_their_marks() {
        let mut app = on_page();
        let _ = app.update(lib(Message::SoonSlice(Slice::All)));
        let _ = app.update(lib(Message::SetView(View::List)));
        {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            assert!(ui.find("Coming soon").is_ok());
            assert!(ui.find("Discover").is_ok());
            assert!(ui.find("Grand Theft Auto VI").is_ok());
            assert!(ui.find("Want").is_ok(), "a library row in All");
            assert!(ui.find("+ Add").is_ok(), "a Discover row");
            assert!(ui.find("NEXT UP").is_ok());
            assert!(ui.find("BY TYPE").is_ok());
            assert!(ui.find("Add").is_err(), "no Add button in the header");
        }
        // The Library slice has no marks.
        let _ = app.update(lib(Message::SoonSlice(Slice::Library)));
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        assert!(ui.find("+ Add").is_err());
        assert!(ui.find("November").is_ok(), "this year's month alone");
    }

    /// The list measured into `app` as a real frame would.
    fn measured(app: &mut App) {
        measured_at(app, crate::app::WINDOW_SIZE);
    }

    fn measured_at(app: &mut App, size: iced::Size) {
        let messages: Vec<AppMessage> = {
            let mut ui = iced_test::Simulator::with_size(crate::app::settings(), size, app.view());
            let redraw = iced::window::Event::RedrawRequested(std::time::Instant::now());
            let _ = ui.simulate([iced::Event::Window(redraw)]);
            ui.into_messages().collect()
        };
        for message in messages {
            let _ = app.update(message);
        }
    }

    #[test]
    fn the_grid_has_no_month_headers_or_tags_and_the_other_views_keep_their_headers() {
        let mut app = on_page();
        let _ = app.update(lib(Message::SoonSlice(Slice::All)));
        let _ = app.update(lib(Message::SetView(View::Grid)));
        measured(&mut app);
        {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            assert!(ui.find("November").is_err(), "no month header");
            assert!(ui.find("NOV").is_err(), "no month tag");
            assert!(ui.find("Nov").is_ok(), "the rail");
            assert!(ui.find("+ Add").is_ok(), "the marks stay");
            assert!(ui.find("UPCOMING").is_err(), "no type on a tile");
        }
        for view in [View::List, View::Text] {
            let _ = app.update(lib(Message::SetView(view)));
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            assert!(ui.find("November").is_ok(), "{view:?} keeps its header");
        }
    }

    #[test]
    fn an_undated_tile_says_tbd_and_the_text_view_date_not_set() {
        let mut app = on_page();
        let _ = app.update(lib(Message::SoonSlice(Slice::All)));
        let _ = app.update(lib(Message::SetView(View::Grid)));
        {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            assert!(ui.find("Date not set").is_err());
            assert!(ui.find("TBD").is_ok());
        }
        let _ = app.update(lib(Message::SetView(View::Text)));
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        assert!(ui.find("Date not set").is_ok());
    }

    #[test]
    fn next_years_dates_fit_the_rows_and_the_tiles() {
        let today = Date::parse("2026-12-23").unwrap();
        let width = |date: &str| ui::measure::text_width(date, 12.5, font::REGULAR);
        let widest = (1..=12)
            .flat_map(|month| (1..=28).map(move |day| format!("2027-{month:02}-{day:02}")))
            .map(|date| width(&upcoming::date_label(Released::parse(&date), today)))
            .fold(0.0, f32::max);
        // What is out says so in the same room.
        let out = (1..=28)
            .flat_map(|day| [("2026-11", day), ("2026-12", day)])
            .map(|(month, day)| format!("{month}-{day:02}"))
            .map(|date| upcoming::date_label(Released::parse(&date), today))
            .filter(|label| label.starts_with("Out "))
            .map(|label| width(&label))
            .fold(0.0, f32::max);
        assert!(out > 0.0 && out <= widest, "{out} in {widest}");
        assert!(widest <= DATE_WIDTH, "a row's date column: {widest}");
        // Beside its mark a tile's date fits the narrowest tile of a grid
        // of six columns; past a narrower one, or beside Restore, it stays
        // inside the gap to the next tile.
        let six = (5.0 * (TILE_WIDTH + TILE_SPACING)) / 6.0 - TILE_SPACING;
        let caption = |mark: &str| {
            ui::measure::text_width(mark, 12.5, font::SEMIBOLD)
                + 2.0 * TILE_MARK_PAD
                + CAPTION_SPACING
                + widest
        };
        assert!(caption("+ Add") <= six, "{} in {six}", caption("+ Add"));
        assert!(
            caption("Restore") < six + TILE_SPACING,
            "{}",
            caption("Restore")
        );
    }

    #[test]
    fn a_tile_shows_no_type() {
        let mut app = on_page();
        let _ = app.update(lib(Message::SetView(View::Grid)));
        let _ = app.update(lib(Message::SoonType(MediaType::Games)));
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        assert!(ui.find("Grand Theft Auto VI").is_ok());
        assert!(ui.find("GAME").is_err(), "no type on the tile");
    }

    /// The type with the most titles has the whole bar: it was empty, the
    /// rest beside it a portion of 0 that took the width.
    #[test]
    fn the_bars_by_type_are_as_long_as_their_counts() {
        let mut app = on_page();
        let _ = app.update(lib(Message::SoonSlice(Slice::Discover)));
        let mut counts: BTreeMap<MediaType, usize> = BTreeMap::new();
        for found in Lists::of(&app).discover {
            *counts.entry(found.media).or_default() += 1;
        }
        let most = *counts.values().max().unwrap();
        assert!(counts.values().any(|n| *n < most), "{counts:?}");
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let mut bar = |media: MediaType| ui.find(bar_id(media)).unwrap().bounds().width;
        let (longest, _) = counts.iter().find(|(_, n)| **n == most).unwrap();
        let full = bar(*longest);
        assert!(full > 100.0, "{full}");
        for (media, n) in &counts {
            let share = *n as f32 / most as f32;
            let width = bar(*media);
            assert!((width - full * share).abs() < 2.0, "{media:?}: {width}");
        }
    }

    #[test]
    fn a_found_title_leaves_discover_once_the_library_has_it() {
        let mut app = on_page();
        // What the library holds is gathered once for its revision.
        let found = Lists::of(&app)
            .discover
            .iter()
            .find(|found| !matches!(found.kind, Kind::Season { .. }))
            .map(|found| (found.key.clone(), found.media, found.title.clone()))
            .expect("a title Discover found");
        let listed = |app: &App| {
            let lists = Lists::of(app);
            lists.discover.iter().any(|row| row.key == found.0)
        };
        assert!(listed(&app) && listed(&app));
        let mut library = app.repo.library().clone();
        let mut entry = library.entries[0].clone();
        entry.id = "added/by-the-test".into();
        entry.media = found.1;
        entry.title = found.2.clone();
        entry.released = None;
        library.entries.push(entry);
        app.repo.replace(library);
        assert!(!listed(&app), "in the library now");
    }

    /// Where the page's arithmetic puts every row of the slice on show:
    /// its key, its top from the top of the scroll area's content and
    /// its height.
    fn placed(app: &App) -> Vec<(String, f32, f32)> {
        let state = &app.library;
        let lists = Lists::of(app);
        let groups = page_groups(state, &lists, app.today);
        let view = state.view_mode();
        let room = on_rail(app, &groups)
            .as_ref()
            .map_or(rail::LEFT, rail::Sections::room);
        let places = Places::of(app, &groups, view, room, false);
        let mut rows = Vec::new();
        if view == View::Grid {
            for (index, row) in groups.iter().flat_map(|group| &group.rows).enumerate() {
                let top = places.tops[0] + places.lines.top(index);
                rows.push((row.key(), top, places.lines.cell));
            }
        } else {
            let covers = view == View::List;
            for (group, top) in groups.iter().zip(&places.tops) {
                for (row, at) in group.rows.iter().zip(row_tops(&group.rows, covers).0) {
                    rows.push((row.key(), top + at, row_height(row, covers)));
                }
            }
        }
        rows
    }

    /// The rows of `placed` that are built, checked to be laid out where
    /// and as tall as the arithmetic says: the rows are placed by it, so
    /// a row of another height would overlap the next or leave a gap.
    fn built(app: &App, what: &str) -> Vec<String> {
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let mut origin = None;
        let mut keys = Vec::new();
        for (key, top, height) in placed(app) {
            let Ok(found) = ui.find(iced::advanced::widget::Id::from(row_key(&key))) else {
                continue;
            };
            let bounds = found.bounds();
            let origin = *origin.get_or_insert(bounds.y - top);
            assert!(
                (bounds.y - origin - top).abs() < 0.01,
                "{what}: {key} is at {}, not {top}",
                bounds.y - origin
            );
            assert!(
                (bounds.height - height).abs() < 0.01,
                "{what}: {key} is {} tall, not {height}",
                bounds.height
            );
            keys.push(key);
        }
        keys
    }

    #[test]
    fn the_rows_stand_where_the_page_places_them_without_laying_them_out() {
        for view in [View::Text, View::List, View::Grid] {
            let mut app = on_page();
            let _ = app.update(lib(Message::SoonSlice(Slice::All)));
            let _ = app.update(lib(Message::SetView(view)));
            measured(&mut app);
            let rows = placed(&app);
            let squares = rows.iter().filter(|row| row.2 == 72.0).count();
            if view == View::List {
                assert!(squares > 0 && squares < rows.len(), "albums among posters");
            }
            // A view tall enough for the page to be built whole, at the
            // top and scrolled.
            app.library.viewport = 4000.0;
            for offset in [0.0, 300.0] {
                app.library.scroll.offset = offset;
                let keys = built(&app, &format!("{view:?} at {offset}"));
                assert_eq!(keys.len(), rows.len(), "{view:?}: every row built");
            }
            // An entry's row is found by the same arithmetic.
            let lists = Lists::of(&app);
            let pool = lists.pool(Slice::All);
            let entry = pool.iter().find_map(|row| match row {
                SoonRow::Library(row) => Some(row.entry.id.clone()),
                SoonRow::Found(_) => None,
            });
            let id = entry.expect("a library row");
            let ((top, bottom), _) = row_span(&app, &id).expect("its row");
            let (_, at, height) = rows
                .iter()
                .find(|(key, ..)| {
                    pool.iter().any(|row| {
                        row.key() == *key
                            && matches!(row, SoonRow::Library(row) if row.entry.id == id)
                    })
                })
                .expect("placed");
            assert_eq!((top, bottom - top), (*at, *height), "{view:?}");
        }
    }

    #[test]
    fn the_page_builds_only_the_rows_near_its_view() {
        for view in [View::Text, View::List, View::Grid] {
            let mut app = on_page();
            let _ = app.update(lib(Message::SoonSlice(Slice::All)));
            let _ = app.update(lib(Message::SetView(view)));
            measured(&mut app);
            // A view of 100 px, scrolled a little way down.
            let (offset, viewport) = (260.0, 100.0);
            app.library.viewport = viewport;
            app.library.scroll = crate::screens::library::Scroll {
                offset,
                viewport,
                content: 4000.0,
            };
            let rows = placed(&app);
            let keys = built(&app, &format!("{view:?}"));
            assert!(keys.len() < rows.len(), "{view:?}: {} built", keys.len());
            for (key, top, height) in &rows {
                let seen = top + height > offset && *top < offset + viewport;
                let near = top + height >= offset - viewport && *top <= offset + 2.0 * viewport;
                if seen {
                    assert!(keys.contains(key), "{view:?}: {key} is in view");
                }
                if !near && view != View::Grid {
                    assert!(!keys.contains(key), "{view:?}: {key} is far from the view");
                }
            }
            // The row with the keyboard focus stays built far from the
            // view, with the ones beside it.
            let last = rows.last().expect("a row").0.clone();
            assert!(!keys.contains(&last), "{view:?}: the last row is not built");
            let _ = app.update(lib(Message::RowFocus(last.clone(), true)));
            let keys = built(&app, &format!("{view:?}, the last row focused"));
            assert!(keys.contains(&last) && keys.contains(&rows[rows.len() - 2].0));
        }
    }

    #[test]
    fn the_arrow_keys_bring_a_row_not_built_into_view() {
        let mut app = on_page();
        let _ = app.update(lib(Message::SetView(View::List)));
        measured(&mut app);
        let (viewport, content) = (200.0, 4000.0);
        app.library.viewport = viewport;
        app.library.scroll = crate::screens::library::Scroll {
            offset: 0.0,
            viewport,
            content,
        };
        let order = entry_order(&app.library, app.repo.library(), app.today);
        let last = order.last().expect("an entry").clone();
        let ((top, bottom), _) = row_span(&app, &last).expect("its row");
        assert!(top > 2.0 * viewport, "far down: {top}");
        let key = placed(&app).last().expect("a row").0.clone();
        assert!(!built(&app, "at the top").contains(&key));
        let _ = crate::screens::library::reveal::<AppMessage>(&mut app, &last);
        let offset = app.library.scroll.offset;
        assert!(
            top >= offset && bottom <= offset + viewport,
            "{top} in view from {offset}"
        );
        assert!(built(&app, "revealed").contains(&key), "and built there");
    }

    #[test]
    fn the_slices_sliding_build_a_row_either_side_of_each_view() {
        let mut app = on_page();
        app.speed = crate::animation::Speed::NORMAL;
        let _ = app.update(lib(Message::SoonSlice(Slice::All)));
        let _ = app.update(lib(Message::SetView(View::Text)));
        measured(&mut app);
        let (offset, viewport) = (0.0, 100.0);
        app.library.viewport = viewport;
        app.library.scroll = crate::screens::library::Scroll {
            offset,
            viewport,
            content: 4000.0,
        };
        let at_rest = built(&app, "at rest").len();
        let _ = app.update(lib(Message::SoonStep(1)));
        assert!(app.library.slide.is_some(), "sliding");
        // The list on show is Library now, at its top.
        let rows = placed(&app);
        let keys = built(&app, "sliding");
        let seen = |(_, top, height): &&(String, f32, f32)| {
            top + height >= -TEXT_ROW && *top <= viewport + TEXT_ROW
        };
        assert_eq!(keys.len(), rows.iter().filter(seen).count());
        assert!(keys.len() < at_rest, "{} of {at_rest}", keys.len());
        // A scroll during the slide: the view after it has the rows a
        // screen either side, so no empty strip shows at the list's edge.
        let narrow = keys.len();
        let scroll = crate::screens::library::Scroll {
            offset: 30.0,
            viewport,
            content: 4000.0,
        };
        let _ = app.update(lib(Message::Scrolled(scroll)));
        assert!(app.library.slide.is_some(), "still sliding");
        let wide = built(&app, "scrolled while sliding").len();
        assert!(wide > narrow, "{wide} of {narrow}");
        // The scroll area saying again where it is is no scroll.
        let _ = app.update(AppMessage::Frame(Instant::now()));
        let _ = app.update(lib(Message::Scrolled(scroll)));
        assert!(!app.library.slide_scrolled, "the same offset again");
        // And the slide's next frame is narrow again.
        let _ = app.update(lib(Message::Scrolled(crate::screens::library::Scroll {
            offset: 60.0,
            ..scroll
        })));
        let _ = app.update(AppMessage::Frame(Instant::now()));
        assert!(app.library.slide.is_some(), "still sliding");
        assert!(!app.library.slide_scrolled, "the next frame");
    }

    #[test]
    fn the_grids_rail_finds_the_rows_the_tiles_are_in() {
        let mut app = on_page();
        let _ = app.update(lib(Message::SoonSlice(Slice::All)));
        let _ = app.update(lib(Message::SetView(View::Grid)));
        measured(&mut app);
        let state = &app.library;
        let lists = Lists::of(&app);
        let groups = page_groups(state, &lists, app.today);
        assert!(groups.len() >= 2);
        let names = groups.iter().map(|g| g.rail(app.today)).collect();
        let room = rail::Sections::new(names, false).wide().room();
        let rows = grid_rows(state.list_width, room);
        let keys: Vec<String> = groups
            .iter()
            .flat_map(|g| g.rows.iter().map(SoonRow::key))
            .collect();
        assert!(rows.columns > 1 && keys.len() > rows.columns);
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let mut tile_at = |key: &str| {
            ui.find(iced::advanced::widget::Id::from(row_key(key)))
                .expect("the tile")
                .bounds()
        };
        let first = tile_at(&keys[0]);
        assert!((first.height - rows.cell).abs() < 0.01);
        for (index, key) in keys.iter().enumerate() {
            let top = tile_at(key).y - first.y;
            assert!((top - rows.top(index)).abs() < 0.01, "tile {index}");
        }
    }

    #[test]
    fn a_click_on_the_rail_jumps_to_the_row_of_the_groups_first_tile() {
        use iced::mouse::{Button, Event as Mouse};

        // Narrow enough that the group's first tile is past the first row.
        let size = iced::Size::new(1100.0, 800.0);
        let mut app = on_page();
        let _ = app.update(lib(Message::SoonSlice(Slice::All)));
        let _ = app.update(lib(Message::SetView(View::Grid)));
        measured_at(&mut app, size);
        let state = &app.library;
        let lists = Lists::of(&app);
        let groups = page_groups(state, &lists, app.today);
        let names: Vec<String> = groups.iter().map(|g| g.rail(app.today)).collect();
        let room = rail::Sections::new(names.clone(), false).wide().room();
        let rows = grid_rows(state.list_width, room);
        // A month, since a year or TBD can also be the date under a tile.
        let group = names
            .iter()
            .rposition(|name| *name != name.to_uppercase())
            .expect("a month");
        let first: usize = groups[..group].iter().map(|g| g.rows.len()).sum();
        assert!(first >= rows.columns, "{first} of {}", rows.columns);
        let mut ui = iced_test::Simulator::with_size(crate::app::settings(), size, app.view());
        let label = ui
            .find(names[group].as_str())
            .expect("on the rail")
            .bounds();
        ui.point_at(label.center());
        let _ = ui.simulate([iced::Event::Mouse(Mouse::ButtonPressed(Button::Left))]);
        let jump = ui.into_messages().find_map(|message| match message {
            AppMessage::Library(Message::JumpToSection { label, offset, .. }) => {
                Some((label, offset))
            }
            _ => None,
        });
        assert_eq!(jump, Some((names[group].clone(), rows.top(first))));
    }

    const FRIEREN: &str = "anime/frieren-beyond-journeys-end-2023";

    fn part_key() -> String {
        format!("{FRIEREN}#2.2")
    }

    /// The labels of the menu's rows.
    fn menu_labels(app: &App, target: &menu::Target) -> Vec<String> {
        let (_, items) = menu::items(app, target).unwrap();
        let rows = items.into_iter().filter_map(|item| match item {
            menu::Item::Row { look, .. } => Some(look.label),
            menu::Item::Separator => None,
        });
        rows.collect()
    }

    /// The keys of the page's library rows.
    fn library_keys(app: &App) -> Vec<String> {
        Lists::of(app).library.iter().map(Upcoming::key).collect()
    }

    /// The daily check records the later part of Frieren's second season
    /// (the fake's, due 2027-01-15), and the page lists it as a row of its
    /// own in Library and All.
    #[test]
    fn a_later_part_of_a_season_is_a_row_in_library_and_all() {
        let mut app = on_page();
        assert_eq!(app.season_parts.len(), 1);
        assert_eq!(app.season_parts[0].key(), part_key());
        assert!(library_keys(&app).contains(&part_key()));
        for slice in [Slice::Library, Slice::All] {
            let _ = app.update(lib(Message::SoonSlice(slice)));
            let mut ui = iced_test::simulator(app.view());
            let title = "Frieren: Beyond Journey's End · Season 2, Part 2";
            assert!(ui.find(title).is_ok(), "{slice:?}");
            assert!(ui.find("Anime · Madhouse").is_ok(), "{slice:?}");
            assert!(ui.find("Jan 15, 2027").is_ok(), "{slice:?}");
        }
        let _ = app.update(lib(Message::SoonSlice(Slice::Discover)));
        let lists = Lists::of(&app);
        let rows = lists.pool(Slice::Discover);
        assert!(rows.iter().all(|row| row.key() != part_key()));
        // A click opens the anime's details.
        let rows = lists.pool(Slice::All);
        let row = rows.iter().find(|row| row.key() == part_key()).unwrap();
        let look = Look::of(&app, row, Slice::All, false, &app.tokens());
        assert!(matches!(
            look.on_press,
            AppMessage::Library(Message::Select(ref id)) if id == FRIEREN
        ));
        // A second check the same day changes nothing.
        let before = app.season_parts.clone();
        let _ = app.update(AppMessage::Discover(crate::discover::Message::Now));
        assert_eq!(app.season_parts, before);
        // Its season dropped: the row goes.
        app.apply(crate::repo::Operation::SetSeasonStatus {
            id: FRIEREN.into(),
            season: 2,
            status: Some(crate::model::EntryStatus::Dnf),
            today: app.today,
        });
        let _ = app.update(lib(Message::ShowHidden));
        assert!(!library_keys(&app).contains(&part_key()));
    }

    /// Not interested hides the part by its key in the list the phone
    /// uses, Hidden lists it, and Restore brings it back.
    #[test]
    fn not_interested_hides_a_part_by_its_key() {
        let mut app = on_page();
        let _ = app.update(lib(Message::SoonSlice(Slice::All)));
        let target = menu::Target::Part(part_key());
        let (title, _) = menu::items(&app, &target).unwrap();
        assert_eq!(title, "Frieren: Beyond Journey's End · Season 2, Part 2");
        let labels = menu_labels(&app, &target);
        assert!(labels.contains(&"Not interested".to_owned()), "{labels:?}");
        let _ = app.update(lib(Message::OpenMenu(target.clone())));
        assert!(app.library.menu_on_coming(&part_key()));
        let _ = menu::run(&mut app, menu::Action::NotInterested);
        assert!(app.shared.settings.not_interested.contains(&part_key()));
        let _ = app.update(lib(Message::ShowHidden));
        assert!(!library_keys(&app).contains(&part_key()));
        let lists = Lists::of(&app);
        assert!(lists.hidden.iter().any(|row| row.key() == part_key()));
        let groups = page_groups(&app.library, &lists, app.today);
        let hidden = groups.last().unwrap();
        assert!(hidden.hidden);
        let row = hidden.rows.iter().find(|row| row.key() == part_key());
        let look = Look::of(&app, row.unwrap(), Slice::All, true, &app.tokens());
        assert_eq!(look.mark, Mark::Restore);
        // The menu offers Restore now, and it brings the row back.
        assert!(menu_labels(&app, &target).contains(&"Restore".to_owned()));
        let _ = app.update(lib(Message::RestoreFound(part_key())));
        assert!(app.shared.settings.not_interested.is_empty());
        let _ = app.update(lib(Message::ShowHidden));
        assert!(library_keys(&app).contains(&part_key()));
    }

    /// Once the part's day has come it leaves Coming soon and joins Just
    /// released, as `{"id", "season", "part", "released", "shown"}`.
    #[test]
    fn a_part_moves_to_just_released_when_it_comes_out() {
        let mut app = on_page();
        app.shared.settings.last_opened = Some(app.today);
        assert!(library_keys(&app).contains(&part_key()));
        assert!(app.shared.settings.just_released().is_empty());
        // The day before: still coming. On the day: out.
        app.today = Date::parse("2027-01-14").unwrap();
        app.open_libri();
        assert!(app.shared.settings.just_released().is_empty());
        app.today = Date::parse("2027-01-16").unwrap();
        app.open_libri();
        let _ = app.update(lib(Message::ShowHidden));
        assert!(!library_keys(&app).contains(&part_key()));
        let listed = app.shared.settings.just_released();
        let item = listed.iter().find(|item| item.key() == part_key());
        let item = item.expect("the part is listed");
        assert_eq!((item.season, item.part), (Some(2), Some(2)));
        assert_eq!(item.released, Date::parse("2027-01-15"));
        assert_eq!(item.shown, app.today);
        let text = crate::shared::encode(&app.shared.settings);
        assert!(text.contains(
            r#"      "season": 2,
      "part": 2,
      "released": "2027-01-15",
      "shown": "2027-01-16""#
        ));
        // Home lists it, like the phone's.
        let titles = super::super::released::titles(&app);
        let row = titles.iter().find(|row| row.key() == part_key()).unwrap();
        assert_eq!(row.type_line(), "Anime · new part");
        assert_eq!(row.day(), Date::parse("2027-01-15").unwrap());
        // The next day's check no longer has it from the lookup, and
        // keeps it recorded for the month.
        let _ = app.update(AppMessage::Discover(crate::discover::Message::Now));
        assert_eq!(app.season_parts.len(), 1);
        app.today = Date::parse("2027-02-16").unwrap();
        let _ = app.update(AppMessage::Discover(crate::discover::Message::Now));
        assert!(app.season_parts.is_empty());
    }

    #[test]
    fn the_arrow_keys_walk_the_library_rows_once_each() {
        let mut app = on_page();
        let _ = app.update(lib(Message::SoonSlice(Slice::All)));
        let order = app.library.display_order(app.repo.library(), app.today);
        assert_eq!(
            order,
            [
                "games/grand-theft-auto-vi-2026",
                "anime/frieren-beyond-journeys-end-2023",
                "movies/the-batman-part-ii-2027"
            ]
        );
        let _ = app.update(AppMessage::Key(KeyPress::Down));
        assert_eq!(app.library.selected.as_deref(), Some(order[0].as_str()));
        let _ = app.update(lib(Message::SoonSlice(Slice::Discover)));
        assert!(
            app.library
                .display_order(app.repo.library(), app.today)
                .is_empty()
        );
    }

    #[test]
    fn the_shortcuts_are_shift_and_the_arrows() {
        use crate::keymap::{Action, Combo, Keymap};
        let map = Keymap::default();
        assert_eq!(map.combo(Action::SoonPrev).to_string(), "Shift+←");
        assert_eq!(map.combo(Action::SoonNext).to_string(), "Shift+→");
        let combo = Combo::of(&Key::Named(Named::ArrowLeft), Modifiers::SHIFT).unwrap();
        assert_eq!(map.action_for(&combo), Some(Action::SoonPrev));
    }

    #[test]
    fn alt_arrows_stay_back_and_forward_on_the_page() {
        let mut app = on_page();
        let _ = app.update(lib(Message::ShowType(Some(MediaType::Movies))));
        let _ = app.update(lib(Message::ShowSoon));
        let _ = app.update(AppMessage::KeyPressed(
            Key::Named(Named::ArrowLeft),
            Modifiers::ALT,
            None,
        ));
        assert!(!app.library.soon, "Alt+← leaves the page");
    }

    /// Shift and an arrow reach the app through the page's widgets: none
    /// of them captures the press, so the keyboard subscription hears it.
    #[test]
    fn no_widget_on_the_page_takes_shift_and_an_arrow() {
        use iced::advanced::clipboard::Null;
        use iced::advanced::renderer::Headless;
        use iced::event::Status;
        use iced::keyboard::{self, Location};
        use iced::mouse;
        use iced_test::runtime::user_interface::{Cache, UserInterface};

        let mut renderer = iced_test::futures::futures::executor::block_on(
            <iced::Renderer as Headless>::new(iced::Font::default(), 14.into(), Some("tiny-skia")),
        )
        .expect("a headless renderer");
        let size = crate::app::WINDOW_SIZE;
        let app = on_page();
        let mut ui = UserInterface::build(app.view(), size, Cache::default(), &mut renderer);
        let center = iced::Point::new(size.width / 2.0, size.height / 2.0);
        let press = iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::ArrowRight),
            modified_key: Key::Named(Named::ArrowRight),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::ArrowRight),
            location: Location::Standard,
            modifiers: Modifiers::SHIFT,
            text: None,
            repeat: false,
        });
        let mut messages = Vec::new();
        let (_, statuses) = ui.update(
            &[
                iced::Event::Mouse(mouse::Event::CursorMoved { position: center }),
                iced::Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::SHIFT)),
                press,
            ],
            mouse::Cursor::Available(center),
            &mut renderer,
            &mut Null,
            &mut messages,
        );
        assert_eq!(statuses[2], Status::Ignored, "{messages:?}");
    }

    #[test]
    fn a_popover_keeps_the_slice() {
        let mut app = on_page();
        app.library.details_rating_open = true;
        let _ = app.update(AppMessage::KeyPressed(
            Key::Named(Named::ArrowRight),
            Modifiers::SHIFT,
            None,
        ));
        assert_eq!(app.library.slice, Slice::Library);
    }

    #[test]
    fn one_wheel_gesture_is_one_step() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let side = |x| ScrollDelta::Lines { x, y: 0.0 };
        let mut gesture = WheelGesture::default();
        assert_eq!(gesture.feed(side(-1.0), false, at(0)), Some(1));
        assert_eq!(gesture.feed(side(-1.0), false, at(60)), None, "still going");
        assert_eq!(gesture.feed(side(-1.0), false, at(120)), None);
        assert_eq!(
            gesture.feed(side(1.0), false, at(400)),
            Some(-1),
            "a new one"
        );
        // A high-resolution wheel or a touchpad adds up to a notch.
        let mut gesture = WheelGesture::default();
        let pixels = |x, y| ScrollDelta::Pixels { x, y };
        assert_eq!(gesture.feed(pixels(-10.0, 0.0), false, at(0)), None);
        assert_eq!(gesture.feed(pixels(-10.0, 0.0), false, at(10)), None);
        assert_eq!(gesture.feed(pixels(-10.0, 0.0), false, at(20)), Some(1));
        // A vertical scroll that drifts sideways never gets there.
        let mut gesture = WheelGesture::default();
        for tick in 0..50 {
            let drift = pixels(-6.0, if tick % 2 == 0 { -40.0 } else { -2.0 });
            let step = gesture.feed(drift, false, at(tick * 10));
            assert_eq!(step, None, "tick {tick}");
        }
        // With Shift the vertical wheel counts.
        let mut gesture = WheelGesture::default();
        assert_eq!(gesture.feed(pixels(0.0, -30.0), true, at(0)), Some(1));
    }

    #[test]
    fn slices_step_and_wrap_both_ways() {
        assert_eq!(Slice::Library.step(1), Slice::Discover);
        assert_eq!(Slice::All.step(1), Slice::Library, "wraps forward");
        assert_eq!(Slice::Library.step(-1), Slice::All, "wraps back");
        assert!(Slice::Library.forward_to(Slice::Discover));
        assert!(Slice::All.forward_to(Slice::Library));
        assert!(!Slice::Library.forward_to(Slice::All));
        assert!(!Slice::Discover.forward_to(Slice::Library));
    }

    #[test]
    fn since_reads_as_a_weekday_within_the_week() {
        let today = Date::parse("2026-11-07").unwrap();
        assert_eq!(since_label(today, today), "today");
        assert_eq!(since_label(today.add_days(-1), today), "yesterday");
        assert_eq!(since_label(today.add_days(-4), today), "Tuesday");
        assert_eq!(since_label(today.add_days(-9), today), "Oct 29");
    }
}
