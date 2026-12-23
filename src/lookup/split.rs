//! The ways the sources split a show or an anime series into seasons,
//! and which of them an entry's seasons are in (the phone's
//! `season_split.dart` and the `_inSplit` of its `season_check.dart`; its
//! DESIGN.md section 10c). Both apps write the same `seasons` into
//! `library.json`, so both must read a show in the same split: the one
//! its `seasons_from` names ("anilist", AniList's sequel chain with its
//! parts folded; "anilist:parts", the chain's entries one by one;
//! "tmdb:seasons", the TMDB show's season list; `tmdb:group:<id>`, one of
//! its episode groups), else the one its seasons' shape fits, and for a
//! show with no seasons yet the split Libri picks on its own
//! ([`SeasonSplit::automatic`]). Nothing here re-splits: the daily check
//! and a lookup read within the split found.
//!
//! The splits are never in `library.json`; only the chosen one's first id
//! is, as `seasons_from`.

use serde_json::{Value, json};

use super::http::{int_at, objects_at, str_at};
use super::store::Stores;
use super::{Reply, ShowSeasons, Source};
use crate::clock::Timestamp;
use crate::model::{Date, Entry, MediaType, Released, Season};

/// AniList's chain with its parts folded, and a TMDB show's own season
/// list: the regular lists, as against the user-made episode groups.
pub const ANILIST: &str = "anilist";
/// The chain's entries one by one.
pub const ANILIST_PARTS: &str = "anilist:parts";
pub const TMDB_SEASONS: &str = "tmdb:seasons";
pub const TMDB_GROUP_PREFIX: &str = "tmdb:group:";
/// How many splits are kept for a show at most ([`SeasonSplit::shortlist`]).
pub const MAX_LISTED: usize = 6;
/// How long stored splits serve before the lookup is asked again: a new
/// episode group or a new season shows up within a week.
const KEEP: i64 = 7 * 86_400;
/// The version of `season_splits.json`, the phone's.
const STORE_VERSION: i64 = 2;

/// The split a lookup's own seasons are in: AniList's chain for an anime
/// from AniList, the season list of a TMDB show (the phone's
/// `regularSplitOf`).
pub fn regular_split_of(source: &str) -> Option<&'static str> {
    if source.starts_with("anilist:") {
        Some(ANILIST)
    } else if source.starts_with("tmdb:tv:") {
        Some(TMDB_SEASONS)
    } else {
        None
    }
}

/// One season as a lookup splits a show: its number, its name when the
/// split names its seasons (a story arc, "Hunter Exam"), how many
/// episodes it has (`None` when the lookup does not say yet) and its
/// date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonSpan {
    pub season: u32,
    pub name: Option<String>,
    pub episodes: Option<u32>,
    pub released: Option<Released>,
}

impl SeasonSpan {
    pub fn new(season: u32, episodes: Option<u32>, released: Option<Released>) -> SeasonSpan {
        SeasonSpan {
            season,
            name: None,
            episodes,
            released,
        }
    }
}

/// A season's episodes as a range counted from 1 over the whole show:
/// the first and the last, `None` for open to the end.
pub type EpisodeRange = (u32, Option<u32>);

/// Each season's episodes as a range, by season number. A season after
/// one whose count is not known has no range (the phone's
/// `SeasonSpan.ranges`).
pub fn ranges(seasons: &[SeasonSpan]) -> Vec<(u32, EpisodeRange)> {
    let mut sorted: Vec<&SeasonSpan> = seasons.iter().collect();
    sorted.sort_by_key(|s| s.season);
    let mut ranges = Vec::new();
    let mut next = 1;
    for s in sorted {
        let Some(count) = s.episodes else {
            ranges.push((s.season, (next, None)));
            break;
        };
        if count == 0 {
            continue;
        }
        ranges.push((s.season, (next, Some(next + count - 1))));
        next += count;
    }
    ranges
}

/// Whether two episode ranges share an episode.
fn overlaps(a: EpisodeRange, b: EpisodeRange) -> bool {
    a.1.is_none_or(|end| b.0 <= end) && b.1.is_none_or(|end| a.0 <= end)
}

/// "62", "62 and 74", "62, 74 and 12".
fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// One way the sources split a show into seasons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonSplit {
    /// Where the split comes from, the first being the id written as
    /// `seasons_from`. Several when sources split alike
    /// ([`SeasonSplit::distinct`]).
    pub ids: Vec<String>,
    /// One season per story arc (a TMDB story-arc group): the split Libri
    /// picks for a long run.
    pub arcs: bool,
    /// The streaming service whose seasons a TMDB group follows.
    pub service: Option<String>,
    /// A regular list that is one long run: one season of more than 100
    /// episodes, or airing with no count for years (Hunter x Hunter, One
    /// Piece).
    pub long: bool,
    /// In season number order.
    pub seasons: Vec<SeasonSpan>,
}

impl SeasonSplit {
    pub fn new(id: &str, seasons: Vec<SeasonSpan>) -> SeasonSplit {
        SeasonSplit {
            ids: vec![id.to_owned()],
            arcs: false,
            service: None,
            long: false,
            seasons,
        }
    }

    pub fn is_regular(id: &str) -> bool {
        id == ANILIST || id == TMDB_SEASONS
    }

    /// The id written as `seasons_from`.
    pub fn id(&self) -> &str {
        self.ids.first().map_or("", String::as_str)
    }

    pub fn has(&self, from: &str) -> bool {
        self.ids.iter().any(|id| id == from)
    }

    pub fn count(&self) -> usize {
        self.seasons.len()
    }

    /// The episode counts of the seasons whose count is known, in order:
    /// what tells one split from another. A season announced with no
    /// count yet is left out, so AniList's chain with a sequel coming and
    /// a TMDB group without it are the same split.
    pub fn shape(&self) -> Vec<u32> {
        self.seasons
            .iter()
            .filter_map(|s| s.episodes.filter(|n| *n > 0))
            .collect()
    }

    /// Whether `other` splits the show as this does.
    pub fn same_as(&self, other: &SeasonSplit) -> bool {
        let shape = self.shape();
        shape == other.shape() && (!shape.is_empty() || self.count() == other.count())
    }

    /// Whether the seasons have names worth showing: an arcs split's, or
    /// a service's when it names them.
    pub fn named(&self) -> bool {
        self.arcs || self.seasons.iter().any(|s| s.name.is_some())
    }

    /// The seasons as an entry gets them: numbered and dated, no status.
    pub fn to_seasons(&self) -> Vec<Season> {
        self.seasons
            .iter()
            .map(|s| season(s.season, s.released))
            .collect()
    }

    /// The episodes known so far.
    pub fn episodes(&self) -> u32 {
        self.shape().iter().sum()
    }

    /// Every season dated, each in a later year than the one before: the
    /// seasons follow the broadcast years.
    pub fn by_year(&self) -> bool {
        self.count() >= 2
            && self.seasons.iter().all(|s| s.released.is_some())
            && self
                .seasons
                .windows(2)
                .all(|w| w[0].released.map(|r| r.year) < w[1].released.map(|r| r.year))
    }

    /// "One season", "3 seasons", "6 seasons, one per arc": the count
    /// always, so a service's can be checked against its app. The service
    /// a split follows is named beside it ([`SeasonSplit::label`]).
    pub fn name(&self) -> String {
        match self.count() {
            1 => "One season".to_owned(),
            n if self.arcs => format!("{n} seasons, one per arc"),
            n => format!("{n} seasons"),
        }
    }

    /// The name with the streaming service the split follows: "19 seasons
    /// · Crunchyroll" (the phone's `label`).
    pub fn label(&self) -> String {
        match &self.service {
            Some(service) => format!("{} · {service}", self.name()),
            None => self.name(),
        }
    }

    /// A season's name in this split: the arc's or the service's where it
    /// has one, else "Season 3".
    pub fn season_name(&self, season: u32) -> String {
        self.seasons
            .iter()
            .find(|s| s.season == season)
            .and_then(|s| s.name.clone())
            .unwrap_or_else(|| format!("Season {season}"))
    }

