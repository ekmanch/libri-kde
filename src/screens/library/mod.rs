//! The library: everything or one type, in a grid, a list or a text table,
//! narrowed by search, status, the Filter popover and the tag pickers.

mod entries;
pub mod menu;
pub mod music;
mod overview;
mod page;
pub(super) mod panel;
mod rail;
pub mod released;
mod reveal;
pub mod soon;
mod tags;
mod toolbar;

use std::collections::{BTreeSet, HashMap};

use iced::widget::{column, container, mouse_area, row};
use iced::{Element, Fill, Point};

pub use soon::{Slice, SliceSlide};
pub use tags::{all_tags_popover, long_group};

use super::entry;
use super::shell::shell;
use crate::app::{App, Message as AppMessage};
use crate::artwork::{Artwork, TrackList, Wants};
use crate::browse::{self, Decade, Filter, Row, Section, Sort};
use crate::lookup::TrackInfo;
use crate::model::{Date, Entry, EntryStatus, Library, MediaType, Series, TagCategory};
use crate::music::{FoundTrack, Song};
use crate::settings::Source;
use crate::tags::{PickerMessage, PickerState};
use crate::ui;

pub use panel::{
    CLOSE, Motion, OPEN, Panel, Shown, closes_drawer, drawer_face, drawer_state, narrow, panel,
    slide_drawer, spread, toggle_button,
};

/// The row of the Coming soon page the arrow keys and a click address.
pub use soon::row_key;

/// The search field's id, for Ctrl+K and Ctrl+F.
pub const SEARCH_ID: &str = "library-search";
/// The entry list's scroll area, for the type rail's jumps.
pub const LIST_ID: &str = "library-list";
/// Home's scroll area, to return to where it was after a page.
pub const HOME_ID: &str = "library-home";
/// How many tags can be pinned to the sidebar.
pub const MAX_PINS: usize = 8;
/// How many of the most used tags the sidebar and the Filter popover list.
pub const TOP_TAGS: usize = 6;

/// The three views, remembered per type, for several types and for All.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum View {
    #[default]
    Grid,
    List,
    Text,
}

/// Music's three tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MusicTab {
    #[default]
    Artists,
    Albums,
    Songs,
}

impl MusicTab {
    pub const ALL: [MusicTab; 3] = [MusicTab::Artists, MusicTab::Albums, MusicTab::Songs];

    pub fn index(self) -> usize {
        MusicTab::ALL
            .iter()
            .position(|tab| *tab == self)
            .unwrap_or(0)
    }

    /// The tab `by` steps on, wrapping.
    pub fn step(self, by: isize) -> MusicTab {
        let n = MusicTab::ALL.len() as isize;
        MusicTab::ALL[(self.index() as isize + by).rem_euclid(n) as usize]
    }
}

/// The sort of each of Music's tabs: every tab keeps its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MusicSorts {
    pub artists: Sort,
    pub albums: Sort,
    pub songs: Sort,
}

impl MusicSorts {
    pub fn get(self, tab: MusicTab) -> Sort {
        match tab {
            MusicTab::Artists => self.artists,
            MusicTab::Albums => self.albums,
            MusicTab::Songs => self.songs,
        }
    }

    /// Sets a tab's sort. The Artists tab has its four alone
    /// (`Sort::FOR_ARTISTS`: no order by artist, year or rating), and
    /// only it has the orders by count, so a tab given one it does not
    /// have is left as it was.
    pub fn set(&mut self, tab: MusicTab, sort: Sort) {
        match tab {
            MusicTab::Artists if !Sort::FOR_ARTISTS.contains(&sort) => {}
            MusicTab::Artists => self.artists = sort,
            _ if sort.by_count() => {}
            MusicTab::Albums => self.albums = sort,
            MusicTab::Songs => self.songs = sort,
        }
    }
}

/// Whether Music's Artists | Albums | Songs tabs are on screen: the Music
/// list itself, not an artist's page, a tag's page or Coming soon.
pub fn music_tabs_shown(state: &State) -> bool {
    state.single() == Some(MediaType::Music)
        && state.artist.is_none()
        && state.page.is_none()
        && !state.soon
        && !state.is_overview()
}

/// What a view choice is remembered for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewKey {
    All,
    Several,
    Type(MediaType),
    /// The Coming soon page.
    Soon,
}

/// The popovers the library opens; one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Popup {
    Filter,
    Sort,
    /// From the sidebar's "All tags".
    AllTags,
}

/// A page in the content pane, in place of the list: all of a show's
/// seasons or a season's episodes (decided 2026-10-24: the content pane,
/// with the inspector kept, not a drill-in inside it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    Seasons { id: String },
    Season { id: String, number: u32 },
}

/// A series open in the details pane, with nothing selected (decided
/// 2026-10-31: the pane, not a page over the list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSeries {
    pub media: MediaType,
    pub name: String,
    /// The part it was opened from ("All 43 volumes", or ‹ back from a
    /// part), marked and scrolled to.
    pub highlight: Option<String>,
}

/// The series a selected part was opened from, for the ‹ series name at
/// the top of its details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesBack {
    pub id: String,
    pub media: MediaType,
    pub name: String,
}

/// Which season's status menu is open: in the inspector, or on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonMenu {
    pub id: String,
    pub season: u32,
    pub in_page: bool,
}

/// A popover of the details pane (2026-11-07): the status menu, every tag
/// of the entry, the note editor for the entry named, or the full About.
/// One at a time, over its section; Esc, a click outside or its X closes
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetailsPop {
    Status,
    Tags,
    Note(String),
    About,
}

/// What the sidebar's TAGS section lists (a Settings choice in 1f).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarTags {
    #[default]
    Pinned,
    MostUsed,
}

/// Where the entry list is scrolled to, in px.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Scroll {
    pub offset: f32,
    pub viewport: f32,
    pub content: f32,
}

/// What the library shows, as the history remembers it: the types, the
/// status, the filter, the sort, the search, the music tab and the artist
/// page. Not the selection, the popovers or the scroll position.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    pub types: BTreeSet<MediaType>,
    pub status: Option<EntryStatus>,
    pub filter: Filter,
    pub sort: Sort,
    pub music_sorts: MusicSorts,
    pub query: String,
    pub music_tab: MusicTab,
    pub artist: Option<String>,
    pub page: Option<Page>,
    /// The Coming soon page.
    pub soon: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    /// The types shown, in type order; none is All.
    pub types: BTreeSet<MediaType>,
    pub status: Option<EntryStatus>,
    pub filter: Filter,
    /// The sort of every list but Music's, which has one per tab.
    pub sort: Sort,
    pub music_sorts: MusicSorts,
    pub query: String,
    pub views: HashMap<ViewKey, View>,
    /// The details panel unpinned (`false`), per view key like the view;
    /// a key not in it is pinned. Home always has the panel.
    pub panels: HashMap<ViewKey, bool>,
    /// Turns At a glance's "Pick something": "Another" moves it on.
    pub pick: u64,
    /// The selected entry's id.
    pub selected: Option<String>,
    /// The unpinned drawer sliding in or out.
    pub motion: Motion,
    pub popup: Option<Popup>,
    /// The tag picker dialog, opened from the Filter popover's "All tags…".
    pub picker: Option<PickerState>,
    pub all_tags_query: String,
    pub pins: Vec<String>,
    pub sidebar_tags: SidebarTags,
    /// Checkboxes on the sidebar's types (a Settings choice in 1f).
    pub type_boxes: bool,
    /// The details pane's rating picker.
    pub details_rating_open: bool,
    /// The details pane's open popover.
    pub details_pop: Option<DetailsPop>,
    /// The entry whose cover in details the pointer went over, so its
    /// sharper copy for the viewer is fetched while it stays selected.
    pub cover_warm: Option<String>,
    /// The details pane's note as typed in its popover, with its entry's
    /// id, until a pause in the typing, the popover closing or the pane
    /// moving on saves it.
    pub note_draft: Option<(String, String)>,
    /// The album track whose rating picker is open, by its row in the
    /// track list: a title can be listed twice (a single and its bonus
    /// version), and each row opens only its own picker.
    pub track_rating_open: Option<usize>,
    /// The discs opened or closed in the details, by album and disc: for
    /// this session only. A disc not in it is as it starts.
    pub discs_open: HashMap<(String, u32), bool>,
    pub music_tab: MusicTab,
    /// The artist whose page is open, within Music.
    pub artist: Option<String>,
    /// A page in the content pane, over the list.
    pub page: Option<Page>,
    /// A series in the details pane, while nothing is selected.
    pub series: Option<OpenSeries>,
    /// The series the selected part was picked from.
    pub series_back: Option<SeriesBack>,
    pub season_menu: Option<SeasonMenu>,
    /// The Series cover dialog, for a series of a type.
    pub cover_dialog: Option<(MediaType, String)>,
    pub scroll: Scroll,
    /// How far Home is scrolled, in px, to return to after a page.
    pub home_offset: f32,
    /// Where each group or section starts in the list, from its top, and
    /// how tall the list's visible part is.
    pub group_tops: Vec<f32>,
    pub viewport: f32,
    /// How tall the measured groups are together, for the type rail.
    pub groups_height: f32,
    /// How wide the list's scroll area is, for the rows of a grid.
    pub list_width: f32,
    /// The entry to bring into view once the list has measured its new
    /// width: a grid's cards move when the panel is pinned or unpinned,
    /// and where to is only known by the width.
    pub reveal_measured: Option<String>,
    /// The entry whose row or card has the keyboard focus, as its row
    /// last said: it is built wherever the list is scrolled.
    pub focused_row: Option<String>,
    /// The section last jumped to from the section rail, by its label:
    /// the rail marks it while the list rests where the jump left it.
    pub rail_pick: Option<String>,
    /// The mouse button is held on the section rail: the bubble shows.
    pub rail_drag: bool,
    /// `LIBRI_LONG_LISTS=1`: section headers and the rail on every list,
    /// to look at them with the small fixture.
    pub force_long: bool,
    /// The Coming soon page (decided 2026-11-07) is open, on `slice`.
    pub soon: bool,
    pub slice: Slice,
    /// The wheel events towards the next slice or music tab switch.
    pub wheel: soon::WheelGesture,
    /// The type chips picked, per slice.
    pub slice_types: HashMap<Slice, BTreeSet<MediaType>>,
    /// Where each slice's list was scrolled to, in px.
    pub slice_scroll: HashMap<Slice, f32>,
    /// "Hidden · N ›" was pressed: the hidden items show as a last group.
    pub show_hidden: bool,
    /// The Discover item open in the panel, by its key.
    pub found: Option<String>,
    /// The list sliding to another slice.
    pub slide: Option<SliceSlide>,
    /// The list on its way to another of Music's tabs, the same way.
    pub tab_slide: Option<SliceSlide>,
    /// The list on show was scrolled during a slide, since the slide's
    /// last frame: the view after it builds the rows a screen either
    /// side of the view, as at rest, not the row either side a slide's
    /// frames make do with, so the scroll's next step finds its rows
    /// there. The next frame of the slide takes it back.
    pub slide_scrolled: bool,
    /// The tab switch on its way came from a gesture or Shift+arrow, so
    /// the list slides to it; a click on a segment swaps at once.
    pub tab_step: bool,
    /// Where each of Music's tabs was left scrolled.
    pub tab_scroll: HashMap<MusicTab, f32>,
    /// How each of Music's tabs and each slice of Coming soon last said
    /// it was scrolled (offset, viewport and content), to tell which of
    /// its covers are on screen while another one is on show
    /// (`kept`). A list never scrolled is at the top.
    pub tab_seen: HashMap<MusicTab, Scroll>,
    pub slice_seen: HashMap<Slice, Scroll>,
    /// The type panel's Coming soon popover is open.
    pub type_pop: bool,
    /// The right-click menu, open on a title, a series or an artist.
    pub menu: Option<menu::Menu>,
    /// Where the right button last went down, in the window: a menu
    /// opens there.
    pub pointer: Point,
    /// The movies listed by another date than their `released` (Settings
    /// › Movies › Release dates), which the app keeps up to date.
    pub picked: crate::movie_dates::Picked,
    /// The later parts of seasons still to come and the keys Not
    /// interested hides, for the lists of what is coming; the app keeps
    /// them up to date too.
    pub coming: crate::upcoming::Coming,
    /// Home's Just released: Show on Home, the drill-in and the row
    /// under the pointer.
    pub released: released::State,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// A click on a sidebar type: shows only that type, or All.
    ShowType(Option<MediaType>),
    /// Ctrl+click, a type checkbox or a Filter chip: adds or removes it.
    ToggleType(MediaType),
    /// An overview list's "See all".
    SeeAll(Section),
    /// The pinned panel's "See all" with nothing selected: the type's
    /// upcoming titles, or the ones in progress, keeping the type.
    GlanceSeeAll(Section),
    /// A sidebar tag: filters by it alone, or clears it when it is the only
    /// tag picked.
    PickTag(String),
    Status(Option<EntryStatus>),
    Search(String),
    /// A key typed in the window with no field active: a new search
    /// with this text, and the cursor to the search field (the app).
    Typed(String),
    /// The search field's ✕: the text is cleared and the cursor stays in
    /// the field. The tags and the other filters stay as they are.
    ClearSearch,
    /// Esc went to a text field, which let go of the cursor: in the
    /// search field with text in it, that clears the text.
    EscapeInField,
    /// "+N more" after the tags a search suggests: Filter by tags,
    /// searching for the same text.
    MoreTags,
    SetView(View),
    /// Selects an entry, or deselects it when it is selected.
    Select(String),
    /// The panel button by the view switch, the drawer's pin or Ctrl+I:
    /// pins or unpins the details panel for this view.
    TogglePanel,
    /// The drawer's ✕ or a click on the list's empty space: nothing
    /// selected, the drawer gone.
    ClosePanel,
    /// At a glance's "Another": a different pick from Want.
    AnotherPick,
    Toggle(Popup),
    ClosePopup,
    Sort(Sort),
    ToggleDecade(Decade),
    /// A tag, as a category for a tag in several (`None` toggles it by
    /// name, which matches whatever category it has on an entry).
    ToggleTag(String, Option<TagCategory>),
    PickRating(u8),
    ClearRating,
    ToggleSeasonal,
    ClearNotReleased,
    ClearRecent,
    /// The Filter popover's Reset: the filter, not the status.
    ResetFilter,
    /// Clear all: the filter and the status.
    ClearAll,
    OpenPicker,
    ClosePicker,
    Picker(PickerMessage),
    ClearTags,
    AllTagsSearch(String),
    /// A tag in the All tags popover: filters by it alone, as the category
    /// it was listed under when it is in several.
    PickFromAllTags(String, Option<TagCategory>),
    TogglePin(String),
    UnpinAll,
    /// Opens the Add entry dialog.
    Add,
    MusicTab(MusicTab),
    OpenArtist(String),
    CloseArtist,
    Scrolled(Scroll),
    GroupsMeasured(ui::Measure),
    /// The keyboard focus came to the row or card of this entry, or left
    /// it (`ui::focus::Watched`).
    RowFocus(String, bool),
    /// A press or drag on the type rail: the app scrolls the list to
    /// this offset, in px.
    ScrollList(f32),
    /// A label of the section rail, by a press, the held button moving
    /// onto it (`held`) or Enter: the app scrolls the list to `offset`.
    JumpToSection {
        label: String,
        offset: f32,
        held: bool,
    },
    /// The button let go after a press on the section rail.
    RailReleased,
    OpenPage(Page),
    ClosePage,
    /// A series row, or an entry's "All N volumes" with that entry to
    /// mark: the series in the details pane. A second click on its row
    /// closes it.
    OpenSeries(OpenSeries),
    /// A part in the series pane: its details, with ‹ back to the series.
    OpenSeriesPart(String),
    /// The ‹ series name above a part's details.
    BackToSeries,
    /// Home scrolled to this offset.
    HomeScrolled(f32),
    // Home's Just released (decided 2026-12-05).
    /// "See all N ›": the panel drills in to the whole list (the app
    /// times the slide).
    ReleasedAll,
    /// ‹ over the whole list: back to the panel.
    ReleasedBack,
    /// The pointer came over the row with this item key, or left it.
    ReleasedHover(String),
    ReleasedLeave(String),
    /// The mouse really moved after a slide: the rows show their × again.
    ReleasedMoved,
    /// The whole list scrolled to this offset.
    ReleasedScrolled(f32),
    /// × on a row, the menu's Dismiss, or Dismiss all: these item keys
    /// leave `just_released` (the app writes the settings).
    ReleasedDismiss(Vec<String>),
    SeasonMenu(Option<SeasonMenu>),
    OpenSeriesCover(MediaType, String),
    CloseSeriesCover,
    /// A part in the Series cover dialog: its cover stands for the series.
    PickSeriesCover(String),
    // The Coming soon page (decided 2026-11-07).
    /// The sidebar's Coming soon row: the page on the slice it was left on.
    ShowSoon,
    /// A segment of the page's Library | Discover | All control.
    SoonSlice(Slice),
    /// Shift+← and Shift+→ (rebindable), or the wheel: the slice before or
    /// after, wrapping.
    SoonStep(isize),
    /// A wheel event anywhere on the Coming soon page or on Music's tabs,
    /// side-scroll or not.
    Wheel(iced::mouse::ScrollDelta),
    /// A type chip: only that type (a second click on the only one
    /// clears), or with Ctrl adds or removes it.
    SoonType(MediaType),
    SoonToggleType(MediaType),
    /// "All types".
    SoonAllTypes,
    /// A Discover row: its preview in the panel, or closed when it is open.
    SelectFound(String),
    /// A row of the panel's New in Discover: the Discover slice with that
    /// item open.
    OpenFound(String),
    /// "+ Add" or "Add to library": the Add dialog prefilled from the item
    /// (a season goes straight onto its show as Want).
    AddFound(String),
    /// "Not interested": the item joins the hidden list.
    HideFound(String),
    /// "Restore": the item leaves the hidden list.
    RestoreFound(String),
    /// "Hide from Coming soon" on a wanted title that is out, by its
    /// row's key: gone from Coming soon and Home, still Want.
    HideReleased(String),
    /// "Hidden · N ›" at the bottom of Discover and All.
    ShowHidden,
    /// The type panel's Coming soon › See all: the popover over the panel.
    OpenTypePop,
    CloseTypePop,
    /// A row in the popover: its entry's details, the popover closed.
    PickFromTypePop(String),
    /// The popover's "Open Coming soon ›": the page on Library, narrowed
    /// to the panel's types.
    OpenSoonForTypes,
    // The right-click menu (mockup revision of 2026-11-17).
    /// The right button went down here, in the window.
    Pointer(Point),
    /// A right-click on a title, a series or an artist: its menu, at
    /// the pointer.
    OpenMenu(menu::Target),
    /// The Menu key or Shift+F10: the menu at this point, or at a fixed
    /// spot when the title's row is not on screen.
    OpenMenuAt(menu::Target, Option<Point>),
    /// A row with a submenu: opens it, or closes it when it is open.
    MenuSub(menu::Sub),
    /// The pointer came over a row whose submenu opens without a click.
    MenuHover(menu::Sub),
    /// Esc or a click outside the menu.
    CloseMenu,
    /// An item of the menu.
    Menu(menu::Action),
}

