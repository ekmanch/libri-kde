//! What is on its way: one list for Home's Coming soon, the type panels'
//! Coming soon, the type-panel popover and the Coming soon page (decided
//! 2026-11-07), so they can never disagree. The rows and their order are
//! the phone's Library › Coming soon: Library tab, rule for rule
//! (`lib/features/library/upcoming.dart` and `home_sections.dart`;
//! owner's decision, 2026-11-07, after the mockup's order put every
//! year-only date after every month; both apps run `coming_titles.json`).
//! Listed is everything set Want that is not out, or came out within the
//! last thirty days (2026-12-27, [`stays_listed`]): every
//! season of a show or an anime series still to come, dated or only
//! announced ("Title · Season N"), when the season is Want, or not set in
//! a show that is; any other entry; and, as a "Date not
//! set" row, an entry nothing says is out ([`Standing`]). Seasonal-only
//! entries stay out, as in every main list. The order is by the first day
//! the release counts as out (`Released::available_from`: a month's exact
//! dates before the month alone, a year alone after that year's months),
//! A later part of a season still to come (`season_parts`, 2026-12-05)
//! is a row of its own beside them, "Title · Season 3, Part 2", wanted
//! when its season is Want, In progress or Done (new episodes of
//! something watched) and hidden by Not interested under its key
//! (`anime/frieren#3.2`, `upcoming.not_interested` in `settings.json`,
//! the phone's list). Episodes on their way that the entry's split has
//! no season for are such a row too, "Title · New episodes" under the key
//! `anime/one-punch-man#new`, wanted when a season of the show is
//! (2026-12-05; `season_parts`). The order is as before:
//! undated rows last, then by title, with what is out before all of it,
//! the newest release first; the page groups that order under the
//! month ("November", "January 2027" outside this year), the year alone
//! ("2027") and "Date not set", consecutive rows only, as the phone does.
//! What is out stands under "Out now". A wanted title leaves by itself
//! thirty days after its release, or when it is started, done or dropped,
//! or by "Hide from Coming soon" (`upcoming.hidden_released` in
//! `settings.json`, under the row's key), which hides nothing that is
//! still ahead. Discover lists what came out within the last month
//! (2026-12-24, `is_recently_out`).

use crate::movie_dates::Picked;
use std::cmp::{Ordering, Reverse};
use std::collections::BTreeSet;

use crate::model::{Date, Entry, EntryStatus, Library, MediaType, Released, Season, Standing};
use crate::season_parts::{self, ComingPart};
use crate::shared;

/// What the lists of what is coming read beside the library: the later
/// parts of seasons the daily check recorded, the keys Not interested
/// hides, and those of the titles hidden once they were out. The app keeps
/// it up to date (`screens::library::State::coming`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Coming {
    pub parts: Vec<ComingPart>,
    pub hidden: BTreeSet<String>,
    pub hidden_released: BTreeSet<String>,
}

/// One row on its way: an entry, one of its seasons, or a later part of
/// one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Upcoming<'a> {
    pub entry: &'a Entry,
    /// The season's number, for an announced season or a part of one.
    pub season: Option<u32>,
    /// The part's number within its season, for a later part.
    pub part: Option<u32>,
    pub released: Option<Released>,
}

impl<'a> Upcoming<'a> {
    /// "Season 3" for a season row, "Season 3, Part 2" for a part, "New
    /// episodes" for episodes the entry's split has no season for
    /// (season and part 0).
    pub fn sub(&self) -> Option<String> {
        match (self.season, self.part) {
            (Some(season), Some(part)) => Some(season_parts::label(season, part)),
            (season, _) => season.map(|n| format!("Season {n}")),
        }
    }

    /// "Title · Season 3", "Title · Season 3, Part 2", or the title
    /// alone.
    pub fn full_title(&self) -> String {
        match self.sub() {
            Some(sub) => format!("{} · {sub}", self.entry.title),
            None => self.entry.title.clone(),
        }
    }

    /// The key the row goes by: the entry's id, "id#season", or
    /// "id#season.part".
    pub fn key(&self) -> String {
        crate::shared::part_key(&self.entry.id, self.season, self.part)
    }

