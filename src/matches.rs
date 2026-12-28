//! `matches.json` beside `library.json` in the library repo (version 1):
//! what the owner answered about online matches, and what the background
//! check (`link_check`) found about the links. It is a record, not a
//! setting, so it is a file of its own and never part of `settings.json`.
//!
//! ```json
//! {
//!   "version": 1,
//!   "declined": {
//!     "music/irish-pub-songs-various-artists": ["deezer:album:123456"]
//!   },
//!   "no_suggestions": ["music/some-album-some-artist"],
//!   "since": {"music/some-album-some-artist": "2026-12-22"},
//!   "suggestions": {
//!     "music/sky-city-amason": {"source": "deezer:album:7", "found": "2026-12-21"}
//!   },
//!   "broken": {
//!     "music/evil-urges-my-morning-jacket": {
//!       "source": "deezer:album:5",
//!       "not_found": ["2026-12-14", "2026-12-18", "2026-12-21"],
//!       "last_seen": {"source": "deezer:album:5", "title": "Evil Urges"},
//!       "replacement": {"source": "deezer:album:9", "title": "Evil Urges (Deluxe)"},
//!       "seen": true
//!     }
//!   },
//!   "relinked": {
//!     "movies/weapons-2025": {
//!       "from": "tmdb:movie:1", "to": "tmdb:movie:2",
//!       "reason": "merged", "date": "2026-12-17"
//!     }
//!   },
//!   "kept": {"books/dracula-1897": "openlibrary:OL1W"}
//! }
//! ```
//!
//! `declined` holds, per entry, the lookup ids in the order they were
//! declined; `no_suggestions` the entry ids in the order they were added;
//! `since` the day an album came on either. `suggestions` are the likely
//! matches found for albums without a link. `broken` are the links that
//! stopped working: the days the source said "not found" (the first, and
//! the last two), what the link last showed and, when one was found, a
//! possible replacement (`link_check::Snapshot`). `relinked` are the dead
//! links Libri replaced by itself: `merged` (the source has one record for
//! two) or `reissued` (an identical album under a new id), `split` while a
//! show's season split is to be looked at. `kept` are the dead links the
//! owner keeps anyway. `seen` is written once the owner has looked at the
//! row. Nothing is written for a link that was checked and is fine: when
//! this computer last checked what is its own business
//! (`link_check::Store`).
//!
//! A row whose link is no longer the entry's says nothing any more: it is
//! passed over ([`Matches::suggestions`] and the like take the library) and
//! goes with the next change to the entry.
//!
//! A list is left out while it is empty, so a new file is
//! `{"version": 1}`, and no file means nothing is known. The text is
//! canonical like the library's (two-space indent, one trailing newline,
//! the keys in the order above, the entries in the order they came), so a
//! change is a small diff. A top-level key this build does not know is
//! kept, as in `settings.json`. Another version, or a file of another
//! shape, is an error that says what is wrong: nothing of it is dropped,
//! and the file stands as it is.
//!
//! It is read, saved and synced as `settings.json` is (`shared`): a change is
//! an [`Edit`], made on this computer's copy at once, queued beside the
//! cover files (`covers::Change::Matches`) and merged into GitHub's copy when
//! the commit is made ([`merged`]).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::link_check::Snapshot;
use crate::link_check::snapshot::object;
use crate::model::{Date, Entry, Library};
use crate::music;
use crate::shared::{self, Json};
use crate::storage::{self, Aside};

pub const VERSION: u64 = 1;
/// The file's name, beside the library.
pub const FILE: &str = "matches.json";

const VERSION_KEY: &str = "version";
const DECLINED: &str = "declined";
const NO_SUGGESTIONS: &str = "no_suggestions";
const SINCE: &str = "since";
const SUGGESTIONS: &str = "suggestions";
const BROKEN: &str = "broken";
const RELINKED: &str = "relinked";
const KEPT: &str = "kept";
const KNOWN: [&str; 8] = [
    VERSION_KEY,
    DECLINED,
    NO_SUGGESTIONS,
    SINCE,
    SUGGESTIONS,
    BROKEN,
    RELINKED,
    KEPT,
];

