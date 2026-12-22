//! The background check of the online links, for every type (2026-12-22):
//! does the record behind an entry's `source` still exist, and what stands
//! in for one that does not. Beside it the albums without a link are looked
//! up for a likely match (`album_match`). What it finds goes to
//! `matches.json` and is reviewed in Settings › Library data
//! (`screens::library_data`).
//!
//! The rules:
//!
//! - Only a clear "not found" of the source counts against a link
//!   ([`source`]): never a timeout, a rate limit or a server error. It is
//!   broken after three of them, on checks at least two days apart
//!   ([`count_miss`], [`is_dead`]); one good answer starts over.
//! - A record the source says was merged into another is followed at once.
//! - A dead link is replaced without asking only when exactly one record is
//!   near-identical: for an album [`near_identical`], for a movie or a show
//!   the same IMDb ID, for an anime the same MyAnimeList id (which is how
//!   AniList's merged records are told). Books, songs and games have no
//!   such rule: IGDB knows no IMDb IDs. Everything else is a broken link,
//!   with a possible replacement when there is one.
//! - A link that was flagged before, or that the owner keeps, is never
//!   replaced without asking.
//! - A show keeps its seasons; when the new record splits them in another
//!   way ([`split_differs`]) the owner is asked to look.
//!
//! [`look`] is one check, run on the blocking pool; [`Store`] says what is
//! next and remembers, on this computer alone, when each title was last
//! checked and what its link showed. The checks go one at a time with a
//! pause between them, so a full pass takes days.

pub mod compare;
pub mod demo;
pub mod snapshot;
pub mod source;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::album_match::{self, Candidate};
use crate::lookup::http::str_at;
use crate::lookup::text::loose_title;
use crate::lookup::{MusicList, MusicRequest, MusicScope, Reply, Service, TrackInfo};
use crate::matches::{Matches, Reason};
use crate::model::{Date, Entry, Library, MediaType, Season};
use crate::music;
use crate::storage;

pub use snapshot::Snapshot;
use source::Verdict;

/// How many clear "not found"s break a link, the least days between two
/// that count, and between the first and the last.
const MISSES: usize = 3;
const APART: i64 = 2;
const SPAN: i64 = 3;
/// Two lengths this many seconds apart are the same track's.
const NEAR_LENGTH: u32 = 3;
/// The most albums whose tracks one look for a replacement asks for.
const MOST_ASKED: usize = 8;
/// The share of a dead album's tracks a possible replacement must have.
const POSSIBLE: f32 = 0.5;

/// How long after the start the first check waits, how long the checks keep
/// apart, and how long after the last key or click the app counts as idle.
pub const DELAY: Duration = Duration::from_secs(150);
pub const EVERY: Duration = Duration::from_secs(40);
pub const IDLE: Duration = Duration::from_secs(20);
/// How long the checks wait after an answer that said nothing.
const PAUSE: Duration = Duration::from_secs(15 * 60);
/// How many titles are checked in a day, and how many days after a full
/// pass began the next one does.
const A_DAY: u32 = 200;
const PASS: i64 = 14;

/// How many rows unseen, or how old the oldest, before Home mentions them,
/// and how many days between two mentions.
const MANY: usize = 10;
const OLD: i64 = 60;
const A_MONTH: i64 = 30;

// The rules.

/// Counts a clear "not found" on `today`; false when the last one is too
/// recent to count again. Of more than three the first and the last two are
/// kept.
pub fn count_miss(days: &mut Vec<Date>, today: Date) -> bool {
    if days
        .last()
        .is_some_and(|last| last.days_until(today) < APART)
    {
        return false;
    }
    days.push(today);
    if days.len() > MISSES {
        days.remove(1);
    }
    true
}

/// Whether the days a link was not found on make it a broken one.
pub fn is_dead(days: &[Date]) -> bool {
    days.len() >= MISSES
        && match (days.first(), days.last()) {
            (Some(first), Some(last)) => first.days_until(*last) >= SPAN,
            _ => false,
        }
}