/// How many of a long list's covers are asked for at a time: the ones
/// scrolled to and about a screen either side; the rest follow as the
/// list scrolls.
const COVERS_AT_A_TIME: usize = 80;

/// The positions of a list of `count` covers to ask for, scrolled as
/// `scroll` says: the ones on screen first, then the next screen down,
/// then the one above, at most `COVERS_AT_A_TIME`. The rows are spread
/// evenly over the content's height, close enough with the section
/// headers since a screen's worth either side is asked for too. Before
/// the list has said how it is scrolled, it is at the top.
fn covers_on_screen(count: usize, scroll: Scroll) -> Vec<usize> {
    if count == 0 {
        return Vec::new();
    }
    let (first, last) = if scroll.content > 0.0 && scroll.viewport > 0.0 {
        let at = |y: f32| ((y / scroll.content).clamp(0.0, 1.0) * count as f32) as usize;
        let first = at(scroll.offset).min(count - 1);
        let last = at(scroll.offset + scroll.viewport).clamp(first + 1, count);
        (first, last)
    } else {
        (0, count.min(COVERS_AT_A_TIME))
    };
    let screen = (last - first).max(1);
    let below = last..(last + screen).min(count);
    let above = first.saturating_sub(screen)..first;
    (first..last)
        .chain(below)
        .chain(above.rev())
        .take(COVERS_AT_A_TIME)
        .collect()
}

/// What the library draws from the lookups now: the inspector's entry,
/// a page's episodes or series, and the covers or photos of the list on
/// show in a grid or list view (a text view fetches nothing).
pub fn wanted(app: &App, wants: &mut Wants) {
    let library = app.repo.library();
    let state = &app.library;
    if let Some(id) = &state.selected {
        super::details_wants(app, id, wants);
    }
    match &state.page {
        Some(Page::Season { id, number }) => {
            wants.episodes.push((id.clone(), *number));
            return;
        }
        Some(Page::Seasons { .. }) => return,
        None => {}
    }
    if let Some(open) = state.series.as_ref().filter(|_| state.selected.is_none()) {
        let parts = crate::series::entries_in(library, open.media, &open.name);
        if let Some(first) = parts.first() {
            wants.series.push(first.id.clone());
        }
        if let Some(lead) = crate::series::cover_entry(&parts) {
            wants.covers.push(lead.id.clone());
        }
    }
    if let Some((media, name)) = &state.cover_dialog {
        let parts = crate::series::entries_in(library, *media, name);
        wants.covers.extend(parts.iter().map(|e| e.id.clone()));
    }
    let view = state.view_mode();
    if state.soon {
        soon::wanted(app, wants);
        return;
    }
    if state.is_overview() {
        overview::wanted(app, view, wants);
        return;
    }
    // A search under Songs: the track lists of every album it may find
    // a track on. `Artwork` fetches the ones not on this computer a few
    // at a time.
    if state.songs_tab_shown() && !browse::search_words(&state.query).is_empty() {
        let listing = listed(app, state);
        let albums = listing.shown.iter().filter(|e| crate::music::is_album(e));
        wants.tracks.extend(albums.map(|album| album.id.clone()));
    }
    if view == View::Text {
        return;
    }
    // The glance's covers, while the pinned panel shows it.
    if !state.pane_open() && panel(app) == Panel::Pinned {
        let listing = listed(app, state);
        wants.covers.extend(panel::glance_covers(app, &listing));
    }
    list_covers(app, state, state.scroll, COVERS_AT_A_TIME, wants);
}

/// The covers or photos of the list `state` shows, scrolled as `scroll`
/// says: the ones on screen first, at most `limit`. `state` is the
/// library's own, or a copy on another of Music's tabs.
fn list_covers(app: &App, state: &State, scroll: Scroll, limit: usize, wants: &mut Wants) {
    let library = app.repo.library();
    if state.single() == Some(MediaType::Music)
        && state.artist.is_none()
        && state.music_tab == MusicTab::Artists
    {
        let listing = listed(app, state);
        let artists = crate::music::artists(&listing.shown, state.current_sort());
        for i in covers_on_screen(artists.len(), scroll)
            .into_iter()
            .take(limit)
        {
            music::want_artist(app, artists[i].name, wants);
        }
        return;
    }
    // The Songs tab's as `State::cover_order` has them: a cover per tile.
    if state.songs_tab_shown() {
        let songs = songs(app, state, &listed(app, state).shown);
        let on_screen = covers_on_screen(songs.len(), scroll);
        let covers = on_screen.into_iter().take(limit);
        wants
            .covers
            .extend(covers.map(|i| songs[i].entry().id.clone()));
        return;
    }
    let order = state.cover_order_of(&listed(app, state), library, app.today, &app.artwork);
    wants.covers.extend(
        covers_on_screen(order.len(), scroll)
            .into_iter()
            .take(limit)
            .map(|i| order[i].clone()),
    );
}

/// The covers Home shows when it is come back to, to keep decoded while
/// another page is on show; none while Home is not on show itself, which
/// is when they are known.
pub fn home(app: &App) -> Option<Wants> {
    let state = &app.library;
    if state.page.is_some() || !state.is_overview() {
        return None;
    }
    let mut wants = Wants::default();
    overview::kept(app, state.view_mode(), &mut wants);
    Some(wants)
}

/// The pictures to keep decoded for the list on show (`keep`), as covers
/// and images: what is on screen with a screen either side, so scrolling
/// finds them ready. A text view and a page keep nothing, and Home's are
/// kept wherever the app is (`home`).
pub fn kept(app: &App, wants: &mut Wants) {
    let state = &app.library;
    if state.page.is_some() || state.is_overview() || state.view_mode() == View::Text {
        return;
    }
    // A list just come on show has not said its size yet: until it does
    // it is as it was last seen, so the same covers are kept on show as
    // were beside it, and a switch has nothing to load.
    let scroll = |seen: Option<&Scroll>| match seen {
        Some(seen) if state.scroll.content <= 0.0 => Scroll {
            offset: state.scroll.offset,
            ..*seen
        },
        _ => state.scroll,
    };
    if state.soon {
        let lists = soon::Lists::of(app);
        let scroll = scroll(state.slice_seen.get(&state.slice));
        soon::slice_covers(app, &lists, state.slice, scroll, COVERS_AT_A_TIME, wants);
    } else if music_tabs_shown(state) {
        let scroll = scroll(state.tab_seen.get(&state.music_tab));
        list_covers(app, state, scroll, COVERS_AT_A_TIME, wants);
    } else {
        list_covers(app, state, state.scroll, COVERS_AT_A_TIME, wants);
    }
}

/// The pictures of the lists beside the one on show, to keep decoded too:
/// Music's other tabs and Coming soon's other slices, each where it was
/// left, so a side-scroll to one finds its covers ready. They are asked
/// for when the page opens, before the first switch, and as many as for
/// the list on show, so a list that comes back has nothing to load.
pub fn kept_beside(app: &App, wants: &mut Wants) {
    let state = &app.library;
    if state.page.is_some() || state.view_mode() == View::Text {
        return;
    }
    if state.soon {
        let lists = soon::Lists::of(app);
        for slice in Slice::ALL.into_iter().filter(|s| *s != state.slice) {
            let seen = Scroll {
                offset: state.slice_scroll.get(&slice).copied().unwrap_or(0.0),
                ..state.slice_seen.get(&slice).copied().unwrap_or_default()
            };
            soon::slice_covers(app, &lists, slice, seen, COVERS_AT_A_TIME, wants);
        }
    } else if music_tabs_shown(state) {
        for tab in MusicTab::ALL.into_iter().filter(|t| *t != state.music_tab) {
            let mut beside = state.clone();
            beside.music_tab = tab;
            let seen = Scroll {
                offset: state.tab_scroll.get(&tab).copied().unwrap_or(0.0),
                ..state.tab_seen.get(&tab).copied().unwrap_or_default()
            };
            list_covers(app, &beside, seen, COVERS_AT_A_TIME, wants);
        }
    }
}

impl Message {
    /// Whether the message shows the library, from the sidebar or the All
    /// tags popover on another screen.
    pub fn shows_library(&self) -> bool {
        matches!(
            self,
            Message::ShowType(_)
                | Message::ToggleType(_)
                | Message::PickTag(_)
                | Message::PickFromAllTags(..)
                | Message::ShowSoon
        )
    }
}

impl State {
    /// Where the library is, for the history.
    pub fn place(&self) -> Place {
        Place {
            types: self.types.clone(),
            status: self.status,
            filter: self.filter.clone(),
            sort: self.sort,
            music_sorts: self.music_sorts,
            query: self.query.clone(),
            music_tab: self.music_tab,
            artist: self.artist.clone(),
            page: self.page.clone(),
            soon: self.soon,
        }
    }

    /// Returns to `place` (Back or Forward): the selection and the
    /// popovers close, the pins and the views stay.
    pub fn go_to(&mut self, place: Place) {
        if place != self.place() {
            self.list_changed();
        }
        let (artist, left) = (self.artist.is_some(), self.scroll.offset);
        self.types = place.types;
        self.status = place.status;
        self.filter = place.filter;
        self.sort = place.sort;
        self.music_sorts = place.music_sorts;
        self.query = place.query;
        self.music_tab = place.music_tab;
        self.artist = place.artist;
        self.page = place.page;
        self.soon = place.soon;
        self.show_hidden = false;
        self.type_pop = false;
        self.deselect();
        self.popup = None;
        self.picker = None;
        self.season_menu = None;
        self.cover_dialog = None;
        self.menu = None;
        self.artist_turned(artist, left);
    }

    pub fn update(&mut self, message: Message) {
        let before = self.place();
        let (artist, left) = (self.artist.is_some(), self.scroll.offset);
        self.handle(message);
        self.artist_turned(artist, left);
        // Another list: its size is not known until it reports it, and a
        // list that fits on screen never does (iced reports a scroll area
        // only when it scrolls), so the covers asked for would follow the
        // last list's size. The offset stays for Back to restore.
        if self.place() != before {
            self.list_changed();
        }
    }

    /// An artist's page opening or closing (`open` and `left`: whether one
    /// was open before, and where the list was scrolled): the page starts
    /// at the top, and the tab it came from is back where it was left, as
    /// after a switch of tab. The page is a scroll area of its own, so
    /// `App::update` scrolls the new one there.
    fn artist_turned(&mut self, open: bool, left: f32) {
        if open == self.artist.is_some() {
            return;
        }
        if open {
            if music_tabs_shown(self) {
                self.scroll.offset = self.tab_scroll.get(&self.music_tab).copied().unwrap_or(0.0);
            }
        } else {
            self.tab_scroll.insert(self.music_tab, left);
            self.scroll.offset = 0.0;
        }
    }

    /// Forgets the list's measured size, which the new list reports when
    /// it scrolls.
    fn list_changed(&mut self) {
        self.scroll.viewport = 0.0;
        self.scroll.content = 0.0;
    }