    /// What the seasons are: the arc names ("Hunter Exam, Heavens Arena,
    /// …") or a service's season names, "148 episodes", "By year: 62, 74
    /// and 12 episodes", "28 and 10 episodes, one more coming". Never a
    /// source's name (the phone's `detail`).
    pub fn detail(&self) -> String {
        if self.named() {
            let names: Vec<String> = self
                .seasons
                .iter()
                .map(|s| self.season_name(s.season))
                .collect();
            return names.join(", ");
        }
        let counts = self.shape();
        let coming = self.count() - counts.len();
        if counts.is_empty() {
            return if coming == 1 {
                "Episode count not known yet".to_owned()
            } else {
                "Episode counts not known yet".to_owned()
            };
        }
        let counts: Vec<String> = counts.iter().map(u32::to_string).collect();
        let mut text = format!("{} episodes", listed(&counts));
        match coming {
            0 => {}
            1 => text.push_str(", one more coming"),
            n => text.push_str(&format!(", {n} more coming")),
        }
        if self.by_year() {
            format!("By year: {text}")
        } else {
            text
        }
    }

    /// How much of the show an episode group covers when it covers less
    /// than the show has: its episodes and those of the list it is
    /// measured against, the TMDB show's own seasons (the list a group's
    /// episodes are taken from), else the regular list among `splits`.
    /// `None` for a regular list, for a group with every episode and
    /// while either count is unknown. One Punch Man's "Sagas" group has
    /// 24 of the show's 37 episodes: its third arc is empty and season 3
    /// is missing, so an entry kept in it never gets a new season
    /// (owner's decision, 2026-12-05; the phone's same rule).
    pub fn covers(&self, splits: &[SeasonSplit]) -> Option<(u32, u32)> {
        if !self.ids.iter().all(|id| id.starts_with(TMDB_GROUP_PREFIX)) {
            return None;
        }
        let whole = splits
            .iter()
            .find(|s| s.has(TMDB_SEASONS))
            .or_else(|| SeasonSplit::regular_of(splits))?;
        let (have, of) = (self.episodes(), whole.episodes());
        (have > 0 && have < of).then_some((have, of))
    }

    /// "Covers 24 of 37 episodes", for a group that covers fewer episodes
    /// than the show has ([`SeasonSplit::covers`]).
    pub fn covers_line(&self, splits: &[SeasonSplit]) -> Option<String> {
        let (have, of) = self.covers(splits)?;
        Some(format!("Covers {have} of {of} episodes"))
    }

    /// The splits as the picker lists them: fewest seasons first, the
    /// sources' order among equals (the phone's `SplitSheet.ordered`).
    pub fn ordered(splits: &[SeasonSplit]) -> Vec<&SeasonSplit> {
        let mut listed: Vec<&SeasonSplit> = splits.iter().collect();
        listed.sort_by_key(|s| s.count());
        listed
    }

    /// An entry's `seasons` moved into this split, nothing marked lost
    /// (the phone's `seasonsFrom`): each season takes the status of the
    /// seasons of `current` (the split they are in now) its episodes
    /// overlap, counted from episode 1 over the whole show (one status as
    /// it is; several as a show's status combines them), and keeps a
    /// "new" mark one of them had; with no `current` to count by, the
    /// status of the season with its number. A season with nothing to
    /// take has no status. Manual marks are dropped: the seasons are the
    /// split's now.
    pub fn seasons_from(
        &self,
        seasons: &[Season],
        current: Option<&SeasonSplit>,
        today: Date,
    ) -> Vec<Season> {
        let old = current.map(|c| ranges(&c.seasons));
        let new = ranges(&self.seasons);
        self.seasons
            .iter()
            .map(|span| {
                let overlapped: Vec<&Season> = match &old {
                    None => seasons.iter().filter(|s| s.season == span.season).collect(),
                    Some(old) => {
                        let range = new.iter().find(|(n, _)| *n == span.season).map(|r| r.1);
                        seasons
                            .iter()
                            .filter(|s| {
                                range.is_some_and(|range| {
                                    old.iter()
                                        .any(|(n, o)| *n == s.season && overlaps(range, *o))
                                })
                            })
                            .collect()
                    }
                };
                // Only the statuses count, as on the phone: the seasons
                // they came from are not dated here, and marked manual
                // none of them reads as announced.
                let with_status: Vec<Season> = overlapped
                    .iter()
                    .filter(|s| s.status.is_some())
                    .map(|s| Season {
                        status: s.status,
                        manual: Some(true),
                        ..season(s.season, None)
                    })
                    .collect();
                let status =
                    (!with_status.is_empty()).then(|| Season::show_status(&with_status, today));
                let fresh = overlapped.iter().any(|s| s.fresh == Some(true));
                Season {
                    status,
                    fresh: (fresh && status.is_none()).then_some(true),
                    ..season(span.season, span.released)
                }
            })
            .collect()
    }

    /// `splits`, those that split alike folded into one, in the order
    /// given: the first of them stands and takes the others' ids, the
    /// arc names of an arcs split among them, a service among them, and
    /// the long mark.
    pub fn distinct(splits: Vec<SeasonSplit>) -> Vec<SeasonSplit> {
        let mut out: Vec<SeasonSplit> = Vec::new();
        for split in splits {
            let Some(kept) = out.iter_mut().find(|o| o.same_as(&split)) else {
                out.push(split);
                continue;
            };
            if !kept.named() && split.named() {
                for (j, s) in kept.seasons.iter_mut().enumerate() {
                    if let Some(name) = split.seasons.get(j).and_then(|o| o.name.clone()) {
                        s.name = Some(name);
                    }
                }
            }
            for id in split.ids {
                if !kept.ids.contains(&id) {
                    kept.ids.push(id);
                }
            }
            kept.arcs = kept.arcs || split.arcs;
            kept.service = kept.service.take().or(split.service);
            kept.long = kept.long || split.long;
        }
        out
    }

    /// The split Libri picks on its own (the phone's `automatic`; owner's
    /// decision, 2026-11-04): the regular list, AniList's chain with its
    /// parts folded for an anime, else the TMDB show's own seasons;
    /// except for a long run, which takes one season per arc when the
    /// sources have one, the coarsest of several. A group that covers
    /// fewer episodes than the show has ([`SeasonSplit::covers`]) is
    /// never picked: an entry in it would get no new season. The first
    /// of `splits` when there is no regular list.
    pub fn automatic(splits: &[SeasonSplit]) -> Option<&SeasonSplit> {
        let regular = SeasonSplit::regular_of(splits);
        if regular.is_some_and(|r| r.long) {
            let mut arcs: Option<&SeasonSplit> = None;
            for s in splits {
                if s.arcs
                    && s.covers(splits).is_none()
                    && arcs.is_none_or(|a| s.count() < a.count())
                {
                    arcs = Some(s);
                }
            }
            if arcs.is_some() {
                return arcs;
            }
        }
        regular.or(splits.first())
    }

    /// The splits kept for a show: the automatic one and the first others
    /// in the sources' order, [`MAX_LISTED`] at most (TMDB's users make
    /// many groups for a long show; the phone's `shortlist`, what its
    /// sheet lists and what it tells an old entry's split among).
    pub fn shortlist(splits: Vec<SeasonSplit>) -> Vec<SeasonSplit> {
        if splits.len() <= MAX_LISTED {
            return splits;
        }
        let auto = SeasonSplit::automatic(&splits).cloned();
        let mut listed: Vec<SeasonSplit> = auto.iter().cloned().collect();
        for s in splits {
            if listed.len() >= MAX_LISTED {
                break;
            }
            if Some(&s) != auto.as_ref() {
                listed.push(s);
            }
        }
        listed
    }

    /// Whether this split, as stored, is stale for an entry in it whose
    /// `seasons` these are: it lists a season beyond their highest that
    /// is already out on `today` (the phone's `staleFor`).
    pub fn stale_for(&self, seasons: &[Season], today: Date) -> bool {
        let highest = seasons.last().map_or(0, |s| s.season);
        self.seasons
            .iter()
            .any(|s| s.season > highest && s.released.is_some_and(|r| r.is_released_on(today)))
    }

