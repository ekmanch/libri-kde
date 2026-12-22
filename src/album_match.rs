//! An album's possible online match: Libri suggests one and the owner
//! decides (2026-12-22). Nothing here links an album; a link the owner
//! confirmed that died later is `link_check`'s business. An album without a
//! `source` (and not on the `no_suggestions` list of `matches.json`) is
//! looked up quietly in the standard music catalog, the answer is kept on
//! this computer (`album_matches.json` in the cache), and the details show
//! it as a question (`screens::entry::review` is the dialog behind it).
//!
//! The rule is [`suggest`], a pure function. A candidate has the album's
//! title (case, punctuation, accents and edition notes aside), its artist
//! (Various Artists being any compilation's), a year at most one off when
//! both are known, and was not declined before. Those are scored on the
//! track list: a track counts when its title is similar enough ([`pair`]),
//! so a typo still counts, and the score is the matched tracks' share of
//! the longer of the two lists, so another edition scores lower. One is
//! suggested when at least 70 % of the album's tracks match and it is 15
//! points clear of the next. An album without tracks has nothing to
//! compare: it gets a suggestion only when exactly one candidate passes.
//!
//! [`look`] asks the catalog, [`Store`] keeps the answers and says which
//! album is next. The rest is what the dialog shows: which of the match's
//! tracks differ ([`compare`]) and where the ratings go when the match's
//! list takes the place of the album's own ([`move_ratings`]).

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::clock::Timestamp;
use crate::lookup::http::{objects_at, str_at};
use crate::lookup::store::{self, JsonFile};
use crate::lookup::text::{loose_title, title_words};
use crate::lookup::{Failure, FailureKind, Match, Reply, Service, TrackInfo};
use crate::matches::Matches;
use crate::model::text::fold_to_ascii;
use crate::model::{Entry, Library, Released, Track};
use crate::music;

/// The share of the album's tracks a candidate must have, in percent.
const SHARE: f32 = 70.0;
/// How far ahead of the next candidate the best must be, in points.
const LEAD: f32 = 15.0;
/// How similar two titles are when they count as one track's
/// (Jaro-Winkler), how much less will do when the artists agree, and how
/// much of the letters must be the same: Jaro-Winkler alone is generous to
/// titles that start alike ("Black Velvet Band", "Black Velvet Boots").
const SIMILAR: f32 = 0.9;
const SAME_ARTIST_BONUS: f32 = 0.03;
const SAME_LETTERS: f32 = 0.8;
/// The most candidates whose track lists one look asks for, those with the
/// nearest number of tracks first: hundreds of compilations share a title.
const MOST_ASKED: usize = 40;
/// Two lengths this many seconds apart are the same: catalogs round.
const SAME_LENGTH: u32 = 2;
/// How long an answer stands before the album is looked up again, and how
/// long a look that failed waits.
const LOOK_AGAIN: i64 = 14 * 86_400;
const RETRY: Duration = Duration::from_secs(10 * 60);

/// An album of the online catalog, as far as it is known.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Candidate {
    /// Its lookup id, which Connect stores as the album's `source`.
    pub source: String,
    pub title: String,
    pub artist: String,
    pub released: Option<Released>,
    /// How many tracks the catalog says it has.
    pub count: Option<u32>,
    /// Its cover as the cache keeps it.
    pub cover_url: Option<String>,
    pub tracks: Vec<TrackInfo>,
}

impl Candidate {
    /// A search's hit, before its date and its tracks are known.
    pub fn of(found: &Match, count: Option<u32>) -> Candidate {
        Candidate {
            source: found.source.clone(),
            title: found.title.clone(),
            artist: found.creator.clone().unwrap_or_default(),
            released: found.released,
            count,
            cover_url: found.cache_cover_url().map(str::to_owned),
            tracks: Vec::new(),
        }
    }

    pub fn year(&self) -> Option<u16> {
        self.released.map(|released| released.year)
    }

    /// How many tracks it has, when known.
    pub fn track_count(&self) -> Option<usize> {
        match self.tracks.len() {
            0 => self.count.map(|count| count as usize),
            listed => Some(listed),
        }
    }

    /// "Various Artists · 1999 · 16 tracks".
    pub fn summary(&self) -> String {
        let artist = Some(self.artist.clone()).filter(|artist| !artist.is_empty());
        let parts: Vec<String> = artist
            .into_iter()
            .chain(year_and_tracks(self.year(), self.track_count()))
            .collect();
        parts.join(" · ")
    }

    fn to_json(&self) -> Value {
        let mut json = json!({
            "source": self.source,
            "title": self.title,
            "artist": self.artist,
            "tracks": self.tracks.iter().map(store::track_to_json).collect::<Vec<_>>(),
        });
        if let Some(released) = self.released {
            json["released"] = json!(released.to_string());
        }
        if let Some(count) = self.count {
            json["count"] = json!(count);
        }
        if let Some(url) = &self.cover_url {
            json["cover"] = json!(url);
        }
        json
    }

    fn from_json(json: &Value) -> Option<Candidate> {
        Some(Candidate {
            source: str_at(json, "source")?.to_owned(),
            title: str_at(json, "title")?.to_owned(),
            artist: str_at(json, "artist").unwrap_or_default().to_owned(),
            released: str_at(json, "released").and_then(Released::parse),
            count: json["count"].as_u64().and_then(|n| u32::try_from(n).ok()),
            cover_url: str_at(json, "cover").map(str::to_owned),
            tracks: objects_at(json, "tracks")
                .filter_map(store::track_from_json)
                .collect(),
        })
    }
}

