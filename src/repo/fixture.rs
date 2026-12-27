use crate::fixtures;
use crate::model::{Library, codec};

use super::{LibraryRepository, Operation, RepoError};

/// Loads the bundled fixture and keeps every change in memory only.
/// Nothing is ever written anywhere.
#[derive(Debug, Clone)]
pub struct FixtureLibraryRepository {
    library: Library,
    revision: u64,
}

impl FixtureLibraryRepository {
    pub fn load() -> Result<Self, serde_json::Error> {
        Ok(FixtureLibraryRepository {
            library: codec::decode(fixtures::LIBRARY_JSON)?,
            revision: super::next_revision(),
        })
    }
}

impl FixtureLibraryRepository {
    /// `library` kept in memory: the screenshot tour's copy of the real
    /// one, which its states change and nothing writes.
    #[cfg(debug_assertions)]
    pub fn of(library: Library) -> Self {
        FixtureLibraryRepository {
            library,
            revision: super::next_revision(),
        }
    }
}

impl LibraryRepository for FixtureLibraryRepository {
    fn library(&self) -> &Library {
        &self.library
    }

    fn apply(&mut self, operation: Operation) -> Result<&Library, RepoError> {
        // Work on a copy so a failed change leaves nothing half done.
        let mut next = self.library.clone();
        operation.apply_to(&mut next)?;
        self.library = next;
        self.revision = super::next_revision();
        Ok(&self.library)
    }

    fn delete(&mut self) -> std::io::Result<()> {
        self.library = Library::default();
        self.revision = super::next_revision();
        Ok(())
    }

    fn replace(&mut self, library: Library) {
        self.library = library;
        self.revision = super::next_revision();
    }

    fn revision(&self) -> u64 {
        self.revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DiscNames, EntryStatus, PlanItem, TagCategory, Track};
    use crate::repo::TrackPlace;

    const MUMMY: &str = "movies/the-mummy-1999";

    fn repo() -> FixtureLibraryRepository {
        FixtureLibraryRepository::load().unwrap()
    }

