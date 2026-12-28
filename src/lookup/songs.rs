//! Songs as the Add dialog lists them (FigCraft 2026-12-21, "Song
//! search"): one row per song and artist with its releases behind it,
//! the original first; the rows ranked by what was typed; an artist's
//! songs in sections. All of it reads the matches a music catalog gave
//! and asks nothing, so it is the same for the standard and the extended
//! results.

use std::collections::HashMap;

use super::text::title_words;
use super::{Match, Record};
use crate::model::Released;

/// Words that make a bracket note another recording, not a remaster of
/// the same one: "Dreams (Live; 2004 Remaster)" stays a song of its own.
const OTHER_TAKE: [&str; 16] = [
    "live",
    "remix",
    "remixed",
    "mix",
    "demo",
    "acoustic",
    "instrumental",
    "session",
    "sessions",
    "outtake",
    "outtakes",
    "alternate",
    "edit",
    "karaoke",
    "cover",
    "unplugged",
];

fn is_remaster_note(note: &str) -> bool {
    let words = title_words(note);
    words.iter().any(|w| w.starts_with("remaster"))
        && !words.iter().any(|w| OTHER_TAKE.contains(&w.as_str()))
}

/// A song's title without its remaster note: "Dreams (2004 Remaster)",
/// "Dreams - Remastered" and "Dreams [Remastered 2011]" are "Dreams".
/// Any other note stays: "Dreams (Live)" is another song.
pub fn base_title(title: &str) -> &str {
    let mut rest = title.trim();
    loop {
        let cut = match rest.chars().last() {
            Some(close @ (')' | ']')) => {
                let open = if close == ')' { '(' } else { '[' };
                rest.rfind(open).filter(|at| is_remaster_note(&rest[*at..]))
            }
            _ => rest
                .rfind(" - ")
                .filter(|at| is_remaster_note(&rest[*at..])),
        };
        match cut.map(|at| rest[..at].trim_end()) {
            Some(shorter) if !shorter.is_empty() => rest = shorter,
            _ => return rest,
        }
    }
}

/// The artist a song is filed under: "Ben Howard" of "Ben Howard feat.
/// Someone".
pub fn main_artist(creator: &str) -> &str {
    let lower = creator.to_ascii_lowercase();
    [
        " feat. ",
        " feat ",
        " ft. ",
        " ft ",
        " featuring ",
        " (feat",
        " [feat",
    ]
    .iter()
    .filter_map(|mark| lower.find(mark))
    .min()
    .map_or(creator, |at| &creator[..at])
    .trim()
}

/// A song's title without the note that names its guests: "Starboy (feat.
/// Daft Punk)" on the album is "Starboy" on the single. The title as it is
/// when nothing else is left.
fn without_guests(title: &str) -> String {
    let is_guests = |note: &str| {
        let note = note.trim_start().to_ascii_lowercase();
        ["featuring", "feat", "ft"].iter().any(|mark| {
            note.strip_prefix(mark)
                .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()))
        })
    };
    let mut alone = String::new();
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[']) {
        let Some(close) = rest[open..].find([')', ']']).map(|at| open + at) else {
            break;
        };
        if is_guests(&rest[open + 1..close]) {
            alone.push_str(rest[..open].trim_end());
        } else {
            alone.push_str(&rest[..=close]);
        }
        rest = &rest[close + 1..];
    }
    alone.push_str(rest);
    let alone = alone.trim();
    if alone.is_empty() { title } else { alone }.to_owned()
}

/// What two releases of one song share: the title without its notes on a
/// remaster and on guests, and the main artist, case, punctuation and a
/// leading "The" aside.
pub fn key(found: &Match) -> String {
    format!(
        "{}|{}",
        title_words(&without_guests(base_title(&found.title))).concat(),
        title_words(main_artist(found.creator.as_deref().unwrap_or_default())).concat()
    )
}

/// What kind of release a song is on, as far as its record and the
/// names tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edition {
    /// A studio album.
    Album,
    /// A single or an EP.
    Single,
    Compilation,
    Deluxe,
    Live,
}

/// The sections of an artist's songs, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Section {
    Albums,
    Singles,
    Others,
}

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Section::Albums => "ALBUMS",
            Section::Singles => "SINGLES AND EPS",
            Section::Others => "LIVE AND COMPILATIONS",
        }
    }
}

