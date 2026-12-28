//! `settings.json` beside `library.json` in the library repo (the phone's
//! DESIGN.md section 8, version 1; its `app_settings.dart` and
//! `settings_operations.dart`): the settings that are about the library
//! rather than one device, so the phone and the desktop agree on them. The
//! timeline default, the seasonal theme default and the default platform,
//! the languages read, whether music has the Composers tag group, which
//! of a movie's release dates is shown, what
//! Discover follows (the master switch, the unticked and ticked follows
//! per kind and the Not interested keys), and Just released: the day
//! Libri was last opened on either app (`last_opened`) and the titles
//! waiting on Home (`just_released`).
//!
//! The text is canonical like the library's: two-space indent, one
//! trailing newline, the keys in the phone's order, only the keys that
//! differ from the defaults, lists sorted. A new file is `{"version": 1}`.
//! A key this build does not know is kept and written back as read
//! (decided 2026-12-05 with the phone, so either app can write a key
//! before the other knows it): at the top level in its place after the
//! known key it followed, inside `games`, `books`, `music`, `movies`
//! and `upcoming` after the group's known keys, a kind of follow this build
//! does not know after the known kinds, and the fields of a
//! `just_released` item after its own (a later part of a season is
//! `{"id", "season", "part", "released", "shown"}`, in that order). Such a value is kept as parsed and
//! written in the canonical form, so its spacing may change and its
//! meaning does not.
//!
//! Sync: a change here is an [`Edit`], applied to this computer's copy at
//! once and queued beside the cover files (`covers::Change::Settings`).
//! When the commit is made the queued edits are merged into GitHub's copy
//! as it is then (`merged`, in `sync::commit`), so a change made on the
//! phone meanwhile is kept. That is the whole conflict rule of this file
//! (decided 2026-12-05): GitHub's copy, with this device's queued changes
//! made again on top, and never a "Keep mine / Keep GitHub's" question.
//! GitHub's copy is read with each sync check, and the edits still queued
//! are applied on top of it ([`Store::take_remote`]). `just_released` is
//! only ever changed by [`Edit::Open`], [`Edit::Found`] and
//! [`Edit::Dismiss`], which add and remove single items, so the merge is
//! per item: one removed on either device stays removed, and a new one
//! from either side is kept.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, SerializeSeq};
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::{Number, Value, json};

use crate::follows::Kind;
use crate::model::Date;
use crate::storage::{self, Aside};

pub const VERSION: u64 = 1;
/// The default platform until one is picked.
pub const DEFAULT_PLATFORM: &str = "PC";

/// The names the file uses, in one place: the phone's, and the only
/// lines to change should one of them be renamed.
pub mod names {
    pub const VERSION: &str = "version";
    pub const TIMELINE: &str = "timeline_default";
    pub const SEASONAL: &str = "seasonal_theme_default";
    pub const GAMES: &str = "games";
    pub const PLATFORM: &str = "default_platform";
    pub const BOOKS: &str = "books";
    pub const LANGUAGES: &str = "languages";
    pub const MUSIC: &str = "music";
    pub const COMPOSERS: &str = "composers";
    pub const MOVIES: &str = "movies";
    pub const RELEASE_DATES: &str = "release_dates";
    pub const UPCOMING: &str = "upcoming";
    pub const ENABLED: &str = "enabled";
    pub const UNFOLLOWED: &str = "unfollowed";
    pub const FOLLOWED: &str = "followed";
    pub const NOT_INTERESTED: &str = "not_interested";
    pub const HIDDEN_RELEASED: &str = "hidden_released";
    pub const LAST_OPENED: &str = "last_opened";
    pub const JUST_RELEASED: &str = "just_released";
    /// The fields of a `just_released` item.
    pub const ID: &str = "id";
    pub const SEASON: &str = "season";
    pub const PART: &str = "part";
    pub const RELEASED: &str = "released";
    pub const SHOWN: &str = "shown";

    /// The top-level keys, in the order they are written.
    pub const TOP: [&str; 10] = [
        VERSION,
        TIMELINE,
        SEASONAL,
        GAMES,
        BOOKS,
        MUSIC,
        MOVIES,
        UPCOMING,
        LAST_OPENED,
        JUST_RELEASED,
    ];
}

/// Which of a movie's release dates Coming soon, Home, Just released and
/// the details go by (Settings › Movies › Release dates;
/// `movies.release_dates`). The entry's `released` is never changed by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ReleaseDates {
    /// The date the movie opens in cinemas.
    Cinema,
    /// The date it can be rented or bought at home; a streaming premiere
    /// counts as digital.
    Digital,
    /// The first date, with both shown in the details. The default.
    #[default]
    Both,
}

impl ReleaseDates {
    pub const ALL: [ReleaseDates; 3] = [
        ReleaseDates::Cinema,
        ReleaseDates::Digital,
        ReleaseDates::Both,
    ];

    /// The value in the file.
    pub fn key(self) -> &'static str {
        match self {
            ReleaseDates::Cinema => "cinema",
            ReleaseDates::Digital => "digital",
            ReleaseDates::Both => "both",
        }
    }

    pub fn from_key(key: &str) -> Option<ReleaseDates> {
        ReleaseDates::ALL
            .into_iter()
            .find(|dates| dates.key() == key)
    }

    /// The segment's label in Settings.
    pub fn label(self) -> &'static str {
        match self {
            ReleaseDates::Cinema => "Cinema",
            ReleaseDates::Digital => "Digital",
            ReleaseDates::Both => "Both",
        }
    }
}

/// How long a title waits in `just_released` before it leaves on its own.
pub const SHOWN_DAYS: i64 = 7;

/// The key of an entry or of one of its seasons: "shows/dark-2017#3".
pub fn item_key(id: &str, season: Option<u32>) -> String {
    part_key(id, season, None)
}

/// The key of an entry, of one of its seasons, or of a later part of a
/// season, as in the phone's Not interested key: "anime/frieren#3.2" is
/// season 3, part 2. Season 0 is no season of the entry's split: new
/// episodes it has no season for (`new_episodes_key`).
pub fn part_key(id: &str, season: Option<u32>, part: Option<u32>) -> String {
    match (season, part) {
        (Some(0), Some(_)) => new_episodes_key(id),
        (Some(season), Some(part)) => format!("{id}#{season}.{part}"),
        (Some(season), None) => format!("{id}#{season}"),
        (None, _) => id.to_owned(),
    }
}

/// The key of a show's "New episodes" row, for episodes on their way that
/// the split its seasons are in has no season for: "anime/one-punch-man#new"
/// (the phone's `ComingPart.newEpisodesKey`).
pub fn new_episodes_key(id: &str) -> String {
    format!("{id}#new")
}

/// The first day a release still counts on `today`: the same day of the
/// month before, as the phone's `OpenLibri.monthBefore` counts it (a day
/// the shorter month lacks runs over into the next: March 31 gives
/// March 3).
pub fn month_before(today: Date) -> Date {
    let (year, month) = if today.month == 1 {
        (today.year - 1, 12)
    } else {
        (today.year, today.month - 1)
    };
    Date {
        year,
        month,
        day: 1,
    }
    .add_days(i64::from(today.day) - 1)
}

/// One title of `just_released`: something that came out since Libri was
/// last opened and still waits on Home. `shown` is the day it entered the
/// list on either app; it leaves [`SHOWN_DAYS`] days later.
///
/// A later part of a season ("Season 3, Part 2"; decided 2026-12-05 with
/// the phone) has `part` and `released` too. Parts are not in
/// `library.json` (the phone records them, `season_parts.json`), so the
/// item carries the part's day for the other app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The entry's id.
    pub id: String,
    /// The season's number, for a new season or a part of one.
    pub season: Option<u32>,
    /// The part's number within its season, for a later part.
    pub part: Option<u32>,
    /// The part's release day; `None` for an entry or a season, whose
    /// date is in `library.json`.
    pub released: Option<Date>,
    pub shown: Date,
    /// The fields this build does not know, written back as read, among
    /// them a `part` or a `released` that cannot be read. An item that has
    /// any is kept and never listed: it names something only a newer
    /// build can tell apart.
    extra: Vec<(String, Json)>,
}

impl Item {
    pub fn new(id: impl Into<String>, season: Option<u32>, shown: Date) -> Item {
        Item {
            id: id.into(),
            season,
            part: None,
            released: None,
            shown,
            extra: Vec::new(),
        }
    }

    /// The item a candidate becomes on `shown`; only a part keeps its
    /// date, which `library.json` does not hold.
    fn of(candidate: &Candidate, shown: Date) -> Item {
        Item {
            part: candidate.part,
            released: candidate.part.map(|_| candidate.released),
            ..Item::new(candidate.id.clone(), candidate.season, shown)
        }
    }

    /// Part `part` of `season`, out on `released`.
    pub fn part(
        id: impl Into<String>,
        season: u32,
        part: u32,
        released: Date,
        shown: Date,
    ) -> Item {
        Item {
            part: Some(part),
            released: Some(released),
            ..Item::new(id, Some(season), shown)
        }
    }

    /// What tells one item from another: the entry's id, "id#season" for
    /// a season, "id#season.part" for a part, and the unknown fields of
    /// an item that has any.
    pub fn key(&self) -> String {
        let plain = part_key(&self.id, self.season, self.part);
        if self.extra.is_empty() {
            return plain;
        }
        let extra = serde_json::to_string(&Json::Object(self.extra.clone())).unwrap_or_default();
        format!("{plain}+{extra}")
    }

    /// Whether this build knows what the item names. A part needs its
    /// season and its date.
    pub fn is_known(&self) -> bool {
        self.extra.is_empty()
            && (self.part.is_none() || (self.season.is_some() && self.released.is_some()))
    }

    /// Gone on `today`: [`SHOWN_DAYS`] days after it was first shown.
    pub fn expired_on(&self, today: Date) -> bool {
        today >= self.shown.add_days(SHOWN_DAYS)
    }

    fn to_json(&self) -> Json {
        let mut fields = vec![(names::ID.to_owned(), Json::Text(self.id.clone()))];
        if let Some(season) = self.season {
            fields.push((names::SEASON.to_owned(), Json::Number(season.into())));
        }
        if let Some(part) = self.part {
            fields.push((names::PART.to_owned(), Json::Number(part.into())));
        }
        if let Some(released) = self.released {
            fields.push((names::RELEASED.to_owned(), Json::Text(released.to_string())));
        }
        fields.push((names::SHOWN.to_owned(), Json::Text(self.shown.to_string())));
        fields.extend(self.extra.iter().cloned());
        Json::Object(fields)
    }

