//! All reading and changing of the library goes through
//! [`LibraryRepository`]. Screens never know which implementation they
//! have: the fixture in phase 1, a local file in phase 2, GitHub in phase 3.

mod fixture;
pub mod json;
mod local;

use std::fmt;

pub use fixture::FixtureLibraryRepository;
pub use local::{LocalLibraryRepository, OpenError};

use crate::model::{
    Date, DiscNames, Entry, EntryStatus, Library, MediaType, Plan, PlanItem, Season, TagCategory,
    TagPicks, Track,
};

/// The next revision: one count for every repository, so the library of
/// another repository put in a repository's place never has its number.
pub fn next_revision() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub trait LibraryRepository {
    /// The current library.
    fn library(&self) -> &Library;

    /// Applies one change and returns the resulting library. A change that
    /// cannot apply leaves the library as it was.
    fn apply(&mut self, operation: Operation) -> Result<&Library, RepoError>;

    /// Removes the library from this computer: its file goes and the
    /// library in memory is emptied (Disconnect, "Delete it from this
    /// computer"). The fixture only empties.
    fn delete(&mut self) -> std::io::Result<()>;

    /// Puts `library` in place of the one held, whole: GitHub's copy
    /// taken by the sync, the library a new file was created from, or
    /// the one held with a change already applied to it.
    fn replace(&mut self, library: Library);

    /// The git blob sha of the library in the canonical form, which the
    /// sync compares with its base. The local file remembers it until
    /// the library changes, so a check that finds nothing new encodes
    /// nothing.
    fn canonical_sha(&self) -> String {
        crate::github::blob_sha(crate::model::codec::encode(self.library()).as_bytes())
    }

    /// A number that is another one after every change to the library,
    /// and for every repository: what was worked out from the library
    /// (the lists, `screens::library::Listings`) is good while it stays.
    fn revision(&self) -> u64;
}

/// Every change to the library. Each is small and named, with a readable
/// summary (`Operation::summary`) for the commit messages of phase 3 and
/// a safe re-apply after a sync conflict. None of them reorders existing
/// entries or plans.
#[derive(Debug, Clone, PartialEq)]
pub enum Operation {
    AddEntry(Entry),
    /// Replaces the entry with the same id, in place.
    UpdateEntry(Entry),
    /// Removes the entry and its items in every plan.
    DeleteEntry {
        id: String,
    },
    SetStatus {
        id: String,
        status: EntryStatus,
    },
    /// Links an album to the online match the owner confirmed (Connect in
    /// the Review dialog). An album without a link gets one in no other
    /// way; `Relink` replaces a dead one. The whole answer is one change: `source` is the match's
    /// id; with `keep_cover` the album's own cover stays (one of the
    /// owner's files for good, `cover_keep_mine`), without it the
    /// match's cover is used; `tracks` is the list to store in place of
    /// the album's (its ratings on the match's tracks), `None` leaving it
    /// as it is. An album linked meanwhile on another device stays as it
    /// is.
    /// With `replaces` the album's dead link is that one, and the match
    /// takes its place.
    ConnectAlbum {
        id: String,
        source: String,
        replaces: Option<String>,
        keep_cover: bool,
        tracks: Option<Vec<Track>>,
    },
    /// Puts `to` in the place of the entry's link `from`, which stopped
    /// working, or back again (Undo), or takes the link off the entry
    /// (`None`, Unlink). Everything the owner entered stays. A cover that
    /// was the old link's follows the new one, and goes with Unlink, as
    /// the TMDB show an anime's match brought does. `tracks` is as in
    /// `ConnectAlbum`. An entry whose link is another one meanwhile stays
    /// as it is.
    Relink {
        id: String,
        from: String,
        to: Option<String>,
        tracks: Option<Vec<Track>>,
    },
    SetRating {
        id: String,
        rating: Option<u8>,
    },
    /// Replaces the entry's tags and its picks for tags in several
    /// categories (the details pane's "+ Tag"). Tags no entry or plan uses
    /// any more are dropped, as after an edit.
    SetTags {
        id: String,
        tags: Vec<String>,
        tag_categories: Option<TagPicks>,
    },
    /// Replaces the entry's note (the details pane's note box); empty
    /// clears it.
    SetNote {
        id: String,
        note: String,
    },
    SetPlanItemDone {
        plan: String,
        entry: String,
        done: bool,
    },
    AddPlan(Plan),
    /// Replaces the plan with the same id, in place.
    UpdatePlan(Plan),
    /// The Started switch, which the app turns on by itself on the plan's
    /// first date (`plans::due_starts`).
    SetPlanStarted {
        plan: String,
        started: bool,
    },
    /// "Finish plan" with the day, or "Reopen plan" with none.
    SetPlanFinished {
        plan: String,
        finished: Option<Date>,
    },
    /// Removes the plan; its entries stay in the library.
    DeletePlan {
        id: String,
    },
    /// Files a new tag under one or more categories: Season alone, or any
    /// of the others together. Only the
    /// entry form creates tags, right before the entry that uses it is
    /// saved.
    CreateTag {
        name: String,
        categories: Vec<TagCategory>,
    },
    /// Changes the categories a tag is in. A category taken away takes the
    /// role off every entry, and an entry left with the tag in no category
    /// loses the tag; a move from one category to one other keeps every
    /// entry. A tag back to one category has its picks removed everywhere.
    /// Season stands alone: a set with Season and another is refused.
    SetTagCategories {
        name: String,
        categories: Vec<TagCategory>,
    },
    /// Adds the item to the plan, or replaces the entry's item there.
    SetPlanItem {
        plan: String,
        item: PlanItem,
    },
    RemovePlanItem {
        plan: String,
        entry: String,
    },
    /// Puts an item taken out of a plan back where it was (Undo): right
    /// after the item of the entry `after`, first with none, and last
    /// when that item is gone meanwhile. An item the entry has there
    /// again is replaced in place.
    RestorePlanItem {
        plan: String,
        item: PlanItem,
        after: Option<String>,
    },
    /// Rates a track on an album, or clears it: only rated tracks are
    /// stored. A track is matched by its lookup id when both have one,
    /// else by title, case ignored; `track_id` is stored with a new
    /// rating ("Rate it on the album" passes the song's), and a track
    /// already stored keeps its own. `place` tells tracks of one title
    /// apart ("1. Allegro" on every disc of a box).
    SetTrackRating {
        album: String,
        title: String,
        track_id: Option<String>,
        place: TrackPlace,
        rating: Option<u8>,
    },
    /// Replaces an album's own track list, made by hand for an album
    /// without an online match (and kept by one that was linked since):
    /// the tracks in order, numbered from 1 on each disc here
    /// (`discs::numbered`), each with the rating it carries, and the
    /// names of its discs. An empty list stores none.
    SetTracks {
        album: String,
        tracks: Vec<Track>,
        disc_names: DiscNames,
    },
    /// Sets one season's status (`None` clears it; a show's only season is
    /// then Want); the show's status follows. A season given a status is no
    /// longer "new".
    SetSeasonStatus {
        id: String,
        season: u32,
        status: Option<EntryStatus>,
        today: Date,
    },
    /// Catching up: marks every season before `before` Done.
    MarkSeasonsDone {
        id: String,
        before: u32,
        today: Date,
    },
    /// Replaces a show's seasons (the form, or a plan's untick putting
    /// them back); the show's status follows.
    SetSeasons {
        id: String,
        seasons: Vec<Season>,
        today: Date,
    },
    /// Adds seasons the daily check found (the phone's `AddSeasons`):
    /// only those numbered above the show's highest, so a season removed
    /// in the form never comes back and applying it twice adds nothing
    /// twice. A show that had none drops its own date and has its status
    /// carried over ([`carry_over_status`]). `from` names the split the
    /// seasons are in, written with a show's first seasons; `None` leaves
    /// the entry's `seasons_from` as it is.
    AddSeasons {
        id: String,
        seasons: Vec<Season>,
        from: Option<String>,
        today: Date,
    },
    /// Gives seasons not out yet the dates the lookup has for them now;
    /// `dates` holds each season's number and new date. Seasons added by
    /// hand are left alone.
    SetSeasonDates {
        id: String,
        dates: Vec<Season>,
        today: Date,
    },
    /// Writes the status a show's seasons give, when a season coming out
    /// has changed it (the daily check).
    RefreshShowStatus {
        id: String,
        today: Date,
    },
    /// Writes the split a show's seasons are in (`seasons_from`), once
    /// it was worked out from their shape, so it is not guessed again.
    /// Only for a show with seasons that names no split yet; never for
    /// seasons all set by hand.
    SetSeasonsFrom {
        id: String,
        from: String,
    },
    /// Removes a season the lookup dropped.
    RemoveSeason {
        id: String,
        season: u32,
        today: Date,
    },
    /// Keeps a season the lookup dropped: marks it manual, so it is never
    /// asked about again. The show's status is read again from its seasons.
    KeepSeason {
        id: String,
        season: u32,
        today: Date,
    },
    /// The part whose cover stands for its series in the library list:
    /// `cover` set on `id`, cleared on the series' other parts.
    SetSeriesCover {
        id: String,
    },
}