impl Edition {
    /// The badge of a release that is not the original; a plain album
    /// has none.
    pub fn badge(self) -> Option<&'static str> {
        match self {
            Edition::Album => None,
            Edition::Single => Some("Single"),
            Edition::Compilation => Some("Compilation"),
            Edition::Deluxe => Some("Deluxe"),
            Edition::Live => Some("Live"),
        }
    }

    /// How far from the original a release of this kind is likely to be:
    /// a studio album before a single or an EP, before the rest.
    fn rank(self) -> u8 {
        match self {
            Edition::Album => 0,
            Edition::Single => 1,
            Edition::Compilation | Edition::Deluxe | Edition::Live => 2,
        }
    }

    pub fn section(self) -> Section {
        match self {
            Edition::Album | Edition::Deluxe => Section::Albums,
            Edition::Single => Section::Singles,
            Edition::Compilation | Edition::Live => Section::Others,
        }
    }
}

fn holds(words: &[String], phrase: &[&str]) -> bool {
    words
        .windows(phrase.len())
        .any(|w| w.iter().zip(phrase).all(|(a, b)| a == b))
}

/// The words of a title's note: what follows its first bracket or dash.
fn note_words(title: &str) -> Vec<String> {
    let at = [title.find('('), title.find('['), title.find(" - ")]
        .into_iter()
        .flatten()
        .min();
    at.map(|at| title_words(&title[at..])).unwrap_or_default()
}

/// The kind of release a song match is on: live by the album's name or
/// the song's own note, a compilation by the record or the album's name
/// ("Greatest Hits"), a deluxe edition by the album's name, else as the
/// record says. No catalog tells all of these, so the names do.
pub fn edition(found: &Match) -> Edition {
    let album = title_words(found.album.as_deref().unwrap_or_default());
    let any = |phrases: &[&[&str]]| phrases.iter().any(|p| holds(&album, p));
    if any(&[&["live"], &["unplugged"], &["in", "concert"]])
        || note_words(&found.title).iter().any(|w| w == "live")
    {
        return Edition::Live;
    }
    if found.record == Some(Record::Compilation)
        || any(&[
            &["greatest", "hits"],
            &["best", "of"],
            &["very", "best"],
            &["essential"],
            &["essentials"],
            &["collection"],
            &["anthology"],
            &["hits"],
            &["singles"],
            &["retrospective"],
            &["definitive"],
        ])
    {
        return Edition::Compilation;
    }
    if any(&[
        &["deluxe"],
        &["expanded"],
        &["anniversary"],
        &["special", "edition"],
        &["collectors", "edition"],
        &["legacy", "edition"],
        &["bonus"],
    ]) {
        return Edition::Deluxe;
    }
    match found.record {
        Some(Record::Single | Record::Ep) => Edition::Single,
        _ => Edition::Album,
    }
}

/// A date as it sorts; a year alone is before any day in it.
fn day(released: Option<Released>) -> Option<(u16, u8, u8)> {
    released.map(|r| (r.year, r.month.unwrap_or(0), r.day.unwrap_or(0)))
}

/// Where a release stands as a song's original: by its kind, then the
/// earliest date, an undated one last.
fn originality(found: &Match) -> (u8, bool, (u16, u8, u8)) {
    let date = day(found.released);
    (
        edition(found).rank(),
        date.is_none(),
        date.unwrap_or_default(),
    )
}

/// One song by one artist and the releases it is on, in the order they
/// were found. Which of them is the original can only be told once the
/// date and the kind of every one is known and no more are on their way
/// (`checked`, which the list sets): until then nothing calls one the
/// original, and the releases keep the order they came in.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub key: String,
    pub versions: Vec<Match>,
    /// The release the song's row shows: the first found, then the
    /// original once it can be told.
    pub shown: usize,
    /// Every release is in, with its date and kind: the original, the
    /// count and the badges may be shown.
    pub checked: bool,
    /// How well it matches what was typed (`rank`).
    pub score: u32,
}

impl Group {
    /// The release the row shows (`shown`): the original once the group
    /// is settled.
    pub fn original(&self) -> &Match {
        &self.versions[self.shown.min(self.versions.len() - 1)]
    }

    /// The row of the group: the release it shows, the title without a
    /// remaster note.
    pub fn row(&self) -> Match {
        let original = self.original();
        Match {
            title: base_title(&original.title).to_owned(),
            ..original.clone()
        }
    }

