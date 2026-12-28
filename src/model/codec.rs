//! The one place `library.json` text is produced.
//!
//! The output is canonical and byte for byte what the phone app's
//! `library_codec.dart` writes, so a save from either app produces a
//! minimal git diff: two-space indent, `"key": value`, one trailing
//! newline, keys in model declaration order, tag categories in
//! [`TagCategory`](super::TagCategory) order, entries and plans in the order
//! they are stored, non-ASCII text written as is. Decoding then encoding a
//! canonical file gives back the same bytes.

use serde::Serialize;
use serde::de::Error;
use serde_json::Value;
use serde_json::ser::{PrettyFormatter, Serializer};

use super::{Entry, Library, Plan};

/// An empty library in the canonical form: what the setup creates, and
/// what a real run starts from until GitHub's copy arrives.
pub const EMPTY: &str =
    "{\n  \"version\": 2,\n  \"tags\": {},\n  \"entries\": [],\n  \"plans\": []\n}\n";

/// Decodes `library.json` text. Tag categories come back in category order
/// whatever order the file had them in, so the next save moves them.
/// `null` is a missing key and `8.0` is 8 (`lenient`); a value that
/// cannot be right, such as a day that does not exist or a rating of 11,
/// is an error that names the entry or the plan it is in.
pub fn decode(text: &str) -> Result<Library, serde_json::Error> {
    if !text.trim_start().starts_with('{') {
        // Serde would read a list as the object's fields in order.
        return Err(Error::custom("the file is not a JSON object"));
    }
    serde_json::from_str(text).map_err(|error| naming_the_row(text, error))
}

/// `error` with the entry or the plan it comes from, found by reading
/// each again on its own; as it is when the text is not JSON or the
/// trouble is elsewhere.
fn naming_the_row(text: &str, error: serde_json::Error) -> serde_json::Error {
    fn wrong<T: serde::de::DeserializeOwned>(
        file: &Value,
        key: &str,
        name: &str,
    ) -> Option<String> {
        let rows = file[key].as_array()?;
        rows.iter().enumerate().find_map(|(at, row)| {
            let why = serde_json::from_value::<T>(row.clone()).err()?;
            let known = row[name].as_str().or_else(|| row["id"].as_str());
            let known = known.map_or_else(|| format!("number {} in {key}", at + 1), str::to_owned);
            Some(format!("{known}: {why}"))
        })
    }
    let Ok(file) = serde_json::from_str::<Value>(text) else {
        return error;
    };
    let at = format!("line {} column {}", error.line(), error.column());
    wrong::<Entry>(&file, "entries", "title")
        .or_else(|| wrong::<Plan>(&file, "plans", "name"))
        .map_or(error, |why| Error::custom(format!("{why}, at {at}")))
}

