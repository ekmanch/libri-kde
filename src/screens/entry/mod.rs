//! An entry's details and everything that changes one: the details pane
//! beside the list, the Add and Edit dialog with its tag picker, Add to
//! plan and the delete confirmation.

pub mod artist;
mod cover;
pub mod pick;
pub mod review;
pub use cover::want_large;
pub mod details;
mod dialogs;
mod form;
pub mod seasons;
pub mod series;
mod split;
pub mod tracks;

pub use form::LOOKUP_ID;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use iced::widget::text_editor;
use iced::{Element, Task};

use crate::app::{App, Message as AppMessage};
use crate::artwork::Wants;
use crate::lookup::split::SeasonSplit;
use crate::lookup::{
    self, ArtistHit, Catalog, GamePlatform, Match, MusicList, MusicPage, MusicRequest, MusicScope,
    Record, SearchResult, Service, songs,
};
use crate::model::{
    BookFormat, Date, Entry, EntryKind, EntryStatus, Library, MediaType, PlanItem, Released,
    Season, Series, TagCategory, TagPicks, text,
};
use crate::music;
use crate::repo::{Operation, TrackPlace};
use crate::screens::library::DetailsPop;
use crate::tags::{self, PickerMessage, PickerState};
use crate::ui;

/// The dialog open over the library, if any.
#[derive(Debug)]
pub enum Dialog {
    Form(Box<Form>),
    /// The details pane's "+ Tag": the tag picker alone, over the library,
    /// on a form that holds the entry's tags. Done saves them at once;
    /// X, Esc or Close drops the changes.
    Tags(Box<Form>),
    Delete {
        id: String,
        /// The entry's own cover files in the library repo are deleted
        /// with it.
        covers: bool,
    },
    AddToPlan {
        id: String,
    },
    /// "Season 2 of Carrie is no longer listed": the lookup dropped a
    /// season the owner had set.
    SeasonDropped {
        id: String,
        season: u32,
    },
    /// The details' cover, large in the middle of the window, with Pick a
    /// cover beside it once Change cover… is pressed.
    Cover(Box<CoverView>),
    /// An artist's photo, large, with Pick a cover for it (`artist`).
    Artist(Box<artist::ArtistView>),
    /// The cover of a title Discover found, by its key: large, and no
    /// more, since the title is not in the library.
    FoundCover(String),
    /// An album's own track list, made by hand (`tracks`).
    Tracks(Box<tracks::Form>),
    /// "Is this the same album?": an album beside its possible online
    /// match (`review`).
    Review(Box<review::Review>),
}

/// The cover viewer: the entry, and Pick a cover's state.
#[derive(Debug, Default)]
pub struct CoverView {
    pub id: String,
    /// The series the viewer was opened on (Ctrl+click on a series, or
    /// its View cover): the button then chooses the series' cover.
    pub series: Option<(MediaType, String)>,
    /// Pick a cover is open beside the cover.
    pub changing: bool,
    /// The cover in use when Pick a cover opened, put back when it is
    /// left without Done.
    pub before: Option<pick::Before>,
    /// The other matches for the title, once asked for.
    pub choices: Option<SearchResult>,
    pub loading: bool,
    /// Pick a cover's own state: Upload, Fit your cover, the online
    /// cover question.
    pub pick: pick::PickState,
}

/// The Add and Edit dialog's fields. Nothing reaches the library until
/// Save.
#[derive(Debug)]
pub struct Form {
    /// The entry being edited; `None` adds a new one.
    pub editing: Option<String>,
    pub media: MediaType,
    /// The form is only the lookup, for the online match of an album: a
    /// pick goes to the Review dialog, and nothing is saved from here.
    pub matching: Option<review::Search>,
    /// The lookup's query, and the match picked from its results.
    pub query: String,
    pub picked: Option<usize>,
    pub source: Option<String>,
    /// The lookup's answer for the query on the type (and the platform),
    /// as far as it has come; `searching` while more is on its way.
    pub results: SearchResult,
    pub searching: bool,
    /// Counts the searches started, so a late answer for an earlier query
    /// is dropped.
    pub search_generation: u64,
    /// The match picked, with its details once they came.
    pub picked_match: Option<Match>,
    /// The match whose details are being fetched (a spinner on its row).
    pub fetching: Option<String>,
    /// Pick a cover's other matches, once asked for.
    pub choices: Option<SearchResult>,
    pub choices_loading: bool,
    /// Work the app starts after this update: the search debounce, the
    /// details fetch, the cover choices.
    pub pending: Vec<Pending>,
    pub title: String,
    pub creator: String,
    pub released: String,
    /// Every platform chip offered, and the ones picked.
    pub platforms: Vec<String>,
    pub platforms_on: BTreeSet<String>,
    /// The "+ Other" platform being typed.
    pub other_platform: Option<String>,
    pub formats: BTreeSet<BookFormat>,
    pub kind: EntryKind,
    pub album: String,
    /// A show's seasons (and an anime series'), edited in place.
    pub seasons: Vec<SeasonDraft>,
    /// The split the seasons are in (the entry's `seasons_from`): the
    /// entry's own, or the one a pick's seasons came in.
    pub seasons_from: Option<String>,
    /// The seasons are only the Season 1 a search hit's date gave, until
    /// the pick's details bring the real list.
    seasons_seeded: bool,
    /// The ways the sources split the show into seasons, once read
    /// (`split`); "Split into" is offered with more than one.
    pub splits: Option<Vec<SeasonSplit>>,
    /// The show and TMDB show the splits were asked for, so another asks
    /// again and a late answer for an earlier one is dropped.
    splits_key: Option<String>,
    /// Counts the changes to the TMDB show field, so the splits are read
    /// once the typing pauses.
    splits_generation: u64,
    /// The Split into dialog, open over the form: the row selected.
    pub split_dialog: Option<usize>,
    /// An anime series' TMDB show as typed: "tmdb:tv:209867", or the
    /// number alone; empty for none.
    pub tmdb: String,
    /// The season whose status menu is open.
    pub season_menu: Option<u32>,
    /// An anime's "Series or movie"; `None` for an anime from before kinds
    /// until the owner picks one.
    pub anime_kind: Option<EntryKind>,
    /// A book's page count, digits only.
    pub pages: String,
    pub series_name: String,
    pub series_number: String,
    pub status: EntryStatus,
    pub rating: Option<u8>,
    pub rating_open: bool,
    pub tags: Vec<String>,
    /// Which of a tag's categories it is ticked in on this entry, for tags
    /// in more than one category; a tag with no pick counts in all of them.
    pub tag_categories: BTreeMap<String, Vec<TagCategory>>,
    /// Tags created in this form with their categories, filed when it is
    /// saved.
    pub new_tags: Vec<(String, Vec<TagCategory>)>,
    /// Existing tags whose categories change when the form is saved
    /// ("+ Add to Actors", the categories dialog).
    pub recategorized: BTreeMap<String, Vec<TagCategory>>,
    /// The match's tag suggestions not taken yet.
    pub suggested: Vec<Suggestion>,
    /// The cover the entry shows when it is not its match's own: the
    /// lookup id of another match, or one of the owner's files (`covers`).
    pub cover_from: Option<String>,
    /// The owner's file was picked over a cover the lookup has.
    pub cover_keep_mine: Option<bool>,
    /// Pick a cover, open over the form.
    pub cover_dialog: bool,
    /// A song whose album is in the library: the album Pick a cover works
    /// on, since the song shows its cover.
    pub cover_album: Option<String>,
    pub pick: pick::PickState,
    /// A game lookup narrowed to one platform, and its picker.
    pub platform_filter: Option<String>,
    /// The date the picked platforms gave a game, while Released still
    /// reads it: a date typed over it is the owner's and stays.
    pub platform_date: Option<String>,
    pub platform_open: bool,
    pub platform_query: String,
    /// "Look up again": the lookup pane open in Edit.
    pub again: bool,
    /// A pick in Edit replaced the lookup's fields ("Details fetched
    /// online").
    pub fetched: bool,
    /// The year came from the ebook edition, so it may be a reprint's.
    pub ebook_note: bool,
    pub description: text_editor::Content,
    pub note: String,
    /// Only wanted in its season: hidden from the main lists unless the
    /// Seasonal filter is on. Off for a new entry.
    pub seasonal_only: bool,
    /// "Also add to plan", a plan id.
    pub also_plan: Option<String>,
    pub picker: Option<PickerState>,
    pub new_tag: Option<NewTag>,
    /// A tag's categories being edited (right-click › Categories… or Move
    /// to another group…).
    pub categories: Option<CategoriesDialog>,
    /// The phone's replace question, asked on Save (D12, D13).
    pub replace: Option<Replace>,
    /// The answer, once given.
    pub replace_answer: Option<ReplaceChoice>,
    /// Music's lookup: the matching artists, the artist open, the paging.
    pub music: MusicLookup,
}

/// The music lookup's state beside the rows (`Form::results`): it lists
/// albums or songs as the form's "Album or song" says, a page at a time,
/// with up to three matching artists above a search's rows; opening one
/// lists only their albums or songs, newest first.
#[derive(Debug, Default)]
pub struct MusicLookup {
    /// The artists whose names match the search.
    pub artists: Vec<ArtistHit>,
    /// The artist whose list is open, in place of the search's.
    pub artist: Option<ArtistHit>,
    /// How many the list holds, when the lookup says (an artist's songs
    /// are counted once the last is listed).
    pub total: Option<usize>,
    /// Where the next page starts; `None` at the end.
    pub next: Option<usize>,
    /// The next page is on its way ("Loading more…").
    pub loading_more: bool,
    /// The next page did not come.
    pub more_failed: bool,
    /// When the albums of rows that came without a date came out, by the
    /// album's id, as they are asked after the rows.
    pub years: HashMap<String, Released>,
    /// The albums whose dates were asked already.
    pub asked_years: HashSet<String>,
    /// The albums whose ask was answered, with facts or without: a song
    /// is checked once each of its releases is.
    pub answered: HashSet<String>,
    /// A state held for a look (the captures and the tour), which the
    /// fake's instant answers never show.
    pub held: Option<Held>,
    /// The search the date asks belong to: they stop once another starts.
    pub epoch: Epoch,
    /// What kind of record those albums are, asked with their dates.
    pub records: HashMap<String, Record>,
    /// The extended search: whether the lists are the second catalog's.
    pub extended: Extended,
    /// Everything the list has loaded, as the catalog gave it: the rows
    /// (`Form::results`) are made from it, the songs one row per song and
    /// artist (`Form::regroup`).
    pub hits: Vec<Match>,
    /// The songs of the list with their releases, in the rows' order
    /// before the filter; empty for albums.
    pub groups: Vec<songs::Group>,
    /// The group of each row, while the rows are songs.
    pub row_groups: Vec<usize>,
    /// The song whose releases are listed in place of the rows
    /// ("2 versions ›"), by its group's key.
    pub versions: Option<String>,
    /// What is typed in the filter of an artist's songs.
    pub filter: String,
}

/// A state of the song lists held for a look (`Message::HoldSongs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// The releases are still being checked: no song is settled.
    Checking,
    /// An artist's songs are still coming: so many of so many.
    Loading { loaded: usize, total: usize },
}

/// Where the music lookup's extended search stands. Its link asks the
/// second catalog for the list on show; once that answers, every list
/// (the search's, an artist's, a song's releases) is the second catalog's
/// until "Back to standard results" or other words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Extended {
    /// The standard results; the link is offered.
    #[default]
    Idle,
    /// The second catalog is being asked ("Searching…"); the standard
    /// rows stay meanwhile.
    Searching,
    /// The lists are the second catalog's ("Extended results").
    On,
    /// It could not be asked; the link stays, to try again.
    Failed(lookup::FailureKind),
}

/// The generation of the music search a date ask belongs to, shared with
/// the task that asks.
#[derive(Debug, Clone, Default)]
pub struct Epoch(Arc<AtomicU64>);

impl Epoch {
    fn set(&self, generation: u64) {
        self.0.store(generation, Ordering::Relaxed);
    }

    fn is(&self, generation: u64) -> bool {
        self.0.load(Ordering::Relaxed) == generation
    }
}

impl PartialEq for Epoch {
    fn eq(&self, other: &Epoch) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl MusicLookup {
    /// The album a row's year is read from: its own id, or a song's
    /// album's.
    pub fn album_key(found: &Match) -> &str {
        found.album_source.as_deref().unwrap_or(&found.source)
    }

    /// A row's release: its own, else its album's once asked.
    pub fn released(&self, found: &Match) -> Option<Released> {
        found
            .released
            .or_else(|| self.years.get(MusicLookup::album_key(found)).copied())
    }

    /// A hit with what was asked about its album since: the date and the
    /// kind of record.
    fn with_album_facts(&self, found: &Match) -> Match {
        let key = MusicLookup::album_key(found);
        Match {
            released: self.released(found),
            record: found.record.or_else(|| self.records.get(key).copied()),
            ..found.clone()
        }
    }

    /// Whether a release's date and kind are in: its own, or its album's
    /// ask answered.
    fn known(&self, found: &Match) -> bool {
        self.held != Some(Held::Checking)
            && (found.released.is_some() || self.answered.contains(MusicLookup::album_key(found)))
    }

    /// An artist's songs are still coming, page after page: more songs,
    /// and more releases of the songs listed, may follow. A page that
    /// failed ends the wait ("Could not load more.").
    pub fn loading_songs(&self) -> bool {
        self.artist.is_some()
            && (matches!(self.held, Some(Held::Loading { .. }))
                || ((self.next.is_some() || self.loading_more) && !self.more_failed))
    }

    /// A song of the list is not settled yet: its row may still change.
    pub fn checking(&self) -> bool {
        self.groups.iter().any(|group| !group.checked)
    }

    /// The catalog the lists are read from.
    pub fn catalog(&self) -> Catalog {
        if self.extended == Extended::On {
            Catalog::Extended
        } else {
            Catalog::Standard
        }
    }

    /// The standard results again, and the link offered; an answer of
    /// the second catalog still on its way is dropped by its generation
    /// or its catalog.
    fn drop_extended(&mut self) {
        self.extended = Extended::Idle;
    }

    /// The song whose releases are listed, when one is.
    pub fn versions_open(&self) -> Option<&songs::Group> {
        let key = self.versions.as_deref()?;
        self.groups.iter().find(|group| group.key == key)
    }

    /// How many releases the song of row `index` is on, once that can be
    /// said: in a search when the song is settled, so the count, the link
    /// and the original come together; in an artist's songs as soon as
    /// the releases found are known, the list they open saying that more
    /// may come. 1 until then, for an album's row and inside a song's
    /// releases.
    pub fn versions_of(&self, index: usize) -> usize {
        if self.versions.is_some() {
            return 1;
        }
        self.row_groups
            .get(index)
            .and_then(|group| self.groups.get(*group))
            .filter(|group| {
                group.checked
                    || (self.artist.is_some() && group.versions.iter().all(|m| self.known(m)))
            })
            .map_or(1, |group| group.versions.len())
    }

    /// The section a row of an artist's songs opens: the first row of
    /// each.
    pub fn section_at(&self, index: usize) -> Option<songs::Section> {
        if self.artist.is_none() || self.versions.is_some() {
            return None;
        }
        let section = |row: usize| {
            self.row_groups
                .get(row)
                .and_then(|group| self.groups.get(*group))
                .map(songs::Group::section)
        };
        let own = section(index)?;
        (index == 0 || section(index - 1) != Some(own)).then_some(own)
    }
}

/// Text in the TMDB show field that names no show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAShow;

/// Work a form change asks the app to start.
#[derive(Debug, Clone, PartialEq)]
pub enum Pending {
    /// Typing paused: the search starts after the debounce, unless more
    /// typing came.
    Debounce(u64),
    Search {
        generation: u64,
        query: String,
        media: MediaType,
        platform: Option<GamePlatform>,
    },
    Details(Box<Match>),
    CoverChoices {
        title: String,
        media: MediaType,
        creator: Option<String>,
    },
    /// A page of the music lookup.
    Music {
        generation: u64,
        request: MusicRequest,
    },
    /// The filter of an artist's songs takes the keyboard.
    FocusFilter,
    /// The dates of the albums of music rows that came without one, asked
    /// one by one until another search starts.
    MusicYears {
        albums: Vec<String>,
        epoch: Epoch,
        generation: u64,
    },
    /// The lookup's list back at its top: another list is in it.
    ScrollTop,
    /// The TMDB show field changed: the splits are read after a pause.
    SplitsDebounce(u64),
    /// The splits of the show `source` for the form's entry as it stands.
    Splits {
        key: String,
        source: String,
        entry: Box<Entry>,
    },
}

/// What a form change needs of the app: the library, the day, the default
/// platform and the lookups.
pub struct Context<'a> {
    pub library: &'a Library,
    pub today: Date,
    pub platform: Option<&'a str>,
    pub service: &'a Service,
    /// IGDB's platforms, once loaded.
    pub platforms: Option<Vec<GamePlatform>>,
    /// The lookup id the edited entry was matched to on this computer,
    /// when it carries none itself.
    pub matched: Option<String>,
    /// The fetched track lists, for the disc of a song rated on its album.
    pub artwork: &'a crate::artwork::Artwork,
}

impl Context<'_> {
    /// The platform a game lookup is narrowed to, as the lookup knows it;
    /// one by name alone before the list is loaded.
    fn platform_of(&self, form: &Form) -> Option<GamePlatform> {
        let name = form.platform_filter.as_deref()?;
        Some(
            self.platforms
                .iter()
                .flatten()
                .find(|p| p.name == name)
                .cloned()
                .unwrap_or_else(|| GamePlatform {
                    id: 0,
                    name: name.to_owned(),
                    aka: Vec::new(),
                }),
        )
    }
}

/// Typing pauses this long before the lookup is asked.
pub const DEBOUNCE: Duration = Duration::from_millis(400);
/// How long after the last keystroke in the note popover the note is
/// saved (2026-11-07): the note saves as it is typed, one change per
/// pause rather than one per key.
pub const NOTE_DEBOUNCE: Duration = Duration::from_millis(800);

/// The question asked when saved music overlaps what is being saved
/// (mockup: Library › Add: a song from a saved album, Add: an album with
/// saved songs): what overlaps, and the answer picked so far.
#[derive(Debug, Clone)]
pub struct Replace {
    pub overlap: Overlap,
    pub pick: ReplaceChoice,
}

/// What a save overlaps.
#[derive(Debug, Clone)]
pub enum Overlap {
    /// D12: an album whose songs are saved as entries.
    Songs { album: String, songs: Vec<String> },
    /// D13: a song whose album is saved. `rating` is the song's, which
    /// "Rate it on the album" stores in the album's tracks.
    Album {
        album: String,
        album_id: String,
        song: String,
        adding: bool,
        rating: Option<u8>,
    },
}

/// An answer to the overlap question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceChoice {
    /// The song's rating goes in the album's tracks; no new entry.
    RateOnAlbum,
    /// Save it as its own entry beside what overlaps.
    KeepBoth,
    /// Delete what overlaps: the album, or the songs into the album.
    Replace,
}

impl Overlap {
    /// The answers, in the dialog's order: "Rate it on the album" first
    /// when adding a song, "Replace songs with album" first for an album.
    pub fn choices(&self) -> &'static [ReplaceChoice] {
        use ReplaceChoice::*;
        match self {
            Overlap::Songs { .. } => &[Replace, KeepBoth],
            Overlap::Album { adding: true, .. } => &[RateOnAlbum, KeepBoth, Replace],
            Overlap::Album { .. } => &[KeepBoth, Replace],
        }
    }

    /// Whether `choice` can be picked: only a rated song can be rated on
    /// its album, since only rated tracks are stored.
    pub fn can(&self, choice: ReplaceChoice) -> bool {
        choice != ReplaceChoice::RateOnAlbum
            || matches!(
                self,
                Overlap::Album {
                    rating: Some(_),
                    ..
                }
            )
    }
}

impl Replace {
    /// The question with its first answer that can be picked selected.
    pub fn new(overlap: Overlap) -> Replace {
        let pick = overlap
            .choices()
            .iter()
            .copied()
            .find(|&c| overlap.can(c))
            .unwrap_or(ReplaceChoice::KeepBoth);
        Replace { overlap, pick }
    }
}

/// A tag the lookup suggests: the tag, and the categories it would go in
/// when it is a person, a language or a platform, or a genre the library
/// has in several categories but not the type's genre one. None for a genre
/// the library has no tag for; two for a new director who also stars.
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub tag: String,
    pub categories: Vec<TagCategory>,
}

/// One season in the form: its number, the date as typed, and its
/// status. A season added here, or whose date was changed here, is saved
/// as manual.
#[derive(Debug, Clone, PartialEq)]
pub struct SeasonDraft {
    pub number: u32,
    pub released: String,
    pub status: Option<EntryStatus>,
    pub fresh: Option<bool>,
    pub manual: Option<bool>,
    /// The date as loaded, to tell a change.
    pub loaded: String,
}

impl SeasonDraft {
    fn from_season(season: &Season) -> SeasonDraft {
        let released = season.released.map(|r| r.to_string()).unwrap_or_default();
        SeasonDraft {
            number: season.season,
            released: released.clone(),
            status: season.status,
            fresh: season.fresh,
            manual: season.manual,
            loaded: released,
        }
    }

    /// A season added in the form: the next number, Not set, no date.
    fn new(number: u32) -> SeasonDraft {
        SeasonDraft {
            number,
            released: String::new(),
            status: None,
            fresh: None,
            manual: Some(true),
            loaded: String::new(),
        }
    }

    pub fn released(&self) -> Option<Released> {
        Released::parse(self.released.trim())
    }

    pub fn is_valid(&self) -> bool {
        self.released.trim().is_empty() || self.released().is_some()
    }

    pub fn to_season(&self) -> Season {
        let changed = self.released.trim() != self.loaded;
        Season {
            season: self.number,
            released: self.released(),
            status: self.status,
            fresh: self.fresh,
            manual: (self.manual == Some(true) || changed).then_some(true),
        }
    }
}

/// Confirming a new tag and picking its categories: one or several,
/// Season alone.
#[derive(Debug, Clone)]
pub struct NewTag {
    pub name: String,
    pub categories: Vec<TagCategory>,
}

/// Editing a tag's categories: the categories as chips, at least one
/// picked, Season alone.
#[derive(Debug, Clone)]
pub struct CategoriesDialog {
    pub tag: String,
    pub draft: Vec<TagCategory>,
    /// Opened with "+ Add to another category": the categories added are
    /// ticked for the tag on this entry when the dialog is saved.
    pub tick_added: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    // The details pane.
    SetStatus(String, EntryStatus),
    SetRating(String, Option<u8>),
    ToggleDetailsRating,
    /// An album track's rating picker, by the track's row in the list.
    ToggleTrackRating(usize),
    /// A rating picked there, with how the track is found among the
    /// stored ones.
    RateTrack {
        album: String,
        title: String,
        track_id: Option<String>,
        place: TrackPlace,
        rating: Option<u8>,
    },
    /// A disc's row in the details: opens or closes it.
    ToggleDisc(String, u32),
    /// Retry on "Couldn't load the track list.".
    RetryTracks(String),
    /// "+ Add tracks manually" and Edit tracks: the Tracks dialog on an
    /// album without an online match, and what happens in it.
    EditTracks(String),
    Tracks(tracks::Message),
    /// An album's possible online match: its card, and the Review dialog.
    Review(review::Message),
    Add,
    /// Add with the type and the title typed: a series' "+ Add".
    AddWithTitle(MediaType, String),
    /// Add prefilled from a match that was never searched for: a Discover
    /// item's "+ Add" or "Add to library".
    AddFromMatch(Box<Match>),
    /// The form takes `found` as its pick, as a row of the lookup would.
    PickMatch(Box<Match>),
    // The lookup pane: Look up again, the platform filter, the cover.
    LookAgain,
    CancelLookAgain,
    OpenCover,
    CloseCover,
    /// The cover of another match, or `None` for the match's own.
    PickCover(Option<String>),
    TogglePlatformPicker,
    PlatformQuery(String),
    PickPlatform(Option<String>),
    /// "Try again" in the lookup pane.
    RetryLookup,
    /// The lookup's list was scrolled; `true` when near its end, so the
    /// music lookup's next page is asked for.
    LookupScrolled(bool),
    /// A page of the music lookup came.
    MusicPage {
        generation: u64,
        request: MusicRequest,
        result: Result<MusicPage, lookup::Failure>,
    },
    /// The date of a music row's album came, and what kind of record it
    /// is.
    MusicYear {
        album: String,
        released: Option<Released>,
        record: Option<Record>,
    },
    /// "Try extended search": the second music catalog is asked.
    ExtendedSearch,
    /// "Back to standard results".
    StandardResults,
    /// A song row's "2 versions ›": its releases, in place of the rows.
    OpenVersions(usize),
    /// Holds the song lists in a state for a look (the captures and the
    /// tour); `None` lets go.
    HoldSongs(Option<Held>),
    /// The filter of an artist's songs was typed in.
    SongFilter(String),
    /// A matching artist's "All albums ›" or "All songs ›".
    OpenArtist(usize),
    /// "‹ Back to results for …": the search's list again.
    BackToResults,
    /// Shift+← or Shift+→ with the music lookup open, whether or not a
    /// widget took it.
    ScopeKeyPressed(isize),
    /// The same, and whether the search field has focus: the music
    /// lookup's Albums | Songs switch.
    ScopeKey {
        step: isize,
        focused: bool,
    },
    /// "Try again" in the platform picker.
    RetryPlatforms,
    /// The debounce after typing ran out.
    Debounce(u64),
    /// The lookup answered, in part or in full.
    SearchStep {
        generation: u64,
        result: SearchResult,
    },
    /// A picked match's details came.
    Details {
        source: String,
        result: Result<Box<Match>, lookup::Failure>,
    },
    /// Pick a cover's other matches came.
    CoverChoices {
        title: String,
        result: SearchResult,
    },
    Edit(String),
    /// The details' "+ Tag": the tag picker alone.
    EditTags(String),
    /// The details' picker's Done: the tags as one change.
    SaveTags,
    /// A popover of the details pane: opens it, or closes it when it is
    /// the open one.
    TogglePop(DetailsPop),
    /// The open popover's X, a click outside it, or Esc.
    ClosePop,
    /// Typing in the note popover.
    NoteEdit(text_editor::Action),
    /// The pause after typing in the note ran out: the note is saved.
    NoteDebounce(u64),
    /// Saves the note as typed, when it changed.
    SaveNote,
    Delete(String),
    AddToPlan(String),
    Close,
    // The cover viewer.
    /// The pointer is over the cover in details: its sharper copy for the
    /// viewer is fetched already.
    WarmCover(String),
    ViewCover(String),
    /// The same on a title Discover found, by its key: the cover alone.
    ViewFoundCover(String),
    /// The same on a series: the cover of the part that stands for it.
    ViewSeriesCover {
        id: String,
        media: MediaType,
        name: String,
    },
    /// Choose series cover…: the Series cover dialog, in the viewer's
    /// place.
    ChooseSeriesCover,
    /// ‹ or › beside the cover, or the Left and Right keys: the cover of
    /// the part before or after in the series.
    StepCover(isize),
    /// Change cover…: opens Pick a cover beside the cover.
    ChangeCover,
    /// Pick a cover's Done, or Enter: the pick stays, and the cover is
    /// alone again.
    DoneChangingCover,
    /// A choice in the viewer: another match's cover, one of the owner's
    /// files, or `None` for the match's own. Saved at once, and put
    /// back when the picker is left without Done.
    SetCover(Option<String>),
    /// Pick a cover's own doings: Upload, Fit your cover, the online
    /// cover question.
    Covers(pick::Message),
    /// The artist's photo viewer and its Pick a cover.
    Artist(artist::Message),
    /// The Delete dialog's "Also delete its cover file".
    ToggleDeleteCovers,
    /// The viewer's other matches came.
    ViewerChoices {
        id: String,
        result: SearchResult,
    },
    // The form.
    Type(MediaType),
    Query(String),
    Pick(usize),
    /// Moves the picked match up or down (the arrow keys).
    MovePick(isize),
    Manual,
    Title(String),
    Creator(String),
    Released(String),
    TogglePlatform(String),
    OpenOtherPlatform,
    OtherPlatform(String),
    AddOtherPlatform,
    ToggleFormat(BookFormat),
    Kind(EntryKind),
    Album(String),
    Status(EntryStatus),
    ToggleRating,
    Rate(Option<u8>),
    /// A tag's chip in the Tags box: the whole tag, or one role of a tag
    /// in several categories.
    RemoveTag(String, Option<TagCategory>),
    AddSuggested(Suggestion),
    Description(text_editor::Action),
    Note(String),
    ToggleSeasonalOnly,
    AlsoPlan(Option<String>),
    Save,
    // The form's tag picker, the new-tag confirmation and the categories
    // dialog.
    OpenPicker,
    ClosePicker,
    Picker(PickerMessage),
    PickerClear,
    CreateTag,
    /// A category chip in the new-tag dialog: toggled; Season starts over
    /// with it, and another after Season does too.
    NewTagCategory(TagCategory),
    ConfirmNewTag,
    CancelNewTag,
    /// A category chip in the categories dialog.
    CategoryDraft(TagCategory),
    SaveCategories,
    CancelCategories,
    // The season editor, the anime kind, pages and series.
    SeasonDate(u32, String),
    SeasonStatus(u32, Option<EntryStatus>),
    SeasonCatchUp(u32),
    FormSeasonMenu(Option<u32>),
    /// The form asks for the ways its show can be split, when it has not.
    AskSplits,
    SplitsDue(u64),
    Splits {
        key: String,
        splits: Option<Vec<SeasonSplit>>,
    },
    /// "Split into": the dialog, the row selected in it, and its buttons.
    OpenSplit,
    SelectSplit(usize),
    UseSplit,
    CloseSplit,
    /// The TMDB show field.
    TmdbShow(String),
    RemoveSeasonDraft(u32),
    AddSeason,
    AnimeKind(EntryKind),
    Pages(String),
    SeriesName(String),
    SeriesNumber(String),
    /// The replace question: an answer picked, the action button, and
    /// Cancel (also Esc and a click outside) back to the form.
    ReplacePick(ReplaceChoice),
    ReplaceGo,
    ReplaceCancel,
    // The other dialogs.
    ConfirmDelete,
    TogglePlan(String),
    // Seasons, from the inspector and the pages.
    SetSeasonStatus {
        id: String,
        season: u32,
        status: Option<EntryStatus>,
    },
    CatchUp {
        id: String,
        season: u32,
    },
    /// The dropped-season dialog's answers.
    KeepSeason,
    RemoveSeason,
}

impl Form {
    /// An empty form for a new entry of `media`.
    pub fn add(media: MediaType) -> Form {
        Form {
            editing: None,
            media,
            matching: None,
            query: String::new(),
            picked: None,
            source: None,
            results: SearchResult {
                complete: true,
                ..SearchResult::default()
            },
            searching: false,
            search_generation: 0,
            picked_match: None,
            fetching: None,
            choices: None,
            choices_loading: false,
            pending: Vec::new(),
            title: String::new(),
            creator: String::new(),
            released: String::new(),
            platforms: Vec::new(),
            platforms_on: BTreeSet::new(),
            other_platform: None,
            formats: BTreeSet::new(),
            kind: EntryKind::Album,
            album: String::new(),
            // A show filled in by hand starts with Season 1.
            seasons: if media == MediaType::Shows {
                vec![SeasonDraft::new(1)]
            } else {
                Vec::new()
            },
            seasons_from: None,
            seasons_seeded: false,
            splits: None,
            splits_key: None,
            splits_generation: 0,
            split_dialog: None,
            tmdb: String::new(),
            season_menu: None,
            anime_kind: None,
            pages: String::new(),
            series_name: String::new(),
            series_number: String::new(),
            status: EntryStatus::Want,
            rating: None,
            rating_open: false,
            tags: Vec::new(),
            tag_categories: BTreeMap::new(),
            new_tags: Vec::new(),
            recategorized: BTreeMap::new(),
            suggested: Vec::new(),
            cover_from: None,
            cover_keep_mine: None,
            cover_dialog: false,
            cover_album: None,
            pick: pick::PickState::default(),
            platform_filter: None,
            platform_date: None,
            platform_open: false,
            platform_query: String::new(),
            again: false,
            fetched: false,
            ebook_note: false,
            description: text_editor::Content::new(),
            note: String::new(),
            seasonal_only: false,
            also_plan: None,
            picker: None,
            new_tag: None,
            categories: None,
            replace: None,
            replace_answer: None,
            music: MusicLookup::default(),
        }
    }

    /// The form filled in from an existing entry.
    pub fn edit(entry: &Entry) -> Form {
        let platforms = text::split_platforms(entry.platform.as_deref());
        Form {
            editing: Some(entry.id.clone()),
            source: entry.source.clone(),
            cover_from: entry.cover_from.clone(),
            cover_keep_mine: entry.cover_keep_mine,
            title: entry.title.clone(),
            creator: entry.creator.clone().unwrap_or_default(),
            released: entry.released.map(|r| r.to_string()).unwrap_or_default(),
            platforms_on: platforms.iter().cloned().collect(),
            platforms,
            formats: entry.formats.iter().flatten().copied().collect(),
            kind: entry.kind.unwrap_or(EntryKind::Album),
            album: entry.album.clone().unwrap_or_default(),
            seasons: entry
                .season_list()
                .iter()
                .map(SeasonDraft::from_season)
                .collect(),
            seasons_from: entry.seasons_from.clone(),
            seasons_seeded: false,
            tmdb: entry.tmdb.clone().unwrap_or_default(),
            anime_kind: entry
                .kind
                .filter(|k| matches!(k, EntryKind::Series | EntryKind::Movie)),
            pages: entry.pages.map(|p| p.to_string()).unwrap_or_default(),
            series_name: entry
                .series
                .as_ref()
                .map(|s| s.name.clone())
                .unwrap_or_default(),
            series_number: entry
                .series
                .as_ref()
                .and_then(|s| s.number)
                .map(|n| n.to_string())
                .unwrap_or_default(),
            status: entry.status,
            rating: entry.rating,
            tags: entry.tags.clone(),
            tag_categories: entry
                .tag_categories
                .iter()
                .flat_map(|picks| picks.0.iter().cloned())
                .collect(),
            description: text_editor::Content::with_text(&entry.description),
            note: entry.note.clone(),
            seasonal_only: entry.seasonal_only,
            ..Form::add(entry.media)
        }
    }

    /// The lookup's results for the current query and type.
    pub fn matches(&self) -> &[Match] {
        &self.results.matches
    }

    /// Every row of the lookup's list, as the arrow keys walk it.
    pub fn rows(&self) -> impl Iterator<Item = &Match> {
        self.matches().iter()
    }

    /// Whether extended search is offered: after every finished music
    /// search, with rows or without, in an artist's list and a song's
    /// releases too, until the extended results are on show.
    pub fn offers_extended(&self) -> bool {
        self.media == MediaType::Music
            && (self.editing.is_none() || self.again)
            && !self.query.trim().is_empty()
            && !self.searching
            && self.lookup_state() == lookup::LookupState::Results
            && self.music.extended != Extended::On
    }

    /// Asks the second music catalog for the list on show (the search's
    /// or the open artist's): at once from the fake or when the answer is
    /// remembered. The standard rows stay until it answers.
    fn extended_search(&mut self, ctx: &Context) {
        if !self.offers_extended() || self.music.extended == Extended::Searching {
            return;
        }
        let request = MusicRequest {
            list: self.music_list(),
            scope: self.scope(),
            cursor: 0,
            catalog: Catalog::Extended,
        };
        self.music.extended = Extended::Searching;
        let ready = if ctx.service.is_instant() {
            Some(ctx.service.music_page(&request))
        } else {
            ctx.service.cached_music(&request).map(Ok)
        };
        if let Some(result) = ready {
            self.music_answer(self.search_generation, request, result, ctx);
            return;
        }
        self.pending.push(Pending::Music {
            generation: self.search_generation,
            request,
        });
    }

