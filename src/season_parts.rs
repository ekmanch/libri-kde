//! The later parts of seasons still to come ("Season 3, Part 2"; decided
//! 2026-12-05 for parity with the phone, whose `season_parts.dart` and
//! `season_check.dart` this follows): what the daily check recorded from
//! the lookup for the anime series in the library, kept on this computer
//! in `season_parts.json` under the cache folder, in the phone's shape
//! (`{"parts": [{"entryId", "season", "part", "released"}]}`), and never
//! in `library.json`. A cleared cache means no parts until the next
//! check.
//!
//! A part is numbered by its source: AniList's chain, folded by TVDB
//! season (`lookup`'s `season_parts`), the same on both apps, so the key
//! `anime/frieren#3.2` names the same part everywhere: Not interested
//! hides the Coming soon row by it, and `just_released` lists it by it.
//!
//! A part's numbers are those of the split the entry's seasons are in,
//! never a source's own: a part is recorded only for an entry in the
//! source's own split. Episodes a source dates that the entry's split has
//! no season for (a TMDB episode group nobody keeps up, a "Part 2" of
//! AniList's on a show kept as its story arcs) are recorded with no
//! number at all (`ComingPart::new_episodes`, season and part 0, the key
//! `anime/one-punch-man#new`): Coming soon lists them as "New episodes"
//! with their date, and no season is added for them (owner's decision,
//! 2026-12-05, after One Punch Man, kept as a TMDB group of two arcs, was
//! offered and given AniList's "season 5"; the phone's `ComingPart`).
//!
//! The lookup lists a part only until it is out. One that came out in the
//! last month stays recorded, for Just released; Coming soon lists only
//! what is still ahead.

use std::path::Path;

use serde_json::{Value, json};

use crate::lookup::ComingSeasonPart;
use crate::lookup::store::JsonFile;
use crate::model::{Date, Library, Released, Season};
use crate::shared;

/// One later part of a season of an entry in the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComingPart {
    pub entry_id: String,
    pub season: u32,
    pub part: u32,
    pub released: Released,
}

impl ComingPart {
    /// Episodes on their way that the entry's split has no season for.
    pub fn new_episodes(entry_id: &str, released: Released) -> ComingPart {
        ComingPart {
            entry_id: entry_id.to_owned(),
            season: 0,
            part: 0,
            released,
        }
    }

    /// Whether these are new episodes with no place in the entry's split:
    /// no season of the show is theirs.
    pub fn is_unplaced(&self) -> bool {
        self.season == 0
    }

    /// The key Not interested hides the row by and `just_released` lists
    /// the part by: the season's key with the part after a dot,
    /// `anime/frieren#3.2`; `anime/one-punch-man#new` for new episodes
    /// with no place in the split.
    pub fn key(&self) -> String {
        shared::part_key(&self.entry_id, Some(self.season), Some(self.part))
    }

    /// "Season 3, Part 2".
    pub fn label(&self) -> String {
        label(self.season, self.part)
    }

    fn to_json(&self) -> Value {
        json!({
            "entryId": self.entry_id,
            "season": self.season,
            "part": self.part,
            "released": self.released.to_string(),
        })
    }

    fn from_json(json: &Value) -> Option<ComingPart> {
        let number = |key: &str| u32::try_from(json[key].as_u64()?).ok();
        Some(ComingPart {
            entry_id: json["entryId"].as_str()?.to_owned(),
            season: number("season")?,
            part: number("part")?,
            released: Released::parse(json["released"].as_str()?)?,
        })
    }
}

/// What a "New episodes" row is called.
pub const NEW_EPISODES: &str = "New episodes";

/// "Season 3, Part 2"; "New episodes" for season 0, episodes the entry's
/// split has no season for.
pub fn label(season: u32, part: u32) -> String {
    if season == 0 {
        return NEW_EPISODES.to_owned();
    }
    format!("Season {season}, Part {part}")
}

/// Whether two sources' dates are the same release: two exact days within
/// a week of each other (the sources differ by a time zone, or by a
/// premiere and its broadcast), else agreeing as far as both go (the
/// phone's `SeasonCheck.sameRelease`).
pub fn same_release(a: Released, b: Released) -> bool {
    if a.day.is_some() && b.day.is_some() {
        return a.available_from().days_until(b.available_from()).abs() <= 7;
    }
    a.year == b.year
        && match (a.month, b.month) {
            (Some(x), Some(y)) => x == y,
            _ => true,
        }
}

