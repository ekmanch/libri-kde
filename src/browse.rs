//! Choosing and ordering what the library shows: the filter, the sort and
//! the search. The rules are the phone app's (library_filter.dart,
//! library_sort.dart, library_search.dart).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::model::{
    Date, Entry, EntryKind, EntryStatus, Library, MediaType, Plan, Released, Series, TagCategory,
    tag_label,
};
use crate::movie_dates::Picked;
use crate::upcoming::{self, Coming, Upcoming};

/// A release decade in the filter: "Older" for everything before 1960,
/// then one per decade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Decade {
    Older,
    From(u16),
}

impl Decade {
    pub const OLDEST_NAMED: u16 = 1960;

    pub fn of(year: Option<u16>) -> Option<Decade> {
        let year = year?;
        Some(if year < Decade::OLDEST_NAMED {
            Decade::Older
        } else {
            Decade::From(year / 10 * 10)
        })
    }

    /// The chips for entries from `years`: from the earliest to the latest
    /// decade that has an entry with the gaps filled in, and Older first
    /// when anything is older than 1960.
    pub fn options_for(years: impl IntoIterator<Item = Option<u16>>) -> Vec<Decade> {
        let mut older = false;
        let mut range: Option<(u16, u16)> = None;
        for year in years.into_iter().flatten() {
            match Decade::of(Some(year)) {
                Some(Decade::From(start)) => {
                    range = Some(
                        range.map_or((start, start), |(lo, hi)| (lo.min(start), hi.max(start))),
                    );
                }
                _ => older = true,
            }
        }
        let named = range
            .into_iter()
            .flat_map(|(lo, hi)| (lo..=hi).step_by(10).map(Decade::From));
        older
            .then_some(Decade::Older)
            .into_iter()
            .chain(named)
            .collect()
    }

    pub fn label(self) -> String {
        match self {
            Decade::Older => "Older".into(),
            Decade::From(start) => format!("{start}s"),
        }
    }
}

/// The Filter popover's choices. Within decades any choice matches; every
/// chosen tag must be on the entry; the rating range leaves out unrated
/// entries. Seasonal-only entries are hidden unless included. The last two
/// come from the overview's "See all" links.
///
/// A tag in more than one category is chosen per category: Directors ›
/// #clint-eastwood matches only entries where he is picked as a director.
/// Such a choice is the tag in `tags` plus its categories in
/// `tag_categories`; a tag there with no categories (one in a single
/// category, or chosen by name from the sidebar) matches whatever category
/// it has on the entry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    pub decades: BTreeSet<Decade>,
    /// In the order they were picked, as the chips show them.
    pub tags: Vec<String>,
    /// The categories a tag in `tags` is chosen as, for tags chosen per
    /// category. Never an empty set: a tag with none is not in the map.
    pub tag_categories: BTreeMap<String, BTreeSet<TagCategory>>,
    /// Lowest and highest rating, inclusive.
    pub rating: Option<(u8, u8)>,
    pub include_seasonal: bool,
    /// Wanted and not out yet: the overview's Coming soon.
    pub not_released: bool,
    /// Added in the past month: the overview's Recently added.
    pub recent: bool,
}

impl Filter {
    pub fn is_empty(&self) -> bool {
        *self == Filter::default()
    }

    /// The number on the Filter button's badge.
    pub fn count(&self) -> usize {
        self.decades.len()
            + self.tag_chips().len()
            + usize::from(self.rating.is_some())
            + usize::from(self.include_seasonal)
            + usize::from(self.not_released)
            + usize::from(self.recent)
    }

    pub fn matches(&self, entry: &Entry, today: Date) -> bool {
        self.matches_by(entry, today, &Picked::default())
    }

    /// `matches`, with the movies' picked dates for "not released".
    pub fn matches_by(&self, entry: &Entry, today: Date, picked: &Picked) -> bool {
        if self.not_released && !upcoming::is_coming(entry, today, picked) {
            return false;
        }
        if self.recent && entry.added < today.month_before() {
            return false;
        }
        if entry.seasonal_only && !self.include_seasonal {
            return false;
        }
        if !self.decades.is_empty()
            && !Decade::of(entry.year()).is_some_and(|d| self.decades.contains(&d))
        {
            return false;
        }
        if let Some((low, high)) = self.rating
            && !entry.rating.is_some_and(|r| (low..=high).contains(&r))
        {
            return false;
        }
        self.tags.iter().all(|tag| {
            entry.tags.contains(tag)
                && self
                    .tag_categories
                    .get(tag)
                    .is_none_or(|categories| categories.iter().all(|&c| entry.has_tag_as(tag, c)))
        })
    }

    pub fn toggle_decade(&mut self, decade: Decade) {
        if !self.decades.remove(&decade) {
            self.decades.insert(decade);
        }
    }

    /// Toggles a tag, as `category` for a tag chosen per category: the
    /// first category chooses the tag, the last one taken away drops it.
    /// With no category the tag is toggled by name, which also clears its
    /// categories. A tag chosen by name and then toggled as a category
    /// keeps only that category.
    pub fn toggle_tag(&mut self, tag: &str, category: Option<TagCategory>) {
        let Some(category) = category else {
            self.tag_categories.remove(tag);
            match self.tags.iter().position(|t| t == tag) {
                Some(at) => {
                    self.tags.remove(at);
                }
                None => self.tags.push(tag.to_owned()),
            }
            return;
        };
        let by_name = !self.tag_categories.contains_key(tag) && self.tags.iter().any(|t| t == tag);
        let mut chosen = if by_name {
            BTreeSet::from([category])
        } else {
            let mut chosen = self.tag_categories.remove(tag).unwrap_or_default();
            if !chosen.remove(&category) {
                chosen.insert(category);
            }
            chosen
        };
        if chosen.is_empty() {
            self.tags.retain(|t| t != tag);
            return;
        }
        if !self.tags.iter().any(|t| t == tag) {
            self.tags.push(tag.to_owned());
        }
        self.tag_categories
            .insert(tag.to_owned(), std::mem::take(&mut chosen));
    }

    /// Whether `tag` is chosen, as `category` when one is given: chosen in
    /// that category, or chosen by name alone (which counts in every one).
    pub fn has_tag(&self, tag: &str, category: Option<TagCategory>) -> bool {
        self.tags.iter().any(|t| t == tag)
            && match (category, self.tag_categories.get(tag)) {
                (Some(category), Some(categories)) => categories.contains(&category),
                _ => true,
            }
    }

    /// The removable chips for the chosen tags: "#horror", and for a tag
    /// chosen per category one per category ("#clint-eastwood · Director");
    /// each the tag and the category a click toggles.
    pub fn tag_chips(&self) -> Vec<(String, Option<TagCategory>)> {
        let mut chips = Vec::new();
        for tag in &self.tags {
            match self.tag_categories.get(tag) {
                Some(categories) => {
                    chips.extend(categories.iter().map(|&c| (tag.clone(), Some(c))));
                }
                None => chips.push((tag.clone(), None)),
            }
        }
        chips
    }

    /// A tap on a rating: the first picks one rating, a second makes a
    /// range with it, and a tap on a single picked rating clears it.
    pub fn pick_rating(&mut self, n: u8) {
        self.rating = match self.rating {
            Some((low, high)) if low == high && low == n => None,
            Some((low, high)) if low == high => Some((low.min(n), low.max(n))),
            _ => Some((n, n)),
        };
    }

    /// "Rated 8" or "Rated 7–9".
    pub fn rating_label(&self) -> Option<String> {
        self.rating.map(|(low, high)| {
            if low == high {
                format!("Rated {low}")
            } else {
                format!("Rated {low}–{high}")
            }
        })
    }

