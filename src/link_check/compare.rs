//! What the Broken link dialog says of its two sides: the facts under a
//! title, the details of each type, and the line of evidence, each with
//! what differs marked.

use super::snapshot::{SeenEpisode, SeenSeason, Snapshot, minutes, noun};
use crate::album_match::{self, Listed, count_of, same_text};
use crate::model::{Entry, MediaType, Track};

/// A run of text, and whether it is marked as different.
pub type Run = (String, bool);

/// Two texts as runs: the words of `text` that `other` does not have
/// between their common start and end.
pub fn words(text: &str, other: &str) -> Vec<Run> {
    if same_text(text, other) {
        return vec![(text.to_owned(), false)];
    }
    let (ours, theirs): (Vec<&str>, Vec<&str>) =
        (text.split(' ').collect(), other.split(' ').collect());
    let pairs = ours.iter().zip(&theirs);
    let start = pairs.take_while(|(a, b)| same_text(a, b)).count();
    let left = ours.len().min(theirs.len()) - start;
    let ends = ours.iter().rev().zip(theirs.iter().rev()).take(left);
    let end = ours.len() - ends.take_while(|(a, b)| same_text(a, b)).count();
    if start == end {
        // Nothing of its own: the other one has more.
        return vec![(text.to_owned(), false)];
    }
    let parts = [
        (&ours[..start], false),
        (&ours[start..end], true),
        (&ours[end..], false),
    ];
    let mut runs: Vec<Run> = Vec::new();
    for (words, differs) in parts.into_iter().filter(|(words, _)| !words.is_empty()) {
        if let Some((before, _)) = runs.last_mut() {
            before.push(' ');
        }
        runs.push((words.join(" "), differs));
    }
    runs
}

/// One of the facts under a title, by what it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fact {
    Year,
    Album,
    Seasons,
    Episodes,
    Specials,
    Tracks,
    Length,
    Runtime,
    Pages,
}

fn facts(side: &Snapshot) -> Vec<(Fact, String)> {
    let mut facts = Vec::new();
    let mut add = |fact, words: Option<String>| facts.extend(words.map(|words| (fact, words)));
    add(Fact::Year, side.released.map(|r| r.year.to_string()));
    add(Fact::Album, side.album.clone());
    let some = |count: usize, what: &str| (count > 0).then(|| count_of(count, what));
    let (seasons, episodes) = side.season_counts();
    add(Fact::Seasons, some(seasons, "season"));
    add(Fact::Episodes, some(episodes, "episode"));
    add(Fact::Specials, some(side.specials(), "special"));
    add(Fact::Tracks, some(side.tracks.len(), "track"));
    let length = side.length.clone();
    add(Fact::Length, length.or(side.total_length().map(minutes)));
    add(Fact::Runtime, side.runtime.map(|n| format!("{n} min")));
    add(
        Fact::Pages,
        side.pages.map(|n| count_of(n as usize, "page")),
    );
    facts
}

/// "2008 · 15 tracks · 66:02", what differs from `other` marked. A fact
/// the other side does not know is no difference, except specials and
/// episodes beside a list without them.
pub fn facts_line(side: &Snapshot, other: Option<&Snapshot>) -> Vec<Run> {
    let theirs = other.map(facts).unwrap_or_default();
    let listed = other.is_some_and(|other| other.season_counts().1 > 0);
    let mut runs: Vec<Run> = Vec::new();
    let mut last = false;
    for (fact, words) in facts(side) {
        let same = theirs.iter().find(|(known, _)| *known == fact);
        let extra = same.is_none() && listed && fact == Fact::Specials;
        let differs = extra || same.is_some_and(|(_, theirs)| *theirs != words);
        if !runs.is_empty() {
            push(&mut runs, " ", false);
            push(&mut runs, "· ", extra || (differs && last));
        }
        push(&mut runs, &words, differs);
        last = differs;
    }
    runs
}

/// Adds text to the last run when it is marked alike, else as a new one.
fn push(runs: &mut Vec<Run>, words: &str, differs: bool) {
    match runs.last_mut() {
        Some((run, marked)) if *marked == differs => run.push_str(words),
        _ => runs.push((words.to_owned(), differs)),
    }
}

/// A line of the details: a track or an episode with its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub number: usize,
    pub title: Run,
    /// The length, or the day it aired.
    pub aside: Run,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonLine {
    pub number: u32,
    /// "Season 1", "Specials".
    pub name: Run,
    /// "9 episodes".
    pub count: Run,
    pub episodes: Vec<Line>,
}

