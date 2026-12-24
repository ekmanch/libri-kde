//! Online lookups: the providers the phone uses (its DESIGN.md sections
//! 10 and 10c), asked from the Add and Edit dialog, for covers and artist
//! photos, track lists, a season's episodes and a series' parts. Every
//! provider is a [`Source`]; the [`Service`] asks the right ones for a
//! type and merges their answers. The sources block (`ureq`), so the app
//! runs them on tokio's blocking pool from a Task, as it does GitHub.
//! The UI names a provider in Settings › About, and in Settings › Library
//! data for a link that stopped working or was replaced
//! (`link_check::snapshot::source_name`); nowhere else.

mod anilist;
pub mod announced;
pub mod apple_artists;
pub mod apple_music;
mod arm;
pub mod books;
mod deezer;
pub mod evidence;
pub mod fake;
pub mod http;
mod igdb;
mod iso;
mod keys;
#[cfg(test)]
pub mod recorded;
pub mod songs;
pub mod split;
mod steam;
pub mod store;
pub mod text;
mod tmdb;
pub mod wikidata;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::Value;

pub use deezer::NO_PHOTO;
pub use keys::Keys;

use crate::model::{Date, EntryKind, MediaType, Released, Season, Series, TagCategory};
use crate::movie_dates::MovieDates;
use crate::public_rating::{Ask, PublicRating};

/// A creator followed for new releases (the phone's `FollowKind`): the
/// shows and series have their own checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FollowKind {
    Authors,
    Artists,
    Directors,
    Studios,
    Actors,
}

impl FollowKind {
    /// In the phone's order.
    pub const ALL: [FollowKind; 5] = [
        FollowKind::Authors,
        FollowKind::Artists,
        FollowKind::Directors,
        FollowKind::Studios,
        FollowKind::Actors,
    ];

    /// The key in `settings.json`.
    pub fn key(self) -> &'static str {
        match self {
            FollowKind::Authors => "authors",
            FollowKind::Artists => "artists",
            FollowKind::Directors => "directors",
            FollowKind::Studios => "studios",
            FollowKind::Actors => "actors",
        }
    }

    /// Actors are off until ticked: a library tags far more of them than
    /// anyone wants to follow.
    pub fn default_on(self) -> bool {
        self != FollowKind::Actors
    }

    /// The tag category the creators of this kind come from; artists come
    /// from the creator field.
    pub fn category(self) -> Option<TagCategory> {
        match self {
            FollowKind::Authors => Some(TagCategory::Authors),
            FollowKind::Artists => None,
            FollowKind::Directors => Some(TagCategory::Directors),
            FollowKind::Studios => Some(TagCategory::Studios),
            FollowKind::Actors => Some(TagCategory::Actors),
        }
    }
}

/// A creator as a provider knows them: its id for them, and why they are
/// no longer active when the provider says ("Died 2021").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatorMatch {
    pub provider_id: String,
    pub inactive: Option<String>,
}

/// A work's edition in the languages the owner reads: whether it has one,
/// the date of the earliest, and its title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditionRelease {
    pub in_languages: bool,
    pub released: Option<Released>,
    pub title: Option<String>,
}

/// How far back the sources are asked for a creator's work: a month at
/// its longest, which is how long Discover lists what came out
/// (`upcoming::is_recently_out`).
pub const RECENT_DAYS: i64 = 31;

/// Whether a release is worth keeping: still ahead on `today`, or out
/// within the last `days`.
pub fn is_recent_or_ahead(released: Option<Released>, today: Date, days: i64) -> bool {
    released.is_some_and(|r| r.available_from() >= today.add_days(-days))
}

/// Whether a work is new: first published within the last year, or still
/// to come. A date known to the year counts from the year's end.
pub fn is_new_work(first: Released, today: Date) -> bool {
    first.available_from() > today.add_days(-365)
}

/// One candidate from a title lookup, or the match a cover was resolved
/// from.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub media: MediaType,
    pub title: String,
    /// The lookup id, as stored on the entry: "tmdb:movie:603",
    /// "deezer:album:302127", "openlibrary:OL45804W".
    pub source: String,
    pub released: Option<Released>,
    /// A book dated by its Apple Books ebook alone, so the year may be a
    /// reprint's. The add form says so under the date; never stored.
    pub ebook_dated: bool,
    pub creator: Option<String>,
    pub description: String,
    /// A song's album and that album's lookup id.
    pub album: Option<String>,
    pub album_source: Option<String>,
    /// A game's platforms, as the lookup lists them.
    pub platforms: Vec<String>,
    /// The companies behind it: production companies, studios,
    /// developers. The form reads the studio's tag from them (#pixar).
    pub companies: Vec<String>,
    /// The top billed cast of a movie or show, in billing order.
    pub cast: Vec<String>,
    /// Tag names the lookup suggests (genres, themes), as it spells them.
    pub tags: Vec<String>,
    /// A show's seasons with their dates, specials left out: for a
    /// match with its details, in the split Libri picks on its own
    /// ([`split::for_new_entry`]).
    pub seasons: Vec<Season>,
    /// That split's id, written as the entry's `seasons_from` with the
    /// seasons; `None` from the search alone, or a source without splits.
    pub seasons_from: Option<String>,
    /// An anime series' TMDB show ("tmdb:tv:209867"), with its details:
    /// what a pick writes as the entry's `tmdb`. `None` when TMDB did
    /// not answer, or for any other match.
    pub tmdb: Option<String>,
    pub pages: Option<u32>,
    /// An anime's kind (series or movie), or a music match's (album or
    /// song).
    pub kind: Option<EntryKind>,
    pub series: Option<Series>,
    /// The work's language as a code ("ja", "jpn", "ja-JP"), when the
    /// lookup says.
    pub language: Option<String>,
    /// A show's first network as TMDB names it ("Netflix").
    pub network: Option<String>,
    /// A cover sized for a row, and the same image at the size the cache
    /// keeps.
    pub cover_url: Option<String>,
    pub large_cover_url: Option<String>,
    /// The id the cover is found by when it is not `source`: an Open
    /// Library edition's, for the edition's cover a work row shows.
    pub cover_source: Option<String>,
    /// A book's edition, for the cover picker: "Hardcover", "Ebook".
    pub edition: Option<String>,
    pub edition_year: Option<u16>,
    /// A game found in a search on one platform: that platform's name,
    /// which the form picks. Never stored.
    pub searched_platform: Option<String>,
    /// A game's first full release on each platform the lookup dates it
    /// on, the platforms named as the form names them. Empty when the
    /// lookup dates the game as a whole. Never stored.
    pub platform_releases: Vec<(String, Released)>,
    /// A game's stage, which tells one announced without a date from one
    /// that is only a record. Never stored.
    pub stage: Option<announced::Stage>,
    /// What a followed person did on a title found through their credits,
    /// when it is not directing or creating: "Executive producer". Never
    /// stored on an entry.
    pub credit_role: Option<String>,
    /// What kind of record a song's album (or an album itself) is, when
    /// the catalog says. Never stored.
    pub record: Option<Record>,
    /// A song's length in seconds. Never stored.
    pub duration: Option<u32>,
    /// A song the catalog's own title-and-artist search found for the
    /// words typed (`songs::field_splits`), which ranks it higher. Never
    /// stored.
    pub field_hit: bool,
}

/// What a music catalog calls a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Record {
    Album,
    Single,
    Ep,
    Compilation,
}

impl Record {
    /// "Album", "Single" or "EP", as a release's line starts.
    pub fn noun(self) -> &'static str {
        match self {
            Record::Album | Record::Compilation => "Album",
            Record::Single => "Single",
            Record::Ep => "EP",
        }
    }
}

