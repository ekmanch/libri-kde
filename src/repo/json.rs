//! Operations as JSON, for the offline queue (`pending.json`). The `op`
//! key names the operation with the phone's name where the phone has the
//! same operation (`operation_json.dart`); the rest is the operation's
//! own fields, with the keys in alphabetical order as serde_json writes
//! a map. The queue is read by this computer alone, so an operation
//! only the desktop has (`setPlanItemDone`) and a field only it needs
//! (`today` on the season operations) are written as they are.

use serde_json::{Map, Value, json};

use crate::model::{
    Date, DiscNames, Entry, EntryStatus, Plan, PlanItem, Season, TagCategory, TagPicks, Track,
};

use super::{Operation, TrackPlace};

/// The operation as a JSON object: `op` and the fields.
pub fn encode(operation: &Operation) -> Value {
    let (name, fields) = match operation {
        Operation::AddEntry(entry) => ("addEntry", json!({ "entry": entry })),
        Operation::UpdateEntry(entry) => ("updateEntry", json!({ "entry": entry })),
        Operation::DeleteEntry { id } => ("deleteEntry", json!({ "entryId": id })),
        Operation::SetStatus { id, status } => {
            ("setStatus", json!({ "entryId": id, "status": status }))
        }
        Operation::ConnectAlbum {
            id,
            source,
            replaces,
            keep_cover,
            tracks,
        } => (
            "connectAlbum",
            json!({
                "entryId": id,
                "source": source,
                "replaces": replaces,
                "keepCover": keep_cover,
                "tracks": tracks,
            }),
        ),
        Operation::Relink {
            id,
            from,
            to,
            tracks,
        } => (
            "relink",
            json!({"entryId": id, "from": from, "to": to, "tracks": tracks}),
        ),
        Operation::SetRating { id, rating } => {
            ("setRating", json!({ "entryId": id, "rating": rating }))
        }
        Operation::SetTags {
            id,
            tags,
            tag_categories,
        } => (
            "setTags",
            json!({ "entryId": id, "tags": tags, "tagCategories": tag_categories }),
        ),
        Operation::SetNote { id, note } => ("setNote", json!({ "entryId": id, "note": note })),
        Operation::SetPlanItemDone { plan, entry, done } => (
            "setPlanItemDone",
            json!({ "planId": plan, "entryId": entry, "done": done }),
        ),
        Operation::AddPlan(plan) => ("addPlan", json!({ "plan": plan })),
        Operation::UpdatePlan(plan) => ("updatePlan", json!({ "plan": plan })),
        Operation::SetPlanStarted { plan, started } => (
            "setPlanStarted",
            json!({ "planId": plan, "started": started }),
        ),
        Operation::SetPlanFinished { plan, finished } => (
            "setPlanFinished",
            json!({ "planId": plan, "finished": finished }),
        ),
        Operation::DeletePlan { id } => ("deletePlan", json!({ "planId": id })),
        Operation::CreateTag { name, categories } => {
            ("addTag", json!({ "name": name, "categories": categories }))
        }
        Operation::SetTagCategories { name, categories } => (
            "setTagCategories",
            json!({ "name": name, "categories": categories }),
        ),
        Operation::SetPlanItem { plan, item } => {
            ("setPlanItem", json!({ "planId": plan, "item": item }))
        }
        Operation::RemovePlanItem { plan, entry } => (
            "removePlanItem",
            json!({ "planId": plan, "entryId": entry }),
        ),
        Operation::RestorePlanItem { plan, item, after } => (
            "restorePlanItem",
            json!({ "planId": plan, "item": item, "afterEntryId": after }),
        ),
        Operation::SetTrackRating {
            album,
            title,
            track_id,
            place,
            rating: Some(rating),
        } => {
            // The phone's track: the id only when there is one.
            let mut track = json!({ "rating": rating, "title": title });
            if let Some(track_id) = track_id {
                track["id"] = json!(track_id);
            }
            let mut value = json!({ "entryId": album, "track": track });
            place_to_json(place, &mut value);
            ("rateTrack", value)
        }
        Operation::SetTrackRating {
            album,
            title,
            track_id,
            place,
            rating: None,
        } => {
            let mut value = json!({ "entryId": album, "trackId": track_id, "title": title });
            place_to_json(place, &mut value);
            ("clearTrackRating", value)
        }
        Operation::SetTracks {
            album,
            tracks,
            disc_names,
        } => {
            let mut value = json!({ "entryId": album, "tracks": tracks });
            if !disc_names.is_empty() {
                value["discNames"] = json!(disc_names);
            }
            ("setTracks", value)
        }
        Operation::SetSeasonStatus {
            id,
            season,
            status,
            today,
        } => (
            "setSeasonStatus",
            json!({ "entryId": id, "season": season, "status": status, "today": today }),
        ),
        Operation::MarkSeasonsDone { id, before, today } => (
            "markSeasonsDone",
            json!({ "entryId": id, "before": before, "today": today }),
        ),
        Operation::SetSeasons { id, seasons, today } => (
            "setSeasons",
            json!({ "entryId": id, "seasons": seasons, "today": today }),
        ),
        Operation::AddSeasons {
            id,
            seasons,
            from,
            today,
        } => (
            "addSeasons",
            json!({ "entryId": id, "seasons": seasons, "from": from, "today": today }),
        ),
        Operation::SetSeasonDates { id, dates, today } => (
            "setSeasonDates",
            json!({ "entryId": id, "dates": dates, "today": today }),
        ),
        Operation::RefreshShowStatus { id, today } => (
            "refreshShowStatus",
            json!({ "entryId": id, "today": today }),
        ),
        Operation::SetSeasonsFrom { id, from } => {
            ("setSeasonsFrom", json!({ "entryId": id, "from": from }))
        }
        Operation::RemoveSeason { id, season, today } => (
            "removeSeason",
            json!({ "entryId": id, "season": season, "today": today }),
        ),
        Operation::KeepSeason { id, season, today } => (
            "keepSeason",
            json!({ "entryId": id, "season": season, "today": today }),
        ),
        Operation::SetSeriesCover { id } => ("setSeriesCover", json!({ "entryId": id })),
    };
    let mut object = Map::new();
    object.insert("op".into(), Value::String(name.into()));
    if let Value::Object(fields) = fields {
        object.extend(fields);
    }
    Value::Object(object)
}