    fn handle(&mut self, message: Message) {
        // The rail's bubble is there while the button is held on it:
        // anything but the list following along ends it, should the
        // release never arrive.
        if !matches!(
            message,
            Message::JumpToSection { .. }
                | Message::Scrolled(_)
                | Message::GroupsMeasured(_)
                | Message::RowFocus(..)
        ) {
            self.rail_drag = false;
        }
        // The menu is over the list: anything the list does but follow
        // along closes it.
        if !matches!(
            message,
            Message::Pointer(_)
                | Message::OpenMenu(_)
                | Message::OpenMenuAt(..)
                | Message::MenuSub(_)
                | Message::MenuHover(_)
                | Message::Scrolled(_)
                | Message::HomeScrolled(_)
                | Message::GroupsMeasured(_)
                | Message::RowFocus(..)
                | Message::Wheel(_)
                | Message::RailReleased
                | Message::ReleasedHover(_)
                | Message::ReleasedLeave(_)
                | Message::ReleasedMoved
                | Message::ReleasedScrolled(_)
        ) {
            self.menu = None;
        }
        match message {
            Message::ShowType(media) => {
                self.leave_soon();
                self.types = media.into_iter().collect();
                self.artist = None;
                self.status = None;
                self.deselect();
                self.popup = None;
                self.page = None;
            }
            Message::ToggleType(media) => {
                self.leave_soon();
                if !self.types.remove(&media) {
                    self.types.insert(media);
                }
                self.deselect();
                self.page = None;
            }
            // Home's Coming soon › See all opens the page on Library, every
            // type; the other lists narrow Home.
            Message::SeeAll(Section::ComingSoon) => {
                self.open_soon(Slice::Library, BTreeSet::new());
            }
            Message::SeeAll(section) => {
                self.leave_soon();
                self.types.clear();
                self.deselect();
                self.page = None;
                match section {
                    Section::InProgress => self.status = Some(EntryStatus::InProgress),
                    Section::ComingSoon => {}
                    Section::RecentlyAdded => {
                        self.filter.recent = true;
                        self.sort = Sort::NewestAdded;
                    }
                    Section::TopRated => {
                        self.filter.rating = Some((browse::TOP_RATED, 10));
                        self.sort = Sort::RatingHighest;
                    }
                }
            }
            // The type panel's Coming soon › See all opens the popover over
            // the panel, not the page.
            Message::GlanceSeeAll(Section::ComingSoon) | Message::OpenTypePop => {
                self.close_popovers();
                self.type_pop = true;
            }
            Message::GlanceSeeAll(_) => {
                self.leave_soon();
                self.deselect();
                self.page = None;
                self.status = Some(EntryStatus::InProgress);
            }
            Message::CloseTypePop => self.type_pop = false,
            Message::PickFromTypePop(id) => {
                self.type_pop = false;
                self.update(Message::Select(id));
            }
            Message::OpenSoonForTypes => {
                let types = self.types.clone();
                self.open_soon(Slice::Library, types);
            }
            Message::ShowSoon => {
                let types = self
                    .slice_types
                    .get(&self.slice)
                    .cloned()
                    .unwrap_or_default();
                let slice = self.slice;
                self.open_soon(slice, types);
            }
            Message::SoonSlice(slice) => {
                if slice != self.slice {
                    self.slice_scroll.insert(self.slice, self.scroll.offset);
                    if self.slice == Slice::Discover {
                        self.found = None;
                    }
                    self.slice = slice;
                    self.show_hidden = false;
                    self.rail_pick = None;
                    self.scroll.offset = self.slice_scroll.get(&slice).copied().unwrap_or(0.0);
                }
            }
            Message::SoonStep(by) => {
                let next = self.slice.step(by);
                self.update(Message::SoonSlice(next));
            }
            Message::SoonType(media) => {
                let picked = self.slice_types.entry(self.slice).or_default();
                if picked.len() == 1 && picked.contains(&media) {
                    picked.clear();
                } else {
                    *picked = BTreeSet::from([media]);
                }
                self.rail_pick = None;
            }
            Message::SoonToggleType(media) => {
                let picked = self.slice_types.entry(self.slice).or_default();
                if !picked.remove(&media) {
                    picked.insert(media);
                }
                self.rail_pick = None;
            }
            Message::SoonAllTypes => {
                self.slice_types.remove(&self.slice);
                self.rail_pick = None;
            }
            Message::SelectFound(key) => {
                self.selected = None;
                self.series = None;
                self.series_back = None;
                self.close_popovers();
                self.found = if self.found.as_deref() == Some(key.as_str()) {
                    None
                } else {
                    Some(key)
                };
            }
            Message::OpenFound(key) => {
                self.update(Message::SoonSlice(Slice::Discover));
                self.update(Message::SelectFound(key));
            }
            Message::HideFound(key) => {
                if self.found.as_deref() == Some(key.as_str()) {
                    self.found = None;
                }
            }
            // The app does the work; the page just redraws.
            Message::AddFound(_)
            | Message::RestoreFound(_)
            | Message::HideReleased(_)
            | Message::Wheel(_) => {}
            Message::ShowHidden => self.show_hidden = true,
            Message::PickTag(tag) => {
                self.leave_soon();
                self.page = None;
                self.filter.tag_categories.clear();
                self.filter.tags = if self.filter.tags == [tag.as_str()] {
                    Vec::new()
                } else {
                    vec![tag]
                };
                self.deselect();
            }
            Message::Status(status) => {
                self.leave_soon();
                self.status = status;
                self.deselect();
            }
            Message::Search(query) | Message::Typed(query) => self.query = query,
            Message::ClearSearch => self.query.clear(),
            // The app clears the search when the field had the cursor.
            Message::EscapeInField | Message::Menu(_) | Message::CloseMenu => {}
            Message::MoreTags => {
                self.close_popovers();
                self.picker = Some(PickerState {
                    query: browse::search_needle(&self.query),
                    ..PickerState::default()
                });
            }
            Message::Pointer(point) => self.pointer = point,
            Message::OpenMenu(target) => self.open_menu(target, self.pointer),
            Message::OpenMenuAt(target, at) => {
                self.open_menu(target, at.unwrap_or(menu::KEY_POINT));
            }
            Message::MenuSub(sub) => {
                if let Some(menu) = &mut self.menu {
                    menu.sub = if menu.sub == Some(sub) {
                        None
                    } else {
                        Some(sub)
                    };
                }
            }
            Message::MenuHover(sub) => {
                if let Some(menu) = &mut self.menu {
                    menu.sub = Some(sub);
                }
            }
            Message::SetView(view) => {
                self.views.insert(self.view_key(), view);
            }
            Message::TogglePanel => {
                let pinned = self.pinned();
                self.panels.insert(self.view_key(), !pinned);
            }
            Message::ClosePanel => {
                self.deselect();
                self.close_popovers();
            }
            Message::AnotherPick => self.pick = self.pick.wrapping_add(1),
            Message::Select(id) => {
                self.series = None;
                self.found = None;
                self.type_pop = false;
                self.details_rating_open = false;
                self.details_pop = None;
                self.track_rating_open = None;
                self.season_menu = None;
                self.selected = if self.selected.as_deref() == Some(id.as_str()) {
                    None
                } else {
                    Some(id)
                };
            }
            Message::Toggle(popup) => {
                self.popup = if self.popup == Some(popup) {
                    None
                } else {
                    Some(popup)
                };
            }
            Message::ClosePopup => self.popup = None,
            Message::Sort(sort) => {
                if self.single() == Some(MediaType::Music) {
                    self.music_sorts.set(self.music_tab, sort);
                } else if sort != Sort::ArtistAz && !sort.by_count() {
                    self.sort = sort;
                }
                self.popup = None;
            }
            Message::ToggleDecade(decade) => self.filter.toggle_decade(decade),
            Message::ToggleTag(tag, category) => self.filter.toggle_tag(&tag, category),
            Message::PickRating(n) => self.filter.pick_rating(n),
            Message::ClearRating => self.filter.rating = None,
            Message::ToggleSeasonal => self.filter.include_seasonal = !self.filter.include_seasonal,
            Message::ClearNotReleased => self.filter.not_released = false,
            Message::ClearRecent => self.filter.recent = false,
            Message::ResetFilter => {
                self.filter = Filter::default();
                self.clear_several_types();
            }
            Message::ClearAll => {
                self.filter = Filter::default();
                self.status = None;
                self.clear_several_types();
            }
            Message::OpenPicker => {
                self.close_popovers();
                self.picker = Some(PickerState::default());
            }
            Message::ClosePicker => self.picker = None,
            Message::Picker(message) => {
                if let Some(picker) = &mut self.picker {
                    picker.update(&message);
                }
                if let PickerMessage::Toggle(tag, category) = message {
                    self.filter.toggle_tag(&tag, category);
                }
            }
            Message::ClearTags => {
                self.filter.tags.clear();
                self.filter.tag_categories.clear();
            }
            Message::AllTagsSearch(query) => self.all_tags_query = query,
            Message::PickFromAllTags(tag, category) => {
                self.leave_soon();
                self.filter.tags.clear();
                self.filter.tag_categories.clear();
                self.filter.toggle_tag(&tag, category);
                self.deselect();
                self.popup = None;
                self.all_tags_query.clear();
            }
            Message::TogglePin(tag) => match self.pins.iter().position(|t| *t == tag) {
                Some(at) => {
                    self.pins.remove(at);
                }
                None if self.pins.len() < MAX_PINS => self.pins.push(tag),
                None => {}
            },
            Message::UnpinAll => self.pins.clear(),
            Message::Add | Message::PickSeriesCover(_) | Message::RailReleased => {}
            // Where the type rail sends the list, so its rows are built
            // there before the list reports back.
            Message::ScrollList(offset) => self.scroll.offset = self.resting(offset),
            Message::JumpToSection {
                label,
                offset,
                held,
            } => {
                self.rail_pick = Some(label);
                self.rail_drag = held;
                // Where the list will rest, so the rail marks the section
                // before the list reports back.
                self.scroll.offset = self.resting(offset);
            }
            Message::OpenPage(page) => {
                // A page keeps the entry it was opened from selected.
                self.close_popovers();
                self.page = Some(page);
            }
            Message::ClosePage => {
                self.page = None;
                self.season_menu = None;
                self.cover_dialog = None;
            }
            Message::OpenSeries(open) => {
                self.close_popovers();
                let showing = |name: &str| Series::same(name, &open.name);
                let again = open.highlight.is_none()
                    && (self.series.as_ref().is_some_and(|s| showing(&s.name))
                        || self.back_series().is_some_and(|b| showing(&b.name)));
                self.deselect();
                if !again {
                    self.series = Some(open);
                }
            }
            Message::OpenSeriesPart(id) => {
                if let Some(open) = self.series.take() {
                    self.close_popovers();
                    self.series_back = Some(SeriesBack {
                        id: id.clone(),
                        media: open.media,
                        name: open.name,
                    });
                    self.selected = Some(id);
                }
            }
            Message::BackToSeries => {
                if let Some(back) = self.back_series().cloned() {
                    self.deselect();
                    self.close_popovers();
                    self.series = Some(OpenSeries {
                        media: back.media,
                        name: back.name,
                        highlight: Some(back.id),
                    });
                }
            }
            Message::HomeScrolled(offset) => self.home_offset = offset,
            // The app starts the slides and writes the settings.
            Message::ReleasedAll | Message::ReleasedBack | Message::ReleasedDismiss(_) => {}
            Message::ReleasedHover(key) => self.released.hover = Some(key),
            Message::ReleasedLeave(key) => {
                if self.released.hover.as_deref() == Some(key.as_str()) {
                    self.released.hover = None;
                }
            }
            Message::ReleasedMoved => self.released.moved = true,
            Message::ReleasedScrolled(offset) => self.released.offset = offset,
            Message::SeasonMenu(menu) => self.season_menu = menu,
            Message::OpenSeriesCover(media, name) => self.cover_dialog = Some((media, name)),
            Message::CloseSeriesCover => self.cover_dialog = None,
            Message::Scrolled(scroll) => {
                // The list scrolled while it slides sideways: its next
                // view builds a screen either side again (`entries::Span`).
                let sliding = self.slide.is_some() || self.tab_slide.is_some();
                if sliding && (scroll.offset - self.scroll.offset).abs() > 0.5 {
                    self.slide_scrolled = true;
                }
                self.scroll = scroll;
                if self.soon {
                    self.slice_seen.insert(self.slice, scroll);
                } else if music_tabs_shown(self) {
                    self.tab_seen.insert(self.music_tab, scroll);
                }
            }
            Message::MusicTab(tab) => {
                self.leave_soon();
                // Each tab keeps its own place, as Coming soon's slices do.
                if tab != self.music_tab && music_tabs_shown(self) {
                    self.tab_scroll.insert(self.music_tab, self.scroll.offset);
                    self.rail_pick = None;
                    self.scroll.offset = self.tab_scroll.get(&tab).copied().unwrap_or(0.0);
                }
                self.music_tab = tab;
                self.artist = None;
            }
            Message::OpenArtist(name) => {
                self.leave_soon();
                self.artist = Some(name);
                self.deselect();
            }
            Message::CloseArtist => self.artist = None,
            Message::RowFocus(id, true) => self.focused_row = Some(id),
            Message::RowFocus(id, false) => {
                if self.focused_row.as_deref() == Some(id.as_str()) {
                    self.focused_row = None;
                }
            }
            Message::GroupsMeasured(measure) => {
                self.group_tops = measure.tops;
                self.groups_height = measure.height;
                self.viewport = measure.viewport;
                self.list_width = measure.width;
            }
        }
    }

    /// The menu for `target` at `at`, with every popover closed.
    fn open_menu(&mut self, target: menu::Target, at: Point) {
        self.close_popovers();
        self.type_pop = false;
        self.menu = Some(menu::Menu {
            target,
            at,
            sub: None,
        });
    }

    /// Whether the right-click menu is open on the found title `key`.
    pub fn menu_on_found(&self, key: &str) -> bool {
        matches!(&self.menu, Some(menu::Menu { target: menu::Target::Found(on), .. }) if on == key)
    }

    /// Whether the right-click menu is open on the entry `id`, which is
    /// marked like a selected one meanwhile.
    pub fn menu_on_entry(&self, id: &str) -> bool {
        matches!(&self.menu, Some(menu::Menu { target: menu::Target::Entry(on), .. }) if on == id)
    }

    /// Whether the right-click menu is open on the plan page's row of
    /// the entry `id`, which keeps the hover fill meanwhile.
    pub fn menu_on_plan_row(&self, id: &str) -> bool {
        matches!(&self.menu, Some(menu::Menu { target: menu::Target::PlanRow { entry, .. }, .. }) if entry == id)
    }

    /// Whether the right-click menu is open on the Coming soon row with
    /// this key: a later part's, or a title's that is out.
    pub fn menu_on_coming(&self, key: &str) -> bool {
        matches!(
            &self.menu,
            Some(menu::Menu { target: menu::Target::Part(on) | menu::Target::Out(on), .. })
                if on == key
        )
    }

    /// Whether the right-click menu is open on the plan `id`.
    pub fn menu_on_plan(&self, id: &str) -> bool {
        matches!(&self.menu, Some(menu::Menu { target: menu::Target::Plan(on), .. }) if on == id)
    }

    /// Whether the right-click menu is open on the Just released row
    /// with this item key.
    pub fn menu_on_released(&self, key: &str) -> bool {
        matches!(&self.menu, Some(menu::Menu { target: menu::Target::Released(on), .. }) if on == key)
    }

    /// Whether the right-click menu is open on the artist `name`.
    pub fn menu_on_artist(&self, name: &str) -> bool {
        matches!(&self.menu, Some(menu::Menu { target: menu::Target::Artist(on), .. }) if on == name)
    }

    /// Whether the right-click menu is open on the series `name`.
    pub fn menu_on_series(&self, media: MediaType, name: &str) -> bool {
        matches!(
            &self.menu,
            Some(menu::Menu { target: menu::Target::Series { media: on, name: named }, .. })
                if *on == media && Series::same(named, name)
        )
    }

    /// Esc: the right-click menu first, then the tag picker, then a
    /// popover. False when nothing was open.
    pub fn dismiss_top(&mut self) -> bool {
        if self.menu.take().is_some() {
            return true;
        }
        if self.season_menu.take().is_some()
            || self.cover_dialog.take().is_some()
            || std::mem::take(&mut self.type_pop)
        {
            return true;
        }
        if let Some(picker) = &mut self.picker {
            if !picker.dismiss_inner() {
                self.picker = None;
            }
            return true;
        }
        self.popup.take().is_some()
    }

    /// Nothing in the details pane: no entry, no series, no Discover item.
    pub fn deselect(&mut self) {
        self.selected = None;
        self.series = None;
        self.series_back = None;
        self.found = None;
    }

    /// Opens the Coming soon page on `slice` with `types` picked: from
    /// the sidebar, Home's See all, or the type panel's popover.
    fn open_soon(&mut self, slice: Slice, types: BTreeSet<MediaType>) {
        if self.soon && self.slice != slice {
            self.slice_scroll.insert(self.slice, self.scroll.offset);
        }
        self.soon = true;
        self.slice = slice;
        self.slice_types.insert(slice, types);
        self.scroll.offset = self.slice_scroll.get(&slice).copied().unwrap_or(0.0);
        self.show_hidden = false;
        self.type_pop = false;
        self.artist = None;
        self.page = None;
        self.deselect();
        self.popup = None;
        self.rail_pick = None;
    }