impl Match {
    /// A match with nothing but its type, title and id.
    pub fn new(media: MediaType, title: impl Into<String>, source: impl Into<String>) -> Match {
        Match {
            media,
            title: title.into(),
            source: source.into(),
            released: None,
            ebook_dated: false,
            creator: None,
            description: String::new(),
            album: None,
            album_source: None,
            platforms: Vec::new(),
            companies: Vec::new(),
            cast: Vec::new(),
            tags: Vec::new(),
            seasons: Vec::new(),
            seasons_from: None,
            tmdb: None,
            pages: None,
            kind: None,
            series: None,
            language: None,
            network: None,
            cover_url: None,
            large_cover_url: None,
            cover_source: None,
            edition: None,
            edition_year: None,
            searched_platform: None,
            platform_releases: Vec::new(),
            stage: None,
            credit_role: None,
            record: None,
            duration: None,
            field_hit: false,
        }
    }

    /// When the game comes out for someone who plays on `platforms`: its
    /// first release on any of them. `released` itself when none is named
    /// or the lookup has no dates by platform; `None` when it has them
    /// but none for these, since a date on another platform says nothing
    /// about this one.
    pub fn released_on<'a>(
        &self,
        platforms: impl IntoIterator<Item = &'a str>,
    ) -> Option<Released> {
        let mut platforms = platforms.into_iter().peekable();
        if self.platform_releases.is_empty() || platforms.peek().is_none() {
            return self.released;
        }
        platforms
            .filter_map(|platform| {
                self.platform_releases
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(platform))
                    .map(|(_, released)| *released)
            })
            .min_by_key(|released| released.available_from())
    }

    /// When a game comes out for someone who plays on `default` (the
    /// default platform of Settings): its release there when the lookup
    /// lists the game for it, `None` while it has no date there yet; its
    /// first release anywhere when the game is not listed for it, or
    /// with no default.
    pub fn released_for(&self, default: Option<&str>) -> Option<Released> {
        match default {
            Some(default)
                if self.platforms.iter().any(|p| {
                    crate::model::text::normalize_platform(p).eq_ignore_ascii_case(default)
                }) =>
            {
                self.released_on([default])
            }
            _ => self.released,
        }
    }

    /// The provider part of a lookup id: "tmdb" for "tmdb:movie:603".
    pub fn provider_of(source: &str) -> &str {
        source.split(':').next().unwrap_or_default()
    }

    /// The image the cache keeps: the large cover, else the row's.
    pub fn cache_cover_url(&self) -> Option<&str> {
        self.large_cover_url
            .as_deref()
            .or(self.cover_url.as_deref())
    }

    /// The id the cover is found by: `cover_source`, else `source`.
    pub fn cover_from(&self) -> &str {
        self.cover_source.as_deref().unwrap_or(&self.source)
    }

    pub fn year(&self) -> Option<u16> {
        self.released.map(|r| r.year)
    }

    /// "2019", or "".
    pub fn year_text(&self) -> String {
        self.year().map(|y| y.to_string()).unwrap_or_default()
    }

    /// "2004 · Special edition", as Pick a cover captions a choice.
    pub fn year_and_edition(&self) -> String {
        let year = self.year_text();
        match &self.edition {
            Some(edition) if !year.is_empty() => format!("{year} · {edition}"),
            Some(edition) => edition.clone(),
            None => year,
        }
    }
}

/// Why a lookup gave no answer. The screen words each one, without the
/// provider's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// No network, or the provider never answered (a timeout too).
    Offline,
    /// The provider needs a key this build was made without.
    NotConfigured,
    /// The provider refused for now (429, or its own quota answer).
    RateLimited,
    /// Anything else: an error status, a malformed answer.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub kind: FailureKind,
    pub status: Option<u16>,
    pub message: String,
}

impl Failure {
    pub fn new(kind: FailureKind, message: impl Into<String>) -> Failure {
        Failure {
            kind,
            status: None,
            message: message.into(),
        }
    }

    pub fn other(message: impl Into<String>) -> Failure {
        Failure::new(FailureKind::Other, message)
    }

    /// A failure of a service asked along the way (Wikidata, for a book's
    /// series): no answer for now, but the source itself may be fine, so a
    /// rate limit there must not read as one of the source's.
    pub fn from_a_helper(self) -> Failure {
        if self.is_transient() {
            Failure {
                kind: FailureKind::Other,
                status: Some(self.status.filter(|s| *s >= 500).unwrap_or(503)),
                message: format!("Wikidata: {self}"),
            }
        } else {
            self
        }
    }

    /// The provider gave no verdict for now: offline, rate limited, not
    /// set up, or its own server error (5xx). Asking again later may well
    /// answer, so nothing is concluded from it.
    pub fn is_transient(&self) -> bool {
        self.kind != FailureKind::Other || self.status.is_some_and(|s| s >= 500)
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.kind)?;
        if let Some(status) = self.status {
            write!(f, " {status}")?;
        }
        if !self.message.is_empty() {
            write!(f, ": {}", self.message)?;
        }
        Ok(())
    }
}

pub type Reply<T> = Result<T, Failure>;

/// A search's answer: the matches, and the failure of a second provider
/// behind the same source that did not answer (books ask two), so the
/// screen can say some lookups were not reached rather than "No matches".
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hits {
    pub matches: Vec<Match>,
    pub failure: Option<Failure>,
}

impl Hits {
    pub fn of(matches: Vec<Match>) -> Hits {
        Hits {
            matches,
            failure: None,
        }
    }
}

/// A show's seasons as the lookup lists them, whether it is canceled, and
/// for an anime its kind.
#[derive(Debug, Clone, PartialEq)]
pub struct ShowSeasons {
    pub seasons: Vec<Season>,
    pub canceled: bool,
    pub kind: Option<EntryKind>,
}

/// A later part of a season still to come, as its source numbers it:
/// "Season 3, Part 2" is season 3, part 2 (the phone's `ComingSeasonPart`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComingSeasonPart {
    pub season: u32,
    pub part: u32,
    pub released: Released,
}

/// One part of a series as the lookup lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesPart {
    /// Its number in the series; `None` when the source gives none.
    pub number: Option<u32>,
    pub title: String,
    pub year: Option<u16>,
    /// Its release as precise as the source has it.
    pub released: Option<Released>,
    /// Its lookup id, when the source has one.
    pub source: Option<String>,
    /// Its authors, when the source names them (Wikidata does).
    pub creator: Option<String>,
    /// Its cover at the size the cache keeps, when the list carried one.
    pub cover: Option<String>,
    /// Counted as an extra by the automatic rules: hidden until shown.
    pub extra: bool,
}

impl SeriesPart {
    /// Its release as a date: `released`, else the year alone.
    pub fn release(&self) -> Option<Released> {
        self.released.or_else(|| {
            self.year.map(|year| Released {
                year,
                month: None,
                day: None,
            })
        })
    }
}

/// A series: its name and its parts in the source's order.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesParts {
    pub name: String,
    pub parts: Vec<SeriesPart>,
}

/// One episode of a season, as the lookup lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Episode {
    pub number: u32,
    /// `None` while the lookup has none ("Episode 5" counts as none).
    pub title: Option<String>,
    pub aired: Option<crate::model::Date>,
    /// In minutes.
    pub runtime: Option<u32>,
}

/// A game platform as the lookup lists it: its own id, the name the app
/// shows and saves, and the other names it goes by, which a search in the
/// picker matches too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePlatform {
    pub id: i64,
    pub name: String,
    pub aka: Vec<String>,
}

impl GamePlatform {
    /// "SNES · Super Nintendo Entertainment System".
    pub fn others(&self) -> String {
        self.aka.join(" · ")
    }

