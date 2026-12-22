//! `matches.json` beside `library.json` in the library repo (version 1): which
//! online matches the owner said "Not this one" to, and the albums Libri
//! should suggest no match for any more. It is a record of answers, not a
//! setting, so it is a file of its own and never part of `settings.json`.
//!
//! ```json
//! {
//!   "version": 1,
//!   "declined": {
//!     "music/irish-pub-songs-various-artists": ["deezer:album:123456"]
//!   },
//!   "no_suggestions": ["music/some-album-some-artist"]
//! }
//! ```
//!
//! `declined` holds, per entry, the lookup ids in the order they were
//! declined; `no_suggestions` the entry ids in the order they were added.
//! Both are left out while they are empty, so a new file is
//! `{"version": 1}`, and no file means no declines. The text is canonical
//! like the library's (two-space indent, one trailing newline, the keys in
//! the order above, the entries in the order they came), so a change is a
//! small diff. A top-level key this build does not know is kept, as in
//! `settings.json`. Another version, or a file of another shape, is an
//! error that says what is wrong: nothing of it is dropped, and the file
//! stands as it is.
//!
//! It is read, saved and synced as `settings.json` is (`shared`): a change is
//! an [`Edit`], made on this computer's copy at once, queued beside the
//! cover files (`covers::Change::Matches`) and merged into GitHub's copy when
//! the commit is made ([`merged`]).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::shared::{self, Json};
use crate::storage;

pub const VERSION: u64 = 1;
/// The file's name, beside the library.
pub const FILE: &str = "matches.json";

const VERSION_KEY: &str = "version";
const DECLINED: &str = "declined";
const NO_SUGGESTIONS: &str = "no_suggestions";
const KNOWN: [&str; 3] = [VERSION_KEY, DECLINED, NO_SUGGESTIONS];

/// What the file holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Matches {
    /// The lookup ids declined, by entry id, both in the order they came.
    declined: Vec<(String, Vec<String>)>,
    no_suggestions: Vec<String>,
    /// The top-level keys this build does not know, as read.
    extra: Vec<(String, Json)>,
}

impl Matches {
    /// The matches declined for the entry, oldest first.
    pub fn declined(&self, id: &str) -> &[String] {
        self.declined
            .iter()
            .find(|(entry, _)| entry == id)
            .map_or(&[], |(_, sources)| sources)
    }

    /// Whether the owner asked for no more suggestions for the entry.
    pub fn is_stopped(&self, id: &str) -> bool {
        self.no_suggestions.iter().any(|entry| entry == id)
    }

    /// Makes one change. Making it twice is making it once.
    pub fn apply(&mut self, edit: &Edit) {
        match edit {
            Edit::Decline { id, source } => {
                let at = self.declined.iter().position(|(entry, _)| entry == id);
                let at = at.unwrap_or_else(|| {
                    self.declined.push((id.clone(), Vec::new()));
                    self.declined.len() - 1
                });
                let sources = &mut self.declined[at].1;
                if !sources.contains(source) {
                    sources.push(source.clone());
                }
            }
            Edit::Stop { id } => {
                if !self.is_stopped(id) {
                    self.no_suggestions.push(id.clone());
                }
            }
            Edit::Connected { id } => self.declined.retain(|(entry, _)| entry != id),
            Edit::Forget { id } => {
                self.declined.retain(|(entry, _)| entry != id);
                self.no_suggestions.retain(|entry| entry != id);
            }
        }
    }
}

/// One change to the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// "Not this one": the match is never suggested for the entry again.
    Decline { id: String, source: String },
    /// "Stop suggesting for this album".
    Stop { id: String },
    /// The entry has a `source` now: what was declined for it says nothing
    /// any more.
    Connected { id: String },
    /// The entry was deleted: its rows go.
    Forget { id: String },
}

impl Edit {
    /// The edit in the offline queue (`pending.json`).
    pub fn to_json(&self) -> Value {
        match self {
            Edit::Decline { id, source } => {
                json!({"edit": "decline", "entryId": id, "source": source})
            }
            Edit::Stop { id } => json!({"edit": "stop", "entryId": id}),
            Edit::Connected { id } => json!({"edit": "connected", "entryId": id}),
            Edit::Forget { id } => json!({"edit": "forget", "entryId": id}),
        }
    }

    pub fn from_json(json: &Value) -> Option<Edit> {
        let id = json["entryId"].as_str()?.to_owned();
        Some(match json["edit"].as_str()? {
            "decline" => Edit::Decline {
                id,
                source: json["source"].as_str()?.to_owned(),
            },
            "stop" => Edit::Stop { id },
            "connected" => Edit::Connected { id },
            "forget" => Edit::Forget { id },
            _ => return None,
        })
    }