    /// `None` for anything that is not an item: no id, no readable day,
    /// or a season that is no number.
    fn from_json(json: &Json) -> Option<Item> {
        let Json::Object(fields) = json else {
            return None;
        };
        let season = match json.get(names::SEASON) {
            None | Some(Json::Null) => None,
            Some(season) => Some(u32::try_from(season.as_u64()?).ok()?),
        };
        // A part or a date that cannot be read stays as it is, among the
        // unknown fields, and the item is not listed.
        let part = json
            .get(names::PART)
            .and_then(Json::as_u64)
            .and_then(|part| u32::try_from(part).ok());
        let released = json
            .get(names::RELEASED)
            .and_then(Json::as_str)
            .and_then(Date::parse);
        let mut known = vec![names::ID, names::SEASON, names::SHOWN];
        known.extend(part.map(|_| names::PART));
        known.extend(released.map(|_| names::RELEASED));
        Some(Item {
            id: json.get(names::ID)?.as_str()?.to_owned(),
            season,
            part,
            released,
            shown: Date::parse(json.get(names::SHOWN)?.as_str()?)?,
            extra: fields
                .iter()
                .filter(|(key, _)| !known.contains(&key.as_str()))
                .cloned()
                .collect(),
        })
    }

    /// By id, then season (an entry before its seasons), then part (a
    /// season before its parts), then the rest.
    fn order(&self, other: &Item) -> std::cmp::Ordering {
        self.id
            .cmp(&other.id)
            .then_with(|| self.season.unwrap_or(0).cmp(&other.season.unwrap_or(0)))
            .then_with(|| self.part.unwrap_or(0).cmp(&other.part.unwrap_or(0)))
            .then_with(|| self.key().cmp(&other.key()))
    }
}

/// A title that may belong in `just_released`: its release day is exact
/// and has come. The edits judge it against the settings they land on.
/// `title` is for the commit message only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: String,
    pub season: Option<u32>,
    /// The part's number, for a later part of `season`.
    pub part: Option<u32>,
    pub released: Date,
    pub title: String,
}

impl Candidate {
    pub fn key(&self) -> String {
        part_key(&self.id, self.season, self.part)
    }

    fn to_json(&self) -> Value {
        let mut json = json!({"id": self.id, "released": self.released.to_string()});
        if let Some(season) = self.season {
            json["season"] = json!(season);
        }
        if let Some(part) = self.part {
            json["part"] = json!(part);
        }
        if !self.title.is_empty() {
            json["title"] = json!(self.title);
        }
        json
    }

    fn from_json(json: &Value) -> Option<Candidate> {
        Some(Candidate {
            id: json["id"].as_str()?.to_owned(),
            season: match &json["season"] {
                Value::Null => None,
                season => Some(u32::try_from(season.as_u64()?).ok()?),
            },
            part: match &json["part"] {
                Value::Null => None,
                part => Some(u32::try_from(part.as_u64()?).ok()?),
            },
            released: Date::parse(json["released"].as_str()?)?,
            title: json["title"].as_str().unwrap_or_default().to_owned(),
        })
    }
}

/// The file as the app holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// What a new plan's Timeline switch starts as.
    pub timeline: bool,
    /// What a new plan's Seasonal theme switch starts as.
    pub seasonal: bool,
    /// Pre-selected on a new game, and what dates a game in Discover.
    pub platform: Option<String>,
    /// The languages read, as ISO 639-1 codes; `None` until a device has
    /// written the list.
    pub languages: Option<Vec<String>>,
    /// Settings › Music › Composers tag group (`music.composers`): music
    /// has the Composers tag category although the library holds no
    /// composer tag yet. Off until turned on; a library that holds
    /// composer tags has the group whatever this says
    /// ([`composers_active`]).
    pub composers: bool,
    /// Which of a movie's dates is shown.
    pub release_dates: ReleaseDates,
    /// The master switch of Discover.
    pub enabled: bool,
    unfollowed: BTreeMap<Kind, BTreeSet<String>>,
    followed: BTreeMap<Kind, BTreeSet<String>>,
    /// The keys of the Coming soon rows marked Not interested.
    pub not_interested: BTreeSet<String>,
    /// The keys of the wanted titles taken off Coming soon and Home once
    /// they were out (Hide from Coming soon; `upcoming.hidden_released`):
    /// an entry's id, "id#season", or "id#season.part". It hides nothing
    /// that is still ahead (`upcoming::library_upcoming`).
    pub hidden_released: BTreeSet<String>,
    /// The local day Libri was last opened on either app, which Just
    /// released counts from; `None` until the first open that records it.
    pub last_opened: Option<Date>,
    /// The titles waiting on Home's Just released, by id then season.
    just_released: Vec<Item>,
    /// The top-level keys this build does not know, each with the known
    /// key it followed (`None` at the start of the file).
    extra: Vec<(Option<&'static str>, String, Json)>,
    /// The keys this build does not know inside `games`, `books`,
    /// `movies` and `upcoming`, by group, and the kinds of follow it does
    /// not know under "upcoming.unfollowed" and "upcoming.followed".
    group_extra: BTreeMap<String, Vec<(String, Json)>>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            timeline: false,
            seasonal: true,
            platform: Some(DEFAULT_PLATFORM.to_owned()),
            languages: None,
            composers: false,
            release_dates: ReleaseDates::Both,
            enabled: true,
            unfollowed: BTreeMap::new(),
            followed: BTreeMap::new(),
            not_interested: BTreeSet::new(),
            hidden_released: BTreeSet::new(),
            last_opened: None,
            just_released: Vec::new(),
            extra: Vec::new(),
            group_extra: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// The languages a found book must have an edition in: the file's
    /// list, or English until one is written.
    pub fn reading_languages(&self) -> Vec<String> {
        self.languages.clone().unwrap_or_else(|| vec!["en".into()])
    }

    /// Everything in `just_released`, also what this build cannot list.
    pub fn just_released(&self) -> &[Item] {
        &self.just_released
    }

    /// Puts `items` in `just_released` as they are, for a look at the
    /// list (`LIBRI_JUST_RELEASED`, the captures) and the tests.
    pub fn list_just_released(&mut self, items: Vec<Item>) {
        self.just_released = items;
        self.just_released.sort_by(Item::order);
    }

    /// The items of `just_released` this build can list.
    pub fn just_released_known(&self) -> impl Iterator<Item = &Item> {
        self.just_released.iter().filter(|item| item.is_known())
    }

    fn listed(map: &BTreeMap<Kind, BTreeSet<String>>, kind: Kind, id: &str) -> bool {
        map.get(&kind).is_some_and(|ids| ids.contains(id))
    }

    /// Whether the follow is on: on by default unless unticked, off by
    /// default unless ticked.
    pub fn is_followed(&self, kind: Kind, id: &str, default_on: bool) -> bool {
        if default_on {
            !Settings::listed(&self.unfollowed, kind, id)
        } else {
            Settings::listed(&self.followed, kind, id)
        }
    }

    /// Ticked although it is off by default.
    pub fn is_ticked(&self, kind: Kind, id: &str) -> bool {
        Settings::listed(&self.followed, kind, id)
    }

    fn put(map: &mut BTreeMap<Kind, BTreeSet<String>>, kind: Kind, id: &str, present: bool) {
        if present {
            map.entry(kind).or_default().insert(id.to_owned());
        } else if let Some(ids) = map.get_mut(&kind) {
            ids.remove(id);
            if ids.is_empty() {
                map.remove(&kind);
            }
        }
    }

    /// The candidates of a late find that `today` still lists: out, within
    /// the month, and not in the list already.
    fn found<'a>(&self, today: Date, candidates: &'a [Candidate]) -> Vec<&'a Candidate> {
        let from = month_before(today);
        let mut have: BTreeSet<String> = self.just_released.iter().map(Item::key).collect();
        candidates
            .iter()
            .filter(|c| c.released <= today && c.released >= from && have.insert(c.key()))
            .collect()
    }

    /// Makes the change. A follow is kept as the exception to its default,
    /// or in neither list when it is the default.
    pub fn apply(&mut self, edit: &Edit) {
        match edit {
            Edit::Timeline(on) => self.timeline = *on,
            Edit::Seasonal(on) => self.seasonal = *on,
            Edit::Platform(platform) => self.platform = platform.clone(),
            Edit::Composers(on) => self.composers = *on,
            Edit::ReleaseDates(dates) => self.release_dates = *dates,
            Edit::Enabled(on) => self.enabled = *on,
            Edit::Follow {
                kind,
                ids,
                on,
                default_on,
            } => {
                let exception = on != default_on;
                for id in ids {
                    Settings::put(&mut self.unfollowed, *kind, id, exception && !on);
                    Settings::put(&mut self.followed, *kind, id, exception && *on);
                }
            }
            Edit::Hide(key) => {
                self.not_interested.insert(key.clone());
            }
            Edit::Restore(key) => {
                self.not_interested.remove(key);
            }
            Edit::HideReleased(key) => {
                self.hidden_released.insert(key.clone());
            }
            Edit::ShowReleased(key) => {
                self.hidden_released.remove(key);
            }
            Edit::Open {
                today,
                candidates,
                gone,
            } => {
                let today = *today;
                let last = self.last_opened;
                self.just_released
                    .retain(|item| !item.expired_on(today) && !gone.contains(&item.key()));
                // The first open ever only records the day.
                if let Some(last) = last {
                    let from = month_before(today);
                    for c in candidates {
                        let key = c.key();
                        if c.released <= last
                            || c.released > today
                            || c.released < from
                            || gone.contains(&key)
                            || self.just_released.iter().any(|item| item.key() == key)
                        {
                            continue;
                        }
                        self.just_released.push(Item::of(c, today));
                    }
                }
                // Forward on every open, never back.
                if last.is_none_or(|last| today > last) {
                    self.last_opened = Some(today);
                }
                self.just_released.sort_by(Item::order);
            }
            Edit::Found { today, candidates } => {
                let added: Vec<Item> = self
                    .found(*today, candidates)
                    .into_iter()
                    .map(|c| Item::of(c, *today))
                    .collect();
                self.just_released.extend(added);
                self.just_released.sort_by(Item::order);
            }
            Edit::Dismiss { keys, .. } => {
                self.just_released
                    .retain(|item| !keys.contains(&item.key()));
            }
        }
    }
}