/// Whether the album `their` is the dead one under another id: the same
/// artist and title, as many tracks, all of them but one at most the same
/// title and length. The year may differ, since a reissue is dated anew.
pub fn near_identical(last: &Snapshot, their: &Snapshot) -> bool {
    let creators = (&last.creator, &their.creator);
    let same_artist = matches!(creators, (Some(a), Some(b)) if album_match::same_text(a, b));
    let count = last.tracks.len();
    if !album_match::same_text(&last.title, &their.title)
        || !same_artist
        || count == 0
        || count != their.tracks.len()
    {
        return false;
    }
    let seconds = |track: &snapshot::SeenTrack| {
        let length = track.length.as_deref()?;
        album_match::seconds_of(length)
    };
    let pairs = compare::fit(last, their).tracks;
    let same = last.tracks.iter().zip(pairs).filter(|(track, place)| {
        let their = place.map(|place| &their.tracks[place]);
        match (seconds(track), their.and_then(seconds)) {
            (Some(own), Some(theirs)) => own.abs_diff(theirs) <= NEAR_LENGTH,
            _ => false,
        }
    });
    // Of one or two tracks none may be another.
    let spared = usize::from(count > 2);
    same.count() + spared >= count
}

/// Whether the seasons `theirs` are another split than the entry's own: one
/// of the entry's is missing there or starts at another time. Seasons only
/// the new record has are the season check's business.
pub fn split_differs(own: &[Season], theirs: &[Season]) -> bool {
    let month = |season: &Season| {
        let released = season.released?;
        Some(i32::from(released.year) * 12 + i32::from(released.month?))
    };
    own.iter().filter(|s| s.season > 0).any(|season| {
        let same = theirs.iter().find(|s| s.season == season.season);
        same.is_none_or(|same| match (month(season), month(same)) {
            (Some(own), Some(theirs)) => own.abs_diff(theirs) > 1,
            _ => false,
        })
    })
}

/// Whether Home mentions the rows not seen yet, each with the day it was
/// written; `last` is when it last did.
pub fn nudges(unseen: &[(String, Date)], last: Option<Date>, today: Date) -> bool {
    last.is_none_or(|last| last.days_until(today) >= A_MONTH)
        && (unseen.len() >= MANY || unseen.iter().any(|(_, day)| day.days_until(today) > OLD))
}

// One check.

/// How a dead link of the entry is to be treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// The owner confirmed the link: it may be replaced without asking.
    Confirmed,
    /// Libri put it there and the owner has not seen that yet: ask.
    Unseen,
    /// Under Broken links already, with a replacement or without.
    Broken { replacement: bool },
    /// "Keep anyway".
    Kept,
}

/// What a check goes by.
#[derive(Debug, Clone)]
pub struct Ask {
    pub entry: Entry,
    /// What the link showed when this computer last read it.
    pub last: Option<Snapshot>,
    /// The album's track list as the app has it, for a link never read.
    pub tracks: Vec<TrackInfo>,
    /// The days the link was not found on so far.
    pub misses: Vec<Date>,
    pub standing: Standing,
    pub today: Date,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The link works; what it shows.
    Alive(Box<Snapshot>),
    /// Not found, and nothing to do about it (yet).
    Missing(Vec<Date>),
    /// The link is dead and the record `to` takes its place.
    Relink {
        last: Box<Snapshot>,
        to: Box<Snapshot>,
        reason: Reason,
        split: bool,
    },
    /// The link is dead: the owner decides.
    Broken {
        not_found: Vec<Date>,
        last: Box<Snapshot>,
        replacement: Option<Box<Snapshot>>,
    },
}