    /// Whether `query` is in the name or the other names, case aside.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        query.is_empty()
            || self.name.to_lowercase().contains(&query)
            || self.aka.iter().any(|a| a.to_lowercase().contains(&query))
    }
}

/// One track of an album's track list, with its lookup id
/// ("deezer:track:3135556"), and its length ("4:31") and artist when the
/// catalog says (a list kept from before 2026-12-22 has neither).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrackInfo {
    pub id: String,
    pub title: String,
    pub length: Option<String>,
    pub artist: Option<String>,
    /// The disc it is on, from 1: on every track of an album of two or
    /// more discs, on none of a one-disc album (`discs::told`).
    pub disc: Option<u32>,
}

/// What the music lookup lists: albums or songs. It is the form's
/// "Album or song" field, so the two always agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MusicScope {
    #[default]
    Albums,
    Songs,
}

impl MusicScope {
    /// Songs for a song, albums for anything else.
    pub fn of(kind: EntryKind) -> MusicScope {
        if kind == EntryKind::Song {
            MusicScope::Songs
        } else {
            MusicScope::Albums
        }
    }

    pub fn kind(self) -> EntryKind {
        match self {
            MusicScope::Albums => EntryKind::Album,
            MusicScope::Songs => EntryKind::Song,
        }
    }

    /// "album" or "albums", by `n`.
    pub fn noun(self, n: usize) -> &'static str {
        match (self, n == 1) {
            (MusicScope::Albums, true) => "album",
            (MusicScope::Albums, false) => "albums",
            (MusicScope::Songs, true) => "song",
            (MusicScope::Songs, false) => "songs",
        }
    }
}

/// An artist whose name matches a music search: the music source's id
/// for them ("deezer:artist:8506054"), the name, a photo and how many
/// albums the source lists (singles and EPs among them).
#[derive(Debug, Clone, PartialEq)]
pub struct ArtistHit {
    pub source: String,
    pub name: String,
    pub picture_url: Option<String>,
    pub albums: Option<u32>,
}

/// The list the music lookup pages through: a search, or one artist's
/// albums or songs, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MusicList {
    Search(String),
    Artist { source: String, name: String },
}

/// Which music catalog a list is read from: the standard one, or the
/// second one behind the Add dialog's extended search. The dialog never
/// names either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Catalog {
    #[default]
    Standard,
    Extended,
}

/// One page of a music list: the list, albums or songs, where the page
/// starts (an offset, or for an artist's songs the album the walk is at;
/// whatever `MusicPage::next` gave) and the catalog asked.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MusicRequest {
    pub list: MusicList,
    pub scope: MusicScope,
    pub cursor: usize,
    pub catalog: Catalog,
}

impl MusicRequest {
    /// The first page of a list in the standard catalog.
    pub fn first(list: MusicList, scope: MusicScope) -> MusicRequest {
        MusicRequest {
            list,
            scope,
            cursor: 0,
            catalog: Catalog::Standard,
        }
    }
}

/// A page of a music list: its matches, how many the list holds when the
/// source says, where the next page starts (`None` at the end) and, on a
/// search's first page, the artists whose names match.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MusicPage {
    pub matches: Vec<Match>,
    pub total: Option<usize>,
    pub next: Option<usize>,
    pub artists: Vec<ArtistHit>,
}

/// The key a raw record's cover is put under ([`Source::raw_record`]).
pub const RAW_COVER: &str = "libri_cover";

/// How many matches a music page asks for.
pub const MUSIC_PAGE: usize = 25;
/// How many matching artists a music search shows above its results.
pub const MATCHING_ARTISTS: usize = 3;

/// One provider of matches. Every method fails with a [`Failure`] and
/// never returns a match of a type outside `types`.
pub trait Source: Send + Sync {
    /// The provider part of the ids it issues: "tmdb" for "tmdb:movie:603".
    fn id(&self) -> &'static str;

    /// The provider's name, for the episode files: "TMDB".
    fn name(&self) -> &'static str;

    fn types(&self) -> &'static [MediaType];

    /// False when a needed key is missing; then nothing is asked and the
    /// screen says the lookup is not set up.
    fn is_configured(&self) -> bool {
        true
    }

    /// Whether `source` is one of this source's ids.
    fn issued(&self, source: &str) -> bool {
        Match::provider_of(source) == self.id()
    }

    /// Candidates for what the user typed, in the provider's order.
    fn search(&self, query: &str, media: MediaType, limit: usize) -> Reply<Hits>;

    /// `search` in steps, for a source that asks more than one provider:
    /// `step` gets the matches so far, and the return is the complete
    /// answer. One step by default.
    fn search_steps(
        &self,
        query: &str,
        media: MediaType,
        limit: usize,
        _step: &mut dyn FnMut(Vec<Match>),
    ) -> Reply<Hits> {
        self.search(query, media, limit)
    }

    /// `early`, a match from an early step, as the complete answer lists
    /// it, so a pick made before the search was done takes what the later
    /// sources added.
    fn same_match(&self, early: &Match, complete: &[Match]) -> Option<Match> {
        complete.iter().find(|m| m.source == early.source).cloned()
    }

    /// The game platforms a search can be narrowed to, A to Z.
    fn platforms(&self) -> Reply<Vec<GamePlatform>> {
        Ok(Vec::new())
    }

    /// Candidates among the games released on `platform`, each dated by
    /// its release there.
    fn search_on_platform(
        &self,
        query: &str,
        _platform: &GamePlatform,
        limit: usize,
    ) -> Reply<Hits> {
        self.search(query, MediaType::Games, limit)
    }

    /// The one best hit for an entry that was never looked up, so its
    /// cover can be found: the same title, and the same year when known.
    fn match_title(
        &self,
        title: &str,
        media: MediaType,
        year: Option<u16>,
        creator: Option<&str>,
    ) -> Reply<Option<Match>>;

    /// The match with what the search left out (a director, a release
    /// date, genres), fetched once when it is picked.
    fn details(&self, found: &Match) -> Reply<Match> {
        Ok(found.clone())
    }

    /// What tells whether `found`, a title named after a series, is of it
    /// ([`evidence`]): who it is by and what the provider groups it with.
    fn evidence(&self, found: &Match) -> Reply<evidence::TitleFacts> {
        Ok(evidence::TitleFacts::of(&self.details(found)?))
    }

    /// The seasons of the show with `source` as the provider's own list
    /// splits them (TMDB's season list, AniList's sequel chain with its
    /// parts folded), for the daily check. `None` from a source without
    /// shows.
    fn seasons(&self, _source: &str) -> Reply<Option<ShowSeasons>> {
        Ok(None)
    }

    /// Every way the sources split the show with `source` into seasons
    /// (the phone's `seasonSplits`), the provider's own list first, then
    /// the TMDB show's list and its episode groups, one entry per source,
    /// alike ones not yet folded ([`split::SeasonSplit::distinct`]).
    /// `tmdb` is an anime's TMDB show as the entry has it. `None` from a
    /// source without shows.
    fn season_splits(
        &self,
        _source: &str,
        _tmdb: Option<&str>,
    ) -> Reply<Option<Vec<split::SeasonSplit>>> {
        Ok(None)
    }

    /// The seasons of the show with `source` in the split `from` (an
    /// entry's `seasons_from`), for the daily check, which reads within
    /// the chosen split and never re-splits. `None` when the provider has
    /// no such split now (a group removed on TMDB): nothing learned.
    fn split_seasons(
        &self,
        _source: &str,
        _from: &str,
        _tmdb: Option<&str>,
    ) -> Reply<Option<ShowSeasons>> {
        Ok(None)
    }