/// What "Show details" opens, by type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Details {
    Tracks(Vec<Line>),
    Seasons(Vec<SeasonLine>),
    /// "Runtime", "128 min".
    Facts(Vec<(&'static str, Run)>),
}

impl Details {
    pub fn is_empty(&self) -> bool {
        match self {
            Details::Tracks(rows) => rows.is_empty(),
            Details::Seasons(rows) => rows.is_empty(),
            Details::Facts(rows) => rows.is_empty(),
        }
    }
}

pub fn details(side: &Snapshot, other: Option<&Snapshot>, media: MediaType) -> Details {
    match media {
        MediaType::Music if !side.is_song() => Details::Tracks(tracks(side, other)),
        MediaType::Shows | MediaType::Anime if !side.seasons.is_empty() => {
            let seasons = side.seasons.iter();
            Details::Seasons(seasons.map(|season| season_line(season, other)).collect())
        }
        _ => Details::Facts(fact_rows(side, other, media)),
    }
}

fn listed(side: &Snapshot) -> Vec<Listed<'_>> {
    let tracks = side.tracks.iter().map(|track| Listed {
        title: &track.title,
        artist: None,
    });
    tracks.collect()
}

/// For each of `side`'s tracks its place among `other`'s.
pub fn pairs(side: &Snapshot, other: &Snapshot) -> Vec<Option<usize>> {
    album_match::pair(&listed(side), &listed(other))
}

fn tracks(side: &Snapshot, other: Option<&Snapshot>) -> Vec<Line> {
    let differs = match other.filter(|other| !other.tracks.is_empty()) {
        Some(other) => {
            let own = other.tracks.iter().map(|track| Track {
                title: track.title.clone(),
                length: track.length.clone(),
                ..Track::default()
            });
            let own: Vec<Track> = own.collect();
            album_match::compare(&own, &side.track_infos(), &pairs(other, side))
        }
        None => vec![album_match::Differs::default(); side.tracks.len()],
    };
    let rows = side.tracks.iter().zip(differs).zip(1..);
    rows.map(|((track, differs), number)| Line {
        number,
        title: (track.title.clone(), differs.title),
        aside: (track.length.clone().unwrap_or_default(), differs.length),
    })
    .collect()
}

fn season_line(season: &SeenSeason, other: Option<&Snapshot>) -> SeasonLine {
    // A side without episodes is one read from the library alone: there is
    // nothing to compare the episodes with.
    let known = other.filter(|other| !other.seasons.is_empty());
    let their = known.and_then(|o| o.seasons.iter().find(|s| s.number == season.number));
    let extra = known.is_some() && their.is_none();
    let theirs = their.filter(|season| !season.episodes.is_empty());
    let count = season.episodes.len();
    let name = match season.number {
        0 => "Specials".to_owned(),
        number => format!("Season {number}"),
    };
    let episodes = season.episodes.iter().map(|episode| {
        let same = theirs.and_then(|season| same_episode(episode, season));
        let title = episode.title.clone();
        let title = title.unwrap_or_else(|| format!("Episode {}", episode.number));
        let day = |e: &SeenEpisode| e.aired.map(|day| (day.month, day.day));
        let lone = extra || (theirs.is_some() && same.is_none());
        let aired = episode.aired;
        let aired = aired.map(|day| format!("{} {}", &day.month_name()[..3], day.day));
        Line {
            number: episode.number as usize,
            title: (title, lone),
            aside: (
                aired.unwrap_or_default(),
                lone || same.is_some_and(|same| {
                    same.aired.is_some() && episode.aired.is_some() && day(same) != day(episode)
                }),
            ),
        }
    });
    SeasonLine {
        number: season.number,
        name: (name, extra),
        count: (
            if count == 0 {
                String::new()
            } else {
                count_of(count, "episode")
            },
            extra || theirs.is_some_and(|season| season.episodes.len() != count),
        ),
        episodes: episodes.collect(),
    }
}

/// The episode of `season` that is this one: by its title, or by its number
/// when either has no title.
fn same_episode<'a>(episode: &SeenEpisode, season: &'a SeenSeason) -> Option<&'a SeenEpisode> {
    let numbered = season.episodes.iter().find(|e| e.number == episode.number);
    let Some(title) = &episode.title else {
        return numbered;
    };
    if numbered.is_some_and(|e| e.title.is_none()) {
        return numbered;
    }
    let same = |e: &&SeenEpisode| e.title.as_deref().is_some_and(|t| same_text(t, title));
    // A title used twice is the one of the same number first.
    numbered
        .filter(same)
        .or_else(|| season.episodes.iter().find(same))
}