/// Checks the entry's link. A failure is no verdict: nothing is concluded,
/// and it is asked again another time.
pub fn look(service: &Service, ask: &Ask) -> Reply<Outcome> {
    let source = ask.entry.source.clone().unwrap_or_default();
    let last = || {
        let known = ask.last.clone().filter(|last| last.source == source);
        Box::new(known.unwrap_or_else(|| Snapshot::of_entry(&ask.entry, &ask.tracks)))
    };
    let seen = |mut snapshot: Box<Snapshot>| {
        snapshot.seen = Some(ask.today);
        snapshot
    };
    let asks_first = ask.standing != Standing::Confirmed;
    match source::check(service, &source, &ask.entry)? {
        Verdict::Alive(snapshot) => return Ok(Outcome::Alive(seen(snapshot))),
        Verdict::Moved(to) => {
            if matches!(ask.standing, Standing::Kept | Standing::Broken { .. }) {
                return Ok(Outcome::Missing(ask.misses.clone()));
            }
            if let Verdict::Alive(to) = source::check(service, &to, &ask.entry)? {
                return Ok(Outcome::Relink {
                    last: last(),
                    split: another_split(service, &to.source, &ask.entry)?,
                    to: seen(to),
                    reason: Reason::Merged,
                });
            }
        }
        Verdict::Gone => {}
    }
    let mut misses = ask.misses.clone();
    match ask.standing {
        Standing::Kept | Standing::Broken { replacement: true } => {
            return Ok(Outcome::Missing(Vec::new()));
        }
        Standing::Broken { replacement: false } => {}
        Standing::Confirmed | Standing::Unseen => {
            count_miss(&mut misses, ask.today);
            if !is_dead(&misses) {
                return Ok(Outcome::Missing(misses));
            }
        }
    }
    let last = last();
    // Without an answer about a replacement the day still counts; the next
    // check looks again.
    let Ok(found) = replacement(service, &ask.entry, &last) else {
        return Ok(Outcome::Missing(misses));
    };
    Ok(match found {
        Some((to, Some(reason))) if !asks_first => Outcome::Relink {
            split: match another_split(service, &to.source, &ask.entry) {
                Ok(split) => split,
                Err(_) => return Ok(Outcome::Missing(misses)),
            },
            last,
            to: seen(to),
            reason,
        },
        found => Outcome::Broken {
            not_found: misses,
            last,
            replacement: found.map(|(to, _)| seen(to)),
        },
    })
}

/// Whether the record `to` splits the entry's seasons in another way.
fn another_split(service: &Service, to: &str, entry: &Entry) -> Reply<bool> {
    let own = entry.season_list();
    if !entry.uses_seasons() || own.is_empty() || own.iter().all(|s| s.manual == Some(true)) {
        return Ok(false);
    }
    let theirs = source::seasons_in(service, to, entry)?;
    Ok(theirs.is_none_or(|theirs| split_differs(own, &theirs)))
}

/// The record that may stand in for the dead link `last` is of, and, when it
/// is that record beyond doubt, why it has another id.
fn replacement(
    service: &Service,
    entry: &Entry,
    last: &Snapshot,
) -> Reply<Option<(Box<Snapshot>, Option<Reason>)>> {
    if entry.media == MediaType::Music {
        return if music::is_song(entry) {
            Ok(song(service, last)?.map(|song| (song, None)))
        } else {
            album(service, last)
        };
    }
    let known = match entry.media {
        MediaType::Movies | MediaType::Shows => last.imdb.as_ref().map(|id| format!("imdb:{id}")),
        MediaType::Anime => last.mal.map(|id| format!("mal:{id}")),
        _ => None,
    };
    if let Some(known) = known
        && let Some(asked) = service.source_of(&last.source)
    {
        let mut ids = source::ids_in(&asked.raw_by(&known, entry.media)?, entry.media);
        ids.retain(|id| *id != last.source);
        if let [only] = ids.as_slice()
            && let Verdict::Alive(to) = source::check(service, only, entry)?
        {
            let same = compare::same_imdb(last, &to) || (last.mal.is_some() && last.mal == to.mal);
            return Ok(Some((to, same.then_some(Reason::Merged))));
        }
    }
    let year = last.released.map(|released| released.year);
    for asked in service.sources_for(entry.media) {
        let creator = last.creator.as_deref();
        let Some(found) = asked.match_title(&last.title, entry.media, year, creator)? else {
            continue;
        };
        if found.source == last.source {
            continue;
        }
        if let Verdict::Alive(to) = source::check(service, &found.source, entry)? {
            return Ok(Some((to, None)));
        }
    }
    Ok(None)
}