    /// "Back to standard results": the standard catalog's results for the
    /// same words. An artist of the second catalog is no artist of the
    /// first, so the list is the search's again.
    fn standard_results(&mut self, ctx: &Context) {
        if self.music.extended != Extended::On {
            return;
        }
        self.music.drop_extended();
        self.music.artist = None;
        self.picked = None;
        self.music_search(ctx, true);
    }

    /// How many albums or songs the music list holds, a song counted
    /// once however many releases it is on: an artist's songs as they are
    /// loaded, a search's by the catalog's count less the releases folded
    /// into the songs so far. `None` while an artist's albums are not
    /// counted.
    pub fn music_count(&self) -> Option<usize> {
        let music = &self.music;
        if self.scope() != MusicScope::Songs {
            return music
                .total
                .or_else(|| music.next.is_none().then_some(music.hits.len()));
        }
        let songs = music.groups.len();
        if music.artist.is_some() {
            return Some(songs);
        }
        let folded = music.hits.len().saturating_sub(songs);
        Some(
            music
                .total
                .unwrap_or(music.hits.len())
                .saturating_sub(folded)
                .max(songs),
        )
    }

    /// The rows from what the music list has loaded: an album each as it
    /// came; the songs one row per song and artist (`lookup::songs`), a
    /// search's ranked by the words typed and an artist's in their
    /// sections, narrowed by the filter; or, with a song's releases open,
    /// those. Run again whenever a page, an album's date or kind, the
    /// filter or the open song changes; the picked row stays picked, and
    /// in a search stays where it is.
    fn regroup(&mut self) {
        if self.media != MediaType::Music {
            return;
        }
        let query = self.query.trim().to_owned();
        let songs_listed = self.scope() == MusicScope::Songs;
        let music = &mut self.music;
        music.row_groups.clear();
        if !songs_listed {
            music.groups.clear();
            music.versions = None;
            self.results.matches = music.hits.clone();
        } else {
            // The picked song and its row, which stays where it is while
            // a search's rows settle.
            let pinned = self
                .picked
                .filter(|_| music.artist.is_none() && music.versions.is_none())
                .and_then(|row| Some((row, music.groups.get(*music.row_groups.get(row)?)?)))
                .map(|(row, group)| (row, group.key.clone()));
            let mut groups = songs::group(music.hits.iter().map(|m| music.with_album_facts(m)));
            // A song is settled, its original told, once every release
            // found is known and no more are on their way.
            let whole = !music.loading_songs();
            for group in &mut groups {
                if whole && group.versions.iter().all(|m| music.known(m)) {
                    group.settle();
                }
                // The song the form was filled from keeps showing the
                // release picked.
                if let Some(picked) = &self.picked_match
                    && let Some(at) = group
                        .versions
                        .iter()
                        .position(|m| m.source == picked.source)
                {
                    group.shown = at;
                }
            }
            if music.artist.is_some() {
                songs::by_section(&mut groups);
            } else {
                songs::rank(&mut groups, &query);
                if let Some((row, key)) = pinned
                    && let Some(at) = groups.iter().position(|group| group.key == key)
                {
                    let group = groups.remove(at);
                    groups.insert(row.min(groups.len()), group);
                }
            }
            music.groups = groups;
            let mut rows: Vec<Match> = Vec::new();
            if let Some(open) = music.versions_open() {
                rows.extend(open.releases().into_iter().map(|m| Match {
                    title: songs::base_title(&m.title).to_owned(),
                    ..m.clone()
                }));
            } else {
                music.versions = None;
                let filter = if music.artist.is_some() {
                    music.filter.trim()
                } else {
                    ""
                };
                for (index, group) in music.groups.iter().enumerate() {
                    if filter.is_empty() || songs::title_holds(group, filter) {
                        rows.push(group.row());
                        music.row_groups.push(index);
                    }
                }
            }
            self.results.matches = rows;
        }
        self.picked = self.picked_match.as_ref().and_then(|p| {
            self.results
                .matches
                .iter()
                .position(|m| m.source == p.source)
        });
    }

    /// The match the form was filled from, while its id is the form's.
    pub fn own_match(&self) -> Option<&Match> {
        self.picked_match
            .as_ref()
            .filter(|m| Some(m.source.as_str()) == self.source.as_deref())
    }

    /// The matches whose covers Pick a cover offers: the match's own
    /// first, then the other matches for the title, one of each image.
    pub fn cover_choices(&self) -> Vec<Match> {
        let own = self.own_match().cloned();
        let own_url = own
            .as_ref()
            .and_then(|m| m.cache_cover_url().map(str::to_owned));
        let others = self
            .choices
            .iter()
            .flat_map(|r| r.matches.iter())
            .filter(|m| Some(m.source.as_str()) != self.source.as_deref())
            .filter(|m| m.cache_cover_url().is_none() || m.cache_cover_url() != own_url.as_deref())
            .cloned();
        own.into_iter().chain(others).collect()
    }

    /// Whether an edited anime keeps its TMDB show through Save: still an
    /// anime, and not marked a movie (`entry`).
    pub fn keeps_tmdb(&self) -> bool {
        self.media == MediaType::Anime && self.anime_kind != Some(EntryKind::Movie)
    }

    /// The image the cover spot shows: a picked cover's, else the match's
    /// own; `None` for an entry whose cover comes from the resolver.
    pub fn cover_url(&self) -> Option<String> {
        if let Some(cover_from) = &self.cover_from {
            // One of the owner's files is its own image.
            if crate::covers::repo_path(cover_from).is_some() {
                return Some(cover_from.clone());
            }
            return self
                .cover_choices()
                .iter()
                .find(|m| m.cover_from() == cover_from)
                .and_then(|m| m.cache_cover_url().map(str::to_owned));
        }
        self.own_match()
            .and_then(|m| m.cache_cover_url().map(str::to_owned))
    }

    /// The pane's state from the search's answer: looking up while nothing
    /// has come, else what the answer says.
    pub fn lookup_state(&self) -> lookup::LookupState {
        if self.query.trim().is_empty() {
            return lookup::LookupState::Results;
        }
        if self.searching && self.results.matches.is_empty() {
            return lookup::LookupState::Loading;
        }
        self.results.state()
    }

    /// Asks the lookups for the query on the type (and the platform): at
    /// once from the fake, after the debounce from the providers, unless
    /// the answer is remembered from this session. The rows on screen stay
    /// while a refined query is on its way.
    fn search(&mut self, ctx: &Context) {
        self.music.drop_extended();
        if self.media == MediaType::Music {
            self.music_search(ctx, false);
            return;
        }
        self.search_generation += 1;
        self.fetching = None;
        let query = self.query.trim().to_owned();
        if query.is_empty() {
            self.results = SearchResult {
                complete: true,
                ..SearchResult::default()
            };
            self.searching = false;
            return;
        }
        let platform = ctx.platform_of(self);
        if ctx.service.is_instant() {
            self.results = ctx.service.search(&query, self.media, platform.as_ref());
            self.searching = false;
            return;
        }
        let key = Service::key(&query, self.media, platform.as_ref());
        if let Some(cached) = ctx.service.cached(&key) {
            self.results = cached;
            self.searching = false;
            return;
        }
        self.searching = true;
        self.pending.push(Pending::Debounce(self.search_generation));
    }

    /// The music lookup's scope: the form's "Album or song".
    pub fn scope(&self) -> MusicScope {
        MusicScope::of(self.kind)
    }

    /// The list the music lookup shows: the open artist's, else the
    /// search's.
    fn music_list(&self) -> MusicList {
        match &self.music.artist {
            Some(artist) => MusicList::Artist {
                source: artist.source.clone(),
                name: artist.name.clone(),
            },
            None => MusicList::Search(self.query.trim().to_owned()),
        }
    }

    /// The music lookup's first page, for the query typed (after the
    /// debounce, the rows on screen kept meanwhile) or, with `now`, for
    /// another scope or list (asked at once, the rows cleared and the list
    /// back at its top). The fake and a remembered page answer on the spot.
    fn music_search(&mut self, ctx: &Context, now: bool) {
        self.search_generation += 1;
        // An ask of the second catalog still on its way was for the list
        // before this one.
        if self.music.extended != Extended::On {
            self.music.drop_extended();
        }
        // The rows stay while a typed search is on its way: the songs
        // again, not the releases of one or what a filter left.
        let narrowed = self.music.versions.take().is_some() || !self.music.filter.is_empty();
        self.music.filter.clear();
        if narrowed {
            self.regroup();
        }
        self.music.epoch.set(self.search_generation);
        // The asks the search before this one left unanswered stopped
        // with it: they are asked again when a row needs them.
        let music = &mut self.music;
        music
            .asked_years
            .retain(|album| music.answered.contains(album));
        self.fetching = None;
        self.music.next = None;
        self.music.total = None;
        self.music.loading_more = false;
        self.music.more_failed = false;
        if now {
            self.pending.push(Pending::ScrollTop);
            // An artist's songs open with their filter ready to type in.
            if self.music.artist.is_some() && self.scope() == MusicScope::Songs {
                self.pending.push(Pending::FocusFilter);
            }
        }
        let request = MusicRequest {
            list: self.music_list(),
            scope: self.scope(),
            cursor: 0,
            catalog: self.music.catalog(),
        };
        if matches!(&request.list, MusicList::Search(q) if q.is_empty()) {
            self.results = SearchResult {
                complete: true,
                ..SearchResult::default()
            };
            self.music.hits.clear();
            self.music.groups.clear();
            self.music.row_groups.clear();
            self.music.artists.clear();
            self.searching = false;
            return;
        }
        let ready = if ctx.service.is_instant() {
            Some(ctx.service.music_page(&request))
        } else {
            ctx.service.cached_music(&request).map(Ok)
        };
        if let Some(result) = ready {
            self.music_answer(self.search_generation, request, result, ctx);
            return;
        }
        self.searching = true;
        if now {
            self.results = SearchResult::default();
            self.music.hits.clear();
            self.music.groups.clear();
            self.music.row_groups.clear();
            self.music.artists.clear();
            self.pending.push(Pending::Music {
                generation: self.search_generation,
                request,
            });
        } else {
            self.pending.push(Pending::Debounce(self.search_generation));
        }
    }

    /// The music lookup's next page, when there is one and none is on its
    /// way.
    fn more_music(&mut self, ctx: &Context) {
        let Some(cursor) = self.music.next else {
            return;
        };
        if self.media != MediaType::Music || self.searching || self.music.loading_more {
            return;
        }
        let request = MusicRequest {
            list: self.music_list(),
            scope: self.scope(),
            cursor,
            catalog: self.music.catalog(),
        };
        self.music.loading_more = true;
        self.music.more_failed = false;
        if ctx.service.is_instant() {
            let result = ctx.service.music_page(&request);
            self.music_answer(self.search_generation, request, result, ctx);
            return;
        }
        self.pending.push(Pending::Music {
            generation: self.search_generation,
            request,
        });
    }

    /// A page of the music lookup: the first replaces what the list had
    /// loaded and the artists, a later one adds to it, and the rows are
    /// made again (`regroup`). The second catalog's first answer while its
    /// link reads "Searching…" turns the extended results on; its failure
    /// leaves the standard rows and the link. Then the dates and kinds of
    /// the albums of rows that came without are asked, and an artist's
    /// songs are read to their end, so the filter finds every one.
    fn music_answer(
        &mut self,
        generation: u64,
        request: MusicRequest,
        result: Result<MusicPage, lookup::Failure>,
        ctx: &Context,
    ) {
        if generation != self.search_generation
            || request.list != self.music_list()
            || request.scope != self.scope()
        {
            return;
        }
        let first = request.cursor == 0;
        if request.catalog != self.music.catalog() {
            let asked = first
                && request.catalog == Catalog::Extended
                && self.music.extended == Extended::Searching;
            if !asked {
                return;
            }
            if let Err(failure) = &result {
                self.music.extended = Extended::Failed(failure.kind);
                return;
            }
            self.music.extended = Extended::On;
            self.music.versions = None;
            self.music.filter.clear();
            self.music.loading_more = false;
            self.music.more_failed = false;
            self.picked = None;
            self.pending.push(Pending::ScrollTop);
        }
        if first {
            self.searching = false;
        } else {
            self.music.loading_more = false;
        }
        let page = match result {
            Ok(page) => page,
            Err(failure) if first => {
                let set_up = failure.kind != lookup::FailureKind::NotConfigured;
                self.results = SearchResult {
                    matches: Vec::new(),
                    failures: if set_up {
                        vec![failure.kind]
                    } else {
                        Vec::new()
                    },
                    asked: usize::from(set_up),
                    complete: true,
                };
                self.music.hits.clear();
                self.music.groups.clear();
                self.music.row_groups.clear();
                self.music.artists.clear();
                return;
            }
            Err(_) => {
                // The wait is over: the songs settle on what came.
                self.music.more_failed = true;
                self.regroup();
                return;
            }
        };
        if first {
            self.results = SearchResult {
                matches: Vec::new(),
                failures: Vec::new(),
                asked: 1,
                complete: true,
            };
            self.music.hits.clear();
            self.music.groups.clear();
            self.music.row_groups.clear();
            self.music.artists = if self.music.artist.is_none() {
                page.artists
            } else {
                Vec::new()
            };
        }
        let came = page.matches.len();
        for found in page.matches {
            if !self.music.hits.iter().any(|m| m.source == found.source) {
                self.music.hits.push(found);
            }
        }
        self.music.next = page.next;
        self.music.total = page.total;
        self.regroup();
        self.ask_years(ctx);
        // An artist's songs come whole. Elsewhere a short page (the
        // catalog drops what is not available) may not fill the list
        // enough to scroll, so the next comes at once.
        let artist_songs = self.music.artist.is_some() && request.scope == MusicScope::Songs;
        if self.music.next.is_some() && (artist_songs || came < lookup::MUSIC_PAGE / 2) {
            self.more_music(ctx);
        }
    }

    /// Asks the dates and the kinds of the albums of rows that came
    /// without a date.
    fn ask_years(&mut self, ctx: &Context) {
        let mut albums: Vec<String> = Vec::new();
        for found in &self.music.hits {
            let key = MusicLookup::album_key(found);
            if found.released.is_some()
                || self.music.years.contains_key(key)
                || self.music.asked_years.contains(key)
                || albums.iter().any(|a| a == key)
            {
                continue;
            }
            albums.push(key.to_owned());
        }
        if albums.is_empty() {
            return;
        }
        self.music.asked_years.extend(albums.iter().cloned());
        if ctx.service.is_instant() {
            for album in albums {
                let (released, record) = ctx.service.album_facts(&album).unwrap_or_default();
                self.album_facts(album, released, record);
            }
            return;
        }
        self.pending.push(Pending::MusicYears {
            albums,
            epoch: self.music.epoch.clone(),
            generation: self.search_generation,
        });
    }

    /// An album's ask was answered, with its date and kind or without:
    /// the rows of its songs take them, and the songs are grouped and
    /// ordered again, those whose releases are all answered settled.
    fn album_facts(&mut self, album: String, released: Option<Released>, record: Option<Record>) {
        self.music.answered.insert(album.clone());
        if let Some(released) = released {
            self.music.years.insert(album.clone(), released);
        }
        if let Some(record) = record {
            self.music.records.insert(album, record);
        }
        if self.media == MediaType::Music && self.scope() == MusicScope::Songs {
            self.regroup();
        }
    }

    /// The music lookup's scope changed (the switch, Shift+arrows or the
    /// form's "Album or song"): the list is asked again for it.
    fn set_scope(&mut self, kind: EntryKind, ctx: &Context) {
        if self.kind == kind {
            return;
        }
        self.kind = kind;
        let lookup_open = self.editing.is_none() || self.again;
        if lookup_open && (!self.query.trim().is_empty() || self.music.artist.is_some()) {
            self.picked = None;
            self.music_search(ctx, true);
        }
    }

    /// The debounce ran out with the query unchanged: the search starts.
    fn start_search(&mut self, generation: u64, ctx: &Context) {
        if generation != self.search_generation || self.query.trim().is_empty() {
            return;
        }
        if self.media == MediaType::Music {
            self.pending.push(Pending::Music {
                generation,
                request: MusicRequest {
                    list: self.music_list(),
                    scope: self.scope(),
                    cursor: 0,
                    catalog: self.music.catalog(),
                },
            });
            return;
        }
        self.pending.push(Pending::Search {
            generation,
            query: self.query.trim().to_owned(),
            media: self.media,
            platform: ctx.platform_of(self),
        });
    }

    /// An answer for the current search. A match picked from an early step
    /// (an Apple row before Open Library answered) becomes the complete
    /// answer's row of the same book.
    fn searched(&mut self, generation: u64, result: SearchResult, ctx: &Context) {
        if generation != self.search_generation {
            return;
        }
        self.searching = !result.complete;
        self.results = result;
        if let Some(picked) = self.picked_match.clone()
            && self.results.complete
            && !self
                .results
                .matches
                .iter()
                .any(|m| m.source == picked.source)
            && let Some(source) = ctx.service.source_of(&picked.source)
            && let Some(same) = source.same_match(&picked, &self.results.matches)
        {
            self.picked = self
                .results
                .matches
                .iter()
                .position(|m| m.source == same.source);
            self.source = Some(same.source.clone());
            self.take_lookup_fields(&same, true);
            self.picked_match = Some(same.clone());
            self.suggest(&same, ctx.library);
        } else {
            self.picked = self.picked_match.as_ref().and_then(|p| {
                self.results
                    .matches
                    .iter()
                    .position(|m| m.source == p.source)
            });
        }
    }

    /// A match picked: the form takes it, and its details are fetched
    /// (at once from the fake).
    fn pick(&mut self, found: Match, ctx: &Context) {
        self.seasons_seeded = false;
        self.take_tmdb(&found);
        if self.editing.is_some() {
            self.refill(&found, ctx.library);
        } else {
            self.fill(&found, ctx.library, ctx.platform);
        }
        self.picked_match = Some(found.clone());
        // The song picked before shows its original again; this one keeps
        // the release picked.
        if self.media == MediaType::Music && self.scope() == MusicScope::Songs {
            self.regroup();
        }
        self.date_by_platforms(true);
        self.choices = None;
        self.choices_loading = false;
        if ctx.service.is_instant() {
            if let Some(source) = ctx.service.source_of(&found.source)
                && let Ok(full) = source.details(&found)
            {
                self.apply_details(&full, ctx.library);
            }
            self.ask_splits(ctx);
            return;
        }
        self.fetching = Some(found.source.clone());
        self.pending.push(Pending::Details(Box::new(found)));
        self.ask_splits(ctx);
    }

    /// An anime's TMDB show follows the pick: the match's, and a pick of
    /// the same anime keeps the one set when TMDB did not answer this
    /// time (the phone's `_applyMatch`). Before the form takes the
    /// match's id.
    fn take_tmdb(&mut self, found: &Match) {
        match &found.tmdb {
            Some(tmdb) => self.tmdb = tmdb.clone(),
            None if self.source.as_deref() != Some(found.source.as_str()) => self.tmdb.clear(),
            None => {}
        }
    }

