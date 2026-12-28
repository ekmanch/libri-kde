//! Fixture data for phase 1, copied from the phone app's
//! `assets/fixtures/library.json`. Keep it byte-identical to the phone's
//! copy; it is in the canonical form `model::codec` writes.

pub const LIBRARY_JSON: &str = include_str!("../assets/fixtures/library.json");

/// The cases of what counts as coming, which the phone runs too.
#[cfg(test)]
const COMING_TITLES: &str = include_str!("../assets/fixtures/coming_titles.json");

#[cfg(test)]
pub fn coming_titles() -> serde_json::Value {
    serde_json::from_str(COMING_TITLES).expect("the fixture is JSON")
}

/// The day the cases are read on.
#[cfg(test)]
pub fn coming_today() -> crate::model::Date {
    let json = coming_titles();
    crate::model::Date::parse(json["today"].as_str().unwrap()).unwrap()
}

/// The cases' library, with the later parts of its seasons and the keys
/// Not interested hides.
#[cfg(test)]
pub fn coming_library() -> (crate::model::Library, crate::upcoming::Coming) {
    use crate::model::{Entry, Library, codec};
    let json = coming_titles();
    let entries = json["library"].as_array().unwrap().iter().map(|case| {
        let mut entry = case.clone();
        let media = case["id"].as_str().unwrap().split('/').next().unwrap();
        entry["type"] = media.into();
        entry["added"] = "2020-01-01".into();
        if media == "anime" {
            entry["kind"] = "series".into();
        }
        if case["series"].is_string() {
            entry["series"] = serde_json::json!({"name": case["series"], "number": 1});
        }
        serde_json::from_value::<Entry>(entry).unwrap_or_else(|e| panic!("{e}: {case}"))
    });
    let mut library: Library = codec::decode(LIBRARY_JSON).unwrap();
    library.entries = entries.collect();
    let parts = json["parts"].as_array().unwrap().iter().map(|part| {
        let number = |key: &str| serde_json::from_value(part[key].clone()).unwrap();
        crate::season_parts::ComingPart {
            entry_id: part["entry"].as_str().unwrap().into(),
            season: number("season"),
            part: number("part"),
            released: serde_json::from_value(part["released"].clone()).unwrap(),
        }
    });
    let coming = crate::upcoming::Coming {
        parts: parts.collect(),
        hidden: serde_json::from_value(json["not_interested"].clone()).unwrap(),
        hidden_released: serde_json::from_value(json["hidden_released"].clone()).unwrap(),
    };
    (library, coming)
}

/// A file of cases both apps run their tests on, read from
/// `assets/fixtures`.
#[cfg(test)]
pub fn shared_cases(name: &str) -> serde_json::Value {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = here.join("assets/fixtures").join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::{Path, PathBuf};

    /// The files both apps run their tests on, with the folder each is in
    /// in the phone's repo (here all are in `assets/fixtures`).
    const SHARED: [(&str, &str); 10] = [
        ("artist_photos.json", "test/fixtures"),
        ("coming_titles.json", "test/fixtures"),
        ("discogs_28162270.txt", "test/fixtures"),
        ("library.json", "assets/fixtures"),
        ("library_edges.json", "test/fixtures"),
        ("plans.json", "test/fixtures"),
        ("replay.json", "test/fixtures"),
        ("season_status.json", "test/fixtures"),
        ("tag_suggestions.json", "test/fixtures"),
        ("tracks.json", "test/fixtures"),
    ];

    /// The shared files are the same in both repos. Without the phone's
    /// beside this one nothing is compared, and the run says so: past the
    /// test harness, which only shows what a failed test prints.
    #[test]
    fn the_shared_fixtures_are_the_phones_byte_for_byte() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        // The phone's repo is `library-app` on GitHub and `libri-app` here.
        let beside = ["libri-app", "library-app"].map(|name| here.with_file_name(name));
        let phone = beside.iter().find(|dir| dir.exists()).unwrap_or(&beside[0]);
        if !phone.exists() {
            let _ = writeln!(
                std::io::stderr(),
                "\nSKIPPED: the shared fixtures were NOT COMPARED with the phone app's copies, \
                 there is no {} on this computer",
                phone.display()
            );
            return;
        }
        let read = |path: PathBuf| {
            std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        };
        for (name, folder) in SHARED {
            assert!(
                read(here.join("assets/fixtures").join(name))
                    == read(phone.join(folder).join(name)),
                "{name} differs from the phone's copy: change both"
            );
        }
    }
}