    /// The section the song is listed in: its original's, as far as the
    /// releases found say, whatever release the row shows.
    pub fn section(&self) -> Section {
        edition(self.earliest()).section()
    }

    /// The original as far as the releases found say (`best`): what the
    /// song is ordered by, so a row does not move when it shows another
    /// release.
    pub fn earliest(&self) -> &Match {
        &self.versions[self.best()]
    }

    /// The release that is the original as far as the releases found
    /// say: a studio album before a single or an EP before the rest, then
    /// the earliest.
    pub fn best(&self) -> usize {
        (0..self.versions.len())
            .min_by_key(|i| originality(&self.versions[*i]))
            .unwrap_or(0)
    }

    /// Every release is known: the row shows the original.
    pub fn settle(&mut self) {
        self.shown = self.best();
        self.checked = true;
    }

    /// The releases as their list shows them: the original first and the
    /// rest newest first once the group is checked, in the order found
    /// until then.
    pub fn releases(&self) -> Vec<&Match> {
        let mut releases: Vec<&Match> = self.versions.iter().collect();
        if self.checked {
            let original = releases.remove(self.best());
            // Stable, so equals keep the catalog's order.
            releases.sort_by_key(|m| std::cmp::Reverse(day(m.released)));
            releases.insert(0, original);
        }
        releases
    }
}

/// Whether two releases are one to the eye: the same album name in the
/// same year (a catalog lists a record once per market).
fn same_release(a: &Match, b: &Match) -> bool {
    a.album_source == b.album_source
        || (title_words(a.album.as_deref().unwrap_or_default())
            == title_words(b.album.as_deref().unwrap_or_default())
            && a.released.map(|r| r.year) == b.released.map(|r| r.year))
}

/// The songs of `hits`, each with its releases as found, in the order the
/// songs first come; none settled yet. A release listed twice counts
/// once.
pub fn group(hits: impl IntoIterator<Item = Match>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for hit in hits {
        let key = key(&hit);
        let index = *at.entry(key.clone()).or_insert_with(|| {
            groups.push(Group {
                key,
                versions: Vec::new(),
                shown: 0,
                checked: false,
                score: 0,
            });
            groups.len() - 1
        });
        let versions = &mut groups[index].versions;
        if !versions
            .iter()
            .any(|v| v.source == hit.source || same_release(v, &hit))
        {
            versions.push(hit);
        }
    }
    groups
}

/// The words a search is scored by: `title_words`, so "The Hills" and
/// "hills" are one.
fn words(text: Option<&str>) -> Vec<String> {
    title_words(text.unwrap_or_default())
}

/// Whether `title` starts with `typed`, word by word; the last word
/// typed may be the start of one, as it is still being typed.
fn starts_with(title: &[String], typed: &[String]) -> bool {
    let Some((last, whole)) = typed.split_last() else {
        return false;
    };
    title.len() >= typed.len()
        && title[..whole.len()] == *whole
        && title[whole.len()].starts_with(last.as_str())
}

/// The bonus of a song the catalog's own title-and-artist search found.
const FIELD_BONUS: u32 = 10;

/// How well a song matches what was typed: its title is the words (100);
/// starts with them (80); every word is in the title, the artist or the
/// album (60, and more when the words that are not the artist's are the
/// title or its start, so "the hills weeknd" is The Hills before a song
/// off The Hills Remixes); some are (up to 40); none (0). A hit of the
/// title-and-artist search gets a bonus.
pub fn score(query: &str, found: &Match) -> u32 {
    let typed = words(Some(query));
    let Some(last) = typed.len().checked_sub(1) else {
        return 0;
    };
    let title = words(Some(base_title(&found.title)));
    let artist = words(found.creator.as_deref());
    let album = words(found.album.as_deref());
    let base = if title == typed {
        100
    } else if starts_with(&title, &typed) {
        80
    } else {
        let has = |i: usize, word: &String| {
            title
                .iter()
                .chain(&artist)
                .chain(&album)
                .any(|w| w == word || (i == last && w.starts_with(word.as_str())))
        };
        let found_words = typed.iter().enumerate().filter(|(i, w)| has(*i, w)).count();
        if found_words == typed.len() {
            let rest: Vec<String> = typed
                .iter()
                .filter(|w| !artist.contains(w))
                .cloned()
                .collect();
            60 + if rest.is_empty() {
                0
            } else if rest == title {
                15
            } else if starts_with(&title, &rest) {
                8
            } else {
                0
            }
        } else {
            (40 * found_words / typed.len()) as u32
        }
    };
    if base > 0 && found.field_hit {
        base + FIELD_BONUS
    } else {
        base
    }
}