    /// The split as `season_splits.json` keeps it (the phone's shape).
    pub fn to_json(&self) -> Value {
        let mut value = json!({
            "ids": self.ids,
            "arcs": self.arcs,
            "long": self.long,
            "seasons": self.seasons.iter().map(|s| {
                let mut span = json!({
                    "season": s.season,
                    "episodes": s.episodes,
                    "released": s.released.map(|r| r.to_string()),
                });
                if let Some(name) = &s.name {
                    span["name"] = json!(name);
                }
                span
            }).collect::<Vec<_>>(),
        });
        if let Some(service) = &self.service {
            value["service"] = json!(service);
        }
        value
    }

    pub fn from_json(value: &Value) -> Option<SeasonSplit> {
        let ids: Vec<String> = value["ids"]
            .as_array()?
            .iter()
            .filter_map(|id| id.as_str().map(str::to_owned))
            .collect();
        if ids.is_empty() {
            return None;
        }
        Some(SeasonSplit {
            ids,
            arcs: value["arcs"] == Value::Bool(true),
            service: str_at(value, "service").map(str::to_owned),
            long: value["long"] == Value::Bool(true),
            seasons: objects_at(value, "seasons")
                .filter_map(|s| {
                    Some(SeasonSpan {
                        season: u32::try_from(int_at(s, "season")?).ok()?,
                        name: str_at(s, "name").map(str::to_owned),
                        episodes: int_at(s, "episodes").and_then(|n| u32::try_from(n).ok()),
                        released: str_at(s, "released").and_then(Released::parse),
                    })
                })
                .collect(),
        })
    }

    /// The regular list among `splits`: AniList's chain, else the TMDB
    /// show's own seasons.
    pub fn regular_of(splits: &[SeasonSplit]) -> Option<&SeasonSplit> {
        [ANILIST, TMDB_SEASONS]
            .into_iter()
            .find_map(|id| splits.iter().find(|s| s.has(id)))
    }

    /// Whether an entry's `seasons` can be this split's: every season out
    /// that is not set by hand is numbered in it and dated as it dates
    /// it, as far as both dates go (a season dated "1990" agrees with
    /// "1990-04-08"). A season not out yet is not held against it, and a
    /// season of the split beyond them is one the source added since.
    pub fn fits(&self, seasons: &[Season], today: Date) -> bool {
        seasons.iter().all(|s| {
            if s.manual == Some(true) || s.is_ahead(seasons, today) {
                return true;
            }
            self.seasons
                .iter()
                .rev()
                .find(|span| span.season == s.season)
                .is_some_and(|span| agree(s.released, span.released))
        })
    }

    /// How many dated seasons this split has beyond `seasons`' highest:
    /// one only announced says nothing about which split they are in.
    pub fn beyond(&self, seasons: &[Season]) -> usize {
        let highest = seasons.last().map_or(0, |s| s.season);
        self.seasons
            .iter()
            .filter(|s| s.season > highest && s.released.is_some())
            .count()
    }

    /// Of `splits`, the one an entry's `seasons` are in, told by their
    /// shape (an entry from before `seasons_from`): the one that fits
    /// with the fewest seasons beyond them, the first of equals.
    pub fn fitting<'a>(
        splits: &'a [SeasonSplit],
        seasons: &[Season],
        today: Date,
    ) -> Option<&'a SeasonSplit> {
        let mut best: Option<&SeasonSplit> = None;
        for s in splits {
            if s.fits(seasons, today) && best.is_none_or(|b| s.beyond(seasons) < b.beyond(seasons))
            {
                best = Some(s);
            }
        }
        best
    }
}

fn season(number: u32, released: Option<Released>) -> Season {
    Season {
        season: number,
        released,
        status: None,
        fresh: None,
        manual: None,
    }
}

/// Whether two dates agree as far as both go; an unknown date agrees
/// with any.
fn agree(a: Option<Released>, b: Option<Released>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return true;
    };
    if a.year != b.year {
        return false;
    }
    if let (Some(x), Some(y)) = (a.month, b.month)
        && x != y
    {
        return false;
    }
    match (a.day, b.day) {
        (Some(x), Some(y)) => x == y,
        _ => true,
    }
}

/// The seasons of a lookup's list that belong in the library: every
/// numbered season, in number order, without status or marks (the phone's
/// `Season.listable`). One without a date is an announced season (the
/// sources leave out those that are not), but for the split `from` a TMDB
/// episode group, which a user made and which announces nothing: there it
/// needs a dated one after it.
pub fn listable(fetched: &[Season], from: Option<&str>) -> Vec<Season> {
    let group = from.is_some_and(|id| id.starts_with(TMDB_GROUP_PREFIX));
    let dated = fetched.iter().filter(|s| s.released.is_some());
    let last = dated.map(|s| s.season).max().unwrap_or(0);
    let mut seasons: Vec<Season> = fetched
        .iter()
        .filter(|s| s.season > 0 && (s.released.is_some() || !group || s.season < last))
        .map(|s| season(s.season, s.released))
        .collect();
    seasons.sort_by_key(|s| s.season);
    seasons
}

/// Whether every season of an entry is set by hand: no source touches
/// them (the phone's `seasonsByHand`).
pub fn by_hand(seasons: &[Season]) -> bool {
    !seasons.is_empty() && seasons.iter().all(|s| s.manual == Some(true))
}

/// A show's seasons as the split they are in has them now.
#[derive(Debug, Clone, PartialEq)]
pub struct InSplit {
    pub seasons: Vec<Season>,
    /// The split's id to write with a show's first seasons; `None` when
    /// the show has seasons already (its `seasons_from` stays as it is).
    pub from: Option<String>,
    /// Whether the split is the provider's own list, the only one the
    /// later parts of a season are numbered in.
    pub own: bool,
    /// The split's id when it was worked out from the seasons' shape (an
    /// entry with seasons and no `seasons_from`): what the next change to
    /// the entry writes as its `seasons_from`, so the guess is made once.
    pub found: Option<String>,
}

/// The seasons of `show` as the split its seasons are in has them now
/// (the phone's `_inSplit`, rule for rule). `regular` is the provider's
/// own list, read already.
///
/// - `seasons_from` names the split: that split's seasons, or `None`
///   when the provider no longer has it (nothing learned).
/// - No seasons yet: the split Libri picks on its own among every split
///   the sources offer, its id to be written with the seasons; the
///   provider's own list when there are none.
/// - Seasons from before splits: the provider's own list when it fits
///   them; for an anime that fits with seasons beyond them, the other
///   regular list (the TMDB show's) is asked for first, in case it fits
///   exactly (adding AniList's seasons would re-split them by stealth);
///   when the own list does not fit at all, the split among every one
///   the sources offer that fits best, else `None` and the show is left
///   alone.
pub fn in_split(
    source: &dyn Source,
    show: &Entry,
    regular: &ShowSeasons,
    today: Date,
) -> Reply<Option<InSplit>> {
    let Some(id) = show.source.as_deref() else {
        return Ok(None);
    };
    let anime = show.media == MediaType::Anime;
    let tmdb = show.tmdb.as_deref();
    let existing = show.season_list();
    let is_own = |s: &SeasonSplit| s.ids.iter().any(|id| source.is_own_split(Some(id)));
    let seasons_of = |s: &SeasonSplit| {
        if is_own(s) {
            regular.seasons.clone()
        } else {
            s.to_seasons()
        }
    };
    let own_list = |from: Option<String>| InSplit {
        seasons: regular.seasons.clone(),
        from,
        own: true,
        found: None,
    };
    // The own list, told by the seasons' shape.
    let own_found = || InSplit {
        found: regular_split_of(id).map(str::to_owned),
        ..own_list(None)
    };

    if let Some(from) = show.seasons_from.as_deref() {
        if source.is_own_split(Some(from)) {
            return Ok(Some(own_list(None)));
        }
        return Ok(source.split_seasons(id, from, tmdb)?.map(|split| InSplit {
            seasons: split.seasons,
            from: None,
            own: false,
            found: None,
        }));
    }
    let splits = || -> Reply<Vec<SeasonSplit>> {
        Ok(SeasonSplit::distinct(
            source.season_splits(id, tmdb)?.unwrap_or_default(),
        ))
    };

    if existing.is_empty() {
        let all = splits()?;
        return Ok(Some(match SeasonSplit::automatic(&all) {
            None => own_list(None),
            Some(auto) => InSplit {
                seasons: seasons_of(auto),
                from: Some(auto.id().to_owned()),
                own: is_own(auto),
                found: None,
            },
        }));
    }
    let own = SeasonSplit::new(
        "own",
        listable(&regular.seasons, None)
            .iter()
            .map(|s| SeasonSpan::new(s.season, None, s.released))
            .collect(),
    );
    let fits_own = own.fits(existing, today);
    // A show has one regular list, TMDB's: nothing else could fit it
    // exactly, so the groups are not read for it.
    if fits_own && (!anime || own.beyond(existing) == 0) {
        return Ok(Some(own_found()));
    }
    let all = splits()?;
    if fits_own {
        let other = all.iter().find(|s| {
            !is_own(s)
                && s.ids.iter().any(|id| SeasonSplit::is_regular(id))
                && s.fits(existing, today)
                && s.beyond(existing) == 0
        });
        return Ok(Some(match other {
            Some(s) => InSplit {
                seasons: s.to_seasons(),
                from: None,
                own: false,
                found: Some(s.id().to_owned()),
            },
            None => own_found(),
        }));
    }
    Ok(
        SeasonSplit::fitting(&all, existing, today).map(|fit| InSplit {
            seasons: seasons_of(fit),
            from: None,
            own: is_own(fit),
            found: Some(if is_own(fit) {
                regular_split_of(id).unwrap_or(fit.id()).to_owned()
            } else {
                fit.id().to_owned()
            }),
        }),
    )
}