    /// Spells out a filter that matches nothing: "No books are both in
    /// progress and tagged #christmas. Remove a filter to see more."
    pub fn no_matches_text(
        &self,
        types: &BTreeSet<MediaType>,
        status: Option<EntryStatus>,
    ) -> String {
        let subject = if types.is_empty() {
            "entries".to_owned()
        } else {
            let names: Vec<String> = types.iter().map(|m| m.label().to_lowercase()).collect();
            join(&names, "or")
        };
        let mut conditions = Vec::new();
        if self.not_released {
            conditions.push("not out yet".to_owned());
        }
        if self.recent {
            conditions.push("added in the past month".to_owned());
        }
        if let Some(status) = status {
            conditions.push(
                match status {
                    EntryStatus::Want => "wanted",
                    EntryStatus::InProgress => "in progress",
                    EntryStatus::Done => "done",
                    EntryStatus::Dnf => "not finished",
                }
                .to_owned(),
            );
        }
        if !self.decades.is_empty() {
            let decades: Vec<String> = self
                .decades
                .iter()
                .map(|d| match d {
                    Decade::Older => format!("from before {}", Decade::OLDEST_NAMED),
                    Decade::From(_) => format!("from the {}", d.label()),
                })
                .collect();
            conditions.push(join(&decades, "or"));
        }
        if let Some((low, high)) = self.rating {
            conditions.push(if low == high {
                format!("rated {low}")
            } else {
                format!("rated {low} to {high}")
            });
        }
        if !self.tags.is_empty() {
            let tags: Vec<String> = self
                .tag_chips()
                .iter()
                .map(|(tag, category)| tag_label(tag, category.as_slice()))
                .collect();
            conditions.push(format!("tagged {}", join(&tags, "and")));
        }
        const TAIL: &str = "Remove a filter to see more.";
        let what = match conditions.len() {
            0 => return TAIL.into(),
            1 => conditions[0].clone(),
            2 => format!("both {} and {}", conditions[0], conditions[1]),
            _ => join(&conditions, "and"),
        };
        format!("No {subject} are {what}. {TAIL}")
    }
}

/// "a, b or c".
fn join(parts: &[String], word: &str) -> String {
    match parts {
        [] => String::new(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} {word} {last}", rest.join(", ")),
    }
}

/// The sort choices, in menu order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Sort {
    #[default]
    NewestAdded,
    TitleAz,
    /// By the artist's name, then the title: Music's Albums and Songs
    /// only.
    ArtistAz,
    YearNewest,
    YearOldest,
    RatingHighest,
    /// By how many of the artist's albums are saved: Music's Artists
    /// only.
    MostAlbums,
    /// By how many of the artist's songs are saved (song entries, never
    /// an album's tracks): Music's Artists only.
    MostSongs,
}

impl Sort {
    /// The choices every list has.
    pub const ALL: [Sort; 5] = [
        Sort::NewestAdded,
        Sort::TitleAz,
        Sort::YearNewest,
        Sort::YearOldest,
        Sort::RatingHighest,
    ];

    /// The choices of Music's Albums and Songs: by artist too.
    pub const WITH_ARTIST: [Sort; 6] = [
        Sort::NewestAdded,
        Sort::TitleAz,
        Sort::ArtistAz,
        Sort::YearNewest,
        Sort::YearOldest,
        Sort::RatingHighest,
    ];

    /// The choices of Music's Artists: when added, by name and by what
    /// is saved of each. An artist has no year and no rating of their
    /// own, so the orders by those are left out.
    pub const FOR_ARTISTS: [Sort; 4] = [
        Sort::NewestAdded,
        Sort::TitleAz,
        Sort::MostAlbums,
        Sort::MostSongs,
    ];

    /// Whether the sort is one of the Artists tab's own, by a count.
    pub fn by_count(self) -> bool {
        matches!(self, Sort::MostAlbums | Sort::MostSongs)
    }

    /// How many steps the sort's ladder of sections has, from fine to
    /// coarse (`section_label`, `count_label`): letters and ratings have
    /// the one.
    pub fn steps(self) -> usize {
        match self {
            Sort::TitleAz | Sort::ArtistAz | Sort::RatingHighest => 1,
            _ => 2,
        }
    }

    /// The word for the sort in `preferences.json`.
    pub fn key(self) -> &'static str {
        match self {
            Sort::NewestAdded => "newest",
            Sort::TitleAz => "title",
            Sort::ArtistAz => "artist",
            Sort::YearNewest => "year_newest",
            Sort::YearOldest => "year_oldest",
            Sort::RatingHighest => "rating",
            Sort::MostAlbums => "most_albums",
            Sort::MostSongs => "most_songs",
        }
    }

    pub fn from_key(key: &str) -> Option<Sort> {
        Sort::WITH_ARTIST
            .into_iter()
            .chain(Sort::FOR_ARTISTS)
            .find(|sort| sort.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Sort::NewestAdded => "Newest added",
            Sort::TitleAz => "Title, A to Z",
            Sort::ArtistAz => "Artist, A to Z",
            Sort::YearNewest => "Year, newest first",
            Sort::YearOldest => "Year, oldest first",
            Sort::RatingHighest => "Rating, highest first",
            Sort::MostAlbums => "Most albums",
            Sort::MostSongs => "Most songs",
        }
    }

    /// The Sort button's label.
    pub fn short(self) -> &'static str {
        match self {
            Sort::NewestAdded => "Newest added",
            Sort::TitleAz => "Title A–Z",
            Sort::ArtistAz => "Artist A–Z",
            Sort::YearNewest => "Year ↓",
            Sort::YearOldest => "Year ↑",
            Sort::RatingHighest => "Rating ↓",
            Sort::MostAlbums => "Most albums",
            Sort::MostSongs => "Most songs",
        }
    }

    /// Sorts `entries`, which are in library order.
    pub fn apply(self, entries: &mut [&Entry]) {
        // The titles as they are compared, lowercased once an entry and
        // not at every comparison.
        let key = |e: &Entry| std::ptr::from_ref(e);
        let titles: HashMap<*const Entry, String> = if self == Sort::NewestAdded {
            HashMap::new()
        } else {
            (entries.iter())
                .map(|e| (key(e), e.title.to_lowercase()))
                .collect()
        };
        let by_title = |a: &&Entry, b: &&Entry| titles[&key(a)].cmp(&titles[&key(b)]);
        // Missing values go last in every order.
        fn last<T: Ord>(a: Option<T>, b: Option<T>, newest: bool) -> Ordering {
            match (a, b) {
                (Some(a), Some(b)) if newest => b.cmp(&a),
                (Some(a), Some(b)) => a.cmp(&b),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            }
        }
        // By the whole release date, not the year alone: the titles of
        // one year in the order they came out.
        let released = |e: &Entry| e.first_released().map(Released::order);
        match self {
            // Entries added the same day: the later in the library first.
            Sort::NewestAdded => {
                let position: HashMap<*const Entry, usize> = (entries.iter().enumerate())
                    .map(|(i, e)| (key(e), i))
                    .collect();
                entries.sort_by(|a, b| {
                    b.added
                        .cmp(&a.added)
                        .then(position[&key(b)].cmp(&position[&key(a)]))
                });
            }
            // The counts order the artists (`music::artists`); what is
            // saved of one, on their page, goes by title.
            Sort::TitleAz | Sort::MostAlbums | Sort::MostSongs => entries.sort_by(by_title),
            // The artists in the Artists tab's order by name, each one's
            // titles A to Z.
            Sort::ArtistAz => {
                let artists: HashMap<*const Entry, (bool, String)> = (entries.iter())
                    .map(|e| (key(e), crate::music::artist_key(crate::music::artist_of(e))))
                    .collect();
                entries.sort_by(|a, b| {
                    artists[&key(a)]
                        .cmp(&artists[&key(b)])
                        .then_with(|| by_title(a, b))
                });
            }
            Sort::YearNewest => entries
                .sort_by(|a, b| last(released(a), released(b), true).then_with(|| by_title(a, b))),
            Sort::YearOldest => entries
                .sort_by(|a, b| last(released(a), released(b), false).then_with(|| by_title(a, b))),
            Sort::RatingHighest => entries.sort_by(|a, b| {
                let rating = |e: &Entry| e.rating;
                last(rating(a), rating(b), true).then_with(|| by_title(a, b))
            }),
        }
    }
}

/// The parts of one series that are in the library, shown as one row in
/// a long list: the series name, the part the row sits where (the first
/// in the list's sort) and every part in series order.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesGroup<'a> {
    pub name: String,
    pub media: MediaType,
    pub lead: &'a Entry,
    pub parts: Vec<&'a Entry>,
}

impl<'a> SeriesGroup<'a> {
    /// The series name as shown, "Collection" dropped.
    pub fn title(&self) -> String {
        Series::display_name(&self.name)
    }

    pub fn done_count(&self) -> usize {
        self.parts
            .iter()
            .filter(|p| p.status == EntryStatus::Done)
            .count()
    }

    pub fn all_done(&self) -> bool {
        self.done_count() == self.parts.len()
    }

    /// "2008–2024", or "2008".
    pub fn year_span(&self) -> Option<String> {
        let mut years: Vec<u16> = self.parts.iter().filter_map(|p| p.year()).collect();
        years.sort_unstable();
        match (years.first(), years.last()) {
            (Some(first), Some(last)) if first == last => Some(first.to_string()),
            (Some(first), Some(last)) => Some(format!("{first}–{last}")),
            _ => None,
        }
    }