/// One change to the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Timeline(bool),
    Seasonal(bool),
    Platform(Option<String>),
    /// Settings › Music › Composers tag group.
    Composers(bool),
    /// Settings › Movies › Release dates.
    ReleaseDates(ReleaseDates),
    Enabled(bool),
    /// The follows `ids` of `kind` set `on`; `default_on` is what they are
    /// until changed (the kind's default, and the creator active).
    Follow {
        kind: Kind,
        ids: Vec<String>,
        on: bool,
        default_on: bool,
    },
    /// Not interested, by the row's key.
    Hide(String),
    Restore(String),
    /// Hide from Coming soon on a title that is out, by the row's key, and
    /// its Undo.
    HideReleased(String),
    ShowReleased(String),
    /// Libri was opened on `today` (the phone's `OpenLibri`): takes out of
    /// `just_released` what has waited its seven days and what is `gone`
    /// (started, dropped or deleted since; item keys), adds the
    /// `candidates` that came out since `last_opened`, and moves
    /// `last_opened` to `today`.
    ///
    /// The candidates are every title whose exact release day is within
    /// the last month, whatever `last_opened` said when the edit was
    /// made: they are judged against the settings the edit lands on, so
    /// one made again over GitHub's copy never brings back a title the
    /// other app already showed and removed. A title counts when
    /// `last_opened < released <= today`.
    Open {
        today: Date,
        candidates: Vec<Candidate>,
        gone: Vec<String>,
    },
    /// Titles whose exact release day was only found after it had passed
    /// (the phone's `AddJustReleased`): they count from `today`, the day
    /// they are found, while that is within a month of the release,
    /// whatever `last_opened` says.
    Found {
        today: Date,
        candidates: Vec<Candidate>,
    },
    /// Takes titles out of `just_released` by their item keys (the
    /// phone's `RemoveJustReleased`): Dismiss and Dismiss all, and a
    /// title that was started or added to a plan. `title` is for the
    /// summary of one.
    Dismiss {
        keys: Vec<String>,
        title: String,
    },
}

impl Edit {
    /// As `pending.json` keeps it, beside the cover file changes.
    pub fn to_json(&self) -> Value {
        let candidates =
            |list: &[Candidate]| list.iter().map(Candidate::to_json).collect::<Vec<_>>();
        match self {
            Edit::Timeline(on) => json!({"set": "timeline", "value": on}),
            Edit::Seasonal(on) => json!({"set": "seasonal", "value": on}),
            Edit::Platform(platform) => json!({"set": "platform", "value": platform}),
            Edit::Composers(on) => json!({"set": "composers", "value": on}),
            Edit::ReleaseDates(dates) => json!({"set": "release_dates", "value": dates.key()}),
            Edit::Enabled(on) => json!({"set": "enabled", "value": on}),
            Edit::Follow {
                kind,
                ids,
                on,
                default_on,
            } => json!({
                "set": "follow",
                "kind": kind.key(),
                "ids": ids,
                "value": on,
                "default": default_on,
            }),
            Edit::Hide(key) => json!({"set": "hide", "key": key}),
            Edit::Restore(key) => json!({"set": "restore", "key": key}),
            Edit::HideReleased(key) => json!({"set": "hide_released", "key": key}),
            Edit::ShowReleased(key) => json!({"set": "show_released", "key": key}),
            Edit::Open {
                today,
                candidates: list,
                gone,
            } => json!({
                "set": "open",
                "today": today.to_string(),
                "candidates": candidates(list),
                "gone": gone,
            }),
            Edit::Found {
                today,
                candidates: list,
            } => json!({
                "set": "found",
                "today": today.to_string(),
                "candidates": candidates(list),
            }),
            Edit::Dismiss { keys, title } => {
                json!({"set": "dismiss", "keys": keys, "title": title})
            }
        }
    }

    pub fn from_json(json: &Value) -> Option<Edit> {
        let on = || json["value"].as_bool();
        let key = || json["key"].as_str().map(str::to_owned);
        let today = || json["today"].as_str().and_then(Date::parse);
        let texts = |value: &Value| -> Vec<String> {
            let list = value.as_array().into_iter().flatten();
            list.filter_map(Value::as_str).map(str::to_owned).collect()
        };
        let candidates = || -> Vec<Candidate> {
            let list = json["candidates"].as_array().into_iter().flatten();
            list.filter_map(Candidate::from_json).collect()
        };
        Some(match json["set"].as_str()? {
            "timeline" => Edit::Timeline(on()?),
            "seasonal" => Edit::Seasonal(on()?),
            "platform" => Edit::Platform(json["value"].as_str().map(str::to_owned)),
            "composers" => Edit::Composers(on()?),
            "release_dates" => Edit::ReleaseDates(ReleaseDates::from_key(json["value"].as_str()?)?),
            "enabled" => Edit::Enabled(on()?),
            "follow" => Edit::Follow {
                kind: Kind::from_key(json["kind"].as_str()?)?,
                ids: json["ids"]
                    .as_array()?
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                on: on()?,
                default_on: json["default"].as_bool()?,
            },
            "hide" => Edit::Hide(key()?),
            "restore" => Edit::Restore(key()?),
            "hide_released" => Edit::HideReleased(key()?),
            "show_released" => Edit::ShowReleased(key()?),
            "open" => Edit::Open {
                today: today()?,
                candidates: candidates(),
                gone: texts(&json["gone"]),
            },
            "found" => Edit::Found {
                today: today()?,
                candidates: candidates(),
            },
            "dismiss" => Edit::Dismiss {
                keys: texts(&json["keys"]),
                title: json["title"].as_str().unwrap_or_default().to_owned(),
            },
            _ => return None,
        })
    }
}

/// JSON with its keys in the order given, both ways: `serde_json`'s own
/// map sorts them, the file's order is the phone's, and a key this build
/// does not know keeps its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Number(Number),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub(crate) fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub(crate) fn fields(&self) -> &[(String, Json)] {
        match self {
            Json::Object(fields) => fields,
            _ => &[],
        }
    }

    pub(crate) fn items(&self) -> &[Json] {
        match self {
            Json::List(items) => items,
            _ => &[],
        }
    }

    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Json::Text(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn as_u64(&self) -> Option<u64> {
        match self {
            Json::Number(value) => value.as_u64(),
            _ => None,
        }
    }
}