/// The seasons a new entry gets from a pick, and the split they are in
/// (the phone's form: the lookup's own list, then the split Libri picks
/// on its own once the splits are read). `own` is the provider's own
/// split with its long mark and `seasons` that list's seasons; only a
/// long run can be picked another split (its arcs), so `all`, every
/// split the sources offer, is asked for a long run alone. A provider
/// that cannot answer leaves the own list.
pub fn for_new_entry(
    own: &SeasonSplit,
    seasons: Vec<Season>,
    all: impl FnOnce() -> Reply<Option<Vec<SeasonSplit>>>,
) -> (Vec<Season>, String) {
    if own.long
        && let Ok(Some(found)) = all()
    {
        let splits = SeasonSplit::distinct(found);
        if let Some(auto) = SeasonSplit::automatic(&splits)
            && !auto.has(own.id())
        {
            return (auto.to_seasons(), auto.id().to_owned());
        }
    }
    (seasons, own.id().to_owned())
}

/// The split an entry's seasons are in among `splits`: the one its
/// `seasons_from` names, else, for an entry from before splits or whose
/// split is gone, the one its seasons' shape fits; `None` for seasons set
/// by hand, or when none fits (the phone's `SeasonSplitService.current`).
pub fn current<'a>(
    entry: &Entry,
    splits: &'a [SeasonSplit],
    today: Date,
) -> Option<&'a SeasonSplit> {
    let seasons = entry.season_list();
    if by_hand(seasons) {
        return None;
    }
    if let Some(from) = entry.seasons_from.as_deref()
        && let Some(split) = splits.iter().find(|s| s.has(from))
    {
        return Some(split);
    }
    SeasonSplit::fitting(splits, seasons, today)
}

/// Whether the stored `splits` are stale for `entry`: the split its
/// `seasons_from` names lists a season out beyond the entry's. Seasons
/// set by hand, or an entry without a split, are never stale.
pub fn is_stale(entry: &Entry, splits: &[SeasonSplit], today: Date) -> bool {
    let seasons = entry.season_list();
    let Some(from) = entry.seasons_from.as_deref().filter(|_| !by_hand(seasons)) else {
        return false;
    };
    splits
        .iter()
        .find(|s| s.has(from))
        .is_some_and(|split| split.stale_for(seasons, today))
}

/// The splits kept for a show, with when they were read: the phone's
/// `season_splits.json`, by the show's lookup id and its TMDB show.
fn stored(stores: &Stores, key: &str) -> Option<(Vec<SeasonSplit>, Timestamp)> {
    let json = stores.top("season_splits.json")?.read()?;
    if int_at(&json, "version") != Some(STORE_VERSION) {
        return None;
    }
    let kept = json.get(key)?;
    let fetched = Timestamp::parse(str_at(kept, "fetched")?)?;
    let splits = objects_at(kept, "splits")
        .filter_map(SeasonSplit::from_json)
        .collect();
    Some((splits, fetched))
}

fn store(stores: &Stores, key: &str, splits: &[SeasonSplit], now: Timestamp) {
    let Some(file) = stores.top("season_splits.json") else {
        return;
    };
    let mut json = file
        .read()
        .filter(|json| int_at(json, "version") == Some(STORE_VERSION))
        .unwrap_or_else(|| json!({}));
    json["version"] = json!(STORE_VERSION);
    json[key] = json!({
        "fetched": now.to_rfc3339(),
        "splits": splits.iter().map(SeasonSplit::to_json).collect::<Vec<_>>(),
    });
    let _ = file.write(&json);
}

/// The splits of the show `id` for `entry`, distinct and shortlisted, in
/// the sources' order: the stored ones while they are younger than a week
/// and not stale for the entry, else read and stored; the stored ones,
/// however old, when the lookup cannot answer (the phone's
/// `SeasonSplitService.load`). `None` with nothing stored and no answer.
pub fn load(
    source: &dyn Source,
    stores: &Stores,
    id: &str,
    entry: &Entry,
    now: Timestamp,
) -> Option<Vec<SeasonSplit>> {
    let tmdb = entry.tmdb.as_deref();
    let key = format!("{id}|{}", tmdb.unwrap_or_default());
    let kept = stored(stores, &key);
    if let Some((splits, fetched)) = &kept
        && now.0 - fetched.0 < KEEP
        && !is_stale(entry, splits, now.local_date())
    {
        return Some(splits.clone());
    }
    let kept = kept.map(|(splits, _)| splits);
    if !source.is_configured() {
        return kept;
    }
    match source.season_splits(id, tmdb) {
        Ok(Some(found)) => {
            let splits = SeasonSplit::shortlist(SeasonSplit::distinct(found));
            store(stores, &key, &splits, now);
            Some(splits)
        }
        _ => kept,
    }
}

/// The split a season's episodes are read in, as the lookup takes it:
/// the entry's `seasons_from`, else the one its seasons' shape fits among
/// the show's splits ([`load`]); `None` for the provider's own split, for
/// seasons set by hand and when nothing says (the phone's `currentId` and
/// `_splitOf`). The episodes of the own split are kept under the show's
/// id alone.
pub fn of_episodes(
    source: &dyn Source,
    stores: &Stores,
    id: &str,
    entry: &Entry,
    now: Timestamp,
) -> Option<String> {
    episodes_split(source, stores, id, entry, now).from
}

/// The split a season's episodes are read in ([`of_episodes`]), and the
/// split's id when it was worked out from the seasons' shape, for the
/// next change to the entry to write as its `seasons_from`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EpisodeSplit {
    pub from: Option<String>,
    pub found: Option<String>,
}

pub fn episodes_split(
    source: &dyn Source,
    stores: &Stores,
    id: &str,
    entry: &Entry,
    now: Timestamp,
) -> EpisodeSplit {
    let seasons = entry.season_list();
    let mut found = None;
    let from = match entry.seasons_from.as_deref() {
        Some(from) => from.to_owned(),
        None if by_hand(seasons) => return EpisodeSplit::default(),
        None => {
            let split = load(source, stores, id, entry, now);
            let split = split.and_then(|splits| {
                current(entry, &splits, now.local_date()).map(|s| s.id().to_owned())
            });
            let Some(split) = split else {
                return EpisodeSplit::default();
            };
            found = (!seasons.is_empty()).then(|| split.clone());
            split
        }
    };
    EpisodeSplit {
        from: (!source.is_own_split(Some(&from))).then_some(from),
        found,
    }
}

/// The id a season's episodes are kept under: the show's id, with the
/// split after it when the season is not in the provider's own (the
/// phone's `EpisodeStore.keyFor`).
pub fn episodes_key(show_source: &str, from: Option<&str>) -> String {
    match from {
        Some(from) => format!("{show_source}|{from}"),
        None => show_source.to_owned(),
    }
}