/// Rows by entry id, in the order they came.
type Rows<T> = Vec<(String, T)>;

fn row<'a, T>(rows: &'a Rows<T>, id: &str) -> Option<&'a T> {
    rows.iter().find(|(entry, _)| entry == id).map(|(_, r)| r)
}

/// Puts the entry's row in place of the one it has, else at the end.
fn put<T>(rows: &mut Rows<T>, id: &str, row: T) {
    match rows.iter_mut().find(|(entry, _)| entry == id) {
        Some((_, known)) => *known = row,
        None => rows.push((id.to_owned(), row)),
    }
}

fn drop_row<T>(rows: &mut Rows<T>, id: &str) {
    rows.retain(|(entry, _)| entry != id);
}

/// A likely match for an album without a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// The match's lookup id.
    pub source: String,
    pub found: Date,
    pub seen: bool,
}

/// A link that stopped working.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken {
    /// The dead lookup id.
    pub source: String,
    /// The days the source said it has no such record: the first, and
    /// the last two.
    pub not_found: Vec<Date>,
    pub last_seen: Snapshot,
    pub replacement: Option<Snapshot>,
    pub seen: bool,
}

/// Why Libri put another link in a dead one's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The source has one record where it had two.
    Merged,
    /// The same album under another id.
    Reissued,
}

impl Reason {
    fn key(self) -> &'static str {
        match self {
            Reason::Merged => "merged",
            Reason::Reissued => "reissued",
        }
    }

    fn from_key(key: &str) -> Option<Reason> {
        [Reason::Merged, Reason::Reissued]
            .into_iter()
            .find(|reason| reason.key() == key)
    }
}

/// A dead link Libri replaced by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relinked {
    pub from: String,
    pub to: String,
    pub reason: Reason,
    pub date: Date,
    /// The new record splits the seasons in another way: the entry's
    /// were kept, for the owner to look at.
    pub split: bool,
    pub seen: bool,
}

/// What the file holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Matches {
    /// The lookup ids declined, by entry id, both in the order they came.
    declined: Rows<Vec<String>>,
    no_suggestions: Vec<String>,
    since: Rows<Date>,
    suggestions: Rows<Suggestion>,
    broken: Rows<Broken>,
    relinked: Rows<Relinked>,
    /// The dead lookup id kept, by entry id.
    kept: Rows<String>,
    /// The top-level keys this build does not know, as read.
    extra: Vec<(String, Json)>,
}

impl Matches {
    /// The matches declined for the entry, oldest first.
    pub fn declined(&self, id: &str) -> &[String] {
        row(&self.declined, id).map_or(&[], Vec::as_slice)
    }

    /// Whether the owner asked for no more suggestions for the entry.
    pub fn is_stopped(&self, id: &str) -> bool {
        self.no_suggestions.iter().any(|entry| entry == id)
    }

    /// Whether the background check leaves the album alone: the owner
    /// said "Not this one" to a match, or to stop.
    pub fn is_quiet(&self, id: &str) -> bool {
        self.is_stopped(id) || !self.declined(id).is_empty()
    }