impl Operation {
    /// The entry the operation changes, for one that changes an entry's
    /// own fields.
    pub fn entry_id(&self) -> Option<&str> {
        match self {
            Operation::UpdateEntry(entry) => Some(&entry.id),
            Operation::SetStatus { id, .. }
            | Operation::ConnectAlbum { id, .. }
            | Operation::Relink { id, .. }
            | Operation::SetRating { id, .. }
            | Operation::SetTags { id, .. }
            | Operation::SetNote { id, .. }
            | Operation::SetSeasonStatus { id, .. }
            | Operation::MarkSeasonsDone { id, .. }
            | Operation::SetSeasons { id, .. }
            | Operation::AddSeasons { id, .. }
            | Operation::SetSeasonDates { id, .. }
            | Operation::RefreshShowStatus { id, .. }
            | Operation::RemoveSeason { id, .. }
            | Operation::KeepSeason { id, .. }
            | Operation::SetSeriesCover { id } => Some(id),
            _ => None,
        }
    }

    /// The entry the operation changes, for one that touches nothing else
    /// of the library: not the tags, the plans or another entry.
    fn only_entry(&self) -> Option<&str> {
        match self {
            Operation::SetStatus { id, .. }
            | Operation::ConnectAlbum { id, .. }
            | Operation::Relink { id, .. }
            | Operation::SetRating { id, .. }
            | Operation::SetNote { id, .. }
            | Operation::SetSeasonStatus { id, .. }
            | Operation::MarkSeasonsDone { id, .. }
            | Operation::SetSeasons { id, .. }
            | Operation::AddSeasons { id, .. }
            | Operation::SetSeasonDates { id, .. }
            | Operation::RefreshShowStatus { id, .. }
            | Operation::SetSeasonsFrom { id, .. }
            | Operation::RemoveSeason { id, .. }
            | Operation::KeepSeason { id, .. } => Some(id),
            _ => None,
        }
    }