/// A source that answers a show's seasons and splits from a script, and
/// notes what it was asked, for the tests of the split rules and of the
/// daily check.
#[cfg(test)]
pub mod scripted {
    use std::sync::Mutex;

    use super::*;
    use crate::lookup::{ComingSeasonPart, Hits, Match};
    use crate::model::EntryKind;

    pub struct Scripted {
        /// The provider's own split: "anilist" or "tmdb:seasons".
        pub own: &'static str,
        /// The provider's own list.
        pub seasons: Vec<Season>,
        /// Every split the sources offer, the own one among them.
        pub splits: Vec<SeasonSplit>,
        pub parts: Vec<ComingSeasonPart>,
        pub calls: Mutex<Vec<String>>,
    }

    impl Scripted {
        pub fn new(own: &'static str, seasons: Vec<Season>, splits: Vec<SeasonSplit>) -> Scripted {
            Scripted {
                own,
                seasons,
                splits,
                parts: Vec::new(),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn note(&self, what: String) {
            self.calls.lock().unwrap().push(what);
        }

        /// What was asked since the last call, in order.
        pub fn asked(&self) -> Vec<String> {
            std::mem::take(&mut self.calls.lock().unwrap())
        }
    }

    impl Source for Scripted {
        fn id(&self) -> &'static str {
            if self.own == ANILIST {
                "anilist"
            } else {
                "tmdb"
            }
        }
        fn name(&self) -> &'static str {
            "Scripted"
        }
        fn types(&self) -> &'static [MediaType] {
            &[MediaType::Shows, MediaType::Anime]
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
        fn seasons(&self, _source: &str) -> Reply<Option<ShowSeasons>> {
            self.note("seasons".into());
            Ok(Some(ShowSeasons {
                seasons: self.seasons.clone(),
                canceled: false,
                kind: (self.own == ANILIST).then_some(EntryKind::Series),
            }))
        }
        fn season_splits(&self, _: &str, _: Option<&str>) -> Reply<Option<Vec<SeasonSplit>>> {
            self.note("splits".into());
            Ok(Some(self.splits.clone()))
        }
        fn split_seasons(
            &self,
            _: &str,
            from: &str,
            _: Option<&str>,
        ) -> Reply<Option<ShowSeasons>> {
            self.note(format!("split:{from}"));
            Ok(self
                .splits
                .iter()
                .find(|s| s.has(from))
                .map(|s| ShowSeasons {
                    seasons: s.to_seasons(),
                    canceled: false,
                    kind: None,
                }))
        }
        fn season_parts(&self, _: &str, _: Date) -> Reply<Vec<ComingSeasonPart>> {
            self.note("parts".into());
            Ok(self.parts.clone())
        }
        fn is_own_split(&self, from: Option<&str>) -> bool {
            from.is_none_or(|from| from == self.own)
        }
    }

    pub fn season(number: u32, date: &str) -> Season {
        super::season(number, Released::parse(date))
    }

    pub fn span(number: u32, episodes: Option<u32>, date: &str) -> SeasonSpan {
        SeasonSpan::new(number, episodes, Released::parse(date))
    }

    /// Frieren as AniList splits it (the phone's `season_check_test.dart`,
    /// "splits"): two seasons and an announced third.
    pub fn frieren_chain() -> Vec<Season> {
        vec![
            season(1, "2023-09-29"),
            season(2, "2026-01-16"),
            season(3, "2027-10"),
        ]
    }

    pub fn anilist_split() -> SeasonSplit {
        SeasonSplit::new(
            ANILIST,
            vec![
                span(1, Some(28), "2023-09-29"),
                span(2, Some(10), "2026-01-16"),
                span(3, None, "2027-10"),
            ],
        )
    }

    /// And as its TMDB show does: one season of 38.
    pub fn tmdb_split() -> SeasonSplit {
        SeasonSplit::new(TMDB_SEASONS, vec![span(1, Some(38), "2023-09-29")])
    }

    pub fn arcs_split() -> SeasonSplit {
        let arc = |number, name: &str, episodes, date| SeasonSpan {
            name: Some(name.to_owned()),
            ..span(number, Some(episodes), date)
        };
        SeasonSplit {
            arcs: true,
            ..SeasonSplit::new(
                "tmdb:group:arcs",
                vec![
                    arc(1, "Journey", 20, "2023-09-29"),
                    arc(2, "Exam", 18, "2024-01-05"),
                ],
            )
        }
    }

    pub const FRIEREN: &str = "anime/frieren-beyond-journeys-end-2023";