    #[test]
    fn set_status_and_rating_change_only_that_entry() {
        let mut repo = repo();
        let before = repo.library().clone();
        repo.apply(Operation::SetStatus {
            id: MUMMY.into(),
            status: EntryStatus::Want,
        })
        .unwrap();
        let library = repo
            .apply(Operation::SetRating {
                id: MUMMY.into(),
                rating: None,
            })
            .unwrap();
        let mummy = library.entry(MUMMY).unwrap();
        assert_eq!((mummy.status, mummy.rating), (EntryStatus::Want, None));
        let others = |l: &Library| {
            l.entries
                .iter()
                .filter(|e| e.id != MUMMY)
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(others(repo.library()), others(&before));
    }

    #[test]
    fn delete_entry_removes_it_from_every_plan() {
        let mut repo = repo();
        let id = "movies/the-thing-1982";
        assert!(
            repo.library()
                .plans
                .iter()
                .any(|p| p.item_for(id).is_some())
        );
        let library = repo
            .apply(Operation::DeleteEntry { id: id.into() })
            .unwrap();
        assert!(library.entry(id).is_none());
        assert!(library.plans.iter().all(|p| p.item_for(id).is_none()));
    }

    #[test]
    fn a_failed_change_leaves_the_library_as_it_was() {
        let mut repo = repo();
        let before = repo.library().clone();
        let duplicate = before.entry(MUMMY).unwrap().clone();
        assert_eq!(
            repo.apply(Operation::AddEntry(duplicate)),
            Err(RepoError::DuplicateEntry(MUMMY.into()))
        );
        assert_eq!(
            repo.apply(Operation::SetRating {
                id: MUMMY.into(),
                rating: Some(11)
            }),
            Err(RepoError::InvalidRating(11))
        );
        assert_eq!(
            repo.apply(Operation::SetPlanItemDone {
                plan: "nope".into(),
                entry: MUMMY.into(),
                done: true
            }),
            Err(RepoError::MissingPlan("nope".into()))
        );
        assert_eq!(repo.library(), &before);
    }

    #[test]
    fn set_plan_item_done_marks_the_item() {
        let mut repo = repo();
        let entry = "books/dracula-1897";
        let library = repo
            .apply(Operation::SetPlanItemDone {
                plan: "halloween-2025".into(),
                entry: entry.into(),
                done: false,
            })
            .unwrap();
        assert!(
            !library
                .plan("halloween-2025")
                .unwrap()
                .item_for(entry)
                .unwrap()
                .done
        );
    }

    #[test]
    fn plan_items_are_added_replaced_and_removed() {
        let mut repo = repo();
        let item = PlanItem {
            entry: MUMMY.into(),
            done: false,
            repeat: true,
            note: String::new(),
            when: None,
        };
        let plan = || "christmas-2026".to_owned();
        repo.apply(Operation::SetPlanItem {
            plan: plan(),
            item: item.clone(),
        })
        .unwrap();
        let library = repo
            .apply(Operation::SetPlanItem {
                plan: plan(),
                item: PlanItem {
                    note: "Again".into(),
                    ..item
                },
            })
            .unwrap();
        let christmas = library.plan("christmas-2026").unwrap();
        assert_eq!(
            christmas.items.iter().filter(|i| i.entry == MUMMY).count(),
            1
        );
        assert_eq!(christmas.item_for(MUMMY).unwrap().note, "Again");
        let library = repo
            .apply(Operation::RemovePlanItem {
                plan: plan(),
                entry: MUMMY.into(),
            })
            .unwrap();
        assert!(
            library
                .plan("christmas-2026")
                .unwrap()
                .item_for(MUMMY)
                .is_none()
        );
    }

    #[test]
    fn a_new_tag_is_filed_once() {
        let mut repo = repo();
        let create = |name: &str| Operation::CreateTag {
            name: name.into(),
            categories: vec![TagCategory::Mood],
        };
        let library = repo.apply(create("eerie")).unwrap();
        assert_eq!(library.category_of("eerie"), Some(TagCategory::Mood));
        assert_eq!(
            repo.apply(create("horror")),
            Err(RepoError::DuplicateTag("horror".into()))
        );
    }

    #[test]
    fn an_albums_own_tracks_are_numbered_and_keep_their_ratings() {
        let mut repo = repo();
        let album = "music/kind-of-blue-miles-davis";
        let track = |title: &str, length: Option<&str>, rating| Track {
            title: title.into(),
            length: length.map(str::to_owned),
            rating,
            ..Track::default()
        };
        let library = repo
            .apply(Operation::SetTracks {
                album: album.into(),
                tracks: vec![
                    track("So What", Some("9:22"), Some(10)),
                    track("Freddie Freeloader", None, None),
                ],
                disc_names: DiscNames::new(),
            })
            .unwrap();
        let entry = library.entry(album).unwrap();
        assert_eq!(
            serde_json::to_string(&entry.tracks).unwrap(),
            r#"[{"n":1,"title":"So What","length":"9:22","rating":10},{"n":2,"title":"Freddie Freeloader"}]"#
        );
        // A rating cleared on a track of the list leaves the track.
        let rate = |title: &str, rating| Operation::SetTrackRating {
            album: album.into(),
            title: title.into(),
            track_id: None,
            place: TrackPlace::default(),
            rating,
        };
        repo.apply(rate("Freddie Freeloader", Some(8))).unwrap();
        let library = repo.apply(rate("So What", None)).unwrap();
        let tracks = library.entry(album).unwrap().tracks.clone().unwrap();
        assert_eq!(
            tracks.iter().map(|t| (t.n, t.rating)).collect::<Vec<_>>(),
            [(Some(1), None), (Some(2), Some(8))]
        );
        // No tracks left: none are stored.
        let library = repo
            .apply(Operation::SetTracks {
                album: album.into(),
                tracks: Vec::new(),
                disc_names: DiscNames::new(),
            })
            .unwrap();
        assert_eq!(library.entry(album).unwrap().tracks, None);
    }

    #[test]
    fn an_album_of_two_discs_numbers_each_and_rates_the_track_that_is_meant() {
        let mut repo = repo();
        let album = "music/kind-of-blue-miles-davis";
        let track = |disc, title: &str| Track {
            disc: Some(disc),
            title: title.into(),
            work: Some("Symphony No. 1".into()),
            ..Track::default()
        };
        let library = repo
            .apply(Operation::SetTracks {
                album: album.into(),
                tracks: vec![track(1, "Allegro"), track(1, "Largo"), track(3, "Allegro")],
                disc_names: DiscNames::from([(3, "Bonus tracks".into())]),
            })
            .unwrap();
        let entry = library.entry(album).unwrap();
        assert_eq!(
            serde_json::to_string(&entry.tracks).unwrap(),
            r#"[{"disc":1,"n":1,"title":"Allegro","work":"Symphony No. 1"},{"disc":1,"n":2,"title":"Largo","work":"Symphony No. 1"},{"disc":2,"n":1,"title":"Allegro","work":"Symphony No. 1"}]"#
        );
        assert_eq!(
            serde_json::to_string(&entry.disc_names).unwrap(),
            r#"{"2":"Bonus tracks"}"#
        );
        let rate = |disc, n, rating| Operation::SetTrackRating {
            album: album.into(),
            title: "Allegro".into(),
            track_id: None,
            place: TrackPlace {
                disc: Some(disc),
                n: Some(n),
                others: Vec::new(),
            },
            rating,
        };
        let ratings = |library: &Library| -> Vec<Option<u8>> {
            let tracks = library.entry(album).unwrap().tracks.as_ref().unwrap();
            tracks.iter().map(|t| t.rating).collect()
        };
        let library = repo.apply(rate(2, 1, Some(9))).unwrap();
        assert_eq!(ratings(library), [None, None, Some(9)]);
        // Back to one disc: no discs and no names.
        let library = repo
            .apply(Operation::SetTracks {
                album: album.into(),
                tracks: vec![track(2, "Allegro")],
                disc_names: DiscNames::from([(2, "Bonus tracks".into())]),
            })
            .unwrap();
        let entry = library.entry(album).unwrap();
        assert_eq!(entry.disc_names, None);
        assert_eq!(entry.tracks.as_ref().unwrap()[0].disc, None);
        assert_eq!(entry.tracks.as_ref().unwrap()[0].n, Some(1));
    }

    #[test]
    fn the_rated_tracks_of_a_linked_album_get_their_discs_together() {
        let mut repo = repo();
        let dirt = "music/dirt-alice-in-chains";
        let rate = |title: &str, id: &str, disc| Operation::SetTrackRating {
            album: dirt.into(),
            title: title.into(),
            track_id: Some(id.into()),
            place: TrackPlace {
                disc: Some(disc),
                n: None,
                others: vec![("Rooster".into(), 2)],
            },
            rating: Some(7),
        };
        // Its stored tracks have no disc yet.
        let before = repo.library().entry(dirt).unwrap().tracks.clone().unwrap();
        assert!(before.iter().all(|t| t.disc.is_none()));
        repo.apply(rate("Allegro", "x:1", 1)).unwrap();
        repo.apply(rate("Allegro", "x:2", 1)).unwrap();
        let library = repo.apply(rate("Allegro", "x:3", 2)).unwrap();
        let tracks = library.entry(dirt).unwrap().tracks.clone().unwrap();
        assert!(tracks.iter().all(|t| t.disc.is_some() && t.n.is_none()));
        let disc = |title: &str| tracks.iter().find(|t| t.title == title).unwrap().disc;
        assert_eq!(disc("Rooster"), Some(2));
        assert_eq!(disc("Them Bones"), Some(1));
        // One title three times, each its own track by its id.
        let allegros = tracks.iter().filter(|t| t.title == "Allegro");
        assert_eq!(allegros.count(), 3);
    }

    #[test]
    fn track_ratings_are_added_changed_and_cleared() {
        let mut repo = repo();
        let dirt = "music/dirt-alice-in-chains";
        let rate = |title: &str, rating| Operation::SetTrackRating {
            album: dirt.into(),
            title: title.into(),
            track_id: None,
            place: TrackPlace::default(),
            rating,
        };
        repo.apply(rate("Would?", Some(10))).unwrap();
        repo.apply(rate("rooster", Some(8))).unwrap();
        let library = repo.apply(rate("Them Bones", None)).unwrap();
        let tracks = library.entry(dirt).unwrap().tracks.clone().unwrap();
        let titles: Vec<_> = tracks
            .iter()
            .map(|t| (t.title.as_str(), t.rating))
            .collect();
        assert_eq!(
            titles,
            [
                ("Rooster", Some(8)),
                ("Down in a Hole", Some(9)),
                ("Would?", Some(10))
            ]
        );
    }

    #[test]
    fn plans_are_added_updated_and_deleted_and_a_tick_starts_one() {
        let mut repo = repo();
        let mut plan = repo.library().plan("christmas-2026").unwrap().clone();
        assert!(!plan.started);
        let library = repo
            .apply(Operation::SetPlanItemDone {
                plan: plan.id.clone(),
                entry: plan.items[0].entry.clone(),
                done: true,
            })
            .unwrap();
        assert!(library.plan("christmas-2026").unwrap().started);

        plan.id = "christmas-2027".into();
        plan.year = Some(2027);
        repo.apply(Operation::AddPlan(plan.clone())).unwrap();
        assert_eq!(
            repo.apply(Operation::AddPlan(plan.clone())),
            Err(RepoError::DuplicatePlan(plan.id.clone()))
        );
        plan.name = "Xmas".into();
        let library = repo.apply(Operation::UpdatePlan(plan.clone())).unwrap();
        assert_eq!(library.plan("christmas-2027").unwrap().name, "Xmas");
        let library = repo.apply(Operation::DeletePlan { id: plan.id }).unwrap();
        assert!(library.plan("christmas-2027").is_none());
        assert!(
            library.entry("movies/die-hard-1988").is_some(),
            "entries stay"
        );
    }

    #[test]
    fn a_tag_can_be_created_in_two_categories() {
        let mut repo = repo();
        let library = repo
            .apply(Operation::CreateTag {
                name: "gothic".into(),
                categories: vec![TagCategory::MusicGenres, TagCategory::Genres],
            })
            .unwrap();
        assert_eq!(
            library.categories_of("gothic"),
            [TagCategory::Genres, TagCategory::MusicGenres],
            "in category order"
        );
        assert_eq!(
            repo.apply(Operation::CreateTag {
                name: "empty".into(),
                categories: Vec::new(),
            }),
            Err(RepoError::NoCategory("empty".into()))
        );
    }

    #[test]
    fn taking_a_role_away_drops_the_tag_where_it_had_only_that_role() {
        let mut repo = repo();
        let library = repo
            .apply(Operation::SetTagCategories {
                name: "clint-eastwood".into(),
                categories: vec![TagCategory::Directors],
            })
            .unwrap();
        assert_eq!(
            library.categories_of("clint-eastwood"),
            [TagCategory::Directors]
        );
        let baby = library.entry("movies/million-dollar-baby-2004").unwrap();
        assert!(baby.tags.iter().any(|t| t == "clint-eastwood"));
        assert!(baby.tag_categories.is_none(), "one category: no pick");
        let ugly = library
            .entry("movies/the-good-the-bad-and-the-ugly-1966")
            .unwrap();
        assert!(
            !ugly.tags.iter().any(|t| t == "clint-eastwood"),
            "he was only an actor there"
        );
        assert!(ugly.tag_categories.is_none());
    }

    #[test]
    fn adding_a_role_keeps_every_entry_as_it_was() {
        let mut repo = repo();
        let library = repo
            .apply(Operation::SetTagCategories {
                name: "hilary-swank".into(),
                categories: vec![TagCategory::Actors, TagCategory::Directors],
            })
            .unwrap();
        let baby = library.entry("movies/million-dollar-baby-2004").unwrap();
        assert_eq!(
            library.categories_on(baby, "hilary-swank"),
            [TagCategory::Actors],
            "the new role is not ticked anywhere"
        );
    }

    #[test]
    fn moving_a_one_category_tag_keeps_every_entry() {
        let mut repo = repo();
        let before = repo.library().tag_counts();
        let classic = before.iter().find(|(t, _)| *t == "classic").unwrap().1;
        let library = repo
            .apply(Operation::SetTagCategories {
                name: "classic".into(),
                categories: vec![TagCategory::Languages],
            })
            .unwrap();
        assert_eq!(library.categories_of("classic"), [TagCategory::Languages]);
        let after = library.tag_counts();
        assert_eq!(
            after.iter().find(|(t, _)| *t == "classic").unwrap().1,
            classic
        );
        assert_eq!(
            repo.apply(Operation::SetTagCategories {
                name: "nobody".into(),
                categories: vec![TagCategory::Other],
            }),
            Err(RepoError::MissingTag("nobody".into()))
        );
    }

    /// Owner's decision of 2026-12-20: any categories together but
    /// Season, each entry ticked in its own.
    #[test]
    fn a_tag_is_shared_by_any_categories_but_season() {
        let mut repo = repo();
        repo.apply(Operation::CreateTag {
            name: "spanish".into(),
            categories: vec![TagCategory::Languages, TagCategory::MusicGenres],
        })
        .unwrap();
        let mut film = repo.library().entry("movies/amelie-2001").unwrap().clone();
        film.tags.push("spanish".into());
        film.set_tag_pick("spanish", vec![TagCategory::Languages]);
        let mut album = repo
            .library()
            .entry("music/kind-of-blue-miles-davis")
            .unwrap()
            .clone();
        album.tags.push("spanish".into());
        album.set_tag_pick("spanish", vec![TagCategory::MusicGenres]);
        repo.apply(Operation::UpdateEntry(film)).unwrap();
        let library = repo.apply(Operation::UpdateEntry(album)).unwrap().clone();
        assert_eq!(
            library.categories_of("spanish"),
            [TagCategory::MusicGenres, TagCategory::Languages]
        );
        assert_eq!(library.count_tag_as("spanish", TagCategory::Languages), 1);
        assert_eq!(library.count_tag_as("spanish", TagCategory::MusicGenres), 1);
        // The file round-trips with the tag under both categories.
        let encoded = crate::model::codec::encode(&library);
        let decoded = crate::model::codec::decode(&encoded).unwrap();
        assert_eq!(decoded, library);
        assert_eq!(crate::model::codec::encode(&decoded), encoded);

        // A third category of any sort keeps both entries as they were.
        let library = repo
            .apply(Operation::SetTagCategories {
                name: "spanish".into(),
                categories: vec![
                    TagCategory::Other,
                    TagCategory::Languages,
                    TagCategory::MusicGenres,
                ],
            })
            .unwrap();
        let film = library.entry("movies/amelie-2001").unwrap();
        assert_eq!(
            library.categories_on(film, "spanish"),
            [TagCategory::Languages]
        );

        // Season stands alone, in both operations, and nothing changes.
        let before = repo.library().clone();
        for categories in [
            vec![TagCategory::Season, TagCategory::Languages],
            vec![TagCategory::Mood, TagCategory::Season],
        ] {
            assert_eq!(
                repo.apply(Operation::SetTagCategories {
                    name: "spanish".into(),
                    categories: categories.clone(),
                }),
                Err(RepoError::SeasonShared("spanish".into()))
            );
            assert_eq!(
                repo.apply(Operation::SetTagCategories {
                    name: "halloween".into(),
                    categories: categories.clone(),
                }),
                Err(RepoError::SeasonShared("halloween".into()))
            );
            assert_eq!(
                repo.apply(Operation::CreateTag {
                    name: "easter".into(),
                    categories,
                }),
                Err(RepoError::SeasonShared("easter".into()))
            );
        }
        assert_eq!(*repo.library(), before);
        // Season alone is a set like any other of one.
        let library = repo
            .apply(Operation::SetTagCategories {
                name: "classic".into(),
                categories: vec![TagCategory::Season],
            })
            .unwrap();
        assert_eq!(library.categories_of("classic"), [TagCategory::Season]);
    }

    fn today() -> crate::model::Date {
        crate::model::Date::parse("2026-10-19").unwrap()
    }

    #[test]
    fn a_seasons_status_sets_the_shows() {
        let mut repo = repo();
        let id = "anime/frieren-beyond-journeys-end-2023";
        assert_eq!(
            repo.library().entry(id).unwrap().status,
            EntryStatus::InProgress
        );
        let library = repo
            .apply(Operation::SetSeasonStatus {
                id: id.into(),
                season: 2,
                status: Some(EntryStatus::Done),
                today: today(),
            })
            .unwrap();
        assert_eq!(library.entry(id).unwrap().status, EntryStatus::Done);
        let library = repo
            .apply(Operation::SetSeasonStatus {
                id: id.into(),
                season: 1,
                status: None,
                today: today(),
            })
            .unwrap();
        assert_eq!(
            library.entry(id).unwrap().status,
            EntryStatus::Done,
            "an unset season does not count"
        );
        assert_eq!(
            repo.apply(Operation::SetSeasonStatus {
                id: id.into(),
                season: 9,
                status: None,
                today: today(),
            }),
            Err(RepoError::MissingSeason(9))
        );
    }

    #[test]
    fn catching_up_marks_the_earlier_seasons_done_and_a_dropped_season_can_go_or_stay() {
        let mut repo = repo();
        let id = "anime/frieren-beyond-journeys-end-2023";
        repo.apply(Operation::SetSeasonStatus {
            id: id.into(),
            season: 1,
            status: None,
            today: today(),
        })
        .unwrap();
        let library = repo
            .apply(Operation::MarkSeasonsDone {
                id: id.into(),
                before: 2,
                today: today(),
            })
            .unwrap();
        let seasons = library.entry(id).unwrap().season_list();
        assert_eq!(seasons[0].status, Some(EntryStatus::Done));
        assert_eq!(
            seasons[1].status,
            Some(EntryStatus::InProgress),
            "later seasons are left alone"
        );

        let library = repo
            .apply(Operation::KeepSeason {
                id: id.into(),
                season: 2,
                today: today(),
            })
            .unwrap();
        assert_eq!(
            library.entry(id).unwrap().season_list()[1].manual,
            Some(true)
        );
        let library = repo
            .apply(Operation::RemoveSeason {
                id: id.into(),
                season: 2,
                today: today(),
            })
            .unwrap();
        let show = library.entry(id).unwrap();
        assert_eq!(show.season_list().len(), 1);
        assert_eq!(show.status, EntryStatus::Done, "one season: its status");
    }

    #[test]
    fn the_series_cover_moves_between_parts() {
        let mut repo = repo();
        let first = "movies/the-lord-of-the-rings-the-fellowship-of-the-ring-2001";
        let second = "movies/the-lord-of-the-rings-the-two-towers-2002";
        let library = repo
            .apply(Operation::SetSeriesCover { id: second.into() })
            .unwrap();
        let cover = |id: &str| library.entry(id).unwrap().series.as_ref().unwrap().cover;
        assert_eq!((cover(first), cover(second)), (None, Some(true)));
        let library = repo
            .apply(Operation::SetSeriesCover { id: first.into() })
            .unwrap();
        let cover = |id: &str| library.entry(id).unwrap().series.as_ref().unwrap().cover;
        assert_eq!((cover(first), cover(second)), (Some(true), None));
        assert_eq!(
            repo.apply(Operation::SetSeriesCover {
                id: "movies/the-mummy-1999".into()
            }),
            Err(RepoError::NotInSeries("movies/the-mummy-1999".into()))
        );
    }
}