    /// "Movie · Denis Villeneuve", "Show · Dan Erickson".
    pub fn line(&self) -> String {
        let kind = crate::browse::kind_label(self.entry);
        match &self.entry.creator {
            Some(creator) if !creator.trim().is_empty() => format!("{kind} · {creator}"),
            _ => kind.to_owned(),
        }
    }

    /// The order the lists use.
    pub fn sort_key(&self, today: Date) -> SortKey {
        SortKey::of(self.released, today)
    }

    /// Whether it is out: under "Out now", and what "Hide from Coming
    /// soon" is for.
    pub fn is_out(&self, today: Date) -> bool {
        is_out(self.released, today)
    }
}

/// The key of an entry row or a season row.
pub fn key_of(id: &str, season: Option<u32>) -> String {
    crate::shared::item_key(id, season)
}

/// Where a release sorts: what is out first, the newest before the older,
/// then by the first day a release counts as out, with no date last (the
/// phone's `compareUpcoming`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SortKey {
    Out(Reverse<Date>),
    Ahead(Date),
    Undated,
}

impl SortKey {
    pub fn of(released: Option<Released>, today: Date) -> SortKey {
        match released {
            Some(released) if released.is_released_on(today) => {
                SortKey::Out(Reverse(released.available_from()))
            }
            Some(released) => SortKey::Ahead(released.available_from()),
            None => SortKey::Undated,
        }
    }
}

/// Whether a release has come by `today`.
pub fn is_out(released: Option<Released>, today: Date) -> bool {
    released.is_some_and(|released| released.is_released_on(today))
}

/// How long a wanted title stays in Coming soon after its release.
pub const DAYS_AFTER_RELEASE: i64 = 30;

/// Whether a wanted title that is out is still listed: for thirty days
/// from its release (2026-12-27, the phone's `staysListed`). A month alone
/// counts from its end; a year alone says nothing of how recent it is.
pub fn stays_listed(released: Released, today: Date) -> bool {
    released.month.is_some()
        && released.is_released_on(today)
        && released.available_from() > today.add_days(-DAYS_AFTER_RELEASE)
}

/// Whether `released` came out within the last month (`shared::month_before`,
/// as for Just released): Discover lists it that long, marked as out, so a
/// title found late is not missed (2026-12-24, the phone's
/// `isRecentlyOut`). A month alone counts from its end; a year alone says
/// nothing of how recent it is.
pub fn is_recently_out(released: Released, today: Date) -> bool {
    released.month.is_some()
        && released.is_released_on(today)
        && released.available_from() >= shared::month_before(today)
}

/// Whether Discover lists a title released `released`: announced, or just
/// out (the phone's `isInDiscover`).
pub fn is_in_discover(released: Option<Released>, today: Date) -> bool {
    released.is_none_or(|r| !r.is_released_on(today) || is_recently_out(r, today))
}

/// A group of the page: what is out already, a month, a year, or no date.
/// The page groups the sorted rows by it, consecutive rows only, as the
/// phone's `upcomingGroups` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupKey {
    Out,
    Month { year: u16, month: u8 },
    Year(u16),
    None,
}

impl GroupKey {
    pub fn of(released: Option<Released>, today: Date) -> GroupKey {
        match released {
            Some(released) if released.is_released_on(today) => GroupKey::Out,
            Some(Released {
                year,
                month: Some(month),
                ..
            }) => GroupKey::Month { year, month },
            Some(Released { year, .. }) => GroupKey::Year(year),
            None => GroupKey::None,
        }
    }

    /// "Out now", "November" this year, "January 2027" outside it, "2027",
    /// "Date not set" (the phone's `upcomingGroupName`).
    pub fn name(self, today: Date) -> String {
        match self {
            GroupKey::Out => "Out now".into(),
            GroupKey::Month { year, month } if year == today.year => {
                MONTHS[usize::from(month) - 1].to_owned()
            }
            GroupKey::Month { year, month } => format!("{} {year}", MONTHS[usize::from(month) - 1]),
            GroupKey::Year(year) => year.to_string(),
            GroupKey::None => "Date not set".into(),
        }
    }

