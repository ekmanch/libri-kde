//! Discover: titles not in the library that the daily check finds for
//! things that are (decided 2026-11-07; the phone's DESIGN.md 10c has the
//! checks it follows): the next season of a show, the next part of a
//! followed series (a part Done or In progress), titles of other types
//! named after such a series (the phone's franchise check, 2026-11-29) that
//! something else than the name says are of it (`lookup::evidence`,
//! 2026-12-24), and new work by the creators in the library. Each item carries its type, title, an
//! optional sub ("Season 3"), the creator, its release as precise as the
//! provider has it, a "why" line, a description, the provider, the lookup
//! id and the follow it was found for.
//!
//! What is followed is `follows` over `settings.json` (`shared`): the
//! follows come from the library, and the file holds the master switch
//! and what is unticked or ticked. One title found for several follows is
//! kept once per follow and drawn as one row with every reason
//! (`Found::reasons`); it shows while one of them is still followed, so
//! an unfollow takes its rows away at once and the next run drops them.
//!
//! The check runs as the phone's scheduler does (its DESIGN.md 10c,
//! `upcoming_scheduler.dart`): a little after the start, then on the
//! hour's timer until it has finished that day. What the owner is waiting
//! on is asked daily; everything else takes its turn in one of seven
//! weekly shares, by a stable hash of its id, and a first run asks all
//! seven. Check now asks all seven whatever was asked today. A creator's
//! provider id is kept for ninety days and a series' parts for a week, so
//! most of a run asks nothing twice. What was found stays until its
//! follow is asked again, and each item asked is written as it is done,
//! so a close, a Stop or a provider that refuses loses nothing and the
//! next run takes up where this one stopped. A provider offline or
//! refusing is left alone for the rest of the run; the others go on. All
//! of it is kept in `discover.json` under the cache folder, with the time
//! of the check and the providers asked, so the page shows at once and
//! the footer can say "Checked today 09:12 · TMDB, IGDB, Open Library,
//! Deezer".
//! Items already in the library (the same lookup id, a season the show
//! now has, or the same title) are left out when the page is drawn, so
//! an entry added on the phone drops its item on the next sync.
//! A season the library has that is still to come, dated or only
//! announced, and has no status is listed whether or not the check
//! recorded it (`State::list_library`, as the phone does): typed in by
//! hand, added by the phone, or lost with the cache, it is in sight here
//! until it is added. So is a title in the library whose release is ahead
//! under another status than Want (2026-12-23).
//!
//! What came out stays for a month, marked as out, so a title found late
//! is not missed (`upcoming::is_recently_out`, 2026-12-24).
//!
//! What has no date is listed last. A missing date alone does not make a
//! title announced: `lookup::announced` has the rule, by the stage the
//! provider gives.
//!
//! The seasons stage also records the later parts of an anime's seasons
//! that are still to come (`season_parts`, 2026-12-05; the phone's season
//! check does the same): they are not found titles but rows of the
//! library's own Coming soon, kept in `season_parts.json` beside
//! `discover.json` and handed back in the outcome.
//!
//! "Not interested" hides an item by its key (`upcoming.not_interested`
//! of `settings.json`: a lookup id, or `<show id>#<season>` for a
//! season), which syncs with the phone like the rest of that file.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::clock::Timestamp;
use crate::follows::{self, Creator, Kind as Follow};
use crate::lookup::announced::{self, Announced, Stage, Via};
use crate::lookup::evidence::{self, SeriesFacts, TitleFacts};
use crate::lookup::store::Stores;
use crate::lookup::{
    self, FailureKind, FollowKind, Match, Reply, SeriesPart, SeriesParts, Service, Source,
};
use crate::model::{
    Date, Entry, EntryStatus, Library, MediaType, Released, Season, Series, TagCategory,
    tag_display_name,
};
use crate::movie_dates::{self, MovieDates, Picked};
use crate::repo::Operation;
use crate::season_parts::{self, ComingPart};
use crate::shared::ReleaseDates;
use crate::shared::Settings;
use crate::storage;
use crate::upcoming;

/// Where an item came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    /// The next season of the show with this id.
    Season { show: String, number: u32 },
    /// The next part of a series in the library.
    Part { series: String },
    /// New work by a creator in the library.
    Creator,
    /// A title of another type named after a followed series: the show
    /// Blade Runner 2099 for the Blade Runner movies.
    Franchise { series: String },
    /// A title in the library, not set Want, whose release is still
    /// ahead: the entry's id. Read from the library, never recorded.
    Entry { id: String },
}

/// A follow that found a title: "Stephen King · Author".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    pub kind: Follow,
    pub id: String,
    pub name: String,
}

/// One title on its way that is not in the library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub media: MediaType,
    pub title: String,
    /// "Season 3".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    #[serde(default)]
    pub creator: Option<String>,
    #[serde(default)]
    pub released: Option<Released>,
    /// A movie's dates by kind, when the provider has them: `released`
    /// is the first, and Settings › Movies › Release dates picks which
    /// one the page shows (`Found::shown`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dates: Option<MovieDates>,
    /// The date the page lists a row by when it is not `released`: a
    /// movie's picked date (`State::list_by`). Never saved.
    #[serde(skip)]
    pub listed: Option<Released>,
    /// "Part of The Lord of the Rings · 2 in your library".
    pub why: String,
    #[serde(default)]
    pub description: String,
    /// What the hidden list goes by: the lookup id, or "<show id>#<n>"
    /// for a season.
    pub key: String,
    /// The lookup id of the title; a season's is its show's.
    pub source: String,
    /// The provider's name: "TMDB".
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    /// The day the check first listed it.
    pub found: Date,
    /// The follow it came from ("shows/shows/severance-2022",
    /// "authors/stephen-king", "series/movies/halo"): it stays until that
    /// one is asked again.
    #[serde(default)]
    pub owner: String,
    /// That follow's name, for the menu's "Unfollow Stephen King".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub owner_name: String,
    /// For a season: the id of the split it is numbered in, the one the
    /// show's seasons were in when it was found (`seasons_from`, else the
    /// split told from their shape). A season is only ever numbered in
    /// the entry's split, so one found before the show's split changed is
    /// stale (`Found::is_stale`) and is neither listed nor added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<String>,
    #[serde(flatten)]
    pub kind: Kind,
    /// Every follow the title was found for, on the row the page draws:
    /// the record keeps one item per follow, and the rows merge them.
    #[serde(skip)]
    pub reasons: Vec<Reason>,
    /// The `why` of each other item the row merges, where it says
    /// something else.
    #[serde(skip)]
    pub also: Vec<String>,
}

impl Found {
    /// "Severance · Season 3", or the title alone.
    pub fn full_title(&self) -> String {
        match &self.sub {
            Some(sub) => format!("{} · {sub}", self.title),
            None => self.title.clone(),
        }
    }

    /// The date the item goes by under the Release dates setting: a
    /// movie's picked date, anything else its own.
    pub fn shown(&self, setting: ReleaseDates) -> Option<Released> {
        movie_dates::shown_release(self.released, self.dates, setting)
    }

    /// The date the page lists the item by: `listed` when the Release
    /// dates setting picks another one than `released`.
    pub fn date(&self) -> Option<Released> {
        self.listed.or(self.released)
    }

    /// Whether the item is spoken for in `library`: its lookup id is on
    /// an entry, the show has the season by now, or an entry of the type
    /// is the same title (added by hand, or from another provider).
    pub fn in_library(&self, library: &Library) -> bool {
        self.in_owned(&Owned::of(library))
    }

    fn in_owned(&self, owned: &Owned<'_>) -> bool {
        match &self.kind {
            // A season the check added stays offered until it is set, or
            // while its show is Want (Coming soon's Library lists it).
            Kind::Season { show, number } => owned.library.entry(show).is_none_or(|e| {
                let mut seasons = e.season_list().iter();
                seasons
                    .find(|s| s.season == *number)
                    .is_some_and(|s| s.status.is_some() || e.status == EntryStatus::Want)
            }),
            Kind::Entry { id } => {
                (owned.library.entry(id)).is_none_or(|e| e.status == EntryStatus::Want)
            }
            Kind::Part { .. } | Kind::Creator | Kind::Franchise { .. } => {
                let title = (self.media, lookup::text::volume_key(&self.title));
                owned.held.sources.contains(self.source.as_str())
                    || (owned.held.titles.get(&title)).is_some_and(|entries| {
                        (entries.iter()).any(|e| is_same(self.media, &self.known(), e))
                    })
            }
        }
    }

    /// The entry the item is of, when that is in the library: a season's
    /// show, or the title itself.
    pub fn entry_id(&self) -> Option<&str> {
        match &self.kind {
            Kind::Season { show, .. } => Some(show),
            Kind::Entry { id } => Some(id),
            Kind::Part { .. } | Kind::Creator | Kind::Franchise { .. } => None,
        }
    }

    /// Whether a found season predates the split its show's seasons are
    /// in now (`splits` are the ones told from the seasons' shape, by
    /// entry id): numbered in another split, or before seasons were
    /// tagged with theirs, its number is not one of this show's. A show
    /// whose split nothing names keeps what was found for it.
    pub fn is_stale(&self, library: &Library, splits: &BTreeMap<String, String>) -> bool {
        let Kind::Season { show, .. } = &self.kind else {
            return false;
        };
        let Some(entry) = library.entry(show) else {
            return false;
        };
        let current = entry.seasons_from.as_ref().or_else(|| splits.get(show));
        match (&self.split, current) {
            (Some(found), Some(current)) => found != current,
            (None, Some(_)) => true,
            (_, None) => false,
        }
    }

    /// Why the row is here, a line for each way it was found: "In the
    /// Blade Runner series you follow · 2 in your library" over "Ridley
    /// Scott is in your library · 3 titles · Executive producer".
    pub fn why_lines(&self) -> String {
        let mut lines = vec![self.why.as_str()];
        lines.extend(self.also.iter().map(String::as_str));
        lines.join("\n")
    }

    fn is_franchise(&self) -> bool {
        matches!(self.kind, Kind::Franchise { .. })
    }

    /// Which of the items merged into a row it is drawn from, the highest;
    /// `None` for what is known by its entry and not by its title.
    fn lead(&self) -> Option<u8> {
        match self.kind {
            Kind::Creator => Some(0),
            Kind::Franchise { .. } => Some(1),
            Kind::Part { .. } => Some(2),
            Kind::Season { .. } | Kind::Entry { .. } => None,
        }
    }

    fn known(&self) -> Known {
        Known {
            year: self.released.map(|r| r.year),
            creator: self.creator.clone(),
        }
    }

    /// Whether the record keeps the item on `today`: it is announced or
    /// came out within the last month (`upcoming::is_in_discover`), a
    /// movie by either of its dates, since the Release dates setting picks
    /// the one it is listed by.
    fn is_kept_on(&self, today: Date) -> bool {
        is_kept(self.released, self.dates, today)
    }

    /// The follow this item was found for, with the name the record kept
    /// or, for an item from before it kept one, the best the item says.
    fn reason(&self) -> Option<Reason> {
        let (kind, id) = follows::parse_key(&self.owner)?;
        let name = if !self.owner_name.is_empty() {
            self.owner_name.clone()
        } else {
            match (&self.kind, kind) {
                (Kind::Season { .. } | Kind::Entry { .. }, _) => self.title.clone(),
                (Kind::Part { series } | Kind::Franchise { series }, _) => series.clone(),
                (Kind::Creator, Follow::Artists) => {
                    self.creator.clone().unwrap_or_else(|| id.to_owned())
                }
                (Kind::Creator, _) => tag_display_name(id),
            }
        };
        Some(Reason {
            kind,
            id: id.to_owned(),
            name,
        })
    }
}

/// `Found::is_kept_on` for a title with these dates.
fn is_kept(released: Option<Released>, dates: Option<MovieDates>, today: Date) -> bool {
    let of_kind = dates.into_iter().flat_map(|d| [d.cinema, d.digital]);
    upcoming::is_in_discover(released, today)
        || of_kind
            .flatten()
            .any(|date| upcoming::is_in_discover(Some(date), today))
}

/// What `is_same` compares of a title: its year and who it is by.
#[derive(Debug, Clone, Default)]
struct Known {
    year: Option<u16>,
    creator: Option<String>,
}

/// Whether two titles of one type and name (`text::volume_key`) are the
/// same one, found on two paths (the phone's `sameUpcoming`): dated within
/// a year of each other when both are dated, and for a book an author in
/// common when both name one.
fn is_same(media: MediaType, a: &Known, b: &Known) -> bool {
    let near = match (a.year, b.year) {
        (Some(a), Some(b)) => a.abs_diff(b) <= 1,
        _ => true,
    };
    let named = |known: &Known| known.creator.as_deref().is_some_and(|c| !c.is_empty());
    near && (media != MediaType::Books
        || !named(a)
        || !named(b)
        || lookup::text::share_author(a.creator.as_deref(), b.creator.as_deref()))
}

/// The record's items as rows: one per title, in the order first found,
/// with every follow that found it. The next part of a series leads its
/// row, then a title named after one, so the row says which series it is
/// of.
fn rows_of(items: &[Found]) -> Vec<Found> {
    let mut rows: Vec<Found> = Vec::new();
    let mut at: BTreeMap<&str, usize> = BTreeMap::new();
    let mut titled: BTreeMap<(MediaType, String), Vec<usize>> = BTreeMap::new();
    for item in items {
        // The same title under another id is the same row.
        let title = (item.media, lookup::text::volume_key(&item.title));
        let known = at.get(item.key.as_str()).copied().or_else(|| {
            let same = titled.get(&title).filter(|_| item.lead().is_some())?;
            (same.iter().copied()).find(|&i| is_same(item.media, &item.known(), &rows[i].known()))
        });
        let index = known.unwrap_or_else(|| {
            rows.push(item.clone());
            if item.lead().is_some() {
                titled.entry(title).or_default().push(rows.len() - 1);
            }
            rows.len() - 1
        });
        at.insert(item.key.as_str(), index);
        let row = &mut rows[index];
        // The part's own row says already which series it is of.
        if item.is_franchise() && matches!(row.kind, Kind::Part { .. }) {
            continue;
        }
        if item.lead() > row.lead() {
            let mut lead = item.clone();
            lead.reasons = std::mem::take(&mut row.reasons);
            lead.also = std::mem::take(&mut row.also);
            lead.also.insert(0, std::mem::take(&mut row.why));
            lead.found = lead.found.min(row.found);
            *row = lead;
        } else if item.why != row.why && !row.also.contains(&item.why) {
            row.also.push(item.why.clone());
        }
        if let Some(reason) = item.reason()
            && !row.reasons.contains(&reason)
        {
            row.reasons.push(reason);
        }
    }
    rows
}

/// The library's lookup ids and titles (as `lookup::text::volume_key`
/// compares them), gathered once so each item asks a set: the page is
/// drawn on every frame of a slide, and asking every entry for every item
/// took 4 ms a frame on a library of a thousand entries (2026-11-07).
struct Owned<'a> {
    library: &'a Library,
    held: Arc<Held>,
}

/// The sources and the titles of every entry of a library: what a found
/// title is looked up in. Gathering them reads the whole library (half a
/// millisecond on 3,000 entries), so the page's lists keep the ones of
/// the library's revision (`State::lists_at`).
#[derive(Debug, Default)]
struct Held {
    sources: HashSet<String>,
    titles: HashMap<(MediaType, String), Vec<Known>>,
}

impl Held {
    fn of(library: &Library) -> Held {
        let mut titles: HashMap<(MediaType, String), Vec<Known>> = HashMap::new();
        for e in &library.entries {
            let key = (e.media, lookup::text::volume_key(&e.title));
            titles.entry(key).or_default().push(Known {
                year: e.released.map(|r| r.year),
                creator: e.creator.clone(),
            });
        }
        Held {
            sources: library
                .entries
                .iter()
                .filter_map(|e| e.source.clone())
                .collect(),
            titles,
        }
    }
}

impl<'a> Owned<'a> {
    fn of(library: &'a Library) -> Owned<'a> {
        Owned {
            library,
            held: Arc::new(Held::of(library)),
        }
    }
}

/// What a check came back with.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub items: Vec<Found>,
    /// The providers asked, in order, by name.
    pub sources: Vec<String>,
    /// False when a provider was offline, busy or down, the check was
    /// stopped or the window closed, so the day is not recorded and a
    /// later run goes on.
    pub complete: bool,
    /// Why an incomplete run was cut short: "stopped", or "the window
    /// closed". `None` for one that ran to its end.
    pub stopped: Option<String>,
    /// The asks that got no answer, in the order they first failed: the
    /// provider, what it was asked and its failure ("Wikidata, who is no
    /// longer active: Other 502"), with the count when it failed again.
    pub failures: Vec<String>,
    /// The record as the run left it; `None` when it asked nothing.
    pub record: Option<Record>,
    /// The later parts of seasons still to come as the run left them;
    /// `None` when they are as they were.
    pub parts: Option<Vec<ComingPart>>,
    /// What the season check found to write to the library, for the app
    /// to apply (the phone's season check, rule for rule): seasons added
    /// above a show's highest, the new dates of seasons not out yet, a
    /// season the lookup dropped that has no status removed, and the
    /// status of a show whose season came out.
    pub operations: Vec<Operation>,
    /// The seasons the lookup dropped that have a status, to ask about:
    /// the show's id and the season.
    pub dropped: Vec<(String, u32)>,
}

/// What a run found beside its record, for the app to act on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FoundChanges {
    pub operations: Vec<Operation>,
    pub dropped: Vec<(String, u32)>,
    pub parts: Option<Vec<ComingPart>>,
}

impl Outcome {
    /// Takes what the app acts on out of the outcome.
    pub fn take_found(&mut self) -> FoundChanges {
        FoundChanges {
            operations: std::mem::take(&mut self.operations),
            dropped: std::mem::take(&mut self.dropped),
            parts: self.parts.take(),
        }
    }

    /// A run that gave nothing, for a task that did not finish.
    pub fn failed(why: impl Into<String>) -> Outcome {
        Outcome {
            items: Vec::new(),
            sources: Vec::new(),
            complete: false,
            stopped: Some(why.into()),
            failures: Vec::new(),
            record: None,
            parts: None,
            operations: Vec::new(),
            dropped: Vec::new(),
        }
    }

    /// What stderr is told of an incomplete run: why it stopped and the
    /// providers asked. Several failures are a numbered list, with the
    /// providers on the line under it.
    pub fn report(&self) -> Option<String> {
        if self.complete {
            return None;
        }
        let asked = self.sources.join(", ");
        Some(match (self.failures.as_slice(), &self.stopped) {
            ([], why) => {
                let why = why.as_deref().unwrap_or("no reason given");
                format!("the daily check stopped ({why}); asked {asked}")
            }
            ([only], _) => format!("the daily check stopped ({only}); asked {asked}"),
            (failures, _) => {
                let mut lines = vec!["the daily check stopped:".to_owned()];
                for (at, failure) in failures.iter().enumerate() {
                    lines.push(format!("- failure {}: {failure}", at + 1));
                }
                lines.push(format!("asked: {asked}"));
                lines.join("\n")
            }
        })
    }
}

/// Which of the seven weekly shares `id` is in: the phone's hash of its
/// UTF-16 code units, so an item is asked on the same weekday on both.
pub fn share_of(id: &str) -> u32 {
    let mut hash: u32 = 0;
    for unit in id.encode_utf16() {
        hash = (hash.wrapping_mul(31).wrapping_add(u32::from(unit))) & 0x7fff_ffff;
    }
    hash % 7
}

/// The share whose turn it is on `day`.
fn share_on(day: Date) -> u32 {
    let epoch = Date::parse("2026-01-01").expect("a date");
    epoch.days_until(day).rem_euclid(7) as u32
}

/// The shares due on `today`: today's and those of the days missed since
/// the last completed run. A first run, or a week away, asks all seven.
pub fn due_shares(last_run: Option<Date>, today: Date) -> BTreeSet<u32> {
    let Some(last_run) = last_run else {
        return (0..7).collect();
    };
    let missed = last_run.days_until(today);
    if missed >= 7 {
        return (0..7).collect();
    }
    (0..missed).map(|i| share_on(today.add_days(-i))).collect()
}

/// How long a creator's provider id and activity are trusted.
const STATUS_DAYS: i64 = 90;
/// How many names one Wikidata query asks about.
const INACTIVE_BATCH: usize = 50;
/// How long after its listed release a book part is still asked for its
/// edition in the languages read.
const EDITION_WINDOW: i64 = 365;
/// How old a stored series list may be before it is asked for again, and
/// how old one with a part still to come.
const SERIES_REFRESH: i64 = 7 * 86_400;
const SERIES_UPCOMING_REFRESH: i64 = 86_400;
/// The types a series' name is searched in, its own left out.
const FRANCHISE_TYPES: [MediaType; 4] = [
    MediaType::Movies,
    MediaType::Shows,
    MediaType::Games,
    MediaType::Books,
];
/// How many of a search's hits are read.
const FRANCHISE_HITS: usize = 20;
/// The shortest series name that is searched, in letters and digits.
const FRANCHISE_SHORTEST: usize = 4;

/// Whether a series named `name` is searched for titles of other types:
/// its name, as a title is compared, has at least four letters and is not
/// one everyday word, which half the titles of a catalog would hold ("It",
/// "Up", "Cars", "Home").
pub fn is_searched(name: &str) -> bool {
    let words = lookup::text::title_words(&Series::display_name(name));
    let letters: usize = words.iter().map(|w| w.chars().count()).sum();
    letters >= FRANCHISE_SHORTEST && (words.len() > 1 || !COMMON_WORDS.contains(&words[0].as_str()))
}

