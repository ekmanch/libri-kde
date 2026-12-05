//! A movie's release dates by kind (the phone's DESIGN.md 10c,
//! `lib/data/lookup/movie_dates.dart` and the movie half of
//! `release_check.dart`): the earliest date in cinemas anywhere and the
//! earliest digital date anywhere, either of which may be unknown.
//! Settings › Movies › Release dates (`movies.release_dates` in
//! `settings.json`) picks which one Coming soon, Home, Just released and
//! the details go by ([`shown_release`]).
//!
//! The dates are kept on this computer in `movie_dates.json` under the
//! cache folder, by lookup id, in the phone's form
//! (`{"dates": {"tmdb:movie:1": {"cinema": "2026-12-18", "digital":
//! "2027-02"}}}`) with the day they were last asked for, and never in
//! `library.json`, whose `released` stays the first release anywhere
//! whatever the setting. A cleared cache means no dates until the next
//! check, and every movie shows its `released` until then.
//!
//! Once a day the check asks TMDB's `/movie/{id}/release_dates` about
//! every movie of the library linked to a lookup that is not out yet or
//! has no date, and about one out within the last [`DIGITAL_WINDOW`] days
//! whose digital date is unknown or still ahead, so a digital date that
//! follows the cinemas is learned. It writes nothing to the library:
//! the release date check that would is the phone's alone for now.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lookup::store::JsonFile;
use crate::lookup::{FailureKind, Service};
use crate::model::{Date, Entry, Library, MediaType, Released};
use crate::shared::ReleaseDates;

/// How long after its first release a movie is still asked about, for
/// its digital date.
pub const DIGITAL_WINDOW: i64 = 180;

/// A movie's dates by kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MovieDates {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cinema: Option<Released>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digital: Option<Released>,
}

impl MovieDates {
    /// The earlier of the two; `None` when neither is known.
    pub fn first(self) -> Option<Released> {
        match (self.cinema, self.digital) {
            (Some(cinema), Some(digital)) => {
                if digital.available_from() < cinema.available_from() {
                    Some(digital)
                } else {
                    Some(cinema)
                }
            }
            (cinema, digital) => cinema.or(digital),
        }
    }

    pub fn is_empty(self) -> bool {
        self.cinema.is_none() && self.digital.is_none()
    }

    fn from_json(json: &Value) -> MovieDates {
        let date = |key: &str| json[key].as_str().and_then(Released::parse);
        MovieDates {
            cinema: date("cinema"),
            digital: date("digital"),
        }
    }

    fn to_json(self) -> Value {
        let mut json = json!({});
        if let Some(cinema) = self.cinema {
            json["cinema"] = json!(cinema.to_string());
        }
        if let Some(digital) = self.digital {
            json["digital"] = json!(digital.to_string());
        }
        json
    }
}

/// The date shown for a title whose `released` (the first release
/// anywhere) is given, with the movie's dates on this computer and the
/// Release dates setting: Cinema shows the cinema date, Digital the
/// digital date, Both the first; a date the setting asks for that is not
/// known falls back to `released`. Anything that is not a movie has no
/// dates and shows `released`.
pub fn shown_release(
    released: Option<Released>,
    dates: Option<MovieDates>,
    setting: ReleaseDates,
) -> Option<Released> {
    match setting {
        ReleaseDates::Cinema => dates.and_then(|d| d.cinema).or(released),
        ReleaseDates::Digital => dates.and_then(|d| d.digital).or(released),
        ReleaseDates::Both => released,
    }
}

/// The movies whose shown date is not their `released`, by entry id,
/// under the Release dates setting picked: what the lists of what is
/// coming go by. Empty under Both, where every movie shows `released`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picked(BTreeMap<String, Released>);