    /// The episodes of season `season` of the show with `source`, in
    /// number order; empty when the show has no such season; `None` from
    /// a source without shows. `tmdb` is an anime's TMDB show as the entry
    /// has it, which AniList takes the titles from; `from` is the split
    /// the entry's seasons are in, `None` for the provider's own
    /// (`split::of_episodes`). Never asked by the daily check.
    fn season_episodes(
        &self,
        _source: &str,
        _season: u32,
        _tmdb: Option<&str>,
        _from: Option<&str>,
    ) -> Reply<Option<Vec<Episode>>> {
        Ok(None)
    }

    /// The series the title with `source` belongs to, with every part in
    /// the series' own order, or `None` when the provider knows none.
    /// `name` is the series name the entry carries, for a provider that
    /// lists parts by name.
    /// The later parts of the seasons of the series `source` that are
    /// still to come on `today`; none for a source that has no parts.
    fn season_parts(&self, _source: &str, _today: Date) -> Reply<Vec<ComingSeasonPart>> {
        Ok(Vec::new())
    }

    /// Whether `from` (an entry's `seasons_from`) names this source's own
    /// season list, or is `None`: the only split the later parts of a
    /// season are numbered in.
    fn is_own_split(&self, from: Option<&str>) -> bool {
        from.is_none()
    }

    fn series_parts(&self, _source: &str, _name: Option<&str>) -> Reply<Option<SeriesParts>> {
        Ok(None)
    }

    /// How far along the title is that a list gives no date for, and for
    /// a game whether it is for `platform`. `None` when this source
    /// cannot say.
    fn announced(
        &self,
        _source: &str,
        _platform: Option<&str>,
    ) -> Reply<Option<announced::Announced>> {
        Ok(None)
    }

    /// A cover image for an entry with `source`, sized for the cache.
    fn cover_url(&self, source: &str, media: MediaType) -> Reply<Option<String>>;

    /// Matches to take a cover from for an entry titled `title`, each with
    /// a cover. Defaults to a search for the title.
    fn cover_choices(&self, title: &str, media: MediaType, _creator: Option<&str>) -> Reply<Hits> {
        self.search(title, media, 20)
    }

    /// The image of a cover picked in `cover_choices`, by its
    /// [`Match::cover_from`] id, sized for the cache.
    fn picked_cover_url(&self, id: &str, media: MediaType) -> Reply<Option<String>> {
        self.cover_url(id, media)
    }

    /// Whether this is the music source, with track lists and artist
    /// photos.
    fn is_music(&self) -> bool {
        false
    }

    /// The tracks of the album with lookup id `album_source`, in order.
    fn album_tracks(&self, _album_source: &str) -> Reply<Vec<TrackInfo>> {
        Ok(Vec::new())
    }

    /// The albums the catalog lists under `title`, by `artist` or, with
    /// none, by many (a compilation), each with its number of tracks when
    /// the catalog says: what `album_match` picks a suggestion from (the
    /// music source only). Hits of other titles may be among them.
    fn albums_titled(
        &self,
        _title: &str,
        _artist: Option<&str>,
    ) -> Reply<Vec<(Match, Option<u32>)>> {
        Ok(Vec::new())
    }

    /// A page of a music list (the music source only): `limit` matches
    /// at most, and on a search's first page the matching artists.
    fn music_page(&self, _request: &MusicRequest, _limit: usize) -> Reply<MusicPage> {
        Err(Failure::other("this source lists no music"))
    }

    /// When the album with lookup id `album_source` came out, for a
    /// search row that has no date (the music source only).
    fn album_released(&self, _album_source: &str) -> Reply<Option<Released>> {
        Ok(None)
    }

    /// What kind of record the album with lookup id `album_source` is,
    /// for a search row that does not say (the music source only).
    fn album_record(&self, _album_source: &str) -> Reply<Option<Record>> {
        Ok(None)
    }

    /// Whether this is the second music catalog, whose `music_page`
    /// answers the Add dialog's extended search.
    fn is_second_catalog(&self) -> bool {
        false
    }

    /// A photo of the artist called `name`, or `None` when the source has
    /// no artist of exactly that name.
    fn artist_photo_url(&self, _name: &str) -> Reply<Option<String>> {
        Ok(None)
    }

    /// The kinds of creator this source follows for Discover.
    fn creator_kinds(&self) -> &'static [FollowKind] {
        &[]
    }

    /// The creator named `name`: kept with the record, so this is asked
    /// once and again only every ninety days.
    fn find_creator(&self, _kind: FollowKind, _name: &str) -> Reply<Option<CreatorMatch>> {
        Ok(None)
    }

    /// The releases of the creator `provider_id` (from `find_creator`)
    /// that are ahead on `today` or came out within the last
    /// [`RECENT_DAYS`].
    fn creator_releases(
        &self,
        _provider_id: &str,
        _kind: FollowKind,
        _today: Date,
    ) -> Reply<Vec<Match>> {
        Ok(Vec::new())
    }

    /// The work's edition in `languages`; `None` when this source cannot
    /// say.
    fn edition_release(
        &self,
        _source: &str,
        _languages: &[String],
    ) -> Reply<Option<EditionRelease>> {
        Ok(None)
    }

    /// The provider's own record under `source`, as it answers, for
    /// `link_check`, which reads from it whether the id still exists and
    /// what it shows. An id the provider does not have is what the
    /// provider says: a failure with the status 404, or an answer
    /// without the record. The cover, sized for the cache, is under
    /// [`RAW_COVER`].
    fn raw_record(&self, _source: &str) -> Reply<Value> {
        Err(Failure::new(
            FailureKind::NotConfigured,
            "this source shows no records",
        ))
    }

    /// What the provider lists for the title another catalog knows as
    /// `external` ("imdb:tt11280740", "mal:52991"), as it answers;
    /// null from a source that does not go by those.
    fn raw_by(&self, _external: &str, _media: MediaType) -> Reply<Value> {
        Ok(Value::Null)
    }

    /// The game with this id as the lookup has it now, with its dates per
    /// platform; `None` from a source without games.
    fn game(&self, _source: &str) -> Reply<Option<Match>> {
        Ok(None)
    }

    /// A movie's dates by kind (in cinemas, digital), either of which
    /// may be unknown; `None` when this source cannot say.
    fn movie_dates(&self, _source: &str) -> Reply<Option<MovieDates>> {
        Ok(None)
    }

    /// The public's score for the title `ask` names, from this source or
    /// the one that stands in for it (`public_rating`): by the entry's
    /// lookup id, else by a search that finds the very title. `None` when
    /// the source has no such title or no rating for it; a failure only
    /// when it could not say.
    fn public_rating(&self, _ask: &Ask) -> Reply<Option<PublicRating>> {
        Ok(None)
    }

    /// Which of `names` are no longer active, with why, for a source that
    /// knows; `None` from the others.
    fn inactive_of(
        &self,
        _kind: FollowKind,
        _names: &[String],
    ) -> Reply<Option<HashMap<String, String>>> {
        Ok(None)
    }
}

/// `reply` with a 404 read as "the provider has no such thing".
pub(crate) fn none_if_missing<T>(reply: Reply<T>) -> Reply<Option<T>> {
    match reply {
        Ok(value) => Ok(Some(value)),
        Err(failure) if failure.status == Some(404) => Ok(None),
        Err(failure) => Err(failure),
    }
}

/// What a search came back with: the matches, and which asks failed.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SearchResult {
    pub matches: Vec<Match>,
    /// One per ask (a source and a type) that failed.
    pub failures: Vec<FailureKind>,
    /// How many providers were asked: one per configured source, and one
    /// more for each that answered only in part. Zero means none is set
    /// up for the type.
    pub asked: usize,
    /// False while some sources have not answered yet.
    pub complete: bool,
}