impl Serialize for Json {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Json::Null => serializer.serialize_unit(),
            Json::Bool(value) => serializer.serialize_bool(*value),
            Json::Number(value) => value.serialize(serializer),
            Json::Text(value) => serializer.serialize_str(value),
            Json::List(items) => {
                let mut list = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    list.serialize_element(item)?;
                }
                list.end()
            }
            Json::Object(fields) => {
                let mut map = serializer.serialize_map(Some(fields.len()))?;
                for (key, value) in fields {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Json, D::Error> {
        struct Read;

        impl<'de> Visitor<'de> for Read {
            type Value = Json;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("JSON")
            }

            fn visit_unit<E>(self) -> Result<Json, E> {
                Ok(Json::Null)
            }

            fn visit_bool<E>(self, value: bool) -> Result<Json, E> {
                Ok(Json::Bool(value))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Json, E> {
                Ok(Json::Number(value.into()))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Json, E> {
                Ok(Json::Number(value.into()))
            }

            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Json, E> {
                Number::from_f64(value)
                    .map(Json::Number)
                    .ok_or_else(|| E::custom("not a JSON number"))
            }

            fn visit_str<E>(self, value: &str) -> Result<Json, E> {
                Ok(Json::Text(value.to_owned()))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Json, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = list.next_element()? {
                    items.push(item);
                }
                Ok(Json::List(items))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
                let mut fields: Vec<(String, Json)> = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, Json>()? {
                    // A key written twice keeps its last value, as any
                    // JSON reader has it.
                    match fields.iter_mut().find(|(k, _)| *k == key) {
                        Some(field) => field.1 = value,
                        None => fields.push((key, value)),
                    }
                }
                Ok(Json::Object(fields))
            }
        }

        deserializer.deserialize_any(Read)
    }
}

fn texts<'a>(items: impl IntoIterator<Item = &'a String>) -> Json {
    Json::List(items.into_iter().cloned().map(Json::Text).collect())
}

/// The groups whose unknown keys are kept, with the keys this build
/// knows in each.
const GROUPS: [(&str, &[&str]); 5] = [
    (names::GAMES, &[names::PLATFORM]),
    (names::BOOKS, &[names::LANGUAGES]),
    (names::MUSIC, &[names::COMPOSERS]),
    (names::MOVIES, &[names::RELEASE_DATES]),
    (
        names::UPCOMING,
        &[
            names::ENABLED,
            names::UNFOLLOWED,
            names::FOLLOWED,
            names::NOT_INTERESTED,
            names::HIDDEN_RELEASED,
        ],
    ),
];

/// Where the unknown kinds of follow under `upcoming.<list>` are kept.
fn kinds_group(list: &str) -> String {
    format!("{}.{list}", names::UPCOMING)
}

/// The canonical text: what the phone's `encodeSettings` writes.
pub fn encode(settings: &Settings) -> String {
    let defaults = Settings::default();
    let field = |key: &str, value: Json| (key.to_owned(), value);
    // A group: its known keys, then the ones this build does not know;
    // left out when it holds nothing.
    let group = |name: &str, mut fields: Vec<(String, Json)>| {
        fields.extend(
            settings
                .group_extra
                .get(name)
                .into_iter()
                .flatten()
                .cloned(),
        );
        (!fields.is_empty()).then_some(Json::Object(fields))
    };
    let ids = |list: &str, map: &BTreeMap<Kind, BTreeSet<String>>| {
        let known = map
            .iter()
            .filter(|(_, ids)| !ids.is_empty())
            .map(|(kind, ids)| field(kind.key(), texts(ids)))
            .collect();
        group(&kinds_group(list), known)
    };

    let mut games = Vec::new();
    if settings.platform != defaults.platform {
        let platform = match &settings.platform {
            Some(platform) => Json::Text(platform.clone()),
            None => Json::Null,
        };
        games.push(field(names::PLATFORM, platform));
    }
    let mut books = Vec::new();
    if let Some(languages) = &settings.languages {
        let codes: BTreeSet<String> = languages.iter().map(|code| code.to_lowercase()).collect();
        books.push(field(names::LANGUAGES, texts(&codes)));
    }
    let mut music = Vec::new();
    if settings.composers != defaults.composers {
        music.push(field(names::COMPOSERS, Json::Bool(settings.composers)));
    }
    let mut movies = Vec::new();
    if settings.release_dates != defaults.release_dates {
        let dates = Json::Text(settings.release_dates.key().to_owned());
        movies.push(field(names::RELEASE_DATES, dates));
    }
    let mut upcoming = Vec::new();
    if settings.enabled != defaults.enabled {
        upcoming.push(field(names::ENABLED, Json::Bool(settings.enabled)));
    }
    if let Some(unfollowed) = ids(names::UNFOLLOWED, &settings.unfollowed) {
        upcoming.push(field(names::UNFOLLOWED, unfollowed));
    }
    if let Some(followed) = ids(names::FOLLOWED, &settings.followed) {
        upcoming.push(field(names::FOLLOWED, followed));
    }
    if !settings.not_interested.is_empty() {
        upcoming.push(field(
            names::NOT_INTERESTED,
            texts(&settings.not_interested),
        ));
    }
    if !settings.hidden_released.is_empty() {
        upcoming.push(field(
            names::HIDDEN_RELEASED,
            texts(&settings.hidden_released),
        ));
    }

    let mut known: Vec<(&str, Json)> = vec![(names::VERSION, Json::Number(VERSION.into()))];
    if settings.timeline != defaults.timeline {
        known.push((names::TIMELINE, Json::Bool(settings.timeline)));
    }
    if settings.seasonal != defaults.seasonal {
        known.push((names::SEASONAL, Json::Bool(settings.seasonal)));
    }
    for (name, fields) in [
        (names::GAMES, games),
        (names::BOOKS, books),
        (names::MUSIC, music),
        (names::MOVIES, movies),
        (names::UPCOMING, upcoming),
    ] {
        if let Some(fields) = group(name, fields) {
            known.push((name, fields));
        }
    }
    if let Some(day) = settings.last_opened {
        known.push((names::LAST_OPENED, Json::Text(day.to_string())));
    }
    if !settings.just_released.is_empty() {
        let mut items: Vec<&Item> = settings.just_released.iter().collect();
        items.sort_by(|a, b| a.order(b));
        let items = items.into_iter().map(Item::to_json).collect();
        known.push((names::JUST_RELEASED, Json::List(items)));
    }

    // The known keys in their order, each followed by the unknown ones
    // that followed it in the file.
    let mut root = Vec::new();
    let extras = |after: Option<&str>, root: &mut Vec<(String, Json)>| {
        let at = settings.extra.iter().filter(|(a, _, _)| *a == after);
        root.extend(at.map(|(_, key, value)| (key.clone(), value.clone())));
    };
    extras(None, &mut root);
    for name in names::TOP {
        if let Some(at) = known.iter().position(|(key, _)| *key == name) {
            root.push(field(name, known.swap_remove(at).1));
        }
        extras(Some(name), &mut root);
    }

    to_text(&Json::Object(root))
}

/// The text of a file beside the library: two-space indent and one
/// trailing newline.
pub(crate) fn to_text(json: &Json) -> String {
    let mut bytes = Vec::new();
    let mut serializer =
        Serializer::with_formatter(&mut bytes, PrettyFormatter::with_indent(b"  "));
    json.serialize(&mut serializer)
        .expect("JSON always serializes");
    let mut text = String::from_utf8(bytes).expect("serde_json writes UTF-8");
    text.push('\n');
    text
}

/// The texts of a list, the ones that are texts.
fn keys_of(value: Option<&Json>) -> BTreeSet<String> {
    let list = value.map(Json::items).unwrap_or_default().iter();
    list.filter_map(Json::as_str).map(str::to_owned).collect()
}

fn ids_of(value: Option<&Json>) -> BTreeMap<Kind, BTreeSet<String>> {
    let mut map = BTreeMap::new();
    for (key, list) in value.map(Json::fields).unwrap_or_default() {
        let (Some(kind), Json::List(list)) = (Kind::from_key(key), list) else {
            continue;
        };
        let ids: BTreeSet<String> = list
            .iter()
            .filter_map(Json::as_str)
            .map(str::to_owned)
            .collect();
        if !ids.is_empty() {
            map.insert(kind, ids);
        }
    }
    map
}

/// Reads the file's text. A key that is missing or of another shape is
/// its default, and a key this build does not know is kept and written
/// back on the next save, as on the phone. Text that is not a JSON
/// object, or a file of another version, is an error: the caller leaves
/// that file alone.
pub fn decode(text: &str) -> Result<Settings, String> {
    let json: Json = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let Json::Object(root) = &json else {
        return Err("settings.json is not a JSON object".into());
    };
    match json.get(names::VERSION) {
        None | Some(Json::Null) => {}
        Some(version) if version.as_u64() == Some(VERSION) => {}
        Some(version) => {
            let version = serde_json::to_string(version).unwrap_or_default();
            return Err(format!("settings.json version {version} is not supported"));
        }
    }
    let defaults = Settings::default();
    let at = |group: &str, key: &str| json.get(group).and_then(|group| group.get(key));

    let mut extra = Vec::new();
    let mut after = None;
    for (key, value) in root {
        match names::TOP.iter().find(|known| *known == key) {
            Some(known) => after = Some(*known),
            None => extra.push((after, key.clone(), value.clone())),
        }
    }
    let mut group_extra = BTreeMap::new();
    let mut keep = |name: String, unknown: Vec<(String, Json)>| {
        if !unknown.is_empty() {
            group_extra.insert(name, unknown);
        }
    };
    for (group, known) in GROUPS {
        let fields = json.get(group).map(Json::fields).unwrap_or_default();
        let unknown = fields
            .iter()
            .filter(|(key, _)| !known.contains(&key.as_str()));
        keep(group.to_owned(), unknown.cloned().collect());
    }
    // A kind of follow this build does not know keeps its ids.
    for list in [names::UNFOLLOWED, names::FOLLOWED] {
        let kinds = at(names::UPCOMING, list)
            .map(Json::fields)
            .unwrap_or_default();
        let unknown = kinds
            .iter()
            .filter(|(key, _)| Kind::from_key(key).is_none());
        keep(kinds_group(list), unknown.cloned().collect());
    }

    let mut just_released: Vec<Item> = json
        .get(names::JUST_RELEASED)
        .map(Json::items)
        .unwrap_or_default()
        .iter()
        .filter_map(Item::from_json)
        .collect();
    just_released.sort_by(Item::order);

    Ok(Settings {
        timeline: json
            .get(names::TIMELINE)
            .and_then(Json::as_bool)
            .unwrap_or(defaults.timeline),
        seasonal: json
            .get(names::SEASONAL)
            .and_then(Json::as_bool)
            .unwrap_or(defaults.seasonal),
        platform: match at(names::GAMES, names::PLATFORM) {
            None => defaults.platform,
            Some(platform) => platform.as_str().map(str::to_owned),
        },
        languages: match at(names::BOOKS, names::LANGUAGES) {
            Some(Json::List(codes)) => Some(
                codes
                    .iter()
                    .filter_map(Json::as_str)
                    .filter(|code| !code.is_empty())
                    .map(str::to_lowercase)
                    .collect(),
            ),
            _ => None,
        },
        composers: at(names::MUSIC, names::COMPOSERS)
            .and_then(Json::as_bool)
            .unwrap_or(defaults.composers),
        release_dates: at(names::MOVIES, names::RELEASE_DATES)
            .and_then(Json::as_str)
            .and_then(ReleaseDates::from_key)
            .unwrap_or_default(),
        enabled: at(names::UPCOMING, names::ENABLED)
            .and_then(Json::as_bool)
            .unwrap_or(defaults.enabled),
        unfollowed: ids_of(at(names::UPCOMING, names::UNFOLLOWED)),
        followed: ids_of(at(names::UPCOMING, names::FOLLOWED)),
        not_interested: keys_of(at(names::UPCOMING, names::NOT_INTERESTED)),
        hidden_released: keys_of(at(names::UPCOMING, names::HIDDEN_RELEASED)),
        last_opened: json
            .get(names::LAST_OPENED)
            .and_then(Json::as_str)
            .and_then(Date::parse),
        just_released,
        extra,
        group_extra,
    })
}

/// Whether the Composers tag category is active: Settings › Music has it
/// on, or the library holds a tag under it. Data is never hidden, so a
/// library with composer tags has the group whatever the setting says;
/// without either the category does not exist for the owner (no chip to
/// file a tag under, and no group anywhere, there being no tag to list).
pub fn composers_active(settings: &Settings, library: &crate::model::Library) -> bool {
    settings.composers || library.composers() > 0
}

/// `settings.json` in the folder of the library file: "settings.json" for
/// "library.json", "data/settings.json" for "data/library.json".
pub fn path_beside(library_path: &str) -> String {
    match library_path.rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/settings.json"),
        None => "settings.json".to_owned(),
    }
}

/// The file as a commit writes it: `theirs` (GitHub's copy, or `None`
/// with no file there) with `edits` made, or `None` when they change
/// nothing. A copy that cannot be read is an error and is left as it is.
pub fn merged(theirs: Option<&str>, edits: &[Edit]) -> Result<Option<String>, String> {
    let before = match theirs {
        Some(text) => decode(text)?,
        None => Settings::default(),
    };
    let mut after = before.clone();
    for edit in edits {
        after.apply(edit);
    }
    Ok((after != before).then(|| encode(&after)))
}

/// "Dune: Part Three" for one title, "3 titles" for more.
fn titles<'a>(named: impl IntoIterator<Item = &'a str>, count: usize) -> String {
    let named: Vec<&str> = named.into_iter().filter(|t| !t.is_empty()).collect();
    match (count, named.as_slice()) {
        (1, [title]) => (*title).to_owned(),
        (1, _) => "1 title".into(),
        _ => format!("{count} titles"),
    }
}