    /// The TMDB show as it would be saved: `Ok(None)` for an empty field,
    /// `Err` for text that names no show.
    pub fn typed_tmdb(&self) -> Result<Option<String>, NotAShow> {
        let typed = self.tmdb.trim();
        let digits = typed.strip_prefix("tmdb:tv:").unwrap_or(typed);
        if typed.is_empty() {
            Ok(None)
        } else if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            Ok(Some(format!("tmdb:tv:{digits}")))
        } else {
            Err(NotAShow)
        }
    }

    /// Whether the form has the TMDB show field: an anime series.
    pub fn has_tmdb_field(&self) -> bool {
        self.media == MediaType::Anime && self.uses_seasons()
    }

    /// The show the splits are read for, and the entry as it stands;
    /// `None` when the form has no seasons, or no lookup id to ask by.
    fn split_probe(&self, ctx: &Context) -> Option<(String, Entry)> {
        if !self.uses_seasons() {
            return None;
        }
        let base = self.editing.as_deref().and_then(|id| ctx.library.entry(id));
        let source = self.source.clone().or_else(|| {
            ctx.matched
                .clone()
                .filter(|_| base.is_some_and(|b| b.media == self.media))
        })?;
        let mut entry = self.entry(base, ctx.library, ctx.today);
        if self.has_tmdb_field() {
            entry.tmdb = self.typed_tmdb().ok().flatten();
        }
        Some((source, entry))
    }

    /// Reads the ways the sources split the show, once per show and TMDB
    /// show (the phone's `_loadSplits`). The seasons are never moved when
    /// they arrive: a pick's are in the automatic split already.
    fn ask_splits(&mut self, ctx: &Context) {
        let Some((source, entry)) = self.split_probe(ctx) else {
            self.splits = None;
            self.splits_key = None;
            self.split_dialog = None;
            return;
        };
        let key = format!("{source}|{}", entry.tmdb.as_deref().unwrap_or_default());
        if self.splits_key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.splits_key = Some(key.clone());
        self.splits = None;
        self.split_dialog = None;
        if ctx.service.is_instant() {
            self.splits = ctx.service.source_of(&source).and_then(|provider| {
                lookup::split::load(
                    provider,
                    &lookup::store::Stores::default(),
                    &source,
                    &entry,
                    crate::clock::Timestamp::now(),
                )
            });
            return;
        }
        self.pending.push(Pending::Splits {
            key,
            source,
            entry: Box::new(entry),
        });
    }

    /// The split the seasons are in now among those read: the one the
    /// form names, else the one their shape fits; `None` for seasons set
    /// by hand, or while the splits are not known (the phone's
    /// `_currentSplit`).
    pub fn current_split(&self, today: Date) -> Option<&SeasonSplit> {
        let splits = self.splits.as_ref()?;
        let seasons = self.season_list();
        if seasons.iter().all(|s| s.manual == Some(true)) {
            return None;
        }
        if let Some(from) = self.seasons_from.as_deref()
            && let Some(split) = splits.iter().find(|s| s.has(from))
        {
            return Some(split);
        }
        SeasonSplit::fitting(splits, &seasons, today)
    }

    /// Whether "Split into" is offered: the sources split the show in
    /// more than one way.
    pub fn offers_split(&self) -> bool {
        self.uses_seasons() && self.splits.as_ref().is_some_and(|s| s.len() > 1)
    }

    /// The picker's rows: the splits, fewest seasons first; "Set by hand"
    /// is the row after the last.
    pub fn split_rows(&self) -> Vec<&SeasonSplit> {
        SeasonSplit::ordered(self.splits.as_deref().unwrap_or_default())
    }

    /// The row of the split the seasons are in; Set by hand's without one.
    pub fn current_split_row(&self, today: Date) -> usize {
        let rows = self.split_rows();
        let current = self.current_split(today);
        rows.iter()
            .position(|s| current.is_some_and(|c| std::ptr::eq(*s, c)))
            .unwrap_or(rows.len())
    }

    /// The seasons as the picker's row `row` would leave them, with the
    /// split they would be in: the statuses carried over by episode range
    /// from the split they are in now; for Set by hand the seasons as
    /// they are, every one marked as set by hand.
    pub fn seasons_in_row(&self, row: usize, today: Date) -> (Vec<Season>, Option<&SeasonSplit>) {
        let seasons = self.season_list();
        let Some(target) = self.split_rows().get(row).copied() else {
            let by_hand = seasons
                .into_iter()
                .map(|s| Season {
                    manual: Some(true),
                    ..s
                })
                .collect();
            return (by_hand, None);
        };
        let current = self.current_split(today);
        let moved = if current.is_some_and(|c| c.same_as(target)) {
            seasons
        } else {
            target.seasons_from(&seasons, current, today)
        };
        (moved, Some(target))
    }

    /// "Use this split": the seasons move into the selected row's split,
    /// which Save writes as `seasons_from`; Set by hand names none.
    fn use_split(&mut self, today: Date) {
        let Some(row) = self.split_dialog.take() else {
            return;
        };
        let (seasons, split) = self.seasons_in_row(row, today);
        let from = split.map(|s| s.id().to_owned());
        self.keep_status(today);
        self.seasons = seasons.iter().map(SeasonDraft::from_season).collect();
        self.seasons_from = from;
        self.seasons_seeded = false;
        self.season_menu = None;
        // The statuses joined into one season are the show's.
        if let [only] = self.seasons.as_slice()
            && let Some(status) = only.status
        {
            self.status = status;
        }
    }

    /// The details of the picked match: what the search left out.
    fn apply_details(&mut self, full: &Match, library: &Library) {
        if Some(full.source.as_str()) != self.source.as_deref() {
            return;
        }
        self.take_tmdb(full);
        self.take_lookup_fields(full, true);
        self.picked_match = Some(full.clone());
        self.date_by_platforms(true);
        self.suggest(full, library);
    }

    /// A game's date is its release on the platforms picked: the first
    /// of them it comes out on, and its first release anywhere when the
    /// lookup has no date for them (owner's rule, 2026-11-15). It follows the platforms as they are ticked until
    /// the owner types a date (`always` for a pick, which replaces the
    /// date anyway). A match with no dates by platform keeps its own.
    fn date_by_platforms(&mut self, always: bool) {
        let Some(found) = &self.picked_match else {
            return;
        };
        if self.media != MediaType::Games || found.platform_releases.is_empty() {
            return;
        }
        if !always && self.platform_date.as_deref() != Some(self.released.trim()) {
            return;
        }
        let picked = self
            .platforms
            .iter()
            .filter(|p| self.platforms_on.contains(*p))
            .map(String::as_str);
        self.released = found
            .released_on(picked)
            .or(found.released)
            .map(|r| r.to_string())
            .unwrap_or_default();
        self.platform_date = Some(self.released.clone());
    }

    /// Opens Pick a cover and asks for the other matches once. It opens
    /// with a title alone: the owner's own covers need no match. A song
    /// whose album is in the library opens it on the album, whose cover
    /// the song shows.
    fn open_cover(&mut self, ctx: &Context) {
        if self.title.trim().is_empty() {
            return;
        }
        self.cover_dialog = true;
        self.pick = pick::PickState::default();
        let song = self.media == MediaType::Music && self.kind == EntryKind::Song;
        let album = if song {
            let probe = self.entry(None, ctx.library, ctx.today);
            music::album_of_song(&ctx.library.entries, &probe)
                .filter(|album| Some(&album.id) != self.editing.as_ref())
        } else {
            None
        };
        let album_id = album.map(|album| album.id.clone());
        if album_id != self.cover_album {
            self.cover_album = album_id;
            self.choices = None;
            self.choices_loading = false;
        }
        if self.choices.is_some() || self.choices_loading {
            return;
        }
        let (title, creator) = match album {
            Some(album) => (album.title.trim().to_owned(), album.creator.clone()),
            None => (
                self.title.trim().to_owned(),
                Some(self.creator.trim().to_owned()),
            ),
        };
        let creator = creator.filter(|c| !c.trim().is_empty());
        if ctx.service.is_instant() {
            self.choices = Some(
                ctx.service
                    .cover_choices(&title, self.media, creator.as_deref()),
            );
            return;
        }
        self.choices_loading = true;
        self.pending.push(Pending::CoverChoices {
            title,
            media: self.media,
            creator,
        });
    }

    /// The platforms "Your platforms" lists: the default from Settings,
    /// then the library's games' platforms, the most used first.
    pub fn your_platforms(library: &Library, default: Option<&str>) -> Vec<String> {
        let mut counts: Vec<(String, usize)> = Vec::new();
        for entry in library.entries_of(MediaType::Games) {
            for platform in text::split_platforms(entry.platform.as_deref()) {
                match counts.iter_mut().find(|(p, _)| *p == platform) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((platform, 1)),
                }
            }
        }
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut yours: Vec<String> = default.map(str::to_owned).into_iter().collect();
        for (platform, _) in counts {
            if !yours.contains(&platform) {
                yours.push(platform);
            }
        }
        yours
    }

    /// Replaces the lookup's fields with a match's ("Look up again"): the
    /// creator, the date, the description, the pages, the kind and the
    /// platforms, where the match has them; the title, note, status, tags
    /// and formats stay. New tags are offered, and a show whose seasons
    /// are all manual gets the match's.
    fn refill(&mut self, found: &Match, library: &Library) {
        self.source = Some(found.source.clone());
        self.take_lookup_fields(found, true);
        self.suggest(found, library);
        self.fetched = true;
    }

    /// The fields a match fills: with `keep`, a field the match has
    /// nothing for keeps the form's value (Look up again, the details
    /// after a pick); without, it is cleared (a new entry from a pick).
    fn take_lookup_fields(&mut self, found: &Match, keep: bool) {
        match &found.creator {
            Some(creator) => self.creator = creator.clone(),
            None if !keep => self.creator.clear(),
            None => {}
        }
        match found.released {
            Some(released) => self.released = released.to_string(),
            None if !keep => self.released.clear(),
            None => {}
        }
        if !found.description.is_empty() || !keep {
            self.description = text_editor::Content::with_text(&found.description);
        }
        if self.media == MediaType::Music {
            if let Some(kind @ (EntryKind::Album | EntryKind::Song)) = found.kind {
                self.kind = kind;
            }
            if let Some(album) = &found.album {
                self.album = album.clone();
            }
        }
        if self.media == MediaType::Anime
            && let Some(kind @ (EntryKind::Series | EntryKind::Movie)) = found.kind
        {
            self.anime_kind = Some(kind);
        }
        if !keep {
            self.platforms.clear();
        }
        for platform in &found.platforms {
            let platform = text::normalize_platform(platform);
            if !self.platforms.contains(&platform) {
                self.platforms.push(platform);
            }
        }
        match found.pages {
            Some(pages) => self.pages = pages.to_string(),
            None if !keep => self.pages.clear(),
            None => {}
        }
        match &found.series {
            Some(series) => {
                self.series_name = series.name.clone();
                self.series_number = series.number.map(|n| n.to_string()).unwrap_or_default();
            }
            None if !keep => {
                self.series_name.clear();
                self.series_number.clear();
            }
            None => {}
        }
        // A show's seasons from the lookup, with their dates and the
        // split they are in (the split Libri picks on its own, as on the
        // phone): every one when the entry is new or its seasons are all
        // by hand; else Season 1 on the match's date for a show filled
        // in from the search alone, which the pick's details replace.
        if self.uses_seasons() {
            let listed = lookup::split::listable(&found.seasons, found.seasons_from.as_deref());
            let by_hand = self.seasons.iter().all(|s| s.manual == Some(true));
            if !listed.is_empty() && (!keep || by_hand || self.seasons_seeded) {
                self.seasons = listed.iter().map(SeasonDraft::from_season).collect();
                self.seasons_from = found.seasons_from.clone();
                self.seasons_seeded = false;
            } else if listed.is_empty() && (!keep || by_hand) && found.released.is_some() {
                // The lookup's date, not one typed here: not manual.
                self.seasons = vec![SeasonDraft::from_season(&Season {
                    season: 1,
                    released: found.released,
                    status: None,
                    fresh: None,
                    manual: None,
                })];
                self.seasons_from = None;
                self.seasons_seeded = true;
            }
        }
    }

    /// Ticks the match's tags the library has and offers the rest: the
    /// genres in the library's spelling (one made of the library's tags,
    /// "Indie Pop", as those tags), the creator (an author, a
    /// director, a studio; a brand studio over its director), the top
    /// billed cast as actors, the language (never
    /// English, never Japanese on an anime) and the streaming platform
    /// (movies and shows; a show's network only when the library has its
    /// tag).
    fn suggest(&mut self, found: &Match, library: &Library) {
        self.suggested.clear();
        // A genre the library has in one category is ticked as it is,
        // whatever the category. For a tag in several, a genre means the
        // genre category of the entry's type: #spanish the music genre on
        // an album, never #spanish the language.
        let genres = TagCategory::default_for(self.media);
        let existing: Vec<&str> = library.all_tags().collect();
        let mut seen: Vec<String> = Vec::new();
        'genres: for tag in &found.tags {
            for tag in lookup::text::library_tags(tag, &existing) {
                if tag.is_empty() || seen.contains(&tag) {
                    continue;
                }
                let category = library.is_multi_category(&tag).then_some(genres);
                self.suggest_tag(&tag, category, library);
                seen.push(tag);
                if seen.len() == lookup::text::MAX_GENRE_SUGGESTIONS {
                    break 'genres;
                }
            }
        }
        // The creators before the cast, so a new director who also stars
        // is a director first.
        for (tag, category) in creator_tags(self.media, found.creator.as_deref(), &found.companies)
        {
            self.suggest_tag(&tag, Some(category), library);
        }
        if matches!(self.media, MediaType::Movies | MediaType::Shows) {
            let mut cast: Vec<String> = Vec::new();
            for tag in found.cast.iter().map(|name| text::slugify(name)) {
                if !tag.is_empty() && !cast.contains(&tag) {
                    cast.push(tag);
                }
            }
            for tag in cast.iter().take(MAX_ACTOR_TAGS) {
                self.suggest_tag(tag, Some(TagCategory::Actors), library);
            }
        }
        if let Some(language) =
            lookup::text::language_suggestion(self.media, found.language.as_deref())
        {
            self.suggest_tag(language, Some(TagCategory::Languages), library);
        }
        if TagCategory::Streaming.used_for(self.media) {
            let streaming = library
                .tags
                .get(&TagCategory::Streaming)
                .cloned()
                .unwrap_or_default();
            let tag = match self.media {
                MediaType::Shows => found
                    .network
                    .as_deref()
                    .and_then(|n| lookup::text::streaming_tag(n, &streaming))
                    .filter(|t| streaming.contains(t)),
                MediaType::Movies => found
                    .companies
                    .iter()
                    .find_map(|c| lookup::text::streaming_tag(c, &streaming)),
                _ => None,
            };
            if let Some(tag) = tag {
                self.suggest_tag(&tag, Some(TagCategory::Streaming), library);
            }
        }
    }

    /// Ticks or offers `tag` in the role the lookup gave it. The library's
    /// own tag goes on at once, as it is when it is not in that category,
    /// unless it is in another one of the same sort (a known director in
    /// the cast): then it is offered with the new role. A name no tag has
    /// is offered as a new one, in every role it was given.
    fn suggest_tag(&mut self, tag: &str, category: Option<TagCategory>, library: &Library) {
        if tag.is_empty() {
            return;
        }
        let categories = library.categories_of(tag);
        if categories.is_empty() {
            if self.tags.iter().any(|t| t == tag) {
                return;
            }
            match self.suggested.iter_mut().find(|s| s.tag == tag) {
                Some(there) => {
                    if let Some(category) = category
                        && !there.categories.is_empty()
                        && !there.categories.contains(&category)
                    {
                        there.categories.push(category);
                    }
                }
                None => self.suggested.push(Suggestion {
                    tag: tag.to_owned(),
                    categories: category.into_iter().collect(),
                }),
            }
            return;
        }
        let Some(role) = category.filter(|role| {
            !categories.contains(role) && role.kin().iter().any(|kin| categories.contains(kin))
        }) else {
            self.tick(tag, category.filter(|c| categories.contains(c)), library);
            return;
        };
        let suggestion = Suggestion {
            tag: tag.to_owned(),
            categories: vec![role],
        };
        if !self.has_tag_as(tag, Some(role), library) && !self.suggested.contains(&suggestion) {
            self.suggested.push(suggestion);
        }
    }

    /// Whether the entry keeps its dates and statuses in seasons: a show,
    /// or an anime series.
    pub fn uses_seasons(&self) -> bool {
        self.media == MediaType::Shows
            || (self.media == MediaType::Anime && self.anime_kind == Some(EntryKind::Series))
    }

    /// Whether the entry can be in a series: movies, books, games and
    /// anime movies (an anime without a kind too).
    pub fn can_have_series(&self) -> bool {
        match self.media {
            MediaType::Movies | MediaType::Books | MediaType::Games => true,
            MediaType::Anime => self.anime_kind != Some(EntryKind::Series),
            MediaType::Shows | MediaType::Music => false,
        }
    }

    /// The seasons as they would be saved.
    pub fn season_list(&self) -> Vec<Season> {
        self.seasons.iter().map(SeasonDraft::to_season).collect()
    }

    /// The status the seasons give the show, for the read-only row.
    pub fn status_from_seasons(&self, today: Date) -> EntryStatus {
        Season::show_status(&self.season_list(), today)
    }

    /// One status for the show and its only season ([`Season::settle`]).
    fn settle_only_season(&mut self) {
        if self.uses_seasons()
            && let [only] = self.seasons.as_mut_slice()
        {
            Season::settle(&mut only.status, &mut only.fresh, &mut self.status);
        }
    }

    /// Keeps the status several seasons give as the show's own, before a
    /// change that can leave one season without a status.
    fn keep_status(&mut self, today: Date) {
        if self.uses_seasons() && self.seasons.len() > 1 {
            self.status = self.status_from_seasons(today);
        }
    }

    /// The seasons of the picker's row `row` as its preview shows them: as
    /// Save would write them, so one season has the show's status.
    pub fn preview_of_row(&self, row: usize, today: Date) -> (Vec<Season>, Option<&SeasonSplit>) {
        let (mut seasons, split) = self.seasons_in_row(row, today);
        if let [only] = seasons.as_mut_slice() {
            let mut show = match self.seasons.len() {
                0 | 1 => self.status,
                _ => self.status_from_seasons(today),
            };
            Season::settle(&mut only.status, &mut only.fresh, &mut show);
        }
        (seasons, split)
    }

    /// Season 1 added when the type turns into one with seasons.
    fn ensure_season(&mut self) {
        if self.uses_seasons() && self.seasons.is_empty() {
            self.seasons.push(SeasonDraft::new(1));
        }
    }

    /// Fills the form from a match. Every field stays editable. A game
    /// starts with the default platform picked when it came out on it,
    /// and with every platform otherwise.
    fn fill(&mut self, found: &Match, library: &Library, default_platform: Option<&str>) {
        self.source = Some(found.source.clone());
        self.title = found.title.clone();
        self.kind = EntryKind::Album;
        self.take_lookup_fields(found, false);
        // The platform the lookup was narrowed to is picked; else the
        // default from Settings when the game came out on it; else all.
        let searched = self
            .platform_filter
            .clone()
            .filter(|p| self.platforms.contains(p));
        self.platforms_on = match (searched, default_platform) {
            (Some(platform), _) => BTreeSet::from([platform]),
            (None, Some(default)) if self.platforms.iter().any(|p| p == default) => {
                BTreeSet::from([default.to_owned()])
            }
            _ => self.platforms.iter().cloned().collect(),
        };
        self.cover_from = None;
        self.ebook_note = found.ebook_dated;
        // Tags the library has go on at once; new ones are offered.
        self.tags.clear();
        self.tag_categories.clear();
        self.suggest(found, library);
    }

    /// The categories of `tag` as they will be once the entry is saved.
    pub fn categories_of(&self, tag: &str, library: &Library) -> Vec<TagCategory> {
        if let Some((_, categories)) = self.new_tags.iter().find(|(t, _)| t == tag) {
            return categories.clone();
        }
        if let Some(categories) = self.recategorized.get(tag) {
            return categories.clone();
        }
        library.categories_of(tag)
    }

    /// Whether `tag` is on the entry as `category` (`None`: at all).
    pub fn has_tag_as(&self, tag: &str, category: Option<TagCategory>, library: &Library) -> bool {
        if !self.tags.iter().any(|t| t == tag) {
            return false;
        }
        let Some(category) = category else {
            return true;
        };
        let categories = self.categories_of(tag, library);
        if !categories.contains(&category) {
            return false;
        }
        categories.len() < 2
            || self
                .tag_categories
                .get(tag)
                .is_none_or(|picked| picked.contains(&category))
    }

    /// Puts `tag` on the entry, as `category` when one is given: a tag in
    /// more than one category is ticked in that one; a tag the library has
    /// only under other categories gets this one too, as "+ Add to Actors"
    /// in the picker does; a tag that cannot take it (a season tag, or
    /// Season for any other) goes on as it is.
    pub fn tick(&mut self, tag: &str, category: Option<TagCategory>, library: &Library) {
        let mut categories = self.categories_of(tag, library);
        if let Some(category) = category
            && category.can_join(&categories)
        {
            // On the entry already: it keeps the categories it had here.
            if self.tags.iter().any(|t| t == tag) && !self.tag_categories.contains_key(tag) {
                self.tag_categories
                    .insert(tag.to_owned(), categories.clone());
            }
            categories = TagCategory::ALL
                .into_iter()
                .filter(|c| *c == category || categories.contains(c))
                .collect();
            match self.new_tags.iter_mut().find(|(t, _)| t == tag) {
                Some((_, filed)) => *filed = categories.clone(),
                None => {
                    self.recategorized
                        .insert(tag.to_owned(), categories.clone());
                }
            }
        }
        if !self.tags.iter().any(|t| t == tag) {
            self.tags.push(tag.to_owned());
        }
        if categories.len() < 2 {
            self.tag_categories.remove(tag);
            return;
        }
        // A category the tag is not in ticks nothing of its own.
        let category = category.filter(|c| categories.contains(c));
        let picked = match (self.tag_categories.get(tag), category) {
            (Some(picked), _) => picked.clone(),
            (None, None) => categories.clone(),
            (None, Some(_)) => Vec::new(),
        };
        self.tag_categories.insert(
            tag.to_owned(),
            categories
                .iter()
                .copied()
                .filter(|&c| Some(c) == category || picked.contains(&c))
                .collect(),
        );
    }

    /// Takes `tag` off the entry, or one of its roles: the last role
    /// unticked takes the tag off.
    pub fn untick(&mut self, tag: &str, category: Option<TagCategory>, library: &Library) {
        let categories = self.categories_of(tag, library);
        if let Some(category) = category
            && categories.len() > 1
        {
            let mut picked = self
                .tag_categories
                .get(tag)
                .cloned()
                .unwrap_or_else(|| categories.clone());
            picked.retain(|c| *c != category);
            if !picked.is_empty() {
                self.tag_categories.insert(tag.to_owned(), picked);
                return;
            }
        }
        self.tags.retain(|t| t != tag);
        self.tag_categories.remove(tag);
        self.new_tags.retain(|(t, _)| t != tag);
    }

    /// The roles shown after `tag` in the Tags box: its ticked categories
    /// for a tag in several, nothing for a tag in one.
    pub fn roles_on(&self, tag: &str, library: &Library) -> Vec<TagCategory> {
        let categories = self.categories_of(tag, library);
        if categories.len() < 2 {
            return Vec::new();
        }
        match self.tag_categories.get(tag) {
            Some(picked) => categories
                .into_iter()
                .filter(|c| picked.contains(c))
                .collect(),
            None => categories,
        }
    }

    /// Every tag per category as the picker lists them: the library's,
    /// with the tags created or recategorized in this form.
    pub fn picker_groups(&self, library: &Library) -> Vec<(TagCategory, Vec<String>)> {
        let mut groups: BTreeMap<TagCategory, Vec<String>> = library.tags.clone();
        for (tag, categories) in self.recategorized.iter().chain(&self.new_tags_map()) {
            for names in groups.values_mut() {
                names.retain(|n| n != tag);
            }
            for &category in categories {
                groups.entry(category).or_default().push(tag.clone());
            }
        }
        groups
            .into_iter()
            .filter(|(_, names)| !names.is_empty())
            .collect()
    }

    fn new_tags_map(&self) -> BTreeMap<String, Vec<TagCategory>> {
        self.new_tags.iter().cloned().collect()
    }

    /// Where `tag` is used, for the categories dialog.
    pub fn usage(&self, tag: &str, library: &Library) -> String {
        if self.new_tags.iter().any(|(t, _)| t == tag) {
            return "Not used on any entry yet.".into();
        }
        library.tag_usage(tag)
    }

    /// The tag changes made in the picker, applied right before the entry
    /// is saved, as on the phone: new tags on the entry are filed, then
    /// the categories changed are set.
    fn tag_operations(&self, library: &Library) -> Vec<Operation> {
        let mut operations: Vec<Operation> = self
            .new_tags
            .iter()
            .filter(|(name, _)| self.tags.contains(name))
            .map(|(name, categories)| Operation::CreateTag {
                name: name.clone(),
                categories: categories.clone(),
            })
            .collect();
        operations.extend(
            self.recategorized
                .iter()
                .filter(|(name, categories)| library.categories_of(name) != **categories)
                .map(|(name, categories)| Operation::SetTagCategories {
                    name: name.clone(),
                    categories: categories.clone(),
                }),
        );
        operations
    }

    /// Opens `category` in the picker, after a tag was created or filed
    /// into it.
    fn open_group(&mut self, category: TagCategory) {
        if let Some(picker) = &mut self.picker {
            picker.open(category);
        }
    }

    /// The tag picker as it opens: the groups holding a tag on this entry
    /// unfolded.
    pub fn picker_state(&self, library: &Library) -> PickerState {
        let groups = self.picker_groups(library);
        PickerState::opening(tags::groups_with_picks(
            groups.iter().map(|(c, names)| (*c, names.as_slice())),
            |tag| self.categories_of(tag, library).len() > 1,
            |tag, category| self.has_tag_as(tag, category, library),
        ))
    }

    /// Re-keys the entry's pick for `tag` after its categories change from
    /// `before` to `after`, as the phone does on save: the roles it kept,
    /// else the tag comes off (one category left keeps it as that one).
    fn rekey(&mut self, tag: &str, before: &[TagCategory], after: &[TagCategory]) {
        if !self.tags.iter().any(|t| t == tag) {
            return;
        }
        if after.len() == 1 {
            self.tag_categories.remove(tag);
            return;
        }
        let had = self
            .tag_categories
            .get(tag)
            .cloned()
            .unwrap_or_else(|| before.to_vec());
        let kept: Vec<TagCategory> = after.iter().copied().filter(|c| had.contains(c)).collect();
        if kept.is_empty() {
            self.tags.retain(|t| t != tag);
            self.tag_categories.remove(tag);
        } else {
            self.tag_categories.insert(tag.to_owned(), kept);
        }
    }

    /// The release text as a date, when it is one.
    pub fn released(&self) -> Option<Released> {
        Released::parse(self.released.trim())
    }

    /// An empty release field is fine; anything else must be a date.
    pub fn released_is_valid(&self) -> bool {
        self.released.trim().is_empty() || self.released().is_some()
    }

    pub fn can_save(&self) -> bool {
        !self.title.trim().is_empty()
            && self.released_is_valid()
            && self.seasons.iter().all(SeasonDraft::is_valid)
            && (!self.has_tmdb_field() || self.typed_tmdb().is_ok())
            && self.pages.trim().bytes().all(|b| b.is_ascii_digit())
            && self
                .series_number
                .trim()
                .bytes()
                .all(|b| b.is_ascii_digit())
    }

    /// Whether a bare Enter saves: an edit, or an add after a pick, with no
    /// lookup, menu or prompt open on top of the form.
    fn enter_saves(&self) -> bool {
        (self.editing.is_some() || self.picked.is_some())
            && !self.searching
            && !self.choices_loading
            && !self.rating_open
            && !self.platform_open
            && self.season_menu.is_none()
            && self.other_platform.is_none()
            && !self.cover_dialog
            && self.split_dialog.is_none()
            && self.replace.is_none()
    }

    /// Platform chips: the form's own, then any the library uses.
    pub fn platform_options(&self, library: &Library) -> Vec<String> {
        let mut options = self.platforms.clone();
        for entry in &library.entries {
            for platform in text::split_platforms(entry.platform.as_deref()) {
                if !options.iter().any(|p| p.eq_ignore_ascii_case(&platform)) {
                    options.push(platform);
                }
            }
        }
        options
    }

    /// The entry the form describes, on top of `base` when editing.
    fn entry(&self, base: Option<&Entry>, library: &Library, today: crate::model::Date) -> Entry {
        let released = self.released();
        // A new show's id takes Season 1's year, since it has no date of
        // its own.
        let id_year = if self.uses_seasons() {
            self.seasons
                .first()
                .and_then(|s| s.released())
                .map(|r| r.year)
        } else {
            released.map(|r| r.year)
        };
        let creator = Some(self.creator.trim().to_owned()).filter(|c| !c.is_empty());
        let id = match base {
            Some(entry) => entry.id.clone(),
            None => text::entry_id(
                self.media,
                self.title.trim(),
                id_year,
                creator.as_deref(),
                library.entries.iter().map(|e| e.id.as_str()),
            ),
        };
        // Picked platforms keep the order of their chips.
        let platform: Vec<&str> = self
            .platforms
            .iter()
            .filter(|p| self.platforms_on.contains(*p))
            .map(String::as_str)
            .collect();
        let is = |media| self.media == media;
        let mut entry = base.cloned().unwrap_or(Entry {
            id: id.clone(),
            media: self.media,
            title: String::new(),
            released: None,
            creator: None,
            status: self.status,
            rating: None,
            tags: Vec::new(),
            tag_categories: None,
            note: String::new(),
            description: String::new(),
            seasonal_only: false,
            added: today,
            source: None,
            tmdb: None,
            cover_from: None,
            cover_keep_mine: None,
            platform: None,
            formats: None,
            pages: None,
            series: None,
            kind: None,
            album: None,
            disc_names: None,
            tracks: None,
            seasons_from: None,
            seasons: None,
        });
        // Changing the type clears the lookup id; editing a title never
        // changes the id.
        if base.is_some_and(|b| b.media != self.media) {
            entry.source = None;
        } else {
            // The form's: the entry's own, or a "Look up again" pick.
            entry.source = self.source.clone();
        }
        entry.cover_from = self.cover_from.clone();
        entry.cover_keep_mine = self
            .cover_keep_mine
            .filter(|_| crate::covers::is_repo(self.cover_from.as_deref()));
        entry.media = self.media;
        entry.title = self.title.trim().to_owned();
        entry.creator = creator;
        // A show has no date of its own: its seasons carry the dates.
        entry.released = if self.uses_seasons() { None } else { released };
        entry.status = self.status;
        entry.rating = self.rating;
        entry.tags = self.tags.clone();
        // The pick is written for every tag in several categories, as the
        // phone does whenever it saves such an entry.
        let picks: Vec<(String, Vec<TagCategory>)> = self
            .tags
            .iter()
            .filter_map(|tag| {
                let categories = self.categories_of(tag, library);
                (categories.len() > 1).then(|| {
                    let picked = self
                        .tag_categories
                        .get(tag)
                        .cloned()
                        .unwrap_or_else(|| categories.clone());
                    (tag.clone(), picked)
                })
            })
            .collect();
        entry.tag_categories = (!picks.is_empty()).then_some(TagPicks(picks));
        entry.note = self.note.trim().to_owned();
        entry.seasonal_only = self.seasonal_only;
        entry.description = self.description.text().trim().to_owned();
        entry.platform =
            (is(MediaType::Games) && !platform.is_empty()).then(|| platform.join(", "));
        entry.formats = (is(MediaType::Books) && !self.formats.is_empty())
            .then(|| self.formats.iter().copied().collect());
        // Music is an album or a song; an anime a series or a movie, once
        // picked; any other type has no kind.
        entry.kind = match self.media {
            MediaType::Music => Some(self.kind),
            MediaType::Anime => self.anime_kind,
            _ => None,
        };
        // The TMDB show of an anime is the form's field for a series, and
        // stays as it is for one without a kind; a type change or marking
        // the anime a movie clears it, as on the phone.
        if !is(MediaType::Anime)
            || base.is_some_and(|b| b.media != self.media)
            || self.anime_kind == Some(EntryKind::Movie)
        {
            // The show's poster goes with its link: a `cover_from` equal
            // to it is removed, and nothing else (a picked AniList cover
            // and another match's stay).
            if entry.tmdb.is_some() && entry.cover_from == entry.tmdb {
                entry.cover_from = None;
            }
            entry.tmdb = None;
        } else if self.has_tmdb_field()
            && let Ok(typed) = self.typed_tmdb()
        {
            // The TMDB show field. The show's poster follows the link it
            // came from, and AniList's own id goes with a link taken away
            // (the phone's `coverFromAfterTmdbChange`).
            let old = entry.tmdb.take();
            if old != typed && entry.cover_from.is_some() && entry.cover_from == old {
                entry.cover_from = typed.clone();
            } else if old.is_some()
                && typed.is_none()
                && entry.cover_from == entry.source
                && entry
                    .cover_from
                    .as_deref()
                    .is_some_and(|c| c.starts_with("anilist:"))
            {
                entry.cover_from = None;
            }
            entry.tmdb = typed;
        }
        entry.pages = (is(MediaType::Books))
            .then(|| self.pages.trim().parse::<u32>().ok())
            .flatten()
            .filter(|p| *p > 0);
        let series_name = self.series_name.trim();
        entry.series = (self.can_have_series() && !series_name.is_empty()).then(|| {
            // The cover flag stays while the series does.
            let cover = base
                .and_then(|b| b.series.as_ref())
                .filter(|s| Series::same(&s.name, series_name))
                .and_then(|s| s.cover);
            Series {
                name: series_name.to_owned(),
                number: self.series_number.trim().parse().ok(),
                cover,
            }
        });
        let album = self.album.trim();
        entry.album = (is(MediaType::Music) && self.kind == EntryKind::Song && !album.is_empty())
            .then(|| album.to_owned());
        if !is(MediaType::Music) || self.kind == EntryKind::Song {
            entry.tracks = None;
            entry.disc_names = None;
        }
        if entry.uses_seasons() {
            let mut seasons = self.season_list();
            seasons.sort_by_key(|s| s.season);
            // The split the seasons are in stays while they come from a
            // lookup; seasons all set by hand have none, as on the phone,
            // and neither has an entry moved to another type.
            let by_hand = seasons.iter().all(|s| s.manual == Some(true));
            entry.seasons_from = if by_hand || base.is_some_and(|b| b.media != self.media) {
                None
            } else {
                self.seasons_from.clone()
            };
            entry.seasons = (!seasons.is_empty()).then_some(seasons);
            entry.refresh_status(today);
        } else {
            entry.seasons = None;
            entry.seasons_from = None;
        }
        entry
    }
}

/// Opens the dialog for `message` or changes the open one. Returns any
/// task to run (none for now).
pub fn update(app: &mut App, message: Message) -> Task<AppMessage> {
    let task = handle(app, message);
    // Pick a cover on an anime asks for its TMDB show's poster once.
    let poster = pick::check_poster(app);
    Task::batch([task, poster])
}

fn handle(app: &mut App, message: Message) -> Task<AppMessage> {
    if let Message::Picker(PickerMessage::Jump(offset)) = &message {
        return tags::jump(*offset);
    }
    match message {
        Message::SetStatus(id, status) => {
            app.apply(Operation::SetStatus { id, status });
            if app.library.details_pop == Some(DetailsPop::Status) {
                app.library.details_pop = None;
            }
        }
        Message::SetRating(id, rating) => {
            app.apply(Operation::SetRating { id, rating });
            app.library.details_rating_open = false;
        }
        Message::ToggleDetailsRating => {
            app.library.details_rating_open = !app.library.details_rating_open
        }
        Message::ToggleTrackRating(row) => {
            let open = &mut app.library.track_rating_open;
            *open = if *open == Some(row) { None } else { Some(row) };
        }
        Message::RateTrack {
            album,
            title,
            track_id,
            place,
            rating,
        } => {
            app.apply(Operation::SetTrackRating {
                album,
                title,
                track_id,
                place,
                rating,
            });
            app.library.track_rating_open = None;
        }
        Message::ToggleDisc(album, disc) => {
            if let Some(entry) = app.repo.library().entry(&album) {
                let discs = details::disc_count(app, entry);
                let open = app.library.disc_open(&album, disc, discs);
                app.library.discs_open.insert((album, disc), !open);
                app.library.track_rating_open = None;
            }
        }
        Message::RetryTracks(id) => app.artwork.retry_tracks(&id),
        Message::EditTracks(id) => tracks::open(app, &id),
        Message::Tracks(message) => return tracks::update(app, message),
        Message::Review(message) => return review::update(app, message),
        // The lookup alone, for an album's match: a pick goes back to the
        // Review dialog, and there is nothing to save.
        Message::Pick(index) if matching(app) => return review::picked(app, index),
        Message::CancelLookAgain if matching(app) => review::back(app),
        Message::Save | Message::Manual if matching(app) => {}
        Message::Add => {
            let media = app.library.single().unwrap_or(MediaType::Movies);
            app.dialog = Some(Dialog::Form(Box::new(Form::add(media))));
        }
        Message::AddWithTitle(media, title) => {
            let mut form = Form::add(media);
            form.title = title.clone();
            app.dialog = Some(Dialog::Form(Box::new(form)));
            // The lookup searches for the title as if it had been typed.
            return form_update(app, Message::Query(title));
        }
        Message::AddFromMatch(found) => {
            let mut form = Form::add(found.media);
            form.query = found.title.clone();
            app.dialog = Some(Dialog::Form(Box::new(form)));
            return form_update(app, Message::PickMatch(found));
        }
        Message::SetSeasonStatus { id, season, status } => {
            app.library.season_menu = None;
            app.apply(Operation::SetSeasonStatus {
                id,
                season,
                status,
                today: app.today,
            });
        }
        Message::CatchUp { id, season } => {
            app.library.season_menu = None;
            app.apply(Operation::MarkSeasonsDone {
                id,
                before: season,
                today: app.today,
            });
        }
        Message::RetryLookup => {
            app.lookup = lookup::LookupState::Results;
            return form_update(app, Message::RetryLookup);
        }
        // The switch moves only while the search field has the focus;
        // the field took the key, so the focus is asked.
        Message::ScopeKeyPressed(step) => {
            return iced::widget::operation::is_focused(LOOKUP_ID)
                .map(move |focused| AppMessage::Entry(Message::ScopeKey { step, focused }));
        }
        Message::RetryPlatforms => app.artwork.retry_platforms(),
        Message::KeepSeason => {
            if let Some(Dialog::SeasonDropped { id, season }) = app.dialog.take() {
                let today = app.today;
                app.apply(Operation::KeepSeason { id, season, today });
            }
            app.ask_dropped();
        }
        Message::RemoveSeason => {
            if let Some(Dialog::SeasonDropped { id, season }) = app.dialog.take() {
                app.apply(Operation::RemoveSeason {
                    id,
                    season,
                    today: app.today,
                });
            }
            app.ask_dropped();
        }
        Message::Edit(id) | Message::EditTags(id) if app.repo.library().entry(&id).is_none() => {}
        Message::Edit(id) => {
            let entry = app.repo.library().entry(&id).expect("checked above");
            app.dialog = Some(Dialog::Form(Box::new(Form::edit(entry))));
            return form_update(app, Message::AskSplits);
        }
        Message::EditTags(id) => {
            let entry = app.repo.library().entry(&id).expect("checked above");
            let mut form = Form::edit(entry);
            form.picker = Some(form.picker_state(app.repo.library()));
            app.dialog = Some(Dialog::Tags(Box::new(form)));
        }
        Message::SaveTags => {
            if let Some(Dialog::Tags(form)) = app.dialog.take() {
                save_tags(app, &form);
            }
        }
        // Ctrl+Enter in the details' picker is Done.
        Message::Save if matches!(app.dialog, Some(Dialog::Tags(_))) => {
            return update(app, Message::SaveTags);
        }
        Message::TogglePop(pop) => {
            if app.library.details_pop.as_ref() == Some(&pop) {
                close_pop(app);
            } else {
                close_pop(app);
                app.library.details_rating_open = false;
                app.library.season_menu = None;
                if let DetailsPop::Note(id) = &pop {
                    let note = app.repo.library().entry(id).map(|e| e.note.as_str());
                    app.note_editor = text_editor::Content::with_text(note.unwrap_or_default());
                }
                app.library.details_pop = Some(pop);
            }
        }
        Message::ClosePop => {
            close_pop(app);
        }
        Message::NoteEdit(action) => {
            let Some(DetailsPop::Note(id)) = &app.library.details_pop else {
                return Task::none();
            };
            let id = id.clone();
            let edits = action.is_edit();
            app.note_editor.perform(action);
            if edits {
                app.library.note_draft = Some((id, app.note_editor.text()));
                app.note_generation = app.note_generation.wrapping_add(1);
                let generation = app.note_generation;
                return Task::perform(
                    async { tokio::time::sleep(NOTE_DEBOUNCE).await },
                    move |_| AppMessage::Entry(Message::NoteDebounce(generation)),
                );
            }
        }
        Message::NoteDebounce(generation) => {
            if generation == app.note_generation {
                save_note(app);
            }
        }
        Message::SaveNote => save_note(app),
        Message::Delete(id) => app.dialog = Some(Dialog::Delete { id, covers: true }),
        Message::ToggleDeleteCovers => {
            if let Some(Dialog::Delete { covers, .. }) = &mut app.dialog {
                *covers = !*covers;
            }
        }
        Message::Covers(message) => return pick::update(app, message),
        Message::Artist(message) => return artist::update(app, message),
        // A pick in Pick a cover, from the viewer or the form: saved at
        // once on an entry of the library, kept for Save in the form.
        Message::PickCover(cover_from) => pick::pick(app, cover_from),
        Message::AddToPlan(id) => app.dialog = Some(Dialog::AddToPlan { id }),
        Message::Close => {
            // × or a click outside, with Pick a cover open: the cover
            // that was in use is put back.
            pick::revert(app);
            app.dialog = None;
            app.ask_dropped();
        }
        Message::WarmCover(id) => app.library.cover_warm = Some(id),
        Message::ViewCover(id) => {
            app.library.details_rating_open = false;
            app.dialog = Some(Dialog::Cover(Box::new(CoverView {
                id,
                ..CoverView::default()
            })));
        }
        Message::ViewFoundCover(key) => {
            if app.discover.item(&key).is_some() {
                app.dialog = Some(Dialog::FoundCover(key));
            }
        }
        Message::ViewSeriesCover { id, media, name } => {
            app.library.details_rating_open = false;
            app.dialog = Some(Dialog::Cover(Box::new(CoverView {
                id,
                series: Some((media, name)),
                ..CoverView::default()
            })));
        }
        Message::ChooseSeriesCover => {
            if let Some(Dialog::Cover(view)) = &app.dialog
                && let Some((media, name)) = view.series.clone()
            {
                app.dialog = None;
                return app.act(AppMessage::Library(
                    crate::screens::library::Message::OpenSeriesCover(media, name),
                ));
            }
        }
        Message::StepCover(step) => {
            if let Some(Dialog::Cover(view)) = &app.dialog
                && !view.changing
                && let Some(id) = cover::neighbor(app, &view.id, step)
            {
                let series = view.series.clone();
                app.dialog = Some(Dialog::Cover(Box::new(CoverView {
                    id,
                    series,
                    ..CoverView::default()
                })));
            }
        }
        Message::ChangeCover => return change_cover(app),
        Message::DoneChangingCover => {
            if let Some(Dialog::Cover(view)) = &mut app.dialog {
                view.changing = false;
                view.before = None;
                view.pick = pick::PickState {
                    checked: view.pick.checked,
                    ..pick::PickState::default()
                };
            }
        }
        Message::SetCover(cover_from) => pick::pick(app, cover_from),
        Message::ViewerChoices { id, result } => {
            if let Some(Dialog::Cover(view)) = &mut app.dialog
                && view.id == id
            {
                view.loading = false;
                view.choices = Some(result);
            }
        }
        Message::ConfirmDelete => {
            if let Some(Dialog::Delete { id, covers }) = app.dialog.take() {
                if app.library.selected.as_deref() == Some(id.as_str()) {
                    app.library.selected = None;
                }
                let files = if covers {
                    dialogs::cover_files_of(app, &id)
                } else {
                    Vec::new()
                };
                app.apply(Operation::DeleteEntry { id });
                app.change_cover_files(
                    files
                        .into_iter()
                        .map(|path| crate::covers::Change::Delete { path })
                        .collect(),
                    None,
                );
            }
        }
        Message::TogglePlan(plan) => {
            if let Some(Dialog::AddToPlan { id }) = &app.dialog {
                let id = id.clone();
                toggle_plan(app, id, plan);
            }
        }
        message => return form_update(app, message),
    }
    // Popovers draw above everything, so none stays open under a dialog.
    if app.dialog.is_some() {
        app.library.close_popovers();
    }
    Task::none()
}

/// Whether the lookup is open alone, for an album's online match.
fn matching(app: &App) -> bool {
    matches!(&app.dialog, Some(Dialog::Form(form)) if form.matching.is_some())
}

/// A message for the open form (or the details' picker, which takes the
/// picker's messages the same way and never saves from here): the change,
/// then the work it asked for as tasks. Saving an entry filled from a pick
/// forgets its cover record, so the next look resolves through the source.
fn form_update(app: &mut App, message: Message) -> Task<AppMessage> {
    let library = app.repo.library();
    let platform = app.settings.platform.clone();
    let platforms = app
        .artwork
        .platforms()
        .and_then(|p| p.as_ref().ok())
        .cloned();
    let service = app.lookups.clone();
    let stores = app.artwork.stores().clone();
    let matched = match &app.dialog {
        Some(Dialog::Form(form)) => form
            .editing
            .as_deref()
            .and_then(|id| library.entry(id))
            .and_then(|entry| app.artwork.source_of(entry)),
        _ => None,
    };
    let ctx = Context {
        library,
        today: app.today,
        platform: platform.as_deref(),
        service: &service,
        platforms,
        matched,
        artwork: &app.artwork,
    };
    let Some(Dialog::Form(form) | Dialog::Tags(form)) = &mut app.dialog else {
        return Task::none();
    };
    let outcome = update_form(form, message, &ctx);
    let pending = std::mem::take(&mut form.pending);
    let picked = form.picked_match.is_some() || form.fetched;
    if let Some(mut operations) = outcome {
        // A type change takes the entry's own cover files to the new
        // type's folder, in the commit that saves the entry.
        let mut moves = Vec::new();
        for operation in &mut operations {
            if let Operation::UpdateEntry(entry) = operation {
                // A `cover_from` left as it was that finds no image goes:
                // the match's own cover is what the entry shows already.
                if let Some(before) = app.repo.library().entry(&entry.id)
                    && entry.cover_from.is_some()
                    && entry.cover_from == before.cover_from
                    && app.artwork.cover_from_finds_nothing(before)
                {
                    entry.cover_from = None;
                }
                moves.extend(move_covers(app, entry));
            }
        }
        let selected = operations.iter().find_map(|op| match op {
            Operation::AddEntry(entry) | Operation::UpdateEntry(entry) => Some(entry.id.clone()),
            // Rated on the album: the album it went to.
            Operation::SetTrackRating { album, .. } => Some(album.clone()),
            _ => None,
        });
        app.dialog = None;
        for operation in operations {
            app.apply(operation);
        }
        app.change_cover_files(moves, None);
        if let Some(id) = &selected {
            app.split_looked_at(id);
        }
        if picked && let Some(id) = &selected {
            app.artwork.forget(id);
        }
        app.library.selected = selected;
    }
    if app.dialog.is_some() {
        app.library.close_popovers();
    }
    start_pending(&service, &stores, pending)
}

/// The moves a type change asks of the entry's own cover files: each
/// file named after it, from the folder of its old type (or of the type
/// its id was made for) to the new type's, with the entry's `cover_from`
/// following the one it shows.
fn move_covers(app: &App, entry: &mut Entry) -> Vec<crate::covers::Change> {
    use crate::covers;
    let Some(before) = app.repo.library().entry(&entry.id) else {
        return Vec::new();
    };
    if before.media == entry.media {
        return Vec::new();
    }
    let to_folder = covers::folder(entry.media);
    let mut moves = Vec::new();
    for file in app.covers.candidates(before) {
        if file.folder() == to_folder {
            continue;
        }
        let to = format!("{to_folder}/{}", file.name());
        if entry.cover_from.as_deref().and_then(covers::repo_path) == Some(file.path.as_str()) {
            entry.cover_from = Some(covers::cover_from(&to));
        }
        moves.push(covers::Change::Move {
            from: file.path.clone(),
            to,
        });
    }
    moves
}

/// The tasks for the work a form change asked for.
fn start_pending(
    service: &Arc<Service>,
    stores: &lookup::store::Stores,
    pending: Vec<Pending>,
) -> Task<AppMessage> {
    let tasks = pending.into_iter().map(|work| match work {
        Pending::Debounce(generation) => {
            Task::perform(async { tokio::time::sleep(DEBOUNCE).await }, move |_| {
                AppMessage::Entry(Message::Debounce(generation))
            })
        }
        Pending::Search {
            generation,
            query,
            media,
            platform,
        } => {
            let service = service.clone();
            crate::app::steps(move |step: &mut dyn FnMut(SearchResult)| {
                service.search_steps(&query, media, platform.as_ref(), step);
            })
            .map(move |result| AppMessage::Entry(Message::SearchStep { generation, result }))
        }
        Pending::SplitsDebounce(generation) => {
            Task::perform(async { tokio::time::sleep(DEBOUNCE).await }, move |_| {
                AppMessage::Entry(Message::SplitsDue(generation))
            })
        }
        Pending::Splits { key, source, entry } => {
            let service = service.clone();
            let stores = stores.clone();
            Task::perform(
                crate::app::blocking(move || {
                    Ok(service.source_of(&source).and_then(|provider| {
                        lookup::split::load(
                            provider,
                            &stores,
                            &source,
                            &entry,
                            crate::clock::Timestamp::now(),
                        )
                    }))
                }),
                move |result| {
                    AppMessage::Entry(Message::Splits {
                        key: key.clone(),
                        splits: result.ok().flatten(),
                    })
                },
            )
        }
        Pending::Details(found) => {
            let service = service.clone();
            let source = found.source.clone();
            Task::perform(
                crate::app::blocking(move || {
                    Ok(match service.source_of(&found.source) {
                        Some(provider) => provider.details(&found).map(Box::new),
                        None => Ok(found),
                    })
                }),
                move |result| {
                    AppMessage::Entry(Message::Details {
                        source: source.clone(),
                        result: result.unwrap_or_else(|e| Err(lookup::Failure::other(e))),
                    })
                },
            )
        }
        Pending::Music {
            generation,
            request,
        } => {
            let service = service.clone();
            let asked = request.clone();
            Task::perform(
                crate::app::blocking(move || Ok(service.music_page(&request))),
                move |result| {
                    AppMessage::Entry(Message::MusicPage {
                        generation,
                        request: asked.clone(),
                        result: result.unwrap_or_else(|e| Err(lookup::Failure::other(e))),
                    })
                },
            )
        }
        Pending::FocusFilter => iced::widget::operation::focus(form::FILTER_ID),
        Pending::MusicYears {
            albums,
            epoch,
            generation,
        } => {
            let service = service.clone();
            type Facts = (String, Option<Released>, Option<Record>);
            crate::app::steps(move |step: &mut dyn FnMut(Facts)| {
                for album in albums {
                    if !epoch.is(generation) {
                        return;
                    }
                    // An ask that failed is an answer too: its songs are
                    // settled without it.
                    let (released, record) = service.album_facts(&album).unwrap_or_default();
                    step((album, released, record));
                }
            })
            .map(|(album, released, record)| {
                AppMessage::Entry(Message::MusicYear {
                    album,
                    released,
                    record,
                })
            })
        }
        Pending::ScrollTop => iced::widget::operation::snap_to(
            form::LOOKUP_LIST_ID,
            iced::widget::scrollable::RelativeOffset::START,
        ),
        Pending::CoverChoices {
            title,
            media,
            creator,
        } => {
            let service = service.clone();
            let asked = title.clone();
            Task::perform(
                crate::app::blocking(move || {
                    Ok(service.cover_choices(&title, media, creator.as_deref()))
                }),
                move |result| {
                    AppMessage::Entry(Message::CoverChoices {
                        title: asked.clone(),
                        result: result.unwrap_or_default(),
                    })
                },
            )
        }
    });
    Task::batch(tasks)
}

