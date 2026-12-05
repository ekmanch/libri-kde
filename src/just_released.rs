//! Just released: the counting rules (decided 2026-12-05 together with
//! the phone, whose `lib/data/upcoming/just_released.dart` and DESIGN.md
//! section 10c these follow rule for rule). Pure: the edits of `shared`
//! (`Edit::Open`, `Edit::Found`, `Edit::Dismiss`) do the writing, and the
//! list itself is `just_released` in `settings.json`.
//!
//! What counts: an entry set Want whose release day has come, and a
//! season not started yet (no status, or Want) of a show or an anime
//! series that Discover follows, or whose show or season is set Want.
//! Only an exact date counts; "2027" or "2027-03" counts once it has its
//! day. A movie goes by the date Settings › Movies › Release dates picks
//! ([`counted`]). Discover titles are not entries and never count.
//!
//! Since last opened: a title counts when `last_opened < release day <=
//! today` and the day is at most a month back, which `Edit::Open` judges
//! against the settings it lands on; [`candidates`] only gathers every
//! title out within the month. A date found after it had passed
//! ([`late_found`]) counts from the day it is found.
//!
//! Leaving: dismissed; started, dropped or deleted, or added to a plan
//! ([`no_longer_waiting`]); or seven days after it was first shown.

use std::collections::BTreeSet;

use crate::follows::{self, Kind};
use crate::model::{Date, Entry, EntryStatus, Library, Released, Season};
use crate::movie_dates;
use crate::shared::{self, Candidate, Item, Settings};

/// The exact day of a release, or `None` for a year or a month alone.
pub fn exact_day(released: Option<Released>) -> Option<Date> {
    let released = released?;
    Some(Date {
        year: released.year,
        month: released.month?,
        day: released.day?,
    })
}

/// The release an entry counts by: a movie's date as Settings › Movies ›
/// Release dates picks it, anything else its own.
pub fn counted(entry: &Entry, settings: &Settings, dates: &movie_dates::Store) -> Option<Released> {
    dates.shown(entry, settings.release_dates)
}

/// Whether Discover follows `show` for new seasons: the check on, the
/// show linked to a lookup and not dropped, and not unticked. `instant`
/// is the fake, which knows the fixture's shows without ids.
pub fn follows_show(show: &Entry, settings: &Settings, instant: bool) -> bool {
    settings.enabled
        && follows::is_asked(show, instant)
        && settings.is_followed(Kind::Shows, &show.id, Kind::Shows.default_on())
}

/// Whether a season has not been started: no status, or Want.
fn not_started(season: &Season) -> bool {
    matches!(season.status, None | Some(EntryStatus::Want))
}

/// Whether `season` of `show` can be a just released title: not started,
/// on a show that is followed or set Want, the show itself not dropped.
fn season_waits(show: &Entry, season: &Season, settings: &Settings, instant: bool) -> bool {
    show.status != EntryStatus::Dnf
        && not_started(season)
        && (follows_show(show, settings, instant)
            || show.status == EntryStatus::Want
            || season.status == Some(EntryStatus::Want))
}

/// Every title of `library` that came out with an exact date in the
/// month up to `today`: an entry set Want, and a season not started yet
/// of a followed show or anime series (or one set Want). Whether one
/// came out since Libri was last opened is the edit's to judge.
pub fn candidates(
    library: &Library,
    settings: &Settings,
    dates: &movie_dates::Store,
    today: Date,
    instant: bool,
) -> Vec<Candidate> {
    let from = shared::month_before(today);
    let counts = |day: Date| day <= today && day >= from;
    let mut found = Vec::new();
    for entry in &library.entries {
        if entry.uses_seasons() {
            for season in entry.season_list() {
                let Some(released) = exact_day(season.released).filter(|day| counts(*day)) else {
                    continue;
                };
                if season_waits(entry, season, settings, instant) {
                    found.push(Candidate {
                        id: entry.id.clone(),
                        season: Some(season.season),
                        released,
                        title: format!("{} season {}", entry.title, season.season),
                    });
                }
            }
            continue;
        }
        if entry.status != EntryStatus::Want {
            continue;
        }
        if let Some(released) =
            exact_day(counted(entry, settings, dates)).filter(|day| counts(*day))
        {
            found.push(Candidate {
                id: entry.id.clone(),
                season: None,
                released,
                title: entry.title.clone(),
            });
        }
    }
    found
}