    /// A one-line account of the change in the imperative, worded as on
    /// the phone ("Mark The Mummy as done", "Tick The Mummy in Halloween
    /// 2026"): the commit messages and `pending.json`.
    /// `before` is the library the change applies to, for the titles; a
    /// target that is gone is named by its id.
    pub fn summary(&self, before: &Library) -> String {
        let title = |id: &str| {
            before
                .entry(id)
                .map_or_else(|| id.to_owned(), |entry| entry.title.clone())
        };
        let plan_title = |id: &str| before.plan(id).map_or_else(|| id.to_owned(), Plan::title);
        match self {
            Operation::AddEntry(entry) => format!("Add {}", entry.title),
            Operation::UpdateEntry(entry) => format!("Edit {}", entry.title),
            Operation::DeleteEntry { id } => format!("Delete {}", title(id)),
            Operation::SetStatus { id, status } => {
                format!("Mark {} as {}", title(id), status_word(Some(*status)))
            }
            Operation::ConnectAlbum { id, .. } => {
                format!("Connect {} to its online match", title(id))
            }
            Operation::Relink { id, to: None, .. } => {
                format!("Unlink {} from its online match", title(id))
            }
            Operation::Relink { id, .. } => {
                format!("Give {} a new online link", title(id))
            }
            Operation::SetRating {
                id,
                rating: Some(rating),
            } => format!("Rate {} {rating} of 10", title(id)),
            Operation::SetRating { id, rating: None } => {
                format!("Clear the rating of {}", title(id))
            }
            Operation::SetTags { id, .. } => format!("Change the tags on {}", title(id)),
            Operation::SetNote { id, note } if note.is_empty() => {
                format!("Clear the note on {}", title(id))
            }
            Operation::SetNote { id, .. } => format!("Edit the note on {}", title(id)),
            Operation::SetPlanItemDone { plan, entry, done } => format!(
                "{} {} in {}",
                if *done { "Tick" } else { "Untick" },
                title(entry),
                plan_title(plan)
            ),
            Operation::AddPlan(plan) => format!("Add the plan {}", plan.title()),
            Operation::UpdatePlan(plan) => format!("Edit the plan {}", plan.title()),
            Operation::SetPlanStarted { plan, started } => {
                if *started {
                    format!("Start {}", plan_title(plan))
                } else {
                    format!("Mark {} as not started", plan_title(plan))
                }
            }
            Operation::SetPlanFinished { plan, finished } => {
                let verb = if finished.is_some() {
                    "Finish"
                } else {
                    "Reopen"
                };
                format!("{verb} the plan {}", plan_title(plan))
            }
            Operation::DeletePlan { id } => format!("Delete the plan {}", plan_title(id)),
            Operation::CreateTag { name, .. } => format!("Add the tag #{name}"),
            Operation::SetTagCategories { name, categories } => {
                let labels: Vec<&str> = in_order(categories)
                    .into_iter()
                    .map(TagCategory::name)
                    .collect();
                format!("Put the tag #{name} under {}", labels.join(", "))
            }
            Operation::SetPlanItem { plan, item } => {
                let old = before.plan(plan).and_then(|p| p.item_for(&item.entry));
                let (entry, plan) = (title(&item.entry), plan_title(plan));
                let Some(old) = old else {
                    return format!("Add {entry} to {plan}");
                };
                let only = |changed: PlanItem| changed == *item;
                if old.done != item.done
                    && only(PlanItem {
                        done: item.done,
                        ..old.clone()
                    })
                {
                    let tick = if item.done { "Tick" } else { "Untick" };
                    format!("{tick} {entry} in {plan}")
                } else if only(PlanItem {
                    note: item.note.clone(),
                    ..old.clone()
                }) {
                    format!("Edit the note on {entry} in {plan}")
                } else if only(PlanItem {
                    when: item.when,
                    ..old.clone()
                }) {
                    if item.when.is_none() {
                        format!("Clear the date of {entry} in {plan}")
                    } else {
                        format!("Set the date of {entry} in {plan}")
                    }
                } else {
                    format!("Edit {entry} in {plan}")
                }
            }
            Operation::RemovePlanItem { plan, entry } => {
                format!("Remove {} from {}", title(entry), plan_title(plan))
            }
            Operation::RestorePlanItem { plan, item, .. } => {
                format!("Put {} back in {}", title(&item.entry), plan_title(plan))
            }
            Operation::SetTrackRating {
                album,
                title: track,
                rating: Some(rating),
                ..
            } => format!("Rate {track} on {} {rating} of 10", title(album)),
            Operation::SetTrackRating {
                album,
                title: track,
                rating: None,
                ..
            } => format!("Clear the rating of {track} on {}", title(album)),
            Operation::SetTracks { album, tracks, .. } if tracks.is_empty() => {
                format!("Remove the tracks of {}", title(album))
            }
            Operation::SetTracks { album, .. } => format!("Edit the tracks of {}", title(album)),
            Operation::SetSeasonStatus {
                id,
                season,
                status: Some(status),
                ..
            } => format!(
                "Mark {} season {season} as {}",
                title(id),
                status_word(Some(*status))
            ),
            Operation::SetSeasonStatus {
                id,
                season,
                status: None,
                ..
            } => format!("Clear the status of {} season {season}", title(id)),
            Operation::MarkSeasonsDone {
                id, before: upto, ..
            } => {
                let numbers: Vec<u32> = before
                    .entry(id)
                    .map(|show| show.season_list())
                    .unwrap_or_default()
                    .iter()
                    .map(|s| s.season)
                    .filter(|n| n < upto)
                    .collect();
                let what = if numbers.is_empty() {
                    "earlier seasons".to_owned()
                } else {
                    seasons_phrase(&numbers)
                };
                format!("Mark {} {what} as done", title(id))
            }
            Operation::SetSeasons { id, .. } => format!("Set the seasons of {}", title(id)),
            Operation::AddSeasons { id, seasons, .. } => {
                let show = before.entry(id).filter(|show| show.uses_seasons());
                let highest = show.map_or(0, highest_season);
                let numbers: Vec<u32> = seasons
                    .iter()
                    .map(|s| s.season)
                    .filter(|n| show.is_none() || *n > highest)
                    .collect();
                let what = if numbers.is_empty() {
                    "seasons".to_owned()
                } else {
                    seasons_phrase(&numbers)
                };
                format!("Add {what} of {}", title(id))
            }
            Operation::SetSeasonDates { id, .. } => {
                format!("Update the season dates of {}", title(id))
            }
            Operation::RefreshShowStatus { id, .. } => {
                format!("Update the status of {} from its seasons", title(id))
            }
            Operation::SetSeasonsFrom { id, from } => {
                format!("Save the split of the seasons of {} ({from})", title(id))
            }
            Operation::RemoveSeason { id, season, .. } => {
                format!("Remove season {season} of {}", title(id))
            }
            Operation::KeepSeason { id, season, .. } => {
                format!("Keep season {season} of {}", title(id))
            }
            Operation::SetSeriesCover { id } => {
                format!("Use {} as the cover of its series", title(id))
            }
        }
    }