    /// The change in the imperative, for the commit it makes on its own;
    /// `title` is the entry's.
    pub fn summary(&self, title: &str) -> String {
        match self {
            Edit::Decline { .. } => format!("Decline an online match for {title}"),
            Edit::Stop { .. } => format!("Stop suggesting matches for {title}"),
            Edit::Connected { .. } | Edit::Forget { .. } => {
                format!("Forget the declined matches of {title}")
            }
        }
    }
}

/// The canonical text.
pub fn encode(matches: &Matches) -> String {
    let texts = |items: &[String]| Json::List(items.iter().cloned().map(Json::Text).collect());
    let mut root = vec![(VERSION_KEY.to_owned(), Json::Number(VERSION.into()))];
    if !matches.declined.is_empty() {
        let rows = matches.declined.iter();
        let rows = rows.map(|(id, sources)| (id.clone(), texts(sources)));
        root.push((DECLINED.to_owned(), Json::Object(rows.collect())));
    }
    if !matches.no_suggestions.is_empty() {
        root.push((NO_SUGGESTIONS.to_owned(), texts(&matches.no_suggestions)));
    }
    root.extend(matches.extra.iter().cloned());
    shared::to_text(&Json::Object(root))
}

/// Reads the file's text. Anything but version 1 in the shape above is an
/// error that names what is wrong.
pub fn decode(text: &str) -> Result<Matches, String> {
    let json: Json =
        serde_json::from_str(text).map_err(|error| format!("matches.json: {error}"))?;
    let Json::Object(root) = &json else {
        return Err("matches.json is not a JSON object".into());
    };
    match json.get(VERSION_KEY) {
        Some(version) if version.as_u64() == Some(VERSION) => {}
        None => return Err("matches.json has no version".into()),
        Some(version) => {
            let version = serde_json::to_string(version).unwrap_or_default();
            return Err(format!("matches.json version {version} is not supported"));
        }
    }
    let ids = |json: &Json, of: &str| -> Result<Vec<String>, String> {
        let wrong = || format!("matches.json: \"{of}\" is not a list of ids");
        let Json::List(items) = json else {
            return Err(wrong());
        };
        let mut ids: Vec<String> = Vec::with_capacity(items.len());
        for item in items {
            let id = item.as_str().filter(|id| !id.is_empty());
            let id = id.ok_or_else(wrong)?;
            if !ids.iter().any(|known| known == id) {
                ids.push(id.to_owned());
            }
        }
        Ok(ids)
    };
    let mut matches = Matches::default();
    match json.get(DECLINED) {
        None => {}
        Some(Json::Object(rows)) => {
            for (id, sources) in rows {
                let sources = ids(sources, &format!("{DECLINED}.{id}"))?;
                if !sources.is_empty() {
                    matches.declined.push((id.clone(), sources));
                }
            }
        }
        Some(_) => return Err(format!("matches.json: \"{DECLINED}\" is not an object")),
    }
    if let Some(listed) = json.get(NO_SUGGESTIONS) {
        matches.no_suggestions = ids(listed, NO_SUGGESTIONS)?;
    }
    let unknown = root
        .iter()
        .filter(|(key, _)| !KNOWN.contains(&key.as_str()));
    matches.extra = unknown.cloned().collect();
    Ok(matches)
}

/// The file's path in the repo, beside the library file.
pub fn path_beside(library_path: &str) -> String {
    match library_path.rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/{FILE}"),
        None => FILE.to_owned(),
    }
}

/// GitHub's copy with `edits` made on it, or `None` when they change
/// nothing. A copy that cannot be read is an error, and stands.
pub fn merged(theirs: Option<&str>, edits: &[Edit]) -> Result<Option<String>, String> {
    let before = match theirs {
        Some(text) => decode(text)?,
        None => Matches::default(),
    };
    let mut after = before.clone();
    for edit in edits {
        after.apply(edit);
    }
    Ok((after != before).then(|| encode(&after)))
}

/// This computer's copy of the file.
#[derive(Debug, Default)]
pub struct Store {
    pub matches: Matches,
    path: Option<PathBuf>,
    /// GitHub's ETag of the file, for the conditional read.
    pub etag: Option<String>,
    /// Counts the changes made here and the commits landed; a download
    /// asked for before one of them is out of date and is dropped.
    pub epoch: u64,
    /// A download is on its way.
    pub fetching: bool,
    /// The file here could not be read: it stays as it is until GitHub's
    /// copy replaces it.
    unreadable: bool,
}