/// Everyday words a series can be named with on their own, which a search
/// finds in the titles of things that have nothing to do with it; the
/// phone's list (`franchise_check.dart`), in order. A name of several
/// words, or a word that is not here ("Dune", "Alien", "Halo"), is
/// searched.
#[rustfmt::skip]
const COMMON_WORDS: &[&str] = &[
    "after", "alone", "angel", "angels", "away", "baby", "back", "beast", "before", "best", "big",
    "black", "blood", "blue", "body", "bones", "book", "born", "boys", "brother", "brothers",
    "cars", "child", "children", "city", "cold", "crash", "dark", "day", "days", "dead", "death",
    "doctor", "down", "dream", "dreams", "earth", "empire", "end", "evil", "eyes", "face", "fall",
    "family", "fear", "fire", "first", "five", "four", "free", "friends", "frozen", "game", "games",
    "ghost", "ghosts", "girl", "girls", "gold", "gone", "good", "great", "green", "hard", "heart",
    "heat", "hero", "heroes", "high", "home", "hope", "house", "hunter", "hunters", "inside",
    "island", "king", "kings", "land", "last", "legend", "legends", "life", "light", "little",
    "lost", "love", "magic", "monster", "monsters", "moon", "mother", "night", "nights", "nine",
    "nothing", "ocean", "once", "only", "origin", "origins", "over", "paradise", "planet", "power",
    "queen", "rain", "rise", "river", "road", "room", "saga", "school", "secret", "secrets",
    "seven", "shadow", "shadows", "ship", "silence", "sister", "sisters", "snow", "soul", "souls",
    "speed", "star", "stars", "stone", "storm", "story", "summer", "taken", "them", "they", "this",
    "three", "time", "together", "town", "twins", "under", "undead", "universe", "want", "water",
    "white", "wild", "wind", "winter", "wish", "witch", "wolf", "wolves", "woman", "women", "world",
    "year", "years", "young", "zero",
];

/// Set when the window closes: a run under way stops before its next
/// request, so the exit never waits for the rest of the check (tokio
/// waits for blocking tasks when it shuts down).
static CANCELLED: AtomicBool = AtomicBool::new(false);

pub fn cancel() {
    CANCELLED.store(true, Ordering::Relaxed);
}

/// How far a run is, shared between the app and the task that makes it:
/// "Checking 184 of 423…", and Stop.
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicUsize,
    total: AtomicUsize,
    stop: AtomicBool,
}

impl Progress {
    /// A run this far along, for a look at the row.
    pub fn at(done: usize, total: usize) -> Progress {
        Progress {
            done: AtomicUsize::new(done),
            total: AtomicUsize::new(total),
            stop: AtomicBool::new(false),
        }
    }

    /// How many follows have been asked, of how many this run asks.
    pub fn counts(&self) -> (usize, usize) {
        let total = self.total.load(Ordering::Relaxed);
        (self.done.load(Ordering::Relaxed).min(total), total)
    }

    /// Stop: the run ends before its next request.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn tick(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
    }
}

/// How a run is made.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Check now: every share, and what was asked today again.
    pub force: bool,
    pub progress: Arc<Progress>,
    /// The later parts of seasons recorded so far (`season_parts`).
    pub parts: Vec<ComingPart>,
    /// The shows (entry ids) to ask in this run whatever their share and
    /// whether or not they were asked today: those whose split, TMDB show
    /// or lookup id just changed, so what is coming is told in the new
    /// split at once and not in the show's week.
    pub again: BTreeSet<String>,
}

/// The messages of the check.
#[derive(Debug, Clone)]
pub enum Message {
    /// Runs the check, unless it ran today or is running.
    Check,
    /// Check now: the whole set at once, whatever the day.
    Now,
    /// Stop: the run under way ends where it is.
    Stop,
    /// While a run is out: the row counts on.
    Tick,
    /// The check came back.
    Done(Box<Outcome>),
}

/// The record of the last check: `discover.json`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Record {
    pub checked: Option<Timestamp>,
    pub sources: Vec<String>,
    pub items: Vec<Found>,
    /// The last day every check finished, so the shares of the days since
    /// are caught up.
    pub last_run: Option<Date>,
    /// The day each of the four checks last finished.
    pub done: BTreeMap<String, Date>,
    /// What was asked today, so a run after an unfinished one goes on from
    /// there.
    pub asked: BTreeSet<String>,
    pub asked_on: Option<Date>,
    /// What each creator is to their provider, by follow key.
    pub creators: BTreeMap<String, CreatorStatus>,
    /// How many titles the runs of `new_on` found that were not recorded
    /// before: the "3 new" of Last checked.
    pub new: usize,
    pub new_on: Option<Date>,
    /// The seasons not out yet that the lookup did not list on the last
    /// check of their show, as "<entry id>#<season>" (the phone's
    /// `season_check.json`): one missing twice in a row is dropped.
    pub missing: BTreeSet<String>,
    /// The split each show's seasons were found to be in from their
    /// shape, by entry id, for a show that names none (`seasons_from`):
    /// the next change to the entry writes it.
    pub splits: BTreeMap<String, String>,
}

/// A creator's provider id and whether they are still active.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatorStatus {
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub inactive: Option<String>,
    pub checked_on: Date,
}

/// Version 2 (2026-11-09): version 1 recorded a creator as active when
/// Wikidata refused to say, so its authors, artists and studios without
/// a reason are dropped on reading and asked again.
///
/// Version 4 (2026-12-05): a found season names the split it is numbered
/// in. Those of older versions were numbered in the TMDB show's list or
/// AniList's chain whatever split the entry was in (One Punch Man, kept
/// as two story arcs, was offered "Season 5": AniList's chain counted
/// from a prequel OVA), so they are dropped on reading and their shows
/// asked again.
///
/// Version 5 (2026-12-24): a title named after a followed series was
/// checked for evidence that it is of it (`lookup::evidence`). Those of
/// older versions went by the name alone ("Dragon Blade" for Blade), so
/// they are dropped on reading. The titles without a date that count as
/// announced (2026-12-23) had been asked for in the shares of the days
/// since alone, so the two apps' lists differed for a week. So a record of
/// older rules has no last run: the next one asks every share, at once.
const RECORD_VERSION: u64 = 5;
/// The first version whose living creators are to be believed.
const CREATORS_VERSION: u64 = 3;
/// The first version whose found seasons name their split.
const SPLIT_VERSION: u64 = 4;
/// The first version whose titles named after a series were checked.
const EVIDENCE_VERSION: u64 = 5;

impl Record {
    fn from_json(json: &Value) -> Option<Record> {
        let version = json.get("version").and_then(Value::as_u64)?;
        if !(1..=RECORD_VERSION).contains(&version) {
            return None;
        }
        let mut items: Vec<Found> = json
            .get("items")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| serde_json::from_value(item.clone()).ok())
                    .collect()
            })
            .unwrap_or_default();
        let mut asked: BTreeSet<String> =
            serde_json::from_value(json["asked"].clone()).unwrap_or_default();
        if version < SPLIT_VERSION {
            // Seasons numbered whatever split their show was in: gone,
            // and their shows asked again below.
            items.retain(|item| !matches!(item.kind, Kind::Season { .. }));
        }
        let day = |key: &str| json.get(key).and_then(Value::as_str).and_then(Date::parse);
        let mut done: BTreeMap<String, Date> =
            serde_json::from_value(json["done"].clone()).unwrap_or_default();
        let mut last_run = day("last_run");
        if version < EVIDENCE_VERSION {
            items.retain(|item| !item.is_franchise());
            asked.clear();
            done.clear();
            last_run = None;
        }
        Some(Record {
            checked: json
                .get("checked")
                .and_then(Value::as_str)
                .and_then(Timestamp::parse),
            sources: json
                .get("sources")
                .and_then(Value::as_array)
                .map(|s| {
                    s.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            items,
            last_run,
            done,
            asked,
            asked_on: day("asked_on"),
            creators: {
                let mut creators: BTreeMap<String, CreatorStatus> =
                    serde_json::from_value(json["creators"].clone()).unwrap_or_default();
                if version < CREATORS_VERSION {
                    // Who is recorded as active is asked again where the
                    // answer was Wikidata's: version 1 took a refusal for
                    // one, version 2 let any living namesake stand for
                    // the creator. TMDB says who died itself.
                    creators.retain(|key, status| {
                        status.inactive.is_some()
                            || key.starts_with("directors/")
                            || key.starts_with("actors/")
                    });
                }
                creators
            },
            new: json["new"].as_u64().unwrap_or(0) as usize,
            new_on: day("new_on"),
            // One has to be missing on two days, and an older record may be
            // of today.
            missing: (version >= EVIDENCE_VERSION)
                .then(|| serde_json::from_value(json["missing"].clone()).ok())
                .flatten()
                .unwrap_or_default(),
            splits: serde_json::from_value(json["splits"].clone()).unwrap_or_default(),
        })
    }

    fn to_json(&self) -> Value {
        json!({
            "version": RECORD_VERSION,
            "checked": self.checked.map(Timestamp::to_rfc3339),
            "sources": self.sources,
            "items": self.items,
            "last_run": self.last_run.map(|d| d.to_string()),
            "done": self.done,
            "asked": self.asked,
            "asked_on": self.asked_on.map(|d| d.to_string()),
            "creators": self.creators,
            "new": self.new,
            "new_on": self.new_on.map(|d| d.to_string()),
            "missing": self.missing,
            "splits": self.splits,
        })
    }
}

/// The check's state on the app: the record, its items as the rows the
/// page draws, and the run that is out.
#[derive(Debug, Clone, Default)]
pub struct State {
    record: Record,
    rows: Vec<Found>,
    /// What the library has on its way that nobody has set Want
    /// (`list_library`); a row of the record with the same key gives way.
    own: Vec<Found>,
    /// The library's revision, the day and the movies' dates `own` is of;
    /// `None` once the record it is filled in from has changed.
    own_of: Option<(u64, Date, Picked)>,
    /// The day the lists are of, which the rows recorded are judged by:
    /// one found while it was ahead leaves a month after it is out.
    day: Option<Date>,
    file: Option<PathBuf>,
    pub running: bool,
    /// The run under way, or the last one.
    pub progress: Arc<Progress>,
    /// What the library of this revision holds (`lists_at`).
    held: std::cell::RefCell<Option<(u64, Arc<Held>)>>,
}

impl State {
    /// The record under `cache`; nothing kept with `None` (the tests).
    pub fn at(cache: Option<&Path>) -> State {
        let file = cache.map(|dir| dir.join("discover.json"));
        let record: Record = file
            .as_ref()
            .and_then(|path| storage::read_if_exists(path).ok().flatten())
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|json| Record::from_json(&json))
            .unwrap_or_default();
        State {
            rows: rows_of(&record.items),
            record,
            file,
            ..State::default()
        }
    }

    pub fn record(&self) -> &Record {
        &self.record
    }

    /// Whether the check ran on today's date (this computer's clock).
    pub fn checked_today(&self, now: Timestamp) -> bool {
        self.record
            .checked
            .is_some_and(|checked| checked.local_date() == now.local_date())
    }

    /// Whether a run should start now: none out, and none completed today
    /// by the rules of this build.
    pub fn is_due(&self, now: Timestamp) -> bool {
        !self.running && (!self.checked_today(now) || self.record.last_run.is_none())
    }

    /// A run starts now; `force` is Check now.
    pub fn start(&mut self, force: bool) -> Options {
        self.running = true;
        self.progress = Arc::new(Progress::default());
        Options {
            force,
            progress: self.progress.clone(),
            parts: Vec::new(),
            again: BTreeSet::new(),
        }
    }

    /// A run this far along that nothing is making, for a look at the
    /// row (`LIBRI_DISCOVER=checking`, the captures).
    pub fn look_checking(&mut self, done: usize, total: usize) {
        self.running = true;
        self.progress = Arc::new(Progress::at(done, total));
    }

    /// Stop: the run under way ends before its next request.
    pub fn stop(&self) {
        self.progress.stop();
    }

    /// Whether the follow behind `reason` is on: the settings, and a
    /// creator the check found to be no longer active only when ticked.
    pub fn is_followed(&self, settings: &Settings, reason: &Reason) -> bool {
        let key = follows::key_of(reason.kind, &reason.id);
        let inactive = self
            .record
            .creators
            .get(&key)
            .is_some_and(|status| status.inactive.is_some());
        settings.is_followed(
            reason.kind,
            &reason.id,
            reason.kind.default_on() && !inactive,
        )
    }

    /// The reasons of `found` that are still followed: what its menu
    /// offers to unfollow.
    pub fn live_reasons<'a>(&self, settings: &Settings, found: &'a Found) -> Vec<&'a Reason> {
        found
            .reasons
            .iter()
            .filter(|reason| self.is_followed(settings, reason))
            .collect()
    }

    /// The items Discover lists: not in the library, not hidden, and no
    /// season found before its show's split changed.
    pub fn visible(&self, library: &Library, settings: &Settings) -> Vec<&Found> {
        self.lists(library, settings).0
    }

    /// The hidden items still worth restoring: not in the library.
    pub fn hidden_items(&self, library: &Library, settings: &Settings) -> Vec<&Found> {
        self.lists(library, settings).1
    }

    /// Both at once, the library gathered once: what `visible` and
    /// `hidden_items` return. Nothing with the check switched off, and no
    /// title whose every reason has been unfollowed.
    pub fn lists(&self, library: &Library, settings: &Settings) -> (Vec<&Found>, Vec<&Found>) {
        if !settings.enabled {
            return (Vec::new(), Vec::new());
        }
        self.lists_in(&Owned::of(library), settings)
    }

    /// `lists` for the library at `revision`
    /// (`LibraryRepository::revision`), which is gathered once and kept
    /// while the revision stays: the Coming soon page asks on every view
    /// and every scroll step.
    pub fn lists_at(
        &self,
        library: &Library,
        revision: u64,
        settings: &Settings,
    ) -> (Vec<&Found>, Vec<&Found>) {
        if !settings.enabled {
            return (Vec::new(), Vec::new());
        }
        let held = {
            let mut kept = self.held.borrow_mut();
            match &*kept {
                Some((of, held)) if *of == revision => held.clone(),
                _ => {
                    let held = Arc::new(Held::of(library));
                    *kept = Some((revision, held.clone()));
                    held
                }
            }
        };
        self.lists_in(&Owned { library, held }, settings)
    }

    fn lists_in(&self, owned: &Owned<'_>, settings: &Settings) -> (Vec<&Found>, Vec<&Found>) {
        let library = owned.library;
        let recorded = self.rows.iter();
        let recorded = recorded.filter(|row| !self.own.iter().any(|own| own.key == row.key));
        (self.own.iter())
            .chain(recorded)
            .filter(|item| !item.in_owned(owned))
            .filter(|item| !item.is_stale(library, &self.record.splits))
            .filter(|item| (self.day).is_none_or(|day| upcoming::is_in_discover(item.date(), day)))
            .filter(|item| {
                item.reasons.is_empty()
                    || item
                        .reasons
                        .iter()
                        .any(|reason| self.is_followed(settings, reason))
            })
            .partition(|item| !settings.not_interested.contains(&item.key))
    }

    /// Lists the movies by the date `setting` picks (`Found::date`).
    pub fn list_by(&mut self, setting: ReleaseDates) {
        for row in &mut self.rows {
            let shown = row.shown(setting);
            row.listed = shown.filter(|_| shown != row.released);
        }
    }

    pub fn item(&self, key: &str) -> Option<&Found> {
        (self.own.iter().chain(&self.rows)).find(|item| item.key == key)
    }

    /// Gathers what `library` (at `revision`) has on its way that is not
    /// Want: the seasons without a status still to come or out within the
    /// last month, and the titles whose release is ahead. Discover lists them from the library
    /// itself, so none is missed because the check did not record it. A
    /// show that is Want has its seasons in the library's own list, a
    /// dropped one is not followed, and an unfollowed one's go with its
    /// rows (`lists`). `picked` dates the movies.
    pub fn list_library(&mut self, library: &Library, revision: u64, today: Date, picked: &Picked) {
        if (self.own_of.as_ref())
            .is_some_and(|(of, day, dates)| (*of, *day) == (revision, today) && dates == picked)
        {
            return;
        }
        self.own_of = Some((revision, today, picked.clone()));
        self.day = Some(today);
        let mut items = Vec::new();
        for entry in &library.entries {
            if entry.seasonal_only || matches!(entry.status, EntryStatus::Want | EntryStatus::Dnf) {
                continue;
            }
            if !entry.uses_seasons() {
                // By its first release: a movie seen in the cinema is not
                // on its way for its digital date.
                if !entry.is_released_on(today) {
                    items.push(library_title(entry, picked.released(entry)));
                }
                continue;
            }
            let seasons = entry.season_list();
            for season in seasons {
                let recent = (season.released).is_some_and(|r| upcoming::is_recently_out(r, today));
                if entry.status_of(season).is_none() && (recent || season.is_ahead(seasons, today))
                {
                    items.push(self.library_season(entry, season.season, season.released));
                }
            }
        }
        self.own = rows_of(&items);
    }

    /// The item of a season the library has: what the check recorded of
    /// it, else what the show says, with the library's date and numbered
    /// in the show's own split.
    fn library_season(&self, show: &Entry, number: u32, released: Option<Released>) -> Found {
        let key = crate::upcoming::key_of(&show.id, Some(number));
        let known = self.rows.iter().find(|row| row.key == key).cloned();
        let split =
            (show.seasons_from.clone()).or_else(|| self.record.splits.get(&show.id).cloned());
        Found {
            released,
            split,
            ..known.unwrap_or_else(|| Found {
                media: show.media,
                title: show.title.clone(),
                sub: Some(format!("Season {number}")),
                creator: show.creator.clone(),
                released: None,
                dates: None,
                listed: None,
                why: format!("Next season of {}", show.title),
                description: show.description.clone(),
                key,
                source: show.source.clone().unwrap_or_default(),
                provider: "your library".into(),
                cover_url: None,
                // Not news: the check dates what it finds itself.
                found: show.added,
                owner: follows::key_of(Follow::Shows, &show.id),
                owner_name: show.title.clone(),
                split: None,
                kind: Kind::Season {
                    show: show.id.clone(),
                    number,
                },
                reasons: Vec::new(),
                also: Vec::new(),
            })
        }
    }

    /// The check came back: the record as it left it, stamped when the run
    /// was complete.
    pub fn finish(&mut self, outcome: Outcome, now: Timestamp) {
        self.running = false;
        let Some(mut record) = outcome.record else {
            return;
        };
        if outcome.complete {
            record.checked = Some(now);
        }
        self.rows = rows_of(&record.items);
        self.own_of = None;
        self.record = record;
        write_record(&self.record, self.file.as_deref());
    }

    /// Where the record is kept, for the run to write as it goes.
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// "Checked today 09:12 · TMDB, IGDB, Open Library, Deezer", or
    /// `None` before the first check.
    pub fn check_line(&self, now: Timestamp) -> Option<String> {
        let checked = self.record.checked?;
        let when = checked.day_and_time(now);
        if self.record.sources.is_empty() {
            return Some(format!("Checked {when}"));
        }
        Some(format!(
            "Checked {when} · {}",
            self.record.sources.join(", ")
        ))
    }

    /// The Last checked row of Settings: "Today 20:07 · 3 new",
    /// "Yesterday 22:40", "Oct 12", "Never"; while a run is out,
    /// "Checking 184 of 423…".
    pub fn last_checked(&self, now: Timestamp) -> String {
        if self.running {
            let (done, total) = self.progress.counts();
            return match total {
                0 => "Checking…".to_owned(),
                _ => format!("Checking {done} of {total}…"),
            };
        }
        let Some(checked) = self.record.checked else {
            return "Never".to_owned();
        };
        let when = checked.day_and_time(now);
        let mut line = match checked.days_from(now) {
            0 | -1 => {
                let mut letters = when.chars();
                match letters.next() {
                    Some(first) => first.to_uppercase().chain(letters).collect(),
                    None => when,
                }
            }
            // "Nov 3, 09:12": the day alone.
            _ => when.split(',').next().unwrap_or_default().to_owned(),
        };
        if self.record.new > 0 && self.record.new_on == Some(checked.local_date()) {
            line.push_str(&format!(" · {} new", self.record.new));
        }
        line
    }

    /// How far the run under way is, 0 to 1.
    pub fn fraction(&self) -> f32 {
        match self.progress.counts() {
            (_, 0) => 0.0,
            (done, total) => done as f32 / total as f32,
        }
    }
}

/// The item of a title in the library that is not Want, dated `released`.
fn library_title(entry: &Entry, released: Option<Released>) -> Found {
    let status = crate::browse::status_label(Some(entry.media), entry.status);
    Found {
        media: entry.media,
        title: entry.title.clone(),
        sub: None,
        creator: entry.creator.clone(),
        released,
        dates: None,
        listed: None,
        why: format!("In your library · {status}"),
        description: entry.description.clone(),
        key: entry.id.clone(),
        source: entry.source.clone().unwrap_or_default(),
        provider: "your library".into(),
        cover_url: None,
        found: entry.added,
        owner: String::new(),
        owner_name: String::new(),
        split: None,
        kind: Kind::Entry {
            id: entry.id.clone(),
        },
        reasons: Vec::new(),
        also: Vec::new(),
    }
}