impl Picked {
    pub fn of(library: &Library, dates: &Store, setting: ReleaseDates) -> Picked {
        if setting == ReleaseDates::Both {
            return Picked::default();
        }
        let movies = library.entries.iter();
        Picked(
            movies
                .filter_map(|entry| {
                    let shown = dates.shown(entry, setting)?;
                    (Some(shown) != entry.released).then(|| (entry.id.clone(), shown))
                })
                .collect(),
        )
    }

    /// The date `entry` goes by: a movie's picked date, else its own.
    pub fn released(&self, entry: &Entry) -> Option<Released> {
        self.0.get(&entry.id).copied().or(entry.released)
    }

    /// False only when the date `entry` goes by is known and ahead.
    pub fn is_released_on(&self, entry: &Entry, today: Date) -> bool {
        self.released(entry).is_none_or(|r| r.is_released_on(today))
    }
}

/// "In cinemas Dec 18 · Digital Feb 2027" for a movie whose dates by kind
/// are both known, for the details under Both; else `None`.
pub fn both_label(dates: Option<MovieDates>, today: Date) -> Option<String> {
    let dates = dates?;
    let label = |released| crate::screens::library::short_release(released, today);
    Some(format!(
        "In cinemas {} · Digital {}",
        label(dates.cinema?),
        label(dates.digital?)
    ))
}

/// Whether the check asks about `entry` on `today`: a movie linked to a
/// lookup that is not out yet by its own date, or has none; or one out
/// within [`DIGITAL_WINDOW`] days whose digital date (`dates`, as
/// recorded) is not known or still ahead.
pub fn is_asked(entry: &Entry, today: Date, dates: Option<MovieDates>) -> bool {
    if entry.media != MediaType::Movies || entry.source.is_none() {
        return false;
    }
    let Some(released) = entry.released.filter(|r| r.is_released_on(today)) else {
        return true;
    };
    let recent = released.available_from() >= today.add_days(-DIGITAL_WINDOW);
    let digital = dates.and_then(|d| d.digital);
    recent && digital.is_none_or(|digital| !digital.is_released_on(today))
}

/// What a check came back with: the dates it learned, by lookup id, and
/// whether every movie got an answer (else the day is not recorded and
/// the next look asks again).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Checked {
    pub dates: BTreeMap<String, MovieDates>,
    pub complete: bool,
}

/// Asks the lookup about each of `sources` (lookup ids). A provider
/// offline or refusing ends the run; a server error leaves that movie
/// for the next one.
pub fn check(sources: &[String], lookups: &Service) -> Checked {
    let mut checked = Checked {
        dates: BTreeMap::new(),
        complete: true,
    };
    for id in sources {
        let Some(source) = lookups.source_of(id).filter(|s| s.is_configured()) else {
            continue;
        };
        match source.movie_dates(id) {
            Ok(Some(dates)) if !dates.is_empty() => {
                checked.dates.insert(id.clone(), dates);
            }
            Ok(_) => {}
            Err(failure) => {
                if matches!(
                    failure.kind,
                    FailureKind::Offline | FailureKind::RateLimited
                ) {
                    checked.complete = false;
                    break;
                }
                // A 404 or a bad answer is nothing learned about this
                // movie; a server error is no answer at all.
                if failure.is_transient() {
                    checked.complete = false;
                }
            }
        }
    }
    checked
}

/// The dates on this computer: `movie_dates.json`.
#[derive(Debug, Clone, Default)]
pub struct Store {
    dates: BTreeMap<String, MovieDates>,
    /// The day every movie asked about last got an answer.
    checked: Option<Date>,
    file: Option<JsonFile>,
    /// A check is out.
    pub checking: bool,
}

impl Store {
    /// The file under the cache folder `cache`, read when it is there;
    /// kept nowhere with `None`.
    pub fn at(cache: Option<&Path>) -> Store {
        let file = cache.map(|dir| JsonFile(dir.join("movie_dates.json")));
        let json = file.as_ref().and_then(JsonFile::read);
        let mut store = Store {
            file,
            ..Store::default()
        };
        if let Some(json) = json {
            if let Some(dates) = json["dates"].as_object() {
                store.dates = dates
                    .iter()
                    .filter(|(_, value)| value.is_object())
                    .map(|(id, value)| (id.clone(), MovieDates::from_json(value)))
                    .collect();
            }
            store.checked = json["checked"].as_str().and_then(Date::parse);
        }
        store
    }

