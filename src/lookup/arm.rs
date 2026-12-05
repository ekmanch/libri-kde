//! ARM (arm.haglund.dev), the community map between the anime databases
//! (the phone's `arm_ids.dart`; its DESIGN.md section 10c): one request
//! per AniList id answers which TVDB show and, for a seasonal anime,
//! which TVDB season the entry is. That is what folds a "Part 2" into
//! its season (`AniList::season_groups`), so both apps number the later
//! parts of a season alike. No key. A row is kept in `anime_arm.json`
//! under the cache folder: one with a TVDB show for good, a miss for two
//! weeks.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};

use super::Reply;
use super::http::{Http, int_at, str_at, url};
use super::store::JsonFile;
use crate::clock::Timestamp;

const API: &str = "https://arm.haglund.dev/api/v2/ids";
/// How long a row without a TVDB show stands before ARM is asked again.
const RETRY_AFTER: i64 = 14 * 86_400;

/// What ARM knows of an AniList entry: the TVDB show and the TVDB season
/// it is; no season for a long run that is one TVDB season list of its
/// own (Hunter x Hunter), nothing at all when ARM has no row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ArmRow {
    pub tvdb: Option<i64>,
    pub tvdb_season: Option<i64>,
}

impl ArmRow {
    /// ARM's answer as a row; `null` (no row) is the empty one.
    pub fn parse(json: &Value) -> ArmRow {
        ArmRow {
            tvdb: int_at(json, "thetvdb"),
            tvdb_season: int_at(json, "thetvdb-season"),
        }
    }
}

pub struct Arm {
    http: Http,
    file: Option<JsonFile>,
    rows: Mutex<HashMap<i64, (ArmRow, Timestamp)>>,
}

impl Arm {
    pub fn new(cache: Option<&std::path::Path>) -> Arm {
        Arm {
            http: Http::new(Duration::from_millis(500)),
            file: cache.map(|dir| JsonFile(dir.join("anime_arm.json"))),
            rows: Mutex::new(HashMap::new()),
        }
    }

    fn stored(&self, id: i64) -> Option<(ArmRow, Timestamp)> {
        let mut rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(row) = rows.get(&id) {
            return Some(*row);
        }
        let json = self.file.as_ref()?.read()?;
        let kept = json.get(id.to_string())?;
        let checked = Timestamp::parse(str_at(kept, "checked")?)?;
        let row = ArmRow {
            tvdb: int_at(kept, "tvdb"),
            tvdb_season: int_at(kept, "tvdb_season"),
        };
        rows.insert(id, (row, checked));
        Some((row, checked))
    }

    fn keep(&self, id: i64, row: ArmRow, now: Timestamp) {
        if let Some(file) = &self.file {
            let mut json = file
                .read()
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({}));
            json[id.to_string()] = json!({
                "tvdb": row.tvdb,
                "tvdb_season": row.tvdb_season,
                "checked": now.to_rfc3339(),
            });
            let _ = file.write(&json);
        }
        let mut rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        rows.insert(id, (row, now));
    }

    /// ARM's row for the AniList entry `id`, from the store when it was
    /// answered before, else asked now. An entry ARM does not know (it
    /// answers `null`, or 404) is the empty row.
    pub fn row(&self, id: i64) -> Reply<ArmRow> {
        let now = Timestamp::now();
        if let Some((row, checked)) = self.stored(id)
            && (row.tvdb.is_some() || now.0 - checked.0 < RETRY_AFTER)
        {
            return Ok(row);
        }
        let id_text = id.to_string();
        let address = url(API, &[("source", "anilist"), ("id", &id_text)]);
        let response = self.http.get(&address, &[("Accept", "application/json")])?;
        self.http.check(&response, &[200, 404])?;
        let row = match response.status {
            404 => ArmRow::default(),
            _ => ArmRow::parse(&response.json()?),
        };
        self.keep(id, row, now);
        Ok(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_the_tvdb_show_and_season_and_null_is_no_row() {
        let row = json!({"themoviedb": 1429, "thetvdb": 267440, "thetvdb-season": 3});
        let row = ArmRow::parse(&row);
        assert_eq!((row.tvdb, row.tvdb_season), (Some(267440), Some(3)));
        // A long run: the show, no season.
        let long = json!({"themoviedb": 46298, "thetvdb": 252322, "thetvdb-season": null});
        assert_eq!(ArmRow::parse(&long).tvdb_season, None);
        assert_eq!(ArmRow::parse(&Value::Null), ArmRow::default());
    }
}