impl SearchResult {
    pub fn not_configured(&self) -> bool {
        self.asked == 0
    }

    /// Every source asked failed: offline when all were, rate limited when
    /// any was, else other.
    pub fn all_failed(&self) -> Option<FailureKind> {
        if self.asked == 0 || self.failures.len() < self.asked {
            return None;
        }
        if self.failures.iter().all(|f| *f == FailureKind::Offline) {
            return Some(FailureKind::Offline);
        }
        if self.failures.contains(&FailureKind::RateLimited) {
            return Some(FailureKind::RateLimited);
        }
        Some(FailureKind::Other)
    }

    pub fn partly_failed(&self) -> bool {
        !self.failures.is_empty() && self.all_failed().is_none()
    }

    /// The state the lookup pane shows for this answer.
    pub fn state(&self) -> LookupState {
        if !self.complete && self.matches.is_empty() {
            return LookupState::Loading;
        }
        if self.not_configured() {
            return LookupState::NotSetUp;
        }
        match self.all_failed() {
            Some(FailureKind::Offline) => LookupState::Offline,
            Some(_) => LookupState::Failed,
            None if self.partly_failed() && self.matches.is_empty() => LookupState::PartialNone,
            None if self.partly_failed() => LookupState::Partial,
            None => LookupState::Results,
        }
    }
}

/// What the lookup pane shows. `LIBRI_LOOKUP` forces one for a look:
/// "loading", "offline", "not-set-up", "failed", "partial",
/// "partial-none".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LookupState {
    #[default]
    Results,
    Loading,
    Offline,
    NotSetUp,
    /// Every source failed for another reason than being offline.
    Failed,
    /// Some sources failed; the rows are what the others found.
    Partial,
    /// Some sources failed and the others found nothing.
    PartialNone,
}

impl LookupState {
    pub fn from_env(value: &str) -> Option<LookupState> {
        Some(match value {
            "results" => LookupState::Results,
            "loading" => LookupState::Loading,
            "offline" => LookupState::Offline,
            "not-set-up" => LookupState::NotSetUp,
            "failed" => LookupState::Failed,
            "partial" => LookupState::Partial,
            "partial-none" => LookupState::PartialNone,
            _ => return None,
        })
    }

    /// Whether the pane shows rows in this state.
    pub fn shows_rows(self) -> bool {
        matches!(self, LookupState::Results | LookupState::Partial)
    }
}

/// How many matches one type gets, and how many each type gets on a
/// search across every type.
pub const CAP_ONE_TYPE: usize = 10;
/// How many complete answers are remembered for the session.
const CACHE_SIZE: usize = 50;

/// Asks the right sources for a query and merges their answers. A
/// complete answer with no failures is remembered for the session, so
/// switching the type chips back and forth costs nothing.
pub struct Service {
    sources: Vec<Arc<dyn Source>>,
    cache: Mutex<Vec<(String, SearchResult)>>,
    /// The music pages answered this session, so switching between albums
    /// and songs, or going back from an artist, asks nothing again.
    music_cache: Mutex<Vec<(MusicRequest, MusicPage)>>,
    /// The fake answers at once and never touches the network, so the
    /// app asks it on the spot instead of from a task.
    instant: bool,
}

impl std::fmt::Debug for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Service")
            .field(
                "sources",
                &self.sources.iter().map(|s| s.id()).collect::<Vec<_>>(),
            )
            .field("instant", &self.instant)
            .finish()
    }
}

impl Service {
    /// The real providers, with the keys this run has and the files under
    /// `cache` (the IGDB token and platform list, the anime links).
    pub fn real(keys: &Keys, cache: Option<&std::path::Path>) -> Service {
        let tmdb = Arc::new(tmdb::Tmdb::new(&keys.tmdb_read_token));
        let sources: Vec<Arc<dyn Source>> = vec![
            Arc::new(igdb::Igdb::new(
                &keys.igdb_client_id,
                &keys.igdb_client_secret,
                cache,
            )),
            tmdb.clone(),
            Arc::new(anilist::AniList::new(Some(tmdb), cache)),
            Arc::new(books::Books::new(&keys.google_books_key)),
            Arc::new(deezer::Deezer::new()),
            Arc::new(apple_music::AppleMusic::new()),
        ];
        Service::with(sources, false)
    }

    /// The fixture catalog, for the tests and the mock runs.
    pub fn fake() -> Service {
        Service::with(vec![Arc::new(fake::Fake)], true)
    }

    pub fn with(sources: Vec<Arc<dyn Source>>, instant: bool) -> Service {
        Service {
            sources,
            cache: Mutex::new(Vec::new()),
            music_cache: Mutex::new(Vec::new()),
            instant,
        }
    }

    /// Whether the sources answer at once, without the network.
    pub fn is_instant(&self) -> bool {
        self.instant
    }

    pub fn sources(&self) -> &[Arc<dyn Source>] {
        &self.sources
    }

    /// The configured sources for `media`.
    pub fn sources_for(&self, media: MediaType) -> Vec<&dyn Source> {
        self.sources
            .iter()
            .map(|s| s.as_ref())
            .filter(|s| s.is_configured() && s.types().contains(&media))
            .collect()
    }

    /// The source that issued `id` ("tmdb:movie:603").
    pub fn source_of(&self, id: &str) -> Option<&dyn Source> {
        self.sources
            .iter()
            .map(|s| s.as_ref())
            .find(|s| s.issued(id))
    }

    /// A title's public rating (`public_rating`): the type's preferred
    /// source first, and the next only when that one has no such title or
    /// no rating for it. TMDB comes first for an anime. A source that
    /// could not say ends the ask, so a fallback never answers for a
    /// source that was merely out of reach.
    pub fn public_rating(&self, ask: &Ask) -> Reply<Option<PublicRating>> {
        let mut sources: Vec<&dyn Source> = Vec::new();
        if ask.media == MediaType::Anime
            && let Some(tmdb) = self.source_of("tmdb:tv:0").filter(|s| s.is_configured())
        {
            sources.push(tmdb);
        }
        for source in self.sources_for(ask.media) {
            if !sources.iter().any(|known| known.id() == source.id()) {
                sources.push(source);
            }
        }
        for source in sources {
            if let Some(rating) = source.public_rating(ask)? {
                return Ok(Some(rating));
            }
        }
        Ok(None)
    }

    /// The music source, when one is configured.
    pub fn music(&self) -> Option<&dyn Source> {
        self.sources
            .iter()
            .map(|s| s.as_ref())
            .find(|s| s.is_configured() && s.is_music())
    }

    /// The key a search is remembered under.
    pub fn key(query: &str, media: MediaType, platform: Option<&GamePlatform>) -> String {
        format!(
            "{}|{}|{}",
            media.key(),
            platform
                .map(|p| format!("{}:{}", p.id, p.name))
                .unwrap_or_default(),
            query.trim().to_lowercase()
        )
    }

    /// A remembered complete answer.
    pub fn cached(&self, key: &str) -> Option<SearchResult> {
        let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.iter().find(|(k, _)| k == key).map(|(_, r)| r.clone())
    }

    fn remember(&self, key: &str, result: &SearchResult) {
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.retain(|(k, _)| k != key);
        cache.push((key.to_owned(), result.clone()));
        while cache.len() > CACHE_SIZE {
            cache.remove(0);
        }
    }

    /// The last of `search_steps`.
    pub fn search(
        &self,
        query: &str,
        media: MediaType,
        platform: Option<&GamePlatform>,
    ) -> SearchResult {
        let mut last = SearchResult::default();
        self.search_steps(query, media, platform, &mut |result| last = result);
        last
    }