    /// The albums with a likely match to look at, oldest first.
    pub fn suggestions<'a>(&'a self, library: &'a Library) -> Vec<(&'a Entry, &'a Suggestion)> {
        let rows = self.suggestions.iter().filter_map(|(id, row)| {
            let album = library.entry(id).filter(|e| music::is_unlinked_album(e))?;
            (!self.is_quiet(id)).then_some((album, row))
        });
        rows.collect()
    }

    /// The match suggested for the entry, answered or not.
    pub fn suggestion(&self, id: &str) -> Option<&Suggestion> {
        row(&self.suggestions, id)
    }

    /// The links that stopped working, oldest first.
    pub fn broken<'a>(&'a self, library: &'a Library) -> Vec<(&'a Entry, &'a Broken)> {
        let rows = self.broken.iter().filter_map(|(id, row)| {
            let entry = library.entry(id)?;
            (entry.source.as_ref() == Some(&row.source)).then_some((entry, row))
        });
        rows.collect()
    }

    /// The entry's row, when its link is the dead one.
    pub fn broken_link(&self, entry: &Entry) -> Option<&Broken> {
        row(&self.broken, &entry.id).filter(|row| entry.source.as_ref() == Some(&row.source))
    }

    /// The links Libri replaced by itself, newest first.
    pub fn relinked<'a>(&'a self, library: &'a Library) -> Vec<(&'a Entry, &'a Relinked)> {
        let rows = self.relinked.iter().filter_map(|(id, row)| {
            let entry = library.entry(id)?;
            (entry.source.as_ref() == Some(&row.to)).then_some((entry, row))
        });
        let mut rows: Vec<_> = rows.collect();
        rows.sort_by_key(|(_, row)| std::cmp::Reverse(row.date));
        rows
    }

    /// The entry's row, when its link is the one Libri put there.
    pub fn relinked_link(&self, entry: &Entry) -> Option<&Relinked> {
        row(&self.relinked, &entry.id).filter(|row| entry.source.as_ref() == Some(&row.to))
    }

    /// Whether the owner keeps the entry's dead link.
    pub fn is_kept(&self, entry: &Entry) -> bool {
        entry.source.is_some() && row(&self.kept, &entry.id) == entry.source.as_ref()
    }

    /// The albums Libri suggests nothing for, with the day they came on
    /// the list, the latest first.
    pub fn quiet<'a>(&'a self, library: &'a Library) -> Vec<(&'a Entry, Option<Date>)> {
        let declined = self.declined.iter().map(|(id, _)| id);
        let only_declined = declined.filter(|id| !self.is_stopped(id));
        let mut rows: Vec<_> = self
            .no_suggestions
            .iter()
            .chain(only_declined)
            .filter_map(|id| library.entry(id))
            .filter(|entry| music::is_unlinked_album(entry))
            .map(|entry| (entry, row(&self.since, &entry.id).copied()))
            .collect();
        rows.sort_by_key(|(_, since)| std::cmp::Reverse(*since));
        rows
    }

    /// The entries with a row the owner has not seen, and the day each
    /// was written.
    pub fn unseen(&self, library: &Library) -> Vec<(String, Date)> {
        let suggested = self.suggestions(library).into_iter();
        let suggested = suggested.filter(|(_, row)| !row.seen);
        let suggested = suggested.map(|(entry, row)| (entry.id.clone(), row.found));
        let broken = self.broken(library).into_iter();
        let broken = broken.filter(|(_, row)| !row.seen).filter_map(|(e, row)| {
            let flagged = row.not_found.last()?;
            Some((e.id.clone(), *flagged))
        });
        let relinked = self.relinked(library).into_iter();
        let relinked = relinked.filter(|(_, row)| !row.seen);
        let relinked = relinked.map(|(entry, row)| (entry.id.clone(), row.date));
        suggested.chain(broken).chain(relinked).collect()
    }

    /// Makes one change. Making it twice is making it once.
    pub fn apply(&mut self, edit: &Edit) {
        match edit {
            Edit::Decline { id, source, date } => {
                let at = self.declined.iter().position(|(entry, _)| entry == id);
                let at = at.unwrap_or_else(|| {
                    self.declined.push((id.clone(), Vec::new()));
                    self.declined.len() - 1
                });
                let sources = &mut self.declined[at].1;
                if !sources.contains(source) {
                    sources.push(source.clone());
                }
                self.quiet_since(id, *date);
                drop_row(&mut self.suggestions, id);
            }
            Edit::Stop { id, date } => {
                if !self.is_stopped(id) {
                    self.no_suggestions.push(id.clone());
                }
                self.quiet_since(id, *date);
                drop_row(&mut self.suggestions, id);
            }
            Edit::Resume { id } => {
                drop_row(&mut self.declined, id);
                drop_row(&mut self.since, id);
                self.no_suggestions.retain(|entry| entry != id);
            }
            Edit::Suggest { id, source, date } => {
                if self.suggestion(id).is_none_or(|row| row.source != *source) {
                    let row = Suggestion {
                        source: source.clone(),
                        found: *date,
                        seen: false,
                    };
                    put(&mut self.suggestions, id, row);
                }
            }
            Edit::Unsuggest { id } => drop_row(&mut self.suggestions, id),
            Edit::Break { id, row } => {
                drop_row(&mut self.relinked, id);
                drop_row(&mut self.kept, id);
                put(&mut self.broken, id, (**row).clone());
            }
            Edit::Keep { id, source } => {
                drop_row(&mut self.broken, id);
                put(&mut self.kept, id, source.clone());
            }
            Edit::Mend { id } => {
                drop_row(&mut self.broken, id);
                drop_row(&mut self.relinked, id);
                drop_row(&mut self.kept, id);
            }
            Edit::Relink { id, row } => {
                drop_row(&mut self.broken, id);
                drop_row(&mut self.kept, id);
                put(&mut self.relinked, id, row.clone());
            }
            Edit::SplitSeen { id } => {
                let row = self.relinked.iter_mut().find(|(entry, _)| entry == id);
                if let Some((_, row)) = row {
                    row.split = false;
                }
            }
            Edit::Seen { ids } => {
                for id in ids {
                    fn of<'a, T>(rows: &'a mut Rows<T>, id: &str) -> Option<&'a mut T> {
                        let row = rows.iter_mut().find(|(entry, _)| entry == id);
                        row.map(|(_, row)| row)
                    }
                    if let Some(row) = of(&mut self.suggestions, id) {
                        row.seen = true;
                    }
                    if let Some(row) = of(&mut self.broken, id) {
                        row.seen = true;
                    }
                    if let Some(row) = of(&mut self.relinked, id) {
                        row.seen = true;
                    }
                }
            }
            Edit::Connected { id } => {
                drop_row(&mut self.declined, id);
                if !self.is_stopped(id) {
                    drop_row(&mut self.since, id);
                }
                drop_row(&mut self.suggestions, id);
                drop_row(&mut self.broken, id);
                drop_row(&mut self.relinked, id);
                drop_row(&mut self.kept, id);
            }
            Edit::Forget { id } => {
                self.apply(&Edit::Connected { id: id.clone() });
                self.no_suggestions.retain(|entry| entry != id);
                drop_row(&mut self.since, id);
            }
        }
    }

    /// The album came on the list of those suggested nothing; the first
    /// day stands.
    fn quiet_since(&mut self, id: &str, date: Option<Date>) {
        if let Some(date) = date
            && row(&self.since, id).is_none()
        {
            self.since.push((id.to_owned(), date));
        }
    }
}