/// The keys of everything in `library` whose exact release day has come
/// by `today`, whatever its status.
pub fn exact_out(
    library: &Library,
    settings: &Settings,
    dates: &movie_dates::Store,
    today: Date,
) -> BTreeSet<String> {
    let out = |released| exact_day(released).is_some_and(|day| day <= today);
    let mut keys = BTreeSet::new();
    for entry in &library.entries {
        if entry.uses_seasons() {
            for season in entry.season_list() {
                if out(season.released) {
                    keys.insert(shared::item_key(&entry.id, Some(season.season)));
                }
            }
        } else if out(counted(entry, settings, dates)) {
            keys.insert(entry.id.clone());
        }
    }
    keys
}

/// The titles a check found late: the candidates of the library and the
/// movie dates as the check left them that had no exact date already out
/// before it (`known`, [`exact_out`] from before the check). "2026-12"
/// that got a day already past, a date moved back, a digital date
/// learned after its day. They count from the day they are found
/// (`Edit::Found`).
pub fn late_found(known: &BTreeSet<String>, after: Vec<Candidate>) -> Vec<Candidate> {
    after
        .into_iter()
        .filter(|candidate| !known.contains(&candidate.key()))
        .collect()
}

/// The ids of the entries that are in a plan.
pub fn planned(library: &Library) -> BTreeSet<String> {
    let items = library.plans.iter().flat_map(|plan| &plan.items);
    items.map(|item| item.entry.clone()).collect()
}

/// The keys of the `items` that no longer wait in `library`: the entry
/// is gone, or no longer Want; the season is gone or has been started,
/// or its show dropped. And an entry among `newly_planned`, the ones
/// added to a plan by the change at hand (being in a plan already when
/// it came out is no reason to hide it).
pub fn no_longer_waiting<'a>(
    items: impl IntoIterator<Item = &'a Item>,
    library: &Library,
    newly_planned: &BTreeSet<String>,
) -> Vec<String> {
    let mut gone = Vec::new();
    for item in items {
        if !item.is_known() {
            continue;
        }
        let waits = match (library.entry(&item.id), item.season) {
            (None, _) => false,
            (Some(entry), Some(number)) => {
                let season = entry.season_list().iter().find(|s| s.season == number);
                entry.status != EntryStatus::Dnf && season.is_some_and(not_started)
            }
            (Some(entry), None) => entry.status == EntryStatus::Want,
        };
        if !waits || newly_planned.contains(&item.id) {
            gone.push(item.key());
        }
    }
    gone
}

/// One title of Home's Just released: the entry, and the season when the
/// title is a new season.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row<'a> {
    pub item: &'a Item,
    pub entry: &'a Entry,
    pub season: Option<&'a Season>,
    /// The release it counts by.
    pub released: Option<Released>,
}

impl Row<'_> {
    pub fn key(&self) -> String {
        self.item.key()
    }

    /// "Severance · Season 3" for a season, the entry's title otherwise.
    pub fn title(&self) -> String {
        match self.season {
            Some(season) => format!("{} · Season {}", self.entry.title, season.season),
            None => self.entry.title.clone(),
        }
    }

    /// "Game", "Show · new season".
    pub fn type_line(&self) -> String {
        let kind = crate::browse::kind_label(self.entry);
        match self.season {
            Some(_) => format!("{kind} · new season"),
            None => kind.to_owned(),
        }
    }

    /// The day it came out, or the day it was listed when its date is no
    /// longer exact.
    pub fn day(&self) -> Date {
        exact_day(self.released).unwrap_or(self.item.shown)
    }
}

/// The rows of `just_released` that `library` can show: the newest
/// release first, then by title.
pub fn rows<'a>(
    library: &'a Library,
    settings: &'a Settings,
    dates: &movie_dates::Store,
) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    for item in settings.just_released_known() {
        let Some(entry) = library.entry(&item.id) else {
            continue;
        };
        let season = match item.season {
            Some(number) => match entry.season_list().iter().find(|s| s.season == number) {
                Some(season) => Some(season),
                None => continue,
            },
            None => None,
        };
        rows.push(Row {
            item,
            entry,
            season,
            released: match season {
                Some(season) => season.released,
                None => counted(entry, settings, dates),
            },
        });
    }
    rows.sort_by(|a, b| {
        b.day()
            .cmp(&a.day())
            .then_with(|| a.title().cmp(&b.title()))
    });
    rows
}