fn album(service: &Service, last: &Snapshot) -> Reply<Option<(Box<Snapshot>, Option<Reason>)>> {
    let Some(catalog) = service.music() else {
        return Ok(None);
    };
    let artist = last.creator.as_deref().map(str::trim);
    let named = artist.filter(|artist| !artist.is_empty() && !album_match::is_various(artist));
    let mut candidates: Vec<Candidate> = Vec::new();
    for (found, count) in catalog.albums_titled(&loose_title(&last.title), named)? {
        let candidate = Candidate::of(&found, count);
        let same = album_match::same(&candidate.title, &last.title)
            && artist.is_none_or(|a| album_match::same_artist(a, &candidate.artist));
        let known = candidates.iter().any(|c| c.source == candidate.source);
        if same && !known && candidate.source != last.source {
            candidates.push(candidate);
        }
    }
    let count = last.tracks.len();
    candidates.sort_by_key(|c| c.count.map_or(usize::MAX, |n| count.abs_diff(n as usize)));
    candidates.truncate(MOST_ASKED);
    let mut read: Vec<Box<Snapshot>> = Vec::new();
    for candidate in &candidates {
        let Some(asked) = service.source_of(&candidate.source) else {
            continue;
        };
        let answer = source::read(&candidate.source, asked.raw_record(&candidate.source))?;
        if let Verdict::Alive(snapshot) = answer {
            read.push(snapshot);
        }
    }
    let identical: Vec<usize> = (0..read.len())
        .filter(|at| near_identical(last, &read[*at]))
        .collect();
    if let Some(at) = identical.first() {
        let reason = (identical.len() == 1).then_some(Reason::Reissued);
        return Ok(Some((read.swap_remove(*at), reason)));
    }
    if count == 0 {
        let first = read.into_iter().next();
        return Ok(first.map(|album| (album, None)));
    }
    let scored = read.into_iter().map(|album| {
        let matched = compare::matched_tracks(last, &album);
        (matched, count.abs_diff(album.tracks.len()), album)
    });
    let best = scored.max_by_key(|(matched, off, _)| (*matched, std::cmp::Reverse(*off)));
    Ok(best
        .filter(|(matched, ..)| *matched as f32 >= POSSIBLE * count as f32)
        .map(|(.., album)| (album, None)))
}

/// The song under another id: the same title by the same artist, of the
/// same album first.
fn song(service: &Service, last: &Snapshot) -> Reply<Option<Box<Snapshot>>> {
    let Some(catalog) = service.music() else {
        return Ok(None);
    };
    let artist = last.creator.as_deref().unwrap_or_default();
    let query = format!("{artist} {}", last.title);
    let list = MusicList::Search(query.trim().to_owned());
    let page = catalog.music_page(
        &MusicRequest::first(list, MusicScope::Songs),
        crate::lookup::MUSIC_PAGE,
    )?;
    let same = |found: &&crate::lookup::Match| {
        found.source != last.source
            && album_match::same_text(&found.title, &last.title)
            && album_match::same_artist(artist, found.creator.as_deref().unwrap_or_default())
    };
    let album = |found: &&crate::lookup::Match| match (&found.album, &last.album) {
        (Some(a), Some(b)) => album_match::same_text(a, b),
        _ => false,
    };
    let mut hits: Vec<&crate::lookup::Match> = page.matches.iter().filter(same).collect();
    hits.sort_by_key(|found| !album(found));
    let Some(hit) = hits.first() else {
        return Ok(None);
    };
    let Some(asked) = service.source_of(&hit.source) else {
        return Ok(None);
    };
    Ok(
        match source::read(&hit.source, asked.raw_record(&hit.source))? {
            Verdict::Alive(snapshot) => Some(snapshot),
            _ => None,
        },
    )
}

/// The candidate of a suggestion another device found, read by its id.
pub fn candidate(service: &Service, source: &str) -> Reply<Option<Candidate>> {
    let Some(asked) = service.source_of(source) else {
        return Ok(None);
    };
    Ok(match source::read(source, asked.raw_record(source))? {
        Verdict::Alive(snapshot) => Some(snapshot.candidate()),
        _ => None,
    })
}

// What this computer remembers.

/// When a title was last checked, and the days its link was not found on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Checked {
    /// The link that was checked; empty for an album without one.
    source: String,
    day: Option<Date>,
    misses: Vec<Date>,
}