fn write_record(record: &Record, file: Option<&Path>) {
    let Some(path) = file else {
        return;
    };
    let mut text = serde_json::to_string_pretty(&record.to_json()).expect("record encode");
    text.push('\n');
    storage::write_later(path, text);
}

/// Runs what is due against `service` for `library`, following `settings`,
/// from the record `previous`: the next seasons, the next parts of followed
/// series, the creators' new work. `file` is where the record is written
/// as the run goes; the stored series lists are beside it. Blocks on the
/// providers, so the app runs it on the blocking pool (the fake answers at
/// once).
pub fn run(
    service: &Service,
    library: &Library,
    today: Date,
    settings: &Settings,
    previous: &Record,
    file: Option<&Path>,
) -> Outcome {
    let options = Options::default();
    run_with(service, library, today, settings, previous, file, &options)
}

/// `run`, as `options` say: Check now asks every share and what was asked
/// today again, and the run counts what it asks and can be stopped.
pub fn run_with(
    service: &Service,
    library: &Library,
    today: Date,
    settings: &Settings,
    previous: &Record,
    file: Option<&Path>,
    options: &Options,
) -> Outcome {
    if !settings.enabled {
        return Outcome {
            items: previous.items.clone(),
            sources: previous.sources.clone(),
            complete: true,
            stopped: None,
            failures: Vec::new(),
            record: None,
            parts: None,
            operations: Vec::new(),
            dropped: Vec::new(),
        };
    }
    let mut record = previous.clone();
    if record.asked_on != Some(today) || options.force {
        record.asked.clear();
        record.asked_on = Some(today);
    }
    for id in &options.again {
        record.asked.remove(&follows::key_of(Follow::Shows, id));
    }
    let shares = if options.force {
        record.done.clear();
        (0..7).collect()
    } else {
        due_shares(previous.last_run, today)
    };
    let mut check = Check {
        service,
        library,
        today,
        settings,
        languages: settings.reading_languages(),
        previous,
        shares,
        record,
        file,
        stores: Stores::at(file.and_then(Path::parent).map(Path::to_path_buf)),
        owners: BTreeSet::new(),
        down: BTreeSet::new(),
        failures: Vec::new(),
        complete: true,
        all_complete: true,
        progress: &options.progress,
        again: &options.again,
        // A show gone from the library loses its parts.
        parts: season_parts::of_library(&options.parts, library),
        operations: Vec::new(),
        dropped: Vec::new(),
        touched: BTreeSet::new(),
    };
    let total = check.count_due();
    options.progress.total.store(total, Ordering::Relaxed);
    let stopped = check.stage("seasons", Check::seasons);
    let stopped = stopped.and_then(|()| check.stage("series", Check::series));
    let stopped = stopped.and_then(|()| check.stage(FRANCHISES, Check::franchises));
    let stopped = stopped.and_then(|()| check.stage("creators", Check::creators));
    let cancelled = stopped.is_err();
    // What was found for what is no longer followed goes, and what has
    // been out for more than a month.
    let owners = std::mem::take(&mut check.owners);
    if !cancelled {
        check
            .record
            .items
            .retain(|item| item.owner.is_empty() || owners.contains(&item.owner));
    }
    check.record.items.retain(|item| item.is_kept_on(today));
    // One item per follow and title: the rows merge the follows. A part
    // of a series is not also a title named after it.
    let mut seen = BTreeSet::new();
    check
        .record
        .items
        .retain(|item| item.is_franchise() || seen.insert((item.owner.clone(), item.key.clone())));
    check
        .record
        .items
        .retain(|item| !item.is_franchise() || seen.insert((item.owner.clone(), item.key.clone())));
    // "3 new": the titles not recorded before, added up over a day's runs.
    let before: BTreeSet<&str> = previous.items.iter().map(|i| i.key.as_str()).collect();
    let now: BTreeSet<&str> = check.record.items.iter().map(|i| i.key.as_str()).collect();
    let fresh = now.difference(&before).count();
    if check.record.new_on == Some(today) && !options.force {
        check.record.new += fresh;
    } else {
        check.record.new = fresh;
        check.record.new_on = Some(today);
    }
    // A show gone from the library is no longer missing a season.
    check.record.missing.retain(|key| {
        key.rsplit_once('#')
            .is_some_and(|(id, _)| library.entry(id).is_some())
    });
    check
        .record
        .splits
        .retain(|id, _| library.entry(id).is_some_and(crate::repo::lacks_split));
    let complete = !cancelled && check.all_complete;
    if complete {
        check.record.last_run = Some(today);
    }
    check.save();
    let parts = (check.parts != options.parts).then(|| check.parts.clone());
    if let (Some(parts), Some(cache)) = (&parts, file.and_then(Path::parent)) {
        season_parts::write(cache, parts);
    }
    let why = if cancelled && options.progress.stopped() {
        Some("stopped".to_owned())
    } else if cancelled {
        Some("the window closed".to_owned())
    } else {
        None
    };
    let failures = if complete {
        Vec::new()
    } else {
        check.failures()
    };
    Outcome {
        items: check.record.items.clone(),
        sources: check.record.sources.clone(),
        complete,
        stopped: why,
        failures,
        record: Some(check.record),
        parts,
        operations: check.operations,
        dropped: check.dropped,
    }
}

/// An ask that got no answer: who was asked what, the first failure and
/// how many there were.
struct Failed {
    source: String,
    what: &'static str,
    why: String,
    times: usize,
}

/// A run in progress.
struct Check<'a> {
    service: &'a Service,
    library: &'a Library,
    today: Date,
    settings: &'a Settings,
    /// The languages a found book must have an edition in.
    languages: Vec<String>,
    previous: &'a Record,
    shares: BTreeSet<u32>,
    record: Record,
    file: Option<&'a Path>,
    stores: Stores,
    /// Every follow still on, whether or not it was due.
    owners: BTreeSet<String>,
    /// The providers offline or refusing, left alone for the rest of the
    /// run.
    down: BTreeSet<String>,
    /// The asks that got no answer, in the order they first failed.
    failures: Vec<Failed>,
    /// Whether the check under way has had every answer.
    complete: bool,
    all_complete: bool,
    progress: &'a Progress,
    /// The shows asked whatever their share (`Options::again`).
    again: &'a BTreeSet<String>,
    /// The later parts of seasons still to come, as recorded so far.
    parts: Vec<ComingPart>,
    /// What the season check found to write, and to ask about.
    operations: Vec<Operation>,
    dropped: Vec<(String, u32)>,
    /// The shows an operation writes the status of already.
    touched: BTreeSet<String>,
}

/// The window closed: the run stops.
struct Stopped;

/// What a provider said.
enum Asked<T> {
    Got(T),
    /// A 404 or a bad answer: nothing learned about this one.
    Nothing,
    /// No verdict for now: what is known of this one stands, and a later
    /// run asks again.
    NoAnswer,
}

/// What Wikidata said of the creators due, by creator key: why each one
/// it knows is no longer active, and who it was not asked about because
/// the ask failed.
#[derive(Default)]
struct Classified {
    found: BTreeMap<String, String>,
    unknown: BTreeSet<String>,
}

/// What Wikidata said of one creator.
#[derive(Clone, Copy)]
enum Classification<'a> {
    /// Asked: why they are no longer active, or `None` while they are.
    Known(Option<&'a String>),
    /// The ask failed: nothing learned.
    Unknown,
}

impl<'a> Classification<'a> {
    fn found(self) -> Option<&'a String> {
        match self {
            Classification::Known(why) => why,
            Classification::Unknown => None,
        }
    }
}

impl<'a> Check<'a> {
    fn save(&self) {
        write_record(&self.record, self.file);
    }

    /// The window closed, or Stop was pressed.
    fn stopped(&self) -> bool {
        CANCELLED.load(Ordering::Relaxed) || self.progress.stopped()
    }

    /// Whether the check `name` still asks today: not done yet, or the
    /// seasons with a show to ask again (`Options::again`).
    fn asks(&self, name: &str) -> bool {
        self.record.done.get(name) != Some(&self.today)
            || (name == "seasons" && !self.again.is_empty())
    }