fn fact_rows(
    side: &Snapshot,
    other: Option<&Snapshot>,
    media: MediaType,
) -> Vec<(&'static str, Run)> {
    let of = |side: &Snapshot| -> Vec<(&'static str, Option<String>)> {
        let list = |items: &[String]| (!items.is_empty()).then(|| items.join(", "));
        let runtime = side.runtime.map(|n| format!("{n} min"));
        match media {
            MediaType::Movies => vec![
                ("Runtime", runtime),
                ("Director", side.director.clone()),
                ("Cast", list(&side.cast)),
                ("IMDb ID", side.imdb.clone()),
            ],
            MediaType::Shows => vec![("IMDb ID", side.imdb.clone())],
            MediaType::Anime => vec![
                ("Runtime", runtime),
                ("Studio", side.creator.clone()),
                ("MyAnimeList ID", side.mal.map(|n| n.to_string())),
            ],
            MediaType::Games => vec![
                ("Developer", side.developer.clone()),
                ("Platforms", list(&side.platforms)),
            ],
            MediaType::Books => vec![
                ("Pages", side.pages.map(|n| n.to_string())),
                ("Publisher", side.publisher.clone()),
                ("Edition", side.edition.clone()),
                ("ISBN", side.isbn.clone()),
            ],
            MediaType::Music => vec![
                ("Album", side.album.clone()),
                ("Length", side.length.clone()),
            ],
        }
    };
    let theirs = other.map(of).unwrap_or_default();
    let rows = of(side).into_iter().filter_map(|(label, value)| {
        let value = value?;
        let their = theirs.iter().find(|(known, _)| *known == label);
        let their = their.and_then(|(_, value)| value.as_deref());
        let differs = their.is_some_and(|their| !same_text(their, &value));
        Some((label, (value, differs)))
    });
    rows.collect()
}

/// How many of `last`'s tracks `their` has.
pub fn matched_tracks(last: &Snapshot, their: &Snapshot) -> usize {
    pairs(last, their).iter().flatten().count()
}

/// How many of `last`'s episodes, the specials aside, `their` has in the
/// same season, and how many it has.
fn matched_episodes(last: &Snapshot, their: &Snapshot) -> (usize, usize) {
    let mut matched = 0;
    let mut all = 0;
    for season in last.seasons.iter().filter(|s| s.number > 0) {
        all += season.episodes.len();
        let same = their.seasons.iter().find(|s| s.number == season.number);
        let Some(same) = same else { continue };
        let found = season.episodes.iter();
        matched += found.filter(|e| same_episode(e, same).is_some()).count();
    }
    (matched, all)
}

/// Whether both records name the same IMDb title.
pub fn same_imdb(last: &Snapshot, their: &Snapshot) -> bool {
    last.imdb.is_some() && last.imdb == their.imdb
}

/// "All 11 tracks match.", "12 of 15 episodes match.".
fn share(matched: usize, all: usize, what: &str) -> Option<String> {
    match all {
        0 => None,
        1 if matched == 1 => Some(format!("The one {what} matches.")),
        all if matched == all && what == "episode" => Some(format!("All {all} {what}s match.")),
        1 => Some(format!("The one {what} does not match.")),
        all => Some(format!("{matched} of {all} {what}s match.")),
    }
}

/// The line under the two columns: what speaks for the replacement.
pub fn evidence(entry: &Entry, last: &Snapshot, their: &Snapshot) -> String {
    let mut said: Vec<String> = Vec::new();
    if same_imdb(last, their) {
        let imdb = last.imdb.as_deref().unwrap_or_default();
        said.push(format!("Same IMDb ID ({imdb})."));
    } else if last.mal.is_some() && last.mal == their.mal {
        said.push("Same MyAnimeList ID.".to_owned());
    } else if last.isbn.is_some() && last.isbn == their.isbn {
        said.push("Same ISBN.".to_owned());
    }
    if !last.tracks.is_empty() && !their.tracks.is_empty() {
        let matched = matched_tracks(last, their);
        said.extend(share(matched, last.tracks.len(), "track"));
        let more = their.tracks.len() - matched;
        if more > 0 {
            let more = count_of(more, "extra track");
            said.push(format!("The replacement has {more}."));
        }
    }
    let (matched, all) = matched_episodes(last, their);
    let episodes = their.season_counts().1;
    if all > 0 && episodes > 0 {
        said.extend(share(matched, all, "episode"));
        let mut more = Vec::new();
        if episodes > matched {
            more.push(count_of(episodes - matched, "other episode"));
        }
        let specials = their.specials().saturating_sub(last.specials());
        if specials > 0 {
            more.push(count_of(specials, "special"));
        }
        if !more.is_empty() {
            let more = more.join(" and ");
            said.push(format!("The replacement also lists {more}."));
        }
    }
    if said.is_empty() {
        let same = |a: &Option<String>, b: &Option<String>| match (a, b) {
            (Some(a), Some(b)) => same_text(a, b),
            _ => false,
        };
        let year = |side: &Snapshot| side.released.map(|r| r.year);
        let mut alike = Vec::new();
        if same_text(&last.title, &their.title) {
            alike.push("title");
        }
        if same(&last.creator, &their.creator) {
            alike.push(match entry.media {
                MediaType::Books => "author",
                MediaType::Music => "artist",
                MediaType::Games => "developer",
                MediaType::Anime => "studio",
                MediaType::Movies => "director",
                MediaType::Shows => "creator",
            });
        }
        if year(last).is_some() && year(last) == year(their) {
            alike.push("year");
        }
        said.push(match alike.as_slice() {
            [] => format!("The nearest {} Libri found.", noun(entry)),
            [one] => format!("Same {one}."),
            [rest @ .., last] => format!("Same {} and {last}.", rest.join(", ")),
        });
    }
    said.join(" ")
}