    /// The rail's label: "Out", "Nov" this year, "Mar ’27" another year,
    /// "2027", "TBD".
    pub fn rail(self, today: Date) -> String {
        match self {
            GroupKey::Out => "Out".into(),
            GroupKey::Month { year, month } if year == today.year => {
                MONTHS[usize::from(month) - 1][..3].to_owned()
            }
            GroupKey::Month { year, month } => {
                format!(
                    "{} ’{:02}",
                    &MONTHS[usize::from(month) - 1][..3],
                    year % 100
                )
            }
            GroupKey::Year(year) => year.to_string(),
            GroupKey::None => "TBD".into(),
        }
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A release as the rows show it: "Nov 19" this year, "Jan 7, 2027"
/// another, "Dec 2027" for a month, "2027" for a year, "Date not set" for
/// none (the phone's `comingSoonLabel`), and "Out Nov 24" for one that is
/// out ("Out Nov" for a month alone), never with the year since it is a
/// month old at most.
pub fn date_label(released: Option<Released>, today: Date) -> String {
    match released {
        Some(released) if released.is_released_on(today) => {
            let label = released.short(released.year);
            let year = format!(" {}", released.year);
            format!("Out {}", label.strip_suffix(&year).unwrap_or(&label))
        }
        Some(released) => released.short(today.year),
        None => "Date not set".into(),
    }
}

/// Whether a later part of `season` still to come is one the owner asked
/// for: the season is Want, In progress or Done. A season not set or
/// dropped is not (the phone's `wantsPart`).
fn wants_part(season: &Season) -> bool {
    matches!(
        season.status,
        Some(EntryStatus::Want | EntryStatus::InProgress | EntryStatus::Done)
    )
}

/// The same for a part of `season` of the show `entry`: a season not set
/// counts too while the show wants its new episodes (a season a re-split
/// brought in without a status, or the check added since).
fn wants_part_of(entry: &Entry, season: &Season) -> bool {
    wants_part(season) || (season.status.is_none() && wants_episodes(entry))
}

/// Whether new episodes of the show `entry` are ones the owner asked for:
/// it is not dropped, and the show or a season of it is wanted.
fn wants_episodes(entry: &Entry) -> bool {
    entry.status == EntryStatus::Want
        || (entry.status != EntryStatus::Dnf && entry.season_list().iter().any(wants_part))
}

/// The rows of the recorded parts: each part whose show and season are
/// still in `library`, whose date is still ahead and whose season is
/// wanted, those Not interested hides apart (`hidden` picks them). A part
/// that is out stays with a season that is Want, as a season does.
fn part_rows<'a>(
    library: &'a Library,
    today: Date,
    coming: &Coming,
    hidden: bool,
) -> Vec<Upcoming<'a>> {
    let mut rows = Vec::new();
    for part in &coming.parts {
        let Some(entry) = library.entry(&part.entry_id) else {
            continue;
        };
        let seasons = entry.season_list();
        let out = part.released.is_released_on(today);
        let wanted = if out {
            let mut seasons = seasons.iter();
            !part.is_unplaced()
                && stays_listed(part.released, today)
                && seasons.find(|s| s.season == part.season).is_some_and(|s| {
                    entry.status_of(s).unwrap_or(entry.status) == EntryStatus::Want
                })
        } else if part.is_unplaced() {
            // New episodes the split has no season for: wanted when the
            // show or a season of it is, unless the show has a season of its
            // own coming on that date by now (the phone's
            // `wantsNewEpisodes` and `comingPartItems`).
            let placed = seasons.iter().any(|s| {
                s.released.is_some_and(|r| {
                    !r.is_released_on(today) && season_parts::same_release(part.released, r)
                })
            });
            !placed && wants_episodes(entry)
        } else {
            let mut seasons = seasons.iter();
            seasons
                .find(|s| s.season == part.season)
                .is_some_and(|s| wants_part_of(entry, s))
        };
        if !wanted || entry.seasonal_only || coming.hidden.contains(&part.key()) != hidden {
            continue;
        }
        rows.push(Upcoming {
            entry,
            season: Some(part.season),
            part: Some(part.part),
            released: Some(part.released),
        });
    }
    rows
}