    /// The shows followed for new seasons.
    fn shows(&self) -> Vec<&'a Entry> {
        follows::shows(self.library, self.service.is_instant())
            .into_iter()
            .filter(|show| self.settings.is_followed(Follow::Shows, &show.id, true))
            .collect()
    }

    /// Whether a show is asked in this run: daily with a season still to
    /// come, at once after its split changed, else in its share.
    fn show_due(&self, show: &Entry) -> bool {
        let coming = show
            .season_list()
            .iter()
            .any(|s| s.released.is_some_and(|r| !r.is_released_on(self.today)));
        // A part still to come may get its day or move: daily too.
        let coming = coming
            || self
                .parts
                .iter()
                .any(|part| part.entry_id == show.id && !part.released.is_released_on(self.today));
        (coming || self.in_share(&show.id) || self.again.contains(&show.id))
            && self.fresh(&follows::key_of(Follow::Shows, &show.id))
    }

    /// The series followed for next parts.
    fn series_followed(&self) -> Vec<follows::SeriesGroup<'a>> {
        follows::series(self.library)
            .into_iter()
            .filter(|group| self.settings.is_followed(Follow::Series, &group.key, true))
            .collect()
    }

    /// Whether a series is asked in this run: daily with a dated part
    /// recorded, else in its share.
    fn series_due(&self, key: &str) -> bool {
        let owner = follows::key_of(Follow::Series, key);
        let dated = self.record.items.iter().any(|item| {
            item.owner == owner
                && !item.is_franchise()
                && item
                    .released
                    .is_some_and(|r| r.day.is_some() || r.month.is_some())
        });
        (dated || self.in_share(key)) && self.fresh(&owner)
    }

    /// Whether a series is searched for titles of other types in this
    /// run: daily with a dated one recorded, else in its share.
    fn franchise_due(&self, group: &follows::SeriesGroup) -> bool {
        if !is_searched(&group.name) {
            return false;
        }
        let owner = follows::key_of(Follow::Series, &group.key);
        let dated = self.record.items.iter().any(|item| {
            item.owner == owner
                && item.is_franchise()
                && item
                    .released
                    .is_some_and(|r| r.day.is_some() || r.month.is_some())
        });
        (dated || self.in_share(&owner)) && self.fresh(&franchise_key(&owner))
    }

    /// The creators of every kind: those followed, and the rest.
    fn creators_split(&self) -> (Vec<Creator<'a>>, Vec<Creator<'a>>) {
        let instant = self.service.is_instant();
        FollowKind::ALL
            .into_iter()
            .flat_map(|kind| follows::creators(self.library, kind, instant))
            .partition(|creator| self.is_on(creator))
    }

    /// Whether a followed creator is asked in this run: in its share.
    fn creator_due(&self, creator: &Creator) -> bool {
        let key = creator.key();
        self.in_share(&key) && self.fresh(&key)
    }

    /// Whether a creator who is not followed is asked who they are to
    /// their provider, so the Following window can say when they are no
    /// longer active: in its share, when that is not known or is old.
    fn status_due(&self, creator: &Creator) -> bool {
        let key = creator.key();
        self.in_share(&key) && self.status_wanted(&key) && self.fresh(&status_key(&key))
    }

    /// How many follows this run asks about: the "423" of "Checking 184
    /// of 423…".
    fn count_due(&self) -> usize {
        let mut total = 0;
        if self.asks("seasons") {
            total += self.shows().iter().filter(|s| self.show_due(s)).count();
        }
        if self.asks("series") {
            let groups = self.series_followed();
            total += groups.iter().filter(|g| self.series_due(&g.key)).count();
        }
        if self.asks(FRANCHISES) {
            let groups = self.series_followed();
            total += groups.iter().filter(|g| self.franchise_due(g)).count();
        }
        if self.asks("creators") {
            let (followed, others) = self.creators_split();
            total += followed.iter().filter(|c| self.creator_due(c)).count();
            total += others.iter().filter(|c| self.status_due(c)).count();
        }
        total
    }

    /// Runs one of the four checks. It registers its follows even on a
    /// day it is already done, so what it found is kept.
    fn stage(
        &mut self,
        name: &str,
        check: fn(&mut Self, bool) -> Result<(), Stopped>,
    ) -> Result<(), Stopped> {
        let ask = self.asks(name);
        self.complete = true;
        check(self, ask)?;
        if !ask {
            return Ok(());
        }
        if self.complete {
            self.record.done.insert(name.to_owned(), self.today);
            self.save();
        } else {
            self.all_complete = false;
        }
        Ok(())
    }

    fn in_share(&self, id: &str) -> bool {
        self.shares.contains(&share_of(id))
    }

    /// Whether `owner` still needs asking today.
    fn fresh(&self, owner: &str) -> bool {
        !self.record.asked.contains(owner)
    }

    /// What `owner` has now; the record is written, so a close loses
    /// nothing asked so far.
    fn answered(&mut self, owner: &str, items: Vec<Found>) {
        self.record
            .items
            .retain(|item| item.owner != owner || item.is_franchise());
        self.record.items.extend(items);
        self.record.asked.insert(owner.to_owned());
        self.save();
    }

    /// The titles named after the series `owner` now, which its parts
    /// stay beside.
    fn answered_franchise(&mut self, owner: &str, items: Vec<Found>) {
        self.record
            .items
            .retain(|item| item.owner != owner || !item.is_franchise());
        self.record.items.extend(items);
        self.record.asked.insert(franchise_key(owner));
        self.save();
    }

    /// Notes that `source` gave no answer on `what`, which leaves the run
    /// incomplete; the stop reason names each such ask once, with its
    /// first failure and how often it failed.
    fn failed(&mut self, source: &str, what: &'static str, failure: &lookup::Failure) {
        self.complete = false;
        let known = self
            .failures
            .iter_mut()
            .find(|f| f.source == source && f.what == what);
        match known {
            Some(failed) => failed.times += 1,
            None => self.failures.push(Failed {
                source: source.to_owned(),
                what,
                why: failure.to_string(),
                times: 1,
            }),
        }
    }

    /// Every ask that got no answer, worded for the report: "TMDB, a
    /// show's seasons: Other 502 (3 times)".
    fn failures(&self) -> Vec<String> {
        self.failures
            .iter()
            .map(|f| match f.times {
                1 => format!("{}, {}: {}", f.source, f.what, f.why),
                times => format!("{}, {}: {} ({times} times)", f.source, f.what, f.why),
            })
            .collect()
    }

    /// Asks `reply` of `source` for `what`, lazily: a closed window or a provider
    /// already down sends nothing.
    fn ask<T>(
        &mut self,
        source: &dyn Source,
        what: &'static str,
        reply: impl FnOnce() -> Reply<T>,
    ) -> Result<Asked<T>, Stopped> {
        if self.stopped() {
            return Err(Stopped);
        }
        let name = source.name().to_owned();
        if self.down.contains(&name) {
            self.complete = false;
            return Ok(Asked::NoAnswer);
        }
        if !self.record.sources.contains(&name) {
            self.record.sources.push(name.clone());
        }
        Ok(match reply() {
            Ok(value) => Asked::Got(value),
            Err(failure) if failure.kind == FailureKind::NotConfigured => Asked::Nothing,
            Err(failure)
                if matches!(
                    failure.kind,
                    FailureKind::Offline | FailureKind::RateLimited
                ) =>
            {
                self.failed(&name, what, &failure);
                self.down.insert(name);
                Asked::NoAnswer
            }
            Err(failure) if failure.is_transient() => {
                self.failed(&name, what, &failure);
                Asked::NoAnswer
            }
            Err(_) => Asked::Nothing,
        })
    }

    /// The source an entry is linked to, else the first configured one for
    /// its type that knows the title; `None` when nobody does.
    fn source_for(&mut self, entry: &Entry) -> Result<Option<(&'static str, String)>, Stopped> {
        if let Some(id) = &entry.source
            && let Some(source) = self.service.source_of(id)
        {
            return Ok(Some((source.name(), id.clone())));
        }
        let sources: Vec<&dyn Source> = self.service.sources_for(entry.media);
        for source in sources {
            let reply = || {
                source.match_title(
                    &entry.title,
                    entry.media,
                    entry.year(),
                    entry.creator.as_deref(),
                )
            };
            if let Asked::Got(Some(found)) = self.ask(source, "matching a title", reply)? {
                return Ok(Some((source.name(), found.source)));
            }
        }
        Ok(None)
    }

    fn first_found(&self, key: &str) -> Date {
        self.previous
            .items
            .iter()
            .find(|item| item.key == key)
            .map_or(self.today, |item| item.found)
    }

    fn previous_description(&self, key: &str) -> Option<String> {
        self.previous
            .items
            .iter()
            .find(|item| item.key == key && !item.description.is_empty())
            .map(|item| item.description.clone())
    }

    /// The next season of every show and anime series followed, and linked
    /// to a lookup: daily with a season still to come, else in its share.
    fn seasons(&mut self, ask: bool) -> Result<(), Stopped> {
        for show in self.shows() {
            let owner = follows::key_of(Follow::Shows, &show.id);
            self.owners.insert(owner.clone());
            if !ask || !self.show_due(show) {
                continue;
            }
            self.progress.tick();
            let Some((_, id)) = self.source_for(show)? else {
                continue;
            };
            let Some(source) = self.service.source_of(&id) else {
                continue;
            };
            // Seasons set by hand: no source touches them, so none is
            // asked about them.
            if lookup::split::by_hand(show.season_list()) {
                self.forget_missing(&show.id);
                self.record.splits.remove(&show.id);
                self.answered(&owner, Vec::new());
                continue;
            }
            let listed = match self.ask(source, "a show's seasons", || source.seasons(&id))? {
                Asked::Got(Some(listed)) => listed,
                Asked::Got(None) | Asked::Nothing => {
                    self.answered(&owner, Vec::new());
                    continue;
                }
                Asked::NoAnswer => continue,
            };
            // The seasons as the split the show's are in has them: its
            // `seasons_from`, else the split its seasons' shape fits (the
            // phone's season check, rule for rule), so a season found
            // here has the number both apps give it. A split that could
            // not be told, or that its provider no longer has, leaves the
            // show as it is.
            let today = self.today;
            let linked = Entry {
                source: Some(id.clone()),
                ..show.clone()
            };
            let split = || lookup::split::in_split(source, &linked, &listed, today);
            let in_split = match self.ask(source, "a show's seasons", split)? {
                Asked::Got(Some(in_split)) => in_split,
                Asked::Got(None) | Asked::Nothing | Asked::NoAnswer => continue,
            };
            // The coming parts of its seasons, in the lookup's own split
            // only (a part is its own season elsewhere), so "Season 3,
            // Part 2" is a part of the season 3 the details show. With no
            // answer the show keeps the parts it had.
            if show.media == MediaType::Anime && in_split.own {
                let parts = || source.season_parts(&id, today);
                if let Asked::Got(found) = self.ask(source, "a season's later parts", parts)? {
                    let mine = self.parts.iter().filter(|part| part.entry_id == show.id);
                    let before: Vec<ComingPart> = mine.cloned().collect();
                    let mine = season_parts::after_check(&show.id, &before, &found, today);
                    if mine != before {
                        self.parts = season_parts::replaced(&self.parts, &show.id, mine);
                    }
                }
            } else {
                // In another split a source's "season 3, part 2" is not
                // this show's season 3: no numbered part is recorded, and
                // those it had go. Episodes the source dates that the
                // split has no season for are recorded without a number
                // ("New episodes"; the phone's `_newEpisodes`). With no
                // answer the show keeps what it had.
                let found = if show.media == MediaType::Anime {
                    let parts = || source.season_parts(&id, today);
                    match self.ask(source, "a season's later parts", parts)? {
                        Asked::Got(found) => Some(found),
                        Asked::Nothing => Some(Vec::new()),
                        Asked::NoAnswer => None,
                    }
                } else {
                    Some(Vec::new())
                };
                if let Some(found) = found {
                    let mine = self.parts.iter().filter(|part| part.entry_id == show.id);
                    let before: Vec<ComingPart> = mine.cloned().collect();
                    let mine: Vec<ComingPart> = season_parts::unplaced(
                        &show.id,
                        &listed.seasons,
                        &found,
                        &in_split.seasons,
                        show.season_list(),
                        today,
                    )
                    .into_iter()
                    .collect();
                    if mine != before {
                        self.parts = season_parts::replaced(&self.parts, &show.id, mine);
                    }
                }
            }
            // What the phone's season check writes (the entry's own lookup
            // id only: a show matched by its title is not written to).
            let writes = show.source.as_deref() == Some(id.as_str());
            // A split told by the seasons' shape is kept for the show's
            // next change to write, so it is not guessed again.
            match in_split.found.clone().filter(|_| writes) {
                Some(found) => self.record.splits.insert(show.id.clone(), found),
                None => self.record.splits.remove(&show.id),
            };
            // The split the seasons found here are numbered in, kept on
            // each so one found before the show's split changes is told.
            let split_id = show
                .seasons_from
                .clone()
                .or_else(|| in_split.from.clone())
                .or_else(|| in_split.found.clone());
            let after = self.season_changes(
                show,
                &in_split,
                split_id.as_deref(),
                listed.canceled,
                writes,
            );
            let mut items = Vec::new();
            for season in &after {
                if !season.is_ahead(&after, self.today) {
                    continue;
                }
                let key = crate::upcoming::key_of(&show.id, Some(season.season));
                items.push(Found {
                    media: show.media,
                    title: show.title.clone(),
                    sub: Some(format!("Season {}", season.season)),
                    creator: show.creator.clone(),
                    released: season.released,
                    dates: None,
                    listed: None,
                    why: format!("Next season of {}", show.title),
                    description: show.description.clone(),
                    found: self.first_found(&key),
                    owner: owner.clone(),
                    owner_name: show.title.clone(),
                    key,
                    source: id.clone(),
                    provider: source.name().to_owned(),
                    cover_url: None,
                    split: split_id.clone(),
                    kind: Kind::Season {
                        show: show.id.clone(),
                        number: season.season,
                    },
                    reasons: Vec::new(),
                    also: Vec::new(),
                });
            }
            self.answered(&owner, items);
        }
        if ask && self.complete {
            // A show whose status its seasons no longer give: a season
            // came out. The operations above write it for their shows.
            for show in &self.library.entries {
                let mut now = show.clone();
                now.refresh_status(self.today);
                if now.status != show.status && !self.touched.contains(&show.id) {
                    self.operations.push(Operation::RefreshShowStatus {
                        id: show.id.clone(),
                        today: self.today,
                    });
                }
            }
        }
        Ok(())
    }

    /// The seasons of `id` are no longer held missing.
    fn forget_missing(&mut self, id: &str) {
        let prefix = format!("{id}#");
        self.record.missing.retain(|key| !key.starts_with(&prefix));
    }

    /// What the lookup's list (`in_split`, the show's seasons as its
    /// split has them now) changes on `show`, as the phone's season check
    /// decides it: seasons numbered above the show's highest, dated or
    /// only announced (`split::listable`, in the split `from`), are added, marked new on a show that had seasons (a show
    /// that had none gets them quietly, with the split they are in);
    /// seasons not out yet that were not added by hand get the lookup's
    /// date; and such a season missing from the list, or on a show
    /// canceled there, on two checks in a row is removed when it has no
    /// status and asked about when it has one. With `writes` off nothing
    /// is written. Returns the show's seasons as they are after it, for
    /// the rows of those still to come.
    fn season_changes(
        &mut self,
        show: &Entry,
        in_split: &lookup::split::InSplit,
        from: Option<&str>,
        canceled: bool,
        writes: bool,
    ) -> Vec<Season> {
        let today = self.today;
        let existing = show.season_list();
        let highest = existing.iter().map(|s| s.season).max().unwrap_or(0);
        let fetched = lookup::split::listable(&in_split.seasons, from);
        let added: Vec<Season> = fetched
            .iter()
            .filter(|s| s.season > highest)
            // Nothing of a canceled show is on its way.
            .filter(|s| !canceled || !s.is_ahead(&fetched, today))
            .map(|s| Season {
                fresh: (!existing.is_empty()).then_some(true),
                ..s.clone()
            })
            .collect();
        let mut after: Vec<Season> = existing.to_vec();
        after.extend(added.iter().cloned());
        if !writes {
            return after;
        }
        if !added.is_empty() {
            self.operations.push(Operation::AddSeasons {
                id: show.id.clone(),
                seasons: added.clone(),
                from: in_split.from.clone().filter(|_| existing.is_empty()),
                today,
            });
        }
        let listed = |number: u32| in_split.seasons.iter().find(|s| s.season == number);
        let open = |s: &&Season| s.manual != Some(true) && s.is_ahead(existing, today);
        let mut redated = Vec::new();
        for season in existing.iter().filter(open) {
            let date = listed(season.season).and_then(|s| s.released);
            if date.is_some() && date != season.released {
                redated.push(Season {
                    season: season.season,
                    released: date,
                    status: None,
                    fresh: None,
                    manual: None,
                });
            }
        }
        for season in &mut after {
            if let Some(new) = redated.iter().find(|d| d.season == season.season) {
                season.released = new.released;
            }
        }
        if !redated.is_empty() {
            self.operations.push(Operation::SetSeasonDates {
                id: show.id.clone(),
                dates: redated.clone(),
                today,
            });
        }
        let prefix = format!("{}#", show.id);
        let before: BTreeSet<String> = self.previous.missing.iter().cloned().collect();
        self.record.missing.retain(|key| !key.starts_with(&prefix));
        for season in existing.iter().filter(open) {
            if !canceled && listed(season.season).is_some() {
                continue;
            }
            let key = format!("{prefix}{}", season.season);
            self.record.missing.insert(key.clone());
            if !before.contains(&key) {
                continue;
            }
            if season.status.is_some() {
                self.dropped.push((show.id.clone(), season.season));
            } else {
                self.operations.push(Operation::RemoveSeason {
                    id: show.id.clone(),
                    season: season.season,
                    today,
                });
                after.retain(|s| s.season != season.season);
            }
        }
        if !added.is_empty() || !redated.is_empty() {
            self.touched.insert(show.id.clone());
        }
        after
    }

    /// The parts of the series `lead` is in: the stored list unless it is
    /// due (a week old, or a day with a part still to come), then the
    /// provider's, with the stored list standing in when it does not answer.
    fn series_list(
        &mut self,
        lead: &Entry,
        name: &str,
    ) -> Result<Option<(String, SeriesParts)>, Stopped> {
        let id = match self.source_for(lead)? {
            Some((_, id)) => id,
            // The fixture's parts carry no ids, and the fake goes by name.
            None if self.service.is_instant() => String::new(),
            None => return Ok(None),
        };
        let now = Timestamp::now();
        let stored = self.stores.read_series(&id);
        let usable = stored.as_ref().filter(|s| s.asked.as_deref() == Some(name));
        if let Some(stored) = usable {
            let age = now.0 - stored.fetched.0;
            let coming = stored
                .series
                .parts
                .iter()
                .any(|p| p.release().is_some_and(|r| !r.is_released_on(self.today)));
            if age < SERIES_UPCOMING_REFRESH || (age < SERIES_REFRESH && !coming) {
                return Ok(Some((id, stored.series.clone())));
            }
        }
        let stored = stored.map(|s| s.series);
        let Some(source) = self.service.source_of(&id) else {
            return Ok(stored.map(|series| (id, series)));
        };
        let reply = || source.series_parts(&id, Some(name));
        let parts = match self.ask(source, "a series' parts", reply)? {
            Asked::Got(Some(parts)) if !parts.parts.is_empty() => {
                self.stores.write_series(&id, &parts, now, Some(name));
                Some(parts)
            }
            _ => stored,
        };
        Ok(parts.map(|series| (id, series)))
    }

    /// A part's edition in the languages read; `None` keeps it as listed.
    fn edition(&mut self, source_id: &str) -> Result<Option<lookup::EditionRelease>, Stopped> {
        let Some(source) = self.service.source_of(source_id) else {
            return Ok(None);
        };
        let languages = self.languages.clone();
        let reply = || source.edition_release(source_id, &languages);
        match self.ask(source, "a book's editions", reply)? {
            Asked::Got(edition) => Ok(edition),
            _ => Ok(None),
        }
    }

    /// The parts of a series without a date that Discover lists, by their
    /// place in `listed`, each with the date its own record has by now
    /// (`lookup::announced` has the rule). A part in the library
    /// (`owned`), or one whose provider gives no answer, is not listed.
    fn undated_parts(
        &mut self,
        listed: &[SeriesPart],
        owned: &[&Entry],
        media: MediaType,
    ) -> Result<BTreeMap<usize, Option<Released>>, Stopped> {
        let today = self.today;
        let parts = || listed.iter().filter(|part| !part.extra);
        let coming = parts().any(|p| p.release().is_some_and(|r| !r.is_released_on(today)))
            || owned.iter().any(|e| {
                e.status == EntryStatus::Want
                    && e.standing_by(e.released, today) != crate::model::Standing::Out
            });
        // The number of the last part that is out.
        let out = parts().filter(|p| p.release().is_some_and(|r| r.is_released_on(today)));
        let out = out.filter_map(|p| p.number).max();
        let mut undated = Vec::new();
        for (at, part) in listed.iter().enumerate() {
            if part.extra || part.release().is_some() || is_owned(owned, part) {
                continue;
            }
            let found = if media == MediaType::Books {
                self.book_announced(part, out, owned)?
            } else {
                self.part_announced(part)?
            };
            let found = found.filter(|a| a.released.is_none_or(|r| !r.is_released_on(today)));
            // A date the list did not have: it is on its way.
            undated.push((
                at,
                found.map(|a| Announced {
                    stage: match a.stage {
                        Stage::Canceled => Stage::Canceled,
                        _ if a.released.is_some() => Stage::Production,
                        stage => stage,
                    },
                    ..a
                }),
            ));
        }
        let stages: Vec<Option<Announced>> = undated.iter().map(|(_, found)| *found).collect();
        Ok(undated
            .into_iter()
            .zip(announced::undated_parts(coming, &stages))
            .filter(|(_, listed)| *listed)
            .map(|((at, found), _)| (at, found.and_then(|a| a.released)))
            .collect())
    }

    /// How far along a movie or a game of a series is, by its own record.
    fn part_announced(&mut self, part: &SeriesPart) -> Result<Option<Announced>, Stopped> {
        let Some(id) = &part.source else {
            return Ok(None);
        };
        let Some(source) = self.service.source_of(id) else {
            return Ok(None);
        };
        let platform = self.settings.platform.clone();
        let reply = || source.announced(id, platform.as_deref());
        Ok(match self.ask(source, "a part's stage", reply)? {
            Asked::Got(found) => found,
            _ => None,
        })
    }

    /// The same for a book, whose sources give no stage and often no date
    /// for one long out: it is the next one planned when it is numbered
    /// after every part that is `out` and no edition of it is found.
    fn book_announced(
        &mut self,
        part: &SeriesPart,
        out: Option<u32>,
        owned: &[&Entry],
    ) -> Result<Option<Announced>, Stopped> {
        if part.number.is_none() || part.number <= out {
            return Ok(None);
        }
        let creator = part
            .creator
            .as_deref()
            .or_else(|| owned.iter().find_map(|e| e.creator.as_deref()));
        let mut released = None;
        for source in self.service.sources_for(MediaType::Books) {
            let reply = || source.match_title(&part.title, MediaType::Books, None, creator);
            match self.ask(source, "a book of a series", reply)? {
                Asked::Got(found) => released = found.and_then(|m| m.released),
                Asked::Nothing => {}
                Asked::NoAnswer => return Ok(None),
            }
            if released.is_some() {
                break;
            }
        }
        Ok(Some(Announced {
            stage: Stage::Planned,
            released,
            listed: true,
        }))
    }

    /// The next part of every followed series: one with a part Done or In
    /// progress (Want alone is not following, as on the phone) and not
    /// unticked; daily with a dated part recorded, else in its share.
    fn series(&mut self, ask: bool) -> Result<(), Stopped> {
        for group in self.series_followed() {
            let follows::SeriesGroup {
                media,
                name,
                key,
                parts,
            } = group;
            let owner = follows::key_of(Follow::Series, &key);
            self.owners.insert(owner.clone());
            if !ask || !self.series_due(&key) {
                continue;
            }
            self.progress.tick();
            let lead = parts
                .iter()
                .copied()
                .find(|p| p.source.is_some())
                .unwrap_or(parts[0]);
            let before = self.complete;
            let Some((id, listed)) = self.series_list(lead, &name)? else {
                if self.complete == before {
                    self.answered(&owner, Vec::new());
                }
                continue;
            };
            let source = self.service.source_of(&id);
            let provider = source.map(|s| s.name()).unwrap_or_default();
            let display = Series::display_name(&listed.name);
            let in_library = parts.len();
            let undated = self.undated_parts(&listed.parts, &parts, media)?;
            let mut items = Vec::new();
            for (at, part) in listed.parts.into_iter().enumerate() {
                if part.extra || is_owned(&parts, &part) {
                    continue;
                }
                let dated = part.release();
                if dated.is_none() && !undated.contains_key(&at) {
                    continue;
                }
                let mut released = dated.or_else(|| undated.get(&at).copied().flatten());
                let out = released.is_some_and(|r| r.is_released_on(self.today));
                // A book out within the last year may still be to come in
                // the languages read.
                let asks_edition = media == MediaType::Books
                    && !self.languages.is_empty()
                    && part.source.is_some()
                    && dated.is_some()
                    && (!out || lookup::is_recent_or_ahead(released, self.today, EDITION_WINDOW));
                // A game out elsewhere within the last year may still be
                // to come on the default platform.
                let asks_platform = media == MediaType::Games
                    && self.settings.platform.is_some()
                    && part.source.is_some()
                    && dated.is_some()
                    && (!out || lookup::is_recent_or_ahead(released, self.today, EDITION_WINDOW));
                if !upcoming::is_in_discover(released, self.today)
                    && !asks_edition
                    && !asks_platform
                {
                    continue;
                }
                if asks_edition
                    && let Some(part_source) = &part.source
                    && let Some(edition) = self.edition(part_source)?
                {
                    if !edition.in_languages {
                        continue;
                    }
                    released = edition.released.or(released);
                }
                // A game is dated by the default platform when it is
                // listed for it: no date while it has none there.
                if asks_platform
                    && let Some(part_source) = &part.source
                    && let Some(games) = self.service.source_of(part_source)
                    && let Asked::Got(Some(game)) =
                        self.ask(games, "a game's release", || games.game(part_source))?
                {
                    if game.stage == Some(Stage::Canceled) {
                        continue;
                    }
                    released = game.released_for(self.settings.platform.as_deref());
                }
                if !upcoming::is_in_discover(released, self.today) {
                    continue;
                }
                let key = part.source.clone().unwrap_or_else(|| {
                    format!(
                        "part:{}:{}",
                        media.key(),
                        lookup::text::title_key(&part.title)
                    )
                });
                let description = match (&part.source, self.previous_description(&key), source) {
                    (_, Some(description), _) => description,
                    (Some(part_source), None, Some(source)) => {
                        let probe = Match::new(media, part.title.clone(), part_source.clone());
                        match self.ask(source, "a part's details", || source.details(&probe))? {
                            Asked::Got(full) => full.description,
                            _ => String::new(),
                        }
                    }
                    _ => String::new(),
                };
                items.push(Found {
                    media,
                    title: part.title.clone(),
                    sub: None,
                    creator: part.creator.clone().or_else(|| lead.creator.clone()),
                    released,
                    dates: None,
                    listed: None,
                    why: format!("Part of {display} · {in_library} in your library"),
                    description,
                    found: self.first_found(&key),
                    owner: owner.clone(),
                    owner_name: display.clone(),
                    source: key.clone(),
                    key,
                    provider: provider.to_owned(),
                    cover_url: part.cover.clone(),
                    split: None,
                    kind: Kind::Part {
                        series: display.clone(),
                    },
                    reasons: Vec::new(),
                    also: Vec::new(),
                });
            }
            self.answered(&owner, items);
        }
        Ok(())
    }

    /// Titles of other types named after a followed series (the phone's
    /// franchise check, its DESIGN.md 10c of 2026-11-29): a series' parts
    /// come from the lookup of its own type, and a TMDB collection holds
    /// movies only, so the show Blade Runner 2099 never came up for the
    /// Blade Runner movies. Every followed series whose name is worth
    /// searching (`is_searched`) is searched by name in the other types,
    /// daily with a dated title recorded, else in its share. A hit is kept
    /// when its title holds the name as whole words and something else says
    /// that it is of the series (`lookup::evidence`), it is still ahead or
    /// out within the last month (without a date only a game,
    /// `lookup::announced`), and it is not a part of the series or in the
    /// library. A book needs an edition in the languages read.
    fn franchises(&mut self, ask: bool) -> Result<(), Stopped> {
        let library = self.library;
        let owned: HashSet<&str> = library
            .entries
            .iter()
            .filter_map(|e| e.source.as_deref())
            .collect();
        'series: for group in self.series_followed() {
            if !ask || !self.franchise_due(&group) {
                continue;
            }
            let owner = follows::key_of(Follow::Series, &group.key);
            self.progress.tick();
            let display = Series::display_name(&group.name);
            let in_library = group.parts.len();
            // What the series is known to hold, from the list the series
            // check stored: never asked for here.
            let lead = group
                .parts
                .iter()
                .copied()
                .find(|p| p.source.is_some())
                .unwrap_or(group.parts[0]);
            let stored = self
                .stores
                .read_series(lead.source.as_deref().unwrap_or_default())
                .map(|stored| stored.series.parts)
                .unwrap_or_default();
            let mut facts = facts_of(library, &group, &display);
            facts.parts.extend(stored.iter().map(|p| p.title.clone()));
            // Whether the makers the lookup knows were asked for.
            let mut asked_makers = false;
            let listed: HashSet<String> = stored.into_iter().filter_map(|p| p.source).collect();
            let mut items: Vec<Found> = Vec::new();
            for media in FRANCHISE_TYPES {
                if media == group.media {
                    continue;
                }
                let sources: Vec<&dyn Source> = self.service.sources_for(media);
                for source in sources {
                    let reply = || source.search(&display, media, FRANCHISE_HITS);
                    let hits = match self.ask(source, "titles named after a series", reply)? {
                        Asked::Got(hits) => hits,
                        Asked::Nothing => continue,
                        // The series stays as it was recorded.
                        Asked::NoAnswer => continue 'series,
                    };
                    if let Some(failure) = &hits.failure {
                        // Books ask two providers: what answered counts,
                        // and the day runs again for the one that did not.
                        self.failed(source.name(), "titles named after a series", failure);
                    }
                    for mut hit in hits.matches {
                        // A game without a date for the owner's platform.
                        let platform = self.settings.platform.as_deref();
                        let undated = media == MediaType::Games
                            && Announced::of_game(&hit, platform).is_listed(Via::Name, true);
                        let today = self.today;
                        let ahead = |released: Option<Released>| match released {
                            None => undated,
                            _ => upcoming::is_in_discover(released, today),
                        };
                        if hit.media != media
                            || !lookup::text::names_series(&hit.title, &display)
                            || owned.contains(hit.source.as_str())
                            || listed.contains(&hit.source)
                            || items.iter().any(|item| item.key == hit.source)
                            || !ahead(hit.released)
                        {
                            continue;
                        }
                        let mut dates = None;
                        if media == MediaType::Books && !self.languages.is_empty() {
                            if let Some(edition) = self.edition(&hit.source)? {
                                if !edition.in_languages {
                                    continue;
                                }
                                if edition.released.is_some() {
                                    hit.released = edition.released;
                                }
                            }
                        } else if media == MediaType::Games {
                            if hit.stage == Some(Stage::Canceled) {
                                continue;
                            }
                            hit.released = hit.released_for(platform);
                        } else if media == MediaType::Movies {
                            let reply = || source.movie_dates(&hit.source);
                            if let Asked::Got(Some(found)) =
                                self.ask(source, "a movie's dates", reply)?
                                && let Some(first) = found.first()
                            {
                                hit.released = Some(first);
                                dates = Some(found);
                            }
                        }
                        if !ahead(hit.released) && !is_kept_dated(dates, today) {
                            continue;
                        }
                        let title = match self.ask(source, "what series a title is of", || {
                            source.evidence(&hit)
                        })? {
                            Asked::Got(title) => title,
                            Asked::Nothing => TitleFacts::of(&hit),
                            Asked::NoAnswer => continue 'series,
                        };
                        if !evidence::belongs(&title, &facts) {
                            // Who made the series, as its own lookup says.
                            if asked_makers {
                                continue;
                            }
                            asked_makers = true;
                            match self.makers(lead)? {
                                Some(makers) => facts.makers.extend(makers),
                                None => continue 'series,
                            }
                            if !evidence::belongs(&title, &facts) {
                                continue;
                            }
                        }
                        items.push(Found {
                            media,
                            title: hit.title.clone(),
                            sub: None,
                            creator: hit.creator.clone(),
                            released: hit.released,
                            dates,
                            listed: None,
                            why: format!(
                                "In the {} series you follow · {in_library} in your library",
                                display.strip_prefix("The ").unwrap_or(&display)
                            ),
                            description: hit.description.clone(),
                            found: self.first_found(&hit.source),
                            owner: owner.clone(),
                            owner_name: display.clone(),
                            source: hit.source.clone(),
                            key: hit.source.clone(),
                            provider: source.name().to_owned(),
                            cover_url: hit.cover_url.clone(),
                            split: None,
                            kind: Kind::Franchise {
                                series: display.clone(),
                            },
                            reasons: Vec::new(),
                            also: Vec::new(),
                        });
                    }
                }
            }
            self.answered_franchise(&owner, items);
        }
        Ok(())
    }

    /// Who made `lead`, a part of a series, by the lookup's own record;
    /// `None` when it gave no answer.
    fn makers(&mut self, lead: &Entry) -> Result<Option<Vec<String>>, Stopped> {
        let Some(id) = &lead.source else {
            return Ok(Some(Vec::new()));
        };
        let Some(source) = self.service.source_of(id) else {
            return Ok(Some(Vec::new()));
        };
        let probe = Match::new(lead.media, lead.title.clone(), id.clone());
        Ok(
            match self.ask(source, "who made a series", || source.details(&probe))? {
                Asked::Got(full) => Some(TitleFacts::of(&full).people),
                Asked::Nothing => Some(Vec::new()),
                Asked::NoAnswer => None,
            },
        )
    }

    /// Whether the creator is on: the settings, and a creator no longer
    /// active only when ticked anyway.
    fn is_on(&self, creator: &Creator) -> bool {
        let kind = Follow::from(creator.kind);
        let inactive = self
            .record
            .creators
            .get(&creator.key())
            .is_some_and(|status| status.inactive.is_some());
        self.settings
            .is_followed(kind, &creator.id, kind.default_on() && !inactive)
    }

    fn status_wanted(&self, key: &str) -> bool {
        self.record
            .creators
            .get(key)
            .is_none_or(|status| status.checked_on.days_until(self.today) >= STATUS_DAYS)
    }

    /// Who is no longer active, for many names at once, before the creators
    /// are gone through one by one. Not knowing is no reason to skip them,
    /// but a batch Wikidata did not answer leaves the run incomplete and
    /// its creators in `Classified::unknown`, to be asked again.
    fn inactive(&mut self, due: &[&Creator]) -> Result<Classified, Stopped> {
        let mut result = Classified::default();
        for kind in FollowKind::ALL {
            // TMDB says it itself for people it credits.
            if matches!(kind, FollowKind::Directors | FollowKind::Actors) {
                continue;
            }
            let of_kind: Vec<&&Creator> = due
                .iter()
                .filter(|c| c.kind == kind && self.status_wanted(&c.key()))
                .collect();
            let sources: Vec<&dyn Source> = self
                .service
                .sources()
                .iter()
                .map(|s| s.as_ref())
                .filter(|s| s.is_configured())
                .collect();
            for batch in of_kind.chunks(INACTIVE_BATCH) {
                let names: Vec<String> = batch.iter().map(|c| c.name.clone()).collect();
                if self.stopped() {
                    return Err(Stopped);
                }
                // Wikidata's answer through the source that has it. A
                // refusal says nothing about that source itself, so it is
                // not marked down, but the run is not complete either.
                let mut answer = None;
                for source in &sources {
                    match source.inactive_of(kind, &names) {
                        Ok(Some(found)) => {
                            answer = Some(found);
                            break;
                        }
                        Ok(None) => {}
                        Err(failure) => {
                            if failure.kind != FailureKind::NotConfigured {
                                self.failed("Wikidata", "who is no longer active", &failure);
                            }
                            break;
                        }
                    }
                }
                for creator in batch {
                    match &answer {
                        Some(found) => {
                            if let Some(why) = found.get(&creator.name) {
                                result.found.insert(creator.key(), why.clone());
                            }
                        }
                        None => {
                            result.unknown.insert(creator.key());
                        }
                    }
                }
            }
        }
        Ok(result)
    }

    /// New work by the followed creators, each in its share: an author's
    /// books, an artist's albums, a director's or an actor's movies and
    /// shows, a studio's movies or games.
    fn creators(&mut self, ask: bool) -> Result<(), Stopped> {
        let (followed, others) = self.creators_split();
        for creator in &followed {
            self.owners.insert(creator.key());
        }
        if !ask {
            return Ok(());
        }
        let due: Vec<&Creator> = followed.iter().filter(|c| self.creator_due(c)).collect();
        // Who is not followed is still asked who they are, so the
        // Following window can list them under No longer active.
        let unfollowed: Vec<&Creator> = others.iter().filter(|c| self.status_due(c)).collect();
        let asked: Vec<&Creator> = due.iter().chain(&unfollowed).copied().collect();
        let classified = self.inactive(&asked)?;
        let said = |key: &str| {
            if classified.unknown.contains(key) {
                Classification::Unknown
            } else {
                Classification::Known(classified.found.get(key))
            }
        };
        for creator in due {
            self.progress.tick();
            self.creator(creator, said(&creator.key()))?;
        }
        for creator in unfollowed {
            self.progress.tick();
            self.status_only(creator, said(&creator.key()))?;
        }
        Ok(())
    }

    /// The sources that are set up and know creators of this kind. A
    /// studio with games alone in the library is asked of the sources that
    /// have games, one without any of the others: TMDB has a company of
    /// almost every name, and IGDB would never be asked.
    fn creator_sources(&self, creator: &Creator) -> Vec<&'a dyn Source> {
        let games = |e: &&Entry| e.media == MediaType::Games;
        let only_games = creator.entries.iter().all(games);
        let no_games = !creator.entries.iter().any(games);
        self.service
            .sources()
            .iter()
            .map(|s| s.as_ref())
            .filter(|s| s.is_configured() && s.creator_kinds().contains(&creator.kind))
            .filter(|s| {
                let has = |media: &MediaType| s.types().contains(media);
                creator.kind != FollowKind::Studios
                    || (!only_games || has(&MediaType::Games))
                        && (!no_games || has(&MediaType::Movies))
            })
            .collect()
    }

    /// What is known of a creator now: the provider's id and why they are
    /// no longer active, from what was just asked and what was known.
    fn status_of(
        &self,
        known: Option<CreatorStatus>,
        found: Option<lookup::CreatorMatch>,
        inactive: Classification,
    ) -> CreatorStatus {
        CreatorStatus {
            provider_id: found
                .as_ref()
                .map(|hit| hit.provider_id.clone())
                .or_else(|| known.as_ref().and_then(|k| k.provider_id.clone())),
            inactive: inactive
                .found()
                .cloned()
                .or_else(|| found.and_then(|hit| hit.inactive))
                .or_else(|| known.and_then(|k| k.inactive)),
            // Not asked of Wikidata: already due again, so the next
            // run asks rather than taking them as alive for 90 days.
            checked_on: match inactive {
                Classification::Unknown => self.today.add_days(-STATUS_DAYS),
                Classification::Known(_) => self.today,
            },
        }
    }

    /// A creator who is not followed: only whether they are still active.
    /// Wikidata has said it for an author, an artist or a studio; TMDB
    /// says it with a director's or an actor's own record.
    fn status_only(&mut self, creator: &Creator, inactive: Classification) -> Result<(), Stopped> {
        let key = creator.key();
        let known = self.record.creators.get(&key).cloned();
        let mut found = None;
        if matches!(creator.kind, FollowKind::Directors | FollowKind::Actors) {
            for source in self.creator_sources(creator) {
                let reply = || source.find_creator(creator.kind, &creator.name);
                match self.ask(source, "finding a creator", reply)? {
                    Asked::Got(Some(hit)) => {
                        found = Some(hit);
                        break;
                    }
                    Asked::NoAnswer => return Ok(()),
                    _ => {}
                }
            }
        }
        let status = self.status_of(known, found, inactive);
        self.record.creators.insert(key.clone(), status);
        self.record.asked.insert(status_key(&key));
        self.save();
        Ok(())
    }

    fn creator(&mut self, creator: &Creator, inactive: Classification) -> Result<(), Stopped> {
        let key = creator.key();
        let sources = self.creator_sources(creator);
        if sources.is_empty() {
            return Ok(());
        }
        // An id of a source this creator is not asked of (a game studio
        // taken for TMDB's company of that name) is looked up again.
        let known = self.record.creators.get(&key).cloned();
        let misplaced = (known.as_ref())
            .and_then(|status| status.provider_id.as_ref())
            .is_some_and(|id| !sources.iter().any(|s| s.issued(id)));
        if misplaced || self.status_wanted(&key) {
            let mut known = known;
            if misplaced && let Some(known) = &mut known {
                known.provider_id = None;
            }
            let mut found = None;
            for &source in &sources {
                let reply = || source.find_creator(creator.kind, &creator.name);
                match self.ask(source, "finding a creator", reply)? {
                    Asked::Got(Some(hit)) => {
                        found = Some(hit);
                        break;
                    }
                    Asked::NoAnswer => return Ok(()),
                    _ => {}
                }
            }
            let status = self.status_of(known, found, inactive);
            self.record.creators.insert(key.clone(), status);
        }
        // Just learned to be no longer active: off too, unless ticked.
        if !self.is_on(creator) {
            self.owners.remove(&key);
            self.answered(&key, Vec::new());
            return Ok(());
        }
        let Some(provider_id) = self
            .record
            .creators
            .get(&key)
            .and_then(|status| status.provider_id.clone())
        else {
            self.answered(&key, Vec::new());
            return Ok(());
        };
        let mut matches: Vec<(&dyn Source, Match)> = Vec::new();
        for &source in &sources {
            // A studio's TMDB id is not asked of IGDB.
            if !source.issued(&provider_id) {
                continue;
            }
            let today = self.today;
            let reply = || source.creator_releases(&provider_id, creator.kind, today);
            match self.ask(source, "a creator's new work", reply)? {
                Asked::Got(found) => matches.extend(found.into_iter().map(|m| (source, m))),
                Asked::Nothing => {}
                Asked::NoAnswer => return Ok(()),
            }
        }
        let mut items = Vec::new();
        let mut seen = BTreeSet::new();
        for (source, mut hit) in matches {
            if !seen.insert(hit.source.clone()) {
                continue;
            }
            let mut dates = None;
            if hit.media == MediaType::Books && !self.languages.is_empty() {
                if let Some(edition) = self.edition(&hit.source)? {
                    if !edition.in_languages {
                        continue;
                    }
                    if let Some(title) = edition
                        .title
                        .filter(|title| other_script(&hit.title, title))
                    {
                        if hit
                            .creator
                            .as_deref()
                            .is_none_or(|by| other_script(by, &title))
                        {
                            hit.creator = Some(creator.name.clone());
                        }
                        hit.title = title;
                    }
                    if edition.released.is_some() {
                        hit.released = edition.released;
                    }
                }
            } else if hit.media == MediaType::Games {
                let platform = self.settings.platform.as_deref();
                let found = Announced::of_game(&hit, platform);
                if hit.stage == Some(Stage::Canceled)
                    || (found.released.is_none() && !found.is_listed(Via::Person, true))
                {
                    continue;
                }
                hit.released = found.released;
            } else if hit.media == MediaType::Movies {
                let reply = || source.movie_dates(&hit.source);
                if let Asked::Got(Some(found)) = self.ask(source, "a movie's dates", reply)?
                    && let Some(first) = found.first()
                {
                    hit.released = Some(first);
                    dates = Some(found);
                }
            }
            if !is_kept(hit.released, dates, self.today) {
                continue;
            }
            let found_key = hit.source.clone();
            let count = creator.entries.len();
            let noun = match (hit.media, count) {
                (MediaType::Books, 1) => "1 book".to_owned(),
                (MediaType::Books, n) => format!("{n} books"),
                (_, 1) => "1 title".to_owned(),
                (_, n) => format!("{n} titles"),
            };
            items.push(Found {
                media: hit.media,
                title: hit.title.clone(),
                sub: None,
                creator: hit.creator.clone().or_else(|| Some(creator.name.clone())),
                released: hit.released,
                dates,
                listed: None,
                why: match &hit.credit_role {
                    Some(role) => format!("{} is in your library · {noun} · {role}", creator.name),
                    None => format!("{} is in your library · {noun}", creator.name),
                },
                description: hit.description.clone(),
                found: self.first_found(&found_key),
                owner: key.clone(),
                owner_name: creator.name.clone(),
                source: found_key.clone(),
                key: found_key,
                provider: source.name().to_owned(),
                cover_url: hit.cover_url.clone(),
                split: None,
                kind: Kind::Creator,
                reasons: Vec::new(),
                also: Vec::new(),
            });
        }
        self.answered(&key, items);
        Ok(())
    }
}