pub fn encode(library: &Library) -> String {
    let mut bytes = Vec::new();
    let mut serializer =
        Serializer::with_formatter(&mut bytes, PrettyFormatter::with_indent(b"  "));
    library
        .serialize(&mut serializer)
        .expect("a library always serializes");
    let mut text = String::from_utf8(bytes).expect("serde_json writes UTF-8");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use crate::model::{EntryKind, TagCategory};

    #[test]
    fn the_fixture_round_trips_to_the_same_bytes() {
        let library = decode(fixtures::LIBRARY_JSON).unwrap();
        assert_eq!(
            encode(&library).as_bytes(),
            fixtures::LIBRARY_JSON.as_bytes()
        );
    }

    /// A plan's own dates are written right after `started` and only
    /// while set, so a plan without them saves as it was.
    #[test]
    fn a_plans_dates_are_written_after_started_and_only_while_set() {
        use crate::model::{Date, PlanWhen};
        let mut library = decode(fixtures::LIBRARY_JSON).unwrap();
        assert!(library.plans.iter().all(|plan| plan.when.is_none()));
        assert!(!fixtures::LIBRARY_JSON.contains("\n      \"when\": {"));
        let plan = library
            .plans
            .iter_mut()
            .find(|plan| plan.id == "halloween-2026")
            .unwrap();
        plan.when = Some(PlanWhen {
            from: Date::parse("2026-10-01").unwrap(),
            to: Date::parse("2026-10-31").unwrap(),
        });
        let started = plan.started;
        let encoded = encode(&library);
        assert!(encoded.contains(&format!(
            "      \"started\": {started},\n      \"when\": {{\n        \"from\": \"2026-10-01\",\n        \
             \"to\": \"2026-10-31\"\n      }},\n      \"items\": ["
        )));
        // Read back as written, and the same bytes again.
        let again = decode(&encoded).unwrap();
        assert_eq!(again, library);
        assert_eq!(encode(&again), encoded);
        // Cleared, the key is gone and the file is what it was.
        let mut cleared = again;
        for plan in &mut cleared.plans {
            plan.when = None;
        }
        assert_eq!(encode(&cleared), fixtures::LIBRARY_JSON);
    }

    /// The day a plan was finished stands after its dates, and only while
    /// it is finished.
    #[test]
    fn a_plans_finished_day_is_written_after_its_dates_and_only_while_set() {
        use crate::model::{Date, PlanWhen};
        let mut library = decode(fixtures::LIBRARY_JSON).unwrap();
        let plan = |library: &crate::model::Library, id: &str| library.plan(id).unwrap().clone();
        let day = Date::parse("2025-11-01");
        assert_eq!(plan(&library, "halloween-2025").finished, day);
        assert_eq!(plan(&library, "halloween-2026").finished, None);
        assert_eq!(fixtures::LIBRARY_JSON.matches("\"finished\"").count(), 1);
        let found = library.plans.iter_mut();
        let found = found
            .into_iter()
            .find(|p| p.id == "halloween-2025")
            .unwrap();
        found.when = Some(PlanWhen {
            from: Date::parse("2025-10-01").unwrap(),
            to: Date::parse("2025-10-31").unwrap(),
        });
        let encoded = encode(&library);
        assert!(encoded.contains(
            "        \"to\": \"2025-10-31\"\n      },\n      \"finished\": \"2025-11-01\",\n      \
             \"items\": ["
        ));
        assert_eq!(decode(&encoded).unwrap(), library);
    }

    /// An album from before discs loads as it is and saves to the same
    /// bytes, its tracks without a disc or a work; one with them has every
    /// key in its place.
    #[test]
    fn a_one_disc_album_saves_as_before_and_discs_and_works_round_trip() {
        let album = |names: &str, tracks: &str| {
            format!(
                "{{\n  \"version\": 2,\n  \"tags\": {{}},\n  \"entries\": [\n    {{\n      \"id\": \"music/a-b\",\n      \"type\": \"music\",\n      \"title\": \"A\",\n      \"released\": \"1986\",\n      \"creator\": \"B\",\n      \"status\": \"done\",\n      \"rating\": null,\n      \"tags\": [],\n      \"note\": \"\",\n      \"description\": \"\",\n      \"seasonal_only\": false,\n      \"added\": \"2026-12-01\",\n      \"source\": null,\n      \"kind\": \"album\",\n{names}      \"tracks\": [\n{tracks}\n      ]\n    }}\n  ],\n  \"plans\": []\n}}\n"
            )
        };
        let old = album(
            "",
            "        {\n          \"n\": 1,\n          \"title\": \"One\",\n          \"length\": \"4:31\",\n          \"rating\": 9\n        },\n        {\n          \"n\": 2,\n          \"title\": \"Two\"\n        }",
        );
        let library = decode(&old).unwrap();
        let entry = &library.entries[0];
        assert_eq!(entry.disc_names, None);
        let tracks = entry.tracks.as_ref().unwrap();
        assert!(tracks.iter().all(|t| t.disc.is_none() && t.work.is_none()));
        assert_eq!(encode(&library), old);

        let new = album(
            "      \"disc_names\": {\n        \"2\": \"Bonus tracks\",\n        \"10\": \"Demos\"\n      },\n",
            "        {\n          \"disc\": 1,\n          \"n\": 1,\n          \"title\": \"1. Allegro\",\n          \"work\": \"Symphony No. 1\",\n          \"length\": \"4:31\",\n          \"id\": \"deezer:track:1\",\n          \"rating\": 9\n        }",
        );
        let library = decode(&new).unwrap();
        assert_eq!(
            library.entries[0].disc_names.as_ref().unwrap()[&2],
            "Bonus tracks"
        );
        assert_eq!(encode(&library), new);
    }

    #[test]
    fn the_fixture_file_on_disk_round_trips_to_the_same_bytes() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fixtures/library.json");
        let original = std::fs::read(path).unwrap();
        let library = decode(std::str::from_utf8(&original).unwrap()).unwrap();
        assert_eq!(encode(&library).into_bytes(), original);
    }

    /// A tag may hold accented and other non-ASCII letters: nothing
    /// checks or rewrites a tag's letters on the way in or out.
    #[test]
    fn a_tag_with_accents_is_read_and_written_as_it_is() {
        let text = "{\n  \"version\": 2,\n  \"tags\": {\n    \"Other\": [\n      \"karajan\",\n      \"saint-saëns\",\n      \"чайковский\"\n    ]\n  },\n  \"entries\": [],\n  \"plans\": []\n}\n";
        let library = decode(text).unwrap();
        assert_eq!(
            library.tags[&TagCategory::Other],
            ["karajan", "saint-saëns", "чайковский"]
        );
        assert_eq!(encode(&library), text);

        // On an entry and in a plan too, through a decode and an encode.
        let mut library = decode(fixtures::LIBRARY_JSON).unwrap();
        library
            .tags
            .entry(TagCategory::Other)
            .or_default()
            .push("saint-saëns".into());
        library.entries[0].tags.push("saint-saëns".into());
        library.plans[0].tags.push("saint-saëns".into());
        let encoded = encode(&library);
        assert_eq!(encoded.matches("\"saint-saëns\"").count(), 3);
        let again = decode(&encoded).unwrap();
        assert_eq!(again, library);
        assert_eq!(encode(&again), encoded);
    }

    /// The optional Composers category: read, kept and written between
    /// Actors and Studios, with the entries' picks that name it, to the
    /// same bytes; a library without it is written without it.
    #[test]
    fn composers_round_trips_between_actors_and_studios() {
        let text = "{\n  \"version\": 2,\n  \"tags\": {\n    \"Music genres\": [\n      \"classical\"\n    ],\n    \"Actors\": [\n      \"john-williams\"\n    ],\n    \"Composers\": [\n      \"beethoven\",\n      \"saint-saëns\",\n      \"john-williams\"\n    ],\n    \"Studios\": [\n      \"deutsche-grammophon\"\n    ],\n    \"Other\": [\n      \"saint-saëns\"\n    ]\n  },\n  \"entries\": [],\n  \"plans\": []\n}\n";
        let library = decode(text).unwrap();
        assert_eq!(
            library.tags[&TagCategory::Composers],
            ["beethoven", "saint-saëns", "john-williams"]
        );
        assert_eq!(library.composers(), 3);
        assert_eq!(
            library.categories_of("saint-saëns"),
            [TagCategory::Composers, TagCategory::Other]
        );
        assert_eq!(encode(&library), text);

        // On an entry whose picks name the category.
        let mut library = decode(fixtures::LIBRARY_JSON).unwrap();
        assert_eq!(library.composers(), 0);
        assert!(!fixtures::LIBRARY_JSON.contains("Composers"));
        for category in [TagCategory::Composers, TagCategory::Other] {
            library
                .tags
                .entry(category)
                .or_default()
                .push("saint-saëns".into());
        }
        let album = library
            .entries
            .iter_mut()
            .find(|entry| entry.media == crate::model::MediaType::Music)
            .expect("the fixture has music");
        album.tags.push("saint-saëns".into());
        album.set_tag_pick("saint-saëns", vec![TagCategory::Composers]);
        let encoded = encode(&library);
        assert_eq!(
            encoded.matches("\"Composers\"").count(),
            2,
            "the map and the pick"
        );
        let actors = encoded.find("    \"Actors\": [").unwrap();
        let composers = encoded.find("    \"Composers\": [").unwrap();
        let studios = encoded.find("    \"Studios\": [").unwrap();
        assert!(actors < composers && composers < studios);
        let again = decode(&encoded).unwrap();
        assert_eq!(again, library);
        assert_eq!(encode(&again), encoded);
        let read = again
            .entries
            .iter()
            .find(|entry| entry.tags.iter().any(|t| t == "saint-saëns"))
            .unwrap();
        assert!(read.has_tag_as("saint-saëns", TagCategory::Composers));
        assert!(!read.has_tag_as("saint-saëns", TagCategory::Other));

        // Emptied, the category leaves the file, which is what it was.
        let mut without = again;
        let album = without
            .entries
            .iter_mut()
            .find(|entry| entry.tags.iter().any(|t| t == "saint-saëns"))
            .unwrap();
        album.tags.retain(|t| t != "saint-saëns");
        album.set_tag_pick("saint-saëns", Vec::new());
        without.remove_unused_tags();
        assert_eq!(encode(&without), fixtures::LIBRARY_JSON);
    }

    /// The files both apps read alike: what `null`, `8.0` and a missing key
    /// are, and what is refused, with the entry it is in named.
    #[test]
    fn edge_cases_follow_the_shared_cases() {
        let cases = fixtures::shared_cases("library_edges.json");
        for case in cases["reads"].as_array().unwrap() {
            let name = &case["name"];
            let library = decode(&case["file"].to_string());
            let library = library.unwrap_or_else(|error| panic!("{name}: {error}"));
            let saved: Value = serde_json::from_str(&encode(&library)).unwrap();
            assert_eq!(saved, case["saved"], "{name}");
        }
        for case in cases["refuses"].as_array().unwrap() {
            let name = &case["name"];
            let error = decode(&case["file"].to_string()).expect_err(&name.to_string());
            let message = error.to_string();
            for part in case["names"].as_array().unwrap() {
                let part = part.as_str().unwrap();
                assert!(
                    message.contains(part),
                    "{name}: {message:?} without {part:?}"
                );
            }
        }
    }

    #[test]
    fn the_empty_library_is_canonical() {
        assert_eq!(encode(&Library::default()), EMPTY);
    }

    #[test]
    fn tag_categories_are_written_in_category_order() {
        let text = r#"{"version": 2, "tags": {"Other": ["favorite"], "Genres": ["horror"]}, "entries": [], "plans": []}"#;
        let encoded = encode(&decode(text).unwrap());
        assert_eq!(
            encoded,
            "{\n  \"version\": 2,\n  \"tags\": {\n    \"Genres\": [\n      \"horror\"\n    ],\n    \
             \"Other\": [\n      \"favorite\"\n    ]\n  },\n  \"entries\": [],\n  \"plans\": []\n}\n"
        );
    }

    #[test]
    fn common_fields_are_always_written_and_type_specific_ones_only_when_set() {
        let text = r#"{"version": 2, "entries": [{"id": "movies/x-2000", "type": "movies",
            "title": "Shōgun \"quoted\"", "status": "want", "added": "2026-10-01"}]}"#;
        let encoded = encode(&decode(text).unwrap());
        assert!(encoded.contains("\"title\": \"Shōgun \\\"quoted\\\"\",\n"));
        for key in ["released", "creator", "rating", "source"] {
            assert!(encoded.contains(&format!("\"{key}\": null")), "{key}");
        }
        for key in [
            "tmdb",
            "cover_from",
            "platform",
            "formats",
            "kind",
            "album",
            "tracks",
            "seasons_from",
            "seasons",
        ] {
            assert!(!encoded.contains(&format!("\"{key}\"")), "{key}");
        }
        assert!(encoded.contains("\"tags\": {},\n"));
        assert!(encoded.contains("\"plans\": []\n"));
    }

    #[test]
    fn cover_from_is_written_right_after_source() {
        let text = r#"{"version": 2, "entries": [{"id": "books/x-1975", "type": "books",
            "title": "X", "status": "want", "added": "2026-10-01", "source": "openlibrary:OL1W",
            "cover_from": "itunes:2019", "formats": ["physical"]}]}"#;
        let encoded = encode(&decode(text).unwrap());
        let source_at = encoded.find("\"source\":").unwrap();
        let cover_at = encoded.find("\"cover_from\": \"itunes:2019\"").unwrap();
        let formats_at = encoded.find("\"formats\":").unwrap();
        assert!(source_at < cover_at && cover_at < formats_at);
    }

    #[test]
    fn one_of_the_owners_covers_and_keep_mine_are_written_after_source() {
        let text = r#"{"version": 2, "entries": [{"id": "movies/x-2000", "type": "movies",
            "title": "X", "status": "want", "added": "2026-10-01", "source": "tmdb:movie:1",
            "cover_keep_mine": true, "cover_from": "repo:movies/x-2000.a3f9c2e.jpg"}]}"#;
        let encoded = encode(&decode(text).unwrap());
        assert!(encoded.contains(
            "      \"source\": \"tmdb:movie:1\",\n      \"cover_from\": \"repo:movies/x-2000.a3f9c2e.jpg\",\n      \"cover_keep_mine\": true\n"
        ));
        // Written only while true.
        let plain = encode(&decode(&text.replace("\"cover_keep_mine\": true,", "")).unwrap());
        assert!(!plain.contains("cover_keep_mine"));
    }

    #[test]
    fn an_anime_series_keeps_its_tmdb_show_and_season_split_in_the_phones_order() {
        let text = concat!(
            "{\n  \"version\": 2,\n  \"tags\": {},\n  \"entries\": [\n    {\n",
            "      \"id\": \"anime/bleach-2004\",\n      \"type\": \"anime\",\n",
            "      \"title\": \"Bleach\",\n      \"released\": null,\n      \"creator\": null,\n",
            "      \"status\": \"want\",\n      \"rating\": null,\n      \"tags\": [],\n",
            "      \"note\": \"\",\n      \"description\": \"\",\n      \"seasonal_only\": false,\n",
            "      \"added\": \"2026-10-01\",\n      \"source\": \"anilist:269\",\n",
            "      \"tmdb\": \"tmdb:tv:30984\",\n      \"cover_from\": \"tmdb:tv:1\",\n",
            "      \"kind\": \"series\",\n",
            "      \"seasons_from\": \"tmdb:group:67069c4d003c9214a0b3ceb1\",\n",
            "      \"seasons\": [\n        {\n          \"season\": 1,\n",
            "          \"released\": \"2004-10-05\",\n          \"status\": null\n        }\n",
            "      ]\n    }\n  ],\n  \"plans\": []\n}\n"
        );
        let library = decode(text).unwrap();
        let entry = &library.entries[0];
        assert_eq!(entry.tmdb.as_deref(), Some("tmdb:tv:30984"));
        assert_eq!(
            entry.seasons_from.as_deref(),
            Some("tmdb:group:67069c4d003c9214a0b3ceb1")
        );
        assert_eq!(
            encode(&library),
            text,
            "the phone's key order, byte for byte"
        );
    }

    /// The owner's library (`ekmanch/library`, cloned next to this repo)
    /// round-trips byte for byte, so a save from the desktop never strips a
    /// key the phone wrote. Skipped where the clone is not there.
    #[test]
    fn the_real_library_round_trips_to_the_same_bytes_when_cloned_next_door() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/library.json");
        let Ok(original) = std::fs::read_to_string(path) else {
            eprintln!("skipped: {path} is not there");
            return;
        };
        let library = decode(&original).unwrap();
        let encoded = encode(&library);
        if encoded != original {
            let lost: Vec<&str> = original
                .lines()
                .filter(|line| !encoded.contains(line))
                .collect();
            panic!("the re-encoding differs; lines not written back: {lost:#?}");
        }
    }

    #[test]
    fn tag_picks_keep_their_key_order_and_are_written_right_after_tags() {
        let text = r#"{"version": 2, "entries": [{"id": "movies/x-2004", "type": "movies",
            "title": "X", "status": "want", "tags": ["drama", "clint-eastwood", "morgan-freeman"],
            "tag_categories": {"morgan-freeman": ["Actors"], "clint-eastwood": ["Directors", "Actors"]},
            "added": "2026-10-01"}]}"#;
        let library = decode(text).unwrap();
        let entry = &library.entries[0];
        let picks = entry.tag_categories.as_ref().unwrap();
        assert_eq!(picks.0[0].0, "morgan-freeman");
        assert_eq!(
            picks.get("clint-eastwood"),
            Some(&[TagCategory::Directors, TagCategory::Actors][..])
        );
        let encoded = encode(&library);
        let tags_at = encoded.find("\"tags\": [").unwrap();
        let picks_at = encoded.find("\"tag_categories\": {").unwrap();
        let note_at = encoded.find("\"note\":").unwrap();
        assert!(tags_at < picks_at && picks_at < note_at);
        assert!(
            encoded.find("\"morgan-freeman\": [").unwrap()
                < encoded.find("\"clint-eastwood\": [").unwrap(),
            "the file's order is kept"
        );
    }

    /// A tag in two categories of different sorts (2026-12-20) is the
    /// format it always was: listed under each, the entries' picks in
    /// category order, and written back to the byte.
    #[test]
    fn a_tag_under_languages_and_music_genres_round_trips() {
        let text = r#"{
  "version": 2,
  "tags": {
    "Music genres": [
      "salsa",
      "spanish"
    ],
    "Languages": [
      "spanish"
    ]
  },
  "entries": [
    {
      "id": "movies/volver-2006",
      "type": "movies",
      "title": "Volver",
      "released": "2006",
      "creator": "Pedro Almodóvar",
      "status": "done",
      "rating": 8,
      "tags": [
        "spanish"
      ],
      "tag_categories": {
        "spanish": [
          "Languages"
        ]
      },
      "note": "",
      "description": "",
      "seasonal_only": false,
      "added": "2026-12-20",
      "source": null
    },
    {
      "id": "music/siembra-willie-colon",
      "type": "music",
      "title": "Siembra",
      "released": "1978",
      "creator": "Willie Colón",
      "status": "done",
      "rating": null,
      "tags": [
        "salsa",
        "spanish"
      ],
      "tag_categories": {
        "spanish": [
          "Music genres"
        ]
      },
      "note": "",
      "description": "",
      "seasonal_only": false,
      "added": "2026-12-20",
      "source": null,
      "kind": "album"
    }
  ],
  "plans": []
}
"#;
        let library = decode(text).unwrap();
        assert_eq!(
            library.categories_of("spanish"),
            [TagCategory::MusicGenres, TagCategory::Languages]
        );
        let (film, album) = (&library.entries[0], &library.entries[1]);
        assert_eq!(
            library.categories_on(film, "spanish"),
            [TagCategory::Languages]
        );
        assert_eq!(
            library.categories_on(album, "spanish"),
            [TagCategory::MusicGenres]
        );
        assert!(library.roles_on(album, "salsa").is_empty());
        assert_eq!(encode(&library), text);
    }

    #[test]
    fn the_fixture_has_the_phones_two_category_tag_and_the_new_fields() {
        let library = decode(fixtures::LIBRARY_JSON).unwrap();
        assert_eq!(
            library.categories_of("clint-eastwood"),
            [TagCategory::Directors, TagCategory::Actors]
        );
        let baby = library.entry("movies/million-dollar-baby-2004").unwrap();
        assert_eq!(
            library.categories_on(baby, "clint-eastwood"),
            [TagCategory::Directors, TagCategory::Actors]
        );
        let ugly = library
            .entry("movies/the-good-the-bad-and-the-ugly-1966")
            .unwrap();
        assert_eq!(
            library.categories_on(ugly, "clint-eastwood"),
            [TagCategory::Actors]
        );
        assert!(library.tags.contains_key(&TagCategory::Languages));
        assert!(library.tags.contains_key(&TagCategory::Streaming));
        let berserk = library.entry("books/berserk-vol-1-1990").unwrap();
        assert_eq!(berserk.pages, Some(224));
        assert_eq!(berserk.series.as_ref().map(|s| s.number), Some(Some(1)));
        let frieren = library
            .entries
            .iter()
            .find(|e| e.kind == Some(EntryKind::Series))
            .expect("an anime series");
        assert!(frieren.uses_seasons());
    }
}