/// "1999", "16 tracks": what is known of the two.
pub fn year_and_tracks(year: Option<u16>, tracks: Option<usize>) -> Vec<String> {
    let tracks = tracks.filter(|count| *count > 0);
    let year = year.map(|year| year.to_string());
    let tracks = tracks.map(|count| count_of(count, "track"));
    year.into_iter().chain(tracks).collect()
}

/// "1 track", "16 tracks".
pub fn count_of(count: usize, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

// The rule.

/// A title's words as they are compared: lowercase without accents,
/// apostrophes and punctuation, edition notes left out.
fn words(title: &str) -> Vec<String> {
    let words_of = |title: &str| title_words(&fold_to_ascii(&title.replace('&', " and ")));
    let words = words_of(&loose_title(title));
    // A title that is nothing but a note ("(Live)") keeps it.
    if words.is_empty() {
        words_of(title)
    } else {
        words
    }
}

pub(crate) fn same(a: &str, b: &str) -> bool {
    let (a, b) = (words(a).concat(), words(b).concat());
    !a.is_empty() && a == b
}

/// Whether the name stands for a compilation's many artists.
pub fn is_various(artist: &str) -> bool {
    let name = words(artist).join(" ");
    matches!(name.as_str(), "various artists" | "various" | "va")
}

pub(crate) fn same_artist(a: &str, b: &str) -> bool {
    (is_various(a) && is_various(b)) || same(a, b)
}

/// Whether the candidate may be the album at all, its tracks aside: title,
/// artist, year and not declined.
pub fn passes(album: &Entry, candidate: &Candidate, declined: &[String]) -> bool {
    let artist = album.creator.as_deref().unwrap_or_default();
    !declined.contains(&candidate.source)
        && same(&album.title, &candidate.title)
        && (artist.trim().is_empty() || same_artist(artist, &candidate.artist))
        && match (album.year(), candidate.year()) {
            (Some(own), Some(theirs)) => own.abs_diff(theirs) <= 1,
            _ => true,
        }
}

/// The candidate to suggest for the album, by its place in `candidates`:
/// the clear winner of those that pass, or none.
pub fn suggest(album: &Entry, candidates: &[Candidate], declined: &[String]) -> Option<usize> {
    let passing: Vec<usize> = (0..candidates.len())
        .filter(|at| passes(album, &candidates[*at], declined))
        .collect();
    let tracks = album.tracks.as_deref().unwrap_or_default();
    if tracks.is_empty() {
        // Nothing to compare: a title alone, without an artist, is no
        // reason to ask.
        let named = album
            .creator
            .as_deref()
            .is_some_and(|c| !c.trim().is_empty());
        return match passing.as_slice() {
            [only] if named => Some(*only),
            _ => None,
        };
    }
    let mut scored: Vec<(f32, f32, usize)> = passing
        .into_iter()
        .map(|at| {
            let (share, score) = score(album, &candidates[at]);
            (score, share, at)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (best, share, at) = *scored.first()?;
    let next = scored.get(1).map_or(0.0, |(score, ..)| *score);
    // One candidate is as clear as it gets.
    let clear = scored.len() == 1 || best - next >= LEAD;
    (share >= SHARE && clear).then_some(at)
}

/// How much of the album's list the candidate has, and its score, both in
/// percent: the share counts the album's own tracks, the score the longer
/// of the two lists. A list of rated tracks alone says nothing of the
/// album's length, so there the two are the same.
fn score(album: &Entry, candidate: &Candidate) -> (f32, f32) {
    let own = album.tracks.as_deref().unwrap_or_default();
    let matched = matched(album, candidate) as f32;
    let of = |count: usize| 100.0 * matched / count.max(1) as f32;
    let longer = if music::has_own_list(album) {
        own.len().max(candidate.track_count().unwrap_or_default())
    } else {
        own.len()
    };
    (of(own.len()), of(longer))
}

/// How many of the album's tracks the candidate has.
pub fn matched(album: &Entry, candidate: &Candidate) -> usize {
    pair_with(album, candidate).iter().flatten().count()
}

/// For each of the album's tracks, its place in the candidate's list.
pub fn pair_with(album: &Entry, candidate: &Candidate) -> Vec<Option<usize>> {
    // The album's tracks carry no artist of their own: they are the
    // album's, except on a compilation.
    let artist = album
        .creator
        .as_deref()
        .filter(|artist| !artist.trim().is_empty() && !is_various(artist));
    let own: Vec<Listed<'_>> = album
        .tracks
        .iter()
        .flatten()
        .map(|track| Listed {
            title: &track.title,
            artist,
        })
        .collect();
    let theirs: Vec<Listed<'_>> = candidate
        .tracks
        .iter()
        .map(|track| Listed {
            title: &track.title,
            artist: track.artist.as_deref(),
        })
        .collect();
    pair(&own, &theirs)
}

/// A track as it is compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listed<'a> {
    pub title: &'a str,
    pub artist: Option<&'a str>,
}

/// For each track of `own` the place of the same track in `theirs`, each
/// used once: the most similar titles first, and of equals the nearest
/// place in the list.
pub fn pair(own: &[Listed<'_>], theirs: &[Listed<'_>]) -> Vec<Option<usize>> {
    let read = |tracks: &[Listed<'_>]| -> Vec<(Vec<String>, String, Option<String>)> {
        let mut read = Vec::with_capacity(tracks.len());
        for track in tracks {
            let words = words(track.title);
            let joined = words.join(" ");
            read.push((words, joined, track.artist.map(|a| self::words(a).concat())));
        }
        read
    };
    let (left, right) = (read(own), read(theirs));
    let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
    for (i, (own_words, own, own_artist)) in left.iter().enumerate() {
        for (j, (their_words, their, their_artist)) in right.iter().enumerate() {
            let agree = matches!((own_artist, their_artist), (Some(a), Some(b)) if a == b);
            let bonus = if agree { SAME_ARTIST_BONUS } else { 0.0 };
            let similar = similarity(own_words, own, their_words, their) + bonus;
            if similar >= SIMILAR {
                pairs.push((similar, i, j));
            }
        }
    }
    pairs.sort_by(|a, b| {
        let place = |(_, i, j): &(f32, usize, usize)| i.abs_diff(*j);
        b.0.total_cmp(&a.0).then(place(a).cmp(&place(b)))
    });
    let mut found = vec![None; own.len()];
    let mut used = vec![false; theirs.len()];
    for (_, i, j) in pairs {
        if found[i].is_none() && !used[j] {
            found[i] = Some(j);
            used[j] = true;
        }
    }
    found
}

/// How similar two titles are, 0 to 1. Different numbers make different
/// tracks however alike the rest is ("Part 1", "Part 2").
fn similarity(a_words: &[String], a: &str, b_words: &[String], b: &str) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b || a_words.concat() == b_words.concat() {
        return 1.0;
    }
    let numbers = |words: &[String]| -> Vec<String> {
        let digits = |word: &&String| word.bytes().any(|b| b.is_ascii_digit());
        words.iter().filter(digits).cloned().collect()
    };
    if numbers(a_words) != numbers(b_words) {
        return 0.0;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = a.len().max(b.len()) as f32;
    // The lengths alone rule most pairs out.
    if (a.len().min(b.len()) as f32) < SAME_LETTERS * longest {
        return 0.0;
    }
    let similar = jaro_winkler(&a, &b);
    if similar < SIMILAR - SAME_ARTIST_BONUS || 1.0 - edits(&a, &b) as f32 / longest < SAME_LETTERS
    {
        return 0.0;
    }
    similar
}

/// The Jaro-Winkler similarity: letters in common near their place, those
/// out of order counting half, and a lead for up to four equal letters at
/// the start.
fn jaro_winkler(a: &[char], b: &[char]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let reach = (a.len().max(b.len()) / 2).saturating_sub(1);
    let mut used = vec![false; b.len()];
    let mut common = Vec::new();
    for (i, letter) in a.iter().enumerate() {
        let end = (i + reach + 1).min(b.len());
        let start = i.saturating_sub(reach).min(end);
        if let Some(j) = (start..end).find(|j| !used[*j] && b[*j] == *letter) {
            used[j] = true;
            common.push(*letter);
        }
    }
    if common.is_empty() {
        return 0.0;
    }
    let theirs = b.iter().zip(&used).filter(|(_, used)| **used);
    let moved = theirs.zip(&common).filter(|((b, _), a)| b != a).count();
    let m = common.len() as f32;
    let jaro = (m / a.len() as f32 + m / b.len() as f32 + (m - moved as f32 / 2.0) / m) / 3.0;
    let lead = a.iter().zip(b).take(4).take_while(|(a, b)| a == b).count() as f32;
    jaro + lead * 0.1 * (1.0 - jaro)
}

/// The edit distance: letters added, left out or changed.
fn edits(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let change = corner + usize::from(x != y);
            corner = row[j + 1];
            row[j + 1] = change.min(row[j] + 1).min(corner + 1);
        }
    }
    row[b.len()]
}