/// One change to the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// "Not this one": the match is never suggested for the entry again.
    /// Without a day in a queue written before the days were kept.
    Decline {
        id: String,
        source: String,
        date: Option<Date>,
    },
    /// "Stop suggesting for this album".
    Stop { id: String, date: Option<Date> },
    /// "Suggest again": nothing is declined for the album any more.
    Resume { id: String },
    /// A look found a likely match for the album.
    Suggest {
        id: String,
        source: String,
        date: Date,
    },
    /// A later look found it no more.
    Unsuggest { id: String },
    /// The entry's link stopped working, a replacement was found for it,
    /// or the owner undid what Libri had put in its place.
    Break { id: String, row: Box<Broken> },
    /// "Keep anyway": the dead link stays, and is not brought up again.
    Keep { id: String, source: String },
    /// The link works again, or is gone from the entry.
    Mend { id: String },
    /// Libri put another link in the dead one's place.
    Relink { id: String, row: Relinked },
    /// The seasons were looked at after a relink that split them in
    /// another way.
    SplitSeen { id: String },
    /// The owner looked at the rows of these entries.
    Seen { ids: Vec<String> },
    /// The entry has another `source` now: what was declined for it and
    /// found about its old link says nothing any more.
    Connected { id: String },
    /// The entry was deleted: its rows go.
    Forget { id: String },
}