    pub fn apply_to(self, library: &mut Library) -> Result<(), RepoError> {
        match self {
            Operation::AddEntry(mut entry) => {
                if library.entry(&entry.id).is_some() {
                    return Err(RepoError::DuplicateEntry(entry.id));
                }
                entry.settle_only_season();
                library.entries.push(entry);
            }
            Operation::UpdateEntry(mut entry) => {
                entry.settle_only_season();
                let id = entry.id.clone();
                *entry_mut(library, &id)? = entry;
                library.remove_unused_tags();
            }
            Operation::DeleteEntry { id } => {
                entry_mut(library, &id)?;
                library.entries.retain(|entry| entry.id != id);
                for plan in &mut library.plans {
                    plan.items.retain(|item| item.entry != id);
                }
                library.remove_unused_tags();
            }
            Operation::SetStatus { id, status } => entry_mut(library, &id)?.set_status(status),
            Operation::ConnectAlbum {
                id,
                source,
                replaces,
                keep_cover,
                tracks,
            } => {
                rated_in_range(tracks.as_deref())?;
                let album = entry_mut(library, &id)?;
                // Linked on another device meanwhile: that answer stays.
                if album.source.is_some() && album.source != replaces {
                    return Ok(());
                }
                album.source = Some(source);
                if !keep_cover {
                    album.cover_from = None;
                    album.cover_keep_mine = None;
                } else if crate::covers::is_repo(album.cover_from.as_deref()) {
                    album.cover_keep_mine = Some(true);
                }
                if let Some(tracks) = tracks {
                    album.tracks = (!tracks.is_empty()).then_some(tracks);
                    album.disc_names = None;
                }
            }
            Operation::Relink {
                id,
                from,
                to,
                tracks,
            } => {
                rated_in_range(tracks.as_deref())?;
                let entry = entry_mut(library, &id)?;
                if entry.source.as_ref() != Some(&from) {
                    return Ok(());
                }
                let of_link = |cover: &String| {
                    *cover == from || (to.is_none() && Some(cover) == entry.tmdb.as_ref())
                };
                if entry.cover_from.as_ref().is_some_and(of_link) {
                    entry.cover_from = None;
                }
                if to.is_none() {
                    entry.tmdb = None;
                }
                entry.source = to;
                if let Some(tracks) = tracks {
                    entry.tracks = (!tracks.is_empty()).then_some(tracks);
                    entry.disc_names = None;
                }
            }
            Operation::SetRating { id, rating } => {
                if rating.is_some_and(|r| !(1..=10).contains(&r)) {
                    return Err(RepoError::InvalidRating(rating.unwrap_or_default()));
                }
                entry_mut(library, &id)?.rating = rating;
            }
            Operation::SetTags {
                id,
                tags,
                tag_categories,
            } => {
                let entry = entry_mut(library, &id)?;
                entry.tags = tags;
                entry.tag_categories = tag_categories;
                library.remove_unused_tags();
            }
            Operation::SetNote { id, note } => entry_mut(library, &id)?.note = note,
            Operation::SetPlanItemDone { plan, entry, done } => {
                let found = library.plans.iter_mut().find(|p| p.id == plan);
                let plan = found.ok_or(RepoError::MissingPlan(plan))?;
                let found = plan.items.iter_mut().find(|item| item.entry == entry);
                found.ok_or(RepoError::MissingEntry(entry))?.done = done;
                // Ticking an item also turns Started on, as on the phone.
                if done {
                    plan.started = true;
                }
            }
            Operation::AddPlan(plan) => {
                if library.plan(&plan.id).is_some() {
                    return Err(RepoError::DuplicatePlan(plan.id));
                }
                library.plans.push(plan);
            }
            Operation::UpdatePlan(plan) => {
                let id = plan.id.clone();
                *plan_mut(library, &id)? = plan;
                library.remove_unused_tags();
            }
            Operation::SetPlanStarted { plan, started } => {
                plan_mut(library, &plan)?.started = started;
            }
            Operation::SetPlanFinished { plan, finished } => {
                plan_mut(library, &plan)?.finished = finished;
            }
            Operation::DeletePlan { id } => {
                plan_mut(library, &id)?;
                library.plans.retain(|plan| plan.id != id);
                library.remove_unused_tags();
            }
            Operation::CreateTag { name, categories } => {
                if library.all_tags().any(|t| t == name) {
                    return Err(RepoError::DuplicateTag(name));
                }
                if categories.is_empty() {
                    return Err(RepoError::NoCategory(name));
                }
                if !TagCategory::valid_set(&in_order(&categories)) {
                    return Err(RepoError::SeasonShared(name));
                }
                for category in in_order(&categories) {
                    library.tags.entry(category).or_default().push(name.clone());
                }
            }
            Operation::SetTagCategories { name, categories } => {
                let before = library.categories_of(&name);
                let after = in_order(&categories);
                if before.is_empty() {
                    return Err(RepoError::MissingTag(name));
                }
                if after.is_empty() {
                    return Err(RepoError::NoCategory(name));
                }
                if !TagCategory::valid_set(&after) {
                    return Err(RepoError::SeasonShared(name));
                }
                if before == after {
                    return Ok(());
                }
                for category in TagCategory::ALL {
                    let listed = library
                        .tags
                        .get(&category)
                        .is_some_and(|names| names.contains(&name));
                    if after.contains(&category) && !listed {
                        library.tags.entry(category).or_default().push(name.clone());
                    } else if !after.contains(&category) && listed {
                        let names = library.tags.get_mut(&category).expect("listed");
                        names.retain(|n| *n != name);
                        if names.is_empty() {
                            library.tags.remove(&category);
                        }
                    }
                }
                for entry in &mut library.entries {
                    retag(entry, &name, &before, &after);
                }
                library.remove_unused_tags();
            }
            Operation::SetPlanItem { plan, item } => {
                let plan = plan_mut(library, &plan)?;
                match plan.items.iter_mut().find(|i| i.entry == item.entry) {
                    Some(existing) => *existing = item,
                    None => plan.items.push(item),
                }
            }
            Operation::SetTrackRating {
                album,
                title,
                track_id,
                place,
                rating,
            } => {
                if rating.is_some_and(|r| !(1..=10).contains(&r)) {
                    return Err(RepoError::InvalidRating(rating.unwrap_or_default()));
                }
                let album = entry_mut(library, &album)?;
                let tracks = album.tracks.get_or_insert_with(Vec::new);
                place.fill_discs(tracks);
                let found = place.find(tracks, &title, track_id.as_deref());
                match (found, rating) {
                    (Some(index), Some(rating)) => tracks[index].rating = Some(rating),
                    // A track of the album's own list stays, unrated.
                    (Some(index), None) if tracks[index].n.is_some() => {
                        tracks[index].rating = None;
                    }
                    (Some(index), None) => {
                        tracks.remove(index);
                    }
                    (None, Some(rating)) => {
                        let track = Track::rated(title, track_id, rating);
                        add_track(tracks, track, place.disc);
                    }
                    (None, None) => {}
                }
                if tracks.is_empty() {
                    album.tracks = None;
                }
            }
            Operation::SetTracks {
                album,
                tracks,
                disc_names,
            } => {
                rated_in_range(Some(&tracks))?;
                let album = entry_mut(library, &album)?;
                let (tracks, disc_names) = crate::discs::numbered(tracks, &disc_names);
                album.tracks = (!tracks.is_empty()).then_some(tracks);
                album.disc_names = disc_names;
            }
            Operation::SetSeasonStatus {
                id,
                season,
                status,
                today,
            } => {
                let show = entry_mut(library, &id)?;
                // The only season is never not set: cleared, it is Want.
                let only = show.uses_seasons() && show.season_list().len() == 1;
                let status = status.or(only.then_some(EntryStatus::Want));
                let found = show
                    .seasons
                    .as_mut()
                    .and_then(|seasons| seasons.iter_mut().find(|s| s.season == season))
                    .ok_or(RepoError::MissingSeason(season))?;
                found.status = status;
                if status.is_some() {
                    found.fresh = None;
                }
                show.refresh_status(today);
            }
            Operation::MarkSeasonsDone { id, before, today } => {
                let show = entry_mut(library, &id)?;
                for season in show.seasons.iter_mut().flatten() {
                    if season.season < before {
                        season.status = Some(EntryStatus::Done);
                        season.fresh = None;
                    }
                }
                show.refresh_status(today);
            }
            Operation::SetSeasons { id, seasons, today } => {
                let show = entry_mut(library, &id)?;
                let mut seasons = seasons;
                seasons.sort_by_key(|s| s.season);
                show.seasons = (!seasons.is_empty()).then_some(seasons);
                show.refresh_status(today);
            }
            Operation::AddSeasons {
                id,
                seasons,
                from,
                today,
            } => {
                let show = entry_mut(library, &id)?;
                if !show.uses_seasons() {
                    return Ok(());
                }
                let highest = highest_season(show);
                let mut added: Vec<Season> =
                    seasons.into_iter().filter(|s| s.season > highest).collect();
                if added.is_empty() {
                    return Ok(());
                }
                added.sort_by_key(|s| s.season);
                if let Some(from) = from {
                    show.seasons_from = Some(from);
                }
                if show.season_list().is_empty() {
                    // The first seasons of a show from before seasons: its
                    // date goes, its status is carried over.
                    show.released = None;
                    show.seasons = Some(carry_over_status(added, show.status, today));
                } else {
                    // An only season keeps the show's status, also when
                    // it was saved without one.
                    show.settle_only_season();
                    show.seasons.get_or_insert_with(Vec::new).extend(added);
                }
                show.refresh_status(today);
            }
            Operation::SetSeasonDates { id, dates, today } => {
                let show = entry_mut(library, &id)?;
                if !show.uses_seasons() {
                    return Ok(());
                }
                for season in show.seasons.iter_mut().flatten() {
                    let date = dates.iter().find(|d| d.season == season.season);
                    if let Some(date) = date.filter(|_| season.manual != Some(true)) {
                        season.released = date.released;
                    }
                }
                show.refresh_status(today);
            }
            Operation::RefreshShowStatus { id, today } => {
                entry_mut(library, &id)?.refresh_status(today);
            }
            Operation::SetSeasonsFrom { id, from } => {
                let show = entry_mut(library, &id)?;
                if lacks_split(show) {
                    show.seasons_from = Some(from);
                }
            }
            Operation::RemoveSeason { id, season, today } => {
                let show = entry_mut(library, &id)?;
                let seasons = show.seasons.get_or_insert_with(Vec::new);
                let before = seasons.len();
                seasons.retain(|s| s.season != season);
                if seasons.len() == before {
                    return Err(RepoError::MissingSeason(season));
                }
                if seasons.is_empty() {
                    show.seasons = None;
                }
                show.refresh_status(today);
            }
            Operation::KeepSeason { id, season, today } => {
                let show = entry_mut(library, &id)?;
                let found = show
                    .seasons
                    .as_mut()
                    .and_then(|seasons| seasons.iter_mut().find(|s| s.season == season))
                    .ok_or(RepoError::MissingSeason(season))?;
                found.manual = Some(true);
                show.refresh_status(today);
            }
            Operation::SetSeriesCover { id } => {
                let part = entry_mut(library, &id)?;
                let Some(series) = &part.series else {
                    return Err(RepoError::NotInSeries(id));
                };
                let (media, name): (MediaType, String) = (part.media, series.name.clone());
                for entry in &mut library.entries {
                    if entry.media != media {
                        continue;
                    }
                    if let Some(series) = &mut entry.series
                        && crate::model::Series::same(&series.name, &name)
                    {
                        series.cover = (entry.id == id).then_some(true);
                    }
                }
            }
            Operation::RemovePlanItem { plan, entry } => {
                let plan = plan_mut(library, &plan)?;
                let before = plan.items.len();
                plan.items.retain(|item| item.entry != entry);
                if plan.items.len() == before {
                    return Err(RepoError::MissingEntry(entry));
                }
            }
            Operation::RestorePlanItem { plan, item, after } => {
                let plan = plan_mut(library, &plan)?;
                if let Some(existing) = plan.items.iter_mut().find(|i| i.entry == item.entry) {
                    *existing = item;
                } else {
                    let at = match after {
                        None => 0,
                        Some(after) => plan
                            .items
                            .iter()
                            .position(|i| i.entry == after)
                            .map_or(plan.items.len(), |at| at + 1),
                    };
                    plan.items.insert(at, item);
                }
            }
        }
        Ok(())
    }
}