    /// The fixture's Frieren linked to AniList, with these seasons, all
    /// Done, in the split `from`.
    pub fn frieren(seasons: &[Season], from: Option<&str>) -> Entry {
        let library = crate::model::codec::decode(crate::fixtures::LIBRARY_JSON).unwrap();
        let entry = library.entry(FRIEREN).unwrap().clone();
        let seasons: Vec<Season> = seasons
            .iter()
            .map(|s| Season {
                status: Some(crate::model::EntryStatus::Done),
                ..s.clone()
            })
            .collect();
        Entry {
            source: Some("anilist:154587".into()),
            seasons_from: from.map(str::to_owned),
            seasons: (!seasons.is_empty()).then_some(seasons),
            ..entry
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn released(text: &str) -> Option<Released> {
        Released::parse(text)
    }

    fn span(season: u32, episodes: u32, date: &str) -> SeasonSpan {
        SeasonSpan::new(season, Some(episodes), released(date))
    }

    fn arc(season: u32, name: &str, episodes: u32, date: &str) -> SeasonSpan {
        SeasonSpan {
            name: Some(name.to_owned()),
            ..span(season, episodes, date)
        }
    }

    fn with_id(split: &SeasonSplit, id: &str) -> SeasonSplit {
        SeasonSplit {
            ids: vec![id.to_owned()],
            ..split.clone()
        }
    }

    fn done(season: u32, date: &str) -> Season {
        Season {
            status: Some(crate::model::EntryStatus::Done),
            ..super::season(season, released(date))
        }
    }

    fn today() -> Date {
        Date::parse("2026-11-03").unwrap()
    }

    // Hunter x Hunter as its sources split it (the phone's
    // `season_split_test.dart`): AniList's one entry of 148, TMDB's three
    // seasons, a production group split alike, a story-arc group of six,
    // and an "absolute" group of one long season.
    fn one() -> SeasonSplit {
        SeasonSplit::new(ANILIST, vec![span(1, 148, "2011-10-02")])
    }

    fn three() -> SeasonSplit {
        SeasonSplit::new(
            TMDB_SEASONS,
            vec![
                span(1, 62, "2011-10-02"),
                span(2, 74, "2012-12-15"),
                span(3, 12, "2014-07-07"),
            ],
        )
    }

    fn production() -> SeasonSplit {
        SeasonSplit::new(
            "tmdb:group:prod",
            vec![
                span(1, 62, "2011-10-02"),
                span(2, 74, "2013-01-20"),
                span(3, 12, "2014-07-08"),
            ],
        )
    }

    fn arcs() -> SeasonSplit {
        SeasonSplit {
            arcs: true,
            ..SeasonSplit::new(
                "tmdb:group:arcs",
                vec![
                    arc(1, "Hunter Exam", 26, "2011-10-02"),
                    arc(2, "Heavens Arena", 12, "2012-04-15"),
                    arc(3, "Phantom Troupe", 20, "2012-07-15"),
                    arc(4, "Greed Island", 17, "2012-12-16"),
                    arc(5, "Chimera Ant", 61, "2013-04-21"),
                    arc(6, "Election", 12, "2014-07-08"),
                ],
            )
        }
    }

    fn absolute() -> SeasonSplit {
        SeasonSplit::new("tmdb:group:abs", vec![span(1, 148, "2011-10-02")])
    }

    fn more_arcs() -> SeasonSplit {
        SeasonSplit {
            arcs: true,
            ..SeasonSplit::new(
                "tmdb:group:nine",
                (1..=9)
                    .map(|n| SeasonSpan::new(n, Some(10), None))
                    .collect(),
            )
        }
    }

    fn ids(splits: &[SeasonSplit]) -> Vec<&str> {
        splits.iter().map(SeasonSplit::id).collect()
    }

    #[test]
    fn splits_alike_are_one_with_every_id_the_first_standing() {
        let splits = SeasonSplit::distinct(vec![one(), three(), production(), arcs(), absolute()]);
        assert_eq!(ids(&splits), [ANILIST, TMDB_SEASONS, "tmdb:group:arcs"]);
        assert_eq!(splits[0].ids, [ANILIST, "tmdb:group:abs"]);
        assert_eq!(splits[1].ids, [TMDB_SEASONS, "tmdb:group:prod"]);
        // The first's dates stand.
        assert_eq!(splits[1].seasons[1].released, released("2012-12-15"));
        assert!(splits[1].has("tmdb:group:prod"));
    }

    #[test]
    fn an_arcs_split_alike_to_a_plain_one_names_its_seasons() {
        let plain = SeasonSplit::new(
            "tmdb:group:plain",
            vec![
                SeasonSpan::new(1, Some(5), None),
                SeasonSpan::new(2, Some(7), None),
                SeasonSpan::new(3, None, None),
            ],
        );
        let named = SeasonSplit {
            arcs: true,
            ..SeasonSplit::new(
                "tmdb:group:named",
                vec![arc(1, "A", 5, ""), arc(2, "B", 7, "")],
            )
        };
        let folded = SeasonSplit::distinct(vec![plain, named]);
        let [folded] = folded.as_slice() else {
            panic!("one split: {folded:?}");
        };
        assert!(folded.arcs);
        assert_eq!(folded.ids, ["tmdb:group:plain", "tmdb:group:named"]);
        let names: Vec<Option<&str>> = folded.seasons.iter().map(|s| s.name.as_deref()).collect();
        assert_eq!(names, [Some("A"), Some("B"), None]);
        // The announced third season is kept.
        assert_eq!(folded.count(), 3);
    }

    #[test]
    fn a_service_carries_to_a_plain_split_that_stands_first() {
        let netflix = SeasonSplit {
            service: Some("Netflix".into()),
            ..SeasonSplit::new(
                "tmdb:group:nf",
                vec![arc(1, "East Blue", 61, ""), arc(2, "Alabasta", 82, "")],
            )
        };
        let plain = SeasonSplit::new("tmdb:group:plain", vec![span(1, 61, ""), span(2, 82, "")]);
        let folded = SeasonSplit::distinct(vec![plain, netflix]);
        assert_eq!(folded.len(), 1);
        assert_eq!(folded[0].service.as_deref(), Some("Netflix"));
        assert_eq!(folded[0].seasons[0].name.as_deref(), Some("East Blue"));
    }

    #[test]
    fn a_shape_unknown_yet_tells_by_the_count_alone() {
        let a = SeasonSplit::new("a", vec![SeasonSpan::new(1, None, None)]);
        let b = SeasonSplit::new(
            "b",
            vec![
                SeasonSpan::new(1, None, None),
                SeasonSpan::new(2, None, None),
            ],
        );
        assert_eq!(SeasonSplit::distinct(vec![a.clone(), b]).len(), 2);
        assert_eq!(
            SeasonSplit::distinct(vec![a.clone(), with_id(&a, "c")]).len(),
            1
        );
    }

    #[test]
    fn a_long_run_takes_the_coarsest_arcs_split() {
        let long = SeasonSplit {
            long: true,
            ..one()
        };
        let splits = [long, three(), more_arcs(), arcs()];
        assert_eq!(SeasonSplit::automatic(&splits), Some(&arcs()));
        // Among the arcs splits alone: no regular list, the first stands.
        let splits = [more_arcs(), arcs()];
        assert_eq!(SeasonSplit::automatic(&splits), Some(&more_arcs()));
    }

    /// One Punch Man on 2026-12-06: TMDB's "Sagas" group has 24 of the
    /// show's 37 episodes (its third arc is empty), and "Chronological
    /// Order" has the specials too.
    #[test]
    fn a_group_with_fewer_episodes_than_the_show_says_so_and_is_never_automatic() {
        let chain = SeasonSplit::new(
            ANILIST,
            vec![
                span(1, 12, "2015-10-05"),
                span(2, 12, "2019-04-10"),
                span(3, 12, "2025-10-12"),
            ],
        );
        let seasons = SeasonSplit::new(
            TMDB_SEASONS,
            vec![
                span(1, 12, "2015-10-05"),
                span(2, 12, "2019-04-10"),
                span(3, 13, "2025-10-12"),
            ],
        );
        let sagas = SeasonSplit {
            arcs: true,
            ..SeasonSplit::new(
                "tmdb:group:sagas",
                vec![
                    arc(1, "Introduction", 4, "2015-10-05"),
                    arc(2, "Hero Association", 20, "2015-11-02"),
                ],
            )
        };
        let chronological = SeasonSplit::new(
            "tmdb:group:chronological",
            vec![span(1, 19, "2015-10-05"), span(2, 19, "2019-04-03")],
        );
        let splits = [
            chain.clone(),
            seasons.clone(),
            sagas.clone(),
            chronological.clone(),
        ];
        // Measured against the TMDB show's own seasons, the list a
        // group's episodes are taken from.
        assert_eq!(sagas.covers(&splits), Some((24, 37)));
        assert_eq!(
            sagas.covers_line(&splits).as_deref(),
            Some("Covers 24 of 37 episodes")
        );
        // A group with every episode and more, and the regular lists
        // themselves, are whole.
        assert_eq!(chronological.covers(&splits), None);
        assert_eq!(chain.covers(&splits), None);
        assert_eq!(seasons.covers(&splits), None);
        // Without the TMDB list, against the regular one; with neither,
        // or while a count is unknown, nothing is said.
        assert_eq!(
            sagas.covers(&[chain.clone(), sagas.clone()]),
            Some((24, 36))
        );
        assert_eq!(sagas.covers(std::slice::from_ref(&sagas)), None);
        let unknown = SeasonSplit::new(TMDB_SEASONS, vec![SeasonSpan::new(1, None, None)]);
        assert_eq!(sagas.covers(&[unknown, sagas.clone()]), None);
        // A long run never takes such a group on its own: the coarsest
        // arcs split that is whole, else the regular list.
        let long = SeasonSplit {
            long: true,
            ..one()
        };
        let auto = |splits: &[SeasonSplit]| SeasonSplit::automatic(splits).cloned();
        assert_eq!(
            more_arcs().covers(&[long.clone(), more_arcs()]),
            Some((90, 148))
        );
        assert_eq!(auto(&[long.clone(), more_arcs()]), Some(long.clone()));
        assert_eq!(auto(&[long.clone(), more_arcs(), arcs()]), Some(arcs()));
        let short = SeasonSplit {
            arcs: true,
            ..SeasonSplit::new(
                "tmdb:group:two",
                vec![arc(1, "Hunter Exam", 26, "2011-10-02")],
            )
        };
        assert_eq!(auto(&[long.clone(), short, arcs()]), Some(arcs()));
    }

    #[test]
    fn else_the_regular_list_the_chains_before_tmdbs_arcs_or_not() {
        let auto = |splits: &[SeasonSplit]| SeasonSplit::automatic(splits).cloned();
        assert_eq!(auto(&[one(), three(), more_arcs(), arcs()]), Some(one()));
        assert_eq!(auto(&[three(), one(), arcs()]), Some(one()));
        assert_eq!(auto(&[three(), arcs()]), Some(three()));
        assert_eq!(auto(&[three(), absolute()]), Some(three()));
    }

    #[test]
    fn a_long_run_without_arcs_keeps_its_regular_list() {
        let long = SeasonSplit {
            long: true,
            ..one()
        };
        let auto = |splits: &[SeasonSplit]| SeasonSplit::automatic(splits).cloned();
        assert_eq!(auto(&[long.clone(), three()]), Some(long.clone()));
        assert_eq!(auto(std::slice::from_ref(&long)), Some(long));
        assert_eq!(auto(&[]), None);
    }

    #[test]
    fn the_split_that_fits_with_the_fewest_seasons_beyond() {
        let seasons = [done(1, "2011-10-02"), done(2, "2012-12-15")];
        let splits = [one(), three(), arcs()];
        assert_eq!(
            SeasonSplit::fitting(&splits, &seasons, today()),
            Some(&three())
        );
        // One season of 148 fits the plain list's first too, and the
        // arcs': the exact fit wins.
        let splits = [three(), arcs(), one()];
        assert_eq!(
            SeasonSplit::fitting(&splits, &seasons[..1], today()),
            Some(&one())
        );
    }

    #[test]
    fn a_season_out_and_dated_otherwise_does_not_fit() {
        let first = done(1, "2011-10-02");
        let moved = [first.clone(), done(2, "2013-01-20")];
        assert!(!three().fits(&moved, today()));
        assert!(production().fits(&moved, today()));
        // A manual season, or one not out yet, is not held against a
        // split.
        let by_hand = Season {
            manual: Some(true),
            ..super::season(2, released("2027"))
        };
        assert!(three().fits(&[first.clone(), by_hand], today()));
        assert!(three().fits(&[first, super::season(2, released("2027"))], today()));
        // Nor is one only announced; one that was started is out.
        assert!(three().fits(&[super::season(7, None)], today()));
        let started = Season {
            status: Some(crate::model::EntryStatus::Done),
            ..super::season(7, None)
        };
        assert!(!three().fits(&[started], today()));
        // A season dated by its year alone agrees with the full date.
        assert!(three().fits(&[done(1, "2011"), done(2, "2012-12")], today()));
    }

    #[test]
    fn the_regular_split_is_the_lookups_own() {
        assert_eq!(regular_split_of("anilist:154587"), Some(ANILIST));
        assert_eq!(regular_split_of("tmdb:tv:95396"), Some(TMDB_SEASONS));
        assert_eq!(regular_split_of("tmdb:movie:603"), None);
    }

    #[test]
    fn a_new_entry_takes_the_arcs_of_a_long_run_and_the_own_list_otherwise() {
        let chain = one();
        let own = chain.to_seasons();
        // A seasonal anime: the splits are not even asked for.
        let (seasons, from) =
            for_new_entry(&chain, own.clone(), || panic!("not asked for a short run"));
        assert_eq!((seasons, from.as_str()), (own.clone(), ANILIST));
        // A long run: the coarsest arcs split.
        let long = SeasonSplit {
            long: true,
            ..one()
        };
        let all = || Ok(Some(vec![long.clone(), three(), more_arcs(), arcs()]));
        let (seasons, from) = for_new_entry(&long, own.clone(), all);
        assert_eq!(from, "tmdb:group:arcs");
        assert_eq!(seasons, arcs().to_seasons());
        // Without arcs, or without an answer: the own list.
        let all = || Ok(Some(vec![long.clone(), three()]));
        assert_eq!(for_new_entry(&long, own.clone(), all).1, ANILIST);
        let failed = || Err(crate::lookup::Failure::other("offline"));
        assert_eq!(
            for_new_entry(&long, own.clone(), failed),
            (own, ANILIST.into())
        );
    }

    // The phone's season check cases ("splits (section 10c)"), on what
    // its `_inSplit` answers.

    use super::scripted::{
        Scripted, anilist_split, arcs_split, frieren, frieren_chain, tmdb_split,
    };

    fn check_day() -> Date {
        Date::parse("2026-10-18").unwrap()
    }

    fn read(source: &Scripted, show: &Entry) -> Option<InSplit> {
        let regular = source.seasons("").unwrap().unwrap();
        source.asked();
        in_split(source, show, &regular, check_day()).unwrap()
    }

    fn numbers(found: &InSplit) -> Vec<u32> {
        found.seasons.iter().map(|s| s.season).collect()
    }

    #[test]
    fn seasons_still_split_as_the_tmdb_shows_are_left_so() {
        let source = Scripted::new(
            ANILIST,
            frieren_chain(),
            vec![anilist_split(), tmdb_split()],
        );
        let entry = frieren(&frieren_chain()[..1], None);
        let found = read(&source, &entry).unwrap();
        // AniList's season 2 would re-split it by stealth: the TMDB
        // show's one season stands, and nothing is beyond it.
        assert_eq!(numbers(&found), [1]);
        assert!(!found.own, "no part is numbered in this split");
        assert_eq!(found.from, None);
        assert_eq!(source.asked(), ["splits"]);
    }

    #[test]
    fn seasons_in_the_chains_split_get_its_new_seasons() {
        let source = Scripted::new(
            ANILIST,
            frieren_chain(),
            vec![anilist_split(), tmdb_split()],
        );
        let entry = frieren(&frieren_chain()[..2], None);
        let found = read(&source, &entry).unwrap();
        assert_eq!(numbers(&found), [1, 2, 3]);
        assert!(found.own);
        assert_eq!(found.from, None, "the entry's split is not rewritten");
        // With `seasons_from` saying so, nothing else is asked.
        let named = frieren(&frieren_chain()[..2], Some(ANILIST));
        assert_eq!(numbers(&read(&source, &named).unwrap()), [1, 2, 3]);
        assert!(source.asked().is_empty());
    }

    #[test]
    fn a_chosen_split_is_read_as_such_and_updated_within() {
        let source = Scripted::new(
            ANILIST,
            frieren_chain(),
            vec![anilist_split(), tmdb_split(), arcs_split()],
        );
        let entry = frieren(&frieren_chain()[..1], Some("tmdb:group:arcs"));
        let found = read(&source, &entry).unwrap();
        assert_eq!(found.seasons, arcs_split().to_seasons());
        assert!(!found.own);
        assert_eq!(source.asked(), ["split:tmdb:group:arcs"]);
        // The chosen split gone from the source: nothing learned.
        let gone = frieren(&frieren_chain()[..1], Some("tmdb:group:gone"));
        assert_eq!(read(&source, &gone), None);
    }

    #[test]
    fn a_long_run_without_seasons_gets_the_arcs_split_libri_picks() {
        let long = SeasonSplit {
            long: true,
            ..SeasonSplit::new(ANILIST, vec![span(1, 148, "2023-09-29")])
        };
        let source = Scripted::new(
            ANILIST,
            frieren_chain(),
            vec![long, tmdb_split(), arcs_split()],
        );
        let found = read(&source, &frieren(&[], None)).unwrap();
        assert_eq!(found.from.as_deref(), Some("tmdb:group:arcs"));
        assert_eq!(found.seasons, arcs_split().to_seasons());
        assert!(!found.own);
    }

    #[test]
    fn a_seasonal_anime_without_seasons_gets_the_chains_split_arcs_or_not() {
        let source = Scripted::new(
            ANILIST,
            frieren_chain(),
            vec![anilist_split(), tmdb_split(), arcs_split()],
        );
        let found = read(&source, &frieren(&[], None)).unwrap();
        assert_eq!(found.from.as_deref(), Some(ANILIST));
        assert_eq!(found.seasons, frieren_chain());
        assert!(found.own);
    }

    #[test]
    fn a_show_fitting_its_own_list_never_has_its_groups_read() {
        let list = vec![
            scripted::season(1, "2022-02-18"),
            scripted::season(2, "2025-01-17"),
            scripted::season(3, "2027"),
        ];
        let source = Scripted::new(TMDB_SEASONS, list.clone(), Vec::new());
        let show = Entry {
            media: MediaType::Shows,
            source: Some("tmdb:tv:95396".into()),
            ..frieren(&list[..2], None)
        };
        let found = read(&source, &show).unwrap();
        assert_eq!(numbers(&found), [1, 2, 3]);
        assert!(source.asked().is_empty());
    }

    #[test]
    fn seasons_no_list_of_the_providers_fits_are_looked_for_among_every_split() {
        // Kept in the arcs split from before `seasons_from`: season 2 is
        // out and dated as the arcs date it, not as the chain does.
        let source = Scripted::new(
            ANILIST,
            frieren_chain(),
            vec![anilist_split(), tmdb_split(), arcs_split()],
        );
        let in_arcs = arcs_split().to_seasons();
        let found = read(&source, &frieren(&in_arcs, None)).unwrap();
        assert_eq!(found.seasons, in_arcs);
        assert!(!found.own);
        // In no split at all: the show is left alone.
        let odd = [
            scripted::season(1, "2019-01-01"),
            scripted::season(2, "2020-01-01"),
        ];
        assert_eq!(read(&source, &frieren(&odd, None)), None);
    }

    #[test]
    fn seasons_all_set_by_hand_are_by_hand() {
        let manual = Season {
            manual: Some(true),
            ..scripted::season(1, "2023")
        };
        assert!(by_hand(std::slice::from_ref(&manual)));
        assert!(!by_hand(&[manual, scripted::season(2, "2026")]));
        assert!(!by_hand(&[]));
    }

    /// The phone's `EpisodeService`: the episodes are read in the split
    /// the entry's seasons are in, kept under the show's id for the
    /// provider's own and under the id with the split for another.
    #[test]
    fn the_episodes_are_read_in_the_split_the_seasons_are_in() {
        let dir = crate::storage::TempDir::new("splits");
        let stores = Stores::at(Some(dir.0.clone()));
        let now = Timestamp::now();
        let id = "anilist:154587";
        let source = Scripted::new(
            ANILIST,
            frieren_chain(),
            vec![anilist_split(), tmdb_split(), arcs_split()],
        );
        let of = |entry: &Entry| of_episodes(&source, &stores, id, entry, now);
        // Named by the entry: nothing is read for it.
        assert_eq!(of(&frieren(&frieren_chain()[..2], Some(ANILIST))), None);
        let arcs = frieren(&arcs_split().to_seasons(), Some("tmdb:group:arcs"));
        assert_eq!(of(&arcs).as_deref(), Some("tmdb:group:arcs"));
        assert!(source.asked().is_empty());
        // From before splits: told by the seasons' shape among the
        // show's splits, read once and kept.
        let chained = frieren(&frieren_chain()[..2], None);
        assert_eq!(of(&chained), None, "AniList's own");
        assert_eq!(source.asked(), ["splits"]);
        let in_tmdb = frieren(&frieren_chain()[..1], None);
        // One season fits the chain and TMDB's list; the fewest beyond
        // them wins, as on the phone: TMDB's one season.
        assert_eq!(of(&in_tmdb).as_deref(), Some(TMDB_SEASONS));
        assert!(source.asked().is_empty(), "the stored splits serve");
        // Seasons set by hand have no split.
        let manual = Season {
            manual: Some(true),
            ..scripted::season(1, "2023")
        };
        assert_eq!(of(&frieren(&[manual], None)), None);
        assert_eq!(episodes_key(id, None), id);
        assert_eq!(
            episodes_key(id, Some("tmdb:group:arcs")),
            "anilist:154587|tmdb:group:arcs"
        );
        // The stored splits read back as they were written.
        let key = format!("{id}|");
        let (kept, _) = stored(&stores, &key).unwrap();
        assert_eq!(kept, [anilist_split(), tmdb_split(), arcs_split()]);
    }

    #[test]
    fn stored_splits_are_stale_once_their_split_lists_a_season_out_beyond_the_entrys() {
        let splits = [anilist_split(), tmdb_split()];
        let today = Date::parse("2026-10-18").unwrap();
        // Season 2 is out and the entry lacks it: read again.
        let behind = frieren(&frieren_chain()[..1], Some(ANILIST));
        assert!(is_stale(&behind, &splits, today));
        // An announced season beyond them is not held against it, nor is
        // a split the entry does not name.
        assert!(!is_stale(
            &frieren(&frieren_chain()[..2], Some(ANILIST)),
            &splits,
            today
        ));
        assert!(!is_stale(
            &frieren(&frieren_chain()[..1], None),
            &splits,
            today
        ));
    }

    #[test]
    fn a_split_is_named_by_its_count_and_described_by_its_shape() {
        assert_eq!(
            (one().label(), one().detail()),
            ("One season".into(), "148 episodes".into())
        );
        assert_eq!(three().label(), "3 seasons");
        assert_eq!(three().detail(), "By year: 62, 74 and 12 episodes");
        assert_eq!(arcs().label(), "6 seasons, one per arc");
        assert!(arcs().detail().starts_with("Hunter Exam, Heavens Arena, "));
        let service = SeasonSplit {
            service: Some("Crunchyroll".into()),
            ..three()
        };
        assert_eq!(service.label(), "3 seasons · Crunchyroll");
        // A season announced with no count yet, in the same year.
        let coming = SeasonSplit::new(
            "anilist",
            vec![
                span(1, 28, "2023-09-29"),
                span(2, 10, "2026-01-16"),
                SeasonSpan::new(3, None, released("2026-10")),
            ],
        );
        assert_eq!(coming.detail(), "28 and 10 episodes, one more coming");
        let unknown = SeasonSplit::new("anilist", vec![SeasonSpan::new(1, None, None)]);
        assert_eq!(unknown.detail(), "Episode count not known yet");
    }

    #[test]
    fn a_resplit_carries_the_statuses_over_by_episode_range() {
        let status = |season: &Season| season.status;
        // Three seasons by year (62, 74, 12): two done, the third under
        // way.
        let mut seasons = vec![
            done(1, "2011-10-02"),
            done(2, "2013-01-06"),
            done(3, "2014-07-08"),
        ];
        seasons[2].status = Some(crate::model::EntryStatus::InProgress);
        seasons[2].manual = Some(true);
        // Into one season: Done and In progress give In progress, and the
        // manual mark is dropped.
        let moved = one().seasons_from(&seasons, Some(&three()), today());
        assert_eq!(moved.len(), 1);
        assert_eq!(
            status(&moved[0]),
            Some(crate::model::EntryStatus::InProgress)
        );
        assert_eq!(moved[0].manual, None);
        // Into the arcs: every arc within the first two seasons is Done,
        // the last one In progress; each dated as the split dates it.
        let arcs = arcs();
        let moved = arcs.seasons_from(&seasons, Some(&three()), today());
        assert_eq!(moved.len(), arcs.count());
        assert_eq!(status(&moved[0]), Some(crate::model::EntryStatus::Done));
        assert_eq!(
            status(moved.last().unwrap()),
            Some(crate::model::EntryStatus::InProgress)
        );
        assert_eq!(moved[0].released, arcs.seasons[0].released);
        // Done and Want merged are Want: a season is not taken for an
        // announced one because its date is not looked at here.
        seasons[2].status = Some(crate::model::EntryStatus::Want);
        let moved = one().seasons_from(&seasons, Some(&three()), today());
        assert_eq!(status(&moved[0]), Some(crate::model::EntryStatus::Want));
        // With no split to count by, the status of the same number; a
        // season with nothing to take has none.
        let moved = three().seasons_from(&seasons[..1], None, today());
        let statuses: Vec<_> = moved.iter().map(status).collect();
        assert_eq!(
            statuses,
            [Some(crate::model::EntryStatus::Done), None, None]
        );
        // A "new" mark stays while the season has no status.
        let fresh = Season {
            status: None,
            fresh: Some(true),
            ..done(1, "2011-10-02")
        };
        let moved = one().seasons_from(&[fresh], Some(&three()), today());
        assert_eq!((moved[0].status, moved[0].fresh), (None, Some(true)));
    }

    #[test]
    fn episode_ranges_count_over_the_whole_show_and_stop_at_an_unknown_count() {
        let split = vec![
            span(1, 28, "2023-09-29"),
            SeasonSpan::new(2, None, None),
            span(3, 10, "2027-01-15"),
        ];
        assert_eq!(ranges(&split), [(1, (1, Some(28))), (2, (29, None))]);
    }

    #[test]
    fn the_shortlist_keeps_the_automatic_one_and_the_first_others() {
        let many: Vec<SeasonSplit> = (0..9)
            .map(|i| with_id(&three(), &format!("tmdb:group:{i}")))
            .collect();
        let long = SeasonSplit {
            long: true,
            ..one()
        };
        let mut all = many.clone();
        all.extend([long, arcs()]);
        let listed = SeasonSplit::shortlist(all);
        assert_eq!(listed.len(), MAX_LISTED);
        assert_eq!(listed[0], arcs());
        assert_eq!(listed[1..], many[..5]);
        assert_eq!(
            SeasonSplit::shortlist(vec![one(), three()]),
            [one(), three()]
        );
    }
}
