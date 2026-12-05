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
//! The lookup lists a part only until it is out. One that came out in the
//! last month stays recorded, for Just released; Coming soon lists only
//! what is still ahead.

use std::path::Path;

use serde_json::{Value, json};

use crate::lookup::ComingSeasonPart;
use crate::lookup::store::JsonFile;
use crate::model::{Date, Library, Released};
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
    /// The key Not interested hides the row by and `just_released` lists
    /// the part by: the season's key with the part after a dot,
    /// `anime/frieren#3.2`.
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

/// "Season 3, Part 2".
pub fn label(season: u32, part: u32) -> String {
    format!("Season {season}, Part {part}")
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