/// A library with changes being made to it: copied once, by the first of
/// them, however many there are.
#[derive(Debug)]
pub struct Draft<'a> {
    from: &'a Library,
    changed: Option<Library>,
}

impl<'a> Draft<'a> {
    pub fn of(from: &'a Library) -> Draft<'a> {
        Draft {
            from,
            changed: None,
        }
    }

    /// The library with the changes made so far.
    pub fn library(&self) -> &Library {
        self.changed.as_ref().unwrap_or(self.from)
    }

    /// Makes one change and says whether it changed anything. One that
    /// fails leaves the library as it was.
    pub fn apply(&mut self, operation: Operation) -> Result<bool, RepoError> {
        let place = |library: &Library, id: &str| library.entries.iter().position(|e| e.id == id);
        // A change to one entry's own fields is told, and taken back, by
        // that entry alone.
        if let Some(at) = operation
            .only_entry()
            .and_then(|id| place(self.library(), id))
        {
            let library = self.changed.get_or_insert_with(|| self.from.clone());
            let before = library.entries[at].clone();
            let done = operation.apply_to(library);
            if done.is_err() {
                library.entries[at] = before;
                return done.map(|()| false);
            }
            return Ok(library.entries[at] != before);
        }
        let mut next = self.library().clone();
        operation.apply_to(&mut next)?;
        let changed = next != *self.library();
        if changed {
            self.changed = Some(next);
        }
        Ok(changed)
    }

    /// The changed library.
    pub fn finish(self) -> Library {
        self.changed.unwrap_or_else(|| self.from.clone())
    }
}

/// Where a rated track is on its album, as the screen that rated it saw
/// it. All of it is left out for a track that has no place there ("Rate
/// it on the album" from a song, a change queued by an older build).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrackPlace {
    /// Its disc, on an album of two or more.
    pub disc: Option<u32>,
    /// Its number in the album's own list.
    pub n: Option<u32>,
    /// The discs of the rated tracks stored before the album's discs were
    /// known, by title: `disc` is on every track of an album or on none.
    pub others: Vec<(String, u32)>,
}

impl TrackPlace {
    /// Gives stored tracks without a disc theirs, once the album is known
    /// to have several. A list of the owner's own is as they made it.
    fn fill_discs(&self, tracks: &mut [Track]) {
        if self.disc.is_none() || tracks.iter().any(|track| track.n.is_some()) {
            return;
        }
        for track in tracks.iter_mut().filter(|track| track.disc.is_none()) {
            let known = self
                .others
                .iter()
                .find(|(title, _)| same_words(title, &track.title));
            track.disc = Some(known.map_or(1, |(_, disc)| *disc));
        }
    }

    /// The stored track that is meant: by lookup id, else by title at the
    /// same place, on the same disc, or anywhere. A title that is only on
    /// another disc of the rated tracks of a linked album is another track.
    fn find(&self, tracks: &[Track], title: &str, id: Option<&str>) -> Option<usize> {
        if id.is_some()
            && let Some(at) = tracks.iter().position(|track| track.id.as_deref() == id)
        {
            return Some(at);
        }
        // On a box of discs a title comes back on one disc too, and only
        // the ids tell those apart.
        let another = |track: &Track| {
            self.disc.is_some() && id.is_some() && track.id.is_some() && track.id.as_deref() != id
        };
        let find = |fits: &dyn Fn(&Track) -> bool| {
            tracks
                .iter()
                .position(|track| same_words(&track.title, title) && !another(track) && fits(track))
        };
        let on_disc = || find(&|track| track.disc == self.disc);
        let exact = self
            .n
            .and_then(|_| find(&|track| track.disc == self.disc && track.n == self.n));
        let own = tracks.iter().any(|track| track.n.is_some());
        exact.or_else(on_disc).or_else(|| {
            (own || self.disc.is_none())
                .then(|| find(&|_| true))
                .flatten()
        })
    }
}