impl Store {
    /// The file in `dir`, read when it is there.
    pub fn at(dir: &Path) -> Store {
        let path = dir.join(FILE);
        let read = match storage::read_if_exists(&path) {
            Ok(Some(text)) => decode(&text),
            Ok(None) => Ok(Matches::default()),
            Err(error) => Err(format!("matches.json: {error}")),
        };
        let unreadable = read.is_err();
        if let Err(error) = &read {
            eprintln!("libri: {} was not read: {error}", path.display());
        }
        Store {
            matches: read.unwrap_or_default(),
            path: Some(path),
            unreadable,
            ..Store::default()
        }
    }

    /// Makes `edit` here and writes the file; false when it changes
    /// nothing.
    pub fn apply(&mut self, edit: &Edit) -> bool {
        let before = self.matches.clone();
        self.matches.apply(edit);
        if self.matches == before {
            return false;
        }
        self.epoch += 1;
        self.save();
        true
    }

    /// GitHub's copy came (`None`: no file there), with the edits still
    /// queued for it: the record is that copy with those on top. A copy
    /// that cannot be read leaves the record as it is.
    pub fn take_remote(&mut self, text: Option<&str>, queued: &[Edit]) -> Result<(), String> {
        let mut matches = match text {
            Some(text) => decode(text)?,
            None => Matches::default(),
        };
        for edit in queued {
            matches.apply(edit);
        }
        if matches != self.matches || self.unreadable {
            self.unreadable = false;
            self.matches = matches;
            self.save();
        }
        Ok(())
    }

    fn save(&self) {
        if let Some(path) = self.path.as_ref().filter(|_| !self.unreadable) {
            storage::write_later(path, encode(&self.matches));
        }
    }

    /// The connection changed: nothing of the old repository's is kept
    /// for the conditional read.
    pub fn forget_remote(&mut self) {
        self.etag = None;
        self.fetching = false;
        self.epoch += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
  "version": 1,
  "declined": {
    "music/irish-pub-songs-various-artists": [
      "deezer:album:123456",
      "deezer:album:99"
    ],
    "music/a-later-one": [
      "deezer:album:7"
    ]
  },
  "no_suggestions": [
    "music/some-album-some-artist",
    "music/another"
  ]
}
"#;
    const IRISH: &str = "music/irish-pub-songs-various-artists";

    fn decline(id: &str, source: &str) -> Edit {
        Edit::Decline {
            id: id.into(),
            source: source.into(),
        }
    }

    #[test]
    fn the_sample_round_trips_to_the_same_bytes() {
        let matches = decode(SAMPLE).unwrap();
        assert_eq!(encode(&matches), SAMPLE);
        assert_eq!(
            matches.declined(IRISH),
            ["deezer:album:123456", "deezer:album:99"],
            "in the order they were declined"
        );
        assert!(matches.is_stopped("music/another"));
        assert!(!matches.is_stopped(IRISH));
        assert!(matches.declined("music/another").is_empty());
    }

    #[test]
    fn a_new_file_holds_only_its_version() {
        let new = "{\n  \"version\": 1\n}\n";
        assert_eq!(encode(&Matches::default()), new);
        assert_eq!(decode(new).unwrap(), Matches::default());
        // The last row gone leaves nothing of its list.
        let mut matches = Matches::default();
        matches.apply(&decline("music/a", "deezer:album:1"));
        matches.apply(&Edit::Stop {
            id: "music/a".into(),
        });
        matches.apply(&Edit::Forget {
            id: "music/a".into(),
        });
        assert_eq!(encode(&matches), new);
    }