/// How many of the billed cast the form suggests, at most.
const MAX_ACTOR_TAGS: usize = 3;

/// The tags for an entry of `media` whose creator field reads `creator`,
/// found through a lookup that named `companies`: the author, director or
/// studio in its group, or the brand studio whose films carry its tag
/// rather than the director's (#pixar). Nothing for music, since an artist
/// is not a tag.
fn creator_tags(
    media: MediaType,
    creator: Option<&str>,
    companies: &[String],
) -> Vec<(String, TagCategory)> {
    let group = match media {
        MediaType::Books => TagCategory::Authors,
        MediaType::Movies | MediaType::Shows => TagCategory::Directors,
        MediaType::Games | MediaType::Anime => TagCategory::Studios,
        MediaType::Music => return Vec::new(),
    };
    if let Some(brand) = lookup::text::brand_studio_of(companies.iter().map(String::as_str)) {
        return vec![(brand.to_owned(), TagCategory::Studios)];
    }
    let mut tags: Vec<(String, TagCategory)> = Vec::new();
    for name in lookup::text::split_creators(creator.unwrap_or_default()) {
        let house = lookup::text::house_of(&name);
        let tag = house.map_or_else(|| text::slugify(&name), str::to_owned);
        if tag.is_empty() || tags.iter().any(|(t, _)| *t == tag) {
            continue;
        }
        tags.push((
            tag,
            if house.is_some() {
                TagCategory::Studios
            } else {
                group
            },
        ));
    }
    tags
}

/// What the open form draws from the lookups: the matches' thumbnails,
/// the cover spot's image, Pick a cover's thumbnails and, with a game's
/// platform in play, IGDB's platform list.
pub fn wanted(app: &App, wants: &mut Wants) {
    if let Some(Dialog::Cover(view)) = &app.dialog {
        cover::wanted(app, view, wants);
        return;
    }
    if let Some(Dialog::Artist(view)) = &app.dialog {
        artist::wanted(app, view, wants);
        return;
    }
    if let Some(Dialog::FoundCover(key)) = &app.dialog {
        cover::found_wanted(app, key, wants);
        return;
    }
    if let Some(Dialog::Review(review)) = &app.dialog {
        review::wanted(app, review, wants);
        return;
    }
    let Some(Dialog::Form(form)) = &app.dialog else {
        return;
    };
    for found in form.rows() {
        if let Some(url) = &found.cover_url {
            wants.images.push(url.clone());
        }
    }
    for artist in &form.music.artists {
        if let Some(url) = &artist.picture_url {
            wants.images.push(url.clone());
        }
    }
    // The overlap question shows the saved album's cover.
    if let Some(Replace {
        overlap: Overlap::Album { album_id, .. },
        ..
    }) = &form.replace
    {
        wants.covers.push(album_id.clone());
    }
    match form.cover_url() {
        Some(url) => wants.images.push(url),
        None => {
            if let Some(id) = &form.editing {
                wants.covers.push(id.clone());
            }
        }
    }
    if form.cover_dialog {
        pick::wanted(app, wants);
    }
    if form.media == MediaType::Games && (form.platform_open || form.platform_filter.is_some()) {
        wants.platforms = true;
    }
}

/// Change cover…: Pick a cover opens beside the cover and asks for the
/// other matches for the title once.
fn change_cover(app: &mut App) -> Task<AppMessage> {
    let service = app.lookups.clone();
    // The list of the owner's files again when it is a while old, so one
    // committed by hand meanwhile is offered.
    let listing = app.list_covers_if_stale();
    let Some(Dialog::Cover(view)) = &app.dialog else {
        return Task::none();
    };
    // A song shows its album's cover: the matches are the album's.
    let Some(entry) = app
        .repo
        .library()
        .entry(&view.id)
        .map(|entry| pick::cover_owner(app, entry))
    else {
        return Task::none();
    };
    let (title, media) = (entry.title.trim().to_owned(), entry.media);
    let creator = entry.creator.clone().filter(|c| !c.trim().is_empty());
    let before = pick::Before::of(entry);
    let Some(Dialog::Cover(view)) = &mut app.dialog else {
        return Task::none();
    };
    view.changing = true;
    view.before.get_or_insert(before);
    let asked = view.choices.is_some() || view.loading;
    if !asked && service.is_instant() {
        view.choices = Some(service.cover_choices(&title, media, creator.as_deref()));
    }
    // Whether the lookup has a cover by now, for a title that shows one
    // of the owner's files.
    let online = pick::check_online(app);
    if asked || service.is_instant() {
        return Task::batch([listing, online]);
    }
    let Some(Dialog::Cover(view)) = &mut app.dialog else {
        return Task::none();
    };
    view.loading = true;
    let id = view.id.clone();
    let choices = Task::perform(
        crate::app::blocking(move || Ok(service.cover_choices(&title, media, creator.as_deref()))),
        move |result| {
            AppMessage::Entry(Message::ViewerChoices {
                id: id.clone(),
                result: result.unwrap_or_default(),
            })
        },
    );
    Task::batch([listing, online, choices])
}

/// Whether the music lookup is on screen, so Shift+← and Shift+→ move
/// its switch.
pub fn music_lookup_open(app: &App) -> bool {
    matches!(&app.dialog, Some(Dialog::Form(form))
        if form.media == MediaType::Music
            && form.matching.is_none()
            && (form.editing.is_none() || form.again)
            && form.picker.is_none()
            && !form.cover_dialog)
}

/// Whether the form waits on a lookup, so the window ticks for its
/// spinner.
pub fn is_busy(app: &App) -> bool {
    matches!(&app.dialog, Some(Dialog::Form(form)) if form.fetching.is_some()
            || form.searching
            || form.choices_loading
            || form.music.loading_more
            || form.music.loading_songs()
            || form.music.checking()
            || form.music.extended == Extended::Searching)
}

/// The details' picker's Done: the tags the form holds go on the entry
/// as one change, after the new tags are filed and the categories changed
/// in the picker are applied, as the form does on Save. Nothing is written
/// when nothing changed.
fn save_tags(app: &mut App, form: &Form) {
    let library = app.repo.library().clone();
    let Some(base) = form.editing.as_deref().and_then(|id| library.entry(id)) else {
        return;
    };
    let entry = form.entry(Some(base), &library, app.today);
    let mut operations = form.tag_operations(&library);
    if !operations.is_empty()
        || entry.tags != base.tags
        || entry.tag_categories != base.tag_categories
    {
        operations.push(Operation::SetTags {
            id: base.id.clone(),
            tags: entry.tags,
            tag_categories: entry.tag_categories,
        });
    }
    for operation in operations {
        app.apply(operation);
    }
}

/// Saves the note typed in the details pane when it differs from the
/// saved one: on Enter, and before the pane moves on to another entry, a
/// page, a screen or the form.
pub fn save_note(app: &mut App) {
    let Some((id, note)) = app.library.note_draft.take() else {
        return;
    };
    let note = note.trim().to_owned();
    if app
        .repo
        .library()
        .entry(&id)
        .is_some_and(|entry| entry.note != note)
    {
        app.apply(Operation::SetNote { id, note });
    }
}

/// Adds entry `id` to `plan`, or takes it out when it is in it: a row of
/// the Add to plan dialog, or of the right-click menu's submenu.
pub fn toggle_plan(app: &mut App, id: String, plan: String) {
    let library = app.repo.library();
    let in_plan = library
        .plan(&plan)
        .is_some_and(|p| p.item_for(&id).is_some());
    let done = library
        .entry(&id)
        .is_some_and(|e| e.status == EntryStatus::Done);
    let operation = if in_plan {
        Operation::RemovePlanItem { plan, entry: id }
    } else {
        Operation::SetPlanItem {
            plan,
            item: new_item(id, done),
        }
    };
    app.apply(operation);
}

/// A new plan item; an entry already done is a repeat (a rewatch or
/// re-read).
fn new_item(entry: String, done: bool) -> PlanItem {
    PlanItem {
        entry,
        done: false,
        repeat: done,
        note: String::new(),
        when: None,
    }
}

/// Changes the form; on Save, returns the operations that make the change.
fn update_form(form: &mut Form, message: Message, ctx: &Context) -> Option<Vec<Operation>> {
    let library = ctx.library;
    let today = ctx.today;
    match message {
        Message::Type(media) => {
            form.media = media;
            form.picked = None;
            form.picked_match = None;
            form.fetching = None;
            form.choices = None;
            form.choices_loading = false;
            // The lookup id, a picked cover and the platform go with the
            // type; one of the owner's own files stays, and moves to the
            // new type's folder when the entry is saved.
            if !crate::covers::is_repo(form.cover_from.as_deref()) {
                form.cover_from = None;
                form.cover_keep_mine = None;
            }
            form.choices = None;
            form.choices_loading = false;
            form.platform_filter = None;
            form.platform_open = false;
            form.ebook_note = false;
            form.music.artist = None;
            form.music.artists.clear();
            form.seasons_from = None;
            form.seasons_seeded = false;
            form.ensure_season();
            form.ask_splits(ctx);
            form.search(ctx);
        }
        Message::Query(query) => {
            form.query = query;
            form.picked = None;
            // Typing goes back to the search from an artist's list, and
            // to the standard results.
            if form.music.artist.take().is_some() {
                form.music.drop_extended();
                form.music_search(ctx, true);
                return None;
            }
            form.search(ctx);
        }
        Message::LookupScrolled(near_end) => {
            if near_end {
                form.more_music(ctx);
            }
        }
        Message::MusicPage {
            generation,
            request,
            result,
        } => form.music_answer(generation, request, result, ctx),
        Message::MusicYear {
            album,
            released,
            record,
        } => form.album_facts(album, released, record),
        Message::HoldSongs(held) => {
            form.music.held = held;
            form.regroup();
        }
        Message::ExtendedSearch => form.extended_search(ctx),
        Message::StandardResults => form.standard_results(ctx),
        Message::OpenArtist(index) => {
            if let Some(artist) = form.music.artists.get(index).cloned() {
                form.music.artist = Some(artist);
                form.picked = None;
                form.music_search(ctx, true);
            }
        }
        Message::OpenVersions(index) => {
            let music = &form.music;
            let key = music
                .row_groups
                .get(index)
                .and_then(|group| music.groups.get(*group))
                .filter(|_| music.versions.is_none() && music.versions_of(index) > 1)
                .map(|group| group.key.clone());
            if let Some(key) = key {
                form.music.versions = Some(key);
                form.regroup();
                form.pending.push(Pending::ScrollTop);
            }
        }
        Message::SongFilter(filter) => {
            if form.music.artist.is_some() && form.music.versions.is_none() {
                form.music.filter = filter;
                form.regroup();
                form.pending.push(Pending::ScrollTop);
            }
        }
        // Out of a song's releases first, then out of an artist's list.
        Message::BackToResults => {
            if form.music.versions.take().is_some() {
                form.regroup();
                form.pending.push(Pending::ScrollTop);
            } else if form.music.artist.take().is_some() {
                form.picked = None;
                form.music_search(ctx, true);
            }
        }
        Message::ScopeKey { step, focused } => {
            if focused && form.media == MediaType::Music && (form.editing.is_none() || form.again) {
                let kind = if step < 0 {
                    EntryKind::Album
                } else {
                    EntryKind::Song
                };
                form.set_scope(kind, ctx);
            }
        }
        Message::Debounce(generation) => form.start_search(generation, ctx),
        Message::SearchStep { generation, result } => form.searched(generation, result, ctx),
        // The music list on show again, in the catalog it is from.
        Message::RetryLookup if form.media == MediaType::Music => form.music_search(ctx, true),
        Message::RetryLookup => form.search(ctx),
        Message::Pick(index) => {
            let found = form.rows().nth(index).cloned();
            if let Some(found) = found {
                form.picked = Some(index);
                form.pick(found, ctx);
            }
        }
        Message::PickMatch(found) => form.pick(*found, ctx),
        Message::Details { source, result } => {
            if form.fetching.as_deref() == Some(source.as_str()) {
                form.fetching = None;
                if let Ok(full) = result {
                    form.apply_details(&full, library);
                    form.ask_splits(ctx);
                }
            }
        }
        Message::LookAgain => {
            form.again = true;
            form.query = form.title.clone();
            form.picked = None;
            form.platform_filter = form
                .platforms
                .iter()
                .find(|p| form.platforms_on.contains(*p))
                .cloned();
            form.search(ctx);
        }
        Message::CancelLookAgain => {
            form.again = false;
            form.picked = None;
            form.platform_open = false;
        }
        Message::OpenCover => form.open_cover(ctx),
        Message::CoverChoices { title, result } => {
            form.choices_loading = false;
            if title == form.title.trim() {
                form.choices = Some(result);
            }
        }
        Message::CloseCover => {
            form.cover_dialog = false;
            form.pick = pick::PickState::default();
        }
        Message::TogglePlatformPicker => {
            form.platform_open = !form.platform_open;
            form.platform_query.clear();
        }
        Message::PlatformQuery(query) => form.platform_query = query,
        Message::PickPlatform(platform) => {
            form.platform_filter = platform;
            form.platform_open = false;
            form.platform_query.clear();
            form.picked = None;
            form.search(ctx);
        }
        // ↑ and ↓ in Split into compare the splits.
        Message::MovePick(step) if form.split_dialog.is_some() => {
            let count = form.split_rows().len() as isize + 1;
            form.split_dialog = form
                .split_dialog
                .map(|row| (row as isize + step).clamp(0, count - 1) as usize);
        }
        Message::MovePick(step) => {
            let count = form.rows().count();
            if count > 0 {
                let next = form.picked.map_or(0, |i| {
                    (i as isize + step).rem_euclid(count as isize) as usize
                });
                // Near the end of the music list, its next page comes.
                if next + 3 >= form.matches().len() {
                    form.more_music(ctx);
                }
                // Only marked: a pick leaves the lookup (`matching`).
                if form.matching.is_some() {
                    form.picked = Some(next);
                    return None;
                }
                return update_form(form, Message::Pick(next), ctx);
            }
        }
        Message::Manual => {
            form.music.artist = None;
            form.query.clear();
            form.picked = None;
            form.picked_match = None;
            form.fetching = None;
            form.source = None;
            form.search(ctx);
        }
        Message::Title(title) => form.title = title,
        Message::Creator(creator) => form.creator = creator,
        Message::Released(released) => {
            form.released = released;
            form.ebook_note = false;
        }
        Message::TogglePlatform(platform) => {
            if !form.platforms_on.remove(&platform) {
                if !form.platforms.contains(&platform) {
                    form.platforms.push(platform.clone());
                }
                form.platforms_on.insert(platform);
            }
            form.date_by_platforms(false);
        }
        Message::OpenOtherPlatform => form.other_platform = Some(String::new()),
        Message::OtherPlatform(name) => form.other_platform = Some(name),
        Message::AddOtherPlatform => {
            let name = form
                .other_platform
                .take()
                .map(|n| text::normalize_platform(&n))
                .unwrap_or_default();
            if !name.is_empty() {
                if !form.platforms.contains(&name) {
                    form.platforms.push(name.clone());
                }
                form.platforms_on.insert(name);
                form.date_by_platforms(false);
            }
        }
        Message::ToggleFormat(format) => {
            if !form.formats.remove(&format) {
                form.formats.insert(format);
            }
        }
        Message::Kind(kind) if form.media == MediaType::Music => form.set_scope(kind, ctx),
        Message::Kind(kind) => form.kind = kind,
        Message::Album(album) => form.album = album,
        Message::Status(status) => {
            form.status = status;
            // A one-season show's status is Season 1's.
            if form.uses_seasons()
                && let [only] = form.seasons.as_mut_slice()
            {
                only.status = Some(status);
                only.fresh = None;
            }
        }
        Message::SeasonDate(number, date) => {
            if let Some(season) = form.seasons.iter_mut().find(|s| s.number == number) {
                season.released = date;
            }
        }
        Message::SeasonStatus(number, status) => {
            form.season_menu = None;
            if let Some(season) = form.seasons.iter_mut().find(|s| s.number == number) {
                season.status = status;
                if status.is_some() {
                    season.fresh = None;
                }
            }
            if form.seasons.len() == 1 {
                form.status = status.unwrap_or(EntryStatus::Want);
            }
        }
        Message::SeasonCatchUp(number) => {
            form.season_menu = None;
            let seasons: Vec<Season> = form.seasons.iter().map(SeasonDraft::to_season).collect();
            for (season, saved) in form.seasons.iter_mut().zip(&seasons) {
                if season.number < number && !saved.is_ahead(&seasons, today) {
                    season.status = Some(EntryStatus::Done);
                    season.fresh = None;
                }
            }
        }
        Message::FormSeasonMenu(menu) => form.season_menu = menu,
        Message::RemoveSeasonDraft(number) => {
            form.keep_status(today);
            form.seasons.retain(|s| s.number != number);
            form.settle_only_season();
            form.season_menu = None;
        }
        Message::AddSeason => {
            // The season that was the only one keeps the show's status.
            form.settle_only_season();
            let next = form.seasons.iter().map(|s| s.number).max().unwrap_or(0) + 1;
            form.seasons.push(SeasonDraft::new(next));
        }
        Message::AnimeKind(kind) => {
            form.anime_kind = Some(kind);
            form.ensure_season();
            form.ask_splits(ctx);
        }
        Message::AskSplits => form.ask_splits(ctx),
        Message::TmdbShow(typed) => {
            form.tmdb = typed;
            if form.typed_tmdb().is_ok() {
                if ctx.service.is_instant() {
                    form.ask_splits(ctx);
                } else {
                    form.splits_generation += 1;
                    form.pending
                        .push(Pending::SplitsDebounce(form.splits_generation));
                }
            }
        }
        Message::SplitsDue(generation) => {
            if generation == form.splits_generation {
                form.ask_splits(ctx);
            }
        }
        Message::Splits { key, splits } => {
            if form.splits_key.as_deref() == Some(key.as_str()) {
                form.splits = splits;
            }
        }
        Message::OpenSplit => {
            if form.offers_split() {
                form.season_menu = None;
                form.split_dialog = Some(form.current_split_row(today));
            }
        }
        Message::SelectSplit(row) => {
            if form.split_dialog.is_some() && row <= form.split_rows().len() {
                form.split_dialog = Some(row);
            }
        }
        Message::UseSplit => form.use_split(today),
        Message::CloseSplit => form.split_dialog = None,
        Message::Pages(pages) => form.pages = pages,
        Message::SeriesName(name) => form.series_name = name,
        Message::SeriesNumber(number) => form.series_number = number,
        Message::ToggleRating => form.rating_open = !form.rating_open,
        Message::Rate(rating) => {
            form.rating = rating;
            form.rating_open = false;
        }
        Message::RemoveTag(tag, category) => form.untick(&tag, category, library),
        Message::AddSuggested(suggestion) => {
            form.suggested.retain(|s| *s != suggestion);
            let Suggestion { tag, categories } = suggestion;
            if library.all_tags().any(|t| t == tag) {
                form.tick(&tag, categories.first().copied(), library);
            } else {
                // A new tag still goes through the confirmation, on the
                // categories the suggestion names.
                form.new_tag = Some(NewTag {
                    name: tag,
                    categories: match categories.is_empty() {
                        true => vec![TagCategory::default_for(form.media)],
                        false => categories,
                    },
                });
            }
        }
        Message::Description(action) => form.description.perform(action),
        Message::Note(note) => form.note = note,
        Message::ToggleSeasonalOnly => form.seasonal_only = !form.seasonal_only,
        Message::AlsoPlan(plan) => form.also_plan = plan,
        Message::OpenPicker => form.picker = Some(form.picker_state(library)),
        Message::ClosePicker => form.picker = None,
        Message::Picker(message) => {
            if let Some(picker) = &mut form.picker {
                picker.update(&message);
            }
            match message {
                PickerMessage::Toggle(tag, category) => {
                    if form.has_tag_as(&tag, category, library) {
                        form.untick(&tag, category, library);
                    } else {
                        form.tick(&tag, category, library);
                    }
                }
                PickerMessage::AddTo(tag, category) => {
                    form.tick(&tag, Some(category), library);
                    form.open_group(category);
                }
                PickerMessage::Categories(tag) => {
                    let draft = form.categories_of(&tag, library);
                    form.categories = Some(CategoriesDialog {
                        tag,
                        draft,
                        tick_added: false,
                    });
                }
                PickerMessage::AddElsewhere(tag) => {
                    let draft = form.categories_of(&tag, library);
                    if !draft.is_empty() {
                        form.categories = Some(CategoriesDialog {
                            tag,
                            draft,
                            tick_added: true,
                        });
                    }
                }
                _ => {}
            }
        }
        Message::PickerClear => {
            form.tags.clear();
            form.tag_categories.clear();
            form.new_tags.clear();
        }
        Message::CreateTag => {
            let name = form
                .picker
                .as_ref()
                .map(|p| text::normalize_tag(p.typed()))
                .unwrap_or_default();
            // Created from inside a long group, the tag starts in it.
            let category = form
                .picker
                .as_ref()
                .and_then(|p| p.drill.as_ref())
                .map(|drill| drill.category)
                .filter(|category| category.used_for(form.media))
                .unwrap_or(TagCategory::default_for(form.media));
            if !name.is_empty() {
                form.new_tag = Some(NewTag {
                    name,
                    categories: vec![category],
                });
            }
        }
        Message::NewTagCategory(category) => {
            if let Some(new_tag) = &mut form.new_tag {
                new_tag.categories = TagCategory::toggled(&new_tag.categories, category);
            }
        }
        Message::ConfirmNewTag => {
            if form
                .new_tag
                .as_ref()
                .is_some_and(|n| n.categories.is_empty())
            {
                return None;
            }
            if let Some(NewTag { name, categories }) = form.new_tag.take() {
                if !form.tags.contains(&name) {
                    form.tags.push(name.clone());
                }
                if categories.len() > 1 {
                    form.tag_categories.insert(name.clone(), categories.clone());
                }
                for &category in &categories {
                    form.open_group(category);
                }
                form.new_tags.push((name, categories));
                if let Some(picker) = &mut form.picker {
                    picker.clear_typed();
                }
            }
        }
        Message::CancelNewTag => form.new_tag = None,
        Message::CategoryDraft(category) => {
            if let Some(dialog) = &mut form.categories {
                // At least one stays.
                if dialog.draft != [category] {
                    dialog.draft = TagCategory::toggled(&dialog.draft, category);
                }
            }
        }
        Message::SaveCategories => {
            if let Some(CategoriesDialog {
                tag,
                draft,
                tick_added,
            }) = form.categories.take()
            {
                let before = form.categories_of(&tag, library);
                if before != draft {
                    match form.new_tags.iter_mut().find(|(t, _)| *t == tag) {
                        Some((_, filed)) => *filed = draft.clone(),
                        None if library.categories_of(&tag) == draft => {
                            form.recategorized.remove(&tag);
                        }
                        None => {
                            form.recategorized.insert(tag.clone(), draft.clone());
                        }
                    }
                    form.rekey(&tag, &before, &draft);
                }
                // "+ Add to another category": the tag goes on this entry
                // as each category it was given, as "+ Add to Actors" does.
                let added: Vec<TagCategory> = draft
                    .iter()
                    .copied()
                    .filter(|c| tick_added && !before.contains(c))
                    .collect();
                for &category in &added {
                    form.tick(&tag, Some(category), library);
                    form.open_group(category);
                }
                if let Some(&first) = draft.first() {
                    form.open_group(first);
                }
            }
        }
        Message::CancelCategories => form.categories = None,
        Message::ReplacePick(choice) => {
            if let Some(replace) = &mut form.replace
                && replace.overlap.can(choice)
            {
                replace.pick = choice;
            }
        }
        Message::ReplaceGo => {
            if let Some(replace) = form.replace.take() {
                form.replace_answer = Some(replace.pick);
                return update_form(form, Message::Save, ctx);
            }
        }
        Message::ReplaceCancel => {
            form.replace = None;
            form.replace_answer = None;
        }
        Message::Save => {
            if !form.can_save() {
                return None;
            }
            let base = form.editing.as_deref().and_then(|id| library.entry(id));
            // The library's spellings of the creator, album and series
            // (the phone's DESIGN.md section 2, Spellings).
            let mut entry = text::with_library_spellings(
                form.entry(base, library, today),
                &library.entries,
                base,
            );

            // Music that overlaps what is saved asks first.
            let songs = if music::is_song(&entry) {
                Vec::new()
            } else {
                music::songs_from_album(&library.entries, &entry)
            };
            let album = if music::is_song(&entry) {
                music::album_of_song(&library.entries, &entry)
            } else {
                None
            };
            let overlaps =
                entry.media == MediaType::Music && (!songs.is_empty() || album.is_some());
            if overlaps && form.replace_answer.is_none() {
                form.replace = Some(Replace::new(match album {
                    Some(album) => Overlap::Album {
                        album: album.title.clone(),
                        album_id: album.id.clone(),
                        song: entry.title.clone(),
                        adding: base.is_none(),
                        rating: entry.rating,
                    },
                    None => Overlap::Songs {
                        album: entry.title.clone(),
                        songs: songs.iter().map(|s| s.title.clone()).collect(),
                    },
                }));
                return None;
            }
            let answer = form.replace_answer.filter(|_| overlaps);
            // Rated on the album: the song's rating in its tracks, with
            // the song's lookup id, and no entry of its own.
            if answer == Some(ReplaceChoice::RateOnAlbum)
                && let Some(album) = album
                && let Some(rating) = entry.rating
            {
                let fetched = ctx.artwork.known_tracks(album);
                let id = entry.source.as_deref();
                return Some(vec![Operation::SetTrackRating {
                    album: album.id.clone(),
                    title: entry.title.clone(),
                    track_id: entry.source.clone(),
                    place: music::place_on(album, &fetched, &entry.title, id),
                    rating: Some(rating),
                }]);
            }
            let mut removals = Vec::new();
            if answer == Some(ReplaceChoice::Replace) {
                if entry.media == MediaType::Music && !music::is_song(&entry) {
                    entry = music::absorb_songs(entry, &songs);
                }
                let gone = songs.iter().copied().chain(album);
                removals = gone
                    .map(|e| Operation::DeleteEntry { id: e.id.clone() })
                    .collect();
            }

            let mut operations = form.tag_operations(library);
            let id = entry.id.clone();
            let done = entry.status == EntryStatus::Done;
            operations.push(if base.is_some() {
                Operation::UpdateEntry(entry)
            } else {
                Operation::AddEntry(entry)
            });
            if let Some(plan) = form.also_plan.clone()
                && library
                    .plan(&plan)
                    .is_some_and(|p| p.item_for(&id).is_none())
            {
                operations.push(Operation::SetPlanItem {
                    plan,
                    item: new_item(id, done),
                });
            }
            operations.extend(removals);
            return Some(operations);
        }
        _ => {}
    }
    None
}

/// Esc: the innermost layer of the open dialog first. False when no
/// dialog was open.
pub fn dismiss_top(app: &mut App) -> bool {
    match &mut app.dialog {
        Some(Dialog::Tags(form)) => {
            if form.new_tag.take().is_none()
                && form.categories.take().is_none()
                && !form.picker.as_mut().is_some_and(PickerState::dismiss_inner)
            {
                app.dialog = None;
            }
            true
        }
        // Esc in Pick a cover is no Done: what was in use is put back.
        Some(Dialog::Cover(view)) => {
            if pick::dismiss_inner(&mut view.pick) {
            } else if view.changing {
                pick::revert(app);
                let _ = update(app, Message::DoneChangingCover);
            } else {
                app.dialog = None;
            }
            true
        }
        Some(Dialog::Artist(view)) => {
            if pick::dismiss_inner(&mut view.pick) {
            } else if view.changing {
                pick::revert(app);
                let _ = update(app, Message::Artist(artist::Message::Done));
            } else {
                app.dialog = None;
            }
            true
        }
        Some(Dialog::Tracks(form)) => {
            if !form.dismiss_inner() {
                app.dialog = None;
            }
            true
        }
        Some(Dialog::Form(form)) if form.matching.is_some() => {
            review::back(app);
            true
        }
        Some(Dialog::Form(form)) => {
            if form.replace.take().is_none()
                && form.new_tag.take().is_none()
                && form.categories.take().is_none()
                && form.season_menu.take().is_none()
                && form.split_dialog.take().is_none()
                && !(form.cover_dialog && pick::dismiss_inner(&mut form.pick))
                && !std::mem::take(&mut form.cover_dialog)
                && !std::mem::take(&mut form.platform_open)
                && !form.picker.as_mut().is_some_and(PickerState::dismiss_inner)
                && form.picker.take().is_none()
                && !std::mem::take(&mut form.rating_open)
            {
                app.dialog = None;
            }
            true
        }
        Some(_) => {
            app.dialog = None;
            true
        }
        None => std::mem::take(&mut app.library.details_rating_open) || close_pop(app),
    }
}

/// Closes the details pane's popover, saving the note when it was the
/// note editor. Whether one was open.
pub fn close_pop(app: &mut App) -> bool {
    match app.library.details_pop.take() {
        Some(DetailsPop::Note(_)) => {
            save_note(app);
            true
        }
        Some(_) => true,
        None => false,
    }
}

/// Enter: the open dialog's main action. In the form the tag picker's
/// layers and the lookup's pick come first, then Enter saves, as Ctrl+Enter
/// always does. Not while a lookup is under way or a menu is open, nor in
/// Add before a match is picked, so a typed search is never saved as it is.
pub fn confirm(app: &mut App) -> Task<AppMessage> {
    let message = match &app.dialog {
        Some(Dialog::Form(form) | Dialog::Tags(form)) if form.new_tag.is_some() => {
            Message::ConfirmNewTag
        }
        Some(Dialog::Form(form) | Dialog::Tags(form)) if form.categories.is_some() => {
            Message::SaveCategories
        }
        Some(Dialog::Tags(_)) => Message::SaveTags,
        Some(Dialog::Form(form)) if form.replace.is_some() => Message::ReplaceGo,
        Some(Dialog::Form(form)) if form.split_dialog.is_some() => Message::UseSplit,
        Some(Dialog::Form(form)) if form.picker.is_some() => Message::ClosePicker,
        Some(Dialog::Form(form)) if form.matching.is_some() => {
            Message::Pick(form.picked.unwrap_or(0))
        }
        Some(Dialog::Review(_)) => Message::Review(review::Message::Connect),
        Some(Dialog::Form(form)) if form.picked.is_none() && !form.matches().is_empty() => {
            Message::Pick(0)
        }
        Some(Dialog::Form(form)) if form.enter_saves() => Message::Save,
        Some(Dialog::Delete { .. }) => Message::ConfirmDelete,
        Some(Dialog::AddToPlan { .. }) => Message::Close,
        Some(Dialog::SeasonDropped { .. }) => Message::KeepSeason,
        // Pick a cover's Done, with none of its own dialogs over it.
        Some(Dialog::Cover(view)) if view.changing && pick::is_plain(&view.pick) => {
            Message::DoneChangingCover
        }
        Some(Dialog::Artist(view)) if view.changing && pick::is_plain(&view.pick) => {
            Message::Artist(artist::Message::Done)
        }
        _ => return Task::none(),
    };
    update(app, message)
}

/// Whether the queued changes wait: Pick a cover is open beside a cover
/// or a photo, where a pick is saved at once and put back when the
/// picker is left without Done. Sent only once it is shut, a pick that
/// was put back makes no commit.
pub fn holds_sync(app: &App) -> bool {
    match &app.dialog {
        Some(Dialog::Cover(view)) => view.before.is_some(),
        Some(Dialog::Artist(view)) => view.before.is_some(),
        _ => false,
    }
}

/// A click on the scrim: the details' tag picker keeps what was picked,
/// as Done does; every other dialog closes as its X does.
pub fn dismiss_message(dialog: &Dialog) -> Message {
    match dialog {
        Dialog::Tags(_) => Message::SaveTags,
        _ => Message::Close,
    }
}