    /// "4 movies".
    pub fn count_label(&self) -> String {
        format!("{} {}", self.parts.len(), Series::nouns(self.media).1)
    }

    /// "4 movies · 2008–2024".
    pub fn subtitle(&self) -> String {
        match self.year_span() {
            Some(span) => format!("{} · {span}", self.count_label()),
            None => self.count_label(),
        }
    }

    /// "2 of 4 done", or "All done".
    pub fn done_label(&self) -> String {
        if self.all_done() {
            "All done".into()
        } else {
            format!("{} of {} done", self.done_count(), self.parts.len())
        }
    }

    /// The part whose cover stands for the series: the one marked, else
    /// the first in series order.
    pub fn cover_entry(&self) -> &'a Entry {
        crate::series::cover_entry(&self.parts).unwrap_or(self.parts[0])
    }
}

/// One row of the library list: an entry, or a series as one row.
#[derive(Debug, Clone, PartialEq)]
pub enum Row<'a> {
    Entry(&'a Entry),
    Series(SeriesGroup<'a>),
}

impl<'a> Row<'a> {
    /// The entry the row sorts and files by.
    pub fn lead(&self) -> &'a Entry {
        match self {
            Row::Entry(entry) => entry,
            Row::Series(group) => group.lead,
        }
    }
}

/// Whether a status segment groups series: All, Done and DNF do; Want and
/// In progress show the single entries, since there you are picking what
/// to watch next.
pub fn groups_series_for(status: Option<EntryStatus>) -> bool {
    matches!(
        status,
        None | Some(EntryStatus::Done) | Some(EntryStatus::Dnf)
    )
}

/// `sorted` with the parts of a series that are in the library (two or
/// more) folded into one row, sitting where its first-sorting part would.
pub fn group_series<'a>(sorted: &[&'a Entry]) -> Vec<Row<'a>> {
    let key_of = |entry: &Entry| {
        entry
            .series
            .as_ref()
            .filter(|_| entry.can_have_series())
            .map(|s| (entry.media, Series::display_name(&s.name).to_lowercase()))
    };
    // Each entry's key once, and the parts of every series in one pass.
    let keys: Vec<Option<(MediaType, String)>> = sorted.iter().map(|e| key_of(e)).collect();
    let mut series: HashMap<&(MediaType, String), Vec<&'a Entry>> = HashMap::new();
    for (&entry, key) in sorted.iter().zip(&keys) {
        if let Some(key) = key {
            series.entry(key).or_default().push(entry);
        }
    }
    let mut rows = Vec::new();
    for (&entry, key) in sorted.iter().zip(&keys) {
        let Some(key) = key else {
            rows.push(Row::Entry(entry));
            continue;
        };
        match series.get(key).map(Vec::len) {
            // A later part of a series already folded.
            None => {}
            Some(parts) if parts < 2 => rows.push(Row::Entry(entry)),
            Some(_) => {
                let parts = series.remove(key).expect("found");
                rows.push(Row::Series(SeriesGroup {
                    name: entry.series.as_ref().expect("keyed").name.clone(),
                    media: entry.media,
                    lead: entry,
                    parts: in_series_order(parts),
                }));
            }
        }
    }
    rows
}

/// `parts` by their number in the series, unnumbered ones last, ties by
/// release date and title.
pub fn in_series_order(mut parts: Vec<&Entry>) -> Vec<&Entry> {
    parts.sort_by(|a, b| {
        let number = |e: &Entry| e.series.as_ref().and_then(|s| s.number);
        match (number(a), number(b)) {
            (Some(x), Some(y)) if x != y => x.cmp(&y),
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            _ => a
                .first_released()
                .map(Released::order)
                .cmp(&b.first_released().map(Released::order))
                .then(a.title.to_lowercase().cmp(&b.title.to_lowercase())),
        }
    });
    parts
}

/// A section of a long list: its label, on its header and on the rail
/// alike, and what it holds, in the list's order.
#[derive(Debug, Clone, PartialEq)]
pub struct ListSection<T> {
    pub label: String,
    pub items: Vec<T>,
}

/// `items`, already in order, in sections: what follows one another under
/// the same label shares one. `label` names an item's section at a step
/// of the sort's ladder (0 the finest, `steps` of them), and the list
/// takes the finest step whose sections a rail with room for `fits`
/// labels can show, else the coarsest (which the rail then thins,
/// [`rail_labels`]).
pub fn sections<T: Clone>(
    items: &[T],
    steps: usize,
    fits: usize,
    label: impl Fn(&T, usize) -> String,
) -> Vec<ListSection<T>> {
    let at = |step: usize| {
        let mut sections: Vec<ListSection<T>> = Vec::new();
        for item in items {
            let label = label(item, step);
            match sections.last_mut() {
                Some(last) if last.label == label => last.items.push(item.clone()),
                _ => sections.push(ListSection {
                    label,
                    items: vec![item.clone()],
                }),
            }
        }
        sections
    };
    let mut sections = at(0);
    for step in 1..steps {
        if sections.len() <= fits {
            break;
        }
        sections = at(step);
    }
    sections
}

/// [`sections`] of entries in `sort` order, by [`section_label`].
pub fn entry_sections<'a>(
    sort: Sort,
    entries: &[&'a Entry],
    fits: usize,
) -> Vec<ListSection<&'a Entry>> {
    sections(entries, sort.steps(), fits, |entry, step| {
        section_label(sort, entry, step)
    })
}

/// [`sections`] of rows (series folded): a series row files where its
/// lead does.
pub fn row_sections<'a>(sort: Sort, rows: &[Row<'a>], fits: usize) -> Vec<ListSection<Row<'a>>> {
    sections(rows, sort.steps(), fits, |row, step| {
        section_label(sort, row.lead(), step)
    })
}

/// The label for what a list has no value for: an entry with no rating
/// under the rating order.
pub const NO_VALUE: &str = "–";
/// The label of the entries with no release year under the year orders, as
/// the phone's headers say it.
pub const NO_YEAR: &str = "No date";
/// Various Artists' own section in the orders by artist, after the
/// letters.
pub const VARIOUS_SECTION: &str = "VA";

/// The section `entry` is in under `sort`, at `step` of the sort's ladder
/// (decided 2026-11-15, the mockup's "Rail for every sort"). By title or
/// by artist: the first letter, "#" for a digit (Various Artists on its
/// own as "VA"). By year: the year, then the decade ("2010s"), "No date"
/// with no year. Newest added: the month ("Nov 26"), then the year. By rating:
/// 10 to 1, then "–" for unrated.
pub fn section_label(sort: Sort, entry: &Entry, step: usize) -> String {
    match sort {
        Sort::TitleAz => title_initial(&entry.title).to_string(),
        Sort::ArtistAz => artist_initial(crate::music::artist_of(entry)),
        Sort::YearNewest | Sort::YearOldest => match entry.year() {
            None => NO_YEAR.into(),
            Some(year) if step == 0 => year.to_string(),
            Some(year) => format!("{}s", year / 10 * 10),
        },
        Sort::NewestAdded if step == 0 => {
            let added = entry.added;
            format!("{} {:02}", &added.month_name()[..3], added.year % 100)
        }
        Sort::NewestAdded => entry.added.year.to_string(),
        Sort::RatingHighest => match entry.rating {
            Some(rating) => rating.to_string(),
            None => NO_VALUE.into(),
        },
        // Artists are counted, entries are not: one run.
        Sort::MostAlbums | Sort::MostSongs => sort.label().into(),
    }
}

/// The section of an artist by name: the first letter with a leading
/// "The" ignored, and Various Artists on its own.
pub fn artist_initial(name: &str) -> String {
    if name == crate::music::VARIOUS_ARTISTS {
        return VARIOUS_SECTION.into();
    }
    let (_, key) = crate::music::artist_key(name);
    title_initial(&key).to_string()
}

/// The ranges the counts of five and more fall into at the ladder's
/// coarse step, by their lower ends; the last has no upper end.
const COUNT_RANGES: [usize; 5] = [5, 10, 20, 50, 100];