/// Where a rated track is, each part only when known, so a track of a
/// one-disc album without a list of its own is written as the phone's.
fn place_to_json(place: &TrackPlace, value: &mut Value) {
    if let Some(disc) = place.disc {
        value["disc"] = json!(disc);
    }
    if let Some(n) = place.n {
        value["n"] = json!(n);
    }
    if !place.others.is_empty() {
        value["discs"] = json!(place.others);
    }
}

fn place_from_json(value: &Value) -> TrackPlace {
    let number = |key: &str| value[key].as_u64().and_then(|n| u32::try_from(n).ok());
    TrackPlace {
        disc: number("disc"),
        n: number("n"),
        others: serde_json::from_value(value["discs"].clone()).unwrap_or_default(),
    }
}

/// The inverse of [`encode`]. An unknown `op` or a missing field is an
/// error that names it.
pub fn decode(value: &Value) -> Result<Operation, String> {
    let op = value["op"].as_str().ok_or_else(|| "no \"op\"".to_owned())?;
    let string = |key: &str| -> Result<String, String> {
        value[key]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("{op}: no \"{key}\""))
    };
    let number = |key: &str| -> Result<u32, String> {
        value[key]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| format!("{op}: no \"{key}\""))
    };
    fn field<T: serde::de::DeserializeOwned>(
        op: &str,
        value: &Value,
        key: &str,
    ) -> Result<T, String> {
        serde_json::from_value(value[key].clone()).map_err(|e| format!("{op}: \"{key}\": {e}"))
    }
    // The day the change was made; a queue from before the field, or a
    // hand edit, takes today.
    let today = || {
        value["today"]
            .as_str()
            .and_then(Date::parse)
            .unwrap_or_else(Date::today)
    };
    Ok(match op {
        "addEntry" => Operation::AddEntry(field::<Entry>(op, value, "entry")?),
        "updateEntry" => Operation::UpdateEntry(field::<Entry>(op, value, "entry")?),
        "deleteEntry" => Operation::DeleteEntry {
            id: string("entryId")?,
        },
        "setStatus" => Operation::SetStatus {
            id: string("entryId")?,
            status: field::<EntryStatus>(op, value, "status")?,
        },
        "connectAlbum" => Operation::ConnectAlbum {
            id: string("entryId")?,
            source: string("source")?,
            replaces: value["replaces"].as_str().map(str::to_owned),
            keep_cover: value["keepCover"].as_bool().unwrap_or(true),
            tracks: field::<Option<Vec<Track>>>(op, value, "tracks")?,
        },
        "relink" => Operation::Relink {
            id: string("entryId")?,
            from: string("from")?,
            to: value["to"].as_str().map(str::to_owned),
            tracks: field::<Option<Vec<Track>>>(op, value, "tracks")?,
        },
        // Queued by a build that still linked albums by itself (before
        // 2026-12-22) and applied to the library here by it: read, so
        // the queue around it is, and never written any more.
        "setSource" => Operation::ConnectAlbum {
            id: string("entryId")?,
            source: string("source")?,
            replaces: None,
            keep_cover: true,
            tracks: None,
        },
        "setRating" => Operation::SetRating {
            id: string("entryId")?,
            rating: field::<Option<u8>>(op, value, "rating")?,
        },
        "setTags" => Operation::SetTags {
            id: string("entryId")?,
            tags: field::<Vec<String>>(op, value, "tags")?,
            tag_categories: field::<Option<TagPicks>>(op, value, "tagCategories")?,
        },
        "setNote" => Operation::SetNote {
            id: string("entryId")?,
            note: string("note")?,
        },
        "setPlanItemDone" => Operation::SetPlanItemDone {
            plan: string("planId")?,
            entry: string("entryId")?,
            done: value["done"].as_bool().unwrap_or(false),
        },
        "addPlan" => Operation::AddPlan(field::<Plan>(op, value, "plan")?),
        "updatePlan" => Operation::UpdatePlan(field::<Plan>(op, value, "plan")?),
        "setPlanStarted" => Operation::SetPlanStarted {
            plan: string("planId")?,
            started: field::<bool>(op, value, "started")?,
        },
        "setPlanFinished" => Operation::SetPlanFinished {
            plan: string("planId")?,
            finished: field::<Option<Date>>(op, value, "finished")?,
        },
        "deletePlan" => Operation::DeletePlan {
            id: string("planId")?,
        },
        "addTag" => Operation::CreateTag {
            name: string("name")?,
            categories: field::<Vec<TagCategory>>(op, value, "categories")?,
        },
        "setTagCategories" => Operation::SetTagCategories {
            name: string("name")?,
            categories: field::<Vec<TagCategory>>(op, value, "categories")?,
        },
        "setPlanItem" => Operation::SetPlanItem {
            plan: string("planId")?,
            item: field::<PlanItem>(op, value, "item")?,
        },
        "removePlanItem" => Operation::RemovePlanItem {
            plan: string("planId")?,
            entry: string("entryId")?,
        },
        "restorePlanItem" => Operation::RestorePlanItem {
            plan: string("planId")?,
            item: field::<PlanItem>(op, value, "item")?,
            after: value["afterEntryId"].as_str().map(str::to_owned),
        },
        "rateTrack" => Operation::SetTrackRating {
            album: string("entryId")?,
            title: value["track"]["title"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{op}: no track title"))?,
            track_id: value["track"]["id"].as_str().map(str::to_owned),
            place: place_from_json(value),
            rating: Some(
                value["track"]["rating"]
                    .as_u64()
                    .and_then(|n| u8::try_from(n).ok())
                    .ok_or_else(|| format!("{op}: no track rating"))?,
            ),
        },
        "clearTrackRating" => Operation::SetTrackRating {
            album: string("entryId")?,
            title: string("title")?,
            track_id: value["trackId"].as_str().map(str::to_owned),
            place: place_from_json(value),
            rating: None,
        },
        "setTracks" => Operation::SetTracks {
            album: string("entryId")?,
            tracks: field::<Vec<Track>>(op, value, "tracks")?,
            disc_names: match value.get("discNames") {
                Some(_) => field::<DiscNames>(op, value, "discNames")?,
                None => DiscNames::new(),
            },
        },
        "setSeasonStatus" => Operation::SetSeasonStatus {
            id: string("entryId")?,
            season: number("season")?,
            status: field::<Option<EntryStatus>>(op, value, "status")?,
            today: today(),
        },
        "markSeasonsDone" => Operation::MarkSeasonsDone {
            id: string("entryId")?,
            before: number("before")?,
            today: today(),
        },
        "setSeasons" => Operation::SetSeasons {
            id: string("entryId")?,
            seasons: field::<Vec<Season>>(op, value, "seasons")?,
            today: today(),
        },
        "addSeasons" => Operation::AddSeasons {
            id: string("entryId")?,
            seasons: field::<Vec<Season>>(op, value, "seasons")?,
            from: value["from"].as_str().map(str::to_owned),
            today: today(),
        },
        "setSeasonDates" => Operation::SetSeasonDates {
            id: string("entryId")?,
            dates: field::<Vec<Season>>(op, value, "dates")?,
            today: today(),
        },
        "refreshShowStatus" => Operation::RefreshShowStatus {
            id: string("entryId")?,
            today: today(),
        },
        "setSeasonsFrom" => Operation::SetSeasonsFrom {
            id: string("entryId")?,
            from: string("from")?,
        },
        "removeSeason" => Operation::RemoveSeason {
            id: string("entryId")?,
            season: number("season")?,
            today: today(),
        },
        "keepSeason" => Operation::KeepSeason {
            id: string("entryId")?,
            season: number("season")?,
            today: today(),
        },
        "setSeriesCover" => Operation::SetSeriesCover {
            id: string("entryId")?,
        },
        other => return Err(format!("unknown operation \"{other}\"")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use crate::model::{EntryStatus, codec};

    #[test]
    fn every_operation_round_trips_through_json() {
        let library = codec::decode(fixtures::LIBRARY_JSON).unwrap();
        let entry = library.entries[0].clone();
        let plan = library.plans[0].clone();
        let item = plan.items[0].clone();
        let today = Date::parse("2026-10-19").unwrap();
        let season = Season {
            season: 2,
            released: None,
            status: Some(EntryStatus::Done),
            fresh: None,
            manual: None,
        };
        let id = || "movies/the-mummy-1999".to_owned();
        let operations = vec![
            Operation::AddEntry(entry.clone()),
            Operation::UpdateEntry(entry),
            Operation::DeleteEntry { id: id() },
            Operation::SetStatus {
                id: id(),
                status: EntryStatus::InProgress,
            },
            Operation::SetRating {
                id: id(),
                rating: Some(7),
            },
            Operation::SetRating {
                id: id(),
                rating: None,
            },
            Operation::SetTags {
                id: id(),
                tags: vec!["horror".into(), "clint-eastwood".into()],
                tag_categories: Some(TagPicks(vec![(
                    "clint-eastwood".into(),
                    vec![TagCategory::Actors],
                )])),
            },
            Operation::SetTags {
                id: id(),
                tags: vec!["horror".into()],
                tag_categories: None,
            },
            Operation::SetNote {
                id: id(),
                note: "Rewatch in October.".into(),
            },
            Operation::SetPlanItemDone {
                plan: plan.id.clone(),
                entry: id(),
                done: true,
            },
            Operation::AddPlan(plan.clone()),
            Operation::UpdatePlan(plan.clone()),
            Operation::SetPlanStarted {
                plan: plan.id.clone(),
                started: true,
            },
            Operation::SetPlanFinished {
                plan: plan.id.clone(),
                finished: Date::parse("2026-12-27"),
            },
            Operation::SetPlanFinished {
                plan: plan.id.clone(),
                finished: None,
            },
            Operation::DeletePlan {
                id: plan.id.clone(),
            },
            Operation::CreateTag {
                name: "slow-burn".into(),
                categories: vec![TagCategory::Mood, TagCategory::Other],
            },
            Operation::SetTagCategories {
                name: "slow-burn".into(),
                categories: vec![TagCategory::Mood],
            },
            Operation::SetPlanItem {
                plan: plan.id.clone(),
                item: item.clone(),
            },
            Operation::RemovePlanItem {
                plan: plan.id.clone(),
                entry: id(),
            },
            Operation::RestorePlanItem {
                plan: plan.id.clone(),
                item: item.clone(),
                after: Some(id()),
            },
            Operation::RestorePlanItem {
                plan: plan.id.clone(),
                item,
                after: None,
            },
            Operation::SetTrackRating {
                album: "music/album".into(),
                title: "Enter Sandman".into(),
                track_id: Some("deezer:track:3135556".into()),
                place: TrackPlace::default(),
                rating: Some(9),
            },
            Operation::SetTrackRating {
                album: "music/album".into(),
                title: "1. Allegro".into(),
                track_id: None,
                place: TrackPlace {
                    disc: Some(2),
                    n: Some(1),
                    others: vec![("Largo".into(), 1)],
                },
                rating: Some(9),
            },
            Operation::SetTrackRating {
                album: "music/album".into(),
                title: "Enter Sandman".into(),
                track_id: None,
                place: TrackPlace {
                    n: Some(3),
                    ..TrackPlace::default()
                },
                rating: None,
            },
            Operation::ConnectAlbum {
                id: id(),
                source: "deezer:album:302127".into(),
                replaces: None,
                keep_cover: true,
                tracks: None,
            },
            Operation::Relink {
                id: id(),
                from: "tmdb:tv:1".into(),
                to: Some("tmdb:tv:2".into()),
                tracks: None,
            },
            Operation::Relink {
                id: id(),
                from: "tmdb:tv:1".into(),
                to: None,
                tracks: None,
            },
            Operation::ConnectAlbum {
                id: id(),
                source: "deezer:album:302127".into(),
                replaces: Some("deezer:album:1".into()),
                keep_cover: false,
                tracks: Some(vec![Track::rated(
                    "Enter Sandman",
                    Some("deezer:track:3135556".into()),
                    9,
                )]),
            },
            Operation::SetTracks {
                album: "music/album".into(),
                tracks: vec![Track {
                    disc: Some(2),
                    n: Some(1),
                    title: "Hometown Glory".into(),
                    work: Some("The demos".into()),
                    length: Some("4:31".into()),
                    id: None,
                    rating: Some(9),
                }],
                disc_names: DiscNames::from([(2, "Bonus tracks".into())]),
            },
            Operation::SetTracks {
                album: "music/album".into(),
                tracks: Vec::new(),
                disc_names: DiscNames::new(),
            },
            Operation::SetSeasonStatus {
                id: id(),
                season: 2,
                status: Some(EntryStatus::Want),
                today,
            },
            Operation::SetSeasonStatus {
                id: id(),
                season: 2,
                status: None,
                today,
            },
            Operation::MarkSeasonsDone {
                id: id(),
                before: 3,
                today,
            },
            Operation::SetSeasons {
                id: id(),
                seasons: vec![season.clone()],
                today,
            },
            Operation::AddSeasons {
                id: id(),
                seasons: vec![season.clone()],
                from: Some("tmdb:seasons".into()),
                today,
            },
            Operation::SetSeasonDates {
                id: id(),
                dates: vec![season.clone()],
                today,
            },
            Operation::RefreshShowStatus { id: id(), today },
            Operation::SetSeasonsFrom {
                id: id(),
                from: "tmdb:seasons".into(),
            },
            Operation::RemoveSeason {
                id: id(),
                season: 2,
                today,
            },
            Operation::KeepSeason {
                id: id(),
                season: 2,
                today,
            },
            Operation::SetSeriesCover { id: id() },
        ];
        for operation in operations {
            let value = encode(&operation);
            assert_eq!(decode(&value).unwrap(), operation, "{value}");
        }
    }

    #[test]
    fn the_names_and_fields_are_the_phones() {
        let value = encode(&Operation::SetStatus {
            id: "movies/x".into(),
            status: EntryStatus::InProgress,
        });
        assert_eq!(value["op"], "setStatus");
        assert_eq!(value["entryId"], "movies/x");
        assert_eq!(value["status"], "in_progress");
        let value = encode(&Operation::CreateTag {
            name: "x".into(),
            categories: vec![TagCategory::Genres],
        });
        assert_eq!(value["op"], "addTag");
        assert_eq!(value["categories"][0], "Genres");
        assert!(decode(&json!({ "op": "setKind" })).is_err());
        assert!(decode(&json!({ "op": "setStatus", "entryId": "x" })).is_err());
        assert!(decode(&json!({ "x": 1 })).is_err());
    }
}