    /// The store with these dates and no file, for the tests and the
    /// mock runs.
    pub fn with(dates: impl IntoIterator<Item = (String, MovieDates)>) -> Store {
        Store {
            dates: dates.into_iter().collect(),
            ..Store::default()
        }
    }

    /// The dates of the movie with this lookup id.
    pub fn get(&self, source: Option<&str>) -> Option<MovieDates> {
        self.dates.get(source?).copied()
    }

    /// The dates of `entry`, a movie linked to a lookup.
    pub fn of(&self, entry: &Entry) -> Option<MovieDates> {
        if entry.media != MediaType::Movies {
            return None;
        }
        self.get(entry.source.as_deref())
    }

    /// The date `entry` goes by under `setting`: a movie's picked date,
    /// anything else its own.
    pub fn shown(&self, entry: &Entry, setting: ReleaseDates) -> Option<Released> {
        shown_release(entry.released, self.of(entry), setting)
    }

    /// Whether a check is due on `today`: none finished that day, and
    /// none is out.
    pub fn is_due(&self, today: Date) -> bool {
        !self.checking && self.checked != Some(today)
    }

    /// The lookup ids the check asks about on `today`.
    pub fn asked(&self, library: &Library, today: Date) -> Vec<String> {
        library
            .entries
            .iter()
            .filter(|entry| is_asked(entry, today, self.of(entry)))
            .filter_map(|entry| entry.source.clone())
            .collect()
    }

    /// A check came back on `today`: its dates are kept and the file
    /// written. True when a date changed.
    pub fn take(&mut self, checked: Checked, today: Date) -> bool {
        self.checking = false;
        let mut changed = false;
        for (id, dates) in checked.dates {
            changed |= self.dates.insert(id, dates) != Some(dates);
        }
        if checked.complete && self.checked != Some(today) {
            self.checked = Some(today);
        } else if !changed {
            return false;
        }
        self.save();
        changed
    }

    /// Records dates found along the way (Discover dates a found movie by
    /// them); true when one changed.
    pub fn record(&mut self, found: impl IntoIterator<Item = (String, MovieDates)>) -> bool {
        let mut changed = false;
        for (id, dates) in found {
            if !dates.is_empty() {
                changed |= self.dates.insert(id, dates) != Some(dates);
            }
        }
        if changed {
            self.save();
        }
        changed
    }