/// The later parts Not interested hides, for the page's Hidden group.
pub fn hidden_parts<'a>(library: &'a Library, today: Date, coming: &Coming) -> Vec<Upcoming<'a>> {
    let mut rows = part_rows(library, today, coming, true);
    sort(&mut rows, today);
    rows
}

/// Everything the owner has on the way in `library`, in the lists'
/// order: the phone's `upcomingItems` kept to its wanted rows. What was
/// hidden once it was out is left out while it is.
pub fn library_upcoming<'a>(
    library: &'a Library,
    today: Date,
    picked: &Picked,
    coming: &Coming,
) -> Vec<Upcoming<'a>> {
    let mut rows = part_rows(library, today, coming, false);
    for entry in &library.entries {
        if !entry.seasonal_only {
            rows.extend(entry_rows(entry, today, picked));
        }
    }
    rows.retain(|row| !row.is_out(today) || !coming.hidden_released.contains(&row.key()));
    sort(&mut rows, today);
    rows
}

/// What of `entry` is wanted and not out, or only just ([`stays_listed`]):
/// a row for each such season of a show or an anime series, else one for
/// the entry itself. A season's own status decides, else its show's; one
/// nothing is known of (typed in without a date) only when it is set Want
/// itself.
fn entry_rows<'a>(entry: &'a Entry, today: Date, picked: &Picked) -> Vec<Upcoming<'a>> {
    let wanted = entry.status == EntryStatus::Want;
    let mut rows = Vec::new();
    let seasons = entry.season_list();
    if entry.uses_seasons() {
        let mut out = false;
        for season in seasons {
            let own = entry.status_of(season);
            let asked = own.map_or(wanted, |s| s == EntryStatus::Want);
            let listed = match season.standing(seasons, today) {
                Standing::Out => {
                    out = true;
                    asked && season.released.is_some_and(|r| stays_listed(r, today))
                }
                Standing::Ahead => asked,
                Standing::Unknown => own == Some(EntryStatus::Want),
            };
            if listed {
                rows.push(Upcoming {
                    entry,
                    season: Some(season.season),
                    part: None,
                    released: season.released,
                });
            }
        }
        if out || !rows.is_empty() {
            return rows;
        }
    }
    // A movie by the date Settings › Movies › Release dates picks.
    let released = picked.released(entry);
    let listed = entry.standing_by(released, today) != Standing::Out
        || released.is_some_and(|r| stays_listed(r, today));
    if wanted && listed {
        rows.push(Upcoming {
            entry,
            season: None,
            part: None,
            released,
        });
    }
    rows
}

/// Whether something of `entry` is wanted and not out: the filter "Not
/// released yet", which finds what the lists above hold that is still
/// ahead.
pub fn is_coming(entry: &Entry, today: Date, picked: &Picked) -> bool {
    let rows = entry_rows(entry, today, picked);
    rows.iter().any(|row| !row.is_out(today))
}

/// Whether there is something of `entry` to start today, for Pick
/// something: a title known to be out by the date it goes by, a show or
/// an anime series with a season out that is not finished or dropped. One
/// without a date is not known to be out until it was started.
pub fn can_start(entry: &Entry, today: Date, picked: &Picked) -> bool {
    let seasons = entry.season_list();
    if entry.uses_seasons() && !seasons.is_empty() {
        return seasons.iter().any(|s| {
            s.is_out(seasons, today)
                && !matches!(s.status, Some(EntryStatus::Done | EntryStatus::Dnf))
        });
    }
    entry.standing_by(picked.released(entry), today) == Standing::Out
}

/// The rows of `media` alone.
pub fn of_type<'a>(rows: &[Upcoming<'a>], media: MediaType) -> Vec<Upcoming<'a>> {
    rows.iter()
        .copied()
        .filter(|row| row.entry.media == media)
        .collect()
}