/// The section of an artist with `count` albums or songs saved, at `step`
/// of the ladder, in a list whose highest count is `most`: the exact
/// count, then the ranges "5–9", "10–19", "20–49", "50–99" and "100+".
/// Counts under five stay exact, and the highest range the list reaches
/// reads as its lower end with a plus ("50+").
pub fn count_label(count: usize, step: usize, most: usize) -> String {
    let range = |n: usize| COUNT_RANGES.iter().rposition(|&low| n >= low);
    match range(count) {
        Some(index) if step > 0 => {
            let low = COUNT_RANGES[index];
            match COUNT_RANGES.get(index + 1) {
                Some(next) if range(most) != Some(index) => format!("{low}–{}", next - 1),
                _ => format!("{low}+"),
            }
        }
        _ => count.to_string(),
    }
}

/// The rail's alphabet in the title order: "#" for digits, then A to Z.
pub const RAIL_ALPHABET: &str = "#ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// What stands on the rail for the sections thinned away between two
/// labels.
pub const RAIL_SKIPPED: &str = "•";

/// One label of the section rail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailMark {
    pub text: String,
    /// The section it jumps to; none for a letter the list has nothing
    /// under.
    pub section: Option<usize>,
    /// A "•" for the sections left out between its neighbors; it jumps to
    /// the middle one.
    pub skipped: bool,
}

/// The section rail's labels for a list whose sections have the labels
/// `sections`, in the list's order, on a rail with room for `fits`
/// labels. With `alphabet` (the orders by title and by artist) the rail
/// shows "#" and A to Z, the missing letters filled in where they belong
/// and bound to no section; a section outside the alphabet ("VA", "Å")
/// keeps its place in the list, after Z when no letter follows it. The
/// other orders, and an alphabet the rail has no room for, list the
/// sections that exist alone. When even those do not fit the labels are
/// thinned ([`thinned`]).
pub fn rail_labels(sections: &[String], alphabet: bool, fits: usize) -> Vec<RailMark> {
    let mark = |text: &str, section| RailMark {
        text: text.to_owned(),
        section,
        skipped: false,
    };
    if alphabet {
        let letters = alphabet_labels(sections);
        if letters.len() <= fits {
            return letters
                .iter()
                .map(|(text, section)| mark(text, *section))
                .collect();
        }
    }
    if sections.len() <= fits {
        return sections
            .iter()
            .enumerate()
            .map(|(index, label)| mark(label, Some(index)))
            .collect();
    }
    thinned(sections.len(), fits)
        .into_iter()
        .map(|(section, skipped)| RailMark {
            skipped,
            ..mark(
                if skipped {
                    RAIL_SKIPPED
                } else {
                    &sections[section]
                },
                Some(section),
            )
        })
        .collect()
}

/// `count` sections on a rail with room for only `fits` labels, fewer:
/// the first and the last kept, evenly spaced ones between them, and
/// between each two kept a mark for the skipped ones (`true`) that stands
/// for the middle one. At most `fits` marks, an odd number of them.
fn thinned(count: usize, fits: usize) -> Vec<(usize, bool)> {
    let last = count.saturating_sub(1);
    // Kept and skipped alternate, so an odd number of marks.
    let marks = if fits % 2 == 1 {
        fits
    } else {
        fits.saturating_sub(1)
    };
    let gaps = marks / 2;
    if gaps == 0 || last == 0 {
        return vec![(0, false)];
    }
    let kept = |i: usize| (i as f32 * last as f32 / gaps as f32).round() as usize;
    let mut out = vec![(0, false)];
    for i in 1..=gaps {
        let (from, to) = (kept(i - 1), kept(i));
        out.push((from + (to - from) / 2, true));
        out.push((to, false));
    }
    out
}

/// "#" and A to Z with `sections` among them, each with its section or
/// none (see [`rail_labels`]).
fn alphabet_labels(sections: &[String]) -> Vec<(String, Option<usize>)> {
    let present = sections
        .iter()
        .enumerate()
        .map(|(index, label)| (label.clone(), Some(index)));
    let letter = |label: &str| {
        let mut chars = label.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => RAIL_ALPHABET.find(c),
            _ => None,
        }
    };
    let missing: Vec<(usize, char)> = RAIL_ALPHABET
        .char_indices()
        .filter(|&(at, _)| !sections.iter().any(|label| letter(label) == Some(at)))
        .collect();
    let mut missing = missing.into_iter().peekable();
    let mut labels = Vec::with_capacity(RAIL_ALPHABET.len() + sections.len());
    for (index, (label, section)) in present.enumerate() {
        // The missing letters up to this one; all that are left before a
        // section that no letter follows.
        let upto = letter(&label).or_else(|| {
            let letters_follow = sections[index + 1..].iter().any(|l| letter(l).is_some());
            (!letters_follow).then_some(RAIL_ALPHABET.len())
        });
        if let Some(upto) = upto {
            while let Some((_, c)) = missing.next_if(|&(at, _)| at < upto) {
                labels.push((c.to_string(), None));
            }
        }
        labels.push((label, section));
    }
    labels.extend(missing.map(|(_, c)| (c.to_string(), None)));
    labels
}

/// The letter a title files under: its first letter or digit, in capitals,
/// with "#" for a digit; punctuation in front is skipped.
pub fn title_initial(title: &str) -> char {
    match title.chars().find(|c| c.is_alphanumeric()) {
        Some(c) if c.is_ascii_digit() => '#',
        Some(c) => c.to_uppercase().next().unwrap_or(c),
        None => '#',
    }
}

/// The lowest rating Top rated lists.
pub const TOP_RATED: u8 = 9;

/// The overview's lists, each with a "See all".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    InProgress,
    ComingSoon,
    RecentlyAdded,
    TopRated,
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Section::InProgress => "In progress",
            Section::ComingSoon => "Coming soon",
            Section::RecentlyAdded => "Recently added",
            Section::TopRated => "Top rated",
        }
    }
}

/// A title in one of the overview's lists; under Coming soon with what of
/// it is on its way (a season, a part, its own release).
#[derive(Debug, Clone, Copy)]
pub struct Listed<'a> {
    pub entry: &'a Entry,
    pub coming: Option<Upcoming<'a>>,
}

impl Listed<'_> {
    /// The title, with its season or part under Coming soon: "Severance ·
    /// Season 3".
    pub fn title(&self) -> String {
        match &self.coming {
            Some(coming) => coming.full_title(),
            None => self.entry.title.clone(),
        }
    }
}

/// What All shows with nothing narrowing it: "now and next".
pub struct Overview<'a> {
    /// Newest added first.
    pub in_progress: Vec<&'a Entry>,
    /// The one list of what is on its way (`upcoming`), as the Coming
    /// soon page and the sidebar's count have it.
    pub coming: Vec<Upcoming<'a>>,
    /// Added in the past month, newest first.
    pub recent: Vec<&'a Entry>,
    /// Rated 9 or 10, newest added first.
    pub top: Vec<&'a Entry>,
    pub plan: Option<ActivePlan<'a>>,
}

impl<'a> Overview<'a> {
    pub fn of(library: &'a Library, today: Date, picked: &Picked, coming: &Coming) -> Overview<'a> {
        let main = || library.entries.iter().filter(|e| !e.seasonal_only);
        let newest = |mut list: Vec<&'a Entry>| {
            Sort::NewestAdded.apply(&mut list);
            list
        };
        let since = today.month_before();
        Overview {
            in_progress: newest(
                main()
                    .filter(|e| e.status == EntryStatus::InProgress)
                    .collect(),
            ),
            coming: upcoming::library_upcoming(library, today, picked, coming),
            recent: newest(main().filter(|e| e.added >= since).collect()),
            top: newest(
                main()
                    .filter(|e| e.rating.is_some_and(|r| r >= TOP_RATED))
                    .collect(),
            ),
            plan: ActivePlan::of(library, today),
        }
    }

    pub fn list(&self, section: Section) -> Vec<Listed<'a>> {
        let entries = match section {
            Section::InProgress => &self.in_progress,
            Section::RecentlyAdded => &self.recent,
            Section::TopRated => &self.top,
            Section::ComingSoon => {
                return (self.coming.iter())
                    .map(|&row| Listed {
                        entry: row.entry,
                        coming: Some(row),
                    })
                    .collect();
            }
        };
        (entries.iter())
            .map(|&entry| Listed {
                entry,
                coming: None,
            })
            .collect()
    }
}

/// The plan the overview's card shows: the first active one (started, or
/// its first date has come, and not finished).
pub struct ActivePlan<'a> {
    pub plan: &'a Plan,
    pub done: usize,
    pub total: usize,
    /// The next two items not done: dated ones by date first, then the
    /// rest in plan order.
    pub next_up: Vec<&'a Entry>,
    /// Days until the plan's last date, when it has dates and it is ahead.
    pub days_left: Option<i64>,
}