/// Whether a part of a series is one of its entries in the library.
fn is_owned(owned: &[&Entry], part: &SeriesPart) -> bool {
    owned.iter().any(|e| {
        (part.source.is_some() && e.source == part.source)
            || lookup::text::same_title(&e.title, &part.title)
    })
}

/// Whether one of a movie's `dates` keeps it (`is_kept`).
fn is_kept_dated(dates: Option<MovieDates>, today: Date) -> bool {
    dates.is_some_and(|d| is_kept(d.first(), dates, today))
}

/// What the library says of a followed series: its parts' titles, and who
/// they are by, from the creator field and the tags for people and studios.
fn facts_of(library: &Library, group: &follows::SeriesGroup, display: &str) -> SeriesFacts {
    let mut makers = BTreeSet::new();
    for part in &group.parts {
        makers.extend(lookup::text::split_creators(
            part.creator.as_deref().unwrap_or_default(),
        ));
        let made = [
            TagCategory::Authors,
            TagCategory::Directors,
            TagCategory::Studios,
            TagCategory::Actors,
        ];
        makers.extend(
            (part.tags.iter())
                .filter(|tag| (library.categories_on(part, tag).iter()).any(|c| made.contains(c)))
                .map(|tag| tag_display_name(tag)),
        );
    }
    SeriesFacts {
        name: display.to_owned(),
        media: Some(group.media),
        parts: group.parts.iter().map(|p| p.title.clone()).collect(),
        makers: makers.into_iter().collect(),
    }
}

/// The check of titles named after a series, in the record's `done`.
const FRANCHISES: &str = "franchises";

/// What the search for titles named after the series `owner` is recorded
/// under for the day, apart from the ask for its parts.
fn franchise_key(owner: &str) -> String {
    format!("franchise/{owner}")
}

/// What a status-only ask of the creator `key` is recorded under for the
/// day, apart from the follow's own key: a creator ticked later the same
/// day is still asked for new work.
fn status_key(key: &str) -> String {
    format!("status/{key}")
}