/// Whether two track titles are the same words: the case of A to Z and the
/// style of an apostrophe ("Don’t", "Don't") set aside.
fn same_words(a: &str, b: &str) -> bool {
    let plain = |title: &str| title.replace(['’', '‘', 'ʼ', '`', '´'], "'");
    plain(a).eq_ignore_ascii_case(&plain(b))
}

/// Adds a rated track to an album's stored ones so they stay one list: at
/// the end of a list of the owner's own with the next number, and with a
/// disc when the others have one.
pub fn add_track(tracks: &mut Vec<Track>, mut track: Track, disc: Option<u32>) {
    let numbered = tracks.iter().rev().find(|other| other.n.is_some());
    if let Some(last) = numbered {
        track.n = last.n.map(|n| n + 1);
        track.disc = last.disc;
    } else if tracks.is_empty() || tracks.iter().any(|other| other.disc.is_some()) {
        track.disc = disc.or(tracks.last().and(Some(1)));
    }
    tracks.push(track);
}

fn rated_in_range(tracks: Option<&[Track]>) -> Result<(), RepoError> {
    let mut ratings = tracks.into_iter().flatten().filter_map(|t| t.rating);
    match ratings.find(|rating| !(1..=10).contains(rating)) {
        Some(rating) => Err(RepoError::InvalidRating(rating)),
        None => Ok(()),
    }
}

/// Mid-sentence status words: "want", "in progress", "done", "DNF", or
/// "not set" for none.
fn status_word(status: Option<EntryStatus>) -> &'static str {
    match status {
        None => "not set",
        Some(EntryStatus::Want) => "want",
        Some(EntryStatus::InProgress) => "in progress",
        Some(EntryStatus::Done) => "done",
        Some(EntryStatus::Dnf) => "DNF",
    }
}

/// "season 3", "seasons 1–5", "seasons 2, 4 and 5".
/// Whether a show's seasons are in a split nobody wrote down yet: it has
/// seasons, not all set by hand, and no `seasons_from`.
pub fn lacks_split(show: &Entry) -> bool {
    let seasons = show.season_list();
    show.uses_seasons()
        && show.seasons_from.is_none()
        && !seasons.is_empty()
        && !seasons.iter().all(|s| s.manual == Some(true))
}

/// The highest season number a show has, 0 with none.
fn highest_season(show: &Entry) -> u32 {
    let seasons = show.season_list().iter();
    seasons.map(|s| s.season).max().unwrap_or(0)
}

/// Carries a show's old status into seasons that have none (the phone's
/// `carryOverStatus`): Want or Done goes to every season that is out; In
/// progress or DNF goes to the latest one out, with the earlier ones
/// Done. One season takes the status whether it is out or not. Seasons
/// with any status set are left as they are.
pub fn carry_over_status(seasons: Vec<Season>, status: EntryStatus, today: Date) -> Vec<Season> {
    if seasons.is_empty() || seasons.iter().any(|s| s.status.is_some()) {
        return seasons;
    }
    if seasons.len() == 1 {
        return seasons
            .into_iter()
            .map(|s| Season {
                status: Some(status),
                ..s
            })
            .collect();
    }
    let ahead: Vec<bool> = seasons
        .iter()
        .map(|s| s.is_ahead(&seasons, today))
        .collect();
    let out = seasons.iter().zip(&ahead).filter(|(_, ahead)| !**ahead);
    let Some(latest) = out.map(|(s, _)| s.season).max() else {
        return seasons;
    };
    let whole = matches!(status, EntryStatus::Want | EntryStatus::Done);
    seasons
        .into_iter()
        .zip(ahead)
        .map(|(s, ahead)| {
            if ahead {
                s
            } else if whole || s.season == latest {
                Season {
                    status: Some(status),
                    ..s
                }
            } else {
                Season {
                    status: Some(EntryStatus::Done),
                    ..s
                }
            }
        })
        .collect()
}

fn seasons_phrase(numbers: &[u32]) -> String {
    let mut sorted = numbers.to_vec();
    sorted.sort_unstable();
    let (first, last) = (sorted[0], sorted[sorted.len() - 1]);
    if sorted.len() == 1 {
        return format!("season {first}");
    }
    if last - first == sorted.len() as u32 - 1 {
        return format!("seasons {first}–{last}");
    }
    let head: Vec<String> = sorted[..sorted.len() - 1]
        .iter()
        .map(u32::to_string)
        .collect();
    format!("seasons {} and {last}", head.join(", "))
}

/// `categories` without repeats, in category order.
fn in_order(categories: &[TagCategory]) -> Vec<TagCategory> {
    TagCategory::ALL
        .into_iter()
        .filter(|c| categories.contains(c))
        .collect()
}

/// An entry's share of a tag's category change, as the phone's
/// `SetTagCategories` does it.
fn retag(entry: &mut Entry, name: &str, before: &[TagCategory], after: &[TagCategory]) {
    if !entry.tags.iter().any(|t| t == name) {
        return;
    }
    if before.len() == 1 && after.len() == 1 {
        // A move: the tag is on the entry as its one category, whatever
        // it was.
        entry.set_tag_pick(name, Vec::new());
        return;
    }
    let had = entry.categories_of(name, before);
    let kept: Vec<TagCategory> = after.iter().copied().filter(|c| had.contains(c)).collect();
    if kept.is_empty() {
        entry.tags.retain(|t| t != name);
        entry.set_tag_pick(name, Vec::new());
    } else if after.len() == 1 {
        entry.set_tag_pick(name, Vec::new());
    } else {
        entry.set_tag_pick(name, kept);
    }
}

fn plan_mut<'a>(library: &'a mut Library, id: &str) -> Result<&'a mut Plan, RepoError> {
    let found = library.plans.iter_mut().find(|plan| plan.id == id);
    found.ok_or_else(|| RepoError::MissingPlan(id.to_owned()))
}