    /// The matches as the sources answer: `step` gets a result each time
    /// one answers (or answers in part), marked complete on the last. Only
    /// a complete result with no failures is remembered. `platform` counts
    /// for games.
    pub fn search_steps(
        &self,
        query: &str,
        media: MediaType,
        platform: Option<&GamePlatform>,
        step: &mut dyn FnMut(SearchResult),
    ) {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            step(SearchResult {
                complete: true,
                ..SearchResult::default()
            });
            return;
        }
        let platform = if media == MediaType::Games {
            platform
        } else {
            None
        };
        let key = Service::key(trimmed, media, platform);
        if let Some(cached) = self.cached(&key) {
            step(cached);
            return;
        }
        let asks = self.sources_for(media);
        if asks.is_empty() {
            step(SearchResult {
                complete: true,
                ..SearchResult::default()
            });
            return;
        }

        enum Answer {
            Partial(Vec<Match>),
            Done(Reply<Hits>),
        }
        let (tx, rx) = std::sync::mpsc::channel::<(usize, Answer)>();
        std::thread::scope(|scope| {
            for (i, source) in asks.iter().enumerate() {
                let tx = tx.clone();
                scope.spawn(move || {
                    let mut partial = |matches: Vec<Match>| {
                        let _ = tx.send((i, Answer::Partial(matches)));
                    };
                    let done = match platform {
                        Some(platform) => {
                            source.search_on_platform(trimmed, platform, CAP_ONE_TYPE)
                        }
                        None => source.search_steps(trimmed, media, CAP_ONE_TYPE, &mut partial),
                    };
                    let _ = tx.send((i, Answer::Done(done)));
                });
            }
            drop(tx);
            // The latest answer of each ask, and how many gave their last.
            let mut answers: Vec<Option<Answer>> = (0..asks.len()).map(|_| None).collect();
            let mut pending = asks.len();
            for (i, answer) in rx {
                if matches!(answer, Answer::Done(_)) {
                    pending -= 1;
                }
                answers[i] = Some(answer);
                let mut result = SearchResult {
                    complete: pending == 0,
                    asked: asks.len(),
                    ..SearchResult::default()
                };
                for answer in answers.iter().flatten() {
                    match answer {
                        Answer::Partial(matches) => result
                            .matches
                            .extend(matches.iter().take(CAP_ONE_TYPE).cloned()),
                        Answer::Done(Ok(hits)) => {
                            result
                                .matches
                                .extend(hits.matches.iter().take(CAP_ONE_TYPE).cloned());
                            if let Some(failure) = &hits.failure {
                                result.failures.push(failure.kind);
                                result.asked += 1;
                            }
                        }
                        Answer::Done(Err(failure)) => result.failures.push(failure.kind),
                    }
                }
                if result.complete && result.failures.is_empty() {
                    self.remember(&key, &result);
                }
                step(result);
            }
        });
    }

    /// Covers to pick from for an entry titled `title`: each configured
    /// source for `media` in turn, only matches with a cover and one of
    /// each image. Nothing is remembered.
    pub fn cover_choices(
        &self,
        title: &str,
        media: MediaType,
        creator: Option<&str>,
    ) -> SearchResult {
        let trimmed = title.trim();
        let mut result = SearchResult {
            complete: true,
            ..SearchResult::default()
        };
        if trimmed.is_empty() {
            return result;
        }
        let asked = self.sources_for(media);
        result.asked = asked.len();
        let mut seen: Vec<String> = Vec::new();
        let mut add = |matches: Vec<Match>, result: &mut SearchResult| {
            for found in matches {
                let Some(url) = found.cache_cover_url() else {
                    continue;
                };
                if seen.iter().any(|s| s == url) {
                    continue;
                }
                seen.push(url.to_owned());
                result.matches.push(found);
            }
        };
        for source in asked {
            match source.cover_choices(trimmed, media, creator) {
                Ok(hits) => {
                    if let Some(failure) = &hits.failure {
                        result.failures.push(failure.kind);
                        result.asked += 1;
                    }
                    add(hits.matches, &mut result);
                }
                Err(failure) => result.failures.push(failure.kind),
            }
        }
        result
    }

    /// A remembered page of a music list.
    pub fn cached_music(&self, request: &MusicRequest) -> Option<MusicPage> {
        let cache = self.music_cache.lock().unwrap_or_else(|e| e.into_inner());
        cache
            .iter()
            .find(|(r, _)| r == request)
            .map(|(_, page)| page.clone())
    }

    /// The catalog a music list is read from: the music source, or the
    /// second catalog for the extended search.
    fn catalog(&self, catalog: Catalog) -> Option<&dyn Source> {
        match catalog {
            Catalog::Standard => self.music(),
            Catalog::Extended => self
                .sources
                .iter()
                .find(|s| s.is_second_catalog() && s.is_configured())
                .map(|s| s.as_ref()),
        }
    }

    /// A page of a music list from its catalog, remembered for the
    /// session (a failure is not, so it can be tried again); "not set up"
    /// when there is no such catalog.
    pub fn music_page(&self, request: &MusicRequest) -> Reply<MusicPage> {
        if let Some(page) = self.cached_music(request) {
            return Ok(page);
        }
        let Some(source) = self.catalog(request.catalog) else {
            return Err(Failure::new(
                FailureKind::NotConfigured,
                "no music source is set up",
            ));
        };
        let page = source.music_page(request, MUSIC_PAGE)?;
        let mut cache = self.music_cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.retain(|(r, _)| r != request);
        cache.push((request.clone(), page.clone()));
        while cache.len() > CACHE_SIZE * 4 {
            cache.remove(0);
        }
        Ok(page)
    }

    /// When the album with `album_source` came out, from its source.
    pub fn album_released(&self, album_source: &str) -> Reply<Option<Released>> {
        match self.source_of(album_source) {
            Some(source) => source.album_released(album_source),
            None => Ok(None),
        }
    }

    /// When the album came out and what kind of record it is, from its
    /// source: what a search row's album is asked after the rows.
    pub fn album_facts(&self, album_source: &str) -> Reply<(Option<Released>, Option<Record>)> {
        match self.source_of(album_source) {
            Some(source) => Ok((
                source.album_released(album_source)?,
                source.album_record(album_source)?,
            )),
            None => Ok((None, None)),
        }
    }

    /// The platforms games can be narrowed to: the first configured game
    /// source's. Empty when none is set up.
    pub fn platforms(&self) -> Reply<Vec<GamePlatform>> {
        for source in self.sources_for(MediaType::Games) {
            let platforms = source.platforms()?;
            if !platforms.is_empty() {
                return Ok(platforms);
            }
        }
        Ok(Vec::new())
    }
}

/// The cover viewer's sharper copies of a cached cover, best first: the
/// same image at a larger size, made by rewriting the size in `url`, so
/// no lookup is asked. None for a cover already at its provider's largest
/// (AniList's `extraLarge`, Open Library's `-L`) or from elsewhere.
pub fn viewer_urls(url: &str) -> Vec<String> {
    tmdb::Tmdb::viewer_urls(url)
        .or_else(|| igdb::Igdb::viewer_urls(url))
        .or_else(|| deezer::Deezer::viewer_urls(url))
        .or_else(|| books::ITunes::viewer_urls(url))
        .unwrap_or_default()
}