/// What a commit says a change was, for one that makes a commit of its
/// own; `name` is who or what a single follow is. `before` is the file
/// the change is made to, which says what an open lists.
pub fn summary(edit: &Edit, name: Option<&str>, before: &Settings) -> String {
    match edit {
        Edit::Timeline(true) => "Start new plans as a timeline".into(),
        Edit::Timeline(false) => "Start new plans without a timeline".into(),
        Edit::Seasonal(true) => "Turn on seasonal touches".into(),
        Edit::Seasonal(false) => "Turn off seasonal touches".into(),
        Edit::Platform(Some(platform)) => format!("Set the default platform to {platform}"),
        Edit::Platform(None) => "Set no default platform".into(),
        Edit::Composers(true) => "Turn on the Composers tag group".into(),
        Edit::Composers(false) => "Turn off the Composers tag group".into(),
        Edit::ReleaseDates(ReleaseDates::Cinema) => "Show movies by their cinema date".into(),
        Edit::ReleaseDates(ReleaseDates::Digital) => "Show movies by their digital date".into(),
        Edit::ReleaseDates(ReleaseDates::Both) => "Show movies by their first date".into(),
        Edit::Enabled(true) => "Turn on the check for new releases".into(),
        Edit::Enabled(false) => "Turn off the check for new releases".into(),
        Edit::Follow { kind, ids, on, .. } => {
            let verb = if *on { "Follow" } else { "Unfollow" };
            match (ids.as_slice(), name) {
                ([_], Some(name)) => format!("{verb} {name}"),
                ([id], None) => format!("{verb} {id}"),
                _ => format!("{verb} all {}", kind.label().to_lowercase()),
            }
        }
        Edit::Hide(key) => format!("Hide {} from Coming soon", name.unwrap_or(key.as_str())),
        Edit::Restore(key) => format!("Restore {} to Coming soon", name.unwrap_or(key.as_str())),
        Edit::HideReleased(key) => {
            format!("Take {} off Coming soon", name.unwrap_or(key.as_str()))
        }
        Edit::ShowReleased(key) => {
            format!("Put {} back in Coming soon", name.unwrap_or(key.as_str()))
        }
        Edit::Open {
            today, candidates, ..
        } => {
            let had: BTreeSet<String> = before.just_released.iter().map(Item::key).collect();
            let mut after = before.clone();
            after.apply(edit);
            let added: Vec<String> = after
                .just_released
                .iter()
                .map(Item::key)
                .filter(|key| !had.contains(key))
                .collect();
            if added.is_empty() {
                return format!("Open Libri on {today}");
            }
            let named = candidates
                .iter()
                .filter(|c| added.contains(&c.key()))
                .map(|c| c.title.as_str());
            format!("List {} as just released", titles(named, added.len()))
        }
        Edit::Found { today, candidates } => {
            let added = before.found(*today, candidates);
            let named = added.iter().map(|c| c.title.as_str());
            format!("List {} as just released", titles(named, added.len()))
        }
        Edit::Dismiss { keys, title } => {
            let had = before.just_released.iter();
            let count = had.filter(|item| keys.contains(&item.key())).count();
            format!("Take {} off just released", titles([title.as_str()], count))
        }
    }
}

/// The settings on the app: the copy on this computer and where it is
/// kept.
#[derive(Debug, Clone, Default)]
pub struct Store {
    pub settings: Settings,
    path: Option<PathBuf>,
    /// GitHub's ETag of the file, for the conditional read.
    pub etag: Option<String>,
    /// Whether the settings are more than a guess: read from this
    /// computer's file or from GitHub. Until then the daily check waits,
    /// since the defaults would follow everything the owner unticked.
    pub known: bool,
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
    /// The file `settings.json` in `dir`, read when it is there. One that
    /// cannot be read is put aside, never written over.
    pub fn at(dir: &Path) -> Store {
        let path = dir.join("settings.json");
        let (settings, aside) = match storage::read_or_aside(&path, decode) {
            Ok(settings) => (settings, None),
            Err(aside) => (None, Some(aside)),
        };
        // Still in its place, it is left alone for the session.
        let stuck = (aside.as_ref()).is_some_and(|aside| aside.kept_as.is_none());
        Store {
            known: settings.is_some(),
            settings: settings.unwrap_or_default(),
            path: (!stuck).then_some(path),
            aside,
            ..Store::default()
        }
    }

    /// Whether this computer has the file.
    pub fn on_disk(&self) -> bool {
        self.path.as_deref().is_some_and(Path::exists)
    }

    /// Makes `edit` here and writes the file; false when it changes
    /// nothing.
    pub fn apply(&mut self, edit: &Edit) -> bool {
        let before = self.settings.clone();
        self.settings.apply(edit);
        if self.settings == before {
            return false;
        }
        self.epoch += 1;
        self.save();
        true
    }

    /// GitHub's copy came (`None`: no file there), with the edits still
    /// queued for it: the settings are that copy with those on top. A copy
    /// that cannot be read leaves the settings as they are.
    pub fn take_remote(&mut self, text: Option<&str>, queued: &[Edit]) -> Result<bool, String> {
        let mut settings = match text {
            Some(text) => decode(text)?,
            None => Settings::default(),
        };
        for edit in queued {
            settings.apply(edit);
        }
        self.known = true;
        if settings == self.settings {
            return Ok(false);
        }
        self.settings = settings;
        self.save();
        Ok(true)
    }

    /// Writes the file as it is now.
    pub fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        storage::write_later(path, encode(&self.settings));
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
    use crate::storage::TempDir;

