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

#[cfg(test)]
mod tests {
    /// The files both apps run their tests on are the same in both, when
    /// the phone's repo is beside this one.
    #[test]
    fn the_shared_fixtures_are_the_phones_byte_for_byte() {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let phone = here.join("../library-app/test/fixtures");
        if !phone.exists() {
            return;
        }
        for name in ["coming_titles.json", "season_status.json"] {
            let read = |path: std::path::PathBuf| {
                std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            };
            assert!(
                read(here.join("assets/fixtures").join(name)) == read(phone.join(name)),
                "{name} differs from the phone's copy"
            );
        }
    }
}