// What the dialog shows.

/// What differs on one of the match's tracks from the album's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Differs {
    pub title: bool,
    pub length: bool,
}

/// For each of the match's tracks, what differs from the album's. A track
/// the album does not have differs in both; an album without tracks has
/// nothing to differ from. `pairs` is [`pair_with`]'s answer.
pub fn compare(own: &[Track], theirs: &[TrackInfo], pairs: &[Option<usize>]) -> Vec<Differs> {
    if own.is_empty() {
        return vec![Differs::default(); theirs.len()];
    }
    let mut differs = vec![
        Differs {
            title: true,
            length: true,
        };
        theirs.len()
    ];
    for (track, place) in own.iter().zip(pairs) {
        let Some(their) = place.and_then(|place| theirs.get(place)) else {
            continue;
        };
        let seconds = |length: &Option<String>| length.as_deref().and_then(seconds_of);
        differs[place.unwrap_or_default()] = Differs {
            title: !same_text(&track.title, &their.title),
            length: match (seconds(&track.length), seconds(&their.length)) {
                (Some(own), Some(theirs)) => own.abs_diff(theirs) > SAME_LENGTH,
                _ => false,
            },
        };
    }
    differs
}

/// Whether two texts read the same: case and the kind of apostrophe or
/// dash aside.
pub fn same_text(a: &str, b: &str) -> bool {
    let plain = |text: &str| -> String {
        let plain = |c: char| match c {
            '’' | '‘' | '`' => '\'',
            '–' | '—' => '-',
            _ => c,
        };
        let text: String = text.trim().chars().map(plain).collect();
        text.to_lowercase()
    };
    plain(a) == plain(b)
}

/// 251 for "4:11", 3671 for "1:01:11".
pub fn seconds_of(length: &str) -> Option<u32> {
    let mut seconds = 0u32;
    for part in length.trim().split(':') {
        seconds = seconds.checked_mul(60)?;
        seconds = seconds.checked_add(part.parse().ok()?)?;
    }
    Some(seconds)
}