/// In the lists' order: the sort key, then the title.
pub fn sort(rows: &mut [Upcoming<'_>], today: Date) {
    rows.sort_by(|a, b| {
        let (first, second) = (a.sort_key(today), b.sort_key(today));
        compare(first, &a.entry.title, second, &b.entry.title)
    });
}

/// The order two rows with these keys and titles go in (the phone's
/// `compareUpcoming`: the date, then the titles in lowercase).
pub fn compare(a: SortKey, a_title: &str, b: SortKey, b_title: &str) -> Ordering {
    a.cmp(&b)
        .then_with(|| a_title.to_lowercase().cmp(&b_title.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{self, coming_titles};
    use crate::model::codec;

    fn today() -> Date {
        Date::parse("2026-11-07").unwrap()
    }

    fn library() -> Library {
        codec::decode(fixtures::LIBRARY_JSON).unwrap()
    }

    #[test]
    fn the_order_is_the_phones_by_the_first_day_a_release_counts_as_out() {
        let key = |text: Option<&str>| SortKey::of(text.and_then(Released::parse), today());
        let mut keys = vec![
            key(Some("2027")),
            key(None),
            key(Some("2026-11")),
            key(Some("2026")),
            key(Some("2028-03")),
            key(Some("2026-12-18")),
            key(Some("2027-03-12")),
            key(Some("2026-11-19")),
            key(Some("2026-10-20")),
            key(Some("2026-11-07")),
        ];
        keys.sort();
        assert_eq!(
            keys,
            [
                // What is out, the newest first.
                key(Some("2026-11-07")),
                key(Some("2026-10-20")),
                key(Some("2026-11-19")),
                key(Some("2026-11")),
                key(Some("2026-12-18")),
                key(Some("2026")),
                key(Some("2027-03-12")),
                key(Some("2027")),
                key(Some("2028-03")),
                key(None),
            ]
        );
        // A month alone counts from the next month's first day, a year
        // alone from the next year's: the same day for December and its
        // year, as on the phone.
        assert_eq!(key(Some("2026-12")), key(Some("2026")));
    }

    #[test]
    fn dates_read_as_on_the_phone() {
        let label = |text: &str| date_label(Released::parse(text), today());
        assert_eq!(label("2026-11-19"), "Nov 19");
        assert_eq!(label("2027-01-07"), "Jan 7, 2027");
        assert_eq!(label("2027-01"), "Jan 2027");
        assert_eq!(label("2027"), "2027");
        assert_eq!(date_label(None, today()), "Date not set");
    }

    #[test]
    fn groups_are_named_as_on_the_phone() {
        let today = today();
        let group = |text: Option<&str>| GroupKey::of(text.and_then(Released::parse), today);
        assert_eq!(group(Some("2026-12-18")).name(today), "December");
        assert_eq!(group(Some("2027-01")).name(today), "January 2027");
        assert_eq!(group(Some("2027")).name(today), "2027");
        assert_eq!(group(None).name(today), "Date not set");
        assert_eq!(group(Some("2026-11-19")).rail(today), "Nov");
        assert_eq!(group(Some("2027-03")).rail(today), "Mar ’27");
        assert_eq!(group(Some("2027")).rail(today), "2027");
        assert_eq!(group(None).rail(today), "TBD");
    }

    #[test]
    fn the_library_list_has_entries_and_announced_seasons_in_order() {
        let mut library = library();
        let show = library
            .entries
            .iter_mut()
            .find(|e| e.id == "shows/stranger-things-2016")
            .unwrap();
        show.seasons = Some(vec![
            Season {
                season: 1,
                released: Released::parse("2016-07-15"),
                status: Some(EntryStatus::Done),
                fresh: None,
                manual: None,
            },
            Season {
                season: 2,
                released: Released::parse("2027"),
                status: None,
                fresh: None,
                manual: None,
            },
        ]);
        // An undated Want entry is a "Date not set" row, last; a show that
        // is DNF with its announced season unset is not wanted.
        library
            .entries
            .iter_mut()
            .find(|e| e.id == "books/piranesi-2020")
            .unwrap()
            .released = None;
        let rows = library_upcoming(&library, today(), &Picked::default(), &Coming::default());
        let keys: Vec<String> = rows.iter().map(Upcoming::key).collect();
        assert_eq!(
            keys,
            [
                "games/grand-theft-auto-vi-2026",
                "movies/the-batman-part-ii-2027",
                "books/piranesi-2020",
            ]
        );
        library
            .entries
            .iter_mut()
            .find(|e| e.id == "shows/stranger-things-2016")
            .unwrap()
            .seasons
            .as_mut()
            .unwrap()[1]
            .status = Some(EntryStatus::Want);
        let rows = library_upcoming(&library, today(), &Picked::default(), &Coming::default());
        let keys: Vec<String> = rows.iter().map(Upcoming::key).collect();
        assert_eq!(
            keys[2], "shows/stranger-things-2016#2",
            "its season set Want"
        );
        assert_eq!(keys[3], "books/piranesi-2020");
        assert_eq!(rows[2].full_title(), "Stranger Things · Season 2");
        assert_eq!(rows[2].sub().as_deref(), Some("Season 2"));
        assert_eq!(rows[0].line(), "Game · Rockstar Games");
        assert_eq!(date_label(rows[0].released, today()), "Nov 19");
        assert_eq!(date_label(rows[1].released, today()), "Oct 2027");
        assert_eq!(date_label(rows[3].released, today()), "Date not set");
        assert_eq!(of_type(&rows, MediaType::Shows).len(), 1);
        // Nothing seasonal-only, nothing out.
        assert!(rows.iter().all(|r| !r.entry.seasonal_only));
    }

    /// A later part of a season is its own row: while its season is
    /// Want, In progress or Done, until its day, unless hidden.
    /// Episodes the show's split has no season for: "New episodes" with
    /// their date under the key "<id>#new", never a numbered season.
    #[test]
    fn episodes_the_split_has_no_season_for_are_a_new_episodes_row() {
        const ANIME: &str = "anime/frieren-beyond-journeys-end-2023";
        let mut library = library();
        let released = Released::parse("2027-01-09").unwrap();
        let mut coming = Coming {
            parts: vec![ComingPart::new_episodes(ANIME, released)],
            ..Coming::default()
        };
        let key = format!("{ANIME}#new");
        let rows = library_upcoming(&library, today(), &Picked::default(), &coming);
        let row = rows.iter().find(|row| row.key() == key).unwrap();
        assert_eq!(row.sub().as_deref(), Some("New episodes"));
        assert_eq!(
            row.full_title(),
            "Frieren: Beyond Journey's End · New episodes"
        );
        assert_eq!(row.released, Some(released));
        let listed = |library: &Library, coming: &Coming| {
            let rows = library_upcoming(library, today(), &Picked::default(), coming);
            rows.iter().any(|row| row.key() == key)
        };
        // Not interested hides it by its key.
        coming.hidden.insert(key.clone());
        assert!(!listed(&library, &coming));
        assert_eq!(hidden_parts(&library, today(), &coming).len(), 1);
        coming.hidden.clear();
        // A season of the show's own coming on that date (a day apart):
        // that season is the row, and the episodes are not listed twice.
        let show = library.entries.iter_mut().find(|e| e.id == ANIME).unwrap();
        let mut seasons = show.season_list().to_vec();
        let before = seasons.clone();
        seasons.push(Season {
            season: 9,
            released: Released::parse("2027-01-10"),
            status: None,
            fresh: None,
            manual: None,
        });
        show.seasons = Some(seasons);
        assert!(!listed(&library, &coming));
        // A show with no season set (never started) has none on the list.
        let show = library.entries.iter_mut().find(|e| e.id == ANIME).unwrap();
        let unset = before.iter().map(|s| Season {
            status: None,
            ..s.clone()
        });
        show.seasons = Some(unset.collect());
        assert!(!listed(&library, &coming));
    }

    #[test]
    fn a_coming_part_is_a_row_of_its_own() {
        const ANIME: &str = "anime/frieren-beyond-journeys-end-2023";
        let mut library = library();
        let part = |season: u32, released: &str| ComingPart {
            entry_id: ANIME.into(),
            season,
            part: 2,
            released: Released::parse(released).unwrap(),
        };
        let mut coming = Coming {
            // Season 2 is in progress, season 1 done; season 9 is not in
            // the library, and "ghost" is no entry.
            parts: vec![
                part(2, "2026-12-03"),
                part(1, "2027-02"),
                part(9, "2026-12-03"),
                ComingPart {
                    entry_id: "anime/ghost".into(),
                    ..part(1, "2026-12-03")
                },
            ],
            ..Coming::default()
        };
        let keys = |library: &Library, coming: &Coming, today: Date| -> Vec<String> {
            let rows = library_upcoming(library, today, &Picked::default(), coming);
            let parts = rows.iter().filter(|row| row.part.is_some());
            parts.map(Upcoming::key).collect()
        };
        let both = [format!("{ANIME}#2.2"), format!("{ANIME}#1.2")];
        assert_eq!(keys(&library, &coming, today()), both);
        let rows = library_upcoming(&library, today(), &Picked::default(), &coming);
        let row = rows.iter().find(|row| row.key() == both[0]).unwrap();
        assert_eq!(
            row.full_title(),
            "Frieren: Beyond Journey's End · Season 2, Part 2"
        );
        assert_eq!(row.sub().as_deref(), Some("Season 2, Part 2"));
        assert_eq!(row.line(), "Anime · Madhouse");
        assert_eq!(date_label(row.released, today()), "Dec 3");
        // In the lists' order, by its own date: after the game of Nov 19.
        let at = |key: &str| rows.iter().position(|row| row.key() == key).unwrap();
        assert!(at("games/grand-theft-auto-vi-2026") < at(&both[0]));
        assert!(at(&both[0]) < at(&both[1]));
        // On its day it is out, and no longer coming.
        let day = Date::parse("2026-12-03").unwrap();
        assert_eq!(keys(&library, &coming, day), [both[1].clone()]);
        // Not interested hides it by its key, and Hidden lists it.
        coming.hidden.insert(both[0].clone());
        assert_eq!(keys(&library, &coming, today()), [both[1].clone()]);
        let hidden = hidden_parts(&library, today(), &coming);
        assert_eq!(hidden.len(), 1);
        assert_eq!(hidden[0].key(), both[0]);
        coming.hidden.clear();
        // A season not set or dropped has no part row.
        let show = library.entries.iter_mut().find(|e| e.id == ANIME).unwrap();
        let seasons = show.seasons.as_mut().unwrap();
        seasons[1].status = None;
        seasons[0].status = Some(EntryStatus::Dnf);
        assert!(keys(&library, &coming, today()).is_empty());
        // A season not set in a show otherwise watched (a re-split
        // brought it in without a status) keeps its part's row.
        let show = library.entries.iter_mut().find(|e| e.id == ANIME).unwrap();
        show.seasons.as_mut().unwrap()[0].status = Some(EntryStatus::Done);
        assert_eq!(keys(&library, &coming, today()), both);
        // Not once the show is dropped.
        let show = library.entries.iter_mut().find(|e| e.id == ANIME).unwrap();
        show.status = EntryStatus::Dnf;
        assert_eq!(keys(&library, &coming, today()), [both[1].clone()]);
    }

    /// The cases the phone runs too: the list, what Pick something may
    /// suggest and the "Not released yet" filter, which finds the same.
    #[test]
    fn the_shared_cases_give_the_same_list_as_on_the_phone() {
        let json = coming_titles();
        let today = fixtures::coming_today();
        let (library, coming) = fixtures::coming_library();
        let picked = Picked::default();
        let rows = library_upcoming(&library, today, &picked, &coming);
        let keys: Vec<String> = rows.iter().map(Upcoming::key).collect();
        assert_eq!(serde_json::json!(keys), json["coming_soon"]);
        let out: Vec<String> = rows
            .iter()
            .filter(|row| GroupKey::of(row.released, today) == GroupKey::Out)
            .map(Upcoming::key)
            .collect();
        assert_eq!(serde_json::json!(out), json["coming_soon_out"]);
        let ids = |test: &dyn Fn(&Entry) -> bool| -> Vec<&str> {
            let entries = library.entries.iter().filter(|e| test(e));
            entries.map(|e| e.id.as_str()).collect()
        };
        let pick = ids(&|e| e.status == EntryStatus::Want && can_start(e, today, &picked));
        assert_eq!(serde_json::json!(pick), json["pick"]);
        for entry in library.entries.iter().filter(|e| !e.seasonal_only) {
            let listed = rows
                .iter()
                .any(|r| r.entry.id == entry.id && r.part.is_none() && !r.is_out(today));
            assert_eq!(is_coming(entry, today, &picked), listed, "{}", entry.id);
        }
    }
}