fn entry_mut<'a>(library: &'a mut Library, id: &str) -> Result<&'a mut Entry, RepoError> {
    let found = library.entries.iter_mut().find(|entry| entry.id == id);
    found.ok_or_else(|| RepoError::MissingEntry(id.to_owned()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoError {
    MissingEntry(String),
    MissingPlan(String),
    DuplicateEntry(String),
    DuplicateTag(String),
    MissingTag(String),
    NoCategory(String),
    /// Season with another category: a season tag is in Season alone.
    SeasonShared(String),
    DuplicatePlan(String),
    InvalidRating(u8),
    MissingSeason(u32),
    NotInSeries(String),
}

impl fmt::Display for RepoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RepoError::MissingEntry(id) => write!(f, "no entry {id}"),
            RepoError::MissingPlan(id) => write!(f, "no plan {id}"),
            RepoError::DuplicateEntry(id) => write!(f, "an entry {id} already exists"),
            RepoError::DuplicateTag(name) => write!(f, "a tag #{name} already exists"),
            RepoError::MissingTag(name) => write!(f, "no tag #{name}"),
            RepoError::NoCategory(name) => write!(f, "#{name} needs at least one category"),
            RepoError::SeasonShared(name) => {
                write!(f, "#{name} cannot be in Season and another category")
            }
            RepoError::DuplicatePlan(id) => write!(f, "a plan {id} already exists"),
            RepoError::InvalidRating(rating) => write!(f, "rating {rating} is not 1 to 10"),
            RepoError::MissingSeason(n) => write!(f, "no season {n}"),
            RepoError::NotInSeries(id) => write!(f, "{id} is in no series"),
        }
    }
}

impl std::error::Error for RepoError {}

/// The status of a show and its seasons after each change, by the cases
/// both apps run.
#[cfg(test)]
mod season_status_tests {
    use serde_json::Value;

    use super::*;
    use crate::fixtures;
    use crate::model::{EntryKind, codec};

    const CASES: &str = include_str!("../../assets/fixtures/season_status.json");

    fn read<T: serde::de::DeserializeOwned>(value: &Value) -> T {
        serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{e}: {value}"))
    }

    /// The case's show, made of the fixture's The Bear.
    fn show(library: &Library, id: &str, media: MediaType, state: &Value) -> Entry {
        Entry {
            id: id.into(),
            media,
            kind: (media == MediaType::Anime).then_some(EntryKind::Series),
            status: read(&state["status"]),
            seasons: Some(read(&state["seasons"])),
            ..library.entry("shows/the-bear-2022").unwrap().clone()
        }
    }

    #[test]
    fn a_show_and_its_only_season_have_one_status() {
        let json: Value = serde_json::from_str(CASES).expect("the fixture is JSON");
        let today = Date::parse(json["today"].as_str().unwrap()).unwrap();
        let fixture: Library = codec::decode(fixtures::LIBRARY_JSON).unwrap();
        for media in [MediaType::Shows, MediaType::Anime] {
            for case in json["cases"].as_array().unwrap() {
                let name = &case["name"];
                let id = || "case".to_owned();
                let mut library = fixture.clone();
                if !case["before"].is_null() {
                    let before = show(&library, "case", media, &case["before"]);
                    library.entries.push(before);
                }
                for step in case["steps"].as_array().unwrap() {
                    let (key, value) = step["do"].as_object().unwrap().iter().next().unwrap();
                    let operation = match key.as_str() {
                        "add" => Operation::AddEntry(show(&library, "case", media, value)),
                        "set_status" => Operation::SetStatus {
                            id: id(),
                            status: read(value),
                        },
                        "set_season_status" => Operation::SetSeasonStatus {
                            id: id(),
                            season: read(&value["season"]),
                            status: read(&value["status"]),
                            today,
                        },
                        "announce" => Operation::AddSeasons {
                            id: id(),
                            seasons: read(value),
                            from: None,
                            today,
                        },
                        "remove_season" => Operation::RemoveSeason {
                            id: id(),
                            season: read(value),
                            today,
                        },
                        "refresh" => Operation::RefreshShowStatus { id: id(), today },
                        "keep_season" => Operation::KeepSeason {
                            id: id(),
                            season: read(value),
                            today,
                        },
                        "mark_done_before" => Operation::MarkSeasonsDone {
                            id: id(),
                            before: read(value),
                            today,
                        },
                        "set_seasons" => Operation::SetSeasons {
                            id: id(),
                            seasons: read(value),
                            today,
                        },
                        "set_dates" => Operation::SetSeasonDates {
                            id: id(),
                            dates: read(value),
                            today,
                        },
                        "edit" => Operation::UpdateEntry(show(&library, "case", media, value)),
                        other => panic!("no step {other}"),
                    };
                    operation.apply_to(&mut library).unwrap();
                    let now = library.entry("case").unwrap();
                    let status: EntryStatus = read(&step["status"]);
                    let seasons: Vec<Season> = read(&step["seasons"]);
                    assert_eq!(now.status, status, "{media:?}, {name}: {step}");
                    assert_eq!(now.season_list(), seasons, "{media:?}, {name}: {step}");
                }
            }
        }
    }
}

#[cfg(test)]
mod track_tests {
    use serde_json::Value;

    use super::*;
    use crate::fixtures;
    use crate::model::codec;

    /// The cases both apps run on a track's rating (`tracks.json`).
    #[test]
    fn a_rating_changes_one_track_and_adds_none_twice() {
        fn read<T: serde::de::DeserializeOwned>(value: &Value) -> T {
            serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{e}: {value}"))
        }
        let cases = fixtures::shared_cases("tracks.json");
        let id = "music/dirt-alice-in-chains";
        for case in cases["rate"].as_array().unwrap() {
            let (name, rate) = (&case["name"], &case["rate"]);
            let mut library: Library = codec::decode(fixtures::LIBRARY_JSON).unwrap();
            entry_mut(&mut library, id).unwrap().tracks = read(&case["before"]);
            let operation = Operation::SetTrackRating {
                album: id.into(),
                title: read(&rate["title"]),
                track_id: read(&rate["id"]),
                place: TrackPlace {
                    disc: read(&rate["disc"]),
                    n: read(&rate["n"]),
                    others: Vec::new(),
                },
                rating: read(&rate["rating"]),
            };
            operation.apply_to(&mut library).unwrap();
            let after: Option<Vec<Track>> = read(&case["after"]);
            assert_eq!(library.entry(id).unwrap().tracks, after, "{name}");
        }
    }
}

#[cfg(test)]
mod summary_tests {
    use super::*;
    use crate::fixtures;
    use crate::model::{PlanWhen, codec};

    const MUMMY: &str = "movies/the-mummy-1999";
    const DRACULA: &str = "books/dracula-1897";
    const DIRT: &str = "music/dirt-alice-in-chains";
    const FRIEREN: &str = "anime/frieren-beyond-journeys-end-2023";
    const TOWERS: &str = "movies/the-lord-of-the-rings-the-two-towers-2002";
    const HALLOWEEN: &str = "halloween-2025";

    fn today() -> Date {
        Date::parse("2026-10-19").unwrap()
    }