/// How wide, in pixels, the largest version of the cover at `url` is
/// that the app would show (the viewer's sharper copy, else `url`
/// itself), read from the address alone: nothing is downloaded. `None`
/// when the address says nothing (one of the owner's own files, a server
/// that is not known).
///
/// Exact where the size is in the address: a TMDB poster's width, a
/// Deezer cover's side, and Apple's box (a book's width taken as two
/// thirds of the box, its shape being unknown). A typical size where the
/// source names a size without a width: IGDB's `t_1080p` as 810 (a 3:4
/// cover), AniList's large cover as 460, Open Library's `-L` as 500 and
/// Google Books' medium as 575. The phone has the same rule
/// (`largestCoverWidth`), with its own larger copies.
pub fn largest_cover_width(url: &str, square: bool) -> Option<u32> {
    let larger = viewer_urls(url);
    let url = larger.first().map_or(url, String::as_str);
    let (host, path) = url.split_once("://")?.1.split_once('/')?;
    let segments: Vec<&str> = path.split('/').collect();
    let last = segments.last().copied().unwrap_or_default();
    // "780" of "w780", "1000" of "1000x1000-000000-80-0-0.jpg".
    let leading = |text: &str| -> Option<u32> {
        let digits = text
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(text.len());
        text[..digits].parse().ok()
    };
    if host == "image.tmdb.org" {
        return segments.iter().find_map(|s| leading(s.strip_prefix('w')?));
    }
    if host == "images.igdb.com" {
        return segments.iter().find_map(|size| match *size {
            "t_cover_small" => Some(90),
            "t_cover_small_2x" => Some(180),
            "t_cover_big" => Some(264),
            "t_cover_big_2x" => Some(528),
            "t_720p" => Some(540),
            "t_1080p" => Some(810),
            _ => None,
        });
    }
    if host.ends_with("dzcdn.net") {
        return leading(last).filter(|_| last.contains('x'));
    }
    if host.ends_with("mzstatic.com") {
        let side = leading(last).filter(|_| last.contains('x'))?;
        return Some(if square { side } else { side * 2 / 3 });
    }
    if host.ends_with("anilist.co") {
        return segments.iter().find_map(|size| match *size {
            "small" => Some(100),
            "medium" => Some(230),
            "large" => Some(460),
            _ => None,
        });
    }
    if host == "covers.openlibrary.org" {
        let size = last.strip_suffix(".jpg")?;
        return [("-S", 40), ("-M", 180), ("-L", 500)]
            .into_iter()
            .find_map(|(end, width)| size.ends_with(end).then_some(width));
    }
    if host.starts_with("books.google.") {
        return (url.contains("?zoom=3") || url.contains("&zoom=3")).then_some(575);
    }
    None
}

/// How much wider the widest cover must be than another on offer to be
/// called the sharpest: a quarter.
const SHARPEST_MARGIN: f32 = 1.25;