    /// Anything that shows a list or Home leaves the Coming soon page; the
    /// slice and its chips are kept for the next visit.
    fn leave_soon(&mut self) {
        if self.soon {
            self.slice_scroll.insert(self.slice, self.scroll.offset);
        }
        self.soon = false;
        self.found = None;
        self.show_hidden = false;
        self.type_pop = false;
        self.slide = None;
    }

    /// The types the page's chips pick on the current slice.
    pub fn soon_types(&self) -> BTreeSet<MediaType> {
        self.slice_types
            .get(&self.slice)
            .cloned()
            .unwrap_or_default()
    }

    /// The selection moved (a click, the arrow keys, a save): an entry in
    /// the pane closes the series, and ‹ back to a series stays only on
    /// the part it was picked from.
    pub fn selection_moved(&mut self) {
        if self.selected.is_some() {
            self.series = None;
        }
        if self.back_series().is_none() {
            self.series_back = None;
        }
    }

    /// The series the selected part was picked from, while it is selected.
    pub fn back_series(&self) -> Option<&SeriesBack> {
        self.series_back
            .as_ref()
            .filter(|b| self.selected.as_deref() == Some(b.id.as_str()))
    }

    /// The series the details pane shows: one is open and nothing is
    /// selected.
    pub fn open_series(&self) -> Option<&OpenSeries> {
        self.series.as_ref().filter(|_| self.selected.is_none())
    }

    /// Whether the details pane is open, for an entry, a series or a
    /// Discover item.
    pub fn pane_open(&self) -> bool {
        self.selected.is_some() || self.series.is_some() || self.found.is_some()
    }

    /// Closes every popover: the Filter, Sort and All tags popovers, the
    /// details pane's rating pickers and the right-click menu.
    pub fn close_popovers(&mut self) {
        self.menu = None;
        self.popup = None;
        self.details_rating_open = false;
        self.details_pop = None;
        self.track_rating_open = None;
        self.season_menu = None;
    }

    /// Whether a disc of an album of `discs` is open in its details.
    pub fn disc_open(&self, album: &str, disc: u32, discs: usize) -> bool {
        let picked = self.discs_open.get(&(album.to_owned(), disc));
        picked
            .copied()
            .unwrap_or(crate::discs::starts_open(disc, discs))
    }

    /// Whether the search field is on show with nothing open over the
    /// library, so typing in the window may start a search.
    pub fn search_free(&self) -> bool {
        self.page.is_none()
            && !self.soon
            && self.picker.is_none()
            && self.popup.is_none()
            && self.menu.is_none()
            && !self.type_pop
            && !self.details_rating_open
            && self.details_pop.is_none()
            && self.track_rating_open.is_none()
            && self.season_menu.is_none()
            && self.cover_dialog.is_none()
    }

    /// Whether a click on the list's empty space closes the details:
    /// something is selected, and no popover is open, since the first click
    /// away only closes the popover.
    fn click_away_closes(&self) -> bool {
        let popover = self.popup.is_some()
            || self.type_pop
            || self.details_rating_open
            || self.details_pop.is_some()
            || self.track_rating_open.is_some()
            || self.season_menu.is_some();
        !popover && self.pane_open()
    }

    /// Enter: the tag picker's Done.
    pub fn confirm(&mut self) {
        self.picker = None;
    }

    /// Several picked types count as a filter, so Reset and Clear all drop
    /// them; one type is where the library is, so they keep it.
    fn clear_several_types(&mut self) {
        if self.types.len() > 1 {
            self.types.clear();
        }
    }

    /// The one type shown, when exactly one is.
    /// The sort of the list shown: Music's is its tab's (an artist's
    /// page follows the tab it was opened from), every other list shares
    /// one.
    pub fn current_sort(&self) -> Sort {
        if self.single() == Some(MediaType::Music) {
            self.music_sorts.get(self.music_tab)
        } else {
            self.sort
        }
    }

    /// The Sort menu's choices for the list shown: Music's Albums and
    /// Songs can go by artist as well; its Artists have four, by when
    /// added, by name and by how many albums or songs are saved.
    pub fn sort_choices(&self) -> &'static [Sort] {
        if self.single() != Some(MediaType::Music) {
            &Sort::ALL
        } else if self.music_tab != MusicTab::Artists {
            &Sort::WITH_ARTIST
        } else {
            &Sort::FOR_ARTISTS
        }
    }

    /// `listing`'s entries in the sort of a music tab: the tabs beside
    /// the picked one slide past in their own order.
    pub fn shown_in_tab<'a>(&self, listing: &Listing<'a>, tab: MusicTab) -> Vec<&'a Entry> {
        let sort = self.music_sorts.get(tab);
        // Songs lists from more albums under a search than the other two.
        let same_entries = (tab == MusicTab::Songs) == (self.music_tab == MusicTab::Songs);
        if sort == self.current_sort() && same_entries {
            return listing.shown.clone();
        }
        let base = if tab == MusicTab::Songs {
            listing.wide.clone()
        } else {
            self.without_track_albums(&listing.wide)
        };
        // From the library's order, which Newest added breaks its ties by.
        let mut shown: Vec<&Entry> = base
            .into_iter()
            .filter(|e| self.status.is_none_or(|s| e.status == s))
            .collect();
        sort.apply(&mut shown);
        shown
    }

    /// `wide` without the albums only the Songs tab lists from: those
    /// the search does not find by themselves.
    fn without_track_albums<'a>(&self, wide: &[&'a Entry]) -> Vec<&'a Entry> {
        wide.iter()
            .copied()
            .filter(|e| browse::matches_search(e, &self.query))
            .collect()
    }

    /// How many things of `entries` the list on screen shows, for the
    /// header and the status chips: on Music's tabs the artists, the
    /// albums or the songs (with the album tracks a search brings in),
    /// everywhere else the entries themselves.
    pub fn count_shown(&self, entries: &[&Entry], artwork: &Artwork) -> usize {
        self.count_by(entries, || self.songs(entries, artwork).len())
    }

    /// `count_shown` with the songs of `entries` counted by `songs`.
    fn count_by(&self, entries: &[&Entry], songs: impl FnOnce() -> usize) -> usize {
        if !music_tabs_shown(self) {
            return entries.len();
        }
        let music = entries.iter().filter(|e| e.media == MediaType::Music);
        match self.music_tab {
            MusicTab::Artists => music
                .map(|e| crate::music::artist_of(e).to_ascii_lowercase())
                .collect::<BTreeSet<_>>()
                .len(),
            MusicTab::Albums => music.filter(|e| !crate::music::is_song(e)).count(),
            MusicTab::Songs => songs(),
        }
    }

    /// The Songs tab's rows for `entries`: the song entries, and under a
    /// search the album tracks it brings in, an artist's from the track
    /// lists on this computer. The view and the covers ask `songs` beside
    /// `listed` instead, which keeps what the search found.
    pub fn songs<'a>(&self, entries: &[&'a Entry], artwork: &'a Artwork) -> Vec<Song<'a>> {
        crate::music::songs_matching(entries, &self.query, |album| fetched(artwork, album))
    }

    /// The Songs tab is the list on show.
    fn songs_tab_shown(&self) -> bool {
        self.page.is_none()
            && !self.soon
            && self.artist.is_none()
            && self.music_tab == MusicTab::Songs
            && self.single() == Some(MediaType::Music)
    }

    pub fn single(&self) -> Option<MediaType> {
        match self.types.len() {
            1 => self.types.first().copied(),
            _ => None,
        }
    }

    /// All with nothing narrowing it shows the overview, not a list.
    pub fn is_overview(&self) -> bool {
        !self.soon
            && self.types.is_empty()
            && self.filter.is_empty()
            && self.status.is_none()
            && self.query.trim().is_empty()
    }

    /// "Library", "Movies", "Movies + Shows" or "Coming soon".
    pub fn title(&self) -> String {
        if self.soon {
            return "Coming soon".into();
        }
        if let (Some(artist), Some(MediaType::Music)) = (&self.artist, self.single()) {
            return artist.clone();
        }
        if self.types.is_empty() {
            return "Library".into();
        }
        let names: Vec<&str> = self.types.iter().map(|m| m.label()).collect();
        names.join(" + ")
    }

    /// Whether the details panel is pinned for this view (the owner's
    /// choice; a narrow window unpins it anyway, see [`panel`]).
    pub fn pinned(&self) -> bool {
        self.panels.get(&self.view_key()).copied().unwrap_or(true)
    }

    fn view_key(&self) -> ViewKey {
        if self.soon {
            return ViewKey::Soon;
        }
        match (self.types.len(), self.single()) {
            (0, _) => ViewKey::All,
            (_, Some(media)) => ViewKey::Type(media),
            _ => ViewKey::Several,
        }
    }

    pub fn view_mode(&self) -> View {
        self.views
            .get(&self.view_key())
            .copied()
            .unwrap_or_default()
    }

    /// The filter's count with several picked types, for the badge.
    pub fn filter_count(&self) -> usize {
        self.filter.count()
            + if self.types.len() > 1 {
                self.types.len()
            } else {
                0
            }
    }

    /// The tags the sidebar lists, with their counts.
    pub fn sidebar_tags<'a>(&'a self, counts: &[(&'a str, usize)]) -> Vec<(&'a str, usize)> {
        match self.sidebar_tags {
            SidebarTags::MostUsed => counts.iter().take(TOP_TAGS).copied().collect(),
            SidebarTags::Pinned => self
                .pins
                .iter()
                .map(|pin| {
                    let count = counts
                        .iter()
                        .find(|(tag, _)| tag == pin)
                        .map_or(0, |(_, n)| *n);
                    (pin.as_str(), count)
                })
                .collect(),
        }
    }

    /// The phone's long-list rule: `rows` of `view` make a list at least
    /// three screens tall (and the sort gives two sections or more, which
    /// the caller checks).
    pub fn is_long(&self, rows: usize, view: View) -> bool {
        let row_height = match view {
            View::Grid => return false,
            View::List => 68.0,
            View::Text => 43.0,
        };
        self.force_long || (self.viewport > 0.0 && rows as f32 * row_height >= 3.0 * self.viewport)
    }

    /// How many labels the section rail has room for beside the list as
    /// it is measured now, so a resized window picks the step of the
    /// sort's ladder again (`browse::sections`).
    pub fn rail_fits(&self) -> usize {
        ui::section_rail::fits(self.viewport)
    }

    /// The long-list rule for a grid `height` px tall, which has no row
    /// height to go by: three screens or more.
    pub fn is_tall(&self, height: f32) -> bool {
        self.force_long || (self.viewport > 0.0 && height >= 3.0 * self.viewport)
    }

    /// Where the list rests when asked to scroll to `offset`: there, or
    /// at its end when that comes first.
    fn resting(&self, offset: f32) -> f32 {
        if self.scroll.content > 0.0 {
            offset.min((self.scroll.content - self.scroll.viewport).max(0.0))
        } else {
            offset
        }
    }

    /// Whether the list rests where a jump to `offset` leaves it.
    fn rests_at(&self, offset: f32) -> bool {
        (self.resting(offset) - self.scroll.offset).abs() < 1.0
    }

    /// Whether the list folds the parts of a series into one row: one
    /// type, the status segment All, Done or DNF, no search, and a list at
    /// least three screens tall measured on the single entries (a grid
    /// counts a row of cards as four entries).
    pub fn groups_series(&self, rows: usize, view: View) -> bool {
        let long = match view {
            View::Grid => {
                self.force_long
                    || (self.viewport > 0.0 && rows as f32 * 75.0 >= 3.0 * self.viewport)
            }
            _ => self.is_long(rows, view),
        };
        self.single().is_some_and(|m| m != MediaType::Music)
            && browse::groups_series_for(self.status)
            && self.query.trim().is_empty()
            && long
    }

    /// The covers the list draws, in its order: as [`Self::display_order`],
    /// but a series folded into one row wants only the part whose cover
    /// stands for it (the one picked, else the first in the series). The
    /// Songs tab wants one cover per tile, a track a search found with
    /// its album's cover, so the scroll position maps onto the tiles
    /// drawn.
    pub fn cover_order(&self, library: &Library, today: Date, artwork: &Artwork) -> Vec<String> {
        self.cover_order_of(&self.listing(library, today), library, today, artwork)
    }

    /// `cover_order` from the listing already made.
    pub fn cover_order_of(
        &self,
        listing: &Listing<'_>,
        library: &Library,
        today: Date,
        artwork: &Artwork,
    ) -> Vec<String> {
        if self.songs_tab_shown() {
            return self
                .songs(&listing.shown, artwork)
                .iter()
                .map(|song| song.entry().id.clone())
                .collect();
        }
        if self.page.is_none()
            && !self.is_overview()
            && self.single().is_some_and(|m| m != MediaType::Music)
        {
            return listing
                .rows
                .iter()
                .map(|row| match row {
                    Row::Entry(entry) => entry.id.clone(),
                    Row::Series(group) => group.cover_entry().id.clone(),
                })
                .collect();
        }
        self.display_order_of(listing, library, today)
    }

    /// The ids in the order the list shows them, for the arrow keys: one
    /// type in its sort, All and several types by type first. Music
    /// follows its tab; the artist lists have no selection.
    pub fn display_order(&self, library: &Library, today: Date) -> Vec<String> {
        if self.soon {
            return soon::entry_order(self, library, today);
        }
        self.display_order_of(&self.listing(library, today), library, today)
    }

    /// `display_order` from the listing already made.
    fn display_order_of(
        &self,
        listing: &Listing<'_>,
        library: &Library,
        today: Date,
    ) -> Vec<String> {
        if self.soon {
            return soon::entry_order(self, library, today);
        }
        if self.is_overview() {
            return Vec::new();
        }
        let ids = |entries: &[&Entry]| entries.iter().map(|e| e.id.clone()).collect();
        if self.single() == Some(MediaType::Music) {
            return match (self.artist.as_deref(), self.music_tab) {
                (Some(name), _) => {
                    let artists = crate::music::artists(&listing.shown, self.current_sort());
                    match artists.iter().find(|a| a.name.eq_ignore_ascii_case(name)) {
                        Some(artist) => artist
                            .albums
                            .iter()
                            .chain(&artist.songs)
                            .map(|e| e.id.clone())
                            .collect(),
                        None => Vec::new(),
                    }
                }
                (None, MusicTab::Artists) => Vec::new(),
                (None, MusicTab::Albums) => listing
                    .shown
                    .iter()
                    .filter(|e| !crate::music::is_song(e))
                    .map(|e| e.id.clone())
                    .collect(),
                (None, MusicTab::Songs) => listing
                    .shown
                    .iter()
                    .filter(|e| crate::music::is_song(e))
                    .map(|e| e.id.clone())
                    .collect(),
            };
        }
        match self.single() {
            Some(_) => ids(&listing.shown),
            None => MediaType::ALL
                .into_iter()
                .flat_map(|media| {
                    listing
                        .shown
                        .iter()
                        .filter(move |e| e.media == media)
                        .map(|e| e.id.clone())
                        .collect::<Vec<_>>()
                })
                .collect(),
        }
    }

    /// The entries the library shows: `base` is the type, the filter and
    /// the search; `shown` adds the status and the sort.
    pub fn listing<'a>(&self, library: &'a Library, today: Date) -> Listing<'a> {
        self.laid_out(Inputs::of(self).lists(library, today))
    }

    /// The lists as the view lays them out: a series as one row in a
    /// long list.
    fn laid_out<'a>(&self, lists: Lists<'a>) -> Listing<'a> {
        let Lists {
            wide,
            base,
            shown,
            in_type,
        } = lists;
        let rows = if self.groups_series(shown.len(), self.view_mode()) {
            browse::group_series(&shown)
        } else {
            shown.iter().map(|&e| Row::Entry(e)).collect()
        };
        Listing {
            wide,
            base,
            shown,
            rows,
            in_type,
        }
    }
}