/// The last full pass: the day it was done, and how many titles it went
/// through by type.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Full {
    pub day: Option<Date>,
    pub counts: Vec<(MediaType, usize)>,
}

/// What to check next.
#[derive(Debug, Clone)]
pub enum Work {
    /// Whether the link still works.
    Link(Box<Ask>),
    /// A likely match for an album without a link.
    Album(Box<Entry>),
}

/// The background check's own record, on this computer alone:
/// `link_checks.json` beside the library and a folder `links/` with what
/// each link last showed. In memory only without a folder.
#[derive(Debug, Default)]
pub struct Store {
    dir: Option<PathBuf>,
    checked: BTreeMap<String, Checked>,
    /// The day the pass under way began.
    pass: Option<Date>,
    pub full: Full,
    /// When Home last mentioned what is new.
    pub nudged: Option<Date>,
    /// The day, and how many titles were checked on it.
    spent: (Option<Date>, u32),
    snapshots: HashMap<String, Snapshot>,
    /// The title being checked.
    looking: Option<String>,
    /// The titles whose checks got no answer since the app opened: they come
    /// after the others, so one a source chokes on never holds them up.
    stalled: Vec<String>,
    /// No check before this: the last one got no answer.
    paused: Option<Instant>,
}

const FILE: &str = "link_checks.json";
const FOLDER: &str = "links";

impl Store {
    pub fn at(dir: &Path) -> Store {
        let text = storage::read_if_exists(&dir.join(FILE)).ok().flatten();
        let json: Value = text
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let day = |json: &Value, key: &str| str_at(json, key).and_then(Date::parse);
        let rows = json["checked"].as_object().into_iter().flatten();
        let checked = rows.map(|(id, row)| {
            let misses = row["not_found"].as_array().into_iter().flatten();
            let checked = Checked {
                source: str_at(row, "source").unwrap_or_default().to_owned(),
                day: day(row, "day"),
                misses: misses
                    .filter_map(Value::as_str)
                    .filter_map(Date::parse)
                    .collect(),
            };
            (id.clone(), checked)
        });
        let counts = json["full"]["counts"].as_object().into_iter().flatten();
        let counts = counts.filter_map(|(key, count)| {
            let media = MediaType::ALL.into_iter().find(|m| m.key() == key)?;
            Some((media, usize::try_from(count.as_u64()?).ok()?))
        });
        Store {
            checked: checked.collect(),
            pass: day(&json, "pass"),
            full: Full {
                day: day(&json["full"], "day"),
                counts: counts.collect(),
            },
            nudged: day(&json, "nudged"),
            spent: (
                day(&json, "spent_on"),
                json["spent"].as_u64().unwrap_or_default() as u32,
            ),
            dir: Some(dir.to_owned()),
            ..Store::default()
        }
    }

    fn save(&self) {
        let Some(dir) = &self.dir else {
            return;
        };
        let text = |day: Option<Date>| day.map(|day| day.to_string());
        let mut checked = serde_json::Map::new();
        for (id, row) in &self.checked {
            let mut json = json!({"source": row.source, "day": text(row.day)});
            if !row.misses.is_empty() {
                let days: Vec<String> = row.misses.iter().map(Date::to_string).collect();
                json["not_found"] = json!(days);
            }
            checked.insert(id.clone(), json);
        }
        let counts = self.full.counts.iter();
        let counts: serde_json::Map<String, Value> = counts
            .map(|(media, count)| (media.key().to_owned(), json!(count)))
            .collect();
        let json = json!({
            "pass": text(self.pass),
            "full": {"day": text(self.full.day), "counts": counts},
            "nudged": text(self.nudged),
            "spent_on": text(self.spent.0),
            "spent": self.spent.1,
            "checked": checked,
        });
        storage::write_later(&dir.join(FILE), format!("{json}\n"));
    }

    /// What the entry's link showed when it was last read here.
    pub fn snapshot(&self, id: &str, source: &str) -> Option<Snapshot> {
        let known = self.snapshots.get(id).cloned().or_else(|| {
            let text = storage::read_if_exists(&self.snapshot_path(id)?).ok()??;
            Snapshot::from_value(&serde_json::from_str(&text).ok()?)
        });
        known.filter(|snapshot| snapshot.source == source)
    }