/// Which of the choices with these `widths` (none: unknown) Pick a cover
/// captions "Sharpest": the widest, when it is at least a quarter wider
/// than another choice on offer, and every one of them when several are
/// equally wide. None when all are about the same, or fewer than two
/// widths are known.
pub fn sharpest(widths: &[Option<u32>]) -> Vec<bool> {
    let known = || widths.iter().flatten().copied();
    let (Some(widest), Some(narrowest)) = (known().max(), known().min()) else {
        return vec![false; widths.len()];
    };
    let clear = known().count() >= 2 && widest as f32 >= narrowest as f32 * SHARPEST_MARGIN;
    widths
        .iter()
        .map(|width| clear && *width == Some(widest))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::public_rating::Provider;

    /// A source that only answers for a public rating.
    struct Rated {
        id: &'static str,
        types: &'static [MediaType],
        answer: Reply<Option<PublicRating>>,
    }

    impl Source for Rated {
        fn id(&self) -> &'static str {
            self.id
        }

        fn name(&self) -> &'static str {
            self.id
        }

        fn types(&self) -> &'static [MediaType] {
            self.types
        }

        fn search(&self, _: &str, _: MediaType, _: usize) -> Reply<Hits> {
            Ok(Hits::of(Vec::new()))
        }

        fn match_title(
            &self,
            _: &str,
            _: MediaType,
            _: Option<u16>,
            _: Option<&str>,
        ) -> Reply<Option<Match>> {
            Ok(None)
        }

        fn cover_url(&self, _: &str, _: MediaType) -> Reply<Option<String>> {
            Ok(None)
        }

        fn public_rating(&self, _: &Ask) -> Reply<Option<PublicRating>> {
            self.answer.clone()
        }
    }

    fn anime_service(tmdb: Reply<Option<PublicRating>>) -> Service {
        // AniList is listed first, as in the real service: TMDB is still
        // asked first about an anime.
        Service::with(
            vec![
                Arc::new(Rated {
                    id: "anilist",
                    types: &[MediaType::Anime],
                    answer: Ok(PublicRating::new(Provider::AniList, 8.6)),
                }),
                Arc::new(Rated {
                    id: "tmdb",
                    types: &[MediaType::Movies, MediaType::Shows],
                    answer: tmdb,
                }),
            ],
            true,
        )
    }

    fn anime() -> Ask {
        Ask {
            id: "anime/frieren".into(),
            media: MediaType::Anime,
            movie: false,
            title: "Frieren".into(),
            year: Some(2023),
            creator: None,
            source: Some("anilist:154587".into()),
            tmdb: Some("tmdb:tv:209867".into()),
        }
    }

    #[test]
    fn an_animes_rating_is_tmdbs_and_anilists_only_when_tmdb_has_none() {
        let tmdb = PublicRating::new(Provider::Tmdb, 8.8);
        assert_eq!(anime_service(Ok(tmdb)).public_rating(&anime()), Ok(tmdb));
        assert_eq!(
            anime_service(Ok(None)).public_rating(&anime()),
            Ok(PublicRating::new(Provider::AniList, 8.6))
        );
        // TMDB out of reach is no reason to show AniList's instead.
        let offline = Failure::new(FailureKind::Offline, "no network");
        assert_eq!(
            anime_service(Err(offline.clone())).public_rating(&anime()),
            Err(offline)
        );
    }

    #[test]
    fn the_fake_rates_every_type_but_music_from_its_preferred_source() {
        let service = Service::fake();
        let ask = |media| Ask {
            media,
            source: None,
            tmdb: None,
            ..anime()
        };
        let provider = |media| {
            service
                .public_rating(&ask(media))
                .unwrap()
                .map(|r| r.provider)
        };
        assert_eq!(provider(MediaType::Movies), Some(Provider::Tmdb));
        assert_eq!(provider(MediaType::Shows), Some(Provider::Tmdb));
        assert_eq!(provider(MediaType::Anime), Some(Provider::Tmdb));
        assert_eq!(provider(MediaType::Games), Some(Provider::Igdb));
        assert_eq!(provider(MediaType::Books), Some(Provider::AppleBooks));
        assert_eq!(provider(MediaType::Music), None);
    }

    #[test]
    fn the_sharpest_choice_is_clearly_the_widest() {
        let width = |url: &str| largest_cover_width(url, false);
        // The viewer's larger copy counts, not the list's image.
        assert_eq!(width("https://image.tmdb.org/t/p/w342/abc.jpg"), Some(780));
        assert_eq!(width("https://image.tmdb.org/t/p/original/abc.jpg"), None);
        assert_eq!(
            width("https://images.igdb.com/igdb/image/upload/t_cover_big/co1.jpg"),
            Some(810)
        );
        let deezer = "https://cdn-images.dzcdn.net/images/cover/h/500x500-000000-80-0-0.jpg";
        assert_eq!(largest_cover_width(deezer, true), Some(1000));
        // Apple's box: an album fills it, a book is taken as 2:3 in it.
        let apple = "https://is1-ssl.mzstatic.com/image/thumb/x/600x600bb.jpg";
        assert_eq!(largest_cover_width(apple, true), Some(1200));
        assert_eq!(width(apple), Some(800));
        assert_eq!(
            width("https://s4.anilist.co/file/anilistcdn/media/anime/cover/large/bx1.jpg"),
            Some(460)
        );
        assert_eq!(
            width("https://covers.openlibrary.org/b/id/1-L.jpg"),
            Some(500)
        );
        assert_eq!(
            width("https://covers.openlibrary.org/b/id/1-M.jpg"),
            Some(180)
        );
        assert_eq!(
            width("https://books.google.com/books/content?id=x&printsec=frontcover&zoom=3"),
            Some(575)
        );
        assert_eq!(
            width("https://books.google.com/books/content?id=x&zoom=1"),
            None
        );
        assert_eq!(width("repo:movies/the-mummy-1999.jpg"), None);
        assert_eq!(width("https://example.com/800x800.jpg"), None);

        // At least a quarter wider than another choice on offer.
        assert_eq!(sharpest(&[Some(500), Some(800)]), [false, true]);
        assert_eq!(sharpest(&[Some(800), Some(640)]), [true, false]);
        // A tie for the widest gives it to each.
        assert_eq!(
            sharpest(&[Some(800), Some(500), Some(800)]),
            [true, false, true]
        );
        // All about the same: none.
        assert_eq!(sharpest(&[Some(780), Some(800)]), [false, false]);
        assert_eq!(sharpest(&[Some(800), Some(800)]), [false, false]);
        // An unknown width is left out, and one known width is no
        // comparison.
        assert_eq!(
            sharpest(&[Some(800), None, Some(500)]),
            [true, false, false]
        );
        assert_eq!(sharpest(&[Some(800), None]), [false, false]);
        assert!(sharpest(&[]).is_empty());
    }

    #[test]
    fn the_viewer_asks_for_each_providers_larger_copy() {
        assert_eq!(
            viewer_urls("https://image.tmdb.org/t/p/w342/abc.jpg"),
            ["https://image.tmdb.org/t/p/w780/abc.jpg"]
        );
        assert!(viewer_urls("https://image.tmdb.org/t/p/w780/abc.jpg").is_empty());
        assert_eq!(
            viewer_urls("https://images.igdb.com/igdb/image/upload/t_cover_big/co1.jpg"),
            [
                "https://images.igdb.com/igdb/image/upload/t_1080p/co1.jpg",
                "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/co1.jpg",
            ]
        );
        assert_eq!(
            viewer_urls("https://images.igdb.com/igdb/image/upload/t_cover_big_2x/co1.jpg"),
            ["https://images.igdb.com/igdb/image/upload/t_1080p/co1.jpg"]
        );
        assert_eq!(
            viewer_urls("https://cdn-images.dzcdn.net/images/cover/h/500x500-000000-80-0-0.jpg"),
            ["https://cdn-images.dzcdn.net/images/cover/h/1000x1000-000000-80-0-0.jpg"]
        );
        assert_eq!(
            viewer_urls("https://is1-ssl.mzstatic.com/image/thumb/x/600x600bb.jpg"),
            ["https://is1-ssl.mzstatic.com/image/thumb/x/1200x1200bb.jpg"]
        );
        // Already the largest, or from a provider without a larger size.
        assert!(viewer_urls("https://covers.openlibrary.org/b/id/1-L.jpg").is_empty());
        assert!(viewer_urls("https://s4.anilist.co/file/anilistcdn/media/x.jpg").is_empty());
    }

    /// A source that answers as told, for the service's rules.
    struct Scripted {
        id: &'static str,
        types: &'static [MediaType],
        configured: bool,
        answer: Reply<Hits>,
    }

    impl Source for Scripted {
        fn id(&self) -> &'static str {
            self.id
        }
        fn name(&self) -> &'static str {
            self.id
        }
        fn types(&self) -> &'static [MediaType] {
            self.types
        }
        fn is_configured(&self) -> bool {
            self.configured
        }
        fn search(&self, _: &str, _: MediaType, _: usize) -> Reply<Hits> {
            self.answer.clone()
        }
        fn match_title(
            &self,
            _: &str,
            _: MediaType,
            _: Option<u16>,
            _: Option<&str>,
        ) -> Reply<Option<Match>> {
            Ok(None)
        }
        fn cover_url(&self, _: &str, _: MediaType) -> Reply<Option<String>> {
            Ok(None)
        }
    }

    fn hit(title: &str) -> Match {
        Match::new(MediaType::Books, title, format!("x:{title}"))
    }

    #[test]
    fn a_search_merges_the_sources_and_counts_their_failures() {
        let service = Service::with(
            vec![
                Arc::new(Scripted {
                    id: "a",
                    types: &[MediaType::Books],
                    configured: true,
                    answer: Ok(Hits {
                        matches: vec![hit("One")],
                        failure: Some(Failure::new(FailureKind::Offline, "")),
                    }),
                }),
                Arc::new(Scripted {
                    id: "b",
                    types: &[MediaType::Books],
                    configured: true,
                    answer: Err(Failure::new(FailureKind::RateLimited, "")),
                }),
                Arc::new(Scripted {
                    id: "c",
                    types: &[MediaType::Games],
                    configured: false,
                    answer: Ok(Hits::default()),
                }),
            ],
            true,
        );
        let result = service.search("one", MediaType::Books, None);
        assert_eq!(result.matches.len(), 1);
        assert_eq!(result.asked, 3, "two sources, one answered in part");
        assert_eq!(result.failures.len(), 2);
        assert!(result.complete);
        assert_eq!(result.state(), LookupState::Partial);
        assert!(
            service
                .cached(&Service::key("one", MediaType::Books, None))
                .is_none()
        );

        let games = service.search("one", MediaType::Games, None);
        assert_eq!(games.state(), LookupState::NotSetUp);
        let empty = service.search("  ", MediaType::Books, None);
        assert!(empty.complete && empty.matches.is_empty());
    }

    #[test]
    fn a_complete_answer_without_failures_is_remembered() {
        let service = Service::with(
            vec![Arc::new(Scripted {
                id: "a",
                types: &[MediaType::Books],
                configured: true,
                answer: Ok(Hits::of(vec![hit("One"), hit("Two")])),
            })],
            true,
        );
        let result = service.search("One ", MediaType::Books, None);
        assert_eq!(result.matches.len(), 2);
        assert_eq!(result.state(), LookupState::Results);
        assert!(
            service
                .cached(&Service::key("one", MediaType::Books, None))
                .is_some()
        );
    }

    #[test]
    fn the_states_follow_the_phones_rules() {
        let failed = |failures: Vec<FailureKind>, matches: usize| SearchResult {
            matches: (0..matches).map(|i| hit(&i.to_string())).collect(),
            failures,
            asked: 2,
            complete: true,
        };
        assert_eq!(
            failed(vec![FailureKind::Offline, FailureKind::Offline], 0).state(),
            LookupState::Offline
        );
        assert_eq!(
            failed(vec![FailureKind::Offline, FailureKind::Other], 0).state(),
            LookupState::Failed
        );
        assert_eq!(
            failed(vec![FailureKind::Offline], 0).state(),
            LookupState::PartialNone
        );
        assert_eq!(failed(vec![], 0).state(), LookupState::Results);
        let loading = SearchResult {
            asked: 1,
            complete: false,
            ..SearchResult::default()
        };
        assert_eq!(loading.state(), LookupState::Loading);
        assert_eq!(LookupState::from_env("failed"), Some(LookupState::Failed));
        assert_eq!(LookupState::from_env("nope"), None);
        assert_eq!(Match::provider_of("tmdb:movie:603"), "tmdb");
    }
}