impl<'a> ActivePlan<'a> {
    pub fn of(library: &'a Library, today: Date) -> Option<ActivePlan<'a>> {
        let plan = library
            .plans
            .iter()
            .find(|p| crate::plans::plan_state(p, today) == crate::plans::PlanState::Active)?;
        let mut open: Vec<_> = plan.items.iter().filter(|i| !i.done).collect();
        // A stable sort keeps plan order among undated items.
        open.sort_by_key(|i| i.when.map_or((1, None), |w| (0, Some(w.from))));
        let next_up = open
            .iter()
            .filter_map(|i| library.entry(&i.entry))
            .take(2)
            .collect();
        let last = plan.last_date();
        Some(ActivePlan {
            plan,
            done: plan.items.iter().filter(|i| i.done).count(),
            total: plan.items.len(),
            next_up,
            days_left: last.map(|d| today.days_until(d)).filter(|&n| n >= 0),
        })
    }
}

/// A search as it is compared: trimmed, lowercase, without a leading "#".
pub fn search_needle(query: &str) -> String {
    query.trim().trim_start_matches('#').to_lowercase()
}

/// The words of a search as they are compared: split at spaces,
/// lowercase, each without a leading "#".
pub fn search_words(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|word| word.trim_start_matches('#').to_lowercase())
        .filter(|word| !word.is_empty())
        .collect()
}

/// Case-insensitive search over titles, creators (artist, author,
/// director), tags and an album's rated tracks; a leading "#" is ignored.
/// The search is its words, in any order: every one is held by the
/// entry's title, creator or tags, or those the entry lacks are all in
/// the title of one rated track ("bob dylan hurricane").
pub fn matches_search(entry: &Entry, query: &str) -> bool {
    let words = search_words(query);
    let rest: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .filter(|word| !matches_entry(entry, word))
        .collect();
    rest.is_empty()
        || entry
            .tracks
            .iter()
            .flatten()
            .filter(|track| track.rating.is_some())
            .any(|track| holds_all(&track.title, &rest))
}

/// `text` holds every one of `words` (lowercase), whatever its case.
pub fn holds_all(text: &str, words: &[&str]) -> bool {
    let text = text.to_lowercase();
    words.iter().all(|word| text.contains(word))
}

/// The entry's own title, creator or tags hold `needle` (one of
/// `search_words`), leaving its tracks out. A tag is matched with
/// accents aside (`text::tag_contains`): "saens" finds #saint-saëns.
pub fn matches_entry(entry: &Entry, needle: &str) -> bool {
    entry.title.to_lowercase().contains(needle)
        || entry
            .creator
            .as_deref()
            .is_some_and(|creator| creator.to_lowercase().contains(needle))
        || entry
            .tags
            .iter()
            .any(|tag| crate::model::text::tag_contains(tag, needle))
}

/// How many letters a search holds before tags are suggested for it.
pub const SUGGEST_FROM: usize = 2;
/// How many suggested tags show before "+N more".
pub const SUGGESTED_TAGS: usize = 5;

/// The tags a search suggests as filters, as on the phone: the tags on
/// `entries` whose name holds the search (as `search_needle` reads it,
/// accents aside), each with how many of the entries carry it, the most
/// used first and ties A to Z. A tag in `picked` is left out, and a search of fewer
/// than `SUGGEST_FROM` letters suggests nothing.
pub fn tag_suggestions<'a>(
    entries: impl IntoIterator<Item = &'a Entry>,
    query: &str,
    picked: &[String],
) -> Vec<(&'a str, usize)> {
    let needle = search_needle(query);
    if needle.chars().count() < SUGGEST_FROM {
        return Vec::new();
    }
    let mut counts = BTreeMap::<&str, usize>::new();
    for tag in entries.into_iter().flat_map(|entry| &entry.tags) {
        if crate::model::text::tag_contains(tag, &needle) && !picked.contains(tag) {
            *counts.entry(tag).or_default() += 1;
        }
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then(crate::model::text::compare_tags(a.0, b.0))
    });
    counts
}

/// How a status reads for a type: "Watching" for a show in progress,
/// "Saved" for music that is done.
pub fn status_label(media: Option<MediaType>, status: EntryStatus) -> &'static str {
    match status {
        EntryStatus::Want => "Want",
        EntryStatus::InProgress => match media {
            Some(MediaType::Shows | MediaType::Anime) => "Watching",
            Some(MediaType::Books) => "Reading",
            Some(MediaType::Games) => "Playing",
            _ => "In progress",
        },
        EntryStatus::Done if media == Some(MediaType::Music) => "Saved",
        EntryStatus::Done => "Done",
        EntryStatus::Dnf => "DNF",
    }
}

/// The status chips for the picked types: a status shows when any of them
/// can have it, and every status shows with no type picked.
pub fn status_options(types: &BTreeSet<MediaType>) -> Vec<EntryStatus> {
    let all = EntryStatus::options_for(MediaType::Shows);
    all.iter()
        .copied()
        .filter(|s| {
            types.is_empty()
                || types
                    .iter()
                    .any(|&t| EntryStatus::options_for(t).contains(s))
        })
        .collect()
}

/// "Movie", "Album", "Song": an entry's kind, on covers and under titles.
pub fn kind_label(entry: &Entry) -> &'static str {
    match entry.media {
        MediaType::Movies => "Movie",
        MediaType::Shows => "Show",
        MediaType::Books => "Book",
        MediaType::Games => "Game",
        MediaType::Music if entry.kind == Some(EntryKind::Song) => "Song",
        MediaType::Music => "Album",
        MediaType::Anime if entry.kind == Some(EntryKind::Movie) => "Anime movie",
        MediaType::Anime => "Anime",
    }
}

/// "Movie", "Album", "Anime": a type's kind for a title with no entry
/// (a Discover item).
pub fn kind_label_of(media: MediaType) -> &'static str {
    match media {
        MediaType::Movies => "Movie",
        MediaType::Shows => "Show",
        MediaType::Books => "Book",
        MediaType::Games => "Game",
        MediaType::Music => "Album",
        MediaType::Anime => "Anime",
    }
}