impl Edit {
    /// The entry it is about; none for a change to several.
    pub fn id(&self) -> Option<&str> {
        match self {
            Edit::Decline { id, .. }
            | Edit::Stop { id, .. }
            | Edit::Resume { id }
            | Edit::Suggest { id, .. }
            | Edit::Unsuggest { id }
            | Edit::Break { id, .. }
            | Edit::Keep { id, .. }
            | Edit::Mend { id }
            | Edit::Relink { id, .. }
            | Edit::SplitSeen { id }
            | Edit::Connected { id }
            | Edit::Forget { id } => Some(id),
            Edit::Seen { .. } => None,
        }
    }

    /// The edit in the offline queue (`pending.json`).
    pub fn to_json(&self) -> Value {
        let day = |date: &Option<Date>| date.map(|date| date.to_string());
        let value = |json: Json| serde_json::to_value(json).unwrap_or_default();
        match self {
            Edit::Decline { id, source, date } => {
                json!({"edit": "decline", "entryId": id, "source": source, "date": day(date)})
            }
            Edit::Stop { id, date } => {
                json!({"edit": "stop", "entryId": id, "date": day(date)})
            }
            Edit::Resume { id } => json!({"edit": "resume", "entryId": id}),
            Edit::Suggest { id, source, date } => {
                json!({"edit": "suggest", "entryId": id, "source": source, "date": date.to_string()})
            }
            Edit::Unsuggest { id } => json!({"edit": "unsuggest", "entryId": id}),
            Edit::Break { id, row } => {
                json!({"edit": "break", "entryId": id, "row": value(row.to_json())})
            }
            Edit::Keep { id, source } => {
                json!({"edit": "keep", "entryId": id, "source": source})
            }
            Edit::Mend { id } => json!({"edit": "mend", "entryId": id}),
            Edit::Relink { id, row } => {
                json!({"edit": "relink", "entryId": id, "row": value(row.to_json())})
            }
            Edit::SplitSeen { id } => json!({"edit": "splitSeen", "entryId": id}),
            Edit::Seen { ids } => json!({"edit": "seen", "entryIds": ids}),
            Edit::Connected { id } => json!({"edit": "connected", "entryId": id}),
            Edit::Forget { id } => json!({"edit": "forget", "entryId": id}),
        }
    }