/// The open dialog over `base`.
pub fn overlay<'a>(app: &'a App, base: Element<'a, AppMessage>) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let on_dismiss = app.dialog.as_ref().map_or(Message::Close, dismiss_message);
    let dialog = app.dialog.as_ref().map(|dialog| match dialog {
        Dialog::Form(form) => form::view(app, form),
        Dialog::Tags(form) => form::tags_view(app, form),
        Dialog::Delete { id, covers } => dialogs::delete(app, id, *covers),
        Dialog::AddToPlan { id } => dialogs::add_to_plan(app, id),
        Dialog::SeasonDropped { id, season } => dialogs::season_dropped(app, id, *season),
        Dialog::Cover(view) => cover::view(app, view),
        Dialog::Artist(view) => artist::view(app, view),
        Dialog::FoundCover(key) => cover::found_view(app, key),
        Dialog::Tracks(form) => tracks::view(app, form),
        Dialog::Review(review) => review::view(app, review),
    });
    // Always a stack, so the tree under it keeps its state (`ui::modal`).
    iced::widget::stack![
        ui::modal(base, dialog, AppMessage::Entry(on_dismiss), &tokens),
        tracks::toast(app),
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Date;
    use crate::screens::Screen;

    fn app() -> App {
        let mut app = App::new(Screen::Library);
        app.today = Date::parse("2026-10-19").unwrap();
        app
    }

    fn send(app: &mut App, message: Message) {
        let _ = update(app, message);
    }

    fn form(app: &App) -> &Form {
        match &app.dialog {
            Some(Dialog::Form(form) | Dialog::Tags(form)) => form,
            other => panic!("no form: {other:?}"),
        }
    }

    #[test]
    fn a_series_add_searches_for_the_title_it_fills_in() {
        let mut app = app();
        send(
            &mut app,
            Message::AddWithTitle(MediaType::Games, "castlevania".into()),
        );
        assert_eq!(form(&app).query, "castlevania");
        assert!(!form(&app).matches().is_empty(), "searched at once");
    }

    #[test]
    fn without_a_default_platform_every_fetched_platform_is_picked() {
        let mut app = app();
        app.settings.platform = None;
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Games));
        send(&mut app, Message::Query("castlevania".into()));
        send(&mut app, Message::Pick(0));
        assert_eq!(form(&app).platforms_on.len(), 4);

        // A default the game did not come out on changes nothing either.
        app.settings.platform = Some("Steam Deck".into());
        send(&mut app, Message::Pick(0));
        assert_eq!(form(&app).platforms_on.len(), 4);
    }

    #[test]
    fn a_games_date_is_its_release_on_the_platforms_picked() {
        let mut app = app();
        app.settings.platform = Some("PC".into());
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Games));
        send(&mut app, Message::Query("lords of shadow".into()));
        assert_eq!(
            form(&app).matches()[0].released.unwrap().to_string(),
            "2010-10-05",
            "the row keeps the first release anywhere"
        );
        send(&mut app, Message::Pick(0));
        let f = form(&app);
        assert_eq!(f.platforms_on.iter().collect::<Vec<_>>(), ["PC"]);
        assert_eq!(f.released, "2013-08-27", "the default platform's date");

        // The date follows the platforms ticked: the first of them.
        send(&mut app, Message::TogglePlatform("Xbox 360".into()));
        assert_eq!(form(&app).released, "2010-10-05");
        send(&mut app, Message::TogglePlatform("Xbox 360".into()));
        assert_eq!(form(&app).released, "2013-08-27");
        // A platform the lookup has no date for, or none picked: the
        // first release anywhere.
        send(&mut app, Message::TogglePlatform("PC".into()));
        send(&mut app, Message::TogglePlatform("PC".into()));
        assert_eq!(form(&app).released, "2013-08-27");
        send(&mut app, Message::TogglePlatform("PC".into()));
        send(&mut app, Message::OpenOtherPlatform);
        send(&mut app, Message::OtherPlatform("Steam Deck".into()));
        send(&mut app, Message::AddOtherPlatform);
        assert_eq!(form(&app).released, "2010-10-05");
        send(&mut app, Message::TogglePlatform("Steam Deck".into()));
        assert_eq!(form(&app).released, "2010-10-05");

        // A date the owner typed stays whatever is ticked.
        send(&mut app, Message::Released("2014".into()));
        send(&mut app, Message::TogglePlatform("PC".into()));
        assert_eq!(form(&app).released, "2014");

        // A search on one platform dates the rows by it too.
        send(&mut app, Message::PickPlatform(Some("PC".into())));
        assert_eq!(
            form(&app).matches()[0].released.unwrap().to_string(),
            "2013-08-27"
        );
    }

    #[test]
    fn seasonal_only_is_read_toggled_and_saved() {
        let mut app = app();
        let id = "books/a-christmas-carol-1843";
        send(&mut app, Message::Edit(id.into()));
        assert!(form(&app).seasonal_only, "read from the entry");
        send(&mut app, Message::ToggleSeasonalOnly);
        send(&mut app, Message::Save);
        assert!(!app.repo.library().entry(id).unwrap().seasonal_only);

        send(&mut app, Message::Add);
        assert!(!form(&app).seasonal_only, "off for a new entry");
        send(&mut app, Message::Type(MediaType::Games));
        send(&mut app, Message::Query("castlevania".into()));
        send(&mut app, Message::Pick(0));
        send(&mut app, Message::ToggleSeasonalOnly);
        send(&mut app, Message::Save);
        let saved = app.repo.library();
        let saved = saved
            .entry("games/castlevania-belmonts-curse-2026")
            .unwrap();
        assert!(saved.seasonal_only);
    }

    #[test]
    fn no_cover_yet_shows_only_without_a_cover() {
        let mut app = app();
        let id = "movies/the-mummy-1999";
        send(&mut app, Message::Edit(id.into()));
        let shows = |app: &App| {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            ui.find("No cover yet · click to add").is_ok()
        };
        assert!(shows(&app), "no match and no cover");
        // A cover found by the title, for an entry saved without a match.
        let entry = app.repo.library().entry(id).unwrap().clone();
        let _ = app.artwork.update(
            crate::artwork::Message::CoverResolved {
                id: id.into(),
                key: crate::artwork::Artwork::key_for(&entry),
                outcome: Ok(crate::artwork::Found::of(
                    Some("https://image.tmdb.org/t/p/w342/m.jpg".into()),
                    None,
                )),
            },
            app.repo.library(),
        );
        assert!(!shows(&app));
    }

    #[test]
    fn a_picked_match_fills_the_form_and_saves_a_new_entry() {
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Games));
        send(&mut app, Message::Query("castlevania".into()));
        send(&mut app, Message::Pick(0));
        let filled = form(&app);
        assert_eq!(filled.title, "Castlevania: Belmont's Curse");
        assert!(
            filled.tags.contains(&"metroidvania".to_owned()),
            "a known tag goes on"
        );
        assert!(
            filled.suggested.iter().any(|s| s.tag == "soulslike"),
            "a new one is offered"
        );
        send(&mut app, Message::AlsoPlan(Some("halloween-2026".into())));
        send(&mut app, Message::Save);

        assert!(app.dialog.is_none());
        let id = "games/castlevania-belmonts-curse-2026";
        let library = app.repo.library();
        let entry = library.entry(id).expect("saved");
        assert_eq!(entry.added, app.today);
        assert_eq!(entry.source.as_deref(), Some("igdb:305611"));
        // The default platform from Settings, since the game came out on it.
        assert_eq!(entry.platform.as_deref(), Some("PC"));
        assert!(
            library
                .plan("halloween-2026")
                .unwrap()
                .item_for(id)
                .is_some()
        );
        assert_eq!(app.library.selected.as_deref(), Some(id));
    }

    #[test]
    fn a_new_tag_is_filed_under_its_category_only_on_save() {
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::Title("Night of the Comet".into()));
        send(&mut app, Message::OpenPicker);
        send(
            &mut app,
            Message::Picker(PickerMessage::Query("B Movie".into())),
        );
        send(&mut app, Message::CreateTag);
        assert_eq!(
            form(&app).new_tag.as_ref().unwrap().categories,
            [TagCategory::Genres]
        );
        // Other instead of Genres: the one picked, the other unpicked.
        send(&mut app, Message::NewTagCategory(TagCategory::Other));
        send(&mut app, Message::NewTagCategory(TagCategory::Genres));
        send(&mut app, Message::ConfirmNewTag);
        assert!(
            app.repo.library().category_of("b-movie").is_none(),
            "not before Save"
        );
        send(&mut app, Message::ClosePicker);
        send(&mut app, Message::Save);
        assert_eq!(
            app.repo.library().category_of("b-movie"),
            Some(TagCategory::Other)
        );
    }

    #[test]
    fn editing_keeps_the_id_and_a_type_change_clears_the_source() {
        let mut app = app();
        let id = "movies/the-mummy-1999";
        send(&mut app, Message::Edit(id.into()));
        send(&mut app, Message::Title("The Mummy (1999)".into()));
        send(&mut app, Message::Save);
        assert_eq!(
            app.repo.library().entry(id).unwrap().title,
            "The Mummy (1999)"
        );

        let library = app.repo.library().clone();
        let mut edited = library.entry(id).unwrap().clone();
        edited.source = Some("tmdb:movie:564".into());
        app.apply(Operation::UpdateEntry(edited));
        send(&mut app, Message::Edit(id.into()));
        send(&mut app, Message::Type(MediaType::Shows));
        send(&mut app, Message::Save);
        let entry = app.repo.library().entry(id).unwrap();
        assert_eq!(
            (entry.media, entry.source.as_deref()),
            (MediaType::Shows, None)
        );
    }

    #[test]
    fn a_bad_release_date_or_no_title_blocks_save() {
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::Released("2026-13".into()));
        assert!(!form(&app).can_save());
        send(&mut app, Message::Title("Something".into()));
        assert!(!form(&app).can_save());
        send(&mut app, Message::Released("2026-12".into()));
        assert!(form(&app).can_save());
    }

    #[test]
    fn delete_removes_the_entry_everywhere_after_confirming() {
        let mut app = app();
        let id = "movies/the-thing-1982";
        app.library.selected = Some(id.into());
        send(&mut app, Message::Delete(id.into()));
        assert!(
            app.repo.library().entry(id).is_some(),
            "not before confirming"
        );
        send(&mut app, Message::ConfirmDelete);
        let library = app.repo.library();
        assert!(library.entry(id).is_none());
        assert!(library.plans.iter().all(|p| p.item_for(id).is_none()));
        assert_eq!(app.library.selected, None);
    }

    #[test]
    fn add_to_plan_toggles_at_once_and_marks_a_repeat() {
        let mut app = app();
        let id = "movies/the-thing-1982";
        send(&mut app, Message::AddToPlan(id.into()));
        send(&mut app, Message::TogglePlan("christmas-2026".into()));
        let item = app
            .repo
            .library()
            .plan("christmas-2026")
            .unwrap()
            .item_for(id)
            .cloned();
        assert!(
            item.is_some_and(|i| i.repeat),
            "The Thing is done, so it is a rewatch"
        );
        send(&mut app, Message::TogglePlan("christmas-2026".into()));
        assert!(
            app.repo
                .library()
                .plan("christmas-2026")
                .unwrap()
                .item_for(id)
                .is_none()
        );
    }

    #[test]
    fn esc_closes_the_innermost_layer_first() {
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::OpenPicker);
        send(
            &mut app,
            Message::Picker(PickerMessage::Query("eerie".into())),
        );
        send(&mut app, Message::CreateTag);
        assert!(dismiss_top(&mut app));
        assert!(form(&app).new_tag.is_none() && form(&app).picker.is_some());
        assert!(dismiss_top(&mut app));
        assert!(form(&app).picker.is_none());
        assert!(dismiss_top(&mut app));
        assert!(app.dialog.is_none());
        assert!(!dismiss_top(&mut app));
    }

    #[test]
    fn saving_an_album_with_its_songs_saved_asks_and_can_absorb_them() {
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Music));
        send(&mut app, Message::Title("Bad Music for Bad People".into()));
        send(&mut app, Message::Creator("The Cramps".into()));
        send(&mut app, Message::Save);
        let replace = form(&app).replace.clone().unwrap();
        assert!(
            matches!(&replace.overlap, Overlap::Songs { songs, .. } if songs == &["Human Fly"])
        );
        assert_eq!(
            replace.pick,
            ReplaceChoice::Replace,
            "replacing is the default"
        );
        send(&mut app, Message::ReplaceGo);
        let library = app.repo.library();
        assert!(
            library.entry("music/human-fly-the-cramps").is_none(),
            "the song goes"
        );
        let album = library
            .entry("music/bad-music-for-bad-people-the-cramps")
            .unwrap();
        assert_eq!(album.tracks.as_ref().unwrap()[0].title, "Human Fly");
    }

    /// A song form for Dirt's "Angry Chair", which Dirt has no rating
    /// for, found by a lookup with the id it gives.
    fn angry_chair(app: &mut App, rating: Option<u8>) {
        send(app, Message::Add);
        send(app, Message::Type(MediaType::Music));
        send(app, Message::Kind(EntryKind::Song));
        send(app, Message::Title("Angry Chair".into()));
        send(app, Message::Creator("Alice in Chains".into()));
        send(app, Message::Album("Dirt".into()));
        send(app, Message::Rate(rating));
        if let Some(Dialog::Form(form)) = &mut app.dialog {
            form.source = Some("deezer:track:42".into());
        }
        send(app, Message::Save);
    }

    const DIRT: &str = "music/dirt-alice-in-chains";
    const ANGRY_CHAIR: &str = "music/angry-chair-alice-in-chains";

    #[test]
    fn a_rated_song_whose_album_is_saved_is_rated_on_the_album_by_default() {
        let mut app = app();
        angry_chair(&mut app, Some(8));
        let replace = form(&app).replace.clone().unwrap();
        assert!(
            matches!(&replace.overlap, Overlap::Album { album, adding: true, .. } if album == "Dirt")
        );
        assert_eq!(replace.pick, ReplaceChoice::RateOnAlbum);
        assert_eq!(
            replace.overlap.choices(),
            [
                ReplaceChoice::RateOnAlbum,
                ReplaceChoice::KeepBoth,
                ReplaceChoice::Replace
            ]
        );
        send(&mut app, Message::ReplaceGo);
        assert!(app.dialog.is_none());
        let library = app.repo.library();
        assert!(library.entry(ANGRY_CHAIR).is_none(), "no new entry");
        let tracks = library.entry(DIRT).unwrap().tracks.clone().unwrap();
        let track = tracks.iter().find(|t| t.title == "Angry Chair").unwrap();
        assert_eq!(
            (track.rating, track.id.as_deref()),
            (Some(8), Some("deezer:track:42"))
        );
        assert_eq!(
            app.library.selected.as_deref(),
            Some(DIRT),
            "the album is shown"
        );
    }

    #[test]
    fn rating_a_song_already_rated_on_its_album_changes_that_rating() {
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Music));
        send(&mut app, Message::Kind(EntryKind::Song));
        send(&mut app, Message::Title("Rooster".into()));
        send(&mut app, Message::Creator("Alice in Chains".into()));
        send(&mut app, Message::Album("Dirt".into()));
        send(&mut app, Message::Rate(Some(7)));
        send(&mut app, Message::Save);
        send(&mut app, Message::ReplaceGo);
        let tracks = app
            .repo
            .library()
            .entry(DIRT)
            .unwrap()
            .tracks
            .clone()
            .unwrap();
        let rooster: Vec<_> = tracks.iter().filter(|t| t.title == "Rooster").collect();
        assert_eq!(rooster.len(), 1);
        assert_eq!(
            (rooster[0].rating, rooster[0].id.as_deref()),
            (Some(7), Some("mb:7c9a7")),
            "the stored id stays"
        );
    }

    #[test]
    fn an_unrated_song_cannot_be_rated_on_its_album() {
        let mut app = app();
        angry_chair(&mut app, None);
        let pick = |app: &App| form(app).replace.as_ref().unwrap().pick;
        assert_eq!(pick(&app), ReplaceChoice::KeepBoth);
        send(&mut app, Message::ReplacePick(ReplaceChoice::RateOnAlbum));
        assert_eq!(pick(&app), ReplaceChoice::KeepBoth, "the pick is refused");
        // Enter takes the pick.
        let _ = confirm(&mut app);
        let library = app.repo.library();
        assert!(library.entry(DIRT).is_some());
        assert!(library.entry(ANGRY_CHAIR).is_some());
    }

    #[test]
    fn a_song_can_replace_its_album() {
        let mut app = app();
        angry_chair(&mut app, Some(8));
        send(&mut app, Message::ReplacePick(ReplaceChoice::Replace));
        send(&mut app, Message::ReplaceGo);
        let library = app.repo.library();
        assert!(library.entry(DIRT).is_none());
        assert!(library.entry(ANGRY_CHAIR).is_some());
    }

    #[test]
    fn cancel_goes_back_to_the_form_and_asks_again() {
        let mut app = app();
        angry_chair(&mut app, Some(8));
        send(&mut app, Message::ReplacePick(ReplaceChoice::KeepBoth));
        assert!(dismiss_top(&mut app), "Esc closes the question alone");
        assert!(form(&app).replace.is_none());
        assert!(app.repo.library().entry(ANGRY_CHAIR).is_none());
        send(&mut app, Message::Save);
        assert_eq!(
            form(&app).replace.as_ref().unwrap().pick,
            ReplaceChoice::RateOnAlbum,
            "a new question starts on the default"
        );
    }

    #[test]
    fn editing_a_song_whose_album_is_saved_offers_no_rating_on_the_album() {
        let overlap = Overlap::Album {
            album: "Dirt".into(),
            album_id: DIRT.into(),
            song: "Angry Chair".into(),
            adding: false,
            rating: Some(8),
        };
        assert_eq!(
            overlap.choices(),
            [ReplaceChoice::KeepBoth, ReplaceChoice::Replace]
        );
        assert_eq!(Replace::new(overlap).pick, ReplaceChoice::KeepBoth);
    }

    #[test]
    fn opening_a_dialog_closes_the_popovers_under_it() {
        let mut app = app();
        app.library.selected = Some("music/dirt-alice-in-chains".into());
        send(&mut app, Message::ToggleTrackRating(0));
        send(&mut app, Message::ToggleDetailsRating);
        send(&mut app, Message::Add);
        assert_eq!(app.library.track_rating_open, None);
        assert!(!app.library.details_rating_open);
    }

    #[test]
    fn a_title_listed_twice_opens_one_picker_that_rates() {
        // Deezer lists some albums with a title twice, a single and its
        // bonus version: only the row clicked opens its picker, and a
        // pick in it is not taken as a click away by the other row's.
        let mut app = app();
        let id = "music/dirt-alice-in-chains";
        let track = |n: usize, title: &str| crate::lookup::TrackInfo {
            id: format!("test:{n}"),
            title: title.into(),
            ..Default::default()
        };
        // Far enough apart that the two pickers would not overlap.
        let titles = ["Them Bones", "Rooster", "Dam That River", "Rain When I Die"];
        let tracks = titles
            .iter()
            .chain(&["Sickman", "Junkhead", "Rooster"])
            .enumerate()
            .map(|(n, title)| track(n, title))
            .collect();
        app.artwork.set_tracks(id, tracks);
        let _ = app.update(AppMessage::Library(
            crate::screens::library::Message::Select(id.into()),
        ));
        send(&mut app, Message::ToggleTrackRating(1));
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let _ = ui.click("Clear rating");
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(
            messages
                .iter()
                .any(|m| matches!(m, AppMessage::Entry(Message::RateTrack { .. }))),
            "{messages:?}"
        );
        assert!(
            !messages
                .iter()
                .any(|m| matches!(m, AppMessage::Entry(Message::ToggleTrackRating(_)))),
            "{messages:?}"
        );
    }

    fn select(app: &mut App, id: &str) {
        let _ = app.update(AppMessage::Library(
            crate::screens::library::Message::Select(id.into()),
        ));
    }

    fn shows(app: &App, label: &str) -> bool {
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        ui.find(label).is_ok()
    }

    #[test]
    fn an_album_without_a_match_gets_its_tracks_by_hand() {
        use tracks::Message as T;
        // The fake has no list for Kind of Blue, and it has no source.
        let mut app = app();
        let id = "music/kind-of-blue-miles-davis";
        select(&mut app, id);
        assert!(shows(&app, "+ Add tracks manually"));
        assert!(!shows(&app, "Loading the track list…"));

        send(&mut app, Message::EditTracks(id.into()));
        assert!(shows(
            &app,
            "No tracks yet. Add them one by one, or paste a whole list below."
        ));
        let add = Message::Tracks(T::Add(tracks::disc_key(&app, 0)));
        send(&mut app, add.clone());
        let first = tracks::row_key(&app, 0);
        send(&mut app, Message::Tracks(T::Title(first, "So What".into())));
        send(&mut app, Message::Tracks(T::Length(first, "9m:22s".into())));
        send(&mut app, add);
        let paste = "2. Freddie Freeloader 9:46\n3. Blue in Green (5:37)";
        send(
            &mut app,
            Message::Tracks(T::Paste(text_editor::Action::Edit(
                text_editor::Edit::Paste(std::sync::Arc::new(paste.to_owned())),
            ))),
        );
        assert!(shows(&app, "Add 2 tracks"));
        send(&mut app, Message::Tracks(T::AddPasted));
        assert!(shows(&app, "Add from paste"));
        send(&mut app, Message::Tracks(T::Save));
        assert!(app.dialog.is_none());
        let stored = |app: &App| {
            let tracks = app.repo.library().entry(id).unwrap().tracks.clone();
            tracks
                .unwrap_or_default()
                .into_iter()
                .map(|t| (t.n.unwrap(), t.title, t.length, t.rating))
                .collect::<Vec<_>>()
        };
        let len = |l: &str| Some(l.to_owned());
        assert_eq!(
            stored(&app),
            [
                (1, "So What".to_owned(), len("9:22"), None),
                (2, "Freddie Freeloader".to_owned(), len("9:46"), None),
                (3, "Blue in Green".to_owned(), len("5:37"), None),
            ]
        );
        assert!(shows(&app, "Edit tracks"));
        assert!(shows(&app, "Blue in Green"));

        // A rating follows its track through a rename and a move.
        send(
            &mut app,
            Message::RateTrack {
                album: id.into(),
                title: "Blue in Green".into(),
                track_id: None,
                place: TrackPlace::default(),
                rating: Some(9),
            },
        );
        send(&mut app, Message::EditTracks(id.into()));
        let [first, _, last] = [0, 1, 2].map(|at| tracks::row_key(&app, at));
        send(
            &mut app,
            Message::Tracks(T::Title(last, "Blue in Green (take 5)".into())),
        );
        send(&mut app, Message::Tracks(T::Grab(last)));
        send(&mut app, Message::Tracks(T::DragTo(3.0)));
        send(&mut app, Message::Tracks(T::Drop));
        send(&mut app, Message::Tracks(T::Remove(first)));
        send(&mut app, Message::Tracks(T::Save));
        assert_eq!(
            stored(&app),
            [
                (1, "Blue in Green (take 5)".to_owned(), len("5:37"), Some(9)),
                (2, "Freddie Freeloader".to_owned(), len("9:46"), None),
            ]
        );

        // Saving with no titled rows stores none.
        send(&mut app, Message::EditTracks(id.into()));
        let [first, second] = [0, 1].map(|at| tracks::row_key(&app, at));
        send(&mut app, Message::Tracks(T::Remove(first)));
        send(&mut app, Message::Tracks(T::Title(second, "  ".into())));
        send(&mut app, Message::Tracks(T::Save));
        assert_eq!(app.repo.library().entry(id).unwrap().tracks, None);
        assert!(shows(&app, "+ Add tracks manually"));
    }

    /// The app with `album` in the library and its details open.
    fn with_music(album: Entry) -> App {
        let mut app = app();
        app.show_album(album, false);
        app
    }

    fn click(app: &mut App, label: &str) {
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        ui.click(label).unwrap_or_else(|_| panic!("no {label}"));
        for message in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(message);
        }
    }

    #[test]
    fn an_album_of_many_discs_opens_on_the_first_with_its_works() {
        let mut app = with_music(crate::lookup::fake::karajan());
        assert!(shows(&app, "13 discs · 117 tracks · 2 rated"));
        assert!(shows(&app, "2011 · 13 discs"));
        assert!(shows(&app, "Disc 1"));
        assert!(shows(&app, "· 8 tracks · 57:39"));
        assert!(shows(&app, "Symphony No. 1 In C Major, Op. 21"));
        assert!(shows(&app, "26:24"));
        // A closed disc names its works, an open one counts its tracks.
        assert!(shows(&app, "· Symphonies No. 3, No. 8 · 75:00"));
        assert!(!shows(&app, "· 8 tracks · 75:00"));
        click(&mut app, "Disc 1");
        assert!(!shows(&app, "Symphony No. 1 In C Major, Op. 21"));
        click(&mut app, "Disc 2");
        assert!(shows(&app, "· 8 tracks · 75:00"));
        assert!(shows(&app, "Edit tracks"));
        // It is so for the session, and nothing of it is written.
        let id = crate::lookup::fake::karajan().id;
        select(&mut app, "music/kind-of-blue-miles-davis");
        select(&mut app, &id);
        assert!(!shows(&app, "Symphony No. 1 In C Major, Op. 21"));
        let stored = app.repo.library().entry(&id).unwrap().tracks.clone();
        assert_eq!(stored, crate::lookup::fake::karajan().tracks);
    }

    #[test]
    fn two_discs_start_open_and_a_name_follows_the_number() {
        let mut album = crate::lookup::fake::karajan();
        let tracks = album.tracks.as_mut().unwrap();
        tracks.retain(|track| track.disc < Some(3));
        for track in tracks.iter_mut().filter(|track| track.disc == Some(2)) {
            track.work = None;
        }
        album.disc_names = Some([(2, "Bonus tracks".to_owned())].into());
        let mut app = with_music(album);
        assert!(shows(&app, "2 discs · 16 tracks · 2 rated"));
        assert!(shows(&app, "Disc 2 · Bonus tracks"));
        assert!(shows(&app, "· 8 tracks · 75:00"));
        // Without works a closed disc still counts its tracks.
        click(&mut app, "Disc 1");
        assert!(shows(&app, "· Symphonies No. 1, No. 2 · 57:39"));
        click(&mut app, "Disc 2 · Bonus tracks");
        assert!(shows(&app, "· 8 tracks · 75:00"));
    }

    #[test]
    fn a_rating_on_a_fetched_list_of_two_discs_keeps_its_disc() {
        let mut album = crate::lookup::fake::fame_monster();
        album.source = Some(crate::lookup::fake::fame_monster_match().source);
        // A rating from before discs were known.
        album.tracks = Some(vec![crate::model::Track {
            title: "Telephone".into(),
            rating: Some(8),
            ..crate::model::Track::default()
        }]);
        let id = album.id.clone();
        let mut app = with_music(album);
        let tracks = crate::lookup::fake::fame_monster_match().tracks;
        app.artwork.set_tracks(&id, tracks);
        assert!(shows(&app, "2 discs · 22 tracks · 1 rated"));
        assert!(shows(&app, "Disc 2"));
        let entry = app.repo.library().entry(&id).unwrap();
        let fetched = app.artwork.known_tracks(entry);
        let place = music::place_on(entry, &fetched, "Poker Face", None);
        send(
            &mut app,
            Message::RateTrack {
                album: id.clone(),
                title: "Poker Face".into(),
                track_id: Some(fetched[11].id.clone()),
                place,
                rating: Some(9),
            },
        );
        let stored = app.repo.library().entry(&id).unwrap().tracks.clone();
        let stored: Vec<_> = stored.unwrap().into_iter().collect();
        let of = |title: &str| stored.iter().find(|t| t.title == title).unwrap();
        assert_eq!(
            (of("Poker Face").disc, of("Poker Face").rating),
            (Some(2), Some(9))
        );
        assert_eq!(
            (of("Telephone").disc, of("Telephone").rating),
            (Some(1), Some(8))
        );
        assert!(stored.iter().all(|track| track.n.is_none()));
    }

    #[test]
    fn discs_are_added_named_moved_and_removed_in_the_dialog() {
        use tracks::Message as T;
        let id = "music/irish-pub-songs-various-artists";
        let mut album = crate::lookup::fake::irish_pub_songs();
        album.id = id.into();
        let own = album.tracks.clone().unwrap();
        let mut app = with_music(album);
        send(&mut app, Message::EditTracks(id.into()));
        assert!(!shows(&app, "Disc 1"), "one disc has no heading");
        assert!(shows(&app, "+ Add work heading"));
        click(&mut app, "+ Add disc");
        assert!(shows(&app, "Disc 1"));
        let first = tracks::disc_key(&app, 0);
        send(&mut app, Message::Tracks(T::ToggleDisc(first)));
        assert!(shows(&app, "Disc 2"));
        assert!(shows(&app, "0 tracks"));

        // A name, typed in the heading row.
        let second = tracks::disc_key(&app, 1);
        send(&mut app, Message::Tracks(T::Menu(Some(second))));
        assert!(shows(&app, "Move up"));
        click(&mut app, "Rename…");
        send(
            &mut app,
            Message::Tracks(T::DiscName(second, "Bonus tracks".into())),
        );
        // Esc closes the field, not the dialog.
        assert!(dismiss_top(&mut app));
        assert!(app.dialog.is_some());
        assert!(shows(&app, "Disc 2 · Bonus tracks"));
        send(&mut app, Message::Tracks(T::Add(second)));
        let row = tracks::row_key(&app, own.len());
        send(&mut app, Message::Tracks(T::Title(row, "Encore".into())));

        // At the ends there is nowhere to go.
        send(&mut app, Message::Tracks(T::Menu(Some(second))));
        click(&mut app, "Move down");
        assert_eq!(tracks::disc_key(&app, 1), second);
        click(&mut app, "Move up");
        assert_eq!(tracks::disc_key(&app, 0), second);
        assert!(shows(&app, "Disc 1 · Bonus tracks"));

        // Removed, with its tracks, and back.
        send(&mut app, Message::Tracks(T::Menu(Some(first))));
        click(&mut app, "Remove disc");
        assert!(shows(&app, "Removed Disc 2"));
        assert!(!shows(&app, "Disc 1 · Bonus tracks"), "one is left");
        click(&mut app, "Undo");
        assert!(shows(&app, "Disc 1 · Bonus tracks"));
        assert!(!tracks::can_undo(&app));
        send(&mut app, Message::Tracks(T::Save));
        let entry = app.repo.library().entry(id).unwrap();
        let names = entry.disc_names.clone().unwrap();
        assert_eq!(names.get(&1).map(String::as_str), Some("Bonus tracks"));
        let saved = entry.tracks.as_deref().unwrap();
        assert_eq!(saved.len(), own.len() + 1);
        assert_eq!((saved[0].disc, saved[0].n), (Some(1), Some(1)));
        assert_eq!((saved[1].disc, saved[1].n), (Some(2), Some(1)));
        assert_eq!(saved[1].rating, own[0].rating);

        // The toast goes by itself, and takes the disc with it.
        send(&mut app, Message::EditTracks(id.into()));
        let gone = tracks::disc_key(&app, 0);
        send(&mut app, Message::Tracks(T::RemoveDisc(gone)));
        assert!(tracks::can_undo(&app));
        let later = app.now + crate::screens::undo::TOAST_TIME;
        tracks::settle(&mut app, later);
        assert!(!tracks::can_undo(&app));
        send(&mut app, Message::Tracks(T::Save));
        let entry = app.repo.library().entry(id).unwrap();
        assert_eq!(entry.tracks.as_deref(), Some(own.as_slice()));
        assert_eq!(entry.disc_names, None);
    }

    #[test]
    fn a_track_list_that_could_not_be_loaded_says_so_with_retry() {
        let mut app = app();
        let id = "music/dirt-alice-in-chains";
        app.artwork.forced_tracks = Some(crate::artwork::ForcedTracks::Failed);
        select(&mut app, id);
        assert!(shows(&app, "Couldn’t load the track list."));
        assert!(!shows(&app, "Sickman"));
        // The rated tracks are stored, so they show without the list.
        assert!(shows(&app, "Rooster"));
        // Through the app, which asks the lookups again after it.
        let _ = app.update(AppMessage::Entry(Message::RetryTracks(id.into())));
        assert!(shows(&app, "Sickman"));
        assert!(!shows(&app, "Retry"));
    }

    /// Edit Million Dollar Baby with the form's tag picker open.
    fn edit_baby(app: &mut App) {
        send(app, Message::Edit("movies/million-dollar-baby-2004".into()));
        send(app, Message::OpenPicker);
    }

    #[test]
    fn a_tag_in_two_categories_is_ticked_per_group_and_the_last_untick_takes_it_off() {
        let mut app = app();
        edit_baby(&mut app);
        let library = app.repo.library().clone();
        let f = form(&app);
        assert!(f.has_tag_as("clint-eastwood", Some(TagCategory::Directors), &library));
        assert!(f.has_tag_as("clint-eastwood", Some(TagCategory::Actors), &library));
        assert_eq!(
            f.roles_on("clint-eastwood", &library),
            [TagCategory::Directors, TagCategory::Actors]
        );
        assert!(f.roles_on("drama", &library).is_empty());

        send(
            &mut app,
            Message::Picker(PickerMessage::Toggle(
                "clint-eastwood".into(),
                Some(TagCategory::Directors),
            )),
        );
        let f = form(&app);
        assert!(!f.has_tag_as("clint-eastwood", Some(TagCategory::Directors), &library));
        assert_eq!(
            f.roles_on("clint-eastwood", &library),
            [TagCategory::Actors]
        );
        send(
            &mut app,
            Message::RemoveTag("clint-eastwood".into(), Some(TagCategory::Actors)),
        );
        assert!(!form(&app).tags.iter().any(|t| t == "clint-eastwood"));

        // Ticked again under one group, saved with that pick alone.
        send(
            &mut app,
            Message::Picker(PickerMessage::Toggle(
                "clint-eastwood".into(),
                Some(TagCategory::Actors),
            )),
        );
        send(&mut app, Message::ClosePicker);
        send(&mut app, Message::Save);
        let baby = app
            .repo
            .library()
            .entry("movies/million-dollar-baby-2004")
            .unwrap();
        assert_eq!(
            baby.tag_categories.as_ref().unwrap().get("clint-eastwood"),
            Some(&[TagCategory::Actors][..])
        );
    }

    #[test]
    fn a_new_tag_can_take_any_categories_and_season_starts_over() {
        let mut app = app();
        edit_baby(&mut app);
        send(
            &mut app,
            Message::Picker(PickerMessage::Query("gothic".into())),
        );
        send(&mut app, Message::CreateTag);
        send(&mut app, Message::NewTagCategory(TagCategory::MusicGenres));
        assert_eq!(
            form(&app).new_tag.as_ref().unwrap().categories,
            [TagCategory::Genres, TagCategory::MusicGenres]
        );
        send(&mut app, Message::NewTagCategory(TagCategory::Actors));
        assert_eq!(
            form(&app).new_tag.as_ref().unwrap().categories,
            [
                TagCategory::Genres,
                TagCategory::MusicGenres,
                TagCategory::Actors
            ],
            "any categories together"
        );
        send(&mut app, Message::NewTagCategory(TagCategory::Season));
        assert_eq!(
            form(&app).new_tag.as_ref().unwrap().categories,
            [TagCategory::Season],
            "Season starts over"
        );
        send(&mut app, Message::NewTagCategory(TagCategory::Actors));
        assert_eq!(
            form(&app).new_tag.as_ref().unwrap().categories,
            [TagCategory::Actors],
            "and so does another after Season"
        );
        send(&mut app, Message::NewTagCategory(TagCategory::Actors));
        assert!(form(&app).new_tag.as_ref().unwrap().categories.is_empty());
        send(&mut app, Message::ConfirmNewTag);
        assert!(form(&app).new_tag.is_some(), "Create needs a category");
        send(&mut app, Message::NewTagCategory(TagCategory::Genres));
        send(&mut app, Message::NewTagCategory(TagCategory::MusicGenres));
        send(&mut app, Message::ConfirmNewTag);
        let library = app.repo.library().clone();
        assert_eq!(
            form(&app).roles_on("gothic", &library),
            [TagCategory::Genres, TagCategory::MusicGenres],
            "ticked in both on this entry"
        );
        send(&mut app, Message::ClosePicker);
        send(&mut app, Message::Save);
        let library = app.repo.library();
        assert_eq!(
            library.categories_of("gothic"),
            [TagCategory::Genres, TagCategory::MusicGenres]
        );
        let baby = library.entry("movies/million-dollar-baby-2004").unwrap();
        assert_eq!(
            baby.tag_categories.as_ref().unwrap().get("gothic"),
            Some(&[TagCategory::Genres, TagCategory::MusicGenres][..])
        );
    }

    #[test]
    fn add_to_directors_files_the_person_there_on_save() {
        let mut app = app();
        edit_baby(&mut app);
        send(
            &mut app,
            Message::Picker(PickerMessage::AddTo(
                "morgan-freeman".into(),
                TagCategory::Directors,
            )),
        );
        let library = app.repo.library().clone();
        let f = form(&app);
        assert_eq!(
            f.categories_of("morgan-freeman", &library),
            [TagCategory::Directors, TagCategory::Actors]
        );
        assert_eq!(
            f.roles_on("morgan-freeman", &library),
            [TagCategory::Directors, TagCategory::Actors],
            "he was on the entry already, as an actor, and is now a director too"
        );
        assert_eq!(
            library.categories_of("morgan-freeman"),
            [TagCategory::Actors],
            "nothing changes before Save"
        );
        send(&mut app, Message::ClosePicker);
        send(&mut app, Message::Save);
        assert_eq!(
            app.repo.library().categories_of("morgan-freeman"),
            [TagCategory::Directors, TagCategory::Actors]
        );
    }

    #[test]
    fn the_categories_dialog_takes_a_role_away_everywhere_and_moves_a_tag() {
        let mut app = app();
        edit_baby(&mut app);
        send(
            &mut app,
            Message::Picker(PickerMessage::Categories("clint-eastwood".into())),
        );
        let dialog = form(&app).categories.as_ref().unwrap();
        assert_eq!(dialog.draft, [TagCategory::Directors, TagCategory::Actors]);
        send(&mut app, Message::CategoryDraft(TagCategory::Actors));
        send(&mut app, Message::CategoryDraft(TagCategory::Directors));
        assert_eq!(
            form(&app).categories.as_ref().unwrap().draft,
            [TagCategory::Directors],
            "at least one stays"
        );
        send(&mut app, Message::SaveCategories);
        let library = app.repo.library().clone();
        assert_eq!(
            form(&app).categories_of("clint-eastwood", &library),
            [TagCategory::Directors]
        );
        assert!(form(&app).roles_on("clint-eastwood", &library).is_empty());

        // Move #classic from Other to Languages: the one picked, the
        // other unpicked.
        send(
            &mut app,
            Message::Picker(PickerMessage::Categories("classic".into())),
        );
        send(&mut app, Message::CategoryDraft(TagCategory::Languages));
        assert_eq!(
            form(&app).categories.as_ref().unwrap().draft,
            [TagCategory::Languages, TagCategory::Other]
        );
        send(&mut app, Message::CategoryDraft(TagCategory::Other));
        send(&mut app, Message::SaveCategories);
        send(&mut app, Message::ClosePicker);
        send(&mut app, Message::Save);
        let library = app.repo.library();
        assert_eq!(
            library.categories_of("clint-eastwood"),
            [TagCategory::Directors]
        );
        assert!(
            !library
                .entry("movies/the-good-the-bad-and-the-ugly-1966")
                .unwrap()
                .tags
                .iter()
                .any(|t| t == "clint-eastwood"),
            "an actor-only entry loses him"
        );
        assert_eq!(library.categories_of("classic"), [TagCategory::Languages]);
    }

    #[test]
    fn the_picker_offers_add_to_directors_for_a_person_found_under_actors() {
        let mut app = app();
        edit_baby(&mut app);
        send(
            &mut app,
            Message::Picker(PickerMessage::Query("freeman".into())),
        );
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        assert!(ui.find("Not a director tag yet").is_ok());
        assert!(ui.find("+ Add to Directors").is_ok());
        assert!(
            ui.find("+ Add to Authors").is_ok(),
            "Authors has no match of its own either"
        );
    }

    /// The chips' right-click menu closes and moves as the lists' does.
    #[test]
    fn a_tag_chips_menu_moves_to_another_chip_and_a_left_click_only_closes_it() {
        use iced::mouse::Button::{Left, Right};
        use iced::mouse::Event::{ButtonPressed, ButtonReleased};
        fn press(app: &mut App, tag: &str, button: iced::mouse::Button) {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            let found = ui.find(tag).unwrap_or_else(|_| panic!("no {tag}"));
            ui.point_at(found.visible_bounds().expect("on screen").center());
            let _ = ui.simulate([
                iced::Event::Mouse(ButtonPressed(button)),
                iced::Event::Mouse(ButtonReleased(button)),
            ]);
            let messages: Vec<AppMessage> = ui.into_messages().collect();
            for message in messages {
                let _ = app.update(message);
            }
        }
        let mut app = app();
        edit_baby(&mut app);
        send(&mut app, Message::OpenPicker);
        // Tags that are not on the entry, so each shows once.
        send(&mut app, Message::Picker(PickerMessage::Query("co".into())));
        let menu = |app: &App| {
            let picker = form(app).picker.as_ref().expect("the picker");
            picker.menu.as_ref().map(|(tag, _)| tag.clone())
        };
        // The lower chip first: a menu opens down from the pointer.
        press(&mut app, "#cozy", Right);
        assert_eq!(menu(&app).as_deref(), Some("cozy"));
        press(&mut app, "#comedy", Right);
        assert_eq!(menu(&app).as_deref(), Some("comedy"));
        press(&mut app, "#comedy", Right);
        assert_eq!(menu(&app).as_deref(), Some("comedy"), "still its own");
        send(
            &mut app,
            Message::Picker(PickerMessage::Menu(Some((
                "cozy".into(),
                TagCategory::Mood,
            )))),
        );
        let tags = form(&app).tags.clone();
        press(&mut app, "#comedy", Left);
        assert_eq!(menu(&app), None);
        assert_eq!(form(&app).tags, tags, "the chip is not ticked");
    }

    const AMELIE: &str = "movies/amelie-2001";

    /// Files #spanish under Languages from a film, then adds Music genres
    /// from an album with "+ Add to another category".
    fn spanish_on_a_film_and_an_album(app: &mut App) {
        send(app, Message::EditTags(AMELIE.into()));
        send(app, Message::Picker(PickerMessage::Query("Spanish".into())));
        send(app, Message::CreateTag);
        send(app, Message::NewTagCategory(TagCategory::Languages));
        send(app, Message::NewTagCategory(TagCategory::Genres));
        send(app, Message::ConfirmNewTag);
        send(app, Message::SaveTags);
        send(app, Message::EditTags(DIRT.into()));
        send(
            app,
            Message::Picker(PickerMessage::AddElsewhere("spanish".into())),
        );
        send(app, Message::CategoryDraft(TagCategory::MusicGenres));
        send(app, Message::SaveCategories);
        send(app, Message::SaveTags);
    }

    /// Owner's decision of 2026-12-20: a tag can be in any categories but
    /// Season, ticked per category on each entry. #spanish is a language
    /// on a film and a music genre on an album.
    #[test]
    fn a_tag_is_a_language_on_a_film_and_a_music_genre_on_an_album() {
        let mut app = app();
        send(&mut app, Message::EditTags(AMELIE.into()));
        send(
            &mut app,
            Message::Picker(PickerMessage::Query("Spanish".into())),
        );
        send(&mut app, Message::CreateTag);
        send(&mut app, Message::NewTagCategory(TagCategory::Languages));
        send(&mut app, Message::NewTagCategory(TagCategory::Genres));
        send(&mut app, Message::ConfirmNewTag);
        send(&mut app, Message::SaveTags);
        let library = app.repo.library();
        assert_eq!(library.categories_of("spanish"), [TagCategory::Languages]);
        assert!(library.entry(AMELIE).unwrap().tag_categories.is_none());

        send(&mut app, Message::EditTags(DIRT.into()));
        send(
            &mut app,
            Message::Picker(PickerMessage::AddElsewhere("spanish".into())),
        );
        send(&mut app, Message::CategoryDraft(TagCategory::MusicGenres));
        send(&mut app, Message::SaveCategories);
        let library = app.repo.library().clone();
        assert_eq!(
            form(&app).roles_on("spanish", &library),
            [TagCategory::MusicGenres],
            "ticked as the category added, not as the language"
        );
        assert_eq!(
            library.categories_of("spanish"),
            [TagCategory::Languages],
            "nothing changes before the tags are saved"
        );
        send(&mut app, Message::SaveTags);

        let library = app.repo.library();
        assert_eq!(
            library.categories_of("spanish"),
            [TagCategory::MusicGenres, TagCategory::Languages]
        );
        let (film, album) = (library.entry(AMELIE).unwrap(), library.entry(DIRT).unwrap());
        assert_eq!(
            film.tag_categories.as_ref().unwrap().get("spanish"),
            Some(&[TagCategory::Languages][..]),
            "the film keeps the meaning it had"
        );
        assert_eq!(
            album.tag_categories.as_ref().unwrap().get("spanish"),
            Some(&[TagCategory::MusicGenres][..])
        );
        assert!(film.has_tag_as("spanish", TagCategory::Languages));
        assert!(!film.has_tag_as("spanish", TagCategory::MusicGenres));
        assert!(!album.has_tag_as("spanish", TagCategory::Languages));
        assert_eq!(
            crate::model::tag_label("spanish", &library.roles_on(film, "spanish")),
            "#spanish · Language"
        );
        assert_eq!(
            crate::model::tag_label("spanish", &library.roles_on(album, "spanish")),
            "#spanish · Music genre"
        );
        assert_eq!(
            library.tag_usage("spanish"),
            "Used on 2 entries: as a music genre on 1, as a language on 1."
        );

        // The file lists the tag under both, each entry with its own pick,
        // and reads back as it was written.
        let encoded = crate::model::codec::encode(library);
        let decoded = crate::model::codec::decode(&encoded).unwrap();
        assert_eq!(&decoded, library);
        assert_eq!(crate::model::codec::encode(&decoded), encoded);
        assert_eq!(encoded.matches("\"spanish\": [").count(), 2);

        // Ticking the album as a language too, and unticking the genre,
        // leaves it a language there.
        send(&mut app, Message::EditTags(DIRT.into()));
        send(
            &mut app,
            Message::Picker(PickerMessage::Toggle(
                "spanish".into(),
                Some(TagCategory::Languages),
            )),
        );
        send(
            &mut app,
            Message::Picker(PickerMessage::Toggle(
                "spanish".into(),
                Some(TagCategory::MusicGenres),
            )),
        );
        send(&mut app, Message::SaveTags);
        let library = app.repo.library();
        assert_eq!(
            library.roles_on(library.entry(DIRT).unwrap(), "spanish"),
            [TagCategory::Languages]
        );
    }

    /// Taking a category away from a tag any category can share: the
    /// entry that had it only there loses the tag, the other keeps its own.
    #[test]
    fn taking_the_language_away_takes_the_tag_off_the_film_only() {
        let mut app = app();
        spanish_on_a_film_and_an_album(&mut app);
        send(&mut app, Message::EditTags(DIRT.into()));
        send(
            &mut app,
            Message::Picker(PickerMessage::Categories("spanish".into())),
        );
        assert_eq!(
            form(&app).categories.as_ref().unwrap().draft,
            [TagCategory::MusicGenres, TagCategory::Languages]
        );
        send(&mut app, Message::CategoryDraft(TagCategory::Languages));
        send(&mut app, Message::SaveCategories);
        send(&mut app, Message::SaveTags);
        let library = app.repo.library();
        assert_eq!(library.categories_of("spanish"), [TagCategory::MusicGenres]);
        assert!(
            !library
                .entry(AMELIE)
                .unwrap()
                .tags
                .iter()
                .any(|t| t == "spanish")
        );
        let album = library.entry(DIRT).unwrap();
        assert!(album.tags.iter().any(|t| t == "spanish"));
        assert!(album.tag_categories.is_none(), "one category: no pick");
    }

    #[test]
    fn season_stands_alone_in_the_categories_dialog() {
        let mut app = app();
        edit_baby(&mut app);
        let draft = |app: &App| form(app).categories.as_ref().unwrap().draft.clone();
        send(
            &mut app,
            Message::Picker(PickerMessage::Categories("classic".into())),
        );
        send(&mut app, Message::CategoryDraft(TagCategory::Mood));
        assert_eq!(draft(&app), [TagCategory::Mood, TagCategory::Other]);
        send(&mut app, Message::CategoryDraft(TagCategory::Season));
        assert_eq!(
            draft(&app),
            [TagCategory::Season],
            "Season unpicks the rest"
        );
        send(&mut app, Message::CategoryDraft(TagCategory::Season));
        assert_eq!(draft(&app), [TagCategory::Season], "at least one stays");
        send(&mut app, Message::CategoryDraft(TagCategory::Genres));
        assert_eq!(draft(&app), [TagCategory::Genres], "another unpicks Season");
        send(&mut app, Message::CancelCategories);

        // A season tag opens on Season alone, and "+ Add to" leaves it so.
        send(
            &mut app,
            Message::Picker(PickerMessage::Categories("halloween".into())),
        );
        assert_eq!(draft(&app), [TagCategory::Season]);
        send(&mut app, Message::CancelCategories);
        send(
            &mut app,
            Message::Picker(PickerMessage::AddTo("halloween".into(), TagCategory::Mood)),
        );
        send(
            &mut app,
            Message::Picker(PickerMessage::AddTo("classic".into(), TagCategory::Season)),
        );
        let library = app.repo.library().clone();
        let f = form(&app);
        assert_eq!(
            f.categories_of("halloween", &library),
            [TagCategory::Season]
        );
        assert_eq!(f.categories_of("classic", &library), [TagCategory::Other]);
        assert!(f.recategorized.is_empty());
    }

    /// The per-category rows are among people and among genres only, as
    /// before; a search that is exactly a tag's name ends on one "+ Add to
    /// another category" row, never for a season tag.
    #[test]
    fn the_picker_offers_one_row_to_add_a_tag_named_exactly_to_another_category() {
        let finds = |app: &App, words: &str| {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            ui.find(words).is_ok()
        };
        let search = |app: &mut App, query: &str| {
            send(app, Message::Picker(PickerMessage::Query(query.into())));
        };
        let no_category_rows = |app: &App| {
            for group in TagCategory::ALL {
                let row = format!("+ Add to {}", group.name());
                assert!(!finds(app, &row), "{row}");
            }
        };
        let mut app = app();
        edit_baby(&mut app);
        search(&mut app, "French");
        assert!(finds(&app, "+ Add to another category"));
        assert!(finds(&app, "In Languages"));
        no_category_rows(&app);
        // After the group that holds the match.
        {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            let own = ui.find("LANGUAGES").expect("its group").bounds().y;
            let row = ui.find("In Languages").expect("the row").bounds().y;
            assert!(own < row, "{own} above {row}");
        }

        // Part of a name is no tag's name: the chip, and no row.
        search(&mut app, "fren");
        assert!(finds(&app, "#french"));
        assert!(!finds(&app, "+ Add to another category"));
        no_category_rows(&app);

        // A season tag is found, and offered nowhere else.
        search(&mut app, "halloween");
        assert!(finds(&app, "#halloween"));
        assert!(!finds(&app, "+ Add to another category"));
        no_category_rows(&app);

        // A name the library does not have: Create, and nothing to add to.
        search(&mut app, "gothic");
        assert!(finds(&app, "Create #gothic"));
        assert!(!finds(&app, "+ Add to another category"));

        // A person keeps the rows among the people groups, and named in
        // full gets the one row too, with the categories he is in.
        search(&mut app, "freeman");
        assert!(finds(&app, "+ Add to Directors") && finds(&app, "+ Add to Authors"));
        assert!(!finds(&app, "+ Add to Genres") && !finds(&app, "+ Add to Other"));
        assert!(!finds(&app, "+ Add to another category"));
        search(&mut app, "clint eastwood");
        assert!(finds(&app, "+ Add to Authors"));
        assert!(finds(&app, "In Directors, Actors"));
        assert!(finds(&app, "+ Add to another category"));

        // The filter's picker has neither.
        send(&mut app, Message::Close);
        app.library.picker = Some(PickerState {
            query: "french".into(),
            ..PickerState::default()
        });
        assert!(finds(&app, "#french"));
        assert!(!finds(&app, "+ Add to another category"));
    }

    /// "+ Add to another category" opens the tag's categories, and what
    /// is added there is ticked on this entry; the right-click menu's
    /// Categories… ticks nothing.
    #[test]
    fn a_category_added_from_the_row_is_ticked_on_the_entry() {
        let mut app = app();
        edit_baby(&mut app);
        send(
            &mut app,
            Message::Picker(PickerMessage::AddElsewhere("french".into())),
        );
        let dialog = form(&app).categories.as_ref().unwrap();
        assert_eq!(dialog.draft, [TagCategory::Languages]);
        assert!(dialog.tick_added);
        send(&mut app, Message::CategoryDraft(TagCategory::Genres));
        send(&mut app, Message::CategoryDraft(TagCategory::Other));
        send(&mut app, Message::SaveCategories);
        let library = app.repo.library().clone();
        let f = form(&app);
        assert_eq!(
            f.categories_of("french", &library),
            [
                TagCategory::Genres,
                TagCategory::Languages,
                TagCategory::Other
            ]
        );
        assert_eq!(
            f.roles_on("french", &library),
            [TagCategory::Genres, TagCategory::Other],
            "on the entry as what was added, not as the language"
        );
        assert_eq!(
            library.categories_of("french"),
            [TagCategory::Languages],
            "nothing changes before Save"
        );

        // Cancelled, nothing is added or ticked.
        send(
            &mut app,
            Message::Picker(PickerMessage::AddElsewhere("cozy".into())),
        );
        send(&mut app, Message::CategoryDraft(TagCategory::Genres));
        send(&mut app, Message::CancelCategories);
        assert!(!form(&app).tags.iter().any(|t| t == "cozy"));

        // Categories… from the menu adds the category and ticks nothing.
        send(
            &mut app,
            Message::Picker(PickerMessage::Categories("cozy".into())),
        );
        send(&mut app, Message::CategoryDraft(TagCategory::Genres));
        send(&mut app, Message::SaveCategories);
        assert!(!form(&app).tags.iter().any(|t| t == "cozy"));

        send(&mut app, Message::ClosePicker);
        send(&mut app, Message::Save);
        let library = app.repo.library();
        assert_eq!(
            library.categories_of("french"),
            [
                TagCategory::Genres,
                TagCategory::Languages,
                TagCategory::Other
            ]
        );
        assert_eq!(
            library.roles_on(library.entry(BABY).unwrap(), "french"),
            [TagCategory::Genres, TagCategory::Other]
        );
        assert_eq!(
            library.roles_on(library.entry(AMELIE).unwrap(), "french"),
            [TagCategory::Languages],
            "the film that had it keeps its meaning"
        );
    }

    /// The cases the phone runs too: which tags a lookup ticks, offers
    /// and creates.
    #[test]
    fn a_lookup_suggests_the_tags_the_phone_does() {
        let cases = crate::fixtures::shared_cases("tag_suggestions.json");
        let mut library = Library::default();
        library.tags = serde_json::from_value(cases["library"].clone()).unwrap();
        let named = |tag: &str, roles: &[TagCategory]| {
            let mut parts = vec![tag];
            parts.extend(roles.iter().map(|role| role.name()));
            parts.join(" · ")
        };
        for case in cases["suggestions"].as_array().unwrap() {
            let lookup = &case["lookup"];
            let text = |key: &str| lookup[key].as_str().map(str::to_owned);
            let list = |json: &serde_json::Value| -> Vec<String> {
                let items = json.as_array().into_iter().flatten();
                items.map(|v| v.as_str().unwrap().to_owned()).collect()
            };
            let media = MediaType::ALL
                .into_iter()
                .find(|m| Some(m.key()) == lookup["type"].as_str())
                .unwrap();
            let mut found = Match::new(media, "Case", "tmdb:movie:1");
            found.tags = list(&lookup["genres"]);
            found.creator = text("creator");
            found.cast = list(&lookup["cast"]);
            found.companies = list(&lookup["companies"]);
            found.language = text("language");
            found.network = text("network");
            let mut form = Form::add(media);
            form.suggest(&found, &library);
            // Each tag with the roles it is ticked in, one by one.
            let ticked: Vec<String> = form
                .tags
                .iter()
                .flat_map(|tag| match library.is_multi_category(tag) {
                    false => vec![named(tag, &[])],
                    true => {
                        let roles = form.roles_on(tag, &library);
                        roles.iter().map(|role| named(tag, &[*role])).collect()
                    }
                })
                .collect();
            let name = &case["name"];
            assert_eq!(ticked, list(&case["ticked"]), "ticked: {name}");
            let (offered, new): (Vec<&Suggestion>, Vec<&Suggestion>) = form
                .suggested
                .iter()
                .partition(|s| library.all_tags().any(|t| t == s.tag));
            let named = |s: &&Suggestion| named(&s.tag, &s.categories);
            let offered: Vec<String> = offered.iter().map(named).collect();
            assert_eq!(offered, list(&case["offered"]), "offered: {name}");
            let new: Vec<String> = new.iter().map(named).collect();
            assert_eq!(new, list(&case["new"]), "new: {name}");
        }
    }

    /// A new director who also stars is one suggestion, and the dialog for
    /// the new tag starts on both groups.
    #[test]
    fn a_new_director_who_also_stars_starts_in_both_groups() {
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Movies));
        let both = Suggestion {
            tag: "orson-welles".into(),
            categories: vec![TagCategory::Directors, TagCategory::Actors],
        };
        let library = app.repo.library().clone();
        let mut found = Match::new(MediaType::Movies, "Citizen Kane", "tmdb:movie:15");
        found.creator = Some("Orson Welles".into());
        found.cast = vec!["Orson Welles".into()];
        let mut filled = Form::add(MediaType::Movies);
        filled.suggest(&found, &library);
        assert_eq!(filled.suggested, std::slice::from_ref(&both));
        send(&mut app, Message::AddSuggested(both.clone()));
        let new = form(&app).new_tag.as_ref().unwrap();
        assert_eq!(new.categories, both.categories);
    }

    /// A tag in one category is ticked as it is, whatever the lookup
    /// named it as. For a tag in several the source decides: a genre ticks
    /// the genre category of the entry's type, the language Languages, and
    /// a tag not in that category is offered with the role.
    #[test]
    fn a_lookup_ticks_a_tag_in_several_categories_as_what_it_named() {
        let mut app = app();
        spanish_on_a_film_and_an_album(&mut app);
        let library = app.repo.library().clone();

        let mut album = Match::new(MediaType::Music, "Siembra", "deezer:album:1");
        album.tags = vec!["Spanish".into(), "Jazz".into(), "French".into()];
        let mut form = Form::add(MediaType::Music);
        form.suggest(&album, &library);
        assert_eq!(
            form.tags,
            ["spanish", "jazz", "french"],
            "#french, a language only, goes on as it is"
        );
        assert_eq!(
            form.roles_on("spanish", &library),
            [TagCategory::MusicGenres]
        );
        assert!(form.suggested.is_empty() && form.recategorized.is_empty());

        // A genre of another type's group is ticked as it is too.
        let mut game = Match::new(MediaType::Games, "Signalis", "igdb:1");
        game.tags = vec!["Horror".into(), "Halloween".into()];
        let mut form = Form::add(MediaType::Games);
        form.suggest(&game, &library);
        assert_eq!(form.tags, ["horror", "halloween"]);
        assert!(form.suggested.is_empty() && form.recategorized.is_empty());

        let mut film = Match::new(MediaType::Movies, "Volver", "tmdb:movie:1");
        film.tags = vec!["Drama".into()];
        film.language = Some("es".into());
        let mut form = Form::add(MediaType::Movies);
        form.suggest(&film, &library);
        assert_eq!(form.tags, ["drama", "spanish"]);
        assert_eq!(form.roles_on("spanish", &library), [TagCategory::Languages]);
        assert!(form.suggested.is_empty());

        // In several categories and not in the one named: offered with
        // the role, as a known director in the cast is.
        film.tags = vec!["Spanish".into()];
        film.language = None;
        let mut form = Form::add(MediaType::Movies);
        form.suggest(&film, &library);
        assert!(form.tags.is_empty());
        assert_eq!(
            form.suggested,
            [Suggestion {
                tag: "spanish".into(),
                categories: vec![TagCategory::Genres],
            }]
        );
    }

    #[test]
    fn the_details_pane_shows_the_roles_merged() {
        let mut app = app();
        let _ = app.update(AppMessage::Library(
            crate::screens::library::Message::ShowType(Some(MediaType::Movies)),
        ));
        let _ = app.update(AppMessage::Library(
            crate::screens::library::Message::Select("movies/million-dollar-baby-2004".into()),
        ));
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        assert!(ui.find("· Director, Actor").is_ok());
    }

    #[test]
    fn a_shows_seasons_are_edited_in_the_form_and_set_its_status() {
        let mut app = app();
        let id = "anime/frieren-beyond-journeys-end-2023";
        send(&mut app, Message::Edit(id.into()));
        assert_eq!(form(&app).seasons.len(), 2);
        assert!(form(&app).uses_seasons());
        send(&mut app, Message::SeasonStatus(2, Some(EntryStatus::Done)));
        send(&mut app, Message::AddSeason);
        send(&mut app, Message::SeasonDate(3, "2027".into()));
        send(&mut app, Message::Save);
        let show = app.repo.library().entry(id).unwrap();
        let seasons = show.season_list();
        assert_eq!(seasons.len(), 3);
        assert_eq!(seasons[1].status, Some(EntryStatus::Done));
        assert_eq!(seasons[1].manual, None, "a date left alone is not manual");
        assert_eq!(seasons[2].manual, Some(true), "a season added here is");
        assert_eq!(show.status, EntryStatus::Done, "set by the seasons out");
        assert_eq!(show.released, None);
    }

    #[test]
    fn a_new_show_starts_with_season_one_whose_status_is_the_shows() {
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Shows));
        send(&mut app, Message::Title("Adolescence".into()));
        send(&mut app, Message::SeasonDate(1, "2025-03-13".into()));
        send(&mut app, Message::Status(EntryStatus::Done));
        assert_eq!(form(&app).seasons[0].status, Some(EntryStatus::Done));
        send(&mut app, Message::Save);
        let show = app.repo.library().entry("shows/adolescence-2025").unwrap();
        assert_eq!(show.season_list()[0].manual, Some(true));
        assert_eq!(show.status, EntryStatus::Done);
        assert_eq!(show.year(), Some(2025), "from Season 1");
    }

    #[test]
    fn pages_series_and_the_anime_kind_are_saved() {
        let mut app = app();
        let book = "books/berserk-vol-43-2025";
        send(&mut app, Message::Edit(book.into()));
        assert_eq!(form(&app).series_name, "Berserk");
        send(&mut app, Message::Pages("256".into()));
        send(&mut app, Message::SeriesNumber("44".into()));
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(book).unwrap();
        assert_eq!(saved.pages, Some(256));
        assert_eq!(saved.series.as_ref().unwrap().number, Some(44));

        let anime = "anime/spirited-away-2001";
        send(&mut app, Message::Edit(anime.into()));
        assert_eq!(form(&app).anime_kind, None, "from before kinds");
        send(&mut app, Message::AnimeKind(EntryKind::Series));
        assert_eq!(form(&app).seasons.len(), 1, "Season 1 appears");
        send(&mut app, Message::AnimeKind(EntryKind::Movie));
        send(&mut app, Message::SeriesName("Ghibli".into()));
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(anime).unwrap();
        assert_eq!(saved.kind, Some(EntryKind::Movie));
        assert!(saved.seasons.is_none());
        assert_eq!(saved.series.as_ref().unwrap().name, "Ghibli");
    }

    #[test]
    fn marking_an_anime_a_movie_removes_its_tmdb_show_and_that_poster() {
        let frieren = "anime/frieren-beyond-journeys-end-2023";
        let (anilist, tmdb) = ("anilist:154587", "tmdb:tv:209867");
        let linked = |app: &mut App, cover_from: &str| {
            let entry = Entry {
                source: Some(anilist.into()),
                tmdb: Some(tmdb.into()),
                cover_from: Some(cover_from.into()),
                kind: Some(EntryKind::Series),
                ..app.repo.library().entry(frieren).unwrap().clone()
            };
            app.apply(Operation::UpdateEntry(entry));
        };
        // The phone's default: the show's poster. An edit keeps both.
        let mut app = app();
        linked(&mut app, tmdb);
        send(&mut app, Message::Edit(frieren.into()));
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(frieren).unwrap();
        assert_eq!(saved.tmdb.as_deref(), Some(tmdb));
        assert_eq!(saved.cover_from.as_deref(), Some(tmdb), "not undone");
        // A movie has no show: the link goes, and the poster with it.
        send(&mut app, Message::Edit(frieren.into()));
        send(&mut app, Message::AnimeKind(EntryKind::Movie));
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(frieren).unwrap();
        assert_eq!(
            (saved.tmdb.as_deref(), saved.cover_from.as_deref()),
            (None, None)
        );

        // A picked AniList cover and another match's are never touched.
        for kept in [anilist, "anilist:999"] {
            let mut app = self::app();
            linked(&mut app, kept);
            send(&mut app, Message::Edit(frieren.into()));
            send(&mut app, Message::AnimeKind(EntryKind::Movie));
            send(&mut app, Message::Save);
            let saved = app.repo.library().entry(frieren).unwrap();
            assert_eq!(saved.tmdb, None);
            assert_eq!(saved.cover_from.as_deref(), Some(kept));
        }
    }

    /// Frieren with its AniList match and its TMDB show, showing
    /// `cover_from`.
    fn frieren_showing(app: &mut App, cover_from: &str) -> &'static str {
        let frieren = "anime/frieren-beyond-journeys-end-2023";
        let entry = Entry {
            source: Some("anilist:154587".into()),
            tmdb: Some("tmdb:tv:209867".into()),
            cover_from: Some(cover_from.into()),
            kind: Some(EntryKind::Series),
            ..app.repo.library().entry(frieren).unwrap().clone()
        };
        app.apply(Operation::UpdateEntry(entry));
        frieren
    }

    #[test]
    fn the_matchs_cover_of_an_anime_with_a_show_is_stored_as_its_own_id() {
        // Left empty, the phone's check would write the show's poster.
        let mut app = app();
        let frieren = frieren_showing(&mut app, "anilist:999");
        send(&mut app, Message::Edit(frieren.into()));
        send(&mut app, Message::PickCover(None));
        assert_eq!(form(&app).cover_from.as_deref(), Some("anilist:154587"));
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(frieren).unwrap();
        assert_eq!(saved.cover_from.as_deref(), Some("anilist:154587"));
        // Marked a movie in the same edit, it has no show: nothing.
        send(&mut app, Message::Edit(frieren.into()));
        send(&mut app, Message::AnimeKind(EntryKind::Movie));
        send(&mut app, Message::PickCover(None));
        assert_eq!(form(&app).cover_from, None);
    }

    #[test]
    fn a_cover_from_that_finds_no_image_goes_at_the_next_save() {
        let tmdb = "tmdb:tv:209867";
        let own = "https://s4.anilist.co/file/anilistcdn/media/anime/cover/large/bx154587.jpg";
        let resolved = |app: &mut App, id: &str, nothing: bool| {
            let entry = app.repo.library().entry(id).unwrap().clone();
            artwork_says(
                app,
                crate::artwork::Message::CoverResolved {
                    id: id.into(),
                    key: crate::artwork::Artwork::key_for(&entry),
                    outcome: Ok(crate::artwork::Found {
                        url: Some(own.into()),
                        source: None,
                        nothing,
                    }),
                },
            );
        };
        // The show has no poster: TMDB answered so.
        let mut app = app();
        let frieren = frieren_showing(&mut app, tmdb);
        resolved(&mut app, frieren, true);
        send(&mut app, Message::Edit(frieren.into()));
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(frieren).unwrap();
        assert_eq!(saved.cover_from, None);
        assert_eq!(saved.tmdb.as_deref(), Some(tmdb), "the link stays");

        // A cover picked in that edit is the owner's word.
        let mut app = self::app();
        let frieren = frieren_showing(&mut app, tmdb);
        resolved(&mut app, frieren, true);
        send(&mut app, Message::Edit(frieren.into()));
        send(&mut app, Message::PickCover(Some("anilist:999".into())));
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(frieren).unwrap();
        assert_eq!(saved.cover_from.as_deref(), Some("anilist:999"));

        // An image was found, or nothing is known yet (no answer is not
        // "no image"): it stays.
        for known in [false, true] {
            let mut app = self::app();
            let frieren = frieren_showing(&mut app, tmdb);
            if known {
                resolved(&mut app, frieren, false);
            }
            send(&mut app, Message::Edit(frieren.into()));
            send(&mut app, Message::Save);
            let saved = app.repo.library().entry(frieren).unwrap();
            assert_eq!(saved.cover_from.as_deref(), Some(tmdb));
        }
    }

    #[test]
    fn enter_saves_an_edit() {
        let mut app = app();
        let id = "anime/spirited-away-2001";
        send(&mut app, Message::Edit(id.into()));
        send(&mut app, Message::SeriesName("Ghibli".into()));
        send(&mut app, Message::ToggleRating);
        let _ = confirm(&mut app);
        assert!(app.dialog.is_some(), "not with the rating menu open");
        send(&mut app, Message::ToggleRating);
        let _ = confirm(&mut app);
        assert!(app.dialog.is_none());
        let saved = app.repo.library().entry(id).unwrap();
        assert_eq!(saved.series.as_ref().unwrap().name, "Ghibli");
    }

    #[test]
    fn enter_in_add_picks_then_saves() {
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Games));
        send(&mut app, Message::Query("castlevania".into()));
        let _ = confirm(&mut app);
        assert_eq!(form(&app).picked, Some(0), "the first Enter picks");
        let _ = confirm(&mut app);
        assert!(app.dialog.is_none(), "the second saves");
    }

    #[test]
    fn the_inspector_and_the_pages_show_seasons_and_series() {
        let mut app = app();
        let _ = app.update(AppMessage::Library(
            crate::screens::library::Message::ShowType(Some(MediaType::Anime)),
        ));
        let _ = app.update(AppMessage::Library(
            crate::screens::library::Message::Select(
                "anime/frieren-beyond-journeys-end-2023".into(),
            ),
        ));
        {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            assert!(ui.find("· from seasons").is_ok());
            assert!(ui.find("SEASONS").is_ok());
            assert!(ui.find("Season 2").is_ok());
        }

        let _ = app.update(AppMessage::Library(
            crate::screens::library::Message::OpenSeries(crate::screens::library::OpenSeries {
                media: MediaType::Movies,
                name: "The Lord of the Rings".into(),
                highlight: None,
            }),
        ));
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        assert!(ui.find("2 of 4 in your library").is_ok());
        assert!(ui.find("4 movies · 2001–2027").is_ok());
        assert!(ui.find("+ Add").is_ok());
    }

    #[test]
    fn look_up_again_replaces_the_lookups_fields_and_keeps_the_owners() {
        let mut app = app();
        let id = "books/dracula-1897";
        send(&mut app, Message::Edit(id.into()));
        send(&mut app, Message::Note("Read every October.".into()));
        send(&mut app, Message::LookAgain);
        let f = form(&app);
        assert!(f.again && f.query == "Dracula");
        assert_eq!(f.matches().len(), 3, "the lookup finds the editions");
        send(&mut app, Message::Pick(1));
        let f = form(&app);
        assert!(f.fetched);
        assert_eq!(f.released, "2003-02-25");
        assert_eq!(f.source.as_deref(), Some("openlibrary:OL24241M"));
        assert_eq!(f.title, "Dracula");
        assert_eq!(f.note, "Read every October.");
        assert!(!f.ebook_note, "never while editing");
        send(&mut app, Message::CancelLookAgain);
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(id).unwrap();
        assert_eq!(saved.source.as_deref(), Some("openlibrary:OL24241M"));
        assert_eq!(saved.released.map(|r| r.year), Some(2003));
        assert_eq!(saved.note, "Read every October.");
    }

    #[test]
    fn a_picked_cover_is_stored_and_goes_with_the_type() {
        let mut app = app();
        let id = "books/dracula-1897";
        send(&mut app, Message::Edit(id.into()));
        // With no match yet the picker still opens: the owner's own
        // covers need none.
        send(&mut app, Message::OpenCover);
        assert!(form(&app).cover_dialog);
        send(&mut app, Message::CloseCover);
        send(&mut app, Message::LookAgain);
        send(&mut app, Message::Pick(0));
        send(&mut app, Message::CancelLookAgain);
        send(&mut app, Message::OpenCover);
        assert!(form(&app).cover_dialog);
        assert_eq!(form(&app).cover_choices().len(), 3, "the match's own first");
        send(
            &mut app,
            Message::PickCover(Some("itunes:498187584".into())),
        );
        send(&mut app, Message::CloseCover);
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(id).unwrap();
        assert_eq!(saved.cover_from.as_deref(), Some("itunes:498187584"));

        send(&mut app, Message::Edit(id.into()));
        send(&mut app, Message::PickCover(None));
        assert!(form(&app).cover_from.is_none(), "the match's cover again");
        send(
            &mut app,
            Message::PickCover(Some("itunes:498187584".into())),
        );
        send(&mut app, Message::Type(MediaType::Movies));
        assert!(form(&app).cover_from.is_none(), "cleared with the type");
    }

    /// Tells the app's artwork an answer, as a task would.
    fn artwork_says(app: &mut App, message: crate::artwork::Message) {
        let library = app.repo.library().clone();
        let _ = app.artwork.update(message, &library);
    }

    #[test]
    fn the_viewer_asks_for_the_sharper_copy_and_falls_back_quietly() {
        use crate::artwork::Message as Art;
        use crate::lookup::store::ImageFailure;
        let mut app = app();
        let id = "games/elden-ring-2022";
        let entry = app.repo.library().entry(id).unwrap().clone();
        let cached = "https://images.igdb.com/igdb/image/upload/t_cover_big/co4jni.jpg";
        let at = |size: &str| cached.replace("t_cover_big", size);
        artwork_says(
            &mut app,
            Art::CoverResolved {
                id: id.into(),
                key: crate::artwork::Artwork::key_for(&entry),
                outcome: Ok(crate::artwork::Found::of(Some(cached.into()), None)),
            },
        );
        // Details alone ask for nothing more until the pointer is over
        // the cover.
        let details = |app: &App| {
            let mut wants = Wants::default();
            crate::screens::details_wants(app, id, &mut wants);
            wants.large
        };
        assert!(details(&app).is_empty());
        send(&mut app, Message::WarmCover(id.into()));
        assert_eq!(details(&app), [at("t_1080p")]);

        send(&mut app, Message::ViewCover(id.into()));
        let wants = crate::screens::wanted(&app);
        assert_eq!(wants.large, [at("t_1080p")]);
        assert_eq!(wants.sizes, [cached], "the frame takes the image's shape");

        // A 1080p that fails gives way to the 2× cover, and once that
        // fails too the cached cover stays without asking again.
        for size in ["t_1080p", "t_cover_big_2x"] {
            artwork_says(
                &mut app,
                Art::ImageFetched {
                    url: at(size),
                    outcome: Err(ImageFailure::Other("status 404".into())),
                },
            );
        }
        let wants = crate::screens::wanted(&app);
        assert!(wants.large.is_empty());
        assert!(wants.covers.contains(&id.to_owned()));
    }

    #[test]
    fn the_cover_viewer_changes_the_cover_without_edit() {
        let mut app = app();
        let id = "books/dracula-1897";
        send(&mut app, Message::ViewCover(id.into()));
        let viewer = |app: &App| match &app.dialog {
            Some(Dialog::Cover(view)) => (view.changing, view.choices.is_some()),
            other => panic!("no viewer: {other:?}"),
        };
        assert_eq!(viewer(&app), (false, false), "the cover alone at first");
        send(&mut app, Message::ChangeCover);
        assert_eq!(viewer(&app), (true, true), "the fake answers at once");

        send(&mut app, Message::SetCover(Some("itunes:498187584".into())));
        let saved = app.repo.library().entry(id).unwrap();
        assert_eq!(saved.cover_from.as_deref(), Some("itunes:498187584"));
        assert!(matches!(app.dialog, Some(Dialog::Cover(_))), "stays open");

        send(&mut app, Message::SetCover(None));
        assert!(app.repo.library().entry(id).unwrap().cover_from.is_none());

        // Esc closes Pick a cover first, then the viewer.
        assert!(dismiss_top(&mut app));
        assert_eq!(viewer(&app), (false, true));
        assert!(dismiss_top(&mut app));
        assert!(app.dialog.is_none());
    }

    #[test]
    fn a_platform_narrows_the_game_lookup_and_is_picked_with_the_match() {
        let mut app = app();
        app.settings.platform = Some("PC".into());
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Games));
        send(&mut app, Message::Query("street fighter".into()));
        assert_eq!(form(&app).matches().len(), 3);
        send(&mut app, Message::TogglePlatformPicker);
        send(&mut app, Message::PlatformQuery("snes".into()));
        send(
            &mut app,
            Message::PickPlatform(Some("Super Nintendo".into())),
        );
        let f = form(&app);
        assert!(!f.platform_open && f.platform_query.is_empty());
        assert_eq!(f.matches().len(), 3);
        send(&mut app, Message::PickPlatform(Some("Mega Drive".into())));
        assert_eq!(form(&app).matches().len(), 2);
        send(&mut app, Message::Pick(0));
        let f = form(&app);
        assert_eq!(
            f.platforms_on.iter().collect::<Vec<_>>(),
            ["Mega Drive"],
            "the searched platform, not the default"
        );
        send(&mut app, Message::PickPlatform(None));
        assert_eq!(form(&app).matches().len(), 3);
    }

    #[test]
    fn the_lookup_suggests_actors_a_language_and_a_known_network() {
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Shows));
        send(&mut app, Message::Query("adolescence".into()));
        send(&mut app, Message::Pick(0));
        let library = app.repo.library().clone();
        let f = form(&app);
        assert!(
            f.has_tag_as("netflix", Some(TagCategory::Streaming), &library),
            "a network the library has goes on at once"
        );
        let graham = f
            .suggested
            .iter()
            .find(|s| s.tag == "stephen-graham")
            .unwrap()
            .clone();
        assert_eq!(
            graham.categories,
            [TagCategory::Directors, TagCategory::Actors],
            "they made the show and star in it"
        );
        send(&mut app, Message::AddSuggested(graham));
        assert_eq!(
            form(&app).new_tag.as_ref().unwrap().categories,
            [TagCategory::Directors, TagCategory::Actors],
            "the new tag starts on both"
        );
        send(&mut app, Message::CancelNewTag);

        send(&mut app, Message::Type(MediaType::Movies));
        send(&mut app, Message::Query("parasite".into()));
        send(&mut app, Message::Pick(0));
        let korean = form(&app)
            .suggested
            .iter()
            .find(|s| s.tag == "korean")
            .unwrap();
        assert_eq!(korean.categories, [TagCategory::Languages]);

        // A person the library has under another people category is
        // offered with the new role and not as new.
        send(&mut app, Message::Query("weapons".into()));
        send(&mut app, Message::Pick(0));
        send(&mut app, Message::OpenPicker);
        send(&mut app, Message::ClosePicker);
        let f = form(&app);
        assert!(f.suggested.iter().any(|s| s.tag == "julia-garner"));
        assert!(!f.ebook_note);
    }

    #[test]
    fn the_ebook_year_note_shows_while_adding_until_the_date_changes() {
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Books));
        send(&mut app, Message::Query("a christmas carol".into()));
        send(&mut app, Message::Pick(0));
        assert!(form(&app).ebook_note);
        send(&mut app, Message::Released("1843".into()));
        assert!(!form(&app).ebook_note);
        assert_eq!(
            lookup::LookupState::from_env("partial-none"),
            Some(lookup::LookupState::PartialNone)
        );
        assert_eq!(lookup::LookupState::from_env("nope"), None);
    }

    const BABY: &str = "movies/million-dollar-baby-2004";

    /// "+ Tag" in the details pane: the picker alone, and Done or a click
    /// outside writes the tags as one change; X drops them.
    #[test]
    fn the_details_picker_saves_the_tags_as_one_change_and_close_drops_them() {
        let mut app = app();
        send(&mut app, Message::EditTags(BABY.into()));
        assert!(matches!(app.dialog, Some(Dialog::Tags(_))));
        assert!(matches!(
            dismiss_message(app.dialog.as_ref().unwrap()),
            Message::SaveTags
        ));
        send(
            &mut app,
            Message::Picker(PickerMessage::Toggle("horror".into(), None)),
        );
        send(
            &mut app,
            Message::Picker(PickerMessage::Toggle(
                "clint-eastwood".into(),
                Some(TagCategory::Directors),
            )),
        );
        send(&mut app, Message::SaveTags);
        assert!(app.dialog.is_none());
        let baby = app.repo.library().entry(BABY).unwrap();
        assert!(baby.tags.iter().any(|t| t == "horror"));
        assert_eq!(
            baby.tag_categories.as_ref().unwrap().get("clint-eastwood"),
            Some(&[TagCategory::Actors][..])
        );
        let change = Operation::SetTags {
            id: BABY.into(),
            tags: baby.tags.clone(),
            tag_categories: baby.tag_categories.clone(),
        };
        assert_eq!(
            change.summary(app.repo.library()),
            "Change the tags on Million Dollar Baby"
        );

        // Closed without Done: nothing changes.
        let before = app.repo.library().clone();
        send(&mut app, Message::EditTags(BABY.into()));
        send(
            &mut app,
            Message::Picker(PickerMessage::Toggle("comedy".into(), None)),
        );
        send(&mut app, Message::Close);
        assert!(app.dialog.is_none());
        assert_eq!(*app.repo.library(), before);

        // Done with nothing changed writes nothing.
        send(&mut app, Message::EditTags(BABY.into()));
        send(&mut app, Message::SaveTags);
        assert_eq!(*app.repo.library(), before);
    }

    /// A new tag from the details' picker still asks for its category,
    /// and is filed right before the tags are saved.
    #[test]
    fn a_new_tag_from_the_details_asks_for_its_category_and_is_filed_on_done() {
        let mut app = app();
        send(&mut app, Message::EditTags(BABY.into()));
        send(
            &mut app,
            Message::Picker(PickerMessage::Query("gothic".into())),
        );
        send(&mut app, Message::CreateTag);
        assert!(form(&app).new_tag.is_some());
        send(&mut app, Message::NewTagCategory(TagCategory::Mood));
        send(&mut app, Message::NewTagCategory(TagCategory::Genres));
        // Enter confirms the new tag, then Esc closes the picker.
        let _ = confirm(&mut app);
        assert!(form(&app).new_tag.is_none());
        assert!(app.repo.library().category_of("gothic").is_none());
        let _ = confirm(&mut app);
        assert!(app.dialog.is_none());
        assert_eq!(
            app.repo.library().category_of("gothic"),
            Some(TagCategory::Mood)
        );
        assert!(
            app.repo
                .library()
                .entry(BABY)
                .unwrap()
                .tags
                .iter()
                .any(|t| t == "gothic")
        );
    }

    /// The search inside a long group creates a tag as the search across
    /// the groups does: the new tag starts in that group, and creating it
    /// empties the search and stays in the group.
    #[test]
    fn a_long_groups_search_creates_a_tag_that_starts_in_the_group() {
        let mut app = app();
        send(&mut app, Message::EditTags(BABY.into()));
        send(
            &mut app,
            Message::Picker(PickerMessage::Drill(TagCategory::Mood)),
        );
        send(
            &mut app,
            Message::Picker(PickerMessage::DrillQuery("Slow Burn".into())),
        );
        send(&mut app, Message::CreateTag);
        assert_eq!(form(&app).new_tag.as_ref().unwrap().name, "slow-burn");
        assert_eq!(
            form(&app).new_tag.as_ref().unwrap().categories,
            [TagCategory::Mood]
        );
        send(&mut app, Message::ConfirmNewTag);
        let picker = form(&app).picker.as_ref().unwrap();
        let drill = picker.drill.as_ref().expect("still in the long group");
        assert_eq!(
            (drill.category, drill.query.as_str()),
            (TagCategory::Mood, "")
        );
        assert!(form(&app).tags.iter().any(|t| t == "slow-burn"));
        assert!(
            form(&app)
                .picker_groups(app.repo.library())
                .iter()
                .any(|(c, tags)| *c == TagCategory::Mood && tags.iter().any(|t| t == "slow-burn")),
            "listed in the group it was created from"
        );
        send(&mut app, Message::SaveTags);
        assert_eq!(
            app.repo.library().category_of("slow-burn"),
            Some(TagCategory::Mood)
        );

        // A group this type has no tags of (Streaming, for a book) is not
        // where its new tag starts.
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Books));
        send(&mut app, Message::OpenPicker);
        send(
            &mut app,
            Message::Picker(PickerMessage::Drill(TagCategory::Streaming)),
        );
        send(
            &mut app,
            Message::Picker(PickerMessage::DrillQuery("kindle".into())),
        );
        send(&mut app, Message::CreateTag);
        assert_eq!(
            form(&app).new_tag.as_ref().unwrap().categories,
            [TagCategory::Genres]
        );
    }

    /// Inside a long group the picker offers what the search across the
    /// groups does: "Create #gothic" for a name the library does not have,
    /// the tag under its own group for one filed elsewhere, and "+ Add to
    /// Music genres" for a genre of another kind of entry.
    #[test]
    fn a_long_groups_search_offers_create_and_the_other_groups() {
        let mut app = app();
        app.library.force_long = true;
        let finds = |app: &App, words: &str| {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            ui.find(words).is_ok()
        };
        let search = |app: &mut App, query: &str| {
            send(
                app,
                Message::Picker(PickerMessage::DrillQuery(query.into())),
            );
        };
        send(&mut app, Message::EditTags(BABY.into()));
        send(
            &mut app,
            Message::Picker(PickerMessage::Drill(TagCategory::Genres)),
        );
        assert!(finds(&app, "Search genres or create a tag"));
        assert!(!finds(&app, "Create #gothic"));

        search(&mut app, "Gothic");
        assert!(finds(&app, "Create #gothic"));
        assert!(finds(&app, "No match."));

        // Part of a name the group has: its rows, and Create all the same.
        search(&mut app, "hor");
        assert!(finds(&app, "Create #hor"));
        assert!(finds(&app, "Horror"));

        // Filed under Mood: no Create, the chip under its own group.
        search(&mut app, "cozy");
        assert!(!finds(&app, "Create #cozy"));
        assert!(finds(&app, "No match in genres. In the other groups:"));
        assert!(finds(&app, "#cozy"));
        send(
            &mut app,
            Message::Picker(PickerMessage::Toggle("cozy".into(), None)),
        );
        assert!(form(&app).tags.iter().any(|t| t == "cozy"));

        // A genre of another kind of entry, from inside Music genres.
        send(&mut app, Message::Close);
        send(&mut app, Message::EditTags(DIRT.into()));
        send(
            &mut app,
            Message::Picker(PickerMessage::Drill(TagCategory::MusicGenres)),
        );
        search(&mut app, "horror");
        assert!(finds(&app, "+ Add to Music genres"));
    }

    /// Esc in the details' picker closes its layers first, then drops the
    /// changes.
    #[test]
    fn esc_in_the_details_picker_closes_the_layers_then_the_picker() {
        let mut app = app();
        send(&mut app, Message::EditTags(BABY.into()));
        send(
            &mut app,
            Message::Picker(PickerMessage::Query("gothic".into())),
        );
        send(&mut app, Message::CreateTag);
        assert!(dismiss_top(&mut app));
        assert!(form(&app).new_tag.is_none());
        assert!(dismiss_top(&mut app));
        assert!(app.dialog.is_none());
    }

    /// A click beside the details' tag sheet saves the picks; one on the
    /// sheet's own title does nothing (the sheet is opaque).
    #[test]
    fn a_click_beside_the_details_picker_saves_and_one_on_it_stays() {
        use iced::mouse::{Button, Event as Mouse};

        let mut app = app();
        send(&mut app, Message::EditTags(BABY.into()));
        let click = |app: &App, at: iced::Point| -> Vec<Message> {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            ui.point_at(at);
            let _ = ui.simulate([
                iced::Event::Mouse(Mouse::ButtonPressed(Button::Left)),
                iced::Event::Mouse(Mouse::ButtonReleased(Button::Left)),
            ]);
            ui.into_messages()
                .filter_map(|message| match message {
                    AppMessage::Entry(message) => Some(message),
                    _ => None,
                })
                .collect()
        };
        let title = {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            ui.find("Tags")
                .expect("the sheet's title")
                .bounds()
                .center()
        };
        assert!(
            click(&app, title).is_empty(),
            "a click on the sheet's title sends nothing"
        );
        let beside = click(&app, iced::Point::new(12.0, 12.0));
        assert!(
            beside.iter().any(|m| matches!(m, Message::SaveTags)),
            "a click beside the sheet saves: {beside:?}"
        );
    }

    /// The groups holding a tag on the entry open with the picker, and a
    /// tick neither folds nor unfolds a group: the one it was ticked in
    /// stays as it was.
    #[test]
    fn the_picker_opens_the_groups_with_a_pick_and_a_tick_keeps_them() {
        let mut app = app();
        send(&mut app, Message::EditTags(BABY.into()));
        let open = |app: &App| form(app).picker.as_ref().unwrap().open.clone();
        assert_eq!(
            open(&app).into_iter().collect::<Vec<_>>(),
            [
                TagCategory::Genres,
                TagCategory::Directors,
                TagCategory::Actors
            ],
            "drama, and Clint Eastwood as director and actor"
        );
        send(
            &mut app,
            Message::Picker(PickerMessage::ToggleGroup(TagCategory::Mood)),
        );
        send(
            &mut app,
            Message::Picker(PickerMessage::Toggle("cozy".into(), None)),
        );
        assert!(form(&app).tags.iter().any(|t| t == "cozy"));
        assert!(open(&app).contains(&TagCategory::Mood), "stays open");
        send(
            &mut app,
            Message::Picker(PickerMessage::Toggle("drama".into(), None)),
        );
        assert!(
            open(&app).contains(&TagCategory::Genres),
            "the last untick keeps it open"
        );
    }

    fn typed(words: &str) -> Message {
        use iced::widget::text_editor::{Action, Edit};
        Message::NoteEdit(Action::Edit(Edit::Paste(Arc::new(words.into()))))
    }

    /// The note is typed in its popover and saves as it is typed: after a
    /// pause, and when the popover closes (its X, a click outside, Esc).
    #[test]
    fn the_note_popover_saves_after_a_pause_and_when_it_closes() {
        let mut app = app();
        let note = |app: &App| app.repo.library().entry(BABY).unwrap().note.clone();
        let saved = note(&app);
        send(&mut app, Message::TogglePop(DetailsPop::Note(BABY.into())));
        assert_eq!(app.library.details_pop, Some(DetailsPop::Note(BABY.into())));
        assert_eq!(app.note_editor.text().trim(), saved);

        send(&mut app, typed("Rewatch in "));
        assert_eq!(note(&app), saved, "not before the pause");
        assert!(app.library.note_draft.is_some());
        // A pause that older typing started does nothing; the latest saves.
        let latest = app.note_generation;
        send(&mut app, Message::NoteDebounce(latest.wrapping_sub(1)));
        assert_eq!(note(&app), saved);
        send(&mut app, Message::NoteDebounce(latest));
        assert!(note(&app).starts_with("Rewatch in"));
        assert!(app.library.note_draft.is_none());
        assert_eq!(
            app.library.details_pop,
            Some(DetailsPop::Note(BABY.into())),
            "the popover stays open"
        );
        let change = Operation::SetNote {
            id: BABY.into(),
            note: String::new(),
        };
        assert_eq!(
            change.summary(app.repo.library()),
            "Clear the note on Million Dollar Baby"
        );

        // Closing saves what was typed since.
        send(&mut app, typed("October. "));
        send(&mut app, Message::ClosePop);
        assert_eq!(app.library.details_pop, None);
        assert!(note(&app).contains("October."));
        assert!(app.library.note_draft.is_none());

        // Esc closes and saves too, through the topmost-first dismiss.
        send(&mut app, Message::TogglePop(DetailsPop::Note(BABY.into())));
        send(&mut app, typed(" Again."));
        assert!(dismiss_top(&mut app));
        assert_eq!(app.library.details_pop, None);
        assert!(note(&app).contains("Again."));

        // The saved note typed again writes nothing.
        let before = app.repo.library().clone();
        send(&mut app, Message::TogglePop(DetailsPop::Note(BABY.into())));
        send(&mut app, Message::ClosePop);
        assert_eq!(*app.repo.library(), before);
    }

    /// The details' popovers: one at a time, a pick in the status menu
    /// closes it, and Esc closes the open one before anything else.
    #[test]
    fn the_details_popovers_open_one_at_a_time_and_a_status_pick_closes_the_menu() {
        let mut app = app();
        send(&mut app, Message::TogglePop(DetailsPop::Status));
        assert_eq!(app.library.details_pop, Some(DetailsPop::Status));
        send(&mut app, Message::TogglePop(DetailsPop::About));
        assert_eq!(app.library.details_pop, Some(DetailsPop::About));
        send(&mut app, Message::TogglePop(DetailsPop::About));
        assert_eq!(app.library.details_pop, None, "the same again closes it");
        send(&mut app, Message::ToggleDetailsRating);
        send(&mut app, Message::TogglePop(DetailsPop::Tags));
        assert!(!app.library.details_rating_open, "the rating picker closes");
        assert!(dismiss_top(&mut app));
        assert_eq!(app.library.details_pop, None);
        assert!(!dismiss_top(&mut app));

        send(&mut app, Message::TogglePop(DetailsPop::Status));
        send(&mut app, Message::SetStatus(BABY.into(), EntryStatus::Want));
        assert_eq!(app.library.details_pop, None);
        assert_eq!(
            app.repo.library().entry(BABY).unwrap().status,
            EntryStatus::Want
        );
    }

    use crate::lookup::Source as _;

    /// A source that answers as the real ones do, from a task: nothing is
    /// instant, so the form goes through the debounce and the messages.
    struct Slow;

    impl lookup::Source for Slow {
        fn id(&self) -> &'static str {
            "slow"
        }
        fn name(&self) -> &'static str {
            "Slow"
        }
        fn types(&self) -> &'static [MediaType] {
            &[MediaType::Movies]
        }
        fn search(&self, query: &str, media: MediaType, _: usize) -> lookup::Reply<lookup::Hits> {
            Ok(lookup::Hits::of(lookup::fake::search(media, query, None)))
        }
        fn match_title(
            &self,
            _: &str,
            _: MediaType,
            _: Option<u16>,
            _: Option<&str>,
        ) -> lookup::Reply<Option<Match>> {
            Ok(None)
        }
        fn details(&self, found: &Match) -> lookup::Reply<Match> {
            Ok(Match {
                creator: Some("Someone Else".into()),
                tags: vec!["Science Fiction".into()],
                ..found.clone()
            })
        }
        fn cover_url(&self, _: &str, _: MediaType) -> lookup::Reply<Option<String>> {
            Ok(None)
        }
    }

    #[test]
    fn a_real_lookup_waits_for_the_debounce_and_takes_the_answers_in_order() {
        let mut app = app();
        app.lookups = Arc::new(Service::with(vec![Arc::new(Slow)], false));
        send(&mut app, Message::Add);
        send(&mut app, Message::Query("du".into()));
        send(&mut app, Message::Query("dune".into()));
        let f = form(&app);
        assert!(f.searching && f.matches().is_empty());
        assert_eq!(f.lookup_state(), lookup::LookupState::Loading);
        let generation = f.search_generation;
        assert_eq!(generation, 2, "one search per keystroke, each debounced");

        // The first debounce ran out after more typing: nothing starts.
        send(&mut app, Message::Debounce(1));
        assert!(form(&app).pending.is_empty());
        // An answer for an earlier search is dropped; the current one shows.
        let stale = lookup::fake::Fake
            .search("castlevania", MediaType::Games, 10)
            .unwrap();
        send(
            &mut app,
            Message::SearchStep {
                generation: 1,
                result: SearchResult {
                    matches: stale.matches,
                    asked: 1,
                    complete: true,
                    ..SearchResult::default()
                },
            },
        );
        assert!(form(&app).matches().is_empty());
        let hits = lookup::fake::search(MediaType::Movies, "dune", None);
        send(
            &mut app,
            Message::SearchStep {
                generation,
                result: SearchResult {
                    matches: hits,
                    asked: 1,
                    complete: true,
                    ..SearchResult::default()
                },
            },
        );
        let f = form(&app);
        assert_eq!(f.matches().len(), 2);
        assert!(!f.searching);
        assert_eq!(f.lookup_state(), lookup::LookupState::Results);

        // A pick fills the form at once and fetches the details; they
        // replace the lookup's fields when they come.
        send(&mut app, Message::Pick(0));
        let f = form(&app);
        assert_eq!(f.title, "Dune");
        assert_eq!(f.creator, "Denis Villeneuve");
        assert_eq!(f.fetching.as_deref(), Some("tmdb:movie:438631"));
        let full = Slow.details(&f.picked_match.clone().unwrap()).unwrap();
        send(
            &mut app,
            Message::Details {
                source: "tmdb:movie:438631".into(),
                result: Ok(Box::new(full)),
            },
        );
        let f = form(&app);
        assert!(f.fetching.is_none());
        assert_eq!(f.creator, "Someone Else");
        assert!(
            f.tags.contains(&"scifi".to_owned()),
            "the genre takes the library's spelling"
        );
        assert_eq!(f.title, "Dune", "the details never change the title");
    }

    /// A pick's details bring the show's seasons and the split they are
    /// in (the split Libri picks on its own, as on the phone), in place
    /// of the Season 1 the search hit's date gave; Save writes it as
    /// `seasons_from`, and seasons all set by hand have none.
    #[test]
    fn a_picks_seasons_come_with_their_split_and_save_writes_it() {
        let mut app = app();
        app.lookups = Arc::new(Service::with(vec![Arc::new(Slow)], false));
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Shows));
        send(&mut app, Message::Query("pluribus".into()));
        let generation = form(&app).search_generation;
        let source = "tmdb:tv:225171";
        let hit = Match {
            released: Released::parse("2025-11-07"),
            ..Match::new(MediaType::Shows, "Pluribus", source)
        };
        send(
            &mut app,
            Message::SearchStep {
                generation,
                result: SearchResult {
                    matches: vec![hit.clone()],
                    asked: 1,
                    complete: true,
                    ..SearchResult::default()
                },
            },
        );
        send(&mut app, Message::Pick(0));
        let f = form(&app);
        assert_eq!(f.seasons.len(), 1, "Season 1 on the hit's date, for now");
        assert_eq!(f.seasons_from, None);
        let season = |n: u32, date: &str| Season {
            season: n,
            released: Released::parse(date),
            status: None,
            fresh: None,
            manual: None,
        };
        let full = Match {
            seasons: vec![season(1, "2025-11-07"), season(2, "2027")],
            seasons_from: Some("tmdb:seasons".into()),
            ..hit
        };
        send(
            &mut app,
            Message::Details {
                source: source.into(),
                result: Ok(Box::new(full)),
            },
        );
        let f = form(&app);
        assert_eq!(f.seasons.len(), 2, "the details' list replaces the seed");
        assert_eq!(f.seasons_from.as_deref(), Some("tmdb:seasons"));
        send(&mut app, Message::Save);
        let library = app.repo.library();
        let saved = library.entries.iter().find(|e| e.title == "Pluribus");
        let saved = saved.expect("saved");
        assert_eq!(saved.season_list().len(), 2);
        assert!(
            saved.season_list().iter().all(|s| s.manual.is_none()),
            "the lookup's seasons are not set by hand"
        );
        assert_eq!(saved.seasons_from.as_deref(), Some("tmdb:seasons"));

        // An entry keeps its split through an edit that leaves the
        // seasons the lookup's.
        let id = saved.id.clone();
        send(&mut app, Message::Edit(id.clone()));
        send(&mut app, Message::SeasonStatus(1, Some(EntryStatus::Done)));
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(&id).unwrap();
        assert_eq!(saved.seasons_from.as_deref(), Some("tmdb:seasons"));
    }

    const FRIEREN: &str = "anime/frieren-beyond-journeys-end-2023";

    /// The fixture's Frieren linked to the fake's show, which splits it
    /// three ways: the chain's two seasons, the three a service lists
    /// and four story arcs.
    fn edit_frieren(app: &mut App) {
        let entry = Entry {
            source: Some("fake:anime:frieren".into()),
            ..app.repo.library().entry(FRIEREN).unwrap().clone()
        };
        app.apply(Operation::UpdateEntry(entry));
        send(app, Message::Edit(FRIEREN.into()));
    }

    #[test]
    fn split_into_resplits_the_forms_seasons_and_save_writes_the_split() {
        let mut app = app();
        edit_frieren(&mut app);
        let f = form(&app);
        assert!(f.offers_split());
        let labels: Vec<String> = f.split_rows().iter().map(|s| s.label()).collect();
        assert_eq!(
            labels,
            [
                "2 seasons",
                "3 seasons · Crunchyroll",
                "4 seasons, one per arc"
            ],
            "fewest seasons first, splits alike as one row"
        );
        assert_eq!(f.current_split(app.today).unwrap().id(), "anilist");

        // The dialog opens on the split the seasons are in; the arrows
        // move the selection and stop at the ends.
        send(&mut app, Message::OpenSplit);
        assert_eq!(form(&app).split_dialog, Some(0));
        send(&mut app, Message::MovePick(-1));
        assert_eq!(form(&app).split_dialog, Some(0));
        send(&mut app, Message::MovePick(1));
        assert_eq!(form(&app).split_dialog, Some(1));
        // Esc changes nothing.
        assert!(dismiss_top(&mut app));
        let f = form(&app);
        assert_eq!((f.split_dialog, f.seasons.len()), (None, 2));
        assert_eq!(f.seasons_from, None);

        // Enter uses the selected split: season 2's status goes to the
        // seasons its episodes are in now.
        send(&mut app, Message::OpenSplit);
        send(&mut app, Message::SelectSplit(1));
        let _ = confirm(&mut app);
        let f = form(&app);
        assert_eq!(f.split_dialog, None);
        let statuses: Vec<_> = f.seasons.iter().map(|s| s.status).collect();
        assert_eq!(
            statuses,
            [
                Some(EntryStatus::Done),
                Some(EntryStatus::InProgress),
                Some(EntryStatus::InProgress)
            ]
        );
        assert_eq!(f.seasons_from.as_deref(), Some("anilist:parts"));
        assert_eq!(
            app.repo
                .library()
                .entry(FRIEREN)
                .unwrap()
                .season_list()
                .len(),
            2,
            "nothing is written before Save"
        );
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(FRIEREN).unwrap();
        assert_eq!(saved.season_list().len(), 3);
        assert_eq!(saved.seasons_from.as_deref(), Some("anilist:parts"));
        assert!(saved.season_list().iter().all(|s| s.manual.is_none()));

        // Set by hand: the seasons stay, every one the owner's, no split.
        send(&mut app, Message::Edit(FRIEREN.into()));
        send(&mut app, Message::OpenSplit);
        assert_eq!(form(&app).split_dialog, Some(1), "the saved split");
        send(&mut app, Message::SelectSplit(3));
        send(&mut app, Message::UseSplit);
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(FRIEREN).unwrap();
        assert_eq!(saved.season_list().len(), 3);
        assert!(saved.season_list().iter().all(|s| s.manual == Some(true)));
        assert_eq!(saved.seasons_from, None);
    }

    /// A group that covers fewer episodes than the show says so in the
    /// dialog (the fake's Severance has a story-arc group that stops
    /// after the first season, 9 of 19 episodes); the others do not.
    #[test]
    fn split_into_marks_a_group_that_covers_fewer_episodes_than_the_show() {
        const SEVERANCE: &str = "shows/severance-2022";
        let mut app = app();
        let entry = Entry {
            source: Some("fake:show:severance".into()),
            ..app.repo.library().entry(SEVERANCE).unwrap().clone()
        };
        app.apply(Operation::UpdateEntry(entry));
        send(&mut app, Message::Edit(SEVERANCE.into()));
        let f = form(&app);
        let splits = f.splits.as_deref().unwrap();
        let lines: Vec<Option<String>> = f
            .split_rows()
            .iter()
            .map(|s| s.covers_line(splits))
            .collect();
        assert_eq!(
            lines,
            [None, Some("Covers 9 of 19 episodes".to_owned()), None],
            "one run, the arcs, the season list"
        );
        assert!(!shows(&app, "Covers 9 of 19 episodes"), "not on the form");
        send(&mut app, Message::OpenSplit);
        assert!(shows(&app, "Covers 9 of 19 episodes"));
    }

    /// A one-season show and its season have one status: from a pick in
    /// the lookup (Discover's "Add to library" opens the same form), by
    /// hand, and when a second season is added or taken away in the form.
    #[test]
    fn a_one_season_show_and_its_season_are_saved_with_one_status() {
        let saved = |app: &App, title: &str| {
            let library = app.repo.library();
            let found = library.entries.iter().find(|e| e.title == title);
            let show = found.expect("saved");
            let seasons: Vec<_> = show.season_list().iter().map(|s| s.status).collect();
            (show.status, seasons)
        };
        let hit = || {
            let mut hit = Match::new(MediaType::Shows, "Revival", "tmdb:tv:1");
            hit.released = Released::parse("2027-01-07");
            Box::new(hit)
        };
        // Added as Want, and as Done picked before the match.
        for status in [EntryStatus::Want, EntryStatus::Done] {
            let mut app = app();
            send(&mut app, Message::AddFromMatch(hit()));
            send(&mut app, Message::Status(status));
            send(&mut app, Message::PickMatch(hit()));
            send(&mut app, Message::Save);
            assert_eq!(saved(&app, "Revival"), (status, vec![Some(status)]));
        }
        // By hand, the status left alone.
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Shows));
        send(&mut app, Message::Title("By Hand".into()));
        send(&mut app, Message::Save);
        let want = Some(EntryStatus::Want);
        assert_eq!(saved(&app, "By Hand"), (EntryStatus::Want, vec![want]));

        // A second season added in the form is not set, the first keeps
        // the show's status; the second gone, it is one status again.
        send(&mut app, Message::AddFromMatch(hit()));
        send(&mut app, Message::AddSeason);
        let of = |app: &App| -> Vec<_> { form(app).seasons.iter().map(|s| s.status).collect() };
        assert_eq!(of(&app), [want, None]);
        send(&mut app, Message::SeasonStatus(2, Some(EntryStatus::Dnf)));
        send(&mut app, Message::SeasonStatus(1, None));
        send(&mut app, Message::RemoveSeasonDraft(2));
        assert_eq!(of(&app), [Some(form(&app).status)]);
    }

    /// A season saved without a status by an older build shows its
    /// show's, and the only season's menu has no "Not set".
    #[test]
    fn the_only_season_is_never_shown_as_not_set() {
        const BEAR: &str = "shows/the-bear-2022";
        let mut app = app();
        let mut library = app.repo.library().clone();
        let show = library.entries.iter_mut().find(|e| e.id == BEAR).unwrap();
        show.seasons.as_mut().unwrap()[0].status = None;
        app.repo.replace(library);
        app.library.selected = Some(BEAR.into());
        assert!(!shows(&app, "Not set"));
        app.library.season_menu = Some(crate::screens::library::SeasonMenu {
            id: BEAR.into(),
            season: 1,
            in_page: false,
        });
        assert!(shows(&app, "DNF"), "the menu is open");
        assert!(!shows(&app, "Not set"));
    }

    #[test]
    fn a_show_every_source_splits_alike_has_no_split_into() {
        let mut app = app();
        send(&mut app, Message::Edit("shows/twin-peaks-1990".into()));
        assert!(!form(&app).offers_split());
        send(&mut app, Message::OpenSplit);
        assert_eq!(form(&app).split_dialog, None);
        assert!(
            !form(&app).has_tmdb_field(),
            "a show has no TMDB show field"
        );
    }

    #[test]
    fn the_tmdb_show_field_edits_the_link_and_an_empty_one_removes_it() {
        let mut app = app();
        edit_frieren(&mut app);
        assert!(form(&app).has_tmdb_field());
        send(&mut app, Message::TmdbShow("209867".into()));
        send(&mut app, Message::Save);
        let saved = app.repo.library().entry(FRIEREN).unwrap();
        assert_eq!(saved.tmdb.as_deref(), Some("tmdb:tv:209867"));

        send(&mut app, Message::Edit(FRIEREN.into()));
        assert_eq!(form(&app).tmdb, "tmdb:tv:209867");
        send(&mut app, Message::TmdbShow("the show".into()));
        assert!(!form(&app).can_save(), "not a show id");
        send(&mut app, Message::TmdbShow(" ".into()));
        send(&mut app, Message::Save);
        assert_eq!(app.repo.library().entry(FRIEREN).unwrap().tmdb, None);
    }

    #[test]
    fn a_pick_sets_the_tmdb_show_and_a_second_keeps_it_when_tmdb_is_silent() {
        let mut f = Form::add(MediaType::Anime);
        let mut found = Match::new(MediaType::Anime, "Frieren", "anilist:154587");
        found.tmdb = Some("tmdb:tv:209867".into());
        f.take_tmdb(&found);
        f.source = Some(found.source.clone());
        assert_eq!(f.tmdb, "tmdb:tv:209867");
        // The same anime again, TMDB not answering: the show stays.
        found.tmdb = None;
        f.take_tmdb(&found);
        assert_eq!(f.tmdb, "tmdb:tv:209867");
        // Another anime without one: the old show is not its.
        f.take_tmdb(&Match::new(MediaType::Anime, "Other", "anilist:1"));
        assert_eq!(f.tmdb, "");
    }

    #[test]
    fn the_wants_follow_the_form_and_the_inspector() {
        let mut app = app();
        send(&mut app, Message::Add);
        send(&mut app, Message::Type(MediaType::Games));
        send(&mut app, Message::Query("castlevania".into()));
        let wants = crate::screens::wanted(&app);
        assert_eq!(wants.images.len(), 4, "a thumbnail per match");
        assert!(!wants.platforms);
        send(&mut app, Message::TogglePlatformPicker);
        assert!(crate::screens::wanted(&app).platforms);
        send(&mut app, Message::Close);

        app.library.selected = Some("music/dirt-alice-in-chains".into());
        let wants = crate::screens::wanted(&app);
        assert_eq!(wants.tracks, ["music/dirt-alice-in-chains"]);
        assert!(
            wants
                .covers
                .contains(&"music/dirt-alice-in-chains".to_owned())
        );
    }

    /// The Add dialog on Music with `query` typed.
    fn music_search(app: &mut App, query: &str) {
        send(app, Message::Add);
        send(app, Message::Type(MediaType::Music));
        send(app, Message::Query(query.into()));
    }

    #[test]
    fn the_music_switch_and_album_or_song_are_one_and_ask_again() {
        let mut app = app();
        music_search(&mut app, "ghost");
        let f = form(&app);
        assert_eq!(f.scope(), MusicScope::Albums, "albums by default");
        assert!(f.matches().iter().all(|m| m.kind == Some(EntryKind::Album)));
        assert_eq!(f.music_count(), Some(f.matches().len()));
        let names: Vec<&str> = f.music.artists.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Ghost", "Ghostface Killah", "Ghost Town"]);

        // The switch is the form's field: Songs lists songs and the form
        // says Song; the field back on Album lists albums again.
        send(&mut app, Message::Kind(EntryKind::Song));
        let f = form(&app);
        assert_eq!(f.kind, EntryKind::Song);
        assert!(f.matches().iter().all(|m| m.kind == Some(EntryKind::Song)));
        assert_eq!(f.music_count(), Some(42));
        assert_eq!(f.matches().len(), lookup::MUSIC_PAGE, "one page at first");
        // Shift+arrows move it only while the search field has focus.
        send(
            &mut app,
            Message::ScopeKey {
                step: -1,
                focused: false,
            },
        );
        assert_eq!(form(&app).kind, EntryKind::Song);
        send(
            &mut app,
            Message::ScopeKey {
                step: -1,
                focused: true,
            },
        );
        assert_eq!(form(&app).kind, EntryKind::Album);
        assert!(
            form(&app)
                .matches()
                .iter()
                .all(|m| m.kind == Some(EntryKind::Album))
        );
    }

    #[test]
    fn the_music_list_pages_when_scrolled_to_its_end() {
        let mut app = app();
        music_search(&mut app, "ghost");
        send(&mut app, Message::Kind(EntryKind::Song));
        send(&mut app, Message::LookupScrolled(false));
        assert_eq!(form(&app).matches().len(), lookup::MUSIC_PAGE);
        send(&mut app, Message::LookupScrolled(true));
        let f = form(&app);
        assert_eq!(f.matches().len(), 42, "the next page is added");
        assert_eq!(f.music.next, None);
        assert!(f.music.artists.len() == 3, "the artists stay");
    }

    #[test]
    fn an_artist_lists_only_their_music_and_goes_back() {
        let mut app = app();
        music_search(&mut app, "ghost");
        send(&mut app, Message::OpenArtist(0));
        let f = form(&app);
        assert_eq!(f.music.artist.as_ref().unwrap().name, "Ghost");
        assert!(f.music.artists.is_empty());
        let titles: Vec<&str> = f.matches().iter().map(|m| m.title.as_str()).collect();
        assert_eq!(titles[0], "Skeletá", "the albums newest first");
        assert_eq!(titles.len(), 7);
        assert!(
            f.matches()
                .iter()
                .all(|m| m.creator.as_deref() == Some("Ghost"))
        );
        // The switch keeps working inside the artist. The songs come
        // whole, page after page without a scroll, the oldest album's
        // first and the EP's after the albums'.
        send(&mut app, Message::Kind(EntryKind::Song));
        let f = form(&app);
        assert_eq!(f.music.artist.as_ref().unwrap().name, "Ghost");
        assert_eq!((f.matches().len(), f.music.next), (31, None));
        assert_eq!(f.music_count(), Some(31));
        assert_eq!(f.matches()[0].album.as_deref(), Some("Opus Eponymous"));
        assert_eq!(f.music.section_at(0), Some(songs::Section::Albums));
        let ep = f
            .matches()
            .iter()
            .position(|m| m.title == "Mary on a Cross")
            .unwrap();
        assert_eq!(f.music.section_at(ep), Some(songs::Section::Singles));
        assert_eq!(ep, 29, "after every album's songs");
        assert!(shows(&app, "Ghost · 31 songs"));
        // Back to the search's songs, with the artists.
        send(&mut app, Message::BackToResults);
        let f = form(&app);
        assert!(f.music.artist.is_none());
        assert_eq!(f.music.artists.len(), 3);
        assert_eq!(f.music_count(), Some(42));
        // Typing in an artist's list goes back to the search too.
        send(&mut app, Message::OpenArtist(1));
        send(&mut app, Message::Query("ghost town".into()));
        assert!(form(&app).music.artist.is_none());
    }

    #[test]
    fn editing_a_song_looks_it_up_among_songs() {
        let mut app = app();
        let id = "music/bad-moon-rising-creedence-clearwater-revival";
        assert!(app.repo.library().entry(id).is_some());
        send(&mut app, Message::Edit(id.into()));
        send(&mut app, Message::LookAgain);
        let f = form(&app);
        assert_eq!(f.scope(), MusicScope::Songs);
    }

    #[test]
    fn music_rows_without_a_date_take_their_albums_when_it_comes() {
        let mut app = app();
        app.lookups = Arc::new(Service::with(vec![Arc::new(lookup::fake::Fake)], false));
        music_search(&mut app, "ghost");
        let generation = form(&app).search_generation;
        let request = MusicRequest::first(MusicList::Search("ghost".into()), MusicScope::Songs);
        send(&mut app, Message::Kind(EntryKind::Song));
        let generation = generation + 1;
        assert_eq!(form(&app).search_generation, generation);
        assert!(form(&app).searching);
        // A search's rows carry no date and no kind of record.
        let mut page = lookup::fake::music_page(&request, lookup::MUSIC_PAGE);
        for found in &mut page.matches {
            found.released = None;
            found.record = None;
        }
        send(
            &mut app,
            Message::MusicPage {
                generation,
                request,
                result: Ok(page),
            },
        );
        let f = form(&app);
        let first = f.matches()[0].clone();
        let album = first.album_source.clone().unwrap();
        assert!(f.music.asked_years.contains(&album));
        assert_eq!(f.music.released(&first), None);
        send(
            &mut app,
            Message::MusicYear {
                album: album.clone(),
                released: Released::parse("2025-04-25"),
                record: Some(lookup::Record::Ep),
            },
        );
        let f = form(&app);
        assert_eq!(f.music.released(&first).map(|r| r.year), Some(2025));
        // The rows are made again with what came: the song's row has the
        // date and the kind.
        let row = f
            .matches()
            .iter()
            .find(|m| m.source == first.source)
            .unwrap();
        assert_eq!(row.released.map(|r| r.year), Some(2025));
        assert_eq!(row.record, Some(lookup::Record::Ep));
    }

    fn titles(app: &App) -> Vec<&str> {
        form(app)
            .matches()
            .iter()
            .map(|m| m.title.as_str())
            .collect()
    }

    #[test]
    fn a_song_is_one_row_with_its_versions_behind_it() {
        let mut app = app();
        music_search(&mut app, "dreams");
        send(&mut app, Message::Kind(EntryKind::Song));
        // Nine releases, seven songs: the exact titles first, the older
        // studio album's before the newer's; then the titles that start
        // so; then what only an artist or another word matches.
        assert_eq!(
            titles(&app),
            [
                "Dreams",
                "Dreams",
                "Dreams (Will Come Alive)",
                "Dreams (Live)",
                "Holli Be Home",
                "Under the Sun",
                "Bad Dreams"
            ]
        );
        let f = form(&app);
        assert_eq!(f.music.hits.len(), 9);
        assert_eq!(f.music_count(), Some(7));
        assert!(shows(&app, "7 songs · ↑ ↓ to move, Enter to pick"));
        let artists: Vec<&str> = f.matches()[..2]
            .iter()
            .filter_map(|m| m.creator.as_deref())
            .collect();
        assert_eq!(artists, ["Fleetwood Mac", "The Cranberries"]);
        // The row is the original release, its title without the note.
        assert_eq!(f.matches()[0].album.as_deref(), Some("Rumours"));
        assert!(shows(&app, "Song · Fleetwood Mac · Rumours · 1977"));
        assert_eq!(
            (0..7).map(|i| f.music.versions_of(i)).collect::<Vec<_>>(),
            [2, 2, 1, 1, 1, 1, 1]
        );
        assert!(shows(&app, "2 versions"));

        // The grouped row fills the form with the original.
        send(&mut app, Message::Pick(0));
        let f = form(&app);
        assert_eq!(
            (f.title.as_str(), f.creator.as_str(), f.album.as_str()),
            ("Dreams", "Fleetwood Mac", "Rumours")
        );
        assert_eq!(f.released, "1977-02-04");

        // A row on one release has no list to open.
        send(&mut app, Message::OpenVersions(2));
        assert!(form(&app).music.versions.is_none());
        // "2 versions ›" lists the releases in place: the original with
        // its badge, then the rest.
        send(&mut app, Message::OpenVersions(0));
        let f = form(&app);
        let albums: Vec<&str> = f
            .matches()
            .iter()
            .filter_map(|m| m.album.as_deref())
            .collect();
        assert_eq!(albums, ["Rumours", "Greatest Hits"]);
        assert_eq!(f.picked, Some(0), "the original is the row that was picked");
        for words in [
            "Dreams · Fleetwood Mac · 2 versions",
            "Back to results for \u{201c}dreams\u{201d}",
            "Rumours",
            "Album · 1977 · 4:17",
            "Original",
            "Greatest Hits",
            "Album · 1988 · 4:14",
            "Compilation",
        ] {
            assert!(shows(&app, words), "{words}");
        }
        assert!(
            !shows(&app, "All songs"),
            "no artist rows among the releases"
        );
        // The arrow keys walk the releases, and a release fills the form.
        send(&mut app, Message::MovePick(1));
        let f = form(&app);
        assert_eq!(f.picked, Some(1));
        assert_eq!(
            (f.title.as_str(), f.album.as_str(), f.released.as_str()),
            ("Dreams", "Greatest Hits", "1988-11-21")
        );
        // Back to the rows, where the song's row shows the release picked
        // and is the row picked.
        send(&mut app, Message::BackToResults);
        let f = form(&app);
        assert!(f.music.versions.is_none() && f.music.artist.is_none());
        assert_eq!((f.matches().len(), f.picked), (7, Some(0)));
        assert_eq!(f.matches()[0].album.as_deref(), Some("Greatest Hits"));
        assert_eq!(f.music.versions_of(0), 2);
        assert_eq!(f.music.artists.len(), 2, "the artists are there again");
        // Once another row is picked it shows its original again, and a
        // pick of it fills the form with that.
        send(&mut app, Message::MovePick(1));
        let f = form(&app);
        assert_eq!(f.picked, Some(1));
        assert_eq!(f.matches()[0].album.as_deref(), Some("Rumours"));
        send(&mut app, Message::MovePick(-1));
        assert_eq!(form(&app).album, "Rumours");
    }

    #[test]
    fn an_artists_songs_are_in_sections_with_a_filter() {
        let mut app = app();
        music_search(&mut app, "fleetwood mac");
        send(&mut app, Message::Kind(EntryKind::Song));
        send(&mut app, Message::OpenArtist(0));
        assert_eq!(
            titles(&app),
            [
                "Second Hand News",
                "Dreams",
                "Don't Stop",
                "Go Your Own Way",
                "The Chain",
                "Sara",
                "Tusk",
                "Albatross",
                "Rhiannon",
                "The Chain (Live)",
                "Dreams (Live)"
            ]
        );
        let f = form(&app);
        let sections: Vec<(usize, songs::Section)> = (0..11)
            .filter_map(|i| Some((i, f.music.section_at(i)?)))
            .collect();
        assert_eq!(
            sections,
            [
                (0, songs::Section::Albums),
                (7, songs::Section::Singles),
                (8, songs::Section::Others)
            ]
        );
        for words in [
            "Fleetwood Mac · 11 songs",
            "ALBUMS",
            "SINGLES AND EPS",
            "LIVE AND COMPILATIONS",
            "Song · Rumours · 1977",
        ] {
            assert!(shows(&app, words), "{words}");
        }

        // The filter narrows by title; a section left empty is hidden.
        send(&mut app, Message::SongFilter("drea".into()));
        assert_eq!(titles(&app), ["Dreams", "Dreams (Live)"]);
        assert!(shows(&app, "Fleetwood Mac · 11 songs · 2 match"));
        assert!(shows(&app, "ALBUMS") && shows(&app, "LIVE AND COMPILATIONS"));
        assert!(!shows(&app, "SINGLES AND EPS"));
        // A song's releases open from the filtered rows, and lead back
        // to them.
        assert_eq!(form(&app).music.versions_of(0), 2);
        send(&mut app, Message::OpenVersions(0));
        assert!(shows(&app, "Back to all songs") && shows(&app, "Original"));
        assert_eq!(form(&app).matches().len(), 2);
        send(&mut app, Message::BackToResults);
        let f = form(&app);
        assert!(f.music.artist.is_some() && f.music.versions.is_none());
        assert_eq!(titles(&app), ["Dreams", "Dreams (Live)"]);
        send(&mut app, Message::SongFilter("zzz".into()));
        assert!(shows(&app, "No songs match.") && form(&app).matches().is_empty());
        assert!(shows(&app, "Fleetwood Mac · 11 songs · No matches"));
        assert!(!shows(&app, "0 match"));
        send(&mut app, Message::SongFilter("second".into()));
        assert!(shows(&app, "Fleetwood Mac · 11 songs · 1 match"));
        // Out of the artist's list, the filter is gone.
        send(&mut app, Message::BackToResults);
        let f = form(&app);
        assert!(f.music.artist.is_none() && f.music.filter.is_empty());
        // The albums have no filter and no sections.
        send(&mut app, Message::Kind(EntryKind::Album));
        send(&mut app, Message::OpenArtist(0));
        assert!(shows(&app, "Fleetwood Mac · 5 albums, newest first"));
        assert!(!shows(&app, "ALBUMS"));
        assert_eq!(form(&app).music.section_at(0), None);
    }

    #[test]
    fn nothing_is_the_original_until_every_release_is_checked() {
        let mut app = app();
        music_search(&mut app, "dreams");
        send(&mut app, Message::Kind(EntryKind::Song));
        let settled = titles(&app).len();
        assert!(!form(&app).music.checking());
        assert!(shows(&app, "2 versions") && !shows(&app, "Checking releases"));
        assert!(!is_busy(&app));

        // While the releases are still being checked the rows are there,
        // each on the release found first, with no count and no link, and
        // the line over them says so.
        send(&mut app, Message::HoldSongs(Some(Held::Checking)));
        let f = form(&app);
        assert!(f.music.checking());
        assert_eq!(f.matches().len(), settled);
        assert_eq!(f.music.versions_of(0), 1);
        assert!(shows(&app, "7 songs · Checking releases\u{2026}"));
        assert!(!shows(&app, "versions") && !shows(&app, "Enter to pick"));
        assert!(is_busy(&app), "the ring turns");
        // No list of releases opens from a row that offers none.
        send(&mut app, Message::OpenVersions(0));
        assert!(form(&app).music.versions.is_none());

        // A row picked meanwhile stays where it is when the rows settle,
        // on the release it was picked on.
        let last = form(&app).matches().len() - 1;
        send(&mut app, Message::Pick(last));
        let picked = form(&app).matches()[last].source.clone();
        send(&mut app, Message::HoldSongs(None));
        let f = form(&app);
        assert!(!f.music.checking());
        assert_eq!(f.picked, Some(last));
        assert_eq!(f.matches()[last].source, picked);
        assert!(shows(&app, "2 versions"));
        assert!(shows(&app, "7 songs · ↑ ↓ to move, Enter to pick"));
    }

    #[test]
    fn the_releases_of_a_song_have_no_badge_while_more_may_come() {
        let mut app = app();
        music_search(&mut app, "fleetwood mac");
        send(&mut app, Message::Kind(EntryKind::Song));
        send(&mut app, Message::OpenArtist(0));
        send(&mut app, Message::SongFilter("dreams".into()));
        let loading = Held::Loading {
            loaded: 180,
            total: 412,
        };
        send(&mut app, Message::HoldSongs(Some(loading)));
        // The artist's songs are still coming: the line counts them, and
        // the filter's rows end in a line saying more may match.
        assert!(shows(
            &app,
            "Fleetwood Mac · Loading songs\u{2026} 180 of 412"
        ));
        assert!(shows(&app, "Still loading, more may match\u{2026}"));
        assert!(!shows(&app, "2 match") && !shows(&app, "No songs match."));
        assert!(is_busy(&app));
        // A filter with no row yet is no "No matches" while more come.
        send(&mut app, Message::SongFilter("zzz".into()));
        assert!(shows(&app, "Still loading, more may match\u{2026}"));
        assert!(!shows(&app, "No matches") && !shows(&app, "No songs"));
        send(&mut app, Message::SongFilter("dreams".into()));

        // The link is there for the releases found so far, and their
        // list says it is not whole: the order found, no badges.
        assert_eq!(form(&app).music.versions_of(0), 2);
        send(&mut app, Message::OpenVersions(0));
        let f = form(&app);
        let found: Vec<String> = f.matches().iter().filter_map(|m| m.album.clone()).collect();
        assert_eq!(found.len(), 2);
        for words in [
            "Dreams · Fleetwood Mac · Checking releases\u{2026}",
            "Looking for more releases\u{2026}",
            "Back to all songs",
        ] {
            assert!(shows(&app, words), "{words}");
        }
        for badge in ["Original", "Compilation", "2 versions"] {
            assert!(!shows(&app, badge), "{badge}");
        }
        // A release picked meanwhile stays the one picked when the list
        // settles: the original on top with its badge, the rest after.
        let later = found.iter().position(|a| a == "Greatest Hits").unwrap();
        send(&mut app, Message::Pick(later));
        send(&mut app, Message::HoldSongs(None));
        let f = form(&app);
        let albums: Vec<&str> = f
            .matches()
            .iter()
            .filter_map(|m| m.album.as_deref())
            .collect();
        assert_eq!(albums, ["Rumours", "Greatest Hits"]);
        assert_eq!(f.picked, Some(1));
        assert_eq!(f.album, "Greatest Hits");
        for words in [
            "Dreams · Fleetwood Mac · 2 versions",
            "Original",
            "Compilation",
        ] {
            assert!(shows(&app, words), "{words}");
        }
        assert!(!shows(&app, "Looking for more releases"));
        assert!(!is_busy(&app));
    }

    #[test]
    fn an_album_ask_left_unanswered_is_asked_again_and_a_failed_one_settles() {
        let mut app = app();
        music_search(&mut app, "dreams");
        send(&mut app, Message::Kind(EntryKind::Song));
        let Some(Dialog::Form(f)) = &mut app.dialog else {
            panic!("no form");
        };
        // An ask the search before left on its way is forgotten with it.
        f.music.asked_years.insert("fake:album:never".into());
        send(&mut app, Message::Query("dreams fleetwood".into()));
        assert!(!form(&app).music.asked_years.contains("fake:album:never"));
        // An answer with nothing in it is an answer: its songs settle.
        send(
            &mut app,
            Message::MusicYear {
                album: "fake:album:nothing".into(),
                released: None,
                record: None,
            },
        );
        let f = form(&app);
        assert!(f.music.answered.contains("fake:album:nothing"));
        assert!(!f.music.checking());
    }

    const OATS: &str = "oats in the water ben howard";

    #[test]
    fn extended_search_replaces_the_results_until_it_is_left() {
        let mut app = app();
        music_search(&mut app, OATS);
        send(&mut app, Message::Kind(EntryKind::Song));
        let f = form(&app);
        assert!(f.matches().is_empty(), "the first search finds nothing");
        assert!(f.offers_extended());
        assert!(shows(&app, "No songs found.") && shows(&app, "Try extended search"));
        assert!(shows(&app, "Not listed?") && !shows(&app, "Extended results"));

        send(&mut app, Message::ExtendedSearch);
        let f = form(&app);
        assert_eq!(f.music.extended, Extended::On);
        assert!(!f.offers_extended());
        // Ranked by the words: the song, its live take, then the rest of
        // the artist the words name.
        assert_eq!(
            titles(&app),
            [
                "Oats In The Water",
                "Oats In The Water (Live)",
                "In Dreams",
                "Rivers In Your Mouth",
                "Under The Same Sun",
                "Only Love"
            ]
        );
        assert_eq!(
            f.music.versions_of(5),
            2,
            "grouped as the standard rows are"
        );
        assert_eq!(f.matches()[5].album.as_deref(), Some("Every Kingdom"));
        let names: Vec<&str> = f.music.artists.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Ben Howard"]);
        for words in [
            "Extended results",
            "Back to standard results",
            "Still not listed?",
            "6 songs · ↑ ↓ to move, Enter to pick",
            "Song · Ben Howard · The Burgh Island EP · 2012",
        ] {
            assert!(shows(&app, words), "{words}");
        }
        for words in ["Try extended search", "Match not shown?", "No songs found."] {
            assert!(!shows(&app, words), "{words}");
        }
        // No source is named anywhere.
        for words in ["Deezer", "Apple Music", "Apple", "iTunes"] {
            assert!(!shows(&app, words), "{words}");
        }

        // A row fills the form as any match does.
        send(&mut app, Message::Pick(0));
        let f = form(&app);
        assert_eq!(f.picked, Some(0));
        assert_eq!(
            (f.title.as_str(), f.creator.as_str(), f.album.as_str()),
            ("Oats In The Water", "Ben Howard", "The Burgh Island EP")
        );
        assert_eq!(f.released, "2012");
        assert_eq!(f.source.as_deref(), Some("itunes:track:1700000002"));
        assert_eq!(f.cover_from, None, "the cover is the match's own");
        send(&mut app, Message::MovePick(1));
        assert_eq!(form(&app).title, "Oats In The Water (Live)");

        // A song's releases and an artist's list are the second
        // catalog's too, under the banner.
        send(&mut app, Message::OpenVersions(5));
        let f = form(&app);
        let albums: Vec<&str> = f
            .matches()
            .iter()
            .filter_map(|m| m.album.as_deref())
            .collect();
        assert_eq!(albums, ["Every Kingdom", "Every Kingdom (Deluxe Edition)"]);
        assert!(shows(&app, "Extended results") && shows(&app, "Deluxe"));
        send(&mut app, Message::BackToResults);
        send(&mut app, Message::OpenArtist(0));
        let f = form(&app);
        assert_eq!(f.music.extended, Extended::On);
        assert_eq!(f.music.artist.as_ref().unwrap().name, "Ben Howard");
        assert_eq!(f.matches().len(), 6);
        assert!(f.matches().iter().all(|m| m.source.starts_with("itunes:")));
        assert!(shows(&app, "Extended results") && shows(&app, "Ben Howard · 6 songs"));
        send(&mut app, Message::SongFilter("oats".into()));
        assert_eq!(form(&app).matches().len(), 2);
        // The other scope stays in the extended results.
        send(&mut app, Message::Kind(EntryKind::Album));
        let f = form(&app);
        assert_eq!((f.music.extended, f.matches().len()), (Extended::On, 5));
        send(&mut app, Message::Kind(EntryKind::Song));

        // "Back to standard results": the same words in the standard
        // catalog, out of the artist, with the link offered again.
        send(&mut app, Message::StandardResults);
        let f = form(&app);
        assert_eq!(f.music.extended, Extended::Idle);
        assert!(f.music.artist.is_none() && f.matches().is_empty());
        assert_eq!(f.query, OATS);
        assert!(shows(&app, "No songs found.") && shows(&app, "Try extended search"));
        assert!(!shows(&app, "Extended results"));
        // Other words are the standard results again.
        send(&mut app, Message::ExtendedSearch);
        assert_eq!(form(&app).music.extended, Extended::On);
        send(&mut app, Message::Query("oats in the water".into()));
        assert_eq!(form(&app).music.extended, Extended::Idle);
    }

    #[test]
    fn extended_search_is_offered_in_every_list_and_takes_the_place_of_the_rows() {
        let mut app = app();
        music_search(&mut app, "ghost");
        let standard = form(&app).matches().len();
        assert!(standard > 1);
        assert!(shows(&app, "Match not shown?") && shows(&app, "Try extended search"));
        send(&mut app, Message::ExtendedSearch);
        let f = form(&app);
        // The second catalog lists one album, which the first lists too:
        // it is the whole list now, not a row under the others.
        assert_eq!(f.music.extended, Extended::On);
        assert_eq!(titles(&app), ["Skeletá"]);
        assert_eq!(f.matches()[0].source, "itunes:album:1700000005");
        assert!(f.music.artists.is_empty());
        send(&mut app, Message::StandardResults);
        assert_eq!(form(&app).matches().len(), standard);
        assert_eq!(form(&app).music.artists.len(), 3);

        // Inside an artist's list the link is offered too, and asks the
        // second catalog for that artist. It has nothing of Ghost's.
        send(&mut app, Message::OpenArtist(0));
        assert!(form(&app).offers_extended());
        assert!(shows(&app, "Match not shown?"));
        send(&mut app, Message::ExtendedSearch);
        let f = form(&app);
        assert_eq!(f.music.extended, Extended::On);
        assert!(f.music.artist.is_some() && f.matches().is_empty());
        assert!(shows(&app, "No albums found in the extended results."));
        assert!(shows(&app, "Back to standard results"));
        send(&mut app, Message::StandardResults);
        let f = form(&app);
        assert!(f.music.artist.is_none());
        assert_eq!(f.matches().len(), standard);
    }

    /// The Add dialog's songs for the oats search, answered as a real
    /// lookup answers: by message.
    fn slow_oats(app: &mut App) -> (u64, MusicRequest) {
        app.lookups = Arc::new(Service::with(vec![Arc::new(lookup::fake::Fake)], false));
        music_search(app, OATS);
        send(app, Message::Kind(EntryKind::Song));
        let generation = form(app).search_generation;
        let request = MusicRequest::first(MusicList::Search(OATS.into()), MusicScope::Songs);
        let result = Ok(lookup::fake::music_page(&request, lookup::MUSIC_PAGE));
        send(
            app,
            Message::MusicPage {
                generation,
                request: request.clone(),
                result,
            },
        );
        let extended = MusicRequest {
            catalog: Catalog::Extended,
            ..request
        };
        (generation, extended)
    }

    #[test]
    fn extended_search_reads_searching_and_spins_until_the_answer() {
        let mut app = app();
        let (generation, request) = slow_oats(&mut app);
        assert!(!is_busy(&app));
        send(&mut app, Message::ExtendedSearch);
        let f = form(&app);
        assert_eq!(f.music.extended, Extended::Searching);
        assert!(f.pending.is_empty(), "the ask was started");
        assert!(f.offers_extended(), "the button stays in place");
        assert!(shows(&app, "Searching\u{2026}") && !shows(&app, "Try extended search"));
        assert!(!shows(&app, "Extended results"), "not before it answers");
        // The window ticks while it runs, and a tick turns the ring.
        assert!(is_busy(&app));
        let before = app.ring_phase;
        let _ = app.update(AppMessage::Tick);
        assert!(app.ring_phase > before);
        // A second press asks nothing more.
        send(&mut app, Message::ExtendedSearch);
        assert_eq!(form(&app).music.extended, Extended::Searching);

        let result = Ok(lookup::fake::music_page(&request, lookup::MUSIC_PAGE));
        send(
            &mut app,
            Message::MusicPage {
                generation,
                request,
                result,
            },
        );
        let f = form(&app);
        assert_eq!(f.music.extended, Extended::On);
        assert_eq!(f.matches().len(), 6);
        assert!(shows(&app, "Extended results"));
        assert!(!is_busy(&app), "the ticks stop with the search");
    }

    #[test]
    fn an_extended_answer_for_old_words_is_ignored_and_a_failure_can_be_retried() {
        let mut app = app();
        let (generation, request) = slow_oats(&mut app);
        send(&mut app, Message::ExtendedSearch);
        // Other words meanwhile: the answer for the old ones is dropped.
        send(&mut app, Message::Query("oats".into()));
        assert_eq!(form(&app).music.extended, Extended::Idle);
        let result = Ok(lookup::fake::music_page(&request, lookup::MUSIC_PAGE));
        send(
            &mut app,
            Message::MusicPage {
                generation,
                request,
                result,
            },
        );
        let f = form(&app);
        assert!(f.matches().is_empty() && f.music.extended == Extended::Idle);

        // A failure says so and leaves the standard rows and the button,
        // to try again.
        let (generation, request) = slow_oats(&mut app);
        send(&mut app, Message::ExtendedSearch);
        send(
            &mut app,
            Message::MusicPage {
                generation,
                request,
                result: Err(lookup::Failure::new(lookup::FailureKind::Offline, "")),
            },
        );
        let f = form(&app);
        assert_eq!(
            f.music.extended,
            Extended::Failed(lookup::FailureKind::Offline)
        );
        assert!(f.offers_extended());
        assert!(shows(
            &app,
            "Extended search could not connect. Check your connection."
        ));
        assert!(shows(&app, "Try extended search") && shows(&app, "Not listed?"));
        assert!(shows(&app, "No songs found."), "the standard answer stays");
        send(&mut app, Message::ExtendedSearch);
        assert_eq!(form(&app).music.extended, Extended::Searching);
    }

    const KIND_OF_BLUE: &str = "music/kind-of-blue-miles-davis";

    /// The optional Composers group (2026-12-20): no chip to file a tag
    /// under while the group is not active, one on music alone once
    /// Settings turns it on, and the group stays with the setting off
    /// while the library has a composer tag. A search finds a composer
    /// from any type.
    #[test]
    fn the_composers_group_is_for_music_and_only_while_active() {
        let mut app = app();
        let shows = |app: &App, words: &str| {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            ui.find(words).is_ok()
        };
        let picker = |app: &mut App, id: &str| {
            send(app, Message::Edit(id.into()));
            send(app, Message::OpenPicker);
        };
        let new_tag = |app: &mut App, id: &str, name: &str| {
            picker(app, id);
            send(app, Message::Picker(PickerMessage::Query(name.into())));
            send(app, Message::CreateTag);
            assert!(form(app).new_tag.is_some(), "{name}");
        };
        let categories = |app: &mut App, id: &str| {
            let tag = app.repo.library().entry(id).unwrap().tags[0].clone();
            picker(app, id);
            send(app, Message::Picker(PickerMessage::Categories(tag)));
        };
        let has_room = |app: &App| {
            let form = form(app);
            TagCategory::Composers.available(form.media, app.composers_active())
        };

        // Not active: no chip, in neither dialog, on music either.
        assert!(!app.composers_active());
        new_tag(&mut app, KIND_OF_BLUE, "Beethoven");
        assert!(shows(&app, "Create a new tag?"));
        assert!(shows(&app, "Music genres"));
        assert!(!shows(&app, "Composers"));
        assert!(!has_room(&app));
        categories(&mut app, KIND_OF_BLUE);
        assert!(form(&app).categories.is_some());
        assert!(shows(&app, "Music genres"));
        assert!(!shows(&app, "Composers"));

        // Turned on in Settings: a chip on music, none on a movie.
        let on = crate::screens::settings::Message::Composers(true);
        let _ = crate::screens::settings::update(&mut app, on);
        assert!(app.composers_active());
        categories(&mut app, KIND_OF_BLUE);
        assert!(shows(&app, "Composers"));
        categories(&mut app, BABY);
        assert!(!shows(&app, "Composers"));
        new_tag(&mut app, BABY, "Beethoven");
        assert!(shows(&app, "Create a new tag?"));
        assert!(!shows(&app, "Composers"));
        assert!(!has_room(&app));
        new_tag(&mut app, KIND_OF_BLUE, "Beethoven");
        assert!(shows(&app, "Composers"));
        assert_eq!(
            form(&app).new_tag.as_ref().unwrap().categories,
            [TagCategory::MusicGenres],
            "a new tag still starts as a music genre"
        );

        // #beethoven as a composer, saved.
        send(&mut app, Message::NewTagCategory(TagCategory::Composers));
        send(&mut app, Message::NewTagCategory(TagCategory::MusicGenres));
        send(&mut app, Message::ConfirmNewTag);
        send(&mut app, Message::ClosePicker);
        send(&mut app, Message::Save);
        let library = app.repo.library();
        assert_eq!(library.categories_of("beethoven"), [TagCategory::Composers]);
        assert_eq!(library.composers(), 1);
        assert_eq!(library.tag_usage("beethoven"), "Used on 1 entry.");

        // The setting off again: the group stays, since it has a tag.
        let off = crate::shared::Edit::Composers(false);
        app.change_shared(off, String::new());
        assert!(!app.shared.settings.composers);
        assert!(app.composers_active(), "data is never hidden");
        picker(&mut app, KIND_OF_BLUE);
        assert!(shows(&app, "COMPOSERS"), "the group, open on its tag");
        assert!(shows(&app, "#beethoven"));
        send(
            &mut app,
            Message::Picker(PickerMessage::Drill(TagCategory::Composers)),
        );
        assert!(shows(&app, "Search composers or create a tag"));
        new_tag(&mut app, KIND_OF_BLUE, "Mozart");
        assert!(shows(&app, "Composers"), "still offered for a new tag");

        // A movie's picker leaves the group out until a search names its
        // tag, and offers the category for nothing.
        picker(&mut app, BABY);
        assert!(!shows(&app, "COMPOSERS"));
        assert!(!shows(&app, "#beethoven"));
        send(
            &mut app,
            Message::Picker(PickerMessage::Query("beet".into())),
        );
        assert!(shows(&app, "COMPOSERS"));
        assert!(shows(&app, "#beethoven"));
        assert!(!has_room(&app));
        new_tag(&mut app, BABY, "Mozart");
        assert!(shows(&app, "Create a new tag?"));
        assert!(!shows(&app, "Composers"));
    }
}