/// The episodes on their way that a show's split has no season for, for a
/// show in a split that is not its provider's own (the phone's
/// `SeasonCheck._newEpisodes`): the earliest season of the provider's own
/// list (`own`) or later part of one (`parts`) that is dated, not out,
/// and dated unlike every season still to come of the split (`split`) and
/// of the show (`existing`). A source's number never leaves here. `None`
/// when the split places everything.
pub fn unplaced(
    entry_id: &str,
    own: &[Season],
    parts: &[ComingSeasonPart],
    split: &[Season],
    existing: &[Season],
    today: Date,
) -> Option<ComingPart> {
    let ahead = |released: &Released| !released.is_released_on(today);
    let seasons = |list: &[Season]| -> Vec<Released> {
        let dates = list.iter().filter(|s| s.season > 0);
        dates.filter_map(|s| s.released).filter(ahead).collect()
    };
    let mut placed = seasons(split);
    placed.extend(seasons(existing));
    let mut found = seasons(own);
    found.extend(parts.iter().map(|p| p.released).filter(ahead));
    found
        .into_iter()
        .filter(|date| !placed.iter().any(|p| same_release(*date, *p)))
        .min_by_key(|date| date.available_from())
        .map(|released| ComingPart::new_episodes(entry_id, released))
}

fn file(cache: &Path) -> JsonFile {
    JsonFile(cache.join("season_parts.json"))
}

/// The parts recorded under `cache`; an unreadable one is left out, and
/// the next check writes it again.
pub fn read(cache: Option<&Path>) -> Vec<ComingPart> {
    let Some(json) = cache.and_then(|dir| file(dir).read()) else {
        return Vec::new();
    };
    let parts = json["parts"].as_array();
    let parts = parts.into_iter().flatten();
    parts.filter_map(ComingPart::from_json).collect()
}

pub fn write(cache: &Path, parts: &[ComingPart]) {
    let parts: Vec<Value> = parts.iter().map(ComingPart::to_json).collect();
    if let Err(error) = file(cache).write(&json!({"parts": parts})) {
        eprintln!("libri: season_parts.json was not written: {error}");
    }
}

/// `parts` without those of entries no longer in `library`.
pub fn of_library(parts: &[ComingPart], library: &Library) -> Vec<ComingPart> {
    let kept = parts.iter();
    let kept = kept.filter(|part| library.entry(&part.entry_id).is_some());
    kept.cloned().collect()
}

/// The parts of the show `entry_id` after a check that `found` these
/// still to come: the recorded ones (`before`) that came out with an
/// exact date in the month up to `today` and are no longer listed, then
/// the found ones (the phone's `SeasonCheck.run`).
pub fn after_check(
    entry_id: &str,
    before: &[ComingPart],
    found: &[ComingSeasonPart],
    today: Date,
) -> Vec<ComingPart> {
    let oldest = shared::month_before(today);
    let listed = |part: &ComingPart| {
        let mut found = found.iter();
        found.any(|f| f.season == part.season && f.part == part.part)
    };
    let out = before.iter().filter(|part| {
        part.released.day.is_some()
            && part.released.is_released_on(today)
            && part.released.available_from() >= oldest
            && !listed(part)
    });
    let found = found.iter().map(|f| ComingPart {
        entry_id: entry_id.to_owned(),
        season: f.season,
        part: f.part,
        released: f.released,
    });
    out.cloned().chain(found).collect()
}