    pub fn from_json(json: &Value) -> Option<Edit> {
        let edit = json["edit"].as_str()?;
        if edit == "seen" {
            let ids = json["entryIds"].as_array()?.iter();
            let ids = ids.filter_map(Value::as_str).map(str::to_owned).collect();
            return Some(Edit::Seen { ids });
        }
        let id = json["entryId"].as_str()?.to_owned();
        let source = || json["source"].as_str().map(str::to_owned);
        let date = json["date"].as_str().and_then(Date::parse);
        let row = || serde_json::from_value::<Json>(json["row"].clone()).ok();
        Some(match edit {
            "decline" => Edit::Decline {
                id,
                source: source()?,
                date,
            },
            "stop" => Edit::Stop { id, date },
            "resume" => Edit::Resume { id },
            "suggest" => Edit::Suggest {
                id,
                source: source()?,
                date: date?,
            },
            "unsuggest" => Edit::Unsuggest { id },
            "break" => Edit::Break {
                id,
                row: Box::new(Broken::from_json(&row()?)?),
            },
            "keep" => Edit::Keep {
                id,
                source: source()?,
            },
            "mend" => Edit::Mend { id },
            "relink" => Edit::Relink {
                id,
                row: Relinked::from_json(&row()?)?,
            },
            "splitSeen" => Edit::SplitSeen { id },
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
            Edit::Resume { .. } => format!("Suggest matches for {title} again"),
            Edit::Suggest { .. } => format!("Suggest an online match for {title}"),
            Edit::Unsuggest { .. } => format!("Drop the suggested match of {title}"),
            Edit::Break { .. } => format!("Note the broken link of {title}"),
            Edit::Keep { .. } => format!("Keep the link of {title}"),
            Edit::Mend { .. } => format!("Clear the link note of {title}"),
            Edit::Relink { .. } => format!("Note the new link of {title}"),
            Edit::SplitSeen { .. } => format!("Settle the season split of {title}"),
            Edit::Seen { .. } => "Mark online links as seen".to_owned(),
            Edit::Connected { .. } | Edit::Forget { .. } => {
                format!("Forget the declined matches of {title}")
            }
        }
    }
}

fn day(json: &Json, key: &str) -> Option<Date> {
    json.get(key)?.as_str().and_then(Date::parse)
}

fn id_at(json: &Json, key: &str) -> Option<String> {
    let id = json.get(key)?.as_str().filter(|id| !id.is_empty())?;
    Some(id.to_owned())
}

fn is_set(json: &Json, key: &str) -> bool {
    json.get(key).and_then(Json::as_bool) == Some(true)
}

/// A key written only while it is true.
fn flag(on: bool) -> Option<Json> {
    on.then_some(Json::Bool(true))
}

fn date_text(date: Date) -> Option<Json> {
    Some(Json::Text(date.to_string()))
}

impl Suggestion {
    fn to_json(&self) -> Json {
        object([
            ("source", Some(Json::Text(self.source.clone()))),
            ("found", date_text(self.found)),
            ("seen", flag(self.seen)),
        ])
    }

    fn from_json(json: &Json) -> Option<Suggestion> {
        Some(Suggestion {
            source: id_at(json, "source")?,
            found: day(json, "found")?,
            seen: is_set(json, "seen"),
        })
    }
}

impl Broken {
    fn to_json(&self) -> Json {
        let days = self.not_found.iter().map(|d| Json::Text(d.to_string()));
        object([
            ("source", Some(Json::Text(self.source.clone()))),
            ("not_found", Some(Json::List(days.collect()))),
            ("last_seen", Some(self.last_seen.to_json())),
            (
                "replacement",
                self.replacement.as_ref().map(Snapshot::to_json),
            ),
            ("seen", flag(self.seen)),
        ])
    }

    fn from_json(json: &Json) -> Option<Broken> {
        let days = json.get("not_found")?.items().iter();
        Some(Broken {
            source: id_at(json, "source")?,
            not_found: days
                .filter_map(Json::as_str)
                .filter_map(Date::parse)
                .collect(),
            last_seen: Snapshot::from_json(json.get("last_seen")?)?,
            replacement: json.get("replacement").and_then(Snapshot::from_json),
            seen: is_set(json, "seen"),
        })
    }
}

impl Relinked {
    fn to_json(&self) -> Json {
        object([
            ("from", Some(Json::Text(self.from.clone()))),
            ("to", Some(Json::Text(self.to.clone()))),
            ("reason", Some(Json::Text(self.reason.key().to_owned()))),
            ("date", date_text(self.date)),
            ("split", flag(self.split)),
            ("seen", flag(self.seen)),
        ])
    }