    fn save(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let dates: serde_json::Map<String, Value> = self
            .dates
            .iter()
            .map(|(id, dates)| (id.clone(), dates.to_json()))
            .collect();
        let mut json = json!({"dates": dates});
        if let Some(checked) = self.checked {
            json["checked"] = json!(checked.to_string());
        }
        if let Err(error) = file.write(&json) {
            eprintln!("libri: {} could not be written: {error}", file.0.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::TempDir;

    fn date(text: &str) -> Option<Released> {
        Released::parse(text)
    }

    fn day(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    fn dates(cinema: &str, digital: &str) -> MovieDates {
        MovieDates {
            cinema: date(cinema),
            digital: date(digital),
        }
    }

    fn movie(released: &str, source: Option<&str>) -> Entry {
        let mut entry = crate::model::codec::decode(crate::fixtures::LIBRARY_JSON)
            .unwrap()
            .entries
            .into_iter()
            .find(|e| e.media == MediaType::Movies)
            .unwrap();
        entry.released = date(released);
        entry.source = source.map(str::to_owned);
        entry
    }

    #[test]
    fn the_setting_picks_the_date_shown() {
        let released = date("2026-12-18");
        let both = Some(dates("2026-12-18", "2027-02"));
        assert_eq!(
            shown_release(released, both, ReleaseDates::Cinema),
            date("2026-12-18")
        );
        assert_eq!(
            shown_release(released, both, ReleaseDates::Digital),
            date("2027-02")
        );
        assert_eq!(shown_release(released, both, ReleaseDates::Both), released);
        // A date the setting asks for that is not known: `released`.
        let cinema_only = Some(dates("2026-12-18", ""));
        assert_eq!(
            shown_release(released, cinema_only, ReleaseDates::Digital),
            released
        );
        // No dates at all (not a movie, or never asked): `released`.
        for setting in ReleaseDates::ALL {
            assert_eq!(shown_release(released, None, setting), released);
        }
        // Straight to streaming: the first date is the digital one.
        assert_eq!(dates("2026-12-18", "2026-11").first(), date("2026-11"));
        assert_eq!(dates("", "2026-11").first(), date("2026-11"));
        assert_eq!(dates("", "").first(), None);
    }

    #[test]
    fn the_details_name_both_dates_when_both_are_known() {
        let today = day("2026-12-05");
        assert_eq!(
            both_label(Some(dates("2026-12-18", "2027-02")), today).as_deref(),
            Some("In cinemas Dec 18 · Digital Feb 2027")
        );
        assert_eq!(both_label(Some(dates("2026-12-18", "")), today), None);
        assert_eq!(both_label(None, today), None);
    }

    #[test]
    fn a_movie_is_asked_until_its_digital_date_is_behind_it() {
        let today = day("2026-12-05");
        let linked = Some("tmdb:movie:1");
        assert!(is_asked(&movie("2026-12-18", linked), today, None));
        assert!(is_asked(&movie("", linked), today, None));
        assert!(!is_asked(&movie("2026-12-18", None), today, None));
        // Out a month ago: asked for its digital date until that is out.
        let out = movie("2026-11-05", linked);
        assert!(is_asked(&out, today, None));
        assert!(is_asked(
            &out,
            today,
            Some(dates("2026-11-05", "2027-01-10"))
        ));
        assert!(!is_asked(
            &out,
            today,
            Some(dates("2026-11-05", "2026-12-01"))
        ));
        // Out longer ago than the window.
        assert!(!is_asked(&movie("2026-01-05", linked), today, None));
        // Not a movie.
        let mut game = movie("2026-12-18", linked);
        game.media = MediaType::Games;
        assert!(!is_asked(&game, today, None));
    }

    #[test]
    fn the_file_is_the_phones_and_remembers_the_day() {
        let dir = TempDir::new("movie-dates");
        let mut store = Store::at(Some(&dir.0));
        let today = day("2026-12-05");
        assert!(store.is_due(today));
        let learned = Checked {
            dates: [("tmdb:movie:1".to_owned(), dates("2026-12-18", "2027-02"))].into(),
            complete: true,
        };
        assert!(store.take(learned.clone(), today));
        assert!(!store.is_due(today));
        assert!(
            !store.take(learned, today),
            "the same again changes nothing"
        );
        let text = std::fs::read_to_string(dir.0.join("movie_dates.json")).unwrap();
        let json: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            json["dates"]["tmdb:movie:1"],
            json!({"cinema": "2026-12-18", "digital": "2027-02"})
        );
        let read = Store::at(Some(&dir.0));
        assert_eq!(
            read.get(Some("tmdb:movie:1")),
            Some(dates("2026-12-18", "2027-02"))
        );
        assert!(!read.is_due(today) && read.is_due(today.next_day()));
        // An unfinished run keeps what it learned and stays due.
        let mut store = Store::at(None);
        let part = Checked {
            dates: [("tmdb:movie:2".to_owned(), dates("2027-03-05", ""))].into(),
            complete: false,
        };
        assert!(store.take(part, today));
        assert!(store.is_due(today));
    }
}