    /// The phone's sample (its DESIGN.md section 8), which its codec
    /// writes exactly so.
    const SAMPLE: &str = r#"{
  "version": 1,
  "timeline_default": true,
  "seasonal_theme_default": false,
  "games": {
    "default_platform": null
  },
  "books": {
    "languages": [
      "en",
      "sv"
    ]
  },
  "movies": {
    "release_dates": "digital"
  },
  "upcoming": {
    "enabled": false,
    "unfollowed": {
      "authors": [
        "j-k-rowling"
      ]
    },
    "followed": {
      "actors": [
        "jenna-ortega",
        "pedro-pascal"
      ]
    },
    "not_interested": [
      "movies/dune-part-three-2026",
      "shows/stranger-things-2016#5",
      "tmdb:movie:1234567"
    ]
  }
}
"#;

    fn follow(kind: Kind, id: &str, on: bool, default_on: bool) -> Edit {
        Edit::Follow {
            kind,
            ids: vec![id.into()],
            on,
            default_on,
        }
    }

    fn day(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    fn candidate(id: &str, season: Option<u32>, released: &str) -> Candidate {
        Candidate {
            id: id.into(),
            season,
            part: None,
            released: day(released),
            title: id.rsplit('/').next().unwrap_or(id).to_owned(),
        }
    }

    fn open(today: &str, candidates: &[Candidate]) -> Edit {
        Edit::Open {
            today: day(today),
            candidates: candidates.to_vec(),
            gone: Vec::new(),
        }
    }

    fn opened(last: &str) -> Settings {
        Settings {
            last_opened: Some(day(last)),
            ..Settings::default()
        }
    }

    fn keys(settings: &Settings) -> Vec<String> {
        settings.just_released().iter().map(Item::key).collect()
    }

    /// The phone's case (`app_settings_test.dart`, "a key this build does
    /// not know survives a save, where it was"), to the byte.
    #[test]
    fn unknown_keys_survive_a_save_where_they_were() {
        let text = r#"
{
  "first": [1, 2],
  "version": 1,
  "timeline_default": true,
  "later": {"b": 1, "a": null},
  "games": {"default_platform": "Switch 2", "handheld": true},
  "upcoming": {
    "unfollowed": {"authors": ["x"], "dragons": ["smaug"]},
    "followed": {"wizards": ["gandalf"]},
    "snooze": 3
  },
  "just_released": [
    {"id": "anime/frieren", "season": 3, "shown": "2026-12-01", "cut": "tv"}
  ],
  "tail": "end"
}
"#;
        let mut settings = decode(text).unwrap();
        assert!(settings.timeline);
        assert_eq!(settings.platform.as_deref(), Some("Switch 2"));
        // An item with a field this build does not know is kept, not
        // listed.
        assert_eq!(settings.just_released().len(), 1);
        assert_eq!(settings.just_released_known().count(), 0);
        // Another setting changes; everything unknown is written back.
        settings.apply(&Edit::Seasonal(false));
        let saved = encode(&settings);
        assert_eq!(
            saved,
            r#"{
  "first": [
    1,
    2
  ],
  "version": 1,
  "timeline_default": true,
  "later": {
    "b": 1,
    "a": null
  },
  "seasonal_theme_default": false,
  "games": {
    "default_platform": "Switch 2",
    "handheld": true
  },
  "upcoming": {
    "unfollowed": {
      "authors": [
        "x"
      ],
      "dragons": [
        "smaug"
      ]
    },
    "followed": {
      "wizards": [
        "gandalf"
      ]
    },
    "snooze": 3
  },
  "just_released": [
    {
      "id": "anime/frieren",
      "season": 3,
      "shown": "2026-12-01",
      "cut": "tv"
    }
  ],
  "tail": "end"
}
"#
        );
        assert_eq!(encode(&decode(&saved).unwrap()), saved);
        assert_ne!(decode(&saved).unwrap(), Settings::default());
        // A queued change merged into such a copy on GitHub keeps them too.
        let merged = merged(Some(&saved), &[Edit::Hide("tmdb:movie:1".into())]);
        let merged = merged.unwrap().expect("a change");
        for kept in ["\"first\"", "\"later\"", "\"handheld\"", "\"dragons\""] {
            assert!(merged.contains(kept), "{kept} in {merged}");
        }
        assert!(merged.contains("\"snooze\": 3") && merged.contains("\"cut\": \"tv\""));
    }

    /// The phone's sample (its DESIGN.md section 8).
    #[test]
    fn last_opened_and_just_released_are_written_last_the_list_sorted() {
        let mut settings = opened("2026-12-01");
        settings.just_released = vec![
            Item::new("games/rayman-legends-retold-2026", None, day("2026-12-05")),
            Item::new("anime/frieren-2023", Some(2), day("2026-12-01")),
            Item::new("anime/frieren-2023", None, day("2026-12-03")),
        ];
        settings.apply(&open("2026-12-05", &[]));
        let text = encode(&settings);
        assert_eq!(
            text,
            r#"{
  "version": 1,
  "last_opened": "2026-12-05",
  "just_released": [
    {
      "id": "anime/frieren-2023",
      "shown": "2026-12-03"
    },
    {
      "id": "anime/frieren-2023",
      "season": 2,
      "shown": "2026-12-01"
    },
    {
      "id": "games/rayman-legends-retold-2026",
      "shown": "2026-12-05"
    }
  ]
}
"#
        );
        assert_eq!(decode(&text).unwrap(), settings);
        // Something that is no item is left out: no id, no day, a season
        // that is no number.
        let odd = r#"{"just_released": [{"shown": "2026-12-01"}, {"id": "a"},
            {"id": "a", "shown": "2026-12"}, {"id": "a", "season": "2", "shown": "2026-12-01"},
            7, {"id": "b", "season": null, "shown": "2026-12-01"}], "last_opened": "soon"}"#;
        let odd = decode(odd).unwrap();
        assert_eq!(keys(&odd), ["b"]);
        assert_eq!(odd.last_opened, None);
    }

    /// The phone's case (`app_settings_test.dart`, "a later part of a
    /// season: part and released beside season"), to the byte.
    #[test]
    fn a_later_part_has_part_and_released_beside_its_season() {
        let text = r#"{
  "version": 1,
  "just_released": [
    {
      "id": "anime/frieren",
      "season": 3,
      "shown": "2026-12-04"
    },
    {
      "id": "anime/frieren",
      "season": 3,
      "part": 2,
      "released": "2026-12-03",
      "shown": "2026-12-05"
    },
    {
      "id": "anime/frieren",
      "season": 3,
      "part": 3,
      "shown": "2026-12-05"
    },
    {
      "id": "anime/frieren",
      "season": 4,
      "shown": "2026-12-05",
      "part": "two",
      "released": "soon",
      "cut": "tv"
    }
  ]
}
"#;
        let settings = decode(text).unwrap();
        let part = &settings.just_released()[1];
        assert_eq!(part.key(), "anime/frieren#3.2");
        assert_eq!((part.season, part.part), (Some(3), Some(2)));
        assert_eq!(part.released, Some(day("2026-12-03")));
        assert_eq!(part.shown, day("2026-12-05"));
        // A part with no date, or with fields that cannot be read, is
        // kept as it is and not listed; so are the fields nobody knows.
        let known: Vec<String> = settings.just_released_known().map(Item::key).collect();
        assert_eq!(known, ["anime/frieren#3", "anime/frieren#3.2"]);
        assert_eq!(encode(&settings), text);
    }

    #[test]
    fn parts_sort_after_their_season_and_before_the_next() {
        let shown = day("2026-12-05");
        let part = |season, part| Item::part("anime/b", season, part, day("2026-12-03"), shown);
        let mut settings = Settings::default();
        settings.list_just_released(vec![
            Item::new("anime/c", None, shown),
            part(3, 10),
            Item::new("anime/b", Some(4), shown),
            part(3, 2),
            Item::new("anime/b", Some(3), shown),
            Item::new("anime/b", None, shown),
            part(1, 2),
        ]);
        let written = decode(&encode(&settings)).unwrap();
        assert_eq!(
            keys(&written),
            [
                "anime/b",
                "anime/b#1.2",
                "anime/b#3",
                "anime/b#3.2",
                "anime/b#3.10",
                "anime/b#4",
                "anime/c"
            ]
        );
    }

    /// A part is its own item, by id, season and part: dismissing it, or
    /// its season, takes out that one alone, on either device.
    #[test]
    fn a_part_merges_as_its_own_item() {
        let (shown, out) = (day("2026-12-04"), day("2026-12-03"));
        let mut theirs = opened("2026-12-04");
        theirs.list_just_released(vec![
            Item::new("anime/frieren", Some(3), shown),
            Item::part("anime/frieren", 3, 2, out, shown),
            Item::part("anime/frieren", 3, 3, out, shown),
        ]);
        // This computer dismisses part 2; the phone's copy has all three,
        // and the season is found again on this computer's open.
        let ours = [
            Edit::Dismiss {
                keys: vec!["anime/frieren#3.2".into()],
                title: "Frieren · Season 3, Part 2".into(),
            },
            open(
                "2026-12-05",
                &[candidate("anime/frieren", Some(3), "2026-12-05")],
            ),
        ];
        assert_eq!(
            summary(&ours[0], None, &theirs),
            "Take Frieren · Season 3, Part 2 off just released"
        );
        let text = merged(Some(&encode(&theirs)), &ours).unwrap().unwrap();
        let after = decode(&text).unwrap();
        assert_eq!(keys(&after), ["anime/frieren#3", "anime/frieren#3.3"]);
        // The part kept its own date and day through the merge.
        let kept = &after.just_released()[1];
        assert_eq!((kept.released, kept.shown), (Some(out), shown));
        // Dismissing the season leaves its part.
        let mut after = after;
        after.apply(&Edit::Dismiss {
            keys: vec!["anime/frieren#3".into()],
            title: String::new(),
        });
        assert_eq!(keys(&after), ["anime/frieren#3.3"]);
    }

    /// The same part found by both apps is one item: the phone listed it
    /// yesterday, this computer's open finds it too, from an older copy.
    #[test]
    fn a_part_found_by_both_apps_is_one_item() {
        let part = Candidate {
            part: Some(2),
            ..candidate("anime/frieren", Some(3), "2026-12-03")
        };
        assert_eq!(part.key(), "anime/frieren#3.2");
        // The phone's open, on Dec 4.
        let mut theirs = opened("2026-12-01");
        theirs.apply(&open("2026-12-04", std::slice::from_ref(&part)));
        assert_eq!(
            theirs.just_released(),
            [Item::part(
                "anime/frieren",
                3,
                2,
                day("2026-12-03"),
                day("2026-12-04")
            )]
        );
        // This computer's, on Dec 5, queued against the copy of Dec 1 and
        // made again on GitHub's: the edit travels with the part.
        let ours = open("2026-12-05", std::slice::from_ref(&part));
        assert_eq!(Edit::from_json(&ours.to_json()), Some(ours.clone()));
        let mut mine = opened("2026-12-01");
        mine.apply(&ours);
        assert_eq!(keys(&mine), ["anime/frieren#3.2"]);
        let text = merged(Some(&encode(&theirs)), &[ours]).unwrap().unwrap();
        let after = decode(&text).unwrap();
        assert_eq!(keys(&after), ["anime/frieren#3.2"]);
        let item = &after.just_released()[0];
        assert_eq!(item.shown, day("2026-12-04"), "the day it was first shown");
        assert_eq!(item.released, Some(day("2026-12-03")));
        assert!(text.contains(
            r#"      "season": 3,
      "part": 2,
      "released": "2026-12-03",
      "shown": "2026-12-04""#
        ));
        // Its season, out the same day, is another item beside it.
        let season = candidate("anime/frieren", Some(3), "2026-12-03");
        let mut both = opened("2026-12-01");
        both.apply(&open("2026-12-05", &[part, season]));
        assert_eq!(keys(&both), ["anime/frieren#3", "anime/frieren#3.2"]);
        assert_eq!(both.just_released()[0].released, None);
    }

    #[test]
    fn the_three_release_dates_values_read_and_write() {
        for (dates, text) in [
            (ReleaseDates::Cinema, Some("cinema")),
            (ReleaseDates::Digital, Some("digital")),
            (ReleaseDates::Both, None),
        ] {
            let mut settings = Settings::default();
            settings.apply(&Edit::ReleaseDates(dates));
            let written = encode(&settings);
            match text {
                Some(text) => assert!(written.contains(&format!("\"release_dates\": \"{text}\""))),
                // Both is the default and leaves the file.
                None => assert_eq!(written, "{\n  \"version\": 1\n}\n"),
            }
            assert_eq!(decode(&written).unwrap().release_dates, dates);
            assert_eq!(ReleaseDates::from_key(dates.key()), Some(dates));
        }
        // "both" written out reads as Both, and so does a value from
        // another build.
        for text in ["both", "streaming"] {
            let file = format!("{{\"movies\": {{\"release_dates\": \"{text}\"}}}}");
            assert_eq!(decode(&file).unwrap().release_dates, ReleaseDates::Both);
        }
    }

    #[test]
    fn a_month_back_is_the_phones() {
        assert_eq!(month_before(day("2026-12-05")), day("2026-11-05"));
        assert_eq!(month_before(day("2027-01-31")), day("2026-12-31"));
        // Dart's DateTime(2026, 2, 31) is March 3.
        assert_eq!(month_before(day("2026-03-31")), day("2026-03-03"));
    }

    #[test]
    fn an_open_lists_what_came_out_after_last_opened_within_a_month() {
        let candidates = [
            candidate("movies/before", None, "2026-11-30"),
            candidate("movies/the-day-itself", None, "2026-12-01"),
            candidate("movies/after", None, "2026-12-02"),
            candidate("shows/severance", Some(3), "2026-12-05"),
            candidate("movies/tomorrow", None, "2026-12-06"),
        ];
        let mut settings = opened("2026-12-01");
        let edit = open("2026-12-05", &candidates);
        assert_eq!(
            summary(&edit, None, &settings),
            "List 2 titles as just released"
        );
        settings.apply(&edit);
        assert_eq!(keys(&settings), ["movies/after", "shows/severance#3"]);
        assert_eq!(settings.last_opened, Some(day("2026-12-05")));
        assert!(
            settings
                .just_released()
                .iter()
                .all(|item| item.shown == day("2026-12-05"))
        );
        // The same day again changes nothing, so nothing is written.
        let again = settings.clone();
        settings.apply(&edit);
        assert_eq!(settings, again);
        assert_eq!(summary(&edit, None, &settings), "Open Libri on 2026-12-05");

        // At most a month ago, however long Libri was closed.
        let mut long_closed = opened("2026-06-01");
        long_closed.apply(&open(
            "2026-12-05",
            &[
                candidate("games/too-old", None, "2026-11-04"),
                candidate("games/a-month-ago", None, "2026-11-05"),
            ],
        ));
        assert_eq!(keys(&long_closed), ["games/a-month-ago"]);

        // The first open ever only records the day.
        let mut first = Settings::default();
        first.apply(&open("2026-12-05", &candidates));
        assert!(first.just_released().is_empty());
        assert_eq!(first.last_opened, Some(day("2026-12-05")));

        // An older open never moves the day back.
        first.apply(&open("2026-12-03", &[]));
        assert_eq!(first.last_opened, Some(day("2026-12-05")));
    }

    #[test]
    fn an_item_leaves_dismissed_gone_or_after_seven_days() {
        let mut settings = opened("2026-12-01");
        let candidates = [
            candidate("games/one", None, "2026-12-02"),
            candidate("games/two", None, "2026-12-03"),
            candidate("shows/three", Some(2), "2026-12-04"),
        ];
        settings.apply(&open("2026-12-05", &candidates));
        assert_eq!(keys(&settings).len(), 3);

        // Dismiss: one, by its key.
        let dismiss = Edit::Dismiss {
            keys: vec!["games/one".into()],
            title: "One".into(),
        };
        assert_eq!(
            summary(&dismiss, None, &settings),
            "Take One off just released"
        );
        settings.apply(&dismiss);
        assert_eq!(keys(&settings), ["games/two", "shows/three#2"]);
        // It cannot come back, the same day or the next: it came out on
        // or before last_opened.
        settings.apply(&open("2026-12-05", &candidates));
        settings.apply(&open("2026-12-06", &candidates));
        assert_eq!(keys(&settings), ["games/two", "shows/three#2"]);

        // Started, dropped or deleted since: the open takes it out and
        // does not list it again.
        settings.apply(&Edit::Open {
            today: day("2026-12-06"),
            candidates: candidates.to_vec(),
            gone: vec!["shows/three#2".into()],
        });
        assert_eq!(keys(&settings), ["games/two"]);

        // Seven days after it was first shown, whichever app opens.
        settings.apply(&open("2026-12-11", &[]));
        assert_eq!(keys(&settings), ["games/two"]);
        settings.apply(&open("2026-12-12", &[]));
        assert!(settings.just_released().is_empty());

        // Dismiss all.
        let mut all = opened("2026-12-01");
        all.apply(&open("2026-12-05", &candidates));
        let dismiss_all = Edit::Dismiss {
            keys: keys(&all),
            title: String::new(),
        };
        assert_eq!(
            summary(&dismiss_all, None, &all),
            "Take 3 titles off just released"
        );
        all.apply(&dismiss_all);
        assert!(all.just_released().is_empty());
    }

    #[test]
    fn a_date_found_late_counts_from_the_day_it_is_found() {
        let mut settings = opened("2026-12-05");
        let found = Edit::Found {
            today: day("2026-12-05"),
            candidates: vec![
                // Out before last_opened, found today.
                candidate("movies/late", None, "2026-11-20"),
                candidate("movies/too-old", None, "2026-11-01"),
                candidate("movies/ahead", None, "2026-12-09"),
            ],
        };
        assert_eq!(
            summary(&found, None, &settings),
            "List late as just released"
        );
        settings.apply(&found);
        assert_eq!(keys(&settings), ["movies/late"]);
        assert_eq!(settings.just_released()[0].shown, day("2026-12-05"));
        let once = settings.clone();
        settings.apply(&found);
        assert_eq!(settings, once, "listed once");
    }

    /// The merge is per item: what one device removed stays removed, and
    /// a new item from either side is kept.
    #[test]
    fn just_released_merges_per_item() {
        let candidates = [
            candidate("games/one", None, "2026-12-02"),
            candidate("games/two", None, "2026-12-03"),
        ];
        // Both devices start from the same file with two titles listed.
        let mut base = opened("2026-12-01");
        base.apply(&open("2026-12-04", &candidates));
        // The phone dismissed One and listed a season found late.
        let mut theirs = base.clone();
        theirs.apply(&Edit::Dismiss {
            keys: vec!["games/one".into()],
            title: String::new(),
        });
        theirs.apply(&Edit::Found {
            today: day("2026-12-04"),
            candidates: vec![candidate("shows/three", Some(2), "2026-11-30")],
        });
        // This computer, on the old copy, dismissed Two and opened again
        // the next day, when a movie had come out.
        let ours = [
            Edit::Dismiss {
                keys: vec!["games/two".into()],
                title: String::new(),
            },
            open(
                "2026-12-05",
                &[
                    candidates[0].clone(),
                    candidates[1].clone(),
                    candidate("movies/four", None, "2026-12-05"),
                ],
            ),
        ];
        let text = merged(Some(&encode(&theirs)), &ours)
            .unwrap()
            .expect("a change");
        let after = decode(&text).unwrap();
        assert_eq!(keys(&after), ["movies/four", "shows/three#2"]);
        assert_eq!(after.last_opened, Some(day("2026-12-05")));
    }

    /// The conflict rule of this file: GitHub's copy, with this device's
    /// queued changes made again on top. Nothing of the local copy that
    /// was not a queued change survives, and nothing is asked.
    #[test]
    fn a_conflict_takes_githubs_copy_with_the_queue_on_top() {
        let dir = TempDir::new("shared-conflict");
        let mut store = Store::at(&dir.0);
        // Local changes: one already pushed in an earlier life and since
        // undone on the phone (not in the queue), one still queued.
        store.apply(&Edit::Timeline(true));
        let queued = Edit::ReleaseDates(ReleaseDates::Digital);
        store.apply(&queued);
        // GitHub's copy changed the same setting and others meanwhile.
        let theirs = "{\n  \"version\": 1,\n  \"seasonal_theme_default\": false,\n  \
                      \"movies\": {\n    \"release_dates\": \"cinema\"\n  },\n  \
                      \"last_opened\": \"2026-12-04\"\n}\n";
        assert_eq!(
            store.take_remote(Some(theirs), std::slice::from_ref(&queued)),
            Ok(true)
        );
        let settings = &store.settings;
        assert!(!settings.timeline, "not queued: GitHub's value");
        assert!(!settings.seasonal, "GitHub's change");
        assert_eq!(settings.last_opened, Some(day("2026-12-04")));
        assert_eq!(settings.release_dates, ReleaseDates::Digital, "the queue");
        // The commit writes the same thing.
        let text = merged(Some(theirs), &[queued]).unwrap().expect("a change");
        assert_eq!(decode(&text).unwrap(), store.settings);
    }

    #[test]
    fn the_phones_sample_round_trips_to_the_same_bytes() {
        let settings = decode(SAMPLE).unwrap();
        assert!(settings.timeline && !settings.seasonal && !settings.enabled);
        assert_eq!(settings.platform, None);
        assert_eq!(settings.reading_languages(), ["en", "sv"]);
        assert!(!settings.is_followed(Kind::Authors, "j-k-rowling", true));
        assert!(settings.is_followed(Kind::Actors, "pedro-pascal", false));
        assert!(settings.not_interested.contains("tmdb:movie:1234567"));
        assert_eq!(encode(&settings), SAMPLE);
    }

    /// `music.composers`: written only while on, right after `books`,
    /// and read back; off, or anything that is no boolean, is the default
    /// and leaves the file without the key. A key this build does not
    /// know inside `music` is kept after it.
    #[test]
    fn the_composers_switch_is_written_only_while_on_after_books() {
        // Without the key: off, and the file is written as it was.
        let without = decode(SAMPLE).unwrap();
        assert!(!without.composers);
        assert_eq!(encode(&without), SAMPLE);
        assert!(!SAMPLE.contains("\"music\""));

        // With it: on, to the same bytes, between books and movies.
        let with = SAMPLE.replace(
            "  \"movies\": {",
            "  \"music\": {\n    \"composers\": true\n  },\n  \"movies\": {",
        );
        let settings = decode(&with).unwrap();
        assert!(settings.composers);
        assert_eq!(encode(&settings), with);
        let mut on = without.clone();
        on.apply(&Edit::Composers(true));
        assert_eq!(on, settings);
        assert_eq!(encode(&on), with);
        // Off again: the key and its section are gone.
        on.apply(&Edit::Composers(false));
        assert_eq!(encode(&on), SAMPLE);

        // Alone in a new file.
        let mut fresh = Settings::default();
        fresh.apply(&Edit::Composers(true));
        assert_eq!(
            encode(&fresh),
            "{\n  \"version\": 1,\n  \"music\": {\n    \"composers\": true\n  }\n}\n"
        );

        // A written false, and a value that is no boolean, read as off and
        // are not written back.
        for value in ["false", "\"yes\"", "null", "1"] {
            let file = format!("{{\"version\": 1, \"music\": {{\"composers\": {value}}}}}");
            let read = decode(&file).unwrap();
            assert!(!read.composers, "{value}");
            assert_eq!(encode(&read), "{\n  \"version\": 1\n}\n", "{value}");
        }

        // A key of a newer build inside `music` stays, after the known one,
        // also with the switch off.
        let newer = "{\n  \"version\": 1,\n  \"music\": {\n    \"composers\": true,\n    \"conductors\": true\n  }\n}\n";
        let mut read = decode(newer).unwrap();
        assert_eq!(encode(&read), newer);
        read.apply(&Edit::Composers(false));
        assert_eq!(
            encode(&read),
            "{\n  \"version\": 1,\n  \"music\": {\n    \"conductors\": true\n  }\n}\n"
        );

        // Merged into GitHub's copy like any edit, the phone's change kept.
        let theirs = "{\n  \"version\": 1,\n  \"timeline_default\": true\n}\n";
        assert_eq!(
            merged(Some(theirs), &[Edit::Composers(true)])
                .unwrap()
                .as_deref(),
            Some(
                "{\n  \"version\": 1,\n  \"timeline_default\": true,\n  \"music\": {\n    \"composers\": true\n  }\n}\n"
            )
        );
        assert_eq!(
            merged(Some(theirs), &[Edit::Composers(false)]).unwrap(),
            None
        );
        assert_eq!(
            summary(&Edit::Composers(true), None, &Settings::default()),
            "Turn on the Composers tag group"
        );
        assert_eq!(
            summary(&Edit::Composers(false), None, &Settings::default()),
            "Turn off the Composers tag group"
        );
    }

    /// The group is active with the setting on or with a composer tag in
    /// the library, and only then.
    #[test]
    fn composers_is_active_with_the_setting_or_with_a_tag() {
        use crate::model::{Library, TagCategory};
        let off = Settings::default();
        let on = Settings {
            composers: true,
            ..Settings::default()
        };
        let empty = Library::default();
        let mut holding = Library::default();
        holding
            .tags
            .insert(TagCategory::Composers, vec!["beethoven".into()]);
        assert_eq!(holding.composers(), 1);
        assert_eq!(empty.composers(), 0);
        assert!(!composers_active(&off, &empty));
        assert!(composers_active(&on, &empty));
        assert!(composers_active(&off, &holding), "data is never hidden");
        assert!(composers_active(&on, &holding));
    }

    #[test]
    fn the_defaults_are_a_file_with_only_its_version() {
        assert_eq!(encode(&Settings::default()), "{\n  \"version\": 1\n}\n");
        assert_eq!(decode("{\"version\": 1}").unwrap(), Settings::default());
        // A file from before the version key is version 1.
        assert_eq!(decode("{}").unwrap(), Settings::default());
    }

    #[test]
    fn another_version_or_no_object_is_refused() {
        assert!(decode("{\"version\": 2}").is_err());
        assert!(decode("[]").is_err());
        assert!(decode("not json").is_err());
    }

    #[test]
    fn keys_are_written_in_the_phones_order_whatever_order_they_came_in() {
        let shuffled = r#"{"upcoming": {"not_interested": ["b", "a"], "enabled": false},
            "books": {"languages": ["sv", "EN", "en"]}, "unknown": 1, "version": 1,
            "seasonal_theme_default": false}"#;
        let text = encode(&decode(shuffled).unwrap());
        let order: Vec<usize> = [
            "\"version\"",
            "\"seasonal_theme_default\"",
            "\"books\"",
            "\"upcoming\"",
            "\"enabled\"",
            "\"not_interested\"",
        ]
        .iter()
        .map(|key| text.find(key).unwrap_or_else(|| panic!("no {key}")))
        .collect();
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{text}");
        assert!(text.contains("\"unknown\": 1"), "an unknown key is kept");
        assert!(text.contains("\"en\",\n      \"sv\""), "sorted, once each");
        assert!(text.contains("\"a\",\n      \"b\""), "{text}");
    }

    /// Hide from Coming soon has a list of its own, after Not interested's.
    #[test]
    fn a_released_title_hidden_from_coming_soon_is_listed_on_its_own() {
        let mut settings = Settings::default();
        settings.apply(&Edit::Hide("tmdb:movie:1".into()));
        for key in ["movies/werwulf-2026", "anime/frieren#3.1"] {
            settings.apply(&Edit::HideReleased(key.into()));
        }
        let text = encode(&settings);
        assert!(
            text.contains(
                "    \"not_interested\": [\n      \"tmdb:movie:1\"\n    ],\n    \
                 \"hidden_released\": [\n      \"anime/frieren#3.1\",\n      \
                 \"movies/werwulf-2026\"\n    ]"
            ),
            "{text}"
        );
        assert_eq!(decode(&text).unwrap(), settings);
        let title = Some("Werwulf");
        let hide = Edit::HideReleased("movies/werwulf-2026".into());
        let show = Edit::ShowReleased("movies/werwulf-2026".into());
        assert_eq!(
            summary(&hide, title, &settings),
            "Take Werwulf off Coming soon"
        );
        assert_eq!(
            summary(&show, title, &settings),
            "Put Werwulf back in Coming soon"
        );
        settings.apply(&show);
        settings.apply(&Edit::ShowReleased("anime/frieren#3.1".into()));
        assert!(!encode(&settings).contains("hidden_released"));
    }

    #[test]
    fn a_follow_is_kept_as_the_exception_to_its_default() {
        let mut settings = Settings::default();
        // Unticking what is on by default.
        settings.apply(&follow(Kind::Authors, "stephen-king", false, true));
        assert!(!settings.is_followed(Kind::Authors, "stephen-king", true));
        assert!(encode(&settings).contains("\"unfollowed\""));
        // Ticking it again is the default: it leaves the file.
        settings.apply(&follow(Kind::Authors, "stephen-king", true, true));
        assert_eq!(settings, Settings::default());
        // Ticking what is off by default.
        settings.apply(&follow(Kind::Actors, "pedro-pascal", true, false));
        assert!(settings.is_ticked(Kind::Actors, "pedro-pascal"));
        assert!(encode(&settings).contains("\"followed\""));
        settings.apply(&follow(Kind::Actors, "pedro-pascal", false, false));
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn a_setting_back_at_its_default_leaves_the_file() {
        let mut settings = Settings::default();
        for edit in [
            Edit::Timeline(true),
            Edit::Seasonal(false),
            Edit::Platform(None),
            Edit::Enabled(false),
            Edit::Hide("tmdb:movie:1".into()),
        ] {
            settings.apply(&edit);
        }
        assert!(encode(&settings).contains("\"default_platform\": null"));
        for edit in [
            Edit::Timeline(false),
            Edit::Seasonal(true),
            Edit::Platform(Some("PC".into())),
            Edit::Enabled(true),
            Edit::Restore("tmdb:movie:1".into()),
        ] {
            settings.apply(&edit);
        }
        assert_eq!(encode(&settings), "{\n  \"version\": 1\n}\n");
    }

    #[test]
    fn every_edit_reads_back_from_the_queue() {
        let edits = [
            Edit::Timeline(true),
            Edit::Seasonal(false),
            Edit::Platform(None),
            Edit::Platform(Some("Steam Deck".into())),
            Edit::Enabled(false),
            follow(Kind::Series, "movies/halo", false, true),
            Edit::Hide("shows/severance-2022#3".into()),
            Edit::Restore("tmdb:movie:1".into()),
            Edit::HideReleased("movies/werwulf-2026".into()),
            Edit::ShowReleased("shows/severance-2022#3".into()),
            Edit::ReleaseDates(ReleaseDates::Cinema),
            Edit::Composers(true),
            Edit::Composers(false),
            Edit::Open {
                today: day("2026-12-05"),
                candidates: vec![
                    candidate("movies/one", None, "2026-12-02"),
                    candidate("shows/two", Some(3), "2026-12-03"),
                ],
                gone: vec!["shows/three#2".into()],
            },
            Edit::Found {
                today: day("2026-12-05"),
                candidates: vec![candidate("movies/one", None, "2026-12-02")],
            },
            Edit::Dismiss {
                keys: vec!["movies/one".into(), "shows/two#3".into()],
                title: "One".into(),
            },
        ];
        for edit in edits {
            assert_eq!(Edit::from_json(&edit.to_json()), Some(edit));
        }
    }

    #[test]
    fn queued_edits_are_merged_into_githubs_copy() {
        // The phone unfollowed an author meanwhile; this computer hid a
        // title and unfollowed an artist.
        let theirs = "{\n  \"version\": 1,\n  \"upcoming\": {\n    \"unfollowed\": {\n      \
                      \"authors\": [\n        \"j-k-rowling\"\n      ]\n    }\n  }\n}\n";
        let edits = [
            Edit::Hide("tmdb:movie:1".into()),
            follow(Kind::Artists, "adele", false, true),
        ];
        let text = merged(Some(theirs), &edits).unwrap().expect("a change");
        let settings = decode(&text).unwrap();
        assert!(!settings.is_followed(Kind::Authors, "j-k-rowling", true));
        assert!(!settings.is_followed(Kind::Artists, "adele", true));
        assert!(settings.not_interested.contains("tmdb:movie:1"));
        // Made already (a lost answer): nothing to write.
        assert_eq!(merged(Some(&text), &edits), Ok(None));
        // No file and nothing but defaults: none is made.
        assert_eq!(merged(None, &[Edit::Timeline(false)]), Ok(None));
        assert!(merged(None, &edits).unwrap().is_some());
        // Another version is left alone.
        assert!(merged(Some("{\"version\": 2}"), &edits).is_err());
    }

    #[test]
    fn the_store_writes_each_change_and_takes_githubs_copy_under_the_queue() {
        let dir = TempDir::new("shared-store");
        let mut store = Store::at(&dir.0);
        assert!(!store.known && !store.on_disk());
        let hide = Edit::Hide("tmdb:movie:1".into());
        assert!(store.apply(&hide));
        assert!(!store.apply(&hide), "the same again changes nothing");
        assert_eq!(store.epoch, 1);
        let read = Store::at(&dir.0);
        assert!(read.known);
        assert!(read.settings.not_interested.contains("tmdb:movie:1"));
        // GitHub's copy has the phone's change; the hide is still queued.
        let theirs = encode(&{
            let mut settings = Settings::default();
            settings.apply(&Edit::Timeline(true));
            settings
        });
        assert_eq!(
            store.take_remote(Some(&theirs), std::slice::from_ref(&hide)),
            Ok(true)
        );
        assert!(store.settings.timeline);
        assert!(store.settings.not_interested.contains("tmdb:movie:1"));
        // Unreadable: kept as it is.
        assert!(store.take_remote(Some("{\"version\": 9}"), &[]).is_err());
        assert!(store.settings.timeline);
        // No file on GitHub is the defaults.
        assert_eq!(store.take_remote(None, &[]), Ok(true));
        assert_eq!(store.settings, Settings::default());
    }

    #[test]
    fn a_file_here_that_cannot_be_read_is_put_aside_and_told() {
        for broken in ["{\"version\": 9}", "{\"version\": 1,"] {
            let dir = TempDir::new("shared-aside");
            let path = dir.path("settings.json");
            std::fs::write(&path, broken).unwrap();
            let mut store = Store::at(&dir.0);
            assert!(!store.known, "the defaults are a guess");
            let aside = store.aside.clone().unwrap();
            assert_eq!(aside.name, "settings.json");
            assert!(store.apply(&Edit::Timeline(true)));
            let kept = dir.path(&aside.kept_as.unwrap());
            assert_eq!(std::fs::read_to_string(kept).unwrap(), broken);
            assert!(Store::at(&dir.0).aside.is_none(), "a new file is there");
        }
    }

    #[test]
    fn the_file_sits_beside_the_library() {
        assert_eq!(path_beside("library.json"), "settings.json");
        assert_eq!(path_beside("data/library.json"), "data/settings.json");
    }

    #[test]
    fn a_change_names_itself_for_its_commit() {
        let edit = follow(Kind::Authors, "stephen-king", false, true);
        assert_eq!(
            summary(&edit, Some("Stephen King"), &Settings::default()),
            "Unfollow Stephen King"
        );
        let all = Edit::Follow {
            kind: Kind::Actors,
            ids: vec!["a".into(), "b".into()],
            on: true,
            default_on: false,
        };
        assert_eq!(
            summary(&all, None, &Settings::default()),
            "Follow all actors"
        );
        assert_eq!(
            summary(
                &Edit::Hide("k".into()),
                Some("Dune: Part Three"),
                &Settings::default()
            ),
            "Hide Dune: Part Three from Coming soon"
        );
    }
}