/// The album's tracks once the match's list takes the place of its own.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Moved {
    /// The rated tracks as a linked album stores them, each under the
    /// match's title and id.
    pub tracks: Vec<Track>,
    /// The rated tracks the match does not have, by title: their ratings
    /// would be lost.
    pub lost: Vec<String>,
}

/// Moves the album's ratings to the match's tracks. A rating without a
/// counterpart is lost with a list made by hand; on an album that stores
/// rated tracks alone it stays where it is, since nothing replaces it.
pub fn move_ratings(album: &Entry, candidate: &Candidate) -> Moved {
    let own_list = music::has_own_list(album);
    let mut moved = Moved::default();
    let pairs = pair_with(album, candidate);
    for (track, place) in album.tracks.iter().flatten().zip(pairs) {
        let Some(rating) = track.rating else {
            continue;
        };
        match place.map(|place| &candidate.tracks[place]) {
            Some(their) => moved.tracks.push(Track::rated(
                their.title.clone(),
                Some(their.id.clone()),
                rating,
            )),
            None if own_list => moved.lost.push(track.title.clone()),
            None => moved.tracks.push(track.clone()),
        }
    }
    moved
}

/// "1 rating can't be moved: Molly Malone"; none when every rating moves.
pub fn lost_ratings(lost: &[String]) -> Option<String> {
    let count = (!lost.is_empty()).then(|| count_of(lost.len(), "rating"))?;
    Some(format!("{count} can't be moved: {}", lost.join(", ")))
}

// The look.

/// Looks for the album in the standard catalog and gives the one to
/// suggest, with its date and tracks, or none. Runs on the blocking pool,
/// one request after the other. A request that fails ends the look: with a
/// candidate unread there is no telling whether the best is clear.
pub fn look(service: &Service, album: &Entry, declined: &[String]) -> Reply<Option<Candidate>> {
    let Some(catalog) = service.music() else {
        return Err(Failure::new(
            FailureKind::NotConfigured,
            "no music source is set up",
        ));
    };
    let artist = album.creator.as_deref().map(str::trim);
    let artist = artist.filter(|artist| !artist.is_empty() && !is_various(artist));
    let mut candidates: Vec<Candidate> = Vec::new();
    for (found, count) in catalog.albums_titled(&loose_title(&album.title), artist)? {
        let candidate = Candidate::of(&found, count);
        let known = candidates.iter().any(|c| c.source == candidate.source);
        if !known && passes(album, &candidate, declined) {
            candidates.push(candidate);
        }
    }
    let own = album.tracks.as_ref().map_or(0, Vec::len);
    if own > 0 {
        // Too few tracks to have enough of the album's: not worth asking.
        candidates.retain(|c| {
            c.count
                .is_none_or(|count| 100.0 * count as f32 >= SHARE * own as f32)
        });
        if music::has_own_list(album) {
            candidates.sort_by_key(|c| c.count.map(|count| own.abs_diff(count as usize)));
        }
        candidates.truncate(MOST_ASKED);
    }
    let mut asked: Vec<Candidate> = Vec::new();
    for mut candidate in candidates {
        if album.year().is_some() && candidate.released.is_none() {
            candidate.released = catalog.album_released(&candidate.source)?;
            if !passes(album, &candidate, declined) {
                continue;
            }
        }
        if own > 0 {
            candidate.tracks = catalog.album_tracks(&candidate.source)?;
        }
        asked.push(candidate);
        // Without tracks a second candidate already settles it.
        if own == 0 && asked.len() > 1 {
            return Ok(None);
        }
    }
    let Some(at) = suggest(album, &asked, declined) else {
        return Ok(None);
    };
    fill(service, asked.swap_remove(at)).map(Some)
}

/// The candidate with what is not known of it yet: its date and tracks,
/// from the catalog that lists it.
pub fn fill(service: &Service, mut candidate: Candidate) -> Reply<Candidate> {
    let Some(catalog) = service.source_of(&candidate.source) else {
        return Ok(candidate);
    };
    if candidate.released.is_none() {
        candidate.released = catalog.album_released(&candidate.source)?;
    }
    if candidate.tracks.is_empty() {
        candidate.tracks = catalog.album_tracks(&candidate.source)?;
    }
    Ok(candidate)
}

// What this computer remembers.

/// A match found for an album, with how many of the album's tracks it has.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub candidate: Candidate,
    pub matched: usize,
}