    #[test]
    fn any_text_of_the_file_is_written_canonically() {
        let loose = r#"{"no_suggestions": ["music/b"], "later": {"x": [1]},
            "declined": {"music/a": ["deezer:album:1", "deezer:album:1"], "music/c": []},
            "version": 1}"#;
        let text = encode(&decode(loose).unwrap());
        assert_eq!(
            text,
            "{\n  \"version\": 1,\n  \"declined\": {\n    \"music/a\": [\n      \
             \"deezer:album:1\"\n    ]\n  },\n  \"no_suggestions\": [\n    \"music/b\"\n  ],\n  \
             \"later\": {\n    \"x\": [\n      1\n    ]\n  }\n}\n",
            "the known keys in their order, an unknown one kept"
        );
        assert_eq!(encode(&decode(&text).unwrap()), text);
    }

    #[test]
    fn another_version_or_shape_is_reported() {
        for (text, says) in [
            ("{\"version\": 2}", "version 2"),
            ("{}", "no version"),
            ("[]", "not a JSON object"),
            ("not json", "matches.json"),
            ("{\"version\": 1, \"declined\": []}", "\"declined\""),
            (
                "{\"version\": 1, \"declined\": {\"music/a\": \"x\"}}",
                "\"declined.music/a\"",
            ),
            (
                "{\"version\": 1, \"no_suggestions\": [1]}",
                "\"no_suggestions\"",
            ),
            (
                "{\"version\": 1, \"no_suggestions\": {}}",
                "\"no_suggestions\"",
            ),
        ] {
            let error = decode(text).unwrap_err();
            assert!(error.contains(says), "{text}: {error}");
            // GitHub's file in that state is never written over.
            assert!(merged(Some(text), &[decline("music/a", "x")]).is_err());
        }
    }

    #[test]
    fn each_answer_is_kept_once_and_goes_with_its_entry() {
        let mut matches = decode(SAMPLE).unwrap();
        matches.apply(&decline(IRISH, "deezer:album:99"));
        assert_eq!(encode(&matches), SAMPLE, "declined already");
        matches.apply(&decline(IRISH, "deezer:album:5"));
        assert_eq!(matches.declined(IRISH).last().unwrap(), "deezer:album:5");
        // Connected: only what was declined goes.
        matches.apply(&Edit::Stop { id: IRISH.into() });
        matches.apply(&Edit::Connected { id: IRISH.into() });
        assert!(matches.declined(IRISH).is_empty());
        assert!(matches.is_stopped(IRISH));
        matches.apply(&Edit::Forget { id: IRISH.into() });
        assert!(!matches.is_stopped(IRISH));
        assert!(matches.is_stopped("music/another"), "the others stay");
    }

    #[test]
    fn queued_edits_are_merged_into_githubs_copy() {
        let edits = [
            decline("music/a", "deezer:album:1"),
            Edit::Stop {
                id: "music/b".into(),
            },
        ];
        let text = merged(Some(SAMPLE), &edits).unwrap().unwrap();
        let after = decode(&text).unwrap();
        assert_eq!(after.declined(IRISH).len(), 2, "theirs stay");
        assert_eq!(after.declined("music/a"), ["deezer:album:1"]);
        assert!(after.is_stopped("music/b"));
        assert_eq!(merged(Some(&text), &edits), Ok(None), "sent twice");
        assert_eq!(
            merged(None, &edits[1..]).unwrap().unwrap(),
            "{\n  \"version\": 1,\n  \"no_suggestions\": [\n    \"music/b\"\n  ]\n}\n"
        );
        assert_eq!(path_beside("library.json"), "matches.json");
        assert_eq!(path_beside("data/library.json"), "data/matches.json");
    }

    #[test]
    fn every_edit_reads_back_from_the_queue() {
        let id = || "music/a".to_owned();
        for edit in [
            decline("music/a", "deezer:album:1"),
            Edit::Stop { id: id() },
            Edit::Connected { id: id() },
            Edit::Forget { id: id() },
        ] {
            assert_eq!(Edit::from_json(&edit.to_json()), Some(edit.clone()));
            assert!(!edit.summary("Live").is_empty());
        }
        assert_eq!(Edit::from_json(&json!({"edit": "stop"})), None);
    }

    #[test]
    fn the_store_writes_each_change_and_leaves_a_file_it_cannot_read() {
        let dir = storage::TempDir::new("matches");
        let path = dir.path(FILE);
        let read = || {
            storage::settle();
            std::fs::read_to_string(&path).unwrap()
        };
        let mut store = Store::at(&dir.0);
        assert!(store.apply(&decline("music/a", "deezer:album:1")));
        assert!(!store.apply(&decline("music/a", "deezer:album:1")));
        assert_eq!(read(), encode(&store.matches));
        // GitHub's copy, with what is still queued on top.
        store
            .take_remote(Some(SAMPLE), &[decline("music/a", "deezer:album:1")])
            .unwrap();
        assert_eq!(store.matches.declined(IRISH).len(), 2);
        assert_eq!(store.matches.declined("music/a").len(), 1);
        assert_eq!(read(), encode(&store.matches));
        assert!(store.take_remote(Some("{\"version\": 9}"), &[]).is_err());
        assert_eq!(store.matches.declined(IRISH).len(), 2, "as it was");

        // A file of another version here is never written over, until
        // GitHub's copy comes.
        std::fs::write(&path, "{\"version\": 9}").unwrap();
        let mut store = Store::at(&dir.0);
        assert!(store.apply(&decline("music/a", "deezer:album:1")));
        assert_eq!(read(), "{\"version\": 9}");
        store.take_remote(Some(SAMPLE), &[]).unwrap();
        assert_eq!(read(), SAMPLE);
    }
}