    fn snapshot_path(&self, id: &str) -> Option<PathBuf> {
        let name = format!("{}.json", id.replace('/', "."));
        Some(self.dir.as_ref()?.join(FOLDER).join(name))
    }

    /// Keeps what the entry's link shows now.
    pub fn keep(&mut self, id: &str, snapshot: &Snapshot) {
        match self.snapshot_path(id) {
            Some(path) => storage::write_later(&path, format!("{}\n", snapshot.to_value())),
            None => {
                self.snapshots.insert(id.to_owned(), snapshot.clone());
            }
        }
    }

    /// Whether the background check goes through the entry at all: a link
    /// whose source can be asked, or an album that may be suggested a
    /// match.
    fn covers(entry: &Entry, matches: &Matches, service: &Service) -> bool {
        match &entry.source {
            Some(source) => service
                .source_of(source)
                .is_some_and(|source| source.is_configured()),
            None => music::is_unlinked_album(entry) && !matches.is_quiet(&entry.id),
        }
    }

    /// The first title to check now; none while a check is on its way,
    /// after one that got no answer, once the day's are done, or between
    /// two passes. `snapshots` and track lists are read for the one title
    /// alone.
    pub fn next(
        &mut self,
        library: &Library,
        matches: &Matches,
        service: &Service,
        today: Date,
    ) -> Option<Work> {
        if self.looking.is_some() || self.paused.is_some_and(|until| Instant::now() < until) {
            return None;
        }
        if self.spent.0 == Some(today) && self.spent.1 >= A_DAY {
            return None;
        }
        let pass = match self.pass {
            Some(pass) if self.full.day.is_none_or(|full| full < pass) => pass,
            // The last pass is done: the next one begins two weeks after it
            // did.
            Some(pass) if pass.days_until(today) < PASS => {
                let again = self.again(library, today)?;
                return Some(self.start(again, matches, today));
            }
            _ => {
                self.pass = Some(today);
                today
            }
        };
        if let Some(entry) = self.again(library, today) {
            return Some(self.start(entry, matches, today));
        }
        let covered = || {
            library
                .entries
                .iter()
                .filter(|entry| Store::covers(entry, matches, service))
        };
        let due = || covered().filter(|entry| !self.is_done(entry, pass));
        let fresh = due().find(|entry| !self.stalled.contains(&entry.id));
        let due = fresh.or_else(|| {
            let stalled = self.stalled.iter();
            stalled
                .filter_map(|id| due().find(|entry| entry.id == *id))
                .next()
        });
        if let Some(entry) = due {
            return Some(self.start(entry, matches, today));
        }
        let mut counts: Vec<(MediaType, usize)> = Vec::new();
        for entry in covered().filter(|entry| !music::is_song(entry)) {
            match counts.iter_mut().find(|(media, _)| *media == entry.media) {
                Some((_, count)) => *count += 1,
                None => counts.push((entry.media, 1)),
            }
        }
        // A pass over nothing (no title yet) is no pass.
        if !counts.is_empty() {
            self.full = Full {
                day: Some(today),
                counts,
            };
            let known = |id: &String| library.entry(id).is_some();
            self.checked.retain(|id, _| known(id));
            self.save();
        }
        None
    }

    /// Whether the entry was checked, by the link it has, since the pass
    /// began.
    fn is_done(&self, entry: &Entry, pass: Date) -> bool {
        let source = entry.source.as_deref().unwrap_or_default();
        self.checked
            .get(&entry.id)
            .is_some_and(|row| row.source == source && row.day.is_some_and(|day| day >= pass))
    }