impl Found {
    pub fn new(album: &Entry, candidate: Candidate) -> Found {
        Found {
            matched: matched(album, &candidate),
            candidate,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Record {
    /// What was asked ([`Store::key`]): another title or track list, or
    /// another match declined, asks again.
    key: String,
    looked: Timestamp,
    found: Option<Found>,
}

/// What a look comes back with: the album, the key it was asked under and
/// the match to suggest, if any.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub id: String,
    pub key: String,
    pub outcome: Result<Option<Candidate>, FailureKind>,
}

/// The answers of the looks, on this computer alone: looking writes
/// nothing to the library or to `matches.json`.
#[derive(Debug, Default)]
pub struct Store {
    file: Option<JsonFile>,
    records: HashMap<String, Record>,
    failed: HashMap<String, (String, Instant)>,
    looking: Option<String>,
    /// The album whose suggestion was just declined: the next look for it
    /// waits until its details are opened again, so the card that went
    /// away is not replaced under the pointer.
    held: Option<String>,
}

impl Store {
    /// `album_matches.json` in the cache folder; in memory only without
    /// one.
    pub fn at(cache: Option<&Path>) -> Store {
        let file = cache.map(|dir| JsonFile(dir.join("album_matches.json")));
        let json = file.as_ref().and_then(JsonFile::read);
        let rows = json.as_ref().and_then(|json| json["albums"].as_object());
        let records = rows.into_iter().flatten().filter_map(|(id, row)| {
            let found = match Candidate::from_json(&row["found"]) {
                Some(candidate) => Some(Found {
                    candidate,
                    matched: usize::try_from(row["matched"].as_u64()?).ok()?,
                }),
                None => None,
            };
            let record = Record {
                key: str_at(row, "key")?.to_owned(),
                looked: Timestamp::parse(str_at(row, "looked")?)?,
                found,
            };
            Some((id.clone(), record))
        });
        Store {
            records: records.collect(),
            file,
            ..Store::default()
        }
    }

    /// What an answer was found for: the fields the rule goes by.
    fn key(album: &Entry, declined: &[String]) -> String {
        let mut parts = vec![
            album.title.clone(),
            album.creator.clone().unwrap_or_default(),
            album.year().map(|y| y.to_string()).unwrap_or_default(),
            declined.join(" "),
        ];
        let numbered = |track: &Track| track.n.map(|n| n.to_string()).unwrap_or_default();
        let tracks = album.tracks.iter().flatten();
        parts.extend(tracks.map(|track| format!("{} {}", numbered(track), track.title)));
        store::key_for(&parts.join("\n"))
    }

    /// The key a look for the album asks under now.
    pub fn key_of(&self, album: &Entry, matches: &Matches) -> String {
        Store::key(album, matches.declined(&album.id))
    }

    /// The match to suggest for the album in its details, when one was
    /// found and the owner has not answered it.
    pub fn suggestion(&self, album: &Entry, matches: &Matches) -> Option<&Found> {
        if !music::is_unlinked_album(album)
            || matches.is_stopped(&album.id)
            || self.held.as_deref() == Some(album.id.as_str())
        {
            return None;
        }
        self.found(album, matches)
    }

    /// The match found for the album as it is, suggested or not.
    pub fn found(&self, album: &Entry, matches: &Matches) -> Option<&Found> {
        let key = Store::key(album, matches.declined(&album.id));
        let record = self.records.get(&album.id).filter(|r| r.key == key)?;
        record.found.as_ref()
    }

    /// The first of `albums` to look for now, with the key its answer
    /// comes back under; none while a look is on its way. `open` is the
    /// entry whose details show.
    pub fn next<'a>(
        &mut self,
        albums: impl Iterator<Item = &'a Entry>,
        open: Option<&str>,
        matches: &Matches,
        now: Timestamp,
    ) -> Option<(&'a Entry, String)> {
        if self.held.is_some() && self.held.as_deref() != open {
            self.held = None;
        }
        if self.looking.is_some() {
            return None;
        }
        for album in albums {
            if !music::is_unlinked_album(album)
                || matches.is_stopped(&album.id)
                || self.held.as_deref() == Some(album.id.as_str())
            {
                continue;
            }
            let key = Store::key(album, matches.declined(&album.id));
            let known = self
                .records
                .get(&album.id)
                .is_some_and(|r| r.key == key && now.0 - r.looked.0 < LOOK_AGAIN);
            let failed = self
                .failed
                .get(&album.id)
                .is_some_and(|(asked, at)| *asked == key && at.elapsed() < RETRY);
            if !known && !failed {
                self.looking = Some(album.id.clone());
                return Some((album, key));
            }
        }
        None
    }

    /// Whether the album was looked for as it is lately enough.
    pub fn is_fresh(&self, album: &Entry, matches: &Matches, now: Timestamp) -> bool {
        let key = self.key_of(album, matches);
        self.records
            .get(&album.id)
            .is_some_and(|r| r.key == key && now.0 - r.looked.0 < LOOK_AGAIN)
    }

    /// Whether a look is on its way.
    pub fn is_looking(&self) -> bool {
        self.looking.is_some()
    }

    /// A look's answer.
    pub fn finish(&mut self, answer: Answer, library: &Library, now: Timestamp) {
        let Answer { id, key, outcome } = answer;
        let id = id.as_str();
        if self.looking.as_deref() == Some(id) {
            self.looking = None;
        }
        let Some(album) = library.entry(id) else {
            return;
        };
        match outcome {
            Ok(found) => {
                self.failed.remove(id);
                let found = found.map(|candidate| Found::new(album, candidate));
                let looked = now;
                self.records
                    .insert(id.to_owned(), Record { key, looked, found });
                self.records.retain(|id, _| library.entry(id).is_some());
                self.save();
            }
            Err(_) => {
                self.failed.insert(id.to_owned(), (key, Instant::now()));
            }
        }
    }

    /// The suggestion of the album was declined: no other takes its place
    /// until the details are opened again.
    pub fn hold(&mut self, id: &str) {
        self.held = Some(id.to_owned());
    }

    /// Remembers an answer as if a look had just given it.
    pub fn remember(&mut self, album: &Entry, matches: &Matches, candidate: Candidate) {
        let record = Record {
            key: Store::key(album, matches.declined(&album.id)),
            looked: Timestamp::now(),
            found: Some(Found::new(album, candidate)),
        };
        self.records.insert(album.id.clone(), record);
    }

    /// The covers of the matches found, which the image cache keeps.
    pub fn covers(&self) -> impl Iterator<Item = &str> {
        let found = self.records.values().filter_map(|r| r.found.as_ref());
        found.filter_map(|found| found.candidate.cover_url.as_deref())
    }

    fn save(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let mut albums = serde_json::Map::new();
        for (id, record) in &self.records {
            let mut row = json!({
                "key": record.key,
                "looked": record.looked.to_rfc3339(),
            });
            if let Some(found) = &record.found {
                row["found"] = found.candidate.to_json();
                row["matched"] = json!(found.matched);
            }
            albums.insert(id.clone(), row);
        }
        let _ = file.write(&json!({"albums": albums}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::LIBRARY_JSON;
    use crate::model::codec;

    const IRISH: [&str; 16] = [
        "The Irish Rover",
        "Whiskey in the Jar",
        "The Wild Rover",
        "Dirty Old Town",
        "Molly Malone",
        "The Fields of Athenry",
        "Black Velvet Band",
        "Danny Boy",
        "The Leaving of Liverpool",
        "Finnegan's Wake",
        "Seven Drunken Nights",
        "The Rocky Road to Dublin",
        "Galway Bay",
        "I'll Tell Me Ma",
        "The Holy Ground",
        "The Parting Glass",
    ];

    fn album(tracks: &[&str]) -> Entry {
        let library = codec::decode(LIBRARY_JSON).unwrap();
        let mut album = library
            .entry("music/kind-of-blue-miles-davis")
            .unwrap()
            .clone();
        album.id = "music/irish-pub-songs-various-artists".into();
        album.title = "Irish Pub Songs".into();
        album.creator = Some("Various Artists".into());
        album.released = Released::parse("1999");
        album.tracks = (!tracks.is_empty()).then(|| {
            let numbered = tracks.iter().zip(1..).map(|(title, n)| Track {
                n: Some(n),
                title: (*title).to_owned(),
                ..Track::default()
            });
            numbered.collect()
        });
        album
    }

    fn track(n: usize, title: &str) -> TrackInfo {
        TrackInfo {
            id: format!("deezer:track:{n}"),
            title: title.to_owned(),
            ..TrackInfo::default()
        }
    }

    fn candidate(source: &str, tracks: &[&str]) -> Candidate {
        Candidate {
            source: source.into(),
            title: "Irish Pub Songs".into(),
            artist: "Various Artists".into(),
            released: Released::parse("1999"),
            count: Some(tracks.len() as u32),
            cover_url: None,
            tracks: tracks.iter().zip(1..).map(|(t, n)| track(n, t)).collect(),
        }
    }

    /// Whether two titles count as the same track.
    fn alike(a: &str, b: &str) -> bool {
        let listed = |title| {
            [Listed {
                title,
                artist: None,
            }]
        };
        pair(&listed(a), &listed(b)) == [Some(0)]
    }

    #[test]
    fn a_typo_or_another_spelling_is_still_the_same_track() {
        for (a, b) in [
            ("Dirty Old Town", "Dirty Ol' Town"),
            ("Whiskey in the Jar", "Whisky in the Jar"),
            ("Finnegan's Wake", "Finnegan’s Wake"),
            ("The Fields of Athenry", "Fields of Athenry (Live)"),
            ("Molly Malone", "Moly Malone"),
            ("Rock & Roll", "Rock and Roll"),
            ("Skeletá", "Skeleta"),
            ("Dirty Old Town", "Dirty Old Town - Remastered"),
        ] {
            assert!(alike(a, b), "{a} / {b}");
        }
        for (a, b) in [
            ("The Wild Rover", "The Irish Rover"),
            ("Black Velvet Band", "Black Velvet Boots"),
            ("Symphony No. 1", "Symphony No. 2"),
            ("Part One", "The Parting Glass"),
            ("", "Molly Malone"),
        ] {
            assert!(!alike(a, b), "{a} / {b}");
        }
    }

    #[test]
    fn the_same_artist_helps_a_title_over_the_line() {
        // Just under the line on the title alone.
        let (a, b) = ("Finnegan's Wake", "Vinnegan's Weke");
        let near = |artist: Option<&str>, other: Option<&str>| {
            pair(
                &[Listed { title: a, artist }],
                &[Listed {
                    title: b,
                    artist: other,
                }],
            ) == [Some(0)]
        };
        assert!(!near(None, None));
        assert!(!near(Some("The Dubliners"), Some("The Pogues")));
        assert!(near(Some("The Dubliners"), Some("Dubliners")));
    }

    #[test]
    fn a_track_is_paired_once_with_its_nearest_copy() {
        let list = |titles: &[&'static str]| -> Vec<Listed<'static>> {
            let listed = titles.iter().map(|title| Listed {
                title,
                artist: None,
            });
            listed.collect()
        };
        let own = list(&["Intro", "Danny Boy", "Intro"]);
        let theirs = list(&["Intro", "Intro", "Danny Boy"]);
        assert_eq!(pair(&own, &theirs), [Some(0), Some(2), Some(1)]);
        assert_eq!(pair(&own, &list(&["Danny Boy"])), [None, Some(0), None]);
    }

    #[test]
    fn a_clear_winner_is_suggested_typos_and_all() {
        let own = album(&IRISH);
        let mut theirs = IRISH;
        theirs[3] = "Dirty Ol' Town";
        theirs[6] = "Whisky You're the Devil";
        theirs[12] = "Star of the County Down";
        let right = candidate("deezer:album:1", &theirs);
        assert_eq!(matched(&own, &right), 14);
        assert_eq!(suggest(&own, std::slice::from_ref(&right), &[]), Some(0));
        // Same title, other songs: never.
        let other = candidate("deezer:album:2", &["The Foggy Dew", "Carrickfergus"]);
        assert_eq!(suggest(&own, std::slice::from_ref(&other), &[]), None);
        assert_eq!(suggest(&own, &[other, right], &[]), Some(1));
    }

    #[test]
    fn a_different_edition_with_the_same_title_loses() {
        let own = album(&IRISH);
        // The deluxe edition has every track of the album, and more.
        let more: Vec<String> = (1..=8).map(|n| format!("Bonus Reel Number {n}")).collect();
        let mut long: Vec<&str> = IRISH.to_vec();
        long.extend(more.iter().map(String::as_str));
        let mut deluxe = candidate("deezer:album:9", &long);
        deluxe.title = "Irish Pub Songs (Deluxe Edition)".into();
        let right = candidate("deezer:album:1", &IRISH);
        assert_eq!(suggest(&own, &[deluxe.clone(), right], &[]), Some(1));
        // Alone it is still the album.
        assert_eq!(suggest(&own, &[deluxe], &[]), Some(0));
    }

    #[test]
    fn too_close_to_call_is_no_suggestion() {
        let own = album(&IRISH);
        let first = candidate("deezer:album:1", &IRISH);
        let mut nearly = IRISH;
        nearly[0] = "The Foggy Dew";
        let second = candidate("deezer:album:2", &nearly);
        assert_eq!(suggest(&own, &[first.clone(), second], &[]), None);
        // Under 70 % the best is not good enough either.
        let few = candidate("deezer:album:3", &IRISH[..11]);
        assert_eq!(suggest(&own, &[few], &[]), None, "11 of 16");
        let enough = candidate("deezer:album:4", &IRISH[..12]);
        assert_eq!(suggest(&own, &[enough], &[]), Some(0), "12 of 16");
        assert_eq!(suggest(&own, &[], &[]), None);
    }

    #[test]
    fn a_declined_candidate_is_skipped() {
        let own = album(&IRISH);
        let first = candidate("deezer:album:1", &IRISH);
        let second = candidate("deezer:album:2", &IRISH[..13]);
        let both = [first, second];
        assert_eq!(suggest(&own, &both, &[]), Some(0));
        let declined = ["deezer:album:1".to_owned()];
        assert_eq!(suggest(&own, &both, &declined), Some(1), "the next one");
        assert_eq!(suggest(&own, &both[..1], &declined), None);
    }

    #[test]
    fn the_year_may_be_one_off_and_no_more() {
        let own = album(&IRISH);
        let of = |year: Option<&str>| {
            let released = year.and_then(Released::parse);
            [Candidate {
                released,
                ..candidate("deezer:album:1", &IRISH)
            }]
        };
        for (year, found) in [
            (Some("1997"), None),
            (Some("1998"), Some(0)),
            (Some("1999-12-01"), Some(0)),
            (Some("2000"), Some(0)),
            (Some("2001"), None),
            (None, Some(0)),
        ] {
            assert_eq!(suggest(&own, &of(year), &[]), found, "{year:?}");
        }
        let undated = Entry {
            released: None,
            ..own
        };
        assert_eq!(suggest(&undated, &of(Some("2020")), &[]), Some(0));
    }

    #[test]
    fn the_title_and_the_artist_must_be_the_albums() {
        let own = album(&IRISH);
        let of = |title: &str, artist: &str| {
            let found = Candidate {
                title: title.into(),
                artist: artist.into(),
                ..candidate("deezer:album:1", &IRISH)
            };
            suggest(&own, &[found], &[]).is_some()
        };
        assert!(of("IRISH PUB SONGS [Remastered]", "various artists"));
        assert!(of("Irish Pub-Songs (Live)", "Various"));
        assert!(!of("Irish Pub Songs", "The Irish Travelers"));
        assert!(!of(
            "Irish Pub Songs: Drinking Songs from Ireland",
            "Various Artists"
        ));
        assert!(same_artist("Björk", "BJORK") && same_artist("The Pogues", "Pogues"));
    }

    #[test]
    fn without_tracks_only_the_one_candidate_is_suggested() {
        let own = album(&[]);
        let (a, b) = (
            candidate("deezer:album:1", &IRISH),
            candidate("deezer:album:2", &["Danny Boy"]),
        );
        assert_eq!(suggest(&own, std::slice::from_ref(&a), &[]), Some(0));
        assert_eq!(suggest(&own, &[a.clone(), b.clone()], &[]), None);
        let declined = ["deezer:album:1".to_owned()];
        assert_eq!(suggest(&own, &[a.clone(), b], &declined), Some(1));
        let nobodys = Entry {
            creator: None,
            ..own
        };
        assert_eq!(suggest(&nobodys, &[a], &[]), None, "a title alone");
    }

    #[test]
    fn the_differences_are_the_matchs_titles_lengths_and_extra_tracks() {
        let mut own = album(&["Dirty Old Town", "Danny Boy", "I'll Tell Me Ma"]);
        for (track, length) in own
            .tracks
            .iter_mut()
            .flatten()
            .zip(["4:10", "3:00", "2:20"])
        {
            track.length = Some(length.into());
        }
        let mut theirs = candidate(
            "deezer:album:1",
            &["Dirty Ol' Town", "Danny Boy", "I’ll tell me ma", "Encore"],
        );
        for (track, length) in theirs
            .tracks
            .iter_mut()
            .zip(["4:11", "3:09", "2:20", "9:00"])
        {
            track.length = Some(length.into());
        }
        let pairs = pair_with(&own, &theirs);
        let differs = compare(own.tracks.as_ref().unwrap(), &theirs.tracks, &pairs);
        let of = |title, length| Differs { title, length };
        assert_eq!(
            differs,
            [
                of(true, false),
                of(false, true),
                of(false, false),
                of(true, true)
            ]
        );
        // Without a list of the owner's there is nothing to differ from.
        assert_eq!(compare(&[], &theirs.tracks, &[]), [Differs::default(); 4]);
        assert_eq!(seconds_of("1:01:11"), Some(3671));
        assert_eq!(seconds_of("a"), None);
    }

    #[test]
    fn ratings_move_to_the_track_of_the_same_name() {
        let mut own = album(&["Dirty Old Town", "Danny Boy", "My Own Bonus Song"]);
        let tracks = own.tracks.as_mut().unwrap();
        tracks[0].rating = Some(9);
        tracks[2].rating = Some(7);
        let theirs = candidate("deezer:album:1", &["Danny Boy", "Dirty Ol' Town"]);
        let moved = move_ratings(&own, &theirs);
        assert_eq!(
            moved.tracks,
            [Track::rated(
                "Dirty Ol' Town",
                Some("deezer:track:2".into()),
                9
            )]
        );
        assert_eq!(moved.lost, ["My Own Bonus Song"]);
        assert_eq!(
            lost_ratings(&moved.lost).as_deref(),
            Some("1 rating can't be moved: My Own Bonus Song")
        );
        assert_eq!(
            lost_ratings(&["A".into(), "B".into()]).as_deref(),
            Some("2 ratings can't be moved: A, B")
        );
        assert_eq!(lost_ratings(&[]), None);

        // Rated tracks alone are no list to replace: what has no
        // counterpart stays.
        own.tracks = Some(vec![Track::rated("My Own Bonus Song", None, 7)]);
        let moved = move_ratings(&own, &theirs);
        assert_eq!(moved.tracks, own.tracks.clone().unwrap());
        assert!(moved.lost.is_empty());
    }

    /// The fake's catalog has Irish Pub Songs twice.
    #[test]
    fn a_look_reads_the_catalog_and_writes_nothing() {
        let service = Service::fake();
        let own = album(&IRISH);
        let found = look(&service, &own, &[]).unwrap().unwrap();
        assert_eq!(found.source, "fake:album:irish-pub-songs");
        assert_eq!(found.summary(), "Various Artists · 1999 · 16 tracks");
        assert_eq!(matched(&own, &found), 14);
        let declined = [found.source.clone()];
        assert_eq!(look(&service, &own, &declined), Ok(None));
        let unknown = Entry {
            title: "Nothing Like It".into(),
            ..own
        };
        assert_eq!(look(&service, &unknown, &[]), Ok(None));
        let none = Service::with(Vec::new(), false);
        assert_eq!(
            look(&none, &unknown, &[]).unwrap_err().kind,
            FailureKind::NotConfigured
        );
    }

    #[test]
    fn an_answer_is_kept_until_the_album_or_the_declines_change() {
        let dir = crate::storage::TempDir::new("album-matches");
        let own = album(&IRISH);
        let mut library = Library::default();
        library.entries.push(own.clone());
        let mut matches = Matches::default();
        let now = Timestamp::now();
        let mut store = Store::at(Some(&dir.0));
        let next = |store: &mut Store, library: &Library, matches: &Matches| {
            store
                .next(library.entries.iter(), None, matches, now)
                .map(|(album, key)| (album.id.clone(), key))
        };
        let (id, key) = next(&mut store, &library, &matches).unwrap();
        assert!(store.is_looking() && next(&mut store, &library, &matches).is_none());
        let found = candidate("deezer:album:1", &IRISH);
        let answer = |key: String, outcome| Answer {
            id: own.id.clone(),
            key,
            outcome,
        };
        store.finish(answer(key, Ok(Some(found.clone()))), &library, now);
        assert_eq!(next(&mut store, &library, &matches), None, "known");
        let suggested = store.suggestion(&own, &matches).unwrap();
        assert_eq!((suggested.matched, &suggested.candidate), (16, &found));
        crate::storage::settle();
        let mut store = Store::at(Some(&dir.0));
        assert_eq!(store.suggestion(&own, &matches).unwrap().candidate, found);

        // Declined: gone, and not looked for again while the details stay
        // open.
        matches.apply(&crate::matches::Edit::Decline {
            id: id.clone(),
            source: found.source.clone(),
            date: None,
        });
        store.hold(&id);
        assert_eq!(store.suggestion(&own, &matches), None);
        let open = |store: &mut Store, open: &str| {
            let albums = library.entries.iter();
            store.next(albums, Some(open), &matches, now).is_some()
        };
        assert!(!open(&mut store, &id));
        assert!(open(&mut store, "movies/another"));
        let failed = answer("stale".into(), Err(FailureKind::Offline));
        store.finish(failed, &library, now);
        assert!(!store.is_looking());

        // Stopped, or linked: never.
        matches.apply(&crate::matches::Edit::Stop {
            id: id.clone(),
            date: None,
        });
        assert_eq!(next(&mut store, &library, &matches), None);
        library.entries[0].source = Some("deezer:album:4".into());
        assert_eq!(next(&mut store, &library, &Matches::default()), None);
    }
}