/// Everything the filtered and sorted lists are made from, besides the
/// library and the day: the lists are worked out from these alone
/// (`Inputs::lists`), so two states with the same inputs have the same
/// lists, which `Listings` goes by.
#[derive(Debug, Clone, PartialEq)]
struct Inputs {
    types: BTreeSet<MediaType>,
    filter: Filter,
    query: String,
    picked: crate::movie_dates::Picked,
    status: Option<EntryStatus>,
    sort: Sort,
    /// Music's tabs are on show, where a search also looks at the tracks.
    tracks: bool,
    /// And the tab is Songs, which lists from every album it finds.
    songs: bool,
}

impl Inputs {
    fn of(state: &State) -> Inputs {
        let tracks = music_tabs_shown(state);
        Inputs {
            types: state.types.clone(),
            filter: state.filter.clone(),
            query: state.query.clone(),
            picked: state.picked.clone(),
            status: state.status,
            sort: state.current_sort(),
            tracks,
            songs: tracks && state.music_tab == MusicTab::Songs,
        }
    }

    /// Whether these are `state`'s, without making its own to compare.
    fn are_of(&self, state: &State) -> bool {
        let tracks = music_tabs_shown(state);
        self.tracks == tracks
            && self.songs == (tracks && state.music_tab == MusicTab::Songs)
            && self.status == state.status
            && self.sort == state.current_sort()
            && self.types == state.types
            && self.query == state.query
            && self.filter == state.filter
            && self.picked == state.picked
    }

    fn lists<'a>(&self, library: &'a Library, today: Date) -> Lists<'a> {
        // A search looks at seasonal-only entries too, as on the phone.
        let filter = if self.query.trim().is_empty() {
            self.filter.clone()
        } else {
            Filter {
                include_seasonal: true,
                ..self.filter.clone()
            }
        };
        let of_type = |e: &&Entry| self.types.is_empty() || self.types.contains(&e.media);
        // The Songs tab also keeps every album: the words may be in a
        // track only its fetched list holds.
        let wide: Vec<&Entry> = library
            .entries
            .iter()
            .filter(of_type)
            .filter(|e| {
                filter.matches_by(e, today, &self.picked)
                    && (browse::matches_search(e, &self.query)
                        || self.tracks && crate::music::may_list_tracks(e, &self.query))
            })
            .collect();
        let base: Vec<&Entry> = if !self.tracks || self.songs {
            wide.clone()
        } else {
            // Without the albums only the Songs tab lists from.
            wide.iter()
                .copied()
                .filter(|e| browse::matches_search(e, &self.query))
                .collect()
        };
        let mut shown: Vec<&Entry> = base
            .iter()
            .copied()
            .filter(|e| self.status.is_none_or(|s| e.status == s))
            .collect();
        self.sort.apply(&mut shown);
        let in_type = library.entries.iter().filter(of_type).count();
        Lists {
            wide,
            base,
            shown,
            in_type,
        }
    }
}

/// `Listing` before it is laid out in rows.
struct Lists<'a> {
    wide: Vec<&'a Entry>,
    base: Vec<&'a Entry>,
    shown: Vec<&'a Entry>,
    in_type: usize,
}

/// The lists made last, kept by the app so that a message works them out
/// once and not once for the covers to fetch, once for the pictures to
/// keep, once for each of Music's tabs beside and once more for the
/// view: each with the library's revision (`LibraryRepository::revision`),
/// the day and the inputs it was made from, as places in the library's
/// entries. A few are kept, the newest first.
#[derive(Debug, Default)]
pub struct Listings {
    lists: std::cell::RefCell<Vec<Listed>>,
    found: std::cell::RefCell<FoundTracks>,
    lent: std::cell::RefCell<LentCovers>,
}

/// The entries that lend their cover to the artists with no photo, for
/// every artist of the library at once (`music::covers_by_artist`): a list
/// of artists asks for each of its rows, to fetch the covers, to keep them
/// and to draw them.
#[derive(Debug, Default)]
struct LentCovers {
    /// The library's revision these are of.
    of: Option<u64>,
    /// The entries' places in the library, by the artist's name in lower
    /// case.
    by_artist: std::collections::HashMap<String, Vec<usize>>,
}

/// `music::library_covers` for an artist of the app's library, from the
/// index made once for all of them.
pub fn lent_covers<'a>(app: &'a App, name: &str) -> Vec<&'a Entry> {
    let entries = &app.repo.library().entries;
    let mut lent = app.listings.lent.borrow_mut();
    if lent.of != Some(app.repo.revision()) {
        lent.of = Some(app.repo.revision());
        lent.by_artist = crate::music::covers_by_artist(entries)
            .into_iter()
            .map(|(name, by)| (name, by.iter().map(|e| place_in(entries, e)).collect()))
            .collect();
    }
    let places = lent.by_artist.get(&name.to_ascii_lowercase());
    places.map_or_else(Vec::new, |places| {
        places.iter().map(|&place| &entries[place]).collect()
    })
}

/// The album tracks the last search under Songs found (`Listings`): the
/// words are looked for in every track of every album, and one view asks
/// for the songs once to list them, once for the header and once for each
/// status chip, and the covers ask again. An album's tracks are the same
/// in all of them.
#[derive(Debug, Default)]
struct FoundTracks {
    /// The library's revision, the track lists' and the search these are
    /// of.
    of: Option<(u64, TracksRevision, String)>,
    words: Vec<String>,
    /// By the album's place in the library's entries, once asked for.
    by_album: Vec<Option<Vec<FoundTrack>>>,
}

type TracksRevision = (u64, Option<crate::artwork::ForcedTracks>);

impl FoundTracks {
    /// Drops what was found when it is of another library, other track
    /// lists or another search.
    fn follow(&mut self, app: &App, query: &str) {
        let (revision, tracks) = (app.repo.revision(), app.artwork.tracks_revision());
        let same = (self.of.as_ref()).is_some_and(|(of, lists, asked)| {
            *of == revision && *lists == tracks && asked == query
        });
        if !same {
            self.of = Some((revision, tracks, query.to_owned()));
            self.words = browse::search_words(query);
            self.by_album.clear();
            self.by_album.resize(app.repo.library().entries.len(), None);
        }
    }

    /// The tracks found on `album`, an entry of the app's library.
    fn on(&mut self, app: &App, album: &Entry) -> &[FoundTrack] {
        let place = place_in(&app.repo.library().entries, album);
        let words = &self.words;
        self.by_album[place].get_or_insert_with(|| {
            crate::music::tracks_found(album, fetched(&app.artwork, album), words)
        })
    }
}

/// Where `entry`, one of `entries`, is among them.
fn place_in(entries: &[Entry], entry: &Entry) -> usize {
    (std::ptr::from_ref(entry) as usize - entries.as_ptr() as usize) / std::mem::size_of::<Entry>()
}

/// The album's track list from its online match, once it is here.
fn fetched<'a>(artwork: &'a Artwork, album: &Entry) -> Option<&'a [TrackInfo]> {
    match artwork.track_list(album) {
        TrackList::Ready(tracks) => Some(tracks),
        _ => None,
    }
}

/// `state.songs` for the app's library, from what the search found before
/// (`FoundTracks`). `entries` are the app's library's.
pub fn songs<'a>(app: &'a App, state: &State, entries: &[&'a Entry]) -> Vec<Song<'a>> {
    let mut found = app.listings.found.borrow_mut();
    found.follow(app, &state.query);
    let mut songs = Vec::new();
    for &entry in entries.iter().filter(|e| e.media == MediaType::Music) {
        if crate::music::is_song(entry) {
            songs.push(Song::Entry(entry));
            continue;
        }
        let tracks = found.on(app, entry);
        if !tracks.is_empty() {
            let list = fetched(&app.artwork, entry);
            songs.extend(tracks.iter().filter_map(|track| track.song(entry, list)));
        }
    }
    songs
}

/// `state.count_shown` for the app's library, the songs counted from what
/// the search found before. `entries` are the app's library's.
pub fn count_shown(app: &App, entries: &[&Entry]) -> usize {
    app.library.count_by(entries, || {
        let mut found = app.listings.found.borrow_mut();
        found.follow(app, &app.library.query);
        let music = entries.iter().filter(|e| e.media == MediaType::Music);
        music
            .map(|entry| match crate::music::is_song(entry) {
                true => 1,
                false => found.on(app, entry).len(),
            })
            .sum()
    })
}

#[derive(Debug)]
struct Listed {
    revision: u64,
    today: Date,
    inputs: Inputs,
    wide: Vec<u32>,
    base: Vec<u32>,
    shown: Vec<u32>,
    in_type: usize,
}

impl Listings {
    /// The current list, Music's two other tabs, and a few to go back to.
    const KEPT: usize = 8;

    fn lists<'a>(
        &self,
        state: &State,
        library: &'a Library,
        revision: u64,
        today: Date,
    ) -> Lists<'a> {
        let mut kept = self.lists.borrow_mut();
        let entries = &library.entries;
        let found = kept.iter().position(|listed| {
            listed.revision == revision && listed.today == today && listed.inputs.are_of(state)
        });
        if let Some(place) = found {
            let listed = kept.remove(place);
            let of = |places: &[u32]| -> Option<Vec<&'a Entry>> {
                places.iter().map(|&i| entries.get(i as usize)).collect()
            };
            // The places are this library's, by its revision; were one
            // ever not, the lists are simply made again.
            if let (Some(wide), Some(base), Some(shown)) =
                (of(&listed.wide), of(&listed.base), of(&listed.shown))
            {
                let in_type = listed.in_type;
                kept.insert(0, listed);
                return Lists {
                    wide,
                    base,
                    shown,
                    in_type,
                };
            }
        }
        let inputs = Inputs::of(state);
        let lists = inputs.lists(library, today);
        let places = |list: &[&Entry]| -> Vec<u32> {
            list.iter().map(|&e| place_in(entries, e) as u32).collect()
        };
        kept.insert(
            0,
            Listed {
                revision,
                today,
                inputs,
                wide: places(&lists.wide),
                base: places(&lists.base),
                shown: places(&lists.shown),
                in_type: lists.in_type,
            },
        );
        kept.truncate(Self::KEPT);
        lists
    }
}

/// `State::shown_in_tab` for the app's library, from the lists kept: a
/// tab beside the picked one is listed as if it were picked, which is
/// the same list (a test checks it), made once and not at every frame of
/// a slide between the tabs.
pub fn shown_in_tab<'a>(app: &'a App, listing: &Listing<'a>, tab: MusicTab) -> Vec<&'a Entry> {
    let state = &app.library;
    if tab == state.music_tab {
        return listing.shown.clone();
    }
    let mut beside = state.clone();
    beside.music_tab = tab;
    listed(app, &beside).shown
}

/// `state.listing` for the app's library, from the lists made before
/// when the library, the day and what `state` asks for are the same
/// (`Listings`). `state` is the library's own, or a copy on another of
/// Music's tabs.
pub fn listed<'a>(app: &'a App, state: &State) -> Listing<'a> {
    let lists = app
        .listings
        .lists(state, app.repo.library(), app.repo.revision(), app.today);
    state.laid_out(lists)
}

pub struct Listing<'a> {
    /// `base` with, on Music's tabs under a search, the albums only the
    /// Songs tab lists from (`music::may_list_tracks`).
    pub wide: Vec<&'a Entry>,
    pub base: Vec<&'a Entry>,
    pub shown: Vec<&'a Entry>,
    /// `shown` as the list lays it out: a series as one row in a long
    /// list.
    pub rows: Vec<Row<'a>>,
    /// Every entry of the type, whatever the filters.
    pub in_type: usize,
}

pub fn view<'a>(app: &'a App) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let state = &app.library;
    // The filtered, sorted library: the lists, Home's toolbar and the tag
    // picker want it, a page and Coming soon do not, and it is not cheap
    // on a large library to make on every frame of a slide.
    let listing = std::cell::OnceCell::new();
    let listing = || listing.get_or_init(|| listed(app, state));

    let mode = panel(app);
    // The toolbar and the chips (or a page's back row) span the content's
    // full width and never move; the details panel starts under them.
    let (top, body): (Element<'a, AppMessage>, Element<'a, AppMessage>) =
        if let Some(page) = &state.page {
            page::view(app, page)
        } else if state.soon {
            soon::view(app)
        } else if state.is_overview() {
            (toolbar::toolbar(app, listing()), overview::body(app))
        } else {
            (
                column![
                    toolbar::toolbar(app, listing()),
                    toolbar::chips(app, listing())
                ]
                .into(),
                entries::body(app, listing()),
            )
        };
    // Unpinned, the details slide in as a drawer over the list's right
    // side; the layer is there either way, so the list keeps its place in
    // the tree. Pinned, only the list and the footer narrow for the panel.
    let drawer = match mode {
        Panel::Drawer => panel::drawer(app),
        _ => None,
    };
    // Buttons take their own clicks; what reaches this is empty space.
    let mut list = mouse_area(column![body, footer(app)]);
    if state.click_away_closes() {
        list = list.on_press(AppMessage::Library(Message::ClosePanel));
    }
    let under = iced::widget::stack![list, drawer.unwrap_or_else(|| iced::widget::space().into())];
    let mut lower = row![container(under).width(Fill)];
    if mode == Panel::Pinned {
        lower = lower.push(panel::side(app));
    }
    let main: Element<'a, AppMessage> = column![top, lower].into();
    let picker = match (&state.picker, &state.cover_dialog) {
        (_, Some((media, name))) => Some(entry::series::cover_dialog(app, *media, name)),
        (Some(picker), None) => Some(tags::picker(app, picker, listing())),
        (None, None) => None,
    };
    let close = if state.cover_dialog.is_some() {
        AppMessage::Library(Message::CloseSeriesCover)
    } else {
        AppMessage::Library(Message::ClosePicker)
    };
    // The right-click menu's layer is over everything of the screen, and
    // there whether or not a menu is open.
    let toast = if app.toast.is_some() {
        super::undo::view(app)
    } else if state.is_overview() && state.page.is_none() && !state.soon {
        super::library_data::nudge(app)
    } else {
        iced::widget::space().into()
    };
    let page = iced::widget::stack![shell(app, main), toast];
    iced::widget::stack![ui::modal(page, picker, close, &tokens), menu::layer(app)].into()
}

/// Scrolls the list, or Home, back to where it was before a page took
/// its place: the scroll area is a new one when it comes back.
pub fn restore_scroll<T: Send + 'static>(state: &State) -> iced::Task<T> {
    let (id, y) = if state.is_overview() {
        (HOME_ID, state.home_offset)
    } else {
        (LIST_ID, state.scroll.offset)
    };
    let offset = iced::widget::scrollable::AbsoluteOffset {
        x: None,
        y: Some(y),
    };
    iced::widget::operation::scroll_to(id, offset)
}

/// Keeps entry `id` in view in the list after the arrow keys moved the
/// selection, or the panel was pinned or unpinned: the list keeps its
/// offset, but the grid's columns change with its width, so the entry may
/// have moved. Scrolls only when
/// it is partly out of view, just enough to show it clear of the pinned
/// header.
///
/// The list and text views build only the rows near the view, so there
/// the row is found by the rows' heights (`entries::row_span`), and the
/// state is told where the list goes, for its rows to be built there
/// before the list reports back.
pub fn reveal<T: Send + 'static>(app: &mut App, id: &str) -> iced::Task<T> {
    let state = &app.library;
    if state.is_overview() || state.page.is_some() {
        return iced::Task::none();
    }
    if let Some(((top, bottom), (offset, viewport))) = entries::row_span(app, id) {
        let Some(y) = reveal::offset_to_show(top, bottom, offset, viewport) else {
            return iced::Task::none();
        };
        app.library.scroll.offset = y;
        let offset = iced::widget::scrollable::AbsoluteOffset {
            x: None,
            y: Some(y),
        };
        return iced::widget::operation::scroll_to(LIST_ID, offset);
    }
    iced::advanced::widget::operate(reveal::Reveal::new(LIST_ID, &entries::row_id(id)))
}