    /// A title whose link was not found lately, once it may count again.
    fn again<'a>(&self, library: &'a Library, today: Date) -> Option<&'a Entry> {
        let missed = self.checked.iter().filter(|(_, row)| {
            let last = row.misses.last();
            last.is_some_and(|last| last.days_until(today) >= APART)
                && row.day.is_none_or(|day| day < today)
        });
        missed
            .filter_map(|(id, row)| {
                let entry = library.entry(id)?;
                (entry.source.as_ref() == Some(&row.source)).then_some(entry)
            })
            .next()
    }

    fn start(&mut self, entry: &Entry, matches: &Matches, today: Date) -> Work {
        self.looking = Some(entry.id.clone());
        let Some(source) = &entry.source else {
            return Work::Album(Box::new(entry.clone()));
        };
        let row = self.checked.get(&entry.id);
        let misses = row.filter(|row| row.source == *source);
        let standing = if matches.is_kept(entry) {
            Standing::Kept
        } else if let Some(row) = matches.broken_link(entry) {
            Standing::Broken {
                replacement: row.replacement.is_some(),
            }
        } else if matches.relinked_link(entry).is_some_and(|row| !row.seen) {
            Standing::Unseen
        } else {
            Standing::Confirmed
        };
        Work::Link(Box::new(Ask {
            last: self.snapshot(&entry.id, source),
            tracks: Vec::new(),
            misses: misses.map(|row| row.misses.clone()).unwrap_or_default(),
            standing,
            today,
            entry: entry.clone(),
        }))
    }

    /// A check came back: the title is done for this pass, with the days
    /// its link was not found on.
    pub fn finish(&mut self, id: &str, source: &str, misses: Vec<Date>, today: Date) {
        self.looking = None;
        self.paused = None;
        self.stalled.retain(|stalled| stalled != id);
        let row = Checked {
            source: source.to_owned(),
            day: Some(today),
            misses,
        };
        self.checked.insert(id.to_owned(), row);
        self.spent = match self.spent {
            (Some(day), count) if day == today => (Some(day), count + 1),
            _ => (Some(today), 1),
        };
        self.save();
    }

    /// A check got no answer: the title stays due, and the next check
    /// waits a while.
    pub fn failed(&mut self) {
        if let Some(id) = self.looking.take() {
            // The one that failed last goes last.
            self.stalled.retain(|stalled| *stalled != id);
            self.stalled.push(id);
        }
        self.paused = Some(Instant::now() + PAUSE);
    }

    /// Whether the check on its way is of the entry.
    pub fn is_looking_at(&self, id: &str) -> bool {
        self.looking.as_deref() == Some(id)
    }

    /// Home mentioned what is new.
    pub fn mentioned(&mut self, today: Date) {
        self.nudged = Some(today);
        self.save();
    }

    /// The days the entry's link was not found on so far.
    pub fn misses(&self, id: &str) -> &[Date] {
        self.checked.get(id).map_or(&[], |row| &row.misses)
    }

    /// "Last full check Dec 21 · 577 albums, 268 movies, …"; while the
    /// first pass runs how far it is; none before it begins.
    pub fn line(
        &self,
        library: &Library,
        matches: &Matches,
        service: &Service,
        today: Date,
    ) -> String {
        if let Some(day) = self.full.day {
            let order = [
                (MediaType::Music, "album"),
                (MediaType::Movies, "movie"),
                (MediaType::Shows, "show"),
                (MediaType::Books, "book"),
                (MediaType::Games, "game"),
                (MediaType::Anime, "anime"),
            ];
            let counts = order.into_iter().filter_map(|(media, what)| {
                let (_, count) = self.full.counts.iter().find(|(m, _)| *m == media)?;
                Some(if media == MediaType::Anime {
                    format!("{count} anime")
                } else {
                    album_match::count_of(*count, what)
                })
            });
            let counts: Vec<String> = counts.collect();
            let day = snapshot::day(day, today);
            return format!("Last full check {day} · {}", counts.join(", "));
        }
        let Some(pass) = self.pass else {
            return "No check yet. The first one starts a few minutes after Libri opens."
                .to_owned();
        };
        let covered = library.entries.iter();
        let covered = covered.filter(|entry| Store::covers(entry, matches, service));
        let (done, all) = covered.fold((0, 0), |(done, all), entry| {
            (done + usize::from(self.is_done(entry, pass)), all + 1)
        });
        format!("First full check under way · {done} of {all} titles so far")
    }
}

#[cfg(test)]
mod tests;