/// `count` items for a look at the list (`LIBRI_JUST_RELEASED`, the
/// captures): the titles and seasons of `library` that came out last,
/// whatever their status, shown from `today`.
pub fn look(library: &Library, today: Date, count: usize) -> Vec<Item> {
    let mut out: Vec<(Date, String, Option<u32>)> = Vec::new();
    for entry in library.entries.iter().filter(|e| !e.seasonal_only) {
        if entry.uses_seasons() {
            let seasons = entry.season_list().iter();
            let last = seasons
                .filter_map(|s| Some((exact_day(s.released)?, s.season)))
                .filter(|(day, _)| *day <= today)
                .max();
            if let Some((day, season)) = last {
                out.push((day, entry.id.clone(), Some(season)));
            }
        } else if let Some(day) = exact_day(entry.released).filter(|day| *day <= today) {
            out.push((day, entry.id.clone(), None));
        }
    }
    out.sort_by(|a, b| b.cmp(a));
    out.truncate(count);
    out.into_iter()
        .map(|(_, id, season)| Item::new(id, season, today))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use crate::model::codec;
    use crate::shared::Edit;

    const GAME: &str = "games/grand-theft-auto-vi-2026";
    const SHOW: &str = "shows/severance-2022";

    fn day(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    fn library() -> Library {
        codec::decode(fixtures::LIBRARY_JSON).unwrap()
    }

    fn release(library: &mut Library, id: &str, released: &str) {
        let entry = library.entries.iter_mut().find(|e| e.id == id).unwrap();
        entry.released = Released::parse(released);
    }

    fn season(library: &mut Library, released: &str, status: Option<EntryStatus>) {
        let show = library.entries.iter_mut().find(|e| e.id == SHOW).unwrap();
        let last = show.seasons.as_mut().unwrap().last_mut().unwrap();
        last.released = Released::parse(released);
        last.status = status;
    }

    /// The settings after Libri is opened on `today`, last opened on
    /// `last`.
    fn opened(library: &Library, last: &str, today: &str) -> Settings {
        let mut settings = Settings::default();
        settings.last_opened = Some(day(last));
        let today = day(today);
        let dates = movie_dates::Store::default();
        let edit = Edit::Open {
            today,
            candidates: candidates(library, &settings, &dates, today, true),
            gone: Vec::new(),
        };
        settings.apply(&edit);
        settings
    }

    fn keys(settings: &Settings) -> Vec<String> {
        settings.just_released().iter().map(Item::key).collect()
    }

    #[test]
    fn only_exact_dates_after_the_last_open_and_within_a_month_count() {
        let mut library = library();
        // Out since the last open: listed.
        release(&mut library, GAME, "2026-11-25");
        // A month alone is not a date; before the last open; more than a
        // month ago; still ahead; and not wanted.
        release(&mut library, "games/silent-hill-f-2025", "2026-11");
        release(&mut library, "games/resident-evil-4-2023", "2026-11-19");
        release(&mut library, "books/berserk-vol-43-2025", "2026-12-10");
        release(&mut library, "books/project-hail-mary-2021", "2026-11-30");
        // A new season of a show followed, not started yet.
        season(&mut library, "2026-12-01", None);
        let settings = opened(&library, "2026-11-20", "2026-12-05");
        assert_eq!(keys(&settings), [GAME.to_owned(), format!("{SHOW}#2")]);
        assert_eq!(settings.last_opened, Some(day("2026-12-05")));
        assert!(
            settings
                .just_released()
                .iter()
                .all(|i| i.shown == day("2026-12-05"))
        );

        // Away for two months: only the last month counts.
        release(&mut library, "games/resident-evil-4-2023", "2026-11-04");
        let settings = opened(&library, "2026-10-01", "2026-12-05");
        assert_eq!(keys(&settings), [GAME.to_owned(), format!("{SHOW}#2")]);
        release(&mut library, "games/resident-evil-4-2023", "2026-11-05");
        let settings = opened(&library, "2026-10-01", "2026-12-05");
        assert_eq!(keys(&settings).len(), 3);
    }

    #[test]
    fn a_season_under_way_is_not_new() {
        let mut library = library();
        season(&mut library, "2026-12-01", Some(EntryStatus::InProgress));
        let settings = opened(&library, "2026-11-20", "2026-12-05");
        assert!(keys(&settings).is_empty());
    }

    #[test]
    fn a_movie_counts_by_the_date_release_dates_picks() {
        let mut library = library();
        let id = "movies/the-batman-part-ii-2027";
        let movie = library.entries.iter_mut().find(|e| e.id == id).unwrap();
        movie.released = Released::parse("2026-10-02");
        movie.source = Some("tmdb:movie:1".into());
        let dates = movie_dates::Store::with([(
            "tmdb:movie:1".to_owned(),
            movie_dates::MovieDates {
                cinema: Released::parse("2026-10-02"),
                digital: Released::parse("2026-12-01"),
            },
        )]);
        let today = day("2026-12-05");
        let listed = |setting| {
            let mut settings = Settings::default();
            settings.release_dates = setting;
            let found = candidates(&library, &settings, &dates, today, true);
            found.iter().any(|c| c.id == id)
        };
        assert!(!listed(shared::ReleaseDates::Cinema));
        assert!(listed(shared::ReleaseDates::Digital));
        assert!(!listed(shared::ReleaseDates::Both), "the first date");
    }

    #[test]
    fn a_title_started_planned_or_deleted_no_longer_waits() {
        let mut library = library();
        release(&mut library, GAME, "2026-11-25");
        season(&mut library, "2026-12-01", None);
        let settings = opened(&library, "2026-11-20", "2026-12-05");
        let waiting = |library: &Library, planned: &BTreeSet<String>| {
            no_longer_waiting(settings.just_released(), library, planned)
        };
        assert!(waiting(&library, &BTreeSet::new()).is_empty());
        // Added to a plan by the change at hand.
        let planned = BTreeSet::from([GAME.to_owned()]);
        assert_eq!(waiting(&library, &planned), [GAME]);
        // Started: the entry's status, the season's.
        let mut started = library.clone();
        let game = started.entries.iter_mut().find(|e| e.id == GAME).unwrap();
        game.status = EntryStatus::InProgress;
        season(&mut started, "2026-12-01", Some(EntryStatus::Done));
        assert_eq!(waiting(&started, &BTreeSet::new()).len(), 2);
        // Deleted.
        library.entries.retain(|e| e.id != GAME);
        assert_eq!(waiting(&library, &BTreeSet::new()), [GAME]);
    }

    #[test]
    fn a_date_found_after_it_passed_counts_from_the_day_it_is_found() {
        let mut library = library();
        release(&mut library, GAME, "2026-11");
        let (settings, dates) = (Settings::default(), movie_dates::Store::default());
        let today = day("2026-12-05");
        let known = exact_out(&library, &settings, &dates, today);
        // The day is learned, and it is past; another's was known.
        release(&mut library, GAME, "2026-11-12");
        let after = candidates(&library, &settings, &dates, today, true);
        let late = late_found(&known, after);
        assert_eq!(late.len(), 1);
        // Opened since it came out, it is still listed, from today.
        let mut settings = Settings::default();
        settings.last_opened = Some(day("2026-12-04"));
        settings.apply(&Edit::Found {
            today,
            candidates: late,
        });
        assert_eq!(keys(&settings), [GAME]);
    }

    #[test]
    fn the_rows_are_the_newest_release_first() {
        let mut library = library();
        release(&mut library, GAME, "2026-11-25");
        season(&mut library, "2026-12-01", None);
        let settings = opened(&library, "2026-11-20", "2026-12-05");
        let dates = movie_dates::Store::default();
        let rows = rows(&library, &settings, &dates);
        let titles: Vec<String> = rows.iter().map(Row::title).collect();
        assert_eq!(titles, ["Severance · Season 2", "Grand Theft Auto VI"]);
        assert_eq!(rows[0].type_line(), "Show · new season");
        assert_eq!(rows[1].type_line(), "Game");
    }
}