    fn from_json(json: &Json) -> Option<Relinked> {
        Some(Relinked {
            from: id_at(json, "from")?,
            to: id_at(json, "to")?,
            reason: json.get("reason")?.as_str().and_then(Reason::from_key)?,
            date: day(json, "date")?,
            split: is_set(json, "split"),
            seen: is_set(json, "seen"),
        })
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
    fn rows<T>(rows: &Rows<T>, to_json: impl Fn(&T) -> Json) -> Option<Json> {
        let written = rows.iter().map(|(id, row)| (id.clone(), to_json(row)));
        (!rows.is_empty()).then(|| Json::Object(written.collect()))
    }
    let lists = [
        (
            SINCE,
            rows(&matches.since, |date| Json::Text(date.to_string())),
        ),
        (SUGGESTIONS, rows(&matches.suggestions, Suggestion::to_json)),
        (BROKEN, rows(&matches.broken, Broken::to_json)),
        (RELINKED, rows(&matches.relinked, Relinked::to_json)),
        (
            KEPT,
            rows(&matches.kept, |source| Json::Text(source.clone())),
        ),
    ];
    for (key, list) in lists {
        root.extend(list.map(|list| (key.to_owned(), list)));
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
    fn rows<T>(
        json: &Json,
        key: &str,
        read: impl Fn(&Json) -> Option<T>,
    ) -> Result<Rows<T>, String> {
        let Some(listed) = json.get(key) else {
            return Ok(Vec::new());
        };
        let Json::Object(listed) = listed else {
            return Err(format!("matches.json: \"{key}\" is not an object"));
        };
        let rows = listed.iter().map(|(id, row)| match read(row) {
            Some(row) => Ok((id.clone(), row)),
            None => Err(format!("matches.json: \"{key}.{id}\" is not a row of it")),
        });
        rows.collect()
    }
    let text = |json: &Json| json.as_str().map(str::to_owned);
    matches.since = rows(&json, SINCE, |json| json.as_str().and_then(Date::parse))?;
    matches.suggestions = rows(&json, SUGGESTIONS, Suggestion::from_json)?;
    matches.broken = rows(&json, BROKEN, Broken::from_json)?;
    matches.relinked = rows(&json, RELINKED, Relinked::from_json)?;
    matches.kept = rows(&json, KEPT, text)?;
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
    /// Why GitHub's copy cannot be read, while it cannot: it stands, and
    /// the changes made here wait.
    pub unreadable: Option<String>,
    /// The file here could not be read at the start and was put aside; the
    /// owner is told once.
    pub aside: Option<Aside>,
}

impl Store {
    /// The file in `dir`, read when it is there. One that cannot be read
    /// is put aside, never written over.
    pub fn at(dir: &Path) -> Store {
        let path = dir.join(FILE);
        let (matches, aside) = match storage::read_or_aside(&path, decode) {
            Ok(matches) => (matches, None),
            Err(aside) => (None, Some(aside)),
        };
        // Still in its place, it is left alone for the session.
        let stuck = (aside.as_ref()).is_some_and(|aside| aside.kept_as.is_none());
        Store {
            matches: matches.unwrap_or_default(),
            path: (!stuck).then_some(path),
            aside,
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
        if matches != self.matches {
            self.matches = matches;
            self.save();
        }
        Ok(())
    }

    fn save(&self) {
        if let Some(path) = &self.path {
            storage::write_later(path, encode(&self.matches));
        }
    }

    /// The connection changed: nothing of the old repository's is kept
    /// for the conditional read.
    pub fn forget_remote(&mut self) {
        self.etag = None;
        self.fetching = false;
        self.unreadable = None;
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
            date: None,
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
            date: None,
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
        matches.apply(&Edit::Stop {
            id: IRISH.into(),
            date: None,
        });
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
                date: None,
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
            Edit::Stop {
                id: id(),
                date: None,
            },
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

        // A file of another version here is put aside, never written over.
        std::fs::write(&path, "{\"version\": 9}").unwrap();
        let mut store = Store::at(&dir.0);
        let aside = store.aside.clone().unwrap();
        assert!(store.apply(&decline("music/a", "deezer:album:1")));
        let kept = dir.path(&aside.kept_as.unwrap());
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "{\"version\": 9}");
        store.take_remote(Some(SAMPLE), &[]).unwrap();
        assert_eq!(read(), SAMPLE);
    }

    fn day(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    /// One row in each list, a snapshot of every type's details.
    fn full() -> Matches {
        let mut matches = Matches::default();
        let shown = crate::link_check::demo::evil_urges(12, "deezer:album:1", "Evil Urges");
        for edit in [
            Edit::Suggest {
                id: "music/a".into(),
                source: "deezer:album:7".into(),
                date: day("2026-12-20"),
            },
            Edit::Break {
                id: "music/b".into(),
                row: Box::new(Broken {
                    source: "deezer:album:1".into(),
                    not_found: vec![day("2026-12-14"), day("2026-12-21")],
                    last_seen: shown,
                    replacement: Some(crate::link_check::demo::severance(true, "tmdb:tv:2")),
                    seen: false,
                }),
            },
            Edit::Relink {
                id: "anime/c".into(),
                row: Relinked {
                    from: "anilist:1".into(),
                    to: "anilist:2".into(),
                    reason: Reason::Merged,
                    date: day("2026-12-12"),
                    split: true,
                    seen: false,
                },
            },
            Edit::Stop {
                id: "music/d".into(),
                date: Some(day("2026-11-02")),
            },
            Edit::Keep {
                id: "movies/e".into(),
                source: "tmdb:movie:9".into(),
            },
        ] {
            assert_eq!(Edit::from_json(&edit.to_json()), Some(edit.clone()));
            assert!(!edit.summary("Live").is_empty());
            matches.apply(&edit);
        }
        matches
    }

    #[test]
    fn what_the_checks_found_round_trips_to_the_same_bytes() {
        let matches = full();
        let text = encode(&matches);
        let back = decode(&text).unwrap();
        assert_eq!(back, matches);
        assert_eq!(encode(&back), text);
        for key in [
            "suggestions",
            "broken",
            "relinked",
            "last_seen",
            "not_found",
            "replacement",
        ] {
            assert!(text.contains(&format!("\"{key}\"")), "{key}");
        }
        // Nothing is written of a list without rows, nor of a file from
        // before the checks.
        assert_eq!(encode(&decode(SAMPLE).unwrap()), SAMPLE);
    }

    #[test]
    fn a_change_to_one_row_is_a_small_diff() {
        let mut matches = full();
        let before = encode(&matches);
        matches.apply(&Edit::Seen {
            ids: vec!["anime/c".into()],
        });
        let after = encode(&matches);
        let was: Vec<&str> = before.lines().collect();
        let changed = after.lines().filter(|line| !was.contains(line)).count();
        // Its line, and the comma of the one before it.
        assert!(changed <= 2, "{after}");
        assert_ne!(before, after);
        // Seen twice, or a row that is not there: the same bytes.
        matches.apply(&Edit::Seen {
            ids: vec!["anime/c".into(), "music/none".into()],
        });
        assert_eq!(encode(&matches), after);
    }

    #[test]
    fn findings_are_merged_into_a_missing_or_old_file() {
        let edit = Edit::Suggest {
            id: "music/a".into(),
            source: "deezer:album:7".into(),
            date: day("2026-12-20"),
        };
        let new = merged(None, std::slice::from_ref(&edit)).unwrap().unwrap();
        assert!(decode(&new).unwrap().suggestion("music/a").is_some());
        let old = merged(Some(SAMPLE), std::slice::from_ref(&edit))
            .unwrap()
            .unwrap();
        let after = decode(&old).unwrap();
        assert_eq!(after.declined(IRISH).len(), 2);
        assert!(after.suggestion("music/a").is_some());
        assert_eq!(merged(Some(&old), &[edit]), Ok(None), "found again");
    }
}