/// The groups ranked for `query`: by the best score among a song's
/// releases, then by the original (a studio album first, the earliest
/// first), then as the catalog ranked them.
pub fn rank(groups: &mut [Group], query: &str) {
    for group in groups.iter_mut() {
        group.score = group
            .versions
            .iter()
            .map(|m| score(query, m))
            .max()
            .unwrap_or(0);
    }
    groups.sort_by_key(|g| (std::cmp::Reverse(g.score), originality(g.earliest())));
}

/// An artist's songs in their sections: the studio albums' oldest first,
/// then the singles' and EPs', then the live records' and compilations'.
pub fn by_section(groups: &mut [Group]) {
    groups.sort_by_key(|g| {
        let date = day(g.earliest().released);
        (g.section(), date.is_none(), date.unwrap_or_default())
    });
}

/// Whether a song's title holds every word of the filter typed.
pub fn title_holds(group: &Group, filter: &str) -> bool {
    let title = title_words(&group.original().title).join(" ");
    filter
        .split_whitespace()
        .flat_map(title_words)
        .all(|word| title.contains(&word))
}

/// Words that are no title and no artist on their own.
const SMALL_WORDS: [&str; 8] = ["the", "a", "an", "of", "in", "and", "to", "by"];
/// How many splits of the words are asked at most.
const SPLITS: usize = 4;