/// What the creator column is called: "Director", "Author".
pub fn creator_label(media: Option<MediaType>) -> &'static str {
    match media {
        Some(MediaType::Movies) => "Director",
        Some(MediaType::Books) => "Author",
        Some(MediaType::Games) => "Studio",
        Some(MediaType::Music) => "Artist",
        _ => "Creator",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use crate::model::{Library, codec};

    fn library() -> Library {
        codec::decode(fixtures::LIBRARY_JSON).unwrap()
    }

    fn today() -> Date {
        Date::parse("2026-10-19").unwrap()
    }

    fn titles(entries: &[&Entry]) -> Vec<String> {
        entries.iter().map(|e| e.title.clone()).collect()
    }

    #[test]
    fn decade_options_fill_gaps_and_start_with_older() {
        let years = [Some(1897), Some(1982), Some(2013), None];
        let options = Decade::options_for(years);
        let labels: Vec<_> = options.iter().map(|d| d.label()).collect();
        assert_eq!(labels, ["Older", "1980s", "1990s", "2000s", "2010s"]);
    }

    #[test]
    fn every_tag_must_match_and_decades_any() {
        let library = library();
        let mut filter = Filter::default();
        filter.toggle_tag("horror", None);
        filter.toggle_tag("halloween", None);
        assert!(
            library
                .entries
                .iter()
                .filter(|e| filter.matches(e, today()))
                .all(|e| {
                    e.tags.iter().any(|t| t == "horror") && e.tags.iter().any(|t| t == "halloween")
                })
        );
        filter = Filter::default();
        filter.toggle_decade(Decade::From(1980));
        filter.toggle_decade(Decade::From(1990));
        let years: Vec<_> = library
            .entries
            .iter()
            .filter(|e| filter.matches(e, today()))
            .map(|e| e.year().unwrap())
            .collect();
        assert!(!years.is_empty() && years.iter().all(|y| (1980..2000).contains(y)));
    }

    #[test]
    fn seasonal_only_entries_need_the_switch() {
        let library = library();
        let seasonal = library.entries.iter().find(|e| e.seasonal_only).unwrap();
        let mut filter = Filter::default();
        assert!(!filter.matches(seasonal, today()));
        filter.include_seasonal = true;
        assert!(filter.matches(seasonal, today()));
    }

    #[test]
    fn rating_taps_make_a_single_rating_a_range_or_nothing() {
        let mut filter = Filter::default();
        filter.pick_rating(8);
        assert_eq!(filter.rating, Some((8, 8)));
        filter.pick_rating(6);
        assert_eq!(filter.rating_label().as_deref(), Some("Rated 6–8"));
        filter.pick_rating(9);
        assert_eq!(filter.rating, Some((9, 9)));
        filter.pick_rating(9);
        assert_eq!(filter.rating, None);
    }

    #[test]
    fn a_filter_that_matches_nothing_spells_itself_out() {
        let mut filter = Filter::default();
        filter.toggle_tag("christmas", None);
        assert_eq!(
            filter.no_matches_text(
                &BTreeSet::from([MediaType::Books]),
                Some(EntryStatus::InProgress)
            ),
            "No books are both in progress and tagged #christmas. Remove a filter to see more."
        );
        filter.toggle_decade(Decade::Older);
        filter.toggle_decade(Decade::From(1990));
        assert_eq!(
            filter.no_matches_text(&BTreeSet::new(), None),
            "No entries are both from before 1960 or from the 1990s and tagged #christmas. \
             Remove a filter to see more."
        );
    }

    fn names(labels: &[&str]) -> Vec<String> {
        labels.iter().map(|&label| label.to_owned()).collect()
    }

    /// The rail as text: a label with its section, a missing letter in
    /// lower case.
    fn rail(labels: &[&str], alphabet: bool, fits: usize) -> String {
        rail_labels(&names(labels), alphabet, fits)
            .into_iter()
            .map(|mark| match mark.section {
                Some(index) => format!("{}{index}", mark.text),
                None => mark.text.to_lowercase(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn the_rail_fills_in_the_alphabet() {
        // The other orders list their sections alone.
        assert_eq!(
            rail(&["2020s", "1990s", NO_YEAR], false, 30),
            "2020s0 1990s1 No date2"
        );
        // The title order: every letter, the missing ones without a
        // section.
        assert_eq!(
            rail(&["#", "B", "D", "Z"], true, 30),
            "#0 a B1 c D2 e f g h i j k l m n o p q r s t u v w x y Z3"
        );
        // A section outside the alphabet at the end comes after Z; one
        // between two letters keeps its place.
        assert_eq!(
            rail(&["A", "T", "VA"], true, 30),
            "# A0 b c d e f g h i j k l m n o p q r s T1 u v w x y z VA2"
        );
        assert_eq!(
            rail(&["E", "É", "F"], true, 30),
            "# a b c d E0 É1 F2 g h i j k l m n o p q r s t u v w x y z"
        );
        // No room for the alphabet: the letters the list has.
        assert_eq!(rail(&["#", "B", "D", "Z"], true, 20), "#0 B1 D2 Z3");
    }

    #[test]
    fn a_rail_too_short_for_its_sections_is_thinned() {
        let years: Vec<String> = (0..12).map(|i| (2026 - i).to_string()).collect();
        let years: Vec<&str> = years.iter().map(String::as_str).collect();
        // Room for five: the first, the middle and the last, and a mark
        // for the middle of what each gap skips.
        assert_eq!(rail(&years, false, 5), "20260 •3 20206 •8 201511");
        // An even room leaves one free, since labels and marks alternate.
        assert_eq!(rail(&years, false, 6), rail(&years, false, 5));
        assert_eq!(rail(&years, false, 3), "20260 •5 201511");
        // No room to speak of: the first alone.
        assert_eq!(rail(&years, false, 2), "20260");
        assert_eq!(rail(&years, false, 0), "20260");
        // Every gap skips something, whatever the sizes.
        for count in 2..60 {
            for fits in 3..count {
                let marks = thinned(count, fits);
                assert!(marks.len() <= fits, "{count} in {fits}");
                assert_eq!(marks.first(), Some(&(0, false)));
                assert_eq!(marks.last(), Some(&(count - 1, false)));
                for three in marks.windows(3).step_by(2) {
                    let [(from, _), (mid, skipped), (to, _)] = three else {
                        unreachable!()
                    };
                    assert!(*skipped && from < mid && mid < to, "{count} in {fits}");
                }
            }
        }
    }

    #[test]
    fn sections_follow_the_sort() {
        let library = library();
        let mut entries: Vec<&Entry> = library.entries.iter().collect();
        let labels = |sections: &[ListSection<&Entry>]| -> Vec<String> {
            sections.iter().map(|s| s.label.clone()).collect()
        };

        Sort::TitleAz.apply(&mut entries);
        let by_title = labels(&entry_sections(Sort::TitleAz, &entries, 30));
        assert!(
            by_title.windows(2).all(|w| w[0] < w[1]),
            "letters in order: {by_title:?}"
        );
        assert!(by_title.iter().all(|label| label.chars().count() == 1));

        // Years while the rail has room for them, then decades.
        Sort::YearNewest.apply(&mut entries);
        let years = labels(&entry_sections(Sort::YearNewest, &entries, 1000));
        let dated: Vec<&String> = years.iter().filter(|label| *label != NO_YEAR).collect();
        assert!(dated.len() > 3, "{years:?}");
        assert!(
            dated
                .iter()
                .all(|label| label.len() == 4 && label.parse::<u16>().is_ok()),
            "{years:?}"
        );
        let decades = labels(&entry_sections(Sort::YearNewest, &entries, 3));
        assert!(decades.len() < years.len());
        assert!(decades.contains(&"2020s".to_owned()), "{decades:?}");
        // What has no date is under words of its own, as on the phone.
        let undated = Entry {
            released: None,
            seasons: None,
            ..entries[0].clone()
        };
        for step in [0, 1] {
            assert_eq!(section_label(Sort::YearNewest, &undated, step), "No date");
        }

        Sort::RatingHighest.apply(&mut entries);
        let by_rating = labels(&entry_sections(Sort::RatingHighest, &entries, 30));
        assert_eq!(by_rating.first().map(String::as_str), Some("10"));
        assert_eq!(by_rating.last().map(String::as_str), Some("–"));
        // One step: no room changes them.
        assert_eq!(
            labels(&entry_sections(Sort::RatingHighest, &entries, 1)),
            by_rating
        );

        // Months with their year, then years.
        Sort::NewestAdded.apply(&mut entries);
        let months = labels(&entry_sections(Sort::NewestAdded, &entries, 1000));
        assert_eq!(months[0], "Oct 26");
        let added = labels(&entry_sections(Sort::NewestAdded, &entries, 1));
        assert_eq!(added[0], "2026");
        assert!(added.len() <= months.len());
    }

    #[test]
    fn counts_are_exact_and_then_ranges() {
        let labels = |counts: &[usize], step| -> Vec<String> {
            let most = counts.iter().copied().max().unwrap_or(0);
            counts.iter().map(|&n| count_label(n, step, most)).collect()
        };
        let counts = [63, 57, 27, 24, 12, 9, 5, 4, 1, 0];
        assert_eq!(
            labels(&counts, 0),
            ["63", "57", "27", "24", "12", "9", "5", "4", "1", "0"]
        );
        // The highest range the list reaches is open-ended; under five
        // the counts stay exact.
        assert_eq!(
            labels(&counts, 1),
            [
                "50+", "50+", "20–49", "20–49", "10–19", "5–9", "5–9", "4", "1", "0"
            ]
        );
        assert_eq!(labels(&[140, 99, 7], 1), ["100+", "50–99", "5–9"]);
        assert_eq!(labels(&[7, 5, 2], 1), ["5+", "5+", "2"]);
        assert_eq!(labels(&[3, 2], 1), ["3", "2"]);
    }

    #[test]
    fn artists_file_under_their_letter_and_various_artists_alone() {
        assert_eq!(artist_initial("The Beatles"), "B");
        assert_eq!(artist_initial("2Pac"), "#");
        assert_eq!(artist_initial(crate::music::VARIOUS_ARTISTS), "VA");
    }

    #[test]
    fn titles_file_under_their_first_letter_or_hash() {
        assert_eq!(title_initial("the thing"), 'T');
        assert_eq!(title_initial("1984"), '#');
        assert_eq!(title_initial("\"Weird\" tales"), 'W');
        assert_eq!(title_initial("éclair"), 'É');
        assert_eq!(title_initial(""), '#');
    }

    #[test]
    fn artist_sort_goes_by_the_artist_and_then_the_title() {
        let library = library();
        let mut entries: Vec<&Entry> = library
            .entries
            .iter()
            .filter(|e| e.media == MediaType::Music)
            .collect();
        Sort::ArtistAz.apply(&mut entries);
        let keys: Vec<_> = entries
            .iter()
            .map(|e| {
                (
                    crate::music::artist_key(crate::music::artist_of(e)),
                    e.title.to_lowercase(),
                )
            })
            .collect();
        assert!(keys.windows(2).all(|w| w[0] <= w[1]), "{keys:?}");
        // By the artist, not by the title: the two orders differ.
        let by_artist = titles(&entries);
        Sort::TitleAz.apply(&mut entries);
        assert_ne!(by_artist, titles(&entries));
        // A leading "The" is ignored, as in the Artists tab.
        let beatles = keys.iter().position(|k| k.0.1 == "beatles");
        assert!(beatles.is_some(), "The Beatles file under B: {keys:?}");
        assert!(Sort::ALL.iter().all(|sort| *sort != Sort::ArtistAz));
        for sort in Sort::WITH_ARTIST.into_iter().chain(Sort::FOR_ARTISTS) {
            assert_eq!(Sort::from_key(sort.key()), Some(sort));
        }
        assert!(Sort::ALL.iter().all(|sort| !sort.by_count()));
        assert!(Sort::WITH_ARTIST.iter().all(|sort| !sort.by_count()));
    }

    #[test]
    fn the_year_sorts_go_by_the_whole_date_within_a_year() {
        let library = library();
        let dated = |title: &str, released: &str| {
            let mut entry = library.entries[0].clone();
            entry.id = format!("shows/{title}");
            entry.title = title.into();
            entry.released = Released::parse(released);
            entry.seasons = None;
            entry
        };
        let made = [
            dated("Carrie", "2026-10-20"),
            dated("East of Eden", "2026-10-01"),
            dated("Harry Potter", "2026-12-25"),
            dated("Sometime", "2026"),
            dated("Autumn", "2026-10"),
            dated("Also October first", "2026-10-01"),
            dated("Last year", "2025-12-31"),
        ];
        let mut entries: Vec<&Entry> = made.iter().collect();
        Sort::YearNewest.apply(&mut entries);
        assert_eq!(
            titles(&entries),
            [
                "Sometime",
                "Harry Potter",
                "Autumn",
                "Carrie",
                "Also October first",
                "East of Eden",
                "Last year"
            ]
        );
        Sort::YearOldest.apply(&mut entries);
        assert_eq!(
            titles(&entries),
            [
                "Last year",
                "Also October first",
                "East of Eden",
                "Carrie",
                "Autumn",
                "Harry Potter",
                "Sometime"
            ]
        );
    }

    #[test]
    fn title_sort_ignores_case_and_year_sorts_put_undated_last() {
        let library = library();
        let mut entries: Vec<&Entry> = library.entries.iter().collect();
        Sort::TitleAz.apply(&mut entries);
        let titles: Vec<String> = entries.iter().map(|e| e.title.to_lowercase()).collect();
        assert!(titles.windows(2).all(|w| w[0] <= w[1]), "{titles:?}");

        Sort::YearNewest.apply(&mut entries);
        let years: Vec<Option<u16>> = entries.iter().map(|e| e.year()).collect();
        let dated: Vec<u16> = years.iter().flatten().copied().collect();
        assert!(dated.windows(2).all(|w| w[0] >= w[1]), "{dated:?}");
        let first_undated = years.iter().position(Option::is_none);
        assert!(first_undated.is_none_or(|i| years[i..].iter().all(Option::is_none)));

        Sort::YearOldest.apply(&mut entries);
        let dated: Vec<u16> = entries.iter().filter_map(|e| e.year()).collect();
        assert!(dated.windows(2).all(|w| w[0] <= w[1]), "{dated:?}");
        // Same year: by the date, and the same date by title A to Z.
        let same: Vec<&&Entry> = entries.iter().filter(|e| e.year() == Some(2023)).collect();
        assert!(same.len() >= 2, "the fixture has several 2023 entries");
        let key = |e: &Entry| {
            (
                e.first_released().map(Released::order),
                e.title.to_lowercase(),
            )
        };
        assert!(same.windows(2).all(|w| key(w[0]) <= key(w[1])));
    }

    #[test]
    fn filters_combine_type_status_decade_and_rating() {
        let library = library();
        let today = Date::parse("2026-10-19").unwrap();
        let filter = Filter {
            decades: [Decade::From(2020)].into_iter().collect(),
            rating: Some((9, 10)),
            ..Filter::default()
        };
        let shown: Vec<&Entry> = library
            .entries
            .iter()
            .filter(|e| filter.matches(e, today))
            .collect();
        assert!(!shown.is_empty());
        for entry in shown {
            assert!(entry.year().is_some_and(|y| (2020..2030).contains(&y)));
            assert!(entry.rating.is_some_and(|r| r >= 9));
            assert!(
                !entry.seasonal_only,
                "seasonal-only stays out without the switch"
            );
        }
    }

    #[test]
    fn rating_sort_puts_unrated_last_and_ties_by_title() {
        let library = library();
        let mut entries: Vec<&Entry> = library.entries_of(MediaType::Movies).collect();
        Sort::RatingHighest.apply(&mut entries);
        let ratings: Vec<_> = entries.iter().map(|e| e.rating).collect();
        let rated = ratings.iter().take_while(|r| r.is_some()).count();
        assert!(ratings[rated..].iter().all(Option::is_none));
        assert!(ratings[..rated].windows(2).all(|w| w[0] >= w[1]));
    }

    #[test]
    fn newest_added_puts_the_later_of_a_same_day_pair_first() {
        let library = library();
        let first = library.entry("movies/the-mummy-1999").unwrap().clone();
        let second = Entry {
            id: "movies/second".into(),
            title: "A second".into(),
            ..first.clone()
        };
        let mut entries = vec![&first, &second];
        Sort::NewestAdded.apply(&mut entries);
        assert_eq!(titles(&entries), ["A second", "The Mummy"]);

        let mut all: Vec<&Entry> = library.entries.iter().collect();
        Sort::NewestAdded.apply(&mut all);
        assert!(all.windows(2).all(|w| w[0].added >= w[1].added));
    }

    #[test]
    fn search_matches_titles_and_tags_case_insensitively() {
        let library = library();
        let mummy = library.entry("movies/the-mummy-1999").unwrap();
        assert!(matches_search(mummy, "MUMMY"));
        assert!(matches_search(mummy, "#lightheart"));
        assert!(!matches_search(mummy, "dracula"));
    }

    #[test]
    fn a_search_suggests_the_tags_it_names_most_used_first() {
        let library = library();
        let music = || library.entries_of(MediaType::Music);
        let found = tag_suggestions(music(), "Classic", &[]);
        assert_eq!(found, [("classic", 6)]);
        // A leading "#" is ignored, and a picked tag is not offered
        // again.
        let found = tag_suggestions(music(), "#ro", &[]);
        assert_eq!(found, [("rock", 6), ("electronic", 2)]);
        let found = tag_suggestions(music(), "ro", &["rock".into()]);
        assert_eq!(found, [("electronic", 2)]);
        let found = tag_suggestions(music(), "o", &[]);
        assert!(found.is_empty(), "one letter suggests nothing");
        // Counted over the entries given: every type has more.
        let everywhere = tag_suggestions(&library.entries, "classic", &[]);
        assert!(everywhere[0].1 > 6);
    }

    #[test]
    fn a_tag_with_an_ampersand_is_searched_and_suggested_as_written() {
        let mut album = library().entries[0].clone();
        album.media = MediaType::Music;
        album.tags = vec!["r&b".into(), "soul".into()];
        assert!(matches_search(&album, "r&b"));
        assert!(matches_search(&album, "#R&B soul"));
        assert!(!matches_search(&album, "r&d"));
        assert_eq!(tag_suggestions([&album], "#r&", &[]), [("r&b", 1)]);
        assert_eq!(tag_suggestions([&album], "&b", &[]), [("r&b", 1)]);
    }

    #[test]
    fn a_tag_is_searched_and_suggested_with_accents_aside() {
        let mut album = library().entries[0].clone();
        album.media = MediaType::Music;
        album.tags = vec!["saint-saëns".into(), "classical".into()];
        let mut other = album.clone();
        other.tags = vec!["zen".into(), "saint-saens".into(), "éden".into()];
        assert!(matches_search(&album, "saens"));
        assert!(matches_search(&album, "#Saint-Saëns"));
        assert!(matches_search(&other, "saëns"));
        assert!(!matches_search(&album, "satie"));
        assert_eq!(
            tag_suggestions([&album, &other], "saens", &[]),
            [("saint-saens", 1), ("saint-saëns", 1)]
        );
        assert_eq!(
            tag_suggestions([&album, &other], "SAËNS", &["saint-saens".into()]),
            [("saint-saëns", 1)]
        );
        // Ties A to Z with accents aside: "é" is not after "z".
        assert_eq!(
            tag_suggestions([&other], "en", &[]),
            [("éden", 1), ("saint-saens", 1), ("zen", 1)]
        );
    }

    #[test]
    fn search_matches_creators_and_rated_tracks() {
        let mut album = library().entries[0].clone();
        album.media = MediaType::Music;
        album.title = "Merry Christmas".into();
        album.creator = Some("Mariah Carey".into());
        album.tags = Vec::new();
        album.tracks = Some(vec![crate::model::Track::rated("Silent Night", None, 8)]);
        assert!(matches_search(&album, "mariah"));
        assert!(matches_search(&album, "CAREY"));
        assert!(matches_search(&album, "silent"));
        assert!(!matches_entry(&album, "silent"));
        assert!(!matches_search(&album, "whitney"));
        // Word by word, in any order: the artist and a rated track.
        assert!(matches_search(&album, "mariah silent"));
        assert!(matches_search(&album, "silent  Carey"));
        assert!(!matches_search(&album, "mariah whitney"));
        // A work heading and a disc's name are not searched.
        album.tracks.as_mut().unwrap()[0].work = Some("Weihnachtsoratorium".into());
        album.disc_names = Some([(2, "Bonus tracks".to_owned())].into());
        assert!(!matches_search(&album, "weihnachtsoratorium"));
        assert!(!matches_search(&album, "bonus"));
    }

    #[test]
    fn status_labels_follow_the_type() {
        assert_eq!(
            status_label(Some(MediaType::Books), EntryStatus::InProgress),
            "Reading"
        );
        assert_eq!(
            status_label(Some(MediaType::Music), EntryStatus::Done),
            "Saved"
        );
        assert_eq!(status_label(None, EntryStatus::InProgress), "In progress");
    }

    #[test]
    fn coming_soon_and_recently_added_filter_by_date() {
        let library = library();
        let filter = Filter {
            not_released: true,
            ..Filter::default()
        };
        let coming: Vec<_> = library
            .entries
            .iter()
            .filter(|e| filter.matches(e, today()))
            .collect();
        assert!(!coming.is_empty());
        assert!(
            coming
                .iter()
                .all(|e| e.status == EntryStatus::Want && !e.is_released_on(today()))
        );

        let filter = Filter {
            recent: true,
            ..Filter::default()
        };
        let since = Date::parse("2026-09-19").unwrap();
        assert!(
            library
                .entries
                .iter()
                .filter(|e| filter.matches(e, today()))
                .all(|e| e.added >= since)
        );
    }

    #[test]
    fn status_options_cover_every_picked_type() {
        let movies = BTreeSet::from([MediaType::Movies]);
        assert!(!status_options(&movies).contains(&EntryStatus::InProgress));
        let music = BTreeSet::from([MediaType::Music]);
        assert_eq!(
            status_options(&music),
            [EntryStatus::Want, EntryStatus::Done]
        );
        let both = BTreeSet::from([MediaType::Movies, MediaType::Books]);
        assert_eq!(status_options(&both).len(), 4);
        assert_eq!(status_options(&BTreeSet::new()).len(), 4);
    }

    #[test]
    fn several_types_read_as_a_list() {
        let filter = Filter {
            recent: true,
            ..Filter::default()
        };
        let types = BTreeSet::from([MediaType::Movies, MediaType::Shows]);
        assert_eq!(
            filter.no_matches_text(&types, None),
            "No movies or shows are added in the past month. Remove a filter to see more."
        );
    }

    #[test]
    fn the_overview_lists_now_and_next() {
        let library = library();
        let overview = Overview::of(&library, today(), &Picked::default(), &Coming::default());
        assert!(
            overview
                .in_progress
                .iter()
                .all(|e| e.status == EntryStatus::InProgress)
        );
        assert_eq!(
            overview.coming.first().map(|row| row.entry.title.as_str()),
            Some("Grand Theft Auto VI")
        );
        assert!(overview.recent.windows(2).all(|w| w[0].added >= w[1].added));
        assert!(overview.top.iter().all(|e| e.rating >= Some(9)));
    }

    #[test]
    fn the_active_plan_is_the_first_started_one_with_work_left() {
        let library = library();
        let active = ActivePlan::of(&library, today()).unwrap();
        assert_eq!(active.plan.id, "halloween-2026");
        assert_eq!((active.done, active.total), (2, 8));
        assert_eq!(active.days_left, Some(12));
        let next: Vec<_> = active.next_up.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(next, ["Mononoke", "The Mummy"]);
    }

    #[test]
    fn a_tag_chosen_per_category_matches_only_that_role() {
        let library = library();
        let baby = "movies/million-dollar-baby-2004";
        let ugly = "movies/the-good-the-bad-and-the-ugly-1966";
        let ids = |filter: &Filter| -> Vec<&str> {
            library
                .entries
                .iter()
                .filter(|e| filter.matches(e, today()))
                .map(|e| e.id.as_str())
                .collect()
        };
        let mut filter = Filter::default();
        filter.toggle_tag("clint-eastwood", Some(TagCategory::Directors));
        assert_eq!(ids(&filter), [baby]);
        assert_eq!(filter.count(), 1);
        assert!(filter.has_tag("clint-eastwood", Some(TagCategory::Directors)));
        assert!(!filter.has_tag("clint-eastwood", Some(TagCategory::Actors)));

        filter.toggle_tag("clint-eastwood", Some(TagCategory::Actors));
        assert_eq!(ids(&filter), [baby], "both roles: where he is both");
        assert_eq!(filter.count(), 2);
        assert_eq!(
            filter.no_matches_text(&BTreeSet::new(), None),
            "No entries are tagged #clint-eastwood · Director and #clint-eastwood · Actor. \
             Remove a filter to see more."
        );

        filter.toggle_tag("clint-eastwood", Some(TagCategory::Directors));
        assert_eq!(ids(&filter), [baby, ugly]);

        // The last role taken away drops the tag; by name it matches any role.
        filter.toggle_tag("clint-eastwood", Some(TagCategory::Actors));
        assert!(filter.is_empty());
        filter.toggle_tag("clint-eastwood", None);
        assert_eq!(ids(&filter), [baby, ugly]);
        assert!(filter.has_tag("clint-eastwood", Some(TagCategory::Directors)));
        filter.toggle_tag("clint-eastwood", Some(TagCategory::Actors));
        assert_eq!(
            filter.tag_chips(),
            [("clint-eastwood".to_owned(), Some(TagCategory::Actors))],
            "a tag chosen by name keeps only the role toggled"
        );
    }

    #[test]
    fn a_series_in_the_library_folds_into_one_row_where_its_first_part_sorts() {
        let library = library();
        let mut movies: Vec<&Entry> = library.entries_of(MediaType::Movies).collect();
        Sort::TitleAz.apply(&mut movies);
        let rows = group_series(&movies);
        assert_eq!(rows.len(), movies.len() - 1, "two parts became one row");
        let at = rows
            .iter()
            .position(|r| matches!(r, Row::Series(_)))
            .unwrap();
        let Row::Series(group) = &rows[at] else {
            unreachable!()
        };
        assert_eq!(group.title(), "The Lord of the Rings");
        assert_eq!(group.subtitle(), "2 movies · 2001–2002");
        assert_eq!(group.done_label(), "1 of 2 done");
        assert_eq!(group.parts[0].series.as_ref().unwrap().number, Some(1));
        // Where "The Lord of the Rings: The Fellowship…" sorts by title.
        assert_eq!(group.lead.id, movies[at].id);

        let mut books: Vec<&Entry> = library.entries_of(MediaType::Books).collect();
        Sort::YearNewest.apply(&mut books);
        let rows = group_series(&books);
        let Row::Series(berserk) = rows.iter().find(|r| matches!(r, Row::Series(_))).unwrap()
        else {
            unreachable!()
        };
        assert_eq!(berserk.count_label(), "3 volumes");
        assert_eq!(berserk.lead.id, "books/berserk-vol-43-2025", "newest first");
        assert!(groups_series_for(None) && groups_series_for(Some(EntryStatus::Dnf)));
        assert!(!groups_series_for(Some(EntryStatus::Want)));
    }
}
