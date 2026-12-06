//! The real providers answering from answers recorded off them, for the
//! tests that run a whole check as it ran on a given day: AniList's
//! chain query, ARM's rows and TMDB's show, group list and groups, kept
//! in one file under `assets/fixtures/`. AniList's and ARM's answers are
//! whole; TMDB's are cut to the keys the lookups read (no overviews,
//! stills or votes). The sources are the real ones (`AniList`, `Tmdb`),
//! so the walk, the folding and the splits are theirs; only the answers
//! are canned (`http::Replay`), and a request that was not recorded
//! fails.

use std::sync::Arc;

use serde_json::{Value, json};

use super::http::Replay;
use super::{Service, Source, anilist::AniList, tmdb::Tmdb};

/// One Punch Man on 2026-12-06: "One Punch Man 3 Part 2" is on AniList
/// for 2027-01-09 and ARM has no TVDB season for it yet; TMDB show 63926
/// has 37 episodes in three seasons, and its "Sagas" group 24 of them.
pub const ONE_PUNCH_MAN: &str = include_str!("../../assets/fixtures/one_punch_man.json");

/// TMDB and AniList (with ARM) answering from `recorded`.
pub fn service(recorded: &str) -> Service {
    let recorded: Value = serde_json::from_str(recorded).expect("the recording is JSON");
    let replay: Replay = Arc::new(move |url, body| answer(&recorded, url, body));
    let tmdb = Arc::new(Tmdb::replaying(replay.clone()));
    let sources: Vec<Arc<dyn Source>> = vec![
        tmdb.clone(),
        Arc::new(AniList::replaying(Some(tmdb), replay)),
    ];
    Service::with(sources, true)
}

/// The recorded answer to a request: AniList's chain query by the id
/// asked (its other queries were not recorded), ARM's row by the id in
/// the address, TMDB's by the path.
fn answer(recorded: &Value, url: &str, body: Option<&str>) -> Option<Value> {
    if url.starts_with("https://graphql.anilist.co") {
        let body: Value = serde_json::from_str(body?).ok()?;
        if !body["query"].as_str()?.contains("relations") {
            return None;
        }
        let id = body["variables"]["id"].as_i64()?;
        let media = recorded["anilist"].get(id.to_string())?;
        return Some(json!({"data": {"Media": media}}));
    }
    if let Some(query) = url.strip_prefix("https://arm.haglund.dev/api/v2/ids?") {
        let id = query.split('&').find_map(|pair| pair.strip_prefix("id="))?;
        return recorded["arm"].get(id).cloned();
    }
    let path = url.strip_prefix("https://api.themoviedb.org/3/")?;
    recorded["tmdb"].get(path.split('?').next()?).cloned()
}