/// The plausible ways the words typed are a title and an artist, as
/// (title, artist): the artist the last word or two, then the first word
/// or two ("the hills weeknd" is "the hills" by "weeknd", then "weeknd"
/// by "the hills"). None for one word; a side of small words alone is
/// no split.
pub fn field_splits(query: &str) -> Vec<(String, String)> {
    let cleaned = query.replace('"', " ").to_lowercase();
    let typed: Vec<&str> = cleaned.split_whitespace().collect();
    let n = typed.len();
    let real = |side: &[&str]| side.iter().any(|w| !SMALL_WORDS.contains(w));
    let mut splits: Vec<(String, String)> = Vec::new();
    let mut add = |title: &[&str], artist: &[&str]| {
        let split = (title.join(" "), artist.join(" "));
        if real(title) && real(artist) && !splits.contains(&split) {
            splits.push(split);
        }
    };
    for k in 1..=2 {
        if n > k {
            add(&typed[..n - k], &typed[n - k..]);
        }
    }
    for k in 1..=2 {
        if n > k {
            add(&typed[k..], &typed[..k]);
        }
    }
    splits.truncate(SPLITS);
    splits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{EntryKind, MediaType};

    /// The songs with every release known.
    fn settled(hits: impl IntoIterator<Item = Match>) -> Vec<Group> {
        let mut groups = group(hits);
        groups.iter_mut().for_each(Group::settle);
        groups
    }

    fn song(title: &str, artist: &str, album: &str, year: &str, record: Option<Record>) -> Match {
        Match {
            creator: Some(artist.to_owned()),
            kind: Some(EntryKind::Song),
            album: Some(album.to_owned()),
            album_source: Some(format!("test:album:{album}:{year}")),
            released: Released::parse(year),
            record,
            ..Match::new(
                MediaType::Music,
                title,
                format!("test:track:{title}:{album}:{year}"),
            )
        }
    }

    #[test]
    fn a_remaster_note_is_no_part_of_the_title_and_any_other_note_is() {
        for (title, base) in [
            ("Dreams (2004 Remaster)", "Dreams"),
            ("Dreams - Remastered", "Dreams"),
            ("Dreams - 2011 Remaster", "Dreams"),
            ("Dreams [Remastered 2011]", "Dreams"),
            ("Dreams (Remastered) (2018 Remaster)", "Dreams"),
            ("Dreams (Live)", "Dreams (Live)"),
            ("Dreams (Live) (2004 Remaster)", "Dreams (Live)"),
            (
                "Dreams (Live; 2004 Remaster)",
                "Dreams (Live; 2004 Remaster)",
            ),
            ("Dreams (Gigamesh Remix)", "Dreams (Gigamesh Remix)"),
            ("Dreams - Live", "Dreams - Live"),
            ("(Remastered)", "(Remastered)"),
            ("Dreams", "Dreams"),
        ] {
            assert_eq!(base_title(title), base, "{title}");
        }
        assert_eq!(main_artist("Ben Howard feat. Someone"), "Ben Howard");
        assert_eq!(main_artist("Simon & Garfunkel"), "Simon & Garfunkel");
    }

    #[test]
    fn releases_of_a_song_are_one_group_with_the_original_first() {
        let mac = "Fleetwood Mac";
        let groups = settled([
            song(
                "Dreams (2018 Remaster)",
                mac,
                "50 Years - Don't Stop",
                "2018",
                None,
            ),
            song("Dreams", mac, "Greatest Hits", "1988", None),
            song(
                "Dreams (2004 Remaster)",
                mac,
                "Rumours",
                "1977",
                Some(Record::Album),
            ),
            song("Dreams", mac, "Dreams", "1977-01", Some(Record::Single)),
            song("Dreams (Live)", mac, "The Dance", "1997", None),
            song(
                "Dreams",
                "The Cranberries",
                "Everybody Else Is Doing It",
                "1993",
                None,
            ),
            song(
                "Dreams - Remastered",
                "fleetwood mac",
                "Rumours (Deluxe Edition)",
                "2004",
                None,
            ),
        ]);
        let titles: Vec<String> = groups.iter().map(|g| g.row().title).collect();
        assert_eq!(titles, ["Dreams", "Dreams (Live)", "Dreams"]);
        let albums: Vec<&str> = groups[0]
            .releases()
            .into_iter()
            .filter_map(|m| m.album.as_deref())
            .collect();
        // The studio album before the single a month older, then the
        // rest newest first.
        assert_eq!(
            albums,
            [
                "Rumours",
                "50 Years - Don't Stop",
                "Rumours (Deluxe Edition)",
                "Greatest Hits",
                "Dreams"
            ]
        );
        let badges: Vec<Option<&str>> = groups[0]
            .releases()
            .into_iter()
            .map(|m| edition(m).badge())
            .collect();
        assert_eq!(
            badges,
            [
                None,
                None,
                Some("Deluxe"),
                Some("Compilation"),
                Some("Single")
            ]
        );
        assert_eq!(groups[0].row().source, groups[0].releases()[0].source);

        // Until the group is settled nothing is called the original: the
        // row is the release found first, and the releases keep the order
        // they came in.
        let found = group(groups[0].versions.clone());
        assert!(!found[0].checked);
        assert_eq!(
            found[0].row().album.as_deref(),
            Some("50 Years - Don't Stop")
        );
        let albums: Vec<&str> = found[0]
            .releases()
            .into_iter()
            .filter_map(|m| m.album.as_deref())
            .collect();
        assert_eq!(albums[..2], ["50 Years - Don't Stop", "Greatest Hits"]);
        assert_eq!(edition(groups[1].original()), Edition::Live);
        assert_eq!(groups[1].section(), Section::Others);
    }

    #[test]
    fn a_song_with_its_guests_named_is_one_row_with_the_same_without() {
        let weeknd = "The Weeknd";
        let groups = settled([
            song("Starboy", weeknd, "Starboy", "2016", Some(Record::Single)),
            song(
                "Starboy (feat. Daft Punk)",
                weeknd,
                "Starboy (Deluxe)",
                "2016-11-25",
                Some(Record::Album),
            ),
            song(
                "Starboy [ft. Daft Punk] (2023 Remaster)",
                weeknd,
                "The Highlights",
                "2021",
                None,
            ),
            // Another recording, and a title that only looks like a note.
            song("Starboy (Live)", weeknd, "Live At SoFi", "2023", None),
            song("Starboy (Feather)", weeknd, "Others", "2020", None),
        ]);
        let versions: Vec<usize> = groups.iter().map(|g| g.versions.len()).collect();
        assert_eq!(versions, [3, 1, 1]);
    }

    #[test]
    fn the_original_is_the_single_when_no_studio_album_has_the_song() {
        let groups = settled([
            song(
                "Panda",
                "Desiigner",
                "Best Of Trap",
                "2015",
                Some(Record::Compilation),
            ),
            song("Panda", "Desiigner", "Panda", "2016", Some(Record::Single)),
            song("Panda", "Desiigner", "Panda", "2016", Some(Record::Single)),
        ]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].versions.len(), 2, "a release listed twice is one");
        assert_eq!(groups[0].original().album.as_deref(), Some("Panda"));
        // With no date known, the kind alone decides.
        let groups = settled([
            song("Panda", "Desiigner", "Greatest Hits", "", None),
            song("Panda", "Desiigner", "New English", "", None),
        ]);
        assert_eq!(groups[0].original().album.as_deref(), Some("New English"));
    }

    #[test]
    fn songs_rank_by_what_was_typed() {
        let weeknd = "The Weeknd";
        let hills = song(
            "The Hills",
            weeknd,
            "Beauty Behind The Madness",
            "2015",
            None,
        );
        let remix = song(
            "The Hills (Remix)",
            weeknd,
            "The Hills Remixes",
            "2015",
            None,
        );
        let other = song("Sacrifice", weeknd, "The Hills Remixes", "2022", None);
        let stranger = song("Hills", "Somebody", "Weekend", "2001", None);
        assert_eq!(score("the hills", &hills), 100);
        assert_eq!(score("the hil", &hills), 80, "still being typed");
        assert_eq!(score("the hills", &remix), 80);
        assert_eq!(score("the hills weeknd", &hills), 75);
        assert_eq!(score("the hills weeknd", &remix), 68);
        assert_eq!(score("the hills weeknd", &other), 60);
        assert_eq!(score("the hills weeknd", &stranger), 20);
        assert_eq!(score("zzz", &hills), 0);
        let found = Match {
            field_hit: true,
            ..hills.clone()
        };
        assert_eq!(score("the hills weeknd", &found), 85);

        let mut groups = settled([other, stranger, remix, hills]);
        rank(&mut groups, "the hills weeknd");
        let titles: Vec<String> = groups.iter().map(|g| g.row().title).collect();
        assert_eq!(
            titles,
            ["The Hills", "The Hills (Remix)", "Sacrifice", "Hills"]
        );

        // Equal scores: the studio album's song before the single's, the
        // older before the newer.
        let mut groups = settled([
            song("Dreams", "B", "Dreams", "1990", Some(Record::Single)),
            song("Dreams", "C", "Later", "1993", Some(Record::Album)),
            song("Dreams", "A", "Rumours", "1977", Some(Record::Album)),
        ]);
        rank(&mut groups, "dreams");
        let artists: Vec<&str> = groups
            .iter()
            .filter_map(|g| g.original().creator.as_deref())
            .collect();
        assert_eq!(artists, ["A", "C", "B"]);
    }

    #[test]
    fn an_artists_songs_are_in_sections_oldest_first_and_filtered_by_title() {
        let mac = "Fleetwood Mac";
        let mut groups = settled([
            song("Dreams (Live)", mac, "The Dance", "1997", None),
            song("Sara", mac, "Tusk", "1979", Some(Record::Album)),
            song("Dreams", mac, "Rumours", "1977", Some(Record::Album)),
            song("Albatross", mac, "Albatross", "1968", Some(Record::Single)),
        ]);
        by_section(&mut groups);
        let rows: Vec<(Section, String)> = groups
            .iter()
            .map(|g| (g.section(), g.row().title))
            .collect();
        assert_eq!(
            rows,
            [
                (Section::Albums, "Dreams".to_owned()),
                (Section::Albums, "Sara".to_owned()),
                (Section::Singles, "Albatross".to_owned()),
                (Section::Others, "Dreams (Live)".to_owned()),
            ]
        );
        let kept: Vec<String> = groups
            .iter()
            .filter(|g| title_holds(g, "DREA"))
            .map(|g| g.row().title)
            .collect();
        assert_eq!(kept, ["Dreams", "Dreams (Live)"]);
        assert!(groups.iter().all(|g| title_holds(g, " ")));
    }

    #[test]
    fn the_words_split_into_a_title_and_an_artist() {
        let split = |q: &str| -> Vec<String> {
            field_splits(q)
                .into_iter()
                .map(|(title, artist)| format!("{title}|{artist}"))
                .collect()
        };
        assert!(split("dreams").is_empty());
        assert_eq!(
            split("the hills weeknd"),
            ["the hills|weeknd", "weeknd|the hills"]
        );
        assert_eq!(
            split("Dreams Fleetwood Mac"),
            [
                "dreams fleetwood|mac",
                "dreams|fleetwood mac",
                "fleetwood mac|dreams",
                "mac|dreams fleetwood"
            ]
        );
        assert_eq!(split("oats in the water ben howard").len(), 4);
    }
}