    #[test]
    fn every_change_has_a_summary_in_the_phones_words() {
        let library: Library = codec::decode(fixtures::LIBRARY_JSON).unwrap();
        let title = |id: &str| library.entry(id).unwrap().title.clone();
        let mummy = library.entry(MUMMY).unwrap().clone();
        let halloween = library.plan(HALLOWEEN).unwrap().clone();
        let plan = halloween.title();
        let item = halloween.item_for(DRACULA).unwrap().clone();
        let (frieren, dracula, dirt) = (title(FRIEREN), title(DRACULA), title(DIRT));
        let id = |s: &str| s.to_owned();
        let in_plan = |item: PlanItem| Operation::SetPlanItem {
            plan: id(HALLOWEEN),
            item,
        };
        let tick = if item.done { "Untick" } else { "Tick" };
        let cases = [
            (
                Operation::AddEntry(mummy.clone()),
                "Add The Mummy".to_owned(),
            ),
            (
                Operation::UpdateEntry(mummy.clone()),
                "Edit The Mummy".into(),
            ),
            (
                Operation::DeleteEntry { id: id(MUMMY) },
                "Delete The Mummy".into(),
            ),
            (
                Operation::DeleteEntry {
                    id: id("movies/gone"),
                },
                "Delete movies/gone".into(),
            ),
            (
                Operation::SetStatus {
                    id: id(MUMMY),
                    status: EntryStatus::InProgress,
                },
                "Mark The Mummy as in progress".into(),
            ),
            (
                Operation::SetRating {
                    id: id(MUMMY),
                    rating: Some(9),
                },
                "Rate The Mummy 9 of 10".into(),
            ),
            (
                Operation::SetRating {
                    id: id(MUMMY),
                    rating: None,
                },
                "Clear the rating of The Mummy".into(),
            ),
            (
                Operation::SetPlanItemDone {
                    plan: id(HALLOWEEN),
                    entry: id(DRACULA),
                    done: false,
                },
                format!("Untick {dracula} in {plan}"),
            ),
            (
                Operation::AddPlan(halloween.clone()),
                format!("Add the plan {plan}"),
            ),
            (
                Operation::UpdatePlan(halloween.clone()),
                format!("Edit the plan {plan}"),
            ),
            (
                Operation::DeletePlan { id: id(HALLOWEEN) },
                format!("Delete the plan {plan}"),
            ),
            (
                Operation::CreateTag {
                    name: id("eerie"),
                    categories: vec![TagCategory::Mood],
                },
                "Add the tag #eerie".into(),
            ),
            (
                Operation::SetTagCategories {
                    name: id("clint-eastwood"),
                    categories: vec![TagCategory::Actors, TagCategory::Directors],
                },
                "Put the tag #clint-eastwood under Directors, Actors".into(),
            ),
            (
                in_plan(PlanItem {
                    entry: id(MUMMY),
                    done: false,
                    repeat: false,
                    note: String::new(),
                    when: None,
                }),
                format!("Add The Mummy to {plan}"),
            ),
            (
                in_plan(PlanItem {
                    done: !item.done,
                    ..item.clone()
                }),
                format!("{tick} {dracula} in {plan}"),
            ),
            (
                in_plan(PlanItem {
                    note: id("Again"),
                    ..item.clone()
                }),
                format!("Edit the note on {dracula} in {plan}"),
            ),
            (
                in_plan(PlanItem {
                    when: Some(PlanWhen {
                        from: today(),
                        to: today(),
                    }),
                    ..item.clone()
                }),
                format!("Set the date of {dracula} in {plan}"),
            ),
            (
                in_plan(PlanItem {
                    note: id("x"),
                    repeat: !item.repeat,
                    ..item.clone()
                }),
                format!("Edit {dracula} in {plan}"),
            ),
            (
                Operation::RemovePlanItem {
                    plan: id(HALLOWEEN),
                    entry: id(DRACULA),
                },
                format!("Remove {dracula} from {plan}"),
            ),
            (
                Operation::RestorePlanItem {
                    plan: id(HALLOWEEN),
                    item: item.clone(),
                    after: None,
                },
                format!("Put {dracula} back in {plan}"),
            ),
            (
                Operation::SetTrackRating {
                    album: id(DIRT),
                    title: id("Would?"),
                    track_id: None,
                    place: TrackPlace::default(),
                    rating: Some(10),
                },
                format!("Rate Would? on {dirt} 10 of 10"),
            ),
            (
                Operation::SetTrackRating {
                    album: id(DIRT),
                    title: id("Would?"),
                    track_id: None,
                    place: TrackPlace::default(),
                    rating: None,
                },
                format!("Clear the rating of Would? on {dirt}"),
            ),
            (
                Operation::SetTracks {
                    album: id(DIRT),
                    tracks: vec![Track::default()],
                    disc_names: DiscNames::new(),
                },
                format!("Edit the tracks of {dirt}"),
            ),
            (
                Operation::SetSeasonStatus {
                    id: id(FRIEREN),
                    season: 2,
                    status: Some(EntryStatus::Done),
                    today: today(),
                },
                format!("Mark {frieren} season 2 as done"),
            ),
            (
                Operation::SetSeasonStatus {
                    id: id(FRIEREN),
                    season: 2,
                    status: None,
                    today: today(),
                },
                format!("Clear the status of {frieren} season 2"),
            ),
            (
                Operation::MarkSeasonsDone {
                    id: id(FRIEREN),
                    before: 2,
                    today: today(),
                },
                format!("Mark {frieren} season 1 as done"),
            ),
            (
                Operation::MarkSeasonsDone {
                    id: id(FRIEREN),
                    before: 1,
                    today: today(),
                },
                format!("Mark {frieren} earlier seasons as done"),
            ),
            (
                Operation::SetSeasons {
                    id: id(FRIEREN),
                    seasons: Vec::new(),
                    today: today(),
                },
                format!("Set the seasons of {frieren}"),
            ),
            (
                Operation::RemoveSeason {
                    id: id(FRIEREN),
                    season: 2,
                    today: today(),
                },
                format!("Remove season 2 of {frieren}"),
            ),
            (
                Operation::KeepSeason {
                    id: id(FRIEREN),
                    season: 2,
                    today: today(),
                },
                format!("Keep season 2 of {frieren}"),
            ),
            (
                Operation::SetSeriesCover { id: id(TOWERS) },
                format!("Use {} as the cover of its series", title(TOWERS)),
            ),
        ];
        for (operation, expected) in cases {
            assert_eq!(operation.summary(&library), expected, "{operation:?}");
        }
    }

    #[test]
    fn seasons_are_phrased_as_one_a_run_or_a_list() {
        assert_eq!(seasons_phrase(&[3]), "season 3");
        assert_eq!(seasons_phrase(&[1, 2, 3]), "seasons 1–3");
        assert_eq!(seasons_phrase(&[5, 4]), "seasons 4–5");
        assert_eq!(seasons_phrase(&[2, 4, 5]), "seasons 2, 4 and 5");
        assert_eq!(status_word(None), "not set");
        assert_eq!(status_word(Some(EntryStatus::Dnf)), "DNF");
    }
}