/// Whether one text is in Latin letters and the other is not: a work's
/// "ベルセルク 43" takes its English edition's "Berserk 43".
fn other_script(a: &str, b: &str) -> bool {
    let latin = |text: &str| {
        text.chars()
            .find(|c| c.is_alphabetic())
            .map(|c| (c as u32) < 0x250)
    };
    matches!((latin(a), latin(b)), (Some(a), Some(b)) if a != b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use crate::lookup::fake::Fake;
    use crate::model::{EntryStatus, Season, codec};
    use crate::shared::{self, Edit};
    use std::sync::Mutex;

    fn unfollow(settings: &mut Settings, kind: Follow, id: &str) {
        settings.apply(&Edit::Follow {
            kind,
            ids: vec![id.to_owned()],
            on: false,
            default_on: kind.default_on(),
        });
    }

    fn fake_run(library: &Library) -> Outcome {
        run(
            &Service::fake(),
            library,
            today(),
            &Settings::default(),
            &Record::default(),
            None,
        )
    }

    fn library() -> Library {
        codec::decode(fixtures::LIBRARY_JSON).unwrap()
    }

    fn today() -> Date {
        Date::parse("2026-10-19").unwrap()
    }

    #[test]
    fn the_fake_check_finds_seasons_parts_and_creators_work() {
        let library = library();
        let outcome = fake_run(&library);
        assert!(outcome.complete);
        assert_eq!(outcome.sources, ["Fake"]);
        let keys: Vec<&str> = outcome.items.iter().map(|i| i.key.as_str()).collect();
        assert!(keys.contains(&"shows/severance-2022#3"), "{keys:?}");
        assert!(keys.contains(&"fake:movie:hunt-for-gollum"));
        assert!(keys.contains(&"part:books:berserkvol44"), "{keys:?}");
        assert!(keys.contains(&"fake:book:king-2027"));
        assert!(keys.contains(&"fake:album:alice-in-chains"));
        let gollum = outcome
            .items
            .iter()
            .find(|i| i.key == "fake:movie:hunt-for-gollum")
            .unwrap();
        assert_eq!(
            gollum.why,
            "Part of The Lord of the Rings · 2 in your library"
        );
        assert!(
            gollum.description.starts_with("Andy Serkis"),
            "details fetched"
        );
        assert_eq!(gollum.found, today());
        let season = outcome
            .items
            .iter()
            .find(|i| i.key == "shows/severance-2022#3")
            .unwrap();
        assert_eq!(season.full_title(), "Severance · Season 3");
        assert_eq!(season.why, "Next season of Severance");
        let king = outcome
            .items
            .iter()
            .find(|i| i.key == "fake:book:king-2027")
            .unwrap();
        assert_eq!(king.why, "Stephen King is in your library · 2 books");
        // The Bear and The Expanse are Want alone with one season each; a
        // DNF show (Stranger Things) is not asked.
        assert!(!keys.iter().any(|k| k.starts_with("shows/stranger-things")));
        // Volume 44 is not in the library; volume 43 is.
        assert!(!keys.contains(&"part:books:berserkvol43"));

        // A later run keeps the day an item was first found.
        let mut earlier = Record {
            items: outcome.items.clone(),
            ..Record::default()
        };
        earlier.items[0].found = Date::parse("2026-10-01").unwrap();
        let first_key = earlier.items[0].key.clone();
        let again = run(
            &Service::fake(),
            &library,
            today(),
            &Settings::default(),
            &earlier,
            None,
        );
        let kept = again.items.iter().find(|i| i.key == first_key).unwrap();
        assert_eq!(kept.found, Date::parse("2026-10-01").unwrap());
    }

    #[test]
    fn items_in_the_library_and_hidden_ones_are_left_out() {
        let mut library = library();
        let outcome = fake_run(&library);
        let mut state = State::default();
        state.finish(outcome, Timestamp::parse("2026-10-19T09:12:00Z").unwrap());
        let mut settings = Settings::default();
        let visible = state.visible(&library, &settings).len();
        assert!(visible >= 5);
        // Not interested hides one; Restore brings it back.
        settings.apply(&Edit::Hide("fake:movie:hunt-for-gollum".into()));
        assert_eq!(state.visible(&library, &settings).len(), visible - 1);
        assert_eq!(state.hidden_items(&library, &settings).len(), 1);
        settings.apply(&Edit::Restore("fake:movie:hunt-for-gollum".into()));
        assert_eq!(state.visible(&library, &settings).len(), visible);
        // With the check switched off nothing is listed.
        settings.apply(&Edit::Enabled(false));
        assert!(state.visible(&library, &settings).is_empty());
        assert!(state.hidden_items(&library, &settings).is_empty());
        settings.apply(&Edit::Enabled(true));
        // The season added to the show drops its item.
        let show = library
            .entries
            .iter_mut()
            .find(|e| e.id == "shows/severance-2022")
            .unwrap();
        show.seasons.as_mut().unwrap().push(crate::model::Season {
            season: 3,
            released: Released::parse("2027"),
            status: Some(EntryStatus::Want),
            fresh: None,
            manual: None,
        });
        assert_eq!(state.visible(&library, &settings).len(), visible - 1);
        // A title added by hand drops its item too.
        let mut gollum = library.entries[0].clone();
        gollum.id = "movies/the-lord-of-the-rings-the-hunt-for-gollum-2027".into();
        gollum.title = "The Lord of the Rings: The Hunt for Gollum".into();
        gollum.source = None;
        gollum.released = None;
        library.entries.push(gollum);
        assert_eq!(state.visible(&library, &settings).len(), visible - 2);
        assert!(state.checked_today(Timestamp::parse("2026-10-19T20:00:00Z").unwrap()));
        assert!(!state.checked_today(Timestamp::parse("2026-10-20T20:00:00Z").unwrap()));
    }

    #[test]
    fn the_record_reads_back_from_its_file() {
        let dir = storage::TempDir::new("discover");
        let path = dir.0.as_path();
        let outcome = fake_run(&library());
        let now = Timestamp::parse("2026-10-19T09:12:00Z").unwrap();
        {
            let mut state = State::at(Some(path));
            state.finish(outcome.clone(), now);
        }
        let mut state = State::at(Some(path));
        assert_eq!(state.record.checked, Some(now));
        assert_eq!(state.record.items, outcome.items);
        assert_eq!(state.record.new, outcome.items.len(), "all of them new");
        let line = state.check_line(now).unwrap();
        assert!(
            line.starts_with("Checked today ") && line.ends_with(" · Fake"),
            "{line}"
        );
        // An incomplete run changes nothing.
        let before = state.record.clone();
        state.finish(Outcome::failed("Fake: Offline"), now);
        assert_eq!(state.record, before);
    }

    #[test]
    fn last_checked_reads_as_the_settings_row_does() {
        let mut state = State::default();
        // Noon, so the day is the same in any time zone this runs in.
        let now = Timestamp::parse("2026-10-19T12:00:00Z").unwrap();
        assert_eq!(state.last_checked(now), "Never");
        state.record.checked = Some(Timestamp(now.0 - 600));
        let line = state.last_checked(now);
        assert!(
            line.starts_with("Today ") && !line.contains("new"),
            "{line}"
        );
        state.record.new = 3;
        state.record.new_on = Some(now.local_date());
        let line = state.last_checked(now);
        assert!(
            line.starts_with("Today ") && line.ends_with(" · 3 new"),
            "{line}"
        );
        let line = state.last_checked(Timestamp(now.0 + 86_400));
        assert!(line.starts_with("Yesterday "), "{line}");
        // Further back it is the day alone.
        let line = state.last_checked(Timestamp(now.0 + 7 * 86_400));
        assert_eq!(line, "Oct 19 · 3 new");
        // While a run is out the row counts.
        state.look_checking(184, 423);
        assert_eq!(state.last_checked(now), "Checking 184 of 423…");
        assert!((state.fraction() - 184.0 / 423.0).abs() < 1e-6);
    }

    #[test]
    fn a_title_found_for_several_follows_is_one_row_with_every_reason() {
        let library = library();
        let outcome = fake_run(&library);
        let mut record = outcome.record.unwrap();
        // The series' next part was found for its director too.
        let part = record
            .items
            .iter()
            .find(|i| i.key == "fake:movie:hunt-for-gollum")
            .cloned()
            .expect("the fake's next part");
        assert_eq!(part.owner_name, "The Lord of the Rings");
        let mut again = part.clone();
        again.owner = "directors/andy-serkis".into();
        again.owner_name = "Andy Serkis".into();
        record.items.push(again);
        let mut state = State::default();
        let complete = Outcome {
            items: record.items.clone(),
            sources: Vec::new(),
            complete: true,
            stopped: None,
            failures: Vec::new(),
            record: Some(record),
            parts: None,
            operations: Vec::new(),
            dropped: Vec::new(),
        };
        state.finish(complete, Timestamp::parse("2026-10-19T09:12:00Z").unwrap());
        let mut settings = Settings::default();
        let rows = state.visible(&library, &settings);
        let row = rows
            .iter()
            .find(|i| i.key == part.key)
            .expect("listed once");
        assert_eq!(rows.iter().filter(|i| i.key == part.key).count(), 1);
        let reasons: Vec<(Follow, &str)> = row
            .reasons
            .iter()
            .map(|r| (r.kind, r.name.as_str()))
            .collect();
        assert_eq!(
            reasons,
            [
                (Follow::Series, "The Lord of the Rings"),
                (Follow::Directors, "Andy Serkis")
            ]
        );
        // One reason unfollowed: the title stays for the other.
        let series = row.reasons[0].id.clone();
        unfollow(&mut settings, Follow::Series, &series);
        let row = state.item(&part.key).unwrap();
        assert_eq!(state.live_reasons(&settings, row).len(), 1);
        assert!(
            state
                .visible(&library, &settings)
                .iter()
                .any(|i| i.key == part.key)
        );
        // The last one too: it leaves at once, with no run in between,
        // and is not kept under Hidden either.
        unfollow(&mut settings, Follow::Directors, "andy-serkis");
        assert!(
            !state
                .visible(&library, &settings)
                .iter()
                .any(|i| i.key == part.key)
        );
        assert!(state.hidden_items(&library, &settings).is_empty());
        // Followed again it is back, as the record still has it.
        assert!(
            state
                .visible(&library, &Settings::default())
                .iter()
                .any(|i| i.key == part.key)
        );
    }

    #[test]
    fn a_run_keeps_one_item_for_each_follow_that_found_a_title() {
        let library = library();
        let mut record = fake_run(&library).record.unwrap();
        let part = record
            .items
            .iter()
            .find(|i| i.key == "fake:movie:hunt-for-gollum")
            .cloned()
            .unwrap();
        // A second follow's copy, as an earlier run of its share left it.
        let author = record
            .items
            .iter()
            .find(|i| i.owner.starts_with("authors/"))
            .map(|i| i.owner.clone())
            .expect("the fake finds an author's book");
        let mut copy = part.clone();
        copy.owner = author.clone();
        record.items.push(copy);
        let outcome = run(
            &Service::fake(),
            &library,
            today(),
            &Settings::default(),
            &record,
            None,
        );
        let owners: Vec<&str> = outcome
            .items
            .iter()
            .filter(|i| i.key == part.key)
            .map(|i| i.owner.as_str())
            .collect();
        assert_eq!(owners.len(), 2, "{owners:?}");
        assert!(owners.contains(&author.as_str()));
    }

    #[test]
    fn an_unfinished_run_goes_again_and_a_finished_one_waits_for_tomorrow() {
        // Noon, so an hour on stays on the same date in any time zone
        // this runs in, and a day on does not.
        let now = Timestamp::parse("2026-10-19T12:00:00Z").unwrap();
        let hour_on = Timestamp(now.0 + 3_600);
        let mut state = State::at(None);
        assert!(state.is_due(now));
        let _ = state.start(false);
        assert!(!state.is_due(now), "running");
        state.finish(Outcome::failed("Fake: Offline"), now);
        assert!(state.is_due(hour_on), "not finished");
        let _ = state.start(false);
        let outcome = fake_run(&library());
        state.finish(outcome, hour_on);
        assert!(!state.is_due(hour_on), "finished today");
        assert!(state.is_due(Timestamp(now.0 + 86_400)));
    }

    /// The fake with its requests counted, and refusing while `limited`;
    /// its Wikidata knows Miles Davis died, and refuses while
    /// `wikidata_limited`.
    #[derive(Default)]
    struct Counting {
        asked: Mutex<Vec<String>>,
        limited: AtomicBool,
        wikidata_limited: AtomicBool,
        /// Clint Eastwood is an executive producer of the show the fake
        /// names after The Lord of the Rings.
        produced: AtomicBool,
        /// Nothing says that show is of the series but its name.
        unrelated: AtomicBool,
    }

    impl Counting {
        fn note(&self, what: String) -> Reply<()> {
            if self.limited.load(Ordering::Relaxed) {
                return Err(lookup::Failure::new(FailureKind::RateLimited, "429"));
            }
            self.asked.lock().unwrap().push(what);
            Ok(())
        }

        fn count(&self, starts: &str) -> usize {
            let asked = self.asked.lock().unwrap();
            asked.iter().filter(|a| a.starts_with(starts)).count()
        }
    }

    impl Source for Arc<Counting> {
        fn id(&self) -> &'static str {
            "fake"
        }
        fn name(&self) -> &'static str {
            "Fake"
        }
        fn types(&self) -> &'static [MediaType] {
            &MediaType::ALL
        }
        fn is_configured(&self) -> bool {
            true
        }
        fn issued(&self, _source: &str) -> bool {
            true
        }
        fn search(&self, query: &str, media: MediaType, limit: usize) -> Reply<lookup::Hits> {
            self.note(format!("search {query} in {}", media.key()))?;
            Fake.search(query, media, limit)
        }
        fn match_title(
            &self,
            title: &str,
            media: MediaType,
            year: Option<u16>,
            creator: Option<&str>,
        ) -> Reply<Option<Match>> {
            Fake.match_title(title, media, year, creator)
        }
        fn cover_url(&self, _source: &str, _media: MediaType) -> Reply<Option<String>> {
            Ok(None)
        }
        fn evidence(&self, found: &Match) -> Reply<TitleFacts> {
            if self.unrelated.load(Ordering::Relaxed) {
                return Ok(TitleFacts {
                    title: found.title.clone(),
                    ..TitleFacts::default()
                });
            }
            Fake.evidence(found)
        }
        fn seasons(&self, source: &str) -> Reply<Option<lookup::ShowSeasons>> {
            self.note(format!("seasons {source}"))?;
            Fake.seasons(source)
        }
        fn series_parts(&self, source: &str, name: Option<&str>) -> Reply<Option<SeriesParts>> {
            self.note(format!("parts {}", name.unwrap_or_default()))?;
            Fake.series_parts(source, name)
        }
        fn creator_kinds(&self) -> &'static [FollowKind] {
            Fake.creator_kinds()
        }
        fn find_creator(
            &self,
            kind: FollowKind,
            name: &str,
        ) -> Reply<Option<lookup::CreatorMatch>> {
            self.note(format!("find {name}"))?;
            Fake.find_creator(kind, name)
        }
        fn creator_releases(
            &self,
            provider_id: &str,
            kind: FollowKind,
            today: Date,
        ) -> Reply<Vec<Match>> {
            self.note(format!("releases {provider_id}"))?;
            let mut found = Fake.creator_releases(provider_id, kind, today)?;
            if self.produced.load(Ordering::Relaxed) && provider_id.ends_with(":Clint Eastwood") {
                let show = Fake.search("Northern Kingdom", MediaType::Shows, 1)?;
                found.extend(show.matches.into_iter().map(|hit| Match {
                    credit_role: Some("Executive producer".to_owned()),
                    ..hit
                }));
            }
            Ok(found)
        }
        fn inactive_of(
            &self,
            _kind: FollowKind,
            names: &[String],
        ) -> Reply<Option<std::collections::HashMap<String, String>>> {
            if self.wikidata_limited.load(Ordering::Relaxed) {
                return Err(lookup::Failure::new(FailureKind::RateLimited, "429"));
            }
            Ok(Some(
                names
                    .iter()
                    .filter(|name| *name == "Miles Davis")
                    .map(|name| (name.clone(), "Died 1991".to_owned()))
                    .collect(),
            ))
        }
    }

    fn counting() -> (Arc<Counting>, Service) {
        let counting = Arc::new(Counting::default());
        let source: Arc<dyn Source> = Arc::new(counting.clone());
        (counting, Service::with(vec![source], true))
    }

    const SETTINGS: &str = r#"{"version": 1, "books": {"languages": ["en", "sv"]},
        "upcoming": {
            "unfollowed": {"shows": ["shows/severance-2022"], "artists": ["alice in chains"]},
            "followed": {"actors": ["tom-cruise"]},
            "not_interested": ["x"]
        }}"#;

    const KINGDOM: &str = "fake:show:northern-kingdom";

    #[test]
    fn a_show_named_after_a_followed_movie_series_is_found() {
        let library = library();
        let outcome = fake_run(&library);
        let found: Vec<&Found> = outcome.items.iter().filter(|i| i.key == KINGDOM).collect();
        let [show] = found.as_slice() else {
            panic!("one item: {found:?}");
        };
        assert_eq!(show.media, MediaType::Shows);
        assert_eq!(
            show.kind,
            Kind::Franchise {
                series: "The Lord of the Rings".into()
            }
        );
        assert_eq!(
            show.why,
            "In the Lord of the Rings series you follow · 2 in your library"
        );
        assert_eq!(show.owner, "series/movies/lordoftherings");
        // The series' next part is still found beside it, and is not
        // listed a second time as a title named after the series.
        let gollum = outcome
            .items
            .iter()
            .filter(|i| i.key == "fake:movie:hunt-for-gollum")
            .count();
        assert_eq!(gollum, 1);
        // The record reads back with the kind, and a second run keeps one.
        let json = Record {
            items: outcome.items.clone(),
            ..Record::default()
        }
        .to_json();
        let record = Record::from_json(&json).unwrap();
        assert_eq!(record.items, outcome.items);
        let again = run(
            &Service::fake(),
            &library,
            today(),
            &Settings::default(),
            &record,
            None,
        );
        assert_eq!(again.items.iter().filter(|i| i.key == KINGDOM).count(), 1);
        // Unfollowing the series takes the show away with its parts.
        let mut state = State::default();
        state.finish(outcome, Timestamp::parse("2026-10-19T09:12:00Z").unwrap());
        let mut settings = Settings::default();
        assert!(
            state
                .visible(&library, &settings)
                .iter()
                .any(|i| i.key == KINGDOM)
        );
        unfollow(&mut settings, Follow::Series, "movies/lordoftherings");
        assert!(
            !state
                .visible(&library, &settings)
                .iter()
                .any(|i| i.key == KINGDOM)
        );
    }

    #[test]
    fn a_show_found_for_its_series_and_its_producer_is_one_row_with_both_reasons() {
        let (counting, service) = counting();
        counting.produced.store(true, Ordering::Relaxed);
        let library = library();
        let outcome = run(
            &service,
            &library,
            today(),
            &Settings::default(),
            &Record::default(),
            None,
        );
        assert!(outcome.complete);
        let found: Vec<&Found> = outcome.items.iter().filter(|i| i.key == KINGDOM).collect();
        assert_eq!(found.len(), 2, "one item per follow: {found:?}");
        // Whichever was recorded first, the series leads the row.
        for items in [outcome.items.clone(), {
            let mut turned = outcome.items.clone();
            turned.reverse();
            turned
        }] {
            let rows = rows_of(&items);
            let rows: Vec<&Found> = rows.iter().filter(|i| i.key == KINGDOM).collect();
            let [row] = rows.as_slice() else {
                panic!("one row: {rows:?}");
            };
            assert!(row.is_franchise());
            assert_eq!(
                row.why_lines(),
                "In the Lord of the Rings series you follow · 2 in your library\n\
                 Clint Eastwood is in your library · 1 title · Executive producer"
            );
            let mut kinds: Vec<Follow> = row.reasons.iter().map(|r| r.kind).collect();
            kinds.sort();
            assert_eq!(kinds, [Follow::Series, Follow::Directors]);
        }
    }

    #[test]
    fn a_series_with_a_short_or_everyday_name_is_not_searched() {
        for name in ["It", "Up", "Saw", "Cars", "Home", "The Game", "X"] {
            assert!(!is_searched(name), "{name}");
        }
        for name in [
            "Dune",
            "Halo",
            "Blade Runner",
            "The Lord of the Rings",
            "Star Wars",
        ] {
            assert!(is_searched(name), "{name}");
        }
        let (counting, service) = counting();
        let mut library = library();
        for entry in &mut library.entries {
            if let Some(series) = &mut entry.series
                && series.name == "The Lord of the Rings"
            {
                series.name = "It".into();
            }
        }
        let outcome = run(
            &service,
            &library,
            today(),
            &Settings::default(),
            &Record::default(),
            None,
        );
        assert!(outcome.complete);
        assert_eq!(counting.count("search It in "), 0);
        // Berserk, a book series, is searched in the other three types.
        let asked = counting.asked.lock().unwrap().clone();
        let berserk: Vec<&String> = asked
            .iter()
            .filter(|a| a.starts_with("search Berserk in "))
            .collect();
        assert_eq!(
            berserk,
            [
                "search Berserk in movies",
                "search Berserk in shows",
                "search Berserk in games"
            ]
        );
    }

    #[test]
    fn a_show_named_after_a_series_stays_a_month_after_its_start() {
        let library = library();
        let on = |day: &str, previous: &Record| {
            let outcome = run(
                &Service::fake(),
                &library,
                Date::parse(day).unwrap(),
                &Settings::default(),
                previous,
                None,
            );
            outcome.record.unwrap()
        };
        // Found four days after it started, by a first run.
        let late = on("2027-02-05", &Record::default());
        assert!(late.items.iter().any(|i| i.key == KINGDOM));
        // Kept until the month is over, then dropped.
        let kept = on("2027-03-01", &late);
        assert!(kept.items.iter().any(|i| i.key == KINGDOM));
        let gone = on("2027-03-02", &kept);
        assert!(!gone.items.iter().any(|i| i.key == KINGDOM));
        // A first run that late does not list it at all.
        let never = on("2027-03-02", &Record::default());
        assert!(!never.items.iter().any(|i| i.key == KINGDOM));
    }

    #[test]
    fn what_is_unfollowed_is_never_asked_and_its_rows_go() {
        let (counting, service) = counting();
        let library = library();
        let settings = shared::decode(SETTINGS).unwrap();
        let outcome = run(
            &service,
            &library,
            today(),
            &settings,
            &Record::default(),
            None,
        );
        assert!(outcome.complete, "{:?}", outcome.stopped);
        assert_eq!(counting.count("seasons tmdb:tv:95396"), 0);
        assert_eq!(counting.count("find Alice in Chains"), 0);
        let keys: Vec<&str> = outcome.items.iter().map(|i| i.key.as_str()).collect();
        assert!(!keys.contains(&"shows/severance-2022#3"), "{keys:?}");
        assert!(!keys.contains(&"fake:album:alice-in-chains"), "{keys:?}");
        // Unticked after a run: what it found goes at the next run.
        let everything = fake_run(&library).record.unwrap();
        assert!(
            everything
                .items
                .iter()
                .any(|i| i.key == "shows/severance-2022#3")
        );
        let tomorrow = today().add_days(1);
        let outcome = run(&service, &library, tomorrow, &settings, &everything, None);
        assert!(
            !outcome
                .items
                .iter()
                .any(|i| i.key == "shows/severance-2022#3")
        );
    }

    #[test]
    fn the_shares_are_the_phones() {
        assert_eq!(share_of("abc"), 96354 % 7);
        assert_eq!(due_shares(None, today()).len(), 7);
        let last = today().add_days(-1);
        assert_eq!(
            due_shares(Some(last), today()),
            BTreeSet::from([share_on(today())])
        );
        assert_eq!(due_shares(Some(today()), today()).len(), 0);
        assert_eq!(due_shares(Some(today().add_days(-3)), today()).len(), 3);
        assert_eq!(due_shares(Some(today().add_days(-9)), today()).len(), 7);
    }

    #[test]
    fn a_later_day_asks_only_what_is_due_and_keeps_the_rest() {
        let (counting, service) = counting();
        let library = library();
        let settings = Settings::default();
        let first = run(
            &service,
            &library,
            today(),
            &settings,
            &Record::default(),
            None,
        );
        assert!(first.complete);
        let asked_first = counting.asked.lock().unwrap().len();
        assert!(asked_first > 0);
        let record = first.record.unwrap();
        // Later the same day everything is done: nothing is asked.
        counting.asked.lock().unwrap().clear();
        let again = run(&service, &library, today(), &settings, &record, None);
        assert!(again.complete);
        assert!(counting.asked.lock().unwrap().is_empty());
        assert_eq!(again.items, first.items);
        // The next day a seventh or so of it, and every row stays.
        let next = run(
            &service,
            &library,
            today().add_days(1),
            &settings,
            &record,
            None,
        );
        assert!(next.complete);
        let asked_next = counting.asked.lock().unwrap().len();
        assert!(asked_next < asked_first, "{asked_next} of {asked_first}");
        assert_eq!(counting.count("find "), 0, "the provider ids are kept");
        for item in &first.items {
            assert!(next.items.iter().any(|i| i.key == item.key), "{}", item.key);
        }
    }

    /// A show moved into another split is asked again at once: later the
    /// same day, when everything was asked already, and it alone.
    #[test]
    fn a_show_whose_split_changed_is_asked_again_the_same_day() {
        let (counting, service) = counting();
        let library = library();
        let settings = Settings::default();
        let first = run(
            &service,
            &library,
            today(),
            &settings,
            &Record::default(),
            None,
        );
        let record = first.record.unwrap();
        counting.asked.lock().unwrap().clear();
        let show = "anime/frieren-beyond-journeys-end-2023";
        let options = Options {
            again: BTreeSet::from([show.to_owned()]),
            ..Options::default()
        };
        let again = run_with(
            &service,
            &library,
            today(),
            &settings,
            &record,
            None,
            &options,
        );
        assert!(again.complete);
        let asked = counting.asked.lock().unwrap().clone();
        assert!(!asked.is_empty(), "the show is asked");
        assert_eq!(options.progress.counts().1, 1, "and it alone: {asked:?}");
        assert_eq!(again.items, first.items);
    }

    #[test]
    fn a_refusing_provider_loses_nothing_and_the_next_run_goes_on() {
        let (counting, service) = counting();
        let library = library();
        let settings = Settings::default();
        counting.limited.store(true, Ordering::Relaxed);
        let stopped = run(
            &service,
            &library,
            today(),
            &settings,
            &Record::default(),
            None,
        );
        assert!(!stopped.complete);
        let why = &stopped.failures[0];
        assert!(why.starts_with("Fake, "), "{why}");
        assert!(why.ends_with(": RateLimited: 429"), "{why}");
        // Wikidata refusing too makes two failures: a list, with the
        // providers asked under it.
        counting.wikidata_limited.store(true, Ordering::Relaxed);
        let both = run(
            &service,
            &library,
            today(),
            &settings,
            &Record::default(),
            None,
        );
        counting.wikidata_limited.store(false, Ordering::Relaxed);
        let report = both.report().unwrap();
        let lines: Vec<&str> = report.lines().collect();
        assert_eq!(lines[0], "the daily check stopped:");
        assert_eq!(lines.len(), both.failures.len() + 2, "{report}");
        for (at, failure) in both.failures.iter().enumerate() {
            assert_eq!(lines[at + 1], format!("- failure {}: {failure}", at + 1));
        }
        assert!(
            both.failures
                .iter()
                .any(|f| f.starts_with("Wikidata, who is no longer active"))
        );
        assert_eq!(lines.last(), Some(&"asked: Fake"));
        let record = stopped.record.unwrap();
        assert_eq!(record.last_run, None);
        counting.limited.store(false, Ordering::Relaxed);
        let done = run(&service, &library, today(), &settings, &record, None);
        assert!(done.complete, "{:?}", done.stopped);
        assert!(!done.items.is_empty());
        // Half through: what was asked is not asked again the same day.
        let done = done.record.unwrap();
        let mut partway = done.clone();
        partway.done.clear();
        partway.last_run = None;
        counting.asked.lock().unwrap().clear();
        let resumed = run(&service, &library, today(), &settings, &partway, None);
        assert!(resumed.complete);
        assert!(counting.asked.lock().unwrap().is_empty(), "all asked today");
    }

    #[test]
    fn who_died_is_skipped_and_a_refused_ask_is_asked_again() {
        let (counting, service) = counting();
        let library = library();
        let settings = Settings::default();
        let davis = "artists/miles davis";
        let found_by =
            |outcome: &Outcome, owner: &str| outcome.items.iter().any(|item| item.owner == owner);
        // Wikidata refuses: Miles Davis is still checked (not knowing is
        // no reason to skip), but the run is not complete and his status
        // is already due again rather than alive for ninety days.
        counting.wikidata_limited.store(true, Ordering::Relaxed);
        let refused = run(
            &service,
            &library,
            today(),
            &settings,
            &Record::default(),
            None,
        );
        assert!(!refused.complete);
        // The stop reason names who failed and on what.
        // One batch each for the authors, the artists and the studios.
        let failure = "Wikidata, who is no longer active: RateLimited: 429 (3 times)";
        assert_eq!(refused.failures, [failure]);
        assert_eq!(
            refused.report(),
            Some(format!("the daily check stopped ({failure}); asked Fake"))
        );
        let record = refused.record.clone().unwrap();
        let status = &record.creators[davis];
        assert_eq!(status.inactive, None);
        assert_eq!(status.checked_on.days_until(today()), STATUS_DAYS);
        // The next run asks again and learns he died: not followed, and
        // nothing of his is listed.
        counting.wikidata_limited.store(false, Ordering::Relaxed);
        let next_day = today().add_days(1);
        let answered = run(&service, &library, next_day, &settings, &record, None);
        let record = answered.record.clone().unwrap();
        assert_eq!(
            record.creators[davis].inactive.as_deref(),
            Some("Died 1991")
        );
        assert_eq!(record.creators[davis].checked_on, next_day);
        assert!(!found_by(&answered, davis));
        assert!(record.creators["artists/metallica"].inactive.is_none());
    }

    #[test]
    fn an_older_record_asks_again_who_died() {
        for version in [1, 2] {
            let json = json!({
                "version": version,
                "creators": {
                    "artists/eva cassidy": {"checked_on": "2026-11-07", "inactive": null},
                    "artists/miles davis": {"checked_on": "2026-11-07", "inactive": "Died 1991"},
                    "authors/charles-dickens": {"checked_on": "2026-11-12", "inactive": null},
                    "directors/clint-eastwood": {"checked_on": "2026-11-07", "inactive": null},
                },
            });
            let record = Record::from_json(&json).unwrap();
            let keys: Vec<&str> = record.creators.keys().map(String::as_str).collect();
            assert_eq!(keys, ["artists/miles davis", "directors/clint-eastwood"]);
            assert_eq!(record.to_json()["version"], RECORD_VERSION);
        }
        let kept = json!({
            "version": RECORD_VERSION,
            "creators": {"authors/stephen-king": {"checked_on": "2026-11-21", "inactive": null}},
        });
        assert_eq!(Record::from_json(&kept).unwrap().creators.len(), 1);
        assert!(Record::from_json(&json!({"version": RECORD_VERSION + 1})).is_none());
    }

    #[test]
    fn the_run_writes_as_it_goes_and_the_hidden_keys_join_the_download() {
        let dir = storage::TempDir::new("discover");
        let file = dir.0.join("discover.json");
        let library = library();
        let _ = run(
            &Service::fake(),
            &library,
            today(),
            &Settings::default(),
            &Record::default(),
            Some(&file),
        );
        let state = State::at(Some(dir.0.as_path()));
        assert!(!state.record.items.is_empty());
        assert!(!state.record.creators.is_empty());
    }

    #[test]
    fn check_now_asks_every_share_again_and_counts_what_it_asks() {
        let (counting, service) = counting();
        let library = library();
        let settings = Settings::default();
        let first = run(
            &service,
            &library,
            today(),
            &settings,
            &Record::default(),
            None,
        );
        assert!(first.complete, "{:?}", first.stopped);
        let record = first.record.unwrap();
        let asked = counting.asked.lock().unwrap().len();
        assert!(asked > 0);
        // The same day again: everything is done, nothing is asked.
        let options = Options::default();
        let again = run_with(
            &service,
            &library,
            today(),
            &settings,
            &record,
            None,
            &options,
        );
        assert!(again.complete);
        assert_eq!(counting.asked.lock().unwrap().len(), asked);
        assert_eq!(options.progress.counts(), (0, 0));
        // Check now: the whole set, whatever was asked today.
        let options = Options {
            force: true,
            ..Options::default()
        };
        let forced = run_with(
            &service,
            &library,
            today(),
            &settings,
            &record,
            None,
            &options,
        );
        assert!(forced.complete, "{:?}", forced.stopped);
        assert!(counting.asked.lock().unwrap().len() > asked);
        let (done, total) = options.progress.counts();
        assert!(total > 0 && done == total, "{done} of {total}");
        assert_eq!(forced.record.unwrap().new, 0, "nothing it had not found");
    }

    #[test]
    fn stop_ends_the_run_and_records_no_day() {
        let (counting, service) = counting();
        let library = library();
        let options = Options::default();
        options.progress.stop();
        let outcome = run_with(
            &service,
            &library,
            today(),
            &Settings::default(),
            &Record::default(),
            None,
            &options,
        );
        assert!(!outcome.complete);
        assert_eq!(outcome.stopped.as_deref(), Some("stopped"));
        assert!(counting.asked.lock().unwrap().is_empty(), "nothing asked");
        let record = outcome.record.unwrap();
        assert_eq!(record.last_run, None);
        assert!(record.done.is_empty());
    }

    #[test]
    fn someone_unfollowed_is_still_asked_whether_they_are_active() {
        let (counting, service) = counting();
        let library = library();
        let mut settings = Settings::default();
        unfollow(&mut settings, Follow::Artists, "miles davis");
        let outcome = run(
            &service,
            &library,
            today(),
            &settings,
            &Record::default(),
            None,
        );
        assert!(outcome.complete, "{:?}", outcome.stopped);
        let record = outcome.record.unwrap();
        // Wikidata was asked about him with the others, and nothing else
        // was: no search for him, no albums.
        let status = record
            .creators
            .get("artists/miles davis")
            .expect("his status is recorded");
        assert_eq!(status.inactive.as_deref(), Some("Died 1991"));
        assert_eq!(counting.count("find Miles Davis"), 0);
        assert!(
            !record
                .items
                .iter()
                .any(|i| i.owner == "artists/miles davis")
        );
        // The Following window lists him under No longer active.
        let follows = follows::Follows::derive(&library, &settings, &record.creators, true);
        let miles = follows.find(Follow::Artists, "miles davis").unwrap();
        assert!(!miles.followed);
        assert_eq!(miles.second_line(), "Died 1991 · Not checked");
        // And he is not asked again the same day, or for ninety days.
        let asked = counting.asked.lock().unwrap().len();
        let tomorrow = today().add_days(7);
        let _ = run(&service, &library, tomorrow, &settings, &record, None);
        let later: Vec<String> = counting.asked.lock().unwrap()[asked..].to_vec();
        assert!(
            !later.iter().any(|ask| ask.contains("Miles Davis")),
            "{later:?}"
        );
    }

    #[test]
    fn creators_come_from_their_tags_with_the_name_in_the_creator_field() {
        let mut library = library();
        let tag = "j-k-rowling";
        library
            .tags
            .insert(crate::model::TagCategory::Authors, vec![tag.to_owned()]);
        let book = library
            .entries
            .iter_mut()
            .find(|e| e.media == MediaType::Books);
        let book = book.unwrap();
        book.creator = Some("J. K. Rowling".to_owned());
        book.tags.push(tag.to_owned());
        // A real service: the fake's tagless fallback is off.
        let authors = follows::creators(&library, FollowKind::Authors, false);
        assert_eq!(authors.len(), 1);
        assert_eq!(authors[0].name, "J. K. Rowling");
        assert_eq!(authors[0].key(), "authors/j-k-rowling");
    }

    /// A found season carries the split it is numbered in, and one found
    /// before its show's split changed is stale: never listed.
    #[test]
    fn a_found_season_names_its_split_and_is_stale_once_the_shows_split_changes() {
        use lookup::split::scripted::{Scripted, anilist_split, frieren, frieren_chain};
        use lookup::split::{ANILIST, TMDB_SEASONS};
        let entry = frieren(&frieren_chain()[..2], Some(ANILIST));
        let mut library = library();
        library.entries = vec![entry.clone()];
        let source: Arc<dyn Source> = Arc::new(Scripted::new(
            ANILIST,
            frieren_chain(),
            vec![anilist_split()],
        ));
        let outcome = run(
            &Service::with(vec![source], true),
            &library,
            today(),
            &Settings::default(),
            &Record::default(),
            None,
        );
        let record = outcome.record.unwrap();
        let item = record
            .items
            .iter()
            .find(|item| matches!(item.kind, Kind::Season { number: 3, .. }))
            .unwrap();
        // It fits the split: numbered in it, and saying so.
        assert_eq!(item.split.as_deref(), Some(ANILIST));
        assert!(!item.is_stale(&library, &record.splits));
        // The show moved to another split since: the number is not one of
        // its seasons' any more.
        let mut moved = library.clone();
        moved.entries[0].seasons_from = Some(TMDB_SEASONS.to_owned());
        assert!(item.is_stale(&moved, &record.splits));
        // The same for a split told from the seasons' shape.
        let mut shaped = library.clone();
        shaped.entries[0].seasons_from = None;
        let told = BTreeMap::from([(entry.id.clone(), TMDB_SEASONS.to_owned())]);
        assert!(item.is_stale(&shaped, &told));
        assert!(!item.is_stale(&shaped, &BTreeMap::new()));
        // A season found before seasons named their split is stale for a
        // show that names one.
        let untagged = Found {
            split: None,
            ..item.clone()
        };
        assert!(untagged.is_stale(&library, &record.splits));
        // And the page does not list it.
        let mut state = State::default();
        state.finish(
            Outcome {
                record: Some(record.clone()),
                ..Outcome::failed("test")
            },
            crate::clock::Timestamp::now(),
        );
        let settings = Settings::default();
        assert_eq!(state.visible(&library, &settings).len(), 1);
        assert!(state.visible(&moved, &settings).is_empty());
    }

    /// The record of a build that numbered a found season whatever split
    /// its show was in (One Punch Man's "Season 5", 2026-11-18) loses its
    /// seasons on reading, and their shows are asked again.
    #[test]
    fn an_older_records_found_seasons_are_dropped_and_their_shows_asked_again() {
        let season = json!({
            "media": "anime", "title": "One Punch Man", "sub": "Season 5",
            "released": "2027-01-09", "why": "Next season of One Punch Man",
            "key": "anime/one-punch-man-2015#5", "source": "anilist:21087",
            "provider": "AniList", "found": "2026-11-18",
            "owner": "shows/anime/one-punch-man-2015", "kind": "season",
            "show": "anime/one-punch-man-2015", "number": 5,
        });
        let json = |version: u64| {
            json!({
                "version": version,
                "items": [season],
                "asked": ["shows/anime/one-punch-man-2015", "authors/stephen-king"],
                "creators": {
                    "authors/stephen-king": {"checked_on": "2026-11-21", "inactive": null},
                },
            })
        };
        let old = Record::from_json(&json(3)).unwrap();
        assert!(old.items.is_empty() && old.asked.is_empty());
        assert_eq!(old.creators.len(), 1);
        let kept = Record::from_json(&json(RECORD_VERSION)).unwrap();
        assert_eq!(kept.items.len(), 1);
        assert_eq!(kept.asked.len(), 2);
    }

    /// One run over a library that is Frieren alone, asked of `source`:
    /// the seasons found, and the parts recorded.
    fn frieren_run(
        source: lookup::split::scripted::Scripted,
        entry: Entry,
    ) -> (Vec<(u32, String)>, Vec<ComingPart>) {
        let mut library = library();
        library.entries = vec![entry];
        let source: Arc<dyn Source> = Arc::new(source);
        let outcome = run(
            &Service::with(vec![source], true),
            &library,
            today(),
            &Settings::default(),
            &Record::default(),
            None,
        );
        assert!(outcome.complete, "{:?}", outcome.failures);
        let seasons = outcome.items.iter().filter_map(|item| match &item.kind {
            Kind::Season { number, .. } => Some((
                *number,
                item.released.map(|r| r.to_string()).unwrap_or_default(),
            )),
            _ => None,
        });
        (seasons.collect(), outcome.parts.unwrap_or_default())
    }

    /// One run over a library that is `entry` alone, with what the last
    /// run recorded.
    fn show_run(entry: &Entry, previous: &Record) -> Outcome {
        use lookup::split::scripted::{Scripted, anilist_split, frieren_chain};
        let mut library = library();
        library.entries = vec![entry.clone()];
        let source = Scripted::new(
            lookup::split::ANILIST,
            frieren_chain(),
            vec![anilist_split()],
        );
        let source: Arc<dyn Source> = Arc::new(source);
        let service = Service::with(vec![source], true);
        let settings = Settings::default();
        let outcome = run(&service, &library, today(), &settings, previous, None);
        assert!(outcome.complete, "{:?}", outcome.failures);
        outcome
    }

    /// `operations` applied to a library that is `entry` alone.
    fn applied(entry: &Entry, operations: &[Operation]) -> Library {
        let mut library = library();
        library.entries = vec![entry.clone()];
        for operation in operations {
            operation.clone().apply_to(&mut library).unwrap();
        }
        library
    }

    /// The phone's season check ("adds the seasons above the highest,
    /// marked new", "a show without seasons gets them quietly"): the
    /// seasons the lookup lists above the show's highest are added, out
    /// or announced, in the entry's split.
    #[test]
    fn the_check_adds_the_seasons_above_a_shows_highest_as_the_phone_does() {
        use crate::model::EntryStatus;
        use lookup::split::scripted::{FRIEREN, frieren, frieren_chain};
        let mut entry = frieren(&frieren_chain()[..1], Some(lookup::split::ANILIST));
        entry.status = EntryStatus::Done;
        let outcome = show_run(&entry, &Record::default());
        let [
            Operation::AddSeasons {
                id, seasons, from, ..
            },
        ] = &outcome.operations[..]
        else {
            panic!("{:?}", outcome.operations);
        };
        assert_eq!(id, FRIEREN);
        assert_eq!(from, &None, "the entry's split stays as it is");
        let numbers: Vec<u32> = seasons.iter().map(|s| s.season).collect();
        assert_eq!(numbers, [2, 3], "the one out and the one announced");
        assert!(
            seasons
                .iter()
                .all(|s| s.fresh == Some(true) && s.status.is_none())
        );
        // The announced one stays offered in Discover until it is set.
        let library = applied(&entry, &outcome.operations);
        let show = library.entry(FRIEREN).unwrap();
        assert_eq!(show.season_list().len(), 3);
        assert_eq!(show.status, EntryStatus::Done, "season 2 is new, not Want");
        let mut rows = outcome.items.iter();
        let row = rows
            .find(|item| matches!(item.kind, Kind::Season { .. }))
            .unwrap();
        assert_eq!(row.sub.as_deref(), Some("Season 3"));
        assert!(!row.in_library(&library));
        let want = Operation::SetSeasonStatus {
            id: FRIEREN.into(),
            season: 3,
            status: Some(EntryStatus::Want),
            today: today(),
        };
        assert!(row.in_library(&applied(show, &[want])));
        // Applying it again adds nothing twice.
        assert_eq!(
            applied(show, &outcome.operations).entry(FRIEREN),
            Some(show)
        );

        // A show without seasons gets them quietly, with the split they
        // are in; its own date goes and its status is carried over.
        let mut bare = frieren(&[], None);
        bare.status = EntryStatus::InProgress;
        bare.released = Released::parse("2023");
        let outcome = show_run(&bare, &Record::default());
        let [Operation::AddSeasons { seasons, from, .. }] = &outcome.operations[..] else {
            panic!("{:?}", outcome.operations);
        };
        assert_eq!(from.as_deref(), Some(lookup::split::ANILIST));
        assert!(seasons.iter().all(|s| s.fresh.is_none()));
        let library = applied(&bare, &outcome.operations);
        let show = library.entry(FRIEREN).unwrap();
        assert_eq!(show.seasons_from.as_deref(), Some(lookup::split::ANILIST));
        assert_eq!(show.released, None);
        let statuses: Vec<_> = show.season_list().iter().map(|s| s.status).collect();
        assert_eq!(
            statuses,
            [Some(EntryStatus::Done), Some(EntryStatus::InProgress), None]
        );
    }

    /// The phone's "a season not out yet gets the lookup's new date" and
    /// "a season missing on two checks in a row": a season added by hand
    /// is never touched, one with a status is asked about, one without
    /// is removed.
    #[test]
    fn the_check_redates_the_seasons_to_come_and_drops_one_missing_twice() {
        use crate::model::EntryStatus;
        use lookup::split::scripted::{FRIEREN, frieren, frieren_chain, season};
        let done = Some(EntryStatus::Done);
        let seasons = |fourth: Season| {
            let chain = frieren_chain();
            vec![
                Season {
                    status: done,
                    ..chain[0].clone()
                },
                Season {
                    status: done,
                    ..chain[1].clone()
                },
                season(3, "2027"),
                fourth,
            ]
        };
        let entry = |fourth: Season| Entry {
            seasons: Some(seasons(fourth)),
            status: EntryStatus::Done,
            ..frieren(&[], Some(lookup::split::ANILIST))
        };
        // Season 3 is dated "2027" here and October there; season 4 is
        // not listed: held missing, and nothing more on the first check.
        let unset = entry(season(4, "2028"));
        let first = show_run(&unset, &Record::default());
        let [Operation::SetSeasonDates { dates, .. }] = &first.operations[..] else {
            panic!("{:?}", first.operations);
        };
        assert_eq!(dates.len(), 1);
        assert_eq!(
            (dates[0].season, dates[0].released),
            (3, Released::parse("2027-10"))
        );
        // The record as the next day's check finds it.
        let mut record = first.record.clone().unwrap();
        record.asked.clear();
        record.done.clear();
        assert_eq!(
            record.missing.iter().collect::<Vec<_>>(),
            [&format!("{FRIEREN}#4")]
        );
        assert!(first.dropped.is_empty());
        // Missing again: removed, having no status.
        let second = show_run(&unset, &record);
        let removed = Operation::RemoveSeason {
            id: FRIEREN.into(),
            season: 4,
            today: today(),
        };
        assert!(
            second.operations.contains(&removed),
            "{:?}",
            second.operations
        );
        assert!(
            second
                .items
                .iter()
                .all(|item| item.sub.as_deref() != Some("Season 4"))
        );
        // With a status it is asked about instead.
        let wanted = entry(Season {
            status: Some(EntryStatus::Want),
            ..season(4, "2028")
        });
        let asked = show_run(&wanted, &record);
        assert_eq!(asked.dropped, [(FRIEREN.to_owned(), 4)]);
        assert!(!asked.operations.contains(&removed));
        // Added by hand, or kept when asked: left alone, and not missing.
        let kept = entry(Season {
            manual: Some(true),
            ..season(4, "2028")
        });
        let left = show_run(&kept, &record);
        assert!(left.dropped.is_empty() && !left.operations.contains(&removed));
        assert!(left.record.unwrap().missing.is_empty());
        // The record keeps what is missing across a restart.
        let read = Record::from_json(&record.to_json()).unwrap();
        assert_eq!(read.missing, record.missing);
    }

    /// A split told by the seasons' shape is kept for the show's next
    /// change to write; one the entry names, or seasons all set by hand,
    /// leave nothing to keep.
    #[test]
    fn the_check_keeps_the_split_it_told_by_the_seasons_shape() {
        use lookup::split::scripted::{FRIEREN, frieren, frieren_chain};
        let splits =
            |entry: &Entry, previous: &Record| show_run(entry, previous).record.unwrap().splits;
        let old = frieren(&frieren_chain()[..2], None);
        let found = splits(&old, &Record::default());
        assert_eq!(
            found.get(FRIEREN).map(String::as_str),
            Some(lookup::split::ANILIST)
        );
        let previous = Record {
            splits: found,
            ..Record::default()
        };
        let named = frieren(&frieren_chain()[..2], Some(lookup::split::ANILIST));
        assert!(splits(&named, &previous).is_empty());
        let mut by_hand = old.clone();
        for season in by_hand.seasons.iter_mut().flatten() {
            season.manual = Some(true);
        }
        assert!(splits(&by_hand, &previous).is_empty());
        let read = Record::from_json(&previous.to_json()).unwrap();
        assert_eq!(read.splits, previous.splits);
    }

    /// A show whose stored status its seasons no longer give (a season
    /// came out) has it written, as on the phone.
    #[test]
    fn the_check_writes_the_status_a_shows_seasons_give_now() {
        use crate::model::EntryStatus;
        use lookup::split::scripted::{FRIEREN, frieren, frieren_chain};
        let mut entry = frieren(&frieren_chain(), Some(lookup::split::ANILIST));
        entry.status = EntryStatus::Want;
        let outcome = show_run(&entry, &Record::default());
        let refresh = Operation::RefreshShowStatus {
            id: FRIEREN.into(),
            today: today(),
        };
        assert_eq!(outcome.operations, [refresh]);
        let library = applied(&entry, &outcome.operations);
        assert_eq!(library.entry(FRIEREN).unwrap().status, EntryStatus::Done);
    }

    /// Where the phone and the desktop disagreed before 2026-12-05: the
    /// desktop numbered an anime's next season in its TMDB show's season
    /// list whatever split the entry was in, and its parts in AniList's
    /// chain. Frieren is two seasons and an announced third on AniList,
    /// and one season with a second announced on TMDB.
    #[test]
    fn the_next_season_and_the_parts_are_numbered_in_the_entrys_own_split() {
        use lookup::split::scripted::{
            Scripted, anilist_split, frieren, frieren_chain, season, span,
        };
        use lookup::split::{ANILIST, SeasonSplit, TMDB_SEASONS};
        let tmdb = || {
            SeasonSplit::new(
                TMDB_SEASONS,
                vec![span(1, Some(38), "2023-09-29"), span(2, None, "2027-10")],
            )
        };
        let source = || {
            let mut source = Scripted::new(ANILIST, frieren_chain(), vec![anilist_split(), tmdb()]);
            // A second part of AniList's season 2 on its way.
            source.parts = vec![lookup::ComingSeasonPart {
                season: 2,
                part: 2,
                released: Released::parse("2027-01-15").unwrap(),
            }];
            source
        };
        // In AniList's split, as the phone adds it: the announced season
        // is season 3 (TMDB's list would have called it season 2, which
        // the entry has, and found nothing), and the part is of the
        // season 2 the details show.
        let (seasons, parts) = frieren_run(source(), frieren(&frieren_chain()[..2], Some(ANILIST)));
        assert_eq!(seasons, [(3, "2027-10".to_owned())]);
        assert_eq!(parts.len(), 1);
        assert_eq!(
            parts[0].key(),
            format!("{}#2.2", lookup::split::scripted::FRIEREN)
        );
        // The same from before `seasons_from`, told by the seasons' shape.
        let (seasons, parts) = frieren_run(source(), frieren(&frieren_chain()[..2], None));
        assert_eq!(seasons, [(3, "2027-10".to_owned())]);
        assert_eq!(parts.len(), 1);
        // Kept as the TMDB show splits it, one season, and saying so: the
        // next is TMDB's season 2. AniList's season 2 (out in January) is
        // not it, and no part is recorded, since AniList's "season 2" is
        // not this entry's.
        let in_tmdb = [season(1, "2023-09-29")];
        let (seasons, parts) = frieren_run(source(), frieren(&in_tmdb, Some(TMDB_SEASONS)));
        assert_eq!(seasons, [(2, "2027-10".to_owned())]);
        // AniList's part has no season in this split: "New episodes"
        // with its date, and no number.
        assert_eq!(parts.len(), 1);
        assert!(parts[0].is_unplaced());
        assert_eq!(
            parts[0].key(),
            format!("{}#new", lookup::split::scripted::FRIEREN)
        );
        assert_eq!(parts[0].released, Released::parse("2027-01-15").unwrap());
        // From before `seasons_from`, with a TMDB list that is that one
        // season exactly: it stays TMDB's, so AniList's seasons are not
        // offered on top of it (the phone's "no re-split").
        let mut exact = source();
        exact.splits[1].seasons.truncate(1);
        let (seasons, parts) = frieren_run(exact, frieren(&in_tmdb, None));
        assert!(seasons.is_empty());
        // What AniList has coming is new episodes there, never a season.
        assert!(parts.iter().all(ComingPart::is_unplaced) && parts.len() == 1);
        // Seasons set by hand are not asked about.
        let manual: Vec<Season> = frieren_chain()[..1]
            .iter()
            .map(|s| Season {
                manual: Some(true),
                ..s.clone()
            })
            .collect();
        let asked = source();
        let (seasons, parts) = frieren_run(asked, frieren(&manual, None));
        assert!(seasons.is_empty() && parts.is_empty());
    }
    /// One Punch Man end to end on 2026-12-06, from the answers AniList,
    /// ARM and TMDB gave that day (`lookup::recorded`): the chain One
    /// Punch Man → One Punch Man 2 → One Punch Man 3 (2025-10-12) → One
    /// Punch Man 3 Part 2, not yet released, dated 2027-01-09, with no
    /// TVDB season in ARM. The owner's reports of 2026-12-05 in one run:
    /// in AniList's split the part is season 3's second part, never a
    /// season 4; in TMDB's "Sagas" group, which has 24 of the show's 37
    /// episodes, it is "New episodes", never a season 4 or 5.
    #[test]
    fn one_punch_man_as_recorded_gets_a_part_in_its_own_split_and_new_episodes_in_sagas() {
        use crate::movie_dates::Picked;
        use crate::upcoming::{self, Coming};
        use lookup::recorded;
        use lookup::split::{ANILIST, SeasonSplit, TMDB_SEASONS};
        const SHOW: &str = "anime/one-punch-man-2015";
        const SOURCE: &str = "anilist:21087";
        const TMDB_SHOW: &str = "tmdb:tv:63926";
        const SAGAS: &str = "tmdb:group:6346ae5b9bcd0f007d321cac";
        let today = Date::parse("2026-12-06").unwrap();
        let part_date = Released::parse("2027-01-09").unwrap();
        let service = recorded::service(recorded::ONE_PUNCH_MAN);
        let settings = Settings::default();

        // The splits the sources offer: AniList's chain is three seasons,
        // the part folded into the third by its title.
        let source = service.source_of(SOURCE).unwrap();
        let splits = source.season_splits(SOURCE, Some(TMDB_SHOW)).unwrap();
        let splits = SeasonSplit::distinct(splits.unwrap());
        let chain = splits.iter().find(|s| s.has(ANILIST)).unwrap().clone();
        assert_eq!(chain.count(), 3, "{chain:?}");
        assert_eq!(chain.shape(), [12, 12, 12]);
        let dates: Vec<String> = chain
            .seasons
            .iter()
            .map(|s| s.released.unwrap().to_string())
            .collect();
        assert_eq!(dates, ["2015-10-05", "2019-04-10", "2025-10-12"]);
        let listed = splits.iter().find(|s| s.has(TMDB_SEASONS)).unwrap();
        assert_eq!(listed.shape(), [12, 12, 13]);
        // "Sagas" stops after 24 of the 37 episodes, and says so; Libri
        // picks the chain on its own.
        let sagas = splits.iter().find(|s| s.has(SAGAS)).unwrap().clone();
        assert_eq!(sagas.shape(), [4, 20]);
        assert_eq!(
            sagas.covers_line(&splits).as_deref(),
            Some("Covers 24 of 37 episodes")
        );
        assert_eq!(SeasonSplit::automatic(&splits), Some(&chain));

        // The entry: in AniList's split, seasons 1 and 2 Done and season
        // 3 without a status (as "Split into" left it).
        let season = |number: u32, date: &str, status: Option<EntryStatus>| Season {
            season: number,
            released: Released::parse(date),
            status,
            fresh: None,
            manual: None,
        };
        let base = library();
        let frieren = base.entry(lookup::split::scripted::FRIEREN).unwrap();
        let entry = Entry {
            id: SHOW.into(),
            title: "One Punch Man".into(),
            released: Released::parse("2015-10-05"),
            creator: None,
            tags: Vec::new(),
            tag_categories: None,
            series: None,
            status: EntryStatus::InProgress,
            source: Some(SOURCE.into()),
            tmdb: Some(TMDB_SHOW.into()),
            seasons_from: Some(ANILIST.into()),
            seasons: Some(vec![
                season(1, "2015-10-05", Some(EntryStatus::Done)),
                season(2, "2019-04-10", Some(EntryStatus::Done)),
                season(3, "2025-10-12", None),
            ]),
            ..frieren.clone()
        };
        let numbers = |library: &Library| -> Vec<u32> {
            let show = library.entry(SHOW).unwrap();
            show.season_list().iter().map(|s| s.season).collect()
        };
        let found_seasons = |outcome: &Outcome| -> Vec<String> {
            let seasons = outcome
                .items
                .iter()
                .filter(|item| matches!(item.kind, Kind::Season { .. }));
            seasons.map(|item| item.key.clone()).collect()
        };
        // What Coming soon lists for the show: each row's key, and its
        // name with its date in full, "Season 3, Part 2 · Jan 9, 2027".
        let coming_soon = |library: &Library, parts: &[ComingPart], today: Date| {
            let coming = Coming {
                parts: parts.to_vec(),
                ..Coming::default()
            };
            let rows = upcoming::library_upcoming(library, today, &Picked::default(), &coming);
            let rows = rows.iter().filter(|row| row.entry.id == SHOW);
            rows.map(|row| {
                let date = row.released.map(Released::long).unwrap_or_default();
                let line = format!("{} · {date}", row.sub().unwrap_or_default());
                (row.key(), line)
            })
            .collect::<Vec<(String, String)>>()
        };

        // The check in AniList's split: no season is added, and the part
        // is recorded as season 3's second.
        let first = run(
            &service,
            &applied(&entry, &[]),
            today,
            &settings,
            &Record::default(),
            None,
        );
        assert!(first.complete, "{:?}", first.failures);
        assert_eq!(first.dropped, []);
        let library = applied(&entry, &first.operations);
        assert_eq!(numbers(&library), [1, 2, 3], "{:?}", first.operations);
        assert_eq!(found_seasons(&first), [] as [String; 0]);
        let parts = first.parts.clone().unwrap();
        assert_eq!(
            parts,
            [ComingPart {
                entry_id: SHOW.into(),
                season: 3,
                part: 2,
                released: part_date,
            }]
        );
        assert_eq!(
            coming_soon(&library, &parts, today),
            [(
                format!("{SHOW}#3.2"),
                "Season 3, Part 2 · Jan 9, 2027".to_owned()
            )]
        );

        // The page's own date column has the day too.
        assert_eq!(upcoming::date_label(Some(part_date), today), "Jan 9, 2027");

        // "Split into" moves the entry to the Sagas group: two arcs, the
        // statuses carried over by episode range.
        let show = library.entry(SHOW).unwrap();
        let moved = Entry {
            seasons_from: Some(SAGAS.into()),
            seasons: Some(sagas.seasons_from(show.season_list(), Some(&chain), today)),
            ..show.clone()
        };
        let statuses: Vec<Option<EntryStatus>> =
            moved.season_list().iter().map(|s| s.status).collect();
        assert_eq!(statuses, [Some(EntryStatus::Done); 2]);

        // The show is asked again at once, then on a later day by Check
        // now: the group has no season for what AniList dates, so it is
        // "New episodes", and no season is ever added to the two arcs.
        let mut library = applied(&moved, &[]);
        let mut record = first.record.clone().unwrap();
        let mut parts = parts;
        let later = Date::parse("2026-12-20").unwrap();
        for (day, force) in [(today, false), (later, true)] {
            let options = Options {
                force,
                parts: parts.clone(),
                again: BTreeSet::from([SHOW.to_owned()]),
                ..Options::default()
            };
            let again = run_with(&service, &library, day, &settings, &record, None, &options);
            assert!(again.complete, "{:?}", again.failures);
            for operation in &again.operations {
                operation.clone().apply_to(&mut library).unwrap();
            }
            assert_eq!(numbers(&library), [1, 2], "{:?}", again.operations);
            assert_eq!(again.dropped, []);
            assert_eq!(found_seasons(&again), [] as [String; 0]);
            if let Some(found) = again.parts.clone() {
                parts = found;
            }
            assert_eq!(parts, [ComingPart::new_episodes(SHOW, part_date)]);
            assert_eq!(
                coming_soon(&library, &parts, day),
                [(
                    format!("{SHOW}#new"),
                    "New episodes · Jan 9, 2027".to_owned()
                )]
            );
            // Nothing of the first run's survives the change of split.
            let state_items: Vec<&Found> = again
                .items
                .iter()
                .filter(|item| !item.is_stale(&library, &BTreeMap::new()))
                .filter(|item| matches!(item.kind, Kind::Season { .. }))
                .collect();
            assert!(state_items.is_empty(), "{state_items:?}");
            if let Some(next) = again.record.clone() {
                record = next;
            }
        }
    }

    /// The cases the phone runs too: what Discover lists of the library
    /// and of what the check found.
    #[test]
    fn the_shared_cases_give_the_same_rows_as_on_the_phone() {
        use crate::upcoming::{SortKey, compare};
        let json = fixtures::coming_titles();
        let today = fixtures::coming_today();
        let (library, _) = fixtures::coming_library();
        let found: Vec<Found> = (json["found"].as_array().unwrap().iter())
            .map(|row| {
                let text = |key: &str| row[key].as_str().unwrap_or_default().to_owned();
                Found {
                    media: serde_json::from_value(row["type"].clone()).unwrap(),
                    title: text("title"),
                    released: row["released"].as_str().and_then(Released::parse),
                    key: text("source"),
                    source: text("source"),
                    creator: None,
                    owner: match row["series"].as_str() {
                        Some(series) => format!("series/games/{}", series.to_lowercase()),
                        None => "directors/someone".into(),
                    },
                    kind: match (row["via"].as_str(), row["series"].as_str()) {
                        (Some("series"), Some(series)) => Kind::Part {
                            series: series.into(),
                        },
                        (_, Some(series)) => Kind::Franchise {
                            series: series.into(),
                        },
                        _ => Kind::Creator,
                    },
                    ..library_title(&library.entries[0], None)
                }
            })
            .filter(|found| found.is_kept_on(today))
            .collect();
        let mut state = State {
            rows: rows_of(&found),
            ..State::default()
        };
        state.list_library(&library, 1, today, &Picked::default());
        let mut settings = Settings::default();
        settings.not_interested = serde_json::from_value(json["not_interested"].clone()).unwrap();
        for (kind, ids) in json["unfollowed"].as_object().unwrap() {
            for id in ids.as_array().unwrap() {
                let kind = Follow::from_key(kind).unwrap();
                unfollow(&mut settings, kind, id.as_str().unwrap());
            }
        }
        let mut rows = state.visible(&library, &settings);
        rows.sort_by(|a, b| {
            let key = |found: &Found| SortKey::of(found.date(), today);
            compare(key(a), &a.title, key(b), &b.title)
        });
        let keys: Vec<&str> = rows.iter().map(|found| found.key.as_str()).collect();
        assert_eq!(json!(keys), json["discover"]);
        let out: Vec<&str> = (rows.iter())
            .filter(|found| upcoming::GroupKey::of(found.date(), today) == upcoming::GroupKey::Out)
            .map(|found| found.key.as_str())
            .collect();
        assert_eq!(json!(out), json["out"]);
    }

    /// What was found while it was ahead leaves the page on the day its
    /// month is over, without waiting for a run; a movie by the date the
    /// Release dates setting picks.
    #[test]
    fn a_recorded_title_leaves_when_it_has_been_out_for_a_month() {
        let library = library();
        let found = |dates: Option<MovieDates>| Found {
            released: Released::parse("2026-11-24"),
            dates,
            key: "tmdb:movie:1".into(),
            source: "tmdb:movie:1".into(),
            title: "Not in the library".into(),
            kind: Kind::Creator,
            ..library_title(&library.entries[0], None)
        };
        let day = |text: &str| Date::parse(text).unwrap();
        let listed = |found: Found, setting: ReleaseDates, on: &str| {
            let mut state = State {
                rows: rows_of(&[found]),
                ..State::default()
            };
            state.list_by(setting);
            state.list_library(&library, 1, day(on), &Picked::default());
            (state.visible(&library, &Settings::default()).iter()).any(|f| f.key == "tmdb:movie:1")
        };
        assert!(listed(found(None), ReleaseDates::Both, "2026-11-20"));
        assert!(listed(found(None), ReleaseDates::Both, "2026-12-24"));
        assert!(!listed(found(None), ReleaseDates::Both, "2026-12-25"));
        let dates = Some(MovieDates {
            cinema: Released::parse("2026-11-24"),
            digital: Released::parse("2027-02-01"),
        });
        assert!(found(dates).is_kept_on(day("2027-01-20")));
        assert!(!listed(found(dates), ReleaseDates::Both, "2027-01-20"));
        assert!(listed(found(dates), ReleaseDates::Digital, "2027-01-20"));
    }

    /// A record from before titles were checked for evidence loses those
    /// found by name, and one run asks everything again.
    #[test]
    fn a_record_of_older_rules_is_asked_again_at_once() {
        let library = library();
        let outcome = fake_run(&library);
        let now = Timestamp::parse("2026-10-19T09:12:00Z").unwrap();
        let mut record = outcome.record.unwrap();
        record.checked = Some(now);
        let mut json = record.to_json();
        json["missing"] = json!(["shows/severance:9"]);
        assert_eq!(Record::from_json(&json).unwrap().missing.len(), 1);
        json["version"] = json!(4);
        let old = Record::from_json(&json).unwrap();
        assert!(!old.items.iter().any(Found::is_franchise));
        assert!(old.asked.is_empty() && old.done.is_empty());
        assert!(old.missing.is_empty(), "not twice on one day");
        // The rest is listed until it is asked again.
        assert!(!old.items.is_empty());
        let state = State {
            record: old.clone(),
            ..State::default()
        };
        assert!(state.is_due(now), "though it ran today");
        let again = run(
            &Service::fake(),
            &library,
            today(),
            &Settings::default(),
            &old,
            None,
        );
        assert!(again.items.iter().any(|i| i.key == KINGDOM));
        let mut state = state;
        state.finish(again, now);
        assert!(!state.is_due(now), "once");
    }

    /// The franchise stage keeps a title only with evidence.
    #[test]
    fn a_title_that_only_shares_the_series_name_is_not_kept() {
        let (counting, service) = counting();
        counting.unrelated.store(true, Ordering::Relaxed);
        let outcome = run(
            &service,
            &library(),
            today(),
            &Settings::default(),
            &Record::default(),
            None,
        );
        assert!(outcome.complete);
        assert!(!outcome.items.iter().any(|i| i.key == KINGDOM));
    }

    #[test]
    fn one_title_under_two_ids_is_one_row_and_a_remake_is_its_own() {
        let library = library();
        let found = |title: &str, key: &str, released: &str, kind: Kind| Found {
            media: MediaType::Movies,
            title: title.into(),
            creator: None,
            released: Released::parse(released),
            key: key.into(),
            source: key.into(),
            kind,
            ..library_title(&library.entries[0], None)
        };
        let part = Kind::Part {
            series: "Series".into(),
        };
        let rows = rows_of(&[
            found("Title Vol. 2", "tmdb:movie:1", "2027", Kind::Creator),
            found("Title, Volume 2", "tmdb:movie:2", "2027-03", part),
            found("Title 2", "tmdb:movie:3", "2035", Kind::Creator),
        ]);
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["tmdb:movie:2", "tmdb:movie:3"]);
    }

    /// A provider with titles that have no date: a movie series with two
    /// parts more, and what a followed studio has in the works. One stands
    /// for TMDB (`games` false), one for IGDB.
    struct Undated {
        games: bool,
    }

    impl Source for Undated {
        fn id(&self) -> &'static str {
            if self.games { "igdb" } else { "tmdb" }
        }
        fn name(&self) -> &'static str {
            self.id()
        }
        fn types(&self) -> &'static [MediaType] {
            match self.games {
                true => &[MediaType::Games],
                false => &[MediaType::Movies, MediaType::Shows],
            }
        }
        fn is_configured(&self) -> bool {
            true
        }
        fn issued(&self, source: &str) -> bool {
            source.starts_with(self.id())
        }
        fn search(&self, _: &str, _: MediaType, _: usize) -> Reply<lookup::Hits> {
            Ok(lookup::Hits::of(Vec::new()))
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
        fn series_parts(&self, _: &str, name: Option<&str>) -> Reply<Option<SeriesParts>> {
            let part = |number: u32, title: &str, year: Option<u16>| SeriesPart {
                number: Some(number),
                title: title.into(),
                year,
                released: None,
                source: Some(format!("tmdb:movie:{number}")),
                creator: None,
                cover: None,
                extra: false,
            };
            Ok((!self.games).then(|| SeriesParts {
                name: name.unwrap_or_default().into(),
                parts: vec![
                    part(1, "Part one", Some(2020)),
                    part(2, "Part two, canceled", None),
                    part(3, "Part three, rumored", None),
                    part(4, "Part four, rumored", None),
                ],
            }))
        }
        fn announced(&self, source: &str, _: Option<&str>) -> Reply<Option<Announced>> {
            Ok(Some(Announced {
                stage: match source {
                    "tmdb:movie:2" => Stage::Canceled,
                    _ => Stage::Planned,
                },
                released: None,
                listed: true,
            }))
        }
        fn creator_kinds(&self) -> &'static [FollowKind] {
            &[FollowKind::Studios]
        }
        fn find_creator(&self, _: FollowKind, name: &str) -> Reply<Option<lookup::CreatorMatch>> {
            Ok(Some(lookup::CreatorMatch {
                provider_id: format!("{}:company:{name}", self.id()),
                inactive: None,
            }))
        }
        fn creator_releases(&self, _: &str, _: FollowKind, _: Date) -> Reply<Vec<Match>> {
            let game = |id: u32, platforms: &[&str], stage| Match {
                stage: Some(stage),
                platforms: platforms.iter().map(|p| (*p).to_owned()).collect(),
                ..Match::new(MediaType::Games, format!("Game {id}"), format!("igdb:{id}"))
            };
            Ok(match self.games {
                true => vec![
                    game(1, &["PC"], Stage::Production),
                    game(2, &["iOS"], Stage::Production),
                    game(3, &["PC"], Stage::Canceled),
                    game(4, &[], Stage::Planned),
                ],
                false => Vec::new(),
            })
        }
    }

    /// What has no date: the next part of a followed series though only
    /// rumored, and a followed studio's game that is to come to the
    /// owner's platform. Not a second rumored part, nor what is canceled,
    /// planned or for another platform.
    #[test]
    fn undated_titles_are_found_by_how_far_along_they_are() {
        use crate::model::{Series, TagCategory};
        let mut library = library();
        let entry = |media: MediaType| {
            let of_type = |e: &&Entry| e.media == media;
            library.entries.iter().find(of_type).unwrap().clone()
        };
        let movie = Entry {
            title: "Part one".into(),
            source: Some("tmdb:movie:1".into()),
            status: EntryStatus::Done,
            released: Released::parse("2020"),
            tags: Vec::new(),
            series: Some(Series {
                name: "Parts".into(),
                number: Some(1),
                cover: None,
            }),
            ..entry(MediaType::Movies)
        };
        let game = Entry {
            source: Some("igdb:9".into()),
            status: EntryStatus::Done,
            series: None,
            tags: vec!["studio".into()],
            ..entry(MediaType::Games)
        };
        library.entries = vec![movie, game];
        (library.tags).insert(TagCategory::Studios, vec!["studio".into()]);
        let sources: Vec<Arc<dyn Source>> = vec![
            Arc::new(Undated { games: false }),
            Arc::new(Undated { games: true }),
        ];
        let mut settings = Settings::default();
        settings.platform = Some("PC".into());
        let outcome = run(
            &Service::with(sources, true),
            &library,
            today(),
            &settings,
            &Record::default(),
            None,
        );
        assert!(outcome.complete, "{:?}", outcome.failures);
        let mut found: Vec<&str> = outcome.items.iter().map(|i| i.key.as_str()).collect();
        found.sort_unstable();
        assert_eq!(found, ["igdb:1", "tmdb:movie:3"]);
        assert!(outcome.items.iter().all(|item| item.released.is_none()));
    }
}