/// Brings the songs of the artist's page on show into view (the menu's
/// "Show songs"): the page lists the albums first.
/// Keeps the row or card that has the keyboard focus in view in the
/// list, after Tab moved the focus: the list follows it, so the rows
/// after it are built by the time Tab goes on, and the focus leaves the
/// list after its last row, not after the last one built.
pub fn reveal_focused<T: Send + 'static>() -> iced::Task<T> {
    iced::advanced::widget::operate(reveal::Focused::new(LIST_ID))
}

pub fn reveal_songs<T: Send + 'static>() -> iced::Task<T> {
    iced::advanced::widget::operate(reveal::Reveal::new(LIST_ID, music::SONGS_ID))
}

/// The repository and branch, quietly at the bottom of the content; on
/// the Coming soon page the daily check's time and sources at the left.
fn footer<'a>(app: &App) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let line = app.source.as_ref().map(Source::footer).unwrap_or_default();
    let mut content = row![].align_y(iced::Center).spacing(16);
    if app.library.soon {
        content = content.push(
            iced::widget::text(soon::check_line(app))
                .size(12.5)
                .color(tokens.sub)
                .wrapping(iced::widget::text::Wrapping::None),
        );
    }
    content = content
        .push(iced::widget::space::horizontal())
        .push(ui::mono(line, 12.0, tokens.sub));
    container(content)
        .height(30)
        .width(Fill)
        .padding([0, 24])
        .align_y(iced::Center)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use crate::model::codec;

    fn library() -> Library {
        codec::decode(fixtures::LIBRARY_JSON).unwrap()
    }

    fn today() -> Date {
        Date::parse("2026-10-19").unwrap()
    }

    /// The lists kept from before are the lists made anew, whatever the
    /// state asks for and whenever the library changes.
    #[test]
    fn the_lists_kept_are_the_lists_made_anew() {
        use crate::repo::Operation;
        let same = |app: &App, state: &State| {
            let ids = |list: &[&Entry]| list.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
            let fresh = state.listing(app.repo.library(), app.today);
            for _ in 0..2 {
                let kept = listed(app, state);
                assert_eq!(ids(&kept.wide), ids(&fresh.wide));
                assert_eq!(ids(&kept.base), ids(&fresh.base));
                assert_eq!(ids(&kept.shown), ids(&fresh.shown));
                assert_eq!(kept.rows, fresh.rows);
                assert_eq!(kept.in_type, fresh.in_type);
            }
        };
        let states = |app: &App| {
            let mut states = vec![app.library.clone()];
            let with = |change: &dyn Fn(&mut State)| {
                let mut state = app.library.clone();
                change(&mut state);
                state
            };
            for media in MediaType::ALL {
                states.push(with(&|s| s.types = BTreeSet::from([media])));
            }
            for tab in MusicTab::ALL {
                states.push(with(&|s| {
                    s.types = BTreeSet::from([MediaType::Music]);
                    s.music_tab = tab;
                    s.query = "blue".into();
                }));
            }
            states.push(with(&|s| s.status = Some(EntryStatus::Done)));
            states.push(with(&|s| s.sort = Sort::TitleAz));
            states.push(with(&|s| s.query = "the".into()));
            states.push(with(&|s| s.filter.rating = Some((8, 10))));
            states.push(with(&|s| {
                s.types = BTreeSet::from([MediaType::Movies]);
                s.force_long = true;
            }));
            states
        };
        let mut app = App::new(crate::screens::Screen::Library);
        // More states than are kept, twice over, and in both orders.
        for state in states(&app).iter().chain(states(&app).iter().rev()) {
            same(&app, state);
        }
        // A change to the library: every list is made again.
        let id = app.repo.library().entries[0].id.clone();
        app.apply(Operation::DeleteEntry { id: id.clone() });
        for state in &states(&app) {
            same(&app, state);
            assert!(listed(&app, state).wide.iter().all(|e| e.id != id));
        }
        // Another day, and another repository in its place.
        app.today = Date::parse("2031-01-01").unwrap();
        for state in &states(&app) {
            same(&app, state);
        }
        app.repo = Box::new(crate::repo::FixtureLibraryRepository::load().unwrap());
        for state in &states(&app) {
            same(&app, state);
        }
    }

    #[test]
    fn a_sidebar_tag_is_picked_alone_and_cleared_by_a_second_click() {
        let mut state = State::default();
        state.filter.tags = vec!["horror".into(), "dark".into()];
        state.update(Message::PickTag("dark".into()));
        assert_eq!(state.filter.tags, ["dark"]);
        state.update(Message::PickTag("dark".into()));
        assert!(state.filter.tags.is_empty());
    }

    #[test]
    fn the_view_is_remembered_per_type() {
        let mut state = State::default();
        state.update(Message::ShowType(Some(MediaType::Books)));
        state.update(Message::SetView(View::Text));
        state.update(Message::ShowType(Some(MediaType::Games)));
        assert_eq!(state.view_mode(), View::Grid);
        state.update(Message::ShowType(Some(MediaType::Books)));
        assert_eq!(state.view_mode(), View::Text);
    }

    #[test]
    fn changing_type_resets_the_status_and_the_selection_but_keeps_the_filter() {
        let mut state = State::default();
        state.update(Message::Status(Some(EntryStatus::Done)));
        state.update(Message::Select("movies/the-mummy-1999".into()));
        state.update(Message::ToggleTag("horror".into(), None));
        state.update(Message::ShowType(Some(MediaType::Movies)));
        assert_eq!((state.status, state.selected.as_deref()), (None, None));
        assert_eq!(state.filter.tags, ["horror"]);
    }

    #[test]
    fn the_listing_narrows_by_type_status_filter_and_search() {
        let library = library();
        let mut state = State::default();
        state.update(Message::ShowType(Some(MediaType::Movies)));
        let all = state.listing(&library, today());
        assert_eq!(all.shown.len(), library.count(Some(MediaType::Movies)));

        state.status = Some(EntryStatus::Done);
        let done = state.listing(&library, today());
        assert!(done.shown.iter().all(|e| e.status == EntryStatus::Done));
        assert_eq!(
            done.base.len(),
            all.base.len(),
            "the status leaves the base alone"
        );

        state.query = "mummy".into();
        let found = state.listing(&library, today());
        assert_eq!(found.shown.len(), 1);
    }

    #[test]
    fn a_search_finds_seasonal_only_entries() {
        let library = library();
        let seasonal = library.entries.iter().find(|e| e.seasonal_only).unwrap();
        let mut state = State::default();
        assert!(
            !state
                .listing(&library, today())
                .shown
                .iter()
                .any(|e| e.id == seasonal.id)
        );
        state.query = seasonal.title.clone();
        assert!(
            state
                .listing(&library, today())
                .shown
                .iter()
                .any(|e| e.id == seasonal.id)
        );
    }

    #[test]
    fn clearing_the_search_keeps_the_tags_and_the_other_filters() {
        let mut state = State::default();
        state.update(Message::ShowType(Some(MediaType::Music)));
        state.update(Message::Search("ro".into()));
        // A suggested tag is a tag filter like any other; the text stays.
        state.update(Message::ToggleTag("rock".into(), None));
        state.update(Message::ToggleDecade(Decade::of(Some(1973)).unwrap()));
        assert_eq!((state.query.as_str(), state.filter.count()), ("ro", 2));
        state.update(Message::ClearSearch);
        assert_eq!(state.query, "");
        assert_eq!(state.filter.tags, ["rock"]);
        assert_eq!(state.filter_count(), 2);
    }

    #[test]
    fn more_tags_opens_filter_by_tags_on_the_search() {
        let mut state = State::default();
        state.update(Message::Search(" #Clas ".into()));
        state.update(Message::MoreTags);
        assert_eq!(state.picker.as_ref().unwrap().query, "clas");
        assert_eq!(state.query, " #Clas ", "the search stays");
    }

    #[test]
    fn esc_in_the_search_field_clears_its_text_once() {
        let mut app = App::new(crate::screens::Screen::Library);
        let esc = || crate::app::Message::Library(Message::EscapeInField);
        let _ = app.update(crate::app::Message::Library(Message::Search("dune".into())));
        // Under a popover the field that took Esc is not the search.
        app.library.update(Message::Toggle(Popup::AllTags));
        let _ = app.update(esc());
        assert_eq!(app.library.query, "dune");
        app.library.update(Message::ClosePopup);
        let _ = app.update(esc());
        assert_eq!(app.library.query, "");
        // Emptied, Esc is the field's own again: nothing more happens.
        app.library
            .update(Message::Select("movies/the-mummy-1999".into()));
        let _ = app.update(esc());
        assert!(app.library.selected.is_some());
    }

    #[test]
    fn pins_stop_at_eight() {
        let mut state = State::default();
        for n in 0..10 {
            state.update(Message::TogglePin(format!("tag{n}")));
        }
        assert_eq!(state.pins.len(), MAX_PINS);
        state.update(Message::TogglePin("tag0".into()));
        assert_eq!(state.pins.len(), MAX_PINS - 1);
    }

    #[test]
    fn esc_closes_the_picker_before_a_popover() {
        let mut state = State::default();
        state.update(Message::Toggle(Popup::Sort));
        state.picker = Some(PickerState::default());
        assert!(state.dismiss_top());
        assert_eq!(state.popup, Some(Popup::Sort));
        assert!(state.dismiss_top());
        assert!(!state.dismiss_top());
    }

    #[test]
    fn ctrl_click_builds_several_types_and_clear_all_drops_them() {
        let mut state = State::default();
        state.update(Message::ShowType(Some(MediaType::Movies)));
        state.update(Message::ToggleType(MediaType::Shows));
        assert_eq!(state.title(), "Movies + Shows");
        assert_eq!(state.filter_count(), 2);
        state.update(Message::ClearAll);
        assert!(state.types.is_empty());

        state.update(Message::ShowType(Some(MediaType::Books)));
        state.update(Message::ClearAll);
        assert_eq!(state.single(), Some(MediaType::Books), "one type is kept");
    }

    #[test]
    fn all_is_an_overview_until_something_narrows_it() {
        let mut state = State::default();
        assert!(state.is_overview());
        state.update(Message::Search("dune".into()));
        assert!(!state.is_overview());
        state.update(Message::Search(String::new()));
        state.update(Message::SeeAll(Section::TopRated));
        assert!(!state.is_overview());
        assert_eq!(
            (state.filter.rating, state.sort),
            (Some((9, 10)), Sort::RatingHighest)
        );
    }

    #[test]
    fn the_overview_and_several_types_remember_their_own_view() {
        let mut state = State::default();
        state.update(Message::SetView(View::Text));
        state.update(Message::ShowType(Some(MediaType::Movies)));
        state.update(Message::ToggleType(MediaType::Shows));
        state.update(Message::SetView(View::List));
        state.update(Message::ShowType(None));
        assert_eq!(state.view_mode(), View::Text);
        state.update(Message::ToggleType(MediaType::Movies));
        state.update(Message::ToggleType(MediaType::Shows));
        assert_eq!(state.view_mode(), View::List);
    }

    #[test]
    fn each_music_tab_keeps_its_own_sort() {
        let mut app = App::new(crate::screens::Screen::Library);
        let state = &mut app.library;
        state.update(Message::ShowType(Some(MediaType::Movies)));
        state.update(Message::Sort(Sort::YearOldest));
        state.update(Message::ShowType(Some(MediaType::Music)));
        assert_eq!(state.current_sort(), Sort::NewestAdded, "not the movies'");
        assert_eq!(state.sort_choices(), &Sort::FOR_ARTISTS[..]);
        assert!(!state.sort_choices().contains(&Sort::ArtistAz));
        state.update(Message::Sort(Sort::MostAlbums));
        assert_eq!(state.current_sort(), Sort::MostAlbums);
        // An artist has no year and no rating to go by.
        for sort in [Sort::YearNewest, Sort::YearOldest, Sort::RatingHighest] {
            assert!(!state.sort_choices().contains(&sort));
            state.update(Message::Sort(sort));
            assert_eq!(state.current_sort(), Sort::MostAlbums, "{sort:?}");
        }
        state.update(Message::Sort(Sort::TitleAz));
        state.update(Message::MusicTab(MusicTab::Albums));
        assert_eq!(state.current_sort(), Sort::NewestAdded);
        assert_eq!(state.sort_choices(), &Sort::WITH_ARTIST[..]);
        state.update(Message::Sort(Sort::ArtistAz));
        state.update(Message::Sort(Sort::MostAlbums));
        assert_eq!(state.current_sort(), Sort::ArtistAz, "the artists' alone");
        state.update(Message::MusicTab(MusicTab::Songs));
        assert_eq!(state.sort_choices(), &Sort::WITH_ARTIST[..]);
        state.update(Message::Sort(Sort::RatingHighest));
        state.update(Message::Sort(Sort::MostSongs));
        assert_eq!(
            state.music_sorts,
            MusicSorts {
                artists: Sort::TitleAz,
                albums: Sort::ArtistAz,
                songs: Sort::RatingHighest,
            }
        );
        state.update(Message::MusicTab(MusicTab::Artists));
        assert_eq!(state.current_sort(), Sort::TitleAz);
        state.update(Message::ShowType(Some(MediaType::Movies)));
        assert_eq!(state.current_sort(), Sort::YearOldest, "untouched by Music");
        assert_eq!(state.sort_choices(), &Sort::ALL[..]);
        state.update(Message::Sort(Sort::MostSongs));
        assert_eq!(state.current_sort(), Sort::YearOldest);

        // The albums by artist; and a tab beside the picked one in its
        // own order, as it slides past.
        state.update(Message::ShowType(Some(MediaType::Music)));
        state.update(Message::MusicTab(MusicTab::Albums));
        let library = app.repo.library();
        let listing = app.library.listing(library, app.today);
        let artists: Vec<_> = listing
            .shown
            .iter()
            .map(|e| crate::music::artist_key(crate::music::artist_of(e)))
            .collect();
        assert!(artists.len() >= 2 && artists.windows(2).all(|w| w[0] <= w[1]));
        let beside = app.library.shown_in_tab(&listing, MusicTab::Songs);
        let mut by_rating = app.library.clone();
        by_rating.update(Message::MusicTab(MusicTab::Songs));
        assert_eq!(beside, by_rating.listing(library, app.today).shown);
        assert_ne!(beside, listing.shown);
    }

    #[test]
    fn musics_tabs_count_what_they_list() {
        let library = library();
        let today = today();
        let artwork = Artwork::default();
        let mut state = State::default();
        state.update(Message::ShowType(Some(MediaType::Music)));
        let listing = state.listing(&library, today);
        let entries = listing.shown.len();
        let albums = listing
            .shown
            .iter()
            .filter(|e| !crate::music::is_song(e))
            .count();
        let artists = crate::music::artists(&listing.shown, Sort::TitleAz).len();
        assert!(albums > 0 && albums < entries);

        // An artist counts once, however many albums and songs they have.
        assert_eq!(state.count_shown(&listing.shown, &artwork), artists);
        let (first, second) = (listing.shown[0], listing.shown[1]);
        assert_eq!(state.count_shown(&[first, first, second], &artwork), 2);
        state.update(Message::MusicTab(MusicTab::Albums));
        assert_eq!(state.count_shown(&listing.shown, &artwork), albums);
        state.update(Message::MusicTab(MusicTab::Songs));
        assert_eq!(
            state.count_shown(&listing.shown, &artwork),
            entries - albums
        );

        // An artist's page and every other list count their entries.
        state.update(Message::OpenArtist("Metallica".into()));
        assert_eq!(state.count_shown(&listing.shown, &artwork), entries);
        state.update(Message::ShowType(Some(MediaType::Movies)));
        let movies = state.listing(&library, today);
        assert_eq!(
            state.count_shown(&movies.shown, &artwork),
            movies.shown.len()
        );
    }

    #[test]
    fn an_artist_page_closes_with_another_type_or_tab() {
        let mut state = State::default();
        state.update(Message::ShowType(Some(MediaType::Music)));
        state.update(Message::OpenArtist("Metallica".into()));
        assert_eq!(state.title(), "Metallica");
        state.update(Message::MusicTab(MusicTab::Songs));
        assert_eq!(state.artist, None);
        state.update(Message::OpenArtist("Metallica".into()));
        state.update(Message::ShowType(Some(MediaType::Books)));
        assert_eq!(
            (state.artist.as_deref(), state.title().as_str()),
            (None, "Books")
        );
    }

    #[test]
    fn the_picker_toggles_a_tag_per_category_and_all_tags_picks_as_listed() {
        let mut state = State::default();
        state.update(Message::OpenPicker);
        state.update(Message::Picker(PickerMessage::Toggle(
            "clint-eastwood".into(),
            Some(TagCategory::Directors),
        )));
        assert_eq!(state.filter.tags, ["clint-eastwood"]);
        assert!(
            state
                .filter
                .has_tag("clint-eastwood", Some(TagCategory::Directors))
        );
        assert!(
            !state
                .filter
                .has_tag("clint-eastwood", Some(TagCategory::Actors))
        );
        state.update(Message::Picker(PickerMessage::Drill(
            TagCategory::Directors,
        )));
        assert!(state.dismiss_top(), "Esc leaves the long group first");
        assert!(state.picker.as_ref().is_some_and(|p| p.drill.is_none()));
        assert!(state.dismiss_top());
        assert!(state.picker.is_none());

        state.update(Message::PickFromAllTags(
            "clint-eastwood".into(),
            Some(TagCategory::Actors),
        ));
        assert_eq!(
            state.filter.tag_chips(),
            [("clint-eastwood".to_owned(), Some(TagCategory::Actors))]
        );
        state.update(Message::ClearTags);
        assert!(state.filter.tag_categories.is_empty());
    }

    #[test]
    fn a_folded_series_wants_the_cover_that_stands_for_it() {
        let library = library();
        let mut state = State {
            force_long: true,
            ..State::default()
        };
        state.update(Message::ShowType(Some(MediaType::Movies)));
        let listing = state.listing(&library, today());
        let Some(Row::Series(group)) = listing.rows.iter().find(|r| matches!(r, Row::Series(_)))
        else {
            panic!("no series row");
        };
        let order = state.cover_order(&library, today(), &Artwork::default());
        assert_eq!(order.len(), listing.rows.len());
        assert!(order.contains(&group.parts[0].id));
        for part in &group.parts[1..] {
            assert!(!order.contains(&part.id));
        }
    }

    #[test]
    fn a_long_movie_list_groups_series_unless_picking_what_to_watch() {
        let library = library();
        let mut state = State {
            force_long: true,
            ..State::default()
        };
        state.update(Message::ShowType(Some(MediaType::Movies)));
        let listing = state.listing(&library, today());
        assert!(listing.rows.iter().any(|r| matches!(r, Row::Series(_))));
        assert_eq!(listing.shown.len(), listing.rows.len() + 1);

        state.update(Message::Status(Some(EntryStatus::Want)));
        let listing = state.listing(&library, today());
        assert!(listing.rows.iter().all(|r| matches!(r, Row::Entry(_))));

        state.update(Message::Status(None));
        state.update(Message::Search("lord".into()));
        let listing = state.listing(&library, today());
        assert!(listing.rows.iter().all(|r| matches!(r, Row::Entry(_))));

        state.force_long = false;
        state.update(Message::Search(String::new()));
        let listing = state.listing(&library, today());
        assert!(
            listing.rows.iter().all(|r| matches!(r, Row::Entry(_))),
            "a short list never groups"
        );
    }

    #[test]
    fn a_page_is_a_place_and_closes_with_the_list_changes() {
        let mut state = State::default();
        state.update(Message::ShowType(Some(MediaType::Shows)));
        let page = Page::Seasons {
            id: "shows/x".into(),
        };
        state.update(Message::OpenPage(page.clone()));
        assert_eq!(state.page, Some(page.clone()));
        assert_eq!(state.place().page, Some(page));
        state.update(Message::SeasonMenu(Some(SeasonMenu {
            id: "shows/x".into(),
            season: 1,
            in_page: true,
        })));
        assert!(state.dismiss_top(), "Esc closes the menu first");
        assert!(state.page.is_some());
        state.update(Message::ShowType(Some(MediaType::Movies)));
        assert!(state.page.is_none());
    }

    #[test]
    fn a_series_opens_in_the_pane_and_a_part_picked_from_it_comes_back() {
        use crate::app::{KeyPress, Message as App};
        const FELLOWSHIP: &str = "movies/the-lord-of-the-rings-the-fellowship-of-the-ring-2001";
        let lotr = |highlight: Option<&str>| {
            App::Library(Message::OpenSeries(OpenSeries {
                media: MediaType::Movies,
                name: "The Lord of the Rings".into(),
                highlight: highlight.map(Into::into),
            }))
        };
        let mut app = crate::app::App::new(crate::screens::Screen::Library);
        let _ = app.update(App::Library(Message::ShowType(Some(MediaType::Movies))));
        let _ = app.update(App::Library(Message::Select(
            "movies/the-mummy-1999".into(),
        )));
        let _ = app.update(lotr(None));
        assert_eq!(app.library.selected, None);
        assert!(app.library.open_series().is_some());
        let _ = app.update(lotr(None));
        assert!(
            !app.library.pane_open(),
            "a second click on its row closes it"
        );

        let _ = app.update(lotr(None));
        let _ = app.update(App::Library(Message::OpenSeriesPart(FELLOWSHIP.into())));
        assert_eq!(app.library.selected.as_deref(), Some(FELLOWSHIP));
        assert!(app.library.open_series().is_none());
        assert!(app.library.back_series().is_some());
        let _ = app.update(App::Library(Message::BackToSeries));
        let open = app.library.open_series().unwrap();
        assert_eq!(open.highlight.as_deref(), Some(FELLOWSHIP));
        assert_eq!(app.library.selected, None);

        // Another entry drops the way back; the arrow keys close the
        // series.
        let _ = app.update(App::Library(Message::OpenSeriesPart(FELLOWSHIP.into())));
        let _ = app.update(App::Library(Message::Select(
            "movies/the-mummy-1999".into(),
        )));
        assert!(app.library.series_back.is_none());
        let _ = app.update(lotr(None));
        let _ = app.update(App::Key(KeyPress::Down));
        assert!(app.library.selected.is_some());
        assert!(app.library.series.is_none());

        // "All N volumes" from a part opens the series marking it.
        let _ = app.update(App::Library(Message::Select(FELLOWSHIP.into())));
        let _ = app.update(lotr(Some(FELLOWSHIP)));
        assert!(app.library.open_series().is_some());
    }

    #[test]
    fn a_page_closed_scrolls_back_where_the_list_was() {
        let mut state = State::default();
        state.update(Message::ShowType(Some(MediaType::Shows)));
        state.update(Message::Scrolled(Scroll {
            offset: 640.0,
            viewport: 500.0,
            content: 3000.0,
        }));
        state.update(Message::OpenPage(Page::Seasons {
            id: "shows/x".into(),
        }));
        state.update(Message::ClosePage);
        assert_eq!(state.scroll.offset, 640.0, "kept for the way back");
    }

    #[test]
    fn the_covers_asked_for_follow_the_scroll() {
        let scroll = |offset| Scroll {
            offset,
            viewport: 1000.0,
            content: 10_000.0,
        };
        // At the top: the first screen, then the next one down.
        assert_eq!(
            covers_on_screen(1000, scroll(0.0)),
            (0..200).take(80).collect::<Vec<_>>()
        );
        // Halfway down a list of 400: the screen on show first, then the
        // one below, then the one above, nearest first.
        let wanted = covers_on_screen(400, scroll(5000.0));
        let expected: Vec<usize> = (200..240).chain(240..280).chain((160..200).rev()).collect();
        assert_eq!(wanted, expected[..80]);
        // At the bottom nothing past the end, and the screen above instead.
        let wanted = covers_on_screen(400, scroll(9000.0));
        assert_eq!(wanted[..40], (360..400).collect::<Vec<_>>());
        assert_eq!(wanted[40], 359);
        // Before the list has measured itself, the top.
        assert_eq!(
            covers_on_screen(10, Scroll::default()),
            (0..10).collect::<Vec<_>>()
        );
        assert!(covers_on_screen(0, scroll(0.0)).is_empty());
    }

    #[test]
    fn a_scrolled_list_asks_for_the_covers_scrolled_to() {
        let mut app = App::new(crate::screens::Screen::Library);
        app.library
            .update(Message::ShowType(Some(MediaType::Movies)));
        // Unpinned, so At a glance's pick adds no cover of its own.
        app.library.update(Message::TogglePanel);
        let order = app
            .library
            .cover_order(app.repo.library(), app.today, &app.artwork);
        let last = order.last().unwrap().clone();
        assert_eq!(order.len(), 13, "the fixture's movies");
        app.library.update(Message::Scrolled(Scroll {
            offset: 900.0,
            viewport: 100.0,
            content: 1000.0,
        }));
        let wants = crate::screens::wanted(&app);
        // The bottom tenth on screen, then a screen's worth above it; the
        // top of the list waits for the scroll.
        assert!(wants.covers.contains(&last));
        assert!(!wants.covers.contains(&order[0]));
        assert_eq!(wants.covers.len(), 4);
    }

    #[test]
    fn the_covers_on_show_and_of_the_tabs_beside_are_kept() {
        use crate::artwork::Wants;
        let mut app = App::new(crate::screens::Screen::Library);
        let kept = |app: &App| {
            let (mut on_show, mut beside) = (Wants::default(), Wants::default());
            kept(app, &mut on_show);
            kept_beside(app, &mut beside);
            (on_show, beside)
        };
        // Home keeps nothing.
        let (on_show, beside) = kept(&app);
        assert_eq!((on_show, beside), (Wants::default(), Wants::default()));

        // A type's grid: its covers, and no list beside it.
        app.library
            .update(Message::ShowType(Some(MediaType::Movies)));
        let (on_show, beside) = kept(&app);
        assert_eq!(on_show.covers.len(), 13, "the fixture's movies");
        assert_eq!(beside, Wants::default());

        // Music on Albums: the albums, and beside them the artists (the
        // covers that stand for them) and the songs.
        app.library
            .update(Message::ShowType(Some(MediaType::Music)));
        app.library.update(Message::MusicTab(MusicTab::Albums));
        let (on_show, beside) = kept(&app);
        let albums = app
            .library
            .cover_order(app.repo.library(), app.today, &app.artwork);
        assert!(albums.len() >= 10, "the fixture's albums");
        assert_eq!(on_show.covers, albums);
        let mut on_songs = app.library.clone();
        on_songs.update(Message::MusicTab(MusicTab::Songs));
        let songs = on_songs.cover_order(app.repo.library(), app.today, &app.artwork);
        assert!(!songs.is_empty(), "the fixture's songs");
        assert!(songs.iter().all(|id| beside.covers.contains(id)));
        assert!(
            beside.covers.len() > songs.len(),
            "the artists' covers too: {beside:?}"
        );

        // A tab beside the one on show is kept where it was left: Albums
        // scrolled to its end, seen from Songs.
        app.library.update(Message::Scrolled(Scroll {
            offset: 900.0,
            viewport: 100.0,
            content: 1000.0,
        }));
        let order = app
            .library
            .cover_order(app.repo.library(), app.today, &app.artwork);
        app.library.update(Message::MusicTab(MusicTab::Songs));
        let (_, beside) = kept(&app);
        assert!(beside.covers.contains(order.last().unwrap()));
        assert_eq!(
            app.library
                .tab_seen
                .get(&MusicTab::Albums)
                .map(|s| s.offset),
            Some(900.0)
        );

        // An artist's page has no tabs beside it, and a text view draws
        // no covers.
        app.library.update(Message::SetView(View::Text));
        assert_eq!(kept(&app), (Wants::default(), Wants::default()));
    }

    /// While Music's tabs slide, the grid that passes is built from the
    /// rows near where it was left alone, each where it stood in the
    /// whole grid.
    #[test]
    fn a_sliding_grid_is_its_rows_in_view_where_they_stood() {
        use crate::app::Message as AppMessage;
        use std::time::{Duration, Instant};

        let size = iced::Size::new(900.0, 600.0);
        let mut app = App::new(crate::screens::Screen::Library);
        app.window = size;
        let lib = |message| AppMessage::Library(message);
        // Unpinned, so the glance shows no titles of its own.
        let _ = app.update(lib(Message::TogglePanel));
        let _ = app.update(lib(Message::ShowType(Some(MediaType::Music))));
        let _ = app.update(lib(Message::MusicTab(MusicTab::Albums)));
        // The list says how wide it is on its first redraw.
        let messages: Vec<AppMessage> = {
            let mut ui = iced_test::Simulator::with_size(crate::app::settings(), size, app.view());
            let redraw = iced::window::Event::RedrawRequested(Instant::now());
            let _ = ui.simulate([iced::Event::Window(redraw)]);
            ui.into_messages().collect()
        };
        for message in messages {
            let _ = app.update(message);
        }
        assert!(app.library.list_width > 0.0);

        let titles: Vec<String> = app
            .library
            .cover_order(app.repo.library(), app.today, &app.artwork)
            .iter()
            .filter_map(|id| app.repo.library().entry(id))
            .map(|entry| entry.title.clone())
            .collect();
        let found = |app: &App| -> Vec<(String, iced::Rectangle)> {
            let mut ui = iced_test::Simulator::with_size(crate::app::settings(), size, app.view());
            titles
                .iter()
                .filter_map(|title| {
                    let bounds = ui.find(title.as_str()).ok()?.bounds();
                    Some((title.clone(), bounds))
                })
                .collect()
        };
        // A view 200 px tall, so the fixture's grid is some screens of it:
        // scrolled down it a step at a time, every card is built
        // somewhere, and always in the one place.
        let view = 200.0;
        let _ = app.update(lib(Message::GroupsMeasured(crate::ui::Measure {
            tops: app.library.group_tops.clone(),
            height: app.library.groups_height,
            viewport: view,
            width: app.library.list_width,
        })));
        let scroll = |app: &mut App, offset: f32| {
            let _ = app.update(lib(Message::Scrolled(Scroll {
                offset,
                viewport: view,
                content: 4000.0,
            })));
        };
        let mut whole: Vec<(String, iced::Rectangle)> = Vec::new();
        for step in 0..12 {
            scroll(&mut app, step as f32 * 150.0);
            for (title, bounds) in found(&app) {
                match whole.iter().find(|(t, _)| *t == title) {
                    Some((_, was)) => assert_eq!(bounds, *was, "{title}"),
                    None => whole.push((title, bounds)),
                }
            }
        }
        assert_eq!(whole.len(), titles.len());
        let mut tops: Vec<f32> = whole.iter().map(|(_, b)| b.y).collect();
        tops.sort_by(f32::total_cmp);
        // A title stands on its placeholder cover, higher the more lines
        // it takes: a row's tops lie within a cover of each other.
        tops.dedup_by(|a, b| (*a - *b).abs() < 100.0);
        assert!(tops.len() >= 4, "rows to scroll past: {tops:?}");
        let pitch = tops[1] - tops[0];

        // Scrolled past the first two rows, then on to Songs with a
        // slide: Albums passes as a still copy.
        scroll(&mut app, 2.0 * pitch + 30.0);
        app.speed = crate::animation::Speed::factor(0.5);
        let at = Instant::now() + Duration::from_secs(5);
        let wheel = iced::mouse::ScrollDelta::Lines { x: -1.0, y: 0.0 };
        let _ = app.update_at(lib(Message::Wheel(wheel)), at);
        assert_eq!(app.library.music_tab, MusicTab::Songs);
        assert!(app.library.tab_slide.is_some());
        let sliding = found(&app);
        // The row above the view is built too, the first row is not, and
        // every card built stands where it stood.
        assert!(!sliding.is_empty() && sliding.len() < whole.len());
        let row = |y: f32| ((y - tops[0]) / pitch).round() as usize;
        let rows: BTreeSet<usize> = sliding.iter().map(|(_, b)| row(b.y)).collect();
        assert_eq!(rows.first(), Some(&1), "{rows:?}");
        assert!(rows.contains(&2), "{rows:?}");
        let stands = |built: &[(String, iced::Rectangle)]| {
            for (title, bounds) in built {
                let (_, was) = whole.iter().find(|(t, _)| t == title).unwrap();
                assert_eq!(bounds, was, "{title}");
            }
        };
        stands(&sliding);

        // Settled, and back on Albums: the same rows, as the live list.
        let _ = app.update_at(AppMessage::Frame(at), at + Duration::from_secs(8));
        assert_eq!(app.library.tab_slide, None);
        let _ = app.update(lib(Message::MusicTab(MusicTab::Albums)));
        let back = found(&app);
        assert_eq!(back.len(), sliding.len());
        stands(&back);
    }

    #[test]
    fn the_songs_tab_asks_for_a_cover_per_tile_tracks_with_their_albums() {
        let mut app = App::new(crate::screens::Screen::Library);
        app.library
            .update(Message::ShowType(Some(MediaType::Music)));
        app.library.update(Message::MusicTab(MusicTab::Songs));
        let library = app.repo.library();
        let tiles = |app: &App| -> Vec<String> {
            let listing = app.library.listing(library, app.today);
            app.library
                .songs(&listing.shown, &app.artwork)
                .iter()
                .map(|song| song.entry().id.clone())
                .collect()
        };
        // Without a search: the song entries only.
        let songs = tiles(&app);
        assert!(!songs.is_empty(), "the fixture's songs");
        assert!(
            songs
                .iter()
                .all(|id| library.entry(id).is_some_and(crate::music::is_song))
        );
        assert_eq!(
            app.library.cover_order(library, app.today, &app.artwork),
            songs
        );

        // An artist searched: their album tracks are tiles too, each with
        // its album's cover, so the scroll maps onto the tiles drawn. The
        // rated ones first, then the whole album once its list is asked
        // for and here.
        app.library.update(Message::Search("alice in".into()));
        assert_eq!(tiles(&app).len(), 3, "Dirt's three rated tracks");
        let wants = crate::screens::wanted(&app);
        assert!(
            wants
                .tracks
                .contains(&"music/dirt-alice-in-chains".to_owned())
        );
        let _ = app.artwork.refresh(&wants, library, &app.lookups);
        let found = tiles(&app);
        assert_eq!(found.len(), 13, "every track of Dirt, rated or not");
        assert_eq!(
            app.library
                .count_shown(&app.library.listing(library, app.today).shown, &app.artwork),
            13
        );
        assert_eq!(
            app.library.cover_order(library, app.today, &app.artwork),
            found
        );
        app.library.update(Message::Scrolled(Scroll {
            offset: 0.0,
            viewport: 100.0,
            content: 100.0 * found.len() as f32,
        }));
        assert!(crate::screens::wanted(&app).covers.contains(&found[0]));
    }

    #[test]
    fn a_songs_search_of_an_artist_and_a_title_finds_an_unrated_track() {
        let mut app = App::new(crate::screens::Screen::Library);
        app.library
            .update(Message::ShowType(Some(MediaType::Music)));
        app.library.update(Message::MusicTab(MusicTab::Songs));
        let library = app.repo.library();
        // Dam That River is on Dirt's list and not rated.
        app.library
            .update(Message::Search("alice chains river".into()));
        let wants = crate::screens::wanted(&app);
        assert!(
            wants
                .tracks
                .contains(&"music/dirt-alice-in-chains".to_owned())
        );
        let _ = app.artwork.refresh(&wants, library, &app.lookups);
        let listing = app.library.listing(library, app.today);
        let songs = app.library.songs(&listing.shown, &app.artwork);
        let titles: Vec<&str> = songs.iter().map(|s| s.title()).collect();
        assert_eq!(titles, ["Dam That River"]);
        assert_eq!(app.library.count_shown(&listing.shown, &app.artwork), 1);
        // The other tabs list what the search finds by itself: nothing,
        // as their copies beside Songs do.
        for tab in [MusicTab::Albums, MusicTab::Artists] {
            assert!(app.library.shown_in_tab(&listing, tab).is_empty());
            let mut beside = app.library.clone();
            beside.music_tab = tab;
            let listing = beside.listing(library, app.today);
            assert!(listing.shown.is_empty(), "{tab:?}");
            let songs = beside.shown_in_tab(&listing, MusicTab::Songs);
            assert_eq!(beside.songs(&songs, &app.artwork).len(), 1);
        }
    }

    /// A tab beside the picked one lists what it would list picked, in
    /// its own sort, whether it is made for the view or taken from the
    /// lists kept (`shown_in_tab`).
    #[test]
    fn a_tab_beside_lists_from_the_lists_kept_what_it_would_make() {
        let mut app = App::new(crate::screens::Screen::Library);
        app.library
            .update(Message::ShowType(Some(MediaType::Music)));
        // Each tab in a sort of its own.
        for (tab, sort) in [
            (MusicTab::Artists, Sort::MostAlbums),
            (MusicTab::Albums, Sort::YearNewest),
            (MusicTab::Songs, Sort::TitleAz),
        ] {
            app.library.update(Message::MusicTab(tab));
            app.library.update(Message::Sort(sort));
        }
        let ids =
            |entries: &[&Entry]| -> Vec<String> { entries.iter().map(|e| e.id.clone()).collect() };
        for query in ["", "the", "dam that river"] {
            app.library.update(Message::Search(query.into()));
            for picked in MusicTab::ALL {
                app.library.update(Message::MusicTab(picked));
                let listing = listed(&app, &app.library);
                for tab in MusicTab::ALL {
                    let made = app.library.shown_in_tab(&listing, tab);
                    let kept = shown_in_tab(&app, &listing, tab);
                    assert_eq!(
                        ids(&kept),
                        ids(&made),
                        "{tab:?} beside {picked:?}, {query:?}"
                    );
                    // And again, from the lists kept by now.
                    let again = shown_in_tab(&app, &listing, tab);
                    assert_eq!(ids(&again), ids(&made));
                }
            }
        }
    }

    /// The songs kept for a search are the songs made anew, for every
    /// status and tab, after another search, a track list that came or
    /// went, and a change to the library.
    #[test]
    fn the_songs_kept_are_the_songs_made_anew() {
        let mut app = App::new(crate::screens::Screen::Library);
        app.library
            .update(Message::ShowType(Some(MediaType::Music)));
        app.library.update(Message::MusicTab(MusicTab::Songs));
        let check = |app: &App, what: &str| -> usize {
            let listing = listed(app, &app.library);
            let done: Vec<&Entry> = (listing.base.iter().copied())
                .filter(|e| e.status == EntryStatus::Done)
                .collect();
            for entries in [&listing.shown, &done] {
                let made = app.library.songs(entries, &app.artwork);
                // Twice: found, and then as kept.
                for _ in 0..2 {
                    assert_eq!(songs(app, &app.library, entries), made, "{what}");
                    assert_eq!(count_shown(app, entries), made.len(), "{what}");
                }
                assert_eq!(
                    app.library.count_shown(entries, &app.artwork),
                    made.len(),
                    "{what}"
                );
            }
            songs(app, &app.library, &listing.shown).len()
        };
        let dirt = "music/dirt-alice-in-chains";
        let search = |app: &mut App, query: &str| {
            app.library.update(Message::Search(query.into()));
        };
        search(&mut app, "alice chains");
        let stored = check(&app, "the stored tracks");
        // Dirt's list comes.
        let wants = crate::screens::wanted(&app);
        let _ = app
            .artwork
            .refresh(&wants, app.repo.library(), &app.lookups);
        let all = check(&app, "with the lists");
        assert!(all > stored, "{all} with the lists, {stored} without");
        for query in ["the", "river", "", "alice chains"] {
            search(&mut app, query);
            check(&app, query);
        }
        // Dirt under another status is in another chip's count.
        app.apply(crate::repo::Operation::SetStatus {
            id: dirt.into(),
            status: EntryStatus::Want,
        });
        check(&app, "after a change to the library");
        app.artwork.forced_tracks = Some(crate::artwork::ForcedTracks::Failed);
        check(&app, "with the lists failed");
        app.artwork.retry_tracks(dirt);
        assert!(check(&app, "with Dirt's list gone") < all);
    }

    #[test]
    fn a_songs_search_of_a_title_finds_an_unrated_album_track() {
        let mut app = App::new(crate::screens::Screen::Library);
        app.library
            .update(Message::ShowType(Some(MediaType::Music)));
        app.library.update(Message::MusicTab(MusicTab::Songs));
        let library = app.repo.library();
        // Dam That River is on Dirt's list and not rated; no word names
        // the artist, so every album's list is asked for.
        app.library.update(Message::Search("that river".into()));
        let wants = crate::screens::wanted(&app);
        let albums = library
            .entries
            .iter()
            .filter(|e| e.media == MediaType::Music && !crate::music::is_song(e))
            .count();
        assert_eq!(wants.tracks.len(), albums);
        let _ = app.artwork.refresh(&wants, library, &app.lookups);
        let listing = app.library.listing(library, app.today);
        let songs = app.library.songs(&listing.shown, &app.artwork);
        let titles: Vec<&str> = songs.iter().map(|s| s.title()).collect();
        assert_eq!(titles, ["Dam That River"]);
        assert_eq!(songs[0].entry().title, "Dirt", "it opens its album");
        assert_eq!(app.library.count_shown(&listing.shown, &app.artwork), 1);
        // Albums and Artists still list what the search finds by itself.
        for tab in [MusicTab::Albums, MusicTab::Artists] {
            assert!(app.library.shown_in_tab(&listing, tab).is_empty());
        }
    }

    #[test]
    fn a_short_list_after_a_long_one_asks_for_all_its_covers() {
        let mut app = App::new(crate::screens::Screen::Library);
        app.library
            .update(Message::ShowType(Some(MediaType::Music)));
        app.library.update(Message::MusicTab(MusicTab::Albums));
        // A long list's size; the next list fits on screen and, iced
        // reporting only a scroll area that scrolls, never says its own.
        app.library.update(Message::Scrolled(Scroll {
            offset: 0.0,
            viewport: 900.0,
            content: 30_000.0,
        }));
        app.library.update(Message::MusicTab(MusicTab::Songs));
        let order = app
            .library
            .cover_order(app.repo.library(), app.today, &app.artwork);
        let wants = crate::screens::wanted(&app);
        assert!(order.iter().all(|id| wants.covers.contains(id)));
    }

    /// Shift+← and Shift+→, a side-scroll and Shift+wheel step through
    /// Music's tabs, wrapping, as on the Coming soon page; an artist's page
    /// and the other types have no tabs to step.
    #[test]
    fn keys_and_the_wheel_step_through_musics_tabs() {
        use crate::app::Message as AppMessage;
        use iced::keyboard::key::Named;
        use iced::keyboard::{Key, Modifiers};
        use iced::mouse::ScrollDelta;
        use std::time::{Duration, Instant};

        let mut app = App::new(crate::screens::Screen::Library);
        let _ = app.update(AppMessage::Library(Message::ShowType(Some(
            MediaType::Music,
        ))));
        assert_eq!(app.library.music_tab, MusicTab::Artists);
        let key = |app: &mut App, named| {
            let _ = app.update(AppMessage::KeyPressed(
                Key::Named(named),
                Modifiers::SHIFT,
                None,
            ));
        };
        key(&mut app, Named::ArrowRight);
        assert_eq!(app.library.music_tab, MusicTab::Albums);
        key(&mut app, Named::ArrowRight);
        key(&mut app, Named::ArrowRight);
        assert_eq!(app.library.music_tab, MusicTab::Artists, "wraps forward");
        key(&mut app, Named::ArrowLeft);
        assert_eq!(app.library.music_tab, MusicTab::Songs, "wraps back");

        let start = Instant::now();
        let wheel = |app: &mut App, x: f32, y: f32, after: u64| {
            let delta = ScrollDelta::Lines { x, y };
            let _ = app.update_at(
                AppMessage::Library(Message::Wheel(delta)),
                start + Duration::from_millis(after),
            );
        };
        wheel(&mut app, 0.0, -1.0, 0);
        assert_eq!(app.library.music_tab, MusicTab::Songs, "plain scrolling");
        wheel(&mut app, -1.0, 0.0, 1000);
        assert_eq!(app.library.music_tab, MusicTab::Artists, "a side-scroll");
        wheel(&mut app, -1.0, 0.0, 1050);
        assert_eq!(app.library.music_tab, MusicTab::Artists, "one gesture");
        let _ = app.update(AppMessage::Modifiers(Modifiers::SHIFT));
        wheel(&mut app, 0.0, 1.0, 2000);
        assert_eq!(app.library.music_tab, MusicTab::Songs, "Shift+wheel");
        let _ = app.update(AppMessage::Modifiers(Modifiers::empty()));

        // Back goes to the tab before, as after a click on a segment.
        let _ = app.update(AppMessage::History(crate::history::Direction::Back));
        assert_eq!(app.library.music_tab, MusicTab::Artists);

        // The list slides to the tab at Plasma's speed, as Coming soon's
        // does, and each tab keeps where it was scrolled.
        assert_eq!(app.library.tab_slide, None, "instant in the tests");
        app.speed = crate::animation::Speed::factor(0.5);
        app.library.scroll.offset = 120.0;
        let at = start + Duration::from_secs(10);
        wheel(&mut app, -1.0, 0.0, 10_000);
        assert_eq!(app.library.music_tab, MusicTab::Albums);
        assert_eq!(app.library.scroll.offset, 0.0, "a tab not seen yet");
        let moving = app.library.tab_slide.clone().expect("a slide");
        assert_eq!(moving.position(at), 0.0, "from Artists");
        assert_eq!(moving.anchor, 1.0);
        assert!(moving.forward());
        let _ = app.view();
        let _ = app.update_at(AppMessage::Frame(at), at + Duration::from_secs(5));
        assert_eq!(app.library.tab_slide, None, "settled");
        key(&mut app, Named::ArrowLeft);
        assert_eq!(app.library.scroll.offset, 120.0, "where Artists was left");
        assert!(!app.library.tab_slide.as_ref().unwrap().forward());
        // Songs to Artists wraps forward.
        app.library.tab_slide = None;
        key(&mut app, Named::ArrowLeft);
        app.library.tab_slide = None;
        key(&mut app, Named::ArrowRight);
        assert_eq!(app.library.music_tab, MusicTab::Artists);
        assert!(app.library.tab_slide.as_ref().unwrap().forward());
        // A click on a segment swaps at once, also in the middle of a
        // slide.
        let _ = app.update(AppMessage::Library(Message::MusicTab(MusicTab::Songs)));
        assert_eq!(app.library.music_tab, MusicTab::Songs);
        assert_eq!(app.library.tab_slide, None, "a click");
        key(&mut app, Named::ArrowRight);
        assert!(app.library.tab_slide.is_some(), "a step after a click");
        let _ = app.update(AppMessage::Library(Message::MusicTab(MusicTab::Artists)));
        assert_eq!(app.library.tab_slide, None, "the same tab, clicked");
        app.speed = crate::animation::Speed::factor(0.0);

        // No tabs on an artist's page or on another type.
        app.library.artist = Some("Adele".into());
        key(&mut app, Named::ArrowRight);
        wheel(&mut app, -1.0, 0.0, 3000);
        assert_eq!(app.library.music_tab, MusicTab::Artists);
        app.library.artist = None;
        let _ = app.update(AppMessage::Library(Message::ShowType(Some(
            MediaType::Movies,
        ))));
        key(&mut app, Named::ArrowRight);
        assert_eq!(app.library.music_tab, MusicTab::Artists);
    }
}