/// `parts` with those of the show `entry_id` replaced by `mine`, the
/// others where they were.
pub fn replaced(parts: &[ComingPart], entry_id: &str, mine: Vec<ComingPart>) -> Vec<ComingPart> {
    let others = parts.iter().filter(|part| part.entry_id != entry_id);
    others.cloned().chain(mine).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::TempDir;

    fn part(season: u32, part: u32, released: &str) -> ComingPart {
        ComingPart {
            entry_id: "anime/frieren".into(),
            season,
            part,
            released: Released::parse(released).unwrap(),
        }
    }

    fn found(season: u32, part: u32, released: &str) -> ComingSeasonPart {
        ComingSeasonPart {
            season,
            part,
            released: Released::parse(released).unwrap(),
        }
    }

    #[test]
    fn the_file_is_the_phones_and_the_key_is_the_not_interested_key() {
        let dir = TempDir::new("season-parts");
        assert!(read(Some(&dir.0)).is_empty(), "a cleared cache");
        let parts = vec![part(3, 2, "2026-12-03"), part(4, 2, "2027-03")];
        write(&dir.0, &parts);
        assert_eq!(read(Some(&dir.0)), parts);
        let text = std::fs::read_to_string(dir.0.join("season_parts.json")).unwrap();
        let json: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            json["parts"][0],
            json!({"entryId": "anime/frieren", "season": 3, "part": 2, "released": "2026-12-03"})
        );
        assert_eq!(parts[0].key(), "anime/frieren#3.2");
        assert_eq!(parts[0].label(), "Season 3, Part 2");
    }

    fn season(number: u32, released: &str) -> Season {
        Season {
            season: number,
            released: Released::parse(released),
            status: None,
            fresh: None,
            manual: None,
        }
    }

    /// One Punch Man kept as a TMDB group of two story arcs while AniList
    /// dates a "Season 3 Part 2": what the split has no season for is
    /// "New episodes" with the date, never a numbered season or part.
    #[test]
    fn what_the_split_has_no_season_for_is_new_episodes_without_a_number() {
        let today = Date::parse("2026-12-05").unwrap();
        let id = "anime/one-punch-man-2015";
        let chain = [
            season(1, "2015-10-05"),
            season(2, "2019-04-10"),
            season(3, "2025-10-12"),
        ];
        let arcs = [season(1, "2015-10-05"), season(2, "2015-11-02")];
        let part = [found(3, 2, "2027-01-09")];
        // No season of the split is dated so: new episodes.
        let episodes = unplaced(id, &chain, &part, &arcs, &arcs, today).unwrap();
        assert!(episodes.is_unplaced());
        assert_eq!((episodes.season, episodes.part), (0, 0));
        assert_eq!(episodes.released, Released::parse("2027-01-09").unwrap());
        assert_eq!(episodes.key(), "anime/one-punch-man-2015#new");
        assert_eq!(episodes.label(), "New episodes");
        // It reads back from the file as it was written.
        let dir = TempDir::new("season-parts-new");
        write(&dir.0, std::slice::from_ref(&episodes));
        assert_eq!(read(Some(&dir.0)), [episodes]);
        // It fits the split: a season of the split still to come is dated
        // as the source dates it (a day apart, another time zone), so it
        // is that season and nothing is left over.
        let listed = [arcs[0].clone(), arcs[1].clone(), season(3, "2027-01-10")];
        assert_eq!(unplaced(id, &chain, &part, &listed, &arcs, today), None);
        // The show has a season coming on that date already (written in
        // another numbering by an older build): not listed twice.
        let stray = [arcs[0].clone(), arcs[1].clone(), season(5, "2027-01-09")];
        assert_eq!(unplaced(id, &chain, &part, &arcs, &stray, today), None);
        // An announced season of the source's own list counts as a part
        // does, and the earliest unplaced date is the one recorded.
        let mut longer = chain.to_vec();
        longer.push(season(4, "2028"));
        let episodes = unplaced(id, &longer, &part, &arcs, &arcs, today).unwrap();
        assert_eq!(episodes.released, Released::parse("2027-01-09").unwrap());
        let later = unplaced(id, &longer, &[], &arcs, &arcs, today).unwrap();
        assert_eq!(later.released, Released::parse("2028").unwrap());
        // What is out already is nobody's new episodes.
        assert_eq!(unplaced(id, &chain, &[], &arcs, &arcs, today), None);
    }

    #[test]
    fn two_sources_dates_are_one_release_within_a_week_or_as_far_as_both_go() {
        let date = |text: &str| Released::parse(text).unwrap();
        let day = date("2027-01-10");
        assert!(same_release(day, date("2027-01-09")));
        assert!(same_release(day, date("2027-01-17")));
        assert!(!same_release(day, date("2027-01-18")));
        assert!(same_release(day, date("2027-01")));
        assert!(same_release(day, date("2027")));
        assert!(!same_release(day, date("2027-02")));
    }

    #[test]
    fn a_part_that_came_out_stays_recorded_for_a_month() {
        let today = Date::parse("2026-12-05").unwrap();
        let before = [
            // Out two days ago, and no longer listed: kept.
            part(3, 2, "2026-12-03"),
            // Out more than a month ago: dropped.
            part(2, 2, "2026-11-04"),
            // Only a month, never exact: dropped once it is not listed.
            part(1, 2, "2026-11"),
            // Still to come, and listed with a new date.
            part(3, 3, "2027-02"),
        ];
        let after = after_check(
            "anime/frieren",
            &before,
            &[found(3, 3, "2027-03-01")],
            today,
        );
        assert_eq!(after, [part(3, 2, "2026-12-03"), part(3, 3, "2027-03-01")]);
        // A part still ahead that the lookup no longer lists is gone.
        let after = after_check("anime/frieren", &before, &[], today);
        assert_eq!(after, [part(3, 2, "2026-12-03")]);
    }
}
