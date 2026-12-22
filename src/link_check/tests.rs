use std::sync::{Arc, Mutex};

use super::source::{Verdict, ids_in, read};
use super::*;
use crate::lookup::{Failure, FailureKind, Hits, Match, ShowSeasons, Source, fake};
use crate::matches::{self, Edit};
use crate::model::{EntryKind, EntryStatus, Released};

/// A source that answers with the records it is given and, for any other
/// id, as its provider says "not found".
struct Catalog {
    id: &'static str,
    types: &'static [MediaType],
    records: Vec<(String, Value)>,
    /// The records with the outside id asked for (`raw_by`).
    by: Value,
    albums: Vec<(Match, Option<u32>)>,
    /// What a search by title finds.
    found: Option<Match>,
    seasons: Vec<Season>,
    /// No answer at all.
    down: Mutex<Option<Failure>>,
}

impl Catalog {
    fn new(id: &'static str, types: &'static [MediaType]) -> Catalog {
        Catalog {
            id,
            types,
            records: Vec::new(),
            by: Value::Null,
            albums: Vec::new(),
            found: None,
            seasons: Vec::new(),
            down: Mutex::new(None),
        }
    }

    fn with(mut self, source: &str, record: Value) -> Catalog {
        self.records.push((source.to_owned(), record));
        self
    }

    fn service(self) -> Service {
        Service::with(vec![Arc::new(self)], true)
    }
}

fn status(status: u16) -> Failure {
    Failure {
        status: Some(status),
        ..Failure::other("scripted")
    }
}

/// A provider's own "there is no such record".
fn missing(provider: &str) -> Reply<Value> {
    match provider {
        "deezer" => Ok(json!({"error": {"type": "DataException", "code": 800}})),
        "anilist" => Ok(json!({"Media": null})),
        "igdb" => Ok(json!([])),
        "itunes" => Ok(json!({"resultCount": 0, "results": []})),
        _ => Err(status(404)),
    }
}

impl Source for Catalog {
    fn id(&self) -> &'static str {
        self.id
    }

    fn name(&self) -> &'static str {
        self.id
    }

    fn types(&self) -> &'static [MediaType] {
        self.types
    }

    fn search(&self, _: &str, _: MediaType, _: usize) -> Reply<Hits> {
        Ok(Hits::of(Vec::new()))
    }

    fn match_title(
        &self,
        _: &str,
        _: MediaType,
        _: Option<u16>,
        _: Option<&str>,
    ) -> Reply<Option<Match>> {
        Ok(self.found.clone())
    }

    fn cover_url(&self, _: &str, _: MediaType) -> Reply<Option<String>> {
        Ok(None)
    }

    fn seasons(&self, _: &str) -> Reply<Option<ShowSeasons>> {
        Ok(Some(ShowSeasons {
            seasons: self.seasons.clone(),
            canceled: false,
            kind: Some(EntryKind::Series),
        }))
    }

    fn is_music(&self) -> bool {
        self.id == "deezer"
    }

    fn albums_titled(&self, _: &str, _: Option<&str>) -> Reply<Vec<(Match, Option<u32>)>> {
        Ok(self.albums.clone())
    }

    fn raw_record(&self, source: &str) -> Reply<Value> {
        if let Some(failure) = self.down.lock().unwrap().clone() {
            return Err(failure);
        }
        let known = self.records.iter().find(|(id, _)| id == source);
        known.map_or_else(|| missing(self.id), |(_, record)| Ok(record.clone()))
    }

    fn raw_by(&self, _: &str, _: MediaType) -> Reply<Value> {
        Ok(self.by.clone())
    }
}

fn day(text: &str) -> Date {
    Date::parse(text).unwrap()
}

fn entry(id: &str, title: &str, source: &str) -> Entry {
    let media = MediaType::ALL
        .into_iter()
        .find(|media| id.starts_with(media.key()))
        .unwrap();
    Entry {
        id: id.to_owned(),
        media,
        title: title.to_owned(),
        creator: Some("My Morning Jacket".to_owned()),
        released: Released::parse("2008"),
        kind: match media {
            MediaType::Music => Some(EntryKind::Album),
            MediaType::Anime => Some(EntryKind::Series),
            _ => None,
        },
        source: Some(source.to_owned()),
        tracks: None,
        ..fake::irish_pub_songs()
    }
}

fn ask(entry: Entry, last: Snapshot, misses: &[&str], today: &str) -> Ask {
    Ask {
        entry,
        last: Some(last),
        tracks: Vec::new(),
        misses: misses.iter().map(|text| day(text)).collect(),
        standing: Standing::Confirmed,
        today: day(today),
    }
}

/// Two clear "not found"s, and the day of the third.
const TWICE: [&str; 2] = ["2026-12-14", "2026-12-18"];
const TODAY: &str = "2026-12-21";

/// Deezer's album with `tracks`, by its number.
fn deezer_album(id: u32, title: &str, tracks: &[(&str, u32)]) -> Value {
    let data: Vec<Value> = tracks
        .iter()
        .zip(1..)
        .map(|((title, seconds), n)| json!({"id": id * 100 + n, "title": title, "duration": seconds}))
        .collect();
    json!({
        "id": id, "title": title, "release_date": "2015-03-03",
        "artist": {"name": "My Morning Jacket"}, "tracks": {"data": data},
    })
}

const SONGS: [(&str, u32); 4] = [
    ("Evil Urges", 321),
    ("Highly Suspicious", 187),
    ("I'm Amazed", 274),
    ("Librarian", 261),
];

/// Evil Urges, the link of which (album 1) is dead, in a catalog with
/// `others` by their number and tracks.
fn dead_album(others: &[(u32, &[(&str, u32)])]) -> (Service, Ask) {
    const MUSIC: &[MediaType] = &[MediaType::Music];
    let mut catalog = Catalog::new("deezer", MUSIC);
    for (id, tracks) in others {
        let source = format!("deezer:album:{id}");
        let found = Match {
            creator: Some("My Morning Jacket".to_owned()),
            kind: Some(EntryKind::Album),
            ..Match::new(MediaType::Music, "Evil Urges", &source)
        };
        catalog.albums.push((found, Some(tracks.len() as u32)));
        catalog = catalog.with(&source, deezer_album(*id, "Evil Urges", tracks));
    }
    let record = deezer_album(1, "Evil Urges", &SONGS);
    let Verdict::Alive(mut last) = read("deezer:album:1", Ok(record)).unwrap() else {
        panic!("a record");
    };
    last.released = Released::parse("2008");
    let album = entry("music/evil-urges", "Evil Urges", "deezer:album:1");
    (catalog.service(), ask(album, *last, &TWICE, TODAY))
}

// Dead, or down.

#[test]
fn a_link_is_dead_after_three_clear_misses_over_days() {
    let (service, mut ask) = dead_album(&[]);
    ask.misses.clear();
    let mut on = |today: &str| {
        ask.today = day(today);
        let outcome = look(&service, &ask).unwrap();
        if let Outcome::Missing(misses) = &outcome {
            ask.misses = misses.clone();
        }
        outcome
    };
    for (today, counted) in [
        ("2026-12-14", 1),
        // The same day and the next count for nothing.
        ("2026-12-14", 1),
        ("2026-12-15", 1),
        ("2026-12-16", 2),
        ("2026-12-17", 2),
    ] {
        match on(today) {
            Outcome::Missing(misses) => assert_eq!(misses.len(), counted, "{today}"),
            other => panic!("{today}: {other:?}"),
        }
    }
    let Outcome::Broken { not_found, .. } = on("2026-12-18") else {
        panic!("the third one breaks it");
    };
    assert_eq!(
        not_found,
        ["2026-12-14", "2026-12-16", "2026-12-18"].map(day)
    );
}

#[test]
fn of_many_misses_the_first_and_the_last_two_are_kept() {
    let mut days = Vec::new();
    for today in ["2026-12-01", "2026-12-05", "2026-12-09", "2026-12-13"] {
        assert!(count_miss(&mut days, day(today)));
    }
    assert_eq!(days, ["2026-12-01", "2026-12-09", "2026-12-13"].map(day));
    assert!(is_dead(&days));
    assert!(!is_dead(&days[..2]));
}

#[test]
fn a_source_that_is_down_says_nothing_about_a_link() {
    let (_, ask) = dead_album(&[]);
    for failure in [
        Failure::new(FailureKind::Offline, "timed out"),
        Failure::new(FailureKind::RateLimited, "slow down"),
        status(500),
        status(503),
        // Not how Deezer says it.
        status(404),
    ] {
        let catalog = Catalog::new("deezer", &[MediaType::Music]);
        *catalog.down.lock().unwrap() = Some(failure.clone());
        assert_eq!(look(&catalog.service(), &ask), Err(failure));
    }
}

#[test]
fn a_link_that_works_starts_the_count_over() {
    let (_, ask) = dead_album(&[]);
    let catalog = Catalog::new("deezer", &[MediaType::Music])
        .with("deezer:album:1", deezer_album(1, "Evil Urges", &SONGS));
    let Outcome::Alive(shown) = look(&catalog.service(), &ask).unwrap() else {
        panic!("it is there");
    };
    assert_eq!(shown.seen, Some(day(TODAY)));
    assert_eq!(shown.tracks.len(), 4);
}

#[test]
fn each_source_has_its_own_not_found() {
    for source in [
        "tmdb:movie:1",
        "tmdb:tv:1",
        "anilist:1",
        "igdb:1",
        "deezer:album:1",
        "deezer:track:1",
        "itunes:1",
        "itunes:album:1",
        "openlibrary:OL1W",
        "googlebooks:x",
    ] {
        let provider = Match::provider_of(source);
        assert_eq!(
            read(source, missing(provider)),
            Ok(Verdict::Gone),
            "{source}"
        );
        for status_ in [429, 500, 503] {
            assert!(read(source, Err(status(status_))).is_err(), "{source}");
        }
        // An answer that is no record is no verdict either.
        assert!(read(source, Ok(json!({"note": "maintenance"}))).is_err());
    }
}

#[test]
fn an_open_library_redirect_is_followed_and_a_deleted_work_is_gone() {
    let redirect = json!({"type": {"key": "/type/redirect"}, "location": "/works/OL2W"});
    let moved = read("openlibrary:OL1W", Ok(redirect.clone())).unwrap();
    assert_eq!(moved, Verdict::Moved("openlibrary:OL2W".to_owned()));
    let deleted = json!({"type": {"key": "/type/delete"}});
    assert_eq!(read("openlibrary:OL1W", Ok(deleted)), Ok(Verdict::Gone));

    let work = json!({"type": {"key": "/type/work"}, "key": "/works/OL2W", "title": "Dracula"});
    let catalog = Catalog::new("openlibrary", &[MediaType::Books])
        .with("openlibrary:OL1W", redirect)
        .with("openlibrary:OL2W", work);
    let book = entry("books/dracula-1897", "Dracula", "openlibrary:OL1W");
    let last = Snapshot::of_entry(&book, &[]);
    // At once: the source said so itself.
    let ask = ask(book, last, &[], TODAY);
    match look(&catalog.service(), &ask).unwrap() {
        Outcome::Relink { to, reason, .. } => {
            assert_eq!(to.source, "openlibrary:OL2W");
            assert_eq!(reason, Reason::Merged);
        }
        other => panic!("{other:?}"),
    }
}

// Replaced without asking.

#[test]
fn an_album_is_relinked_to_the_one_identical_album() {
    // One of the tracks may be another, lengths may be off by seconds, and
    // the year is not looked at.
    let near = [
        ("Evil Urges", 323),
        ("Highly Suspicious", 187),
        ("I'm Amazed", 273),
        ("Another Song", 200),
    ];
    let (service, ask) = dead_album(&[(2, &near), (3, &SONGS[..3])]);
    match look(&service, &ask).unwrap() {
        Outcome::Relink {
            last, to, reason, ..
        } => {
            assert_eq!(last.source, "deezer:album:1");
            assert_eq!(to.source, "deezer:album:2");
            assert_eq!(reason, Reason::Reissued);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_album_less_certain_is_a_broken_link_with_a_replacement() {
    let two_off = [SONGS[0], SONGS[1], ("One", 100), ("Two", 100)];
    let longer = [
        SONGS[0],
        SONGS[1],
        SONGS[2],
        SONGS[3],
        ("Evil Urges (Live)", 348),
    ];
    let slower = SONGS.map(|(title, seconds)| (title, seconds + 9));
    for (case, others) in [
        ("two identical", vec![(2, &SONGS[..]), (3, &SONGS[..])]),
        ("two tracks off", vec![(2, &two_off[..])]),
        ("a track more", vec![(2, &longer[..])]),
        ("other lengths", vec![(2, &slower[..])]),
    ] {
        let (service, ask) = dead_album(&others);
        match look(&service, &ask).unwrap() {
            Outcome::Broken { replacement, .. } => {
                assert_eq!(replacement.unwrap().source, "deezer:album:2", "{case}");
            }
            other => panic!("{case}: {other:?}"),
        }
    }
    // Hardly the same album: none is offered.
    let (service, ask) = dead_album(&[(2, &[("One", 1), ("Two", 2), ("Three", 3), ("Four", 4)])]);
    let outcome = look(&service, &ask).unwrap();
    assert!(matches!(
        outcome,
        Outcome::Broken {
            replacement: None,
            ..
        }
    ));
}

#[test]
fn only_a_link_the_owner_confirmed_is_relinked() {
    let (service, mut ask) = dead_album(&[(2, &SONGS)]);
    ask.standing = Standing::Unseen;
    let outcome = look(&service, &ask).unwrap();
    assert!(matches!(
        outcome,
        Outcome::Broken {
            replacement: Some(_),
            ..
        }
    ));
    // Listed without a replacement: one that turns up is offered.
    ask.standing = Standing::Broken { replacement: false };
    let outcome = look(&service, &ask).unwrap();
    assert!(matches!(
        outcome,
        Outcome::Broken {
            replacement: Some(_),
            ..
        }
    ));
    for standing in [Standing::Kept, Standing::Broken { replacement: true }] {
        ask.standing = standing;
        assert_eq!(look(&service, &ask).unwrap(), Outcome::Missing(Vec::new()));
    }
}

fn tmdb_movie(id: u32, imdb: &str) -> Value {
    json!({
        "id": id, "title": "Weapons", "release_date": "2025-08-06", "runtime": 129,
        "imdb_id": imdb, "credits": {
            "cast": [{"name": "Julia Garner"}],
            "crew": [{"name": "Zach Cregger", "job": "Director"}],
        },
    })
}

#[test]
fn a_movie_is_relinked_by_its_imdb_id_alone() {
    let link = "tmdb:movie:1";
    let last = match read(link, Ok(tmdb_movie(1, "tt1"))).unwrap() {
        Verdict::Alive(last) => *last,
        other => panic!("{other:?}"),
    };
    assert_eq!((last.runtime, last.cast.len()), (Some(129), 1));
    let movie = entry("movies/weapons-2025", "Weapons", link);
    let found = Match::new(MediaType::Movies, "Weapons", "tmdb:movie:2");
    let outcome = |by: Value, last: Snapshot| {
        let mut catalog = Catalog::new("tmdb", &[MediaType::Movies])
            .with("tmdb:movie:2", tmdb_movie(2, "tt1"))
            .with("tmdb:movie:3", tmdb_movie(3, "tt1"));
        catalog.by = by;
        catalog.found = Some(found.clone());
        look(&catalog.service(), &ask(movie.clone(), last, &TWICE, TODAY)).unwrap()
    };
    let one = json!({"movie_results": [{"id": 2}]});
    match outcome(one.clone(), last.clone()) {
        Outcome::Relink {
            to, reason, split, ..
        } => {
            assert_eq!(to.source, "tmdb:movie:2");
            assert_eq!((reason, split), (Reason::Merged, false));
        }
        other => panic!("{other:?}"),
    }
    // Two with the id, or no id to go by: the title's is only offered.
    let two = json!({"movie_results": [{"id": 2}, {"id": 3}]});
    let unknown = Snapshot {
        imdb: None,
        ..last.clone()
    };
    for (by, last) in [(two, last), (one, unknown)] {
        let outcome = outcome(by, last);
        assert!(
            matches!(
                outcome,
                Outcome::Broken {
                    replacement: Some(_),
                    ..
                }
            ),
            "{outcome:?}"
        );
    }
}

fn season(number: u32, released: &str) -> Season {
    Season {
        season: number,
        released: Released::parse(released),
        status: Some(EntryStatus::Done),
        fresh: None,
        manual: None,
    }
}

#[test]
fn a_merged_anime_keeps_its_seasons_and_says_when_the_split_changed() {
    let own = [season(1, "2023-09-29"), season(2, "2026-01-16")];
    let record =
        |id: u32| json!({"Media": {"id": id, "idMal": 52991, "title": {"english": "Frieren"}}});
    let mut anime = entry("anime/frieren-2023", "Frieren", "anilist:1");
    anime.seasons = Some(own.to_vec());
    let last = Snapshot {
        mal: Some(52991),
        ..Snapshot::new("anilist:1", "Frieren")
    };
    for (theirs, changed) in [
        (own.to_vec(), false),
        // A season more is the season check's business.
        (
            vec![own[0].clone(), own[1].clone(), season(3, "2027")],
            false,
        ),
        (vec![season(1, "2023-09-29")], true),
        (vec![own[0].clone(), season(2, "2024-01-05")], true),
    ] {
        let mut catalog = Catalog::new("anilist", &[MediaType::Anime]).with("anilist:2", record(2));
        catalog.by = json!({"Page": {"media": [{"id": 1}, {"id": 2}]}});
        catalog.seasons = theirs;
        let ask = ask(anime.clone(), last.clone(), &TWICE, TODAY);
        match look(&catalog.service(), &ask).unwrap() {
            Outcome::Relink {
                to, reason, split, ..
            } => {
                assert_eq!(to.source, "anilist:2");
                assert_eq!((reason, split), (Reason::Merged, changed));
            }
            other => panic!("{other:?}"),
        }
    }
    let ids = ids_in(&json!({"tv_results": [{"id": 7}]}), MediaType::Shows);
    assert_eq!(ids, ["tmdb:tv:7"]);
}

#[test]
fn a_game_and_a_book_are_never_relinked() {
    let game =
        json!([{"id": 2, "name": "Silksong", "platforms": [{"name": "PC (Microsoft Windows)"}]}]);
    let work = json!({"type": {"key": "/type/work"}, "key": "/works/OL2W", "title": "Silksong"});
    let cases = [
        (
            "igdb",
            MediaType::Games,
            "games/silksong",
            "igdb:1",
            "igdb:2",
            game,
        ),
        (
            "openlibrary",
            MediaType::Books,
            "books/silksong",
            "openlibrary:OL1W",
            "openlibrary:OL2W",
            work,
        ),
    ];
    for (provider, media, id, dead, other, record) in cases {
        let types: &'static [MediaType] = if media == MediaType::Games {
            &[MediaType::Games]
        } else {
            &[MediaType::Books]
        };
        let mut catalog = Catalog::new(provider, types).with(other, record);
        catalog.found = Some(Match::new(media, "Silksong", other));
        let entry = entry(id, "Silksong", dead);
        let last = Snapshot::of_entry(&entry, &[]);
        let outcome = look(&catalog.service(), &ask(entry, last, &TWICE, TODAY)).unwrap();
        match outcome {
            Outcome::Broken { replacement, .. } => assert_eq!(replacement.unwrap().source, other),
            other => panic!("{other:?}"),
        }
    }
}

// Home's toast.

#[test]
fn home_mentions_ten_or_an_old_one_at_most_once_a_month() {
    let today = day("2026-12-22");
    let rows = |count: usize, since: &str| vec![(String::new(), day(since)); count];
    assert!(!nudges(&[], None, today));
    assert!(!nudges(&rows(9, "2026-12-01"), None, today));
    assert!(nudges(&rows(10, "2026-12-01"), None, today));
    assert!(!nudges(&rows(1, "2026-10-23"), None, today), "60 days");
    assert!(nudges(&rows(1, "2026-10-22"), None, today), "61 days");
    let many = rows(20, "2026-10-01");
    assert!(
        !nudges(&many, Some(day("2026-11-23")), today),
        "29 days ago"
    );
    assert!(nudges(&many, Some(day("2026-11-22")), today));
}

// What is checked, and when.

fn id_of(work: Option<Work>) -> Option<String> {
    work.map(|work| match work {
        Work::Link(ask) => ask.entry.id,
        Work::Album(album) => album.id,
    })
}

#[test]
fn a_pass_goes_through_each_title_once_and_is_remembered() {
    let dir = storage::TempDir::new("links");
    let service = Catalog::new("deezer", &[MediaType::Music]).service();
    let mut quiet = fake::irish_pub_songs();
    quiet.id = "music/quiet".into();
    let unknown = entry("games/a", "A", "igdb:1");
    let mut library = Library::default();
    library.entries = vec![
        entry("music/a", "A", "deezer:album:1"),
        unknown,
        fake::irish_pub_songs(),
        quiet,
        entry("music/b", "B", "deezer:album:2"),
    ];
    let mut answers = Matches::default();
    answers.apply(&Edit::Stop {
        id: "music/quiet".into(),
        date: None,
    });
    let today = day("2026-12-01");
    let mut store = Store::at(&dir.0);
    let next = |store: &mut Store, today| id_of(store.next(&library, &answers, &service, today));
    assert_eq!(next(&mut store, today).as_deref(), Some("music/a"));
    assert_eq!(next(&mut store, today), None, "one at a time");
    store.finish("music/a", "deezer:album:1", vec![today], today);
    assert_eq!(
        next(&mut store, today).as_deref(),
        Some(fake::irish_pub_songs().id.as_str())
    );
    // No answer: a pause, and the others first after it.
    store.failed();
    assert_eq!(next(&mut store, today), None);
    store.paused = None;
    assert_eq!(next(&mut store, today).as_deref(), Some("music/b"));
    store.finish("music/b", "deezer:album:2", Vec::new(), today);
    let line = |store: &Store, today| store.line(&library, &answers, &service, today);
    assert_eq!(
        line(&store, today),
        "First full check under way · 2 of 3 titles so far"
    );
    let irish = next(&mut store, today).expect("the one that failed");
    store.finish(&irish, "", Vec::new(), today);
    assert_eq!(next(&mut store, today), None);
    assert_eq!(line(&store, today), "Last full check Dec 1 · 3 albums");

    // On this computer the next time, with the missing link looked at again
    // before the next pass begins.
    storage::settle();
    let mut store = Store::at(&dir.0);
    assert_eq!(line(&store, today), "Last full check Dec 1 · 3 albums");
    assert_eq!(store.misses("music/a"), [today]);
    assert_eq!(next(&mut store, day("2026-12-02")), None);
    assert_eq!(
        next(&mut store, day("2026-12-03")).as_deref(),
        Some("music/a")
    );
    store.finish("music/a", "deezer:album:1", Vec::new(), day("2026-12-03"));
    assert_eq!(next(&mut store, day("2026-12-10")), None);
    assert_eq!(
        next(&mut store, day("2026-12-15")).as_deref(),
        Some("music/a")
    );
}

#[test]
fn a_snapshot_is_kept_for_its_link_alone() {
    let dir = storage::TempDir::new("link-snapshots");
    let mut store = Store::at(&dir.0);
    let shown = demo::severance(true, "tmdb:tv:2");
    store.keep("shows/severance", &shown);
    storage::settle();
    let store = Store::at(&dir.0);
    assert_eq!(store.snapshot("shows/severance", "tmdb:tv:2"), Some(shown));
    assert_eq!(store.snapshot("shows/severance", "tmdb:tv:1"), None);
}

// The two columns.

#[test]
fn what_differs_is_marked_inside_the_text() {
    let last = demo::evil_urges(12, "deezer:album:1", "Evil Urges");
    let now = demo::evil_urges(15, "deezer:album:2", "Evil Urges (Deluxe)");
    let marked = |runs: Vec<compare::Run>| -> String {
        let marked = runs.into_iter().filter(|(_, differs)| *differs);
        marked.map(|(words, _)| words).collect()
    };
    assert_eq!(
        marked(compare::words(&now.title, &last.title)).trim(),
        "(Deluxe)"
    );
    assert_eq!(
        marked(compare::facts_line(&now, Some(&last))),
        "15 tracks· 63:33"
    );
    let album = entry("music/a", "Evil Urges", "deezer:album:1");
    assert_eq!(
        compare::evidence(&album, &last, &now),
        "12 of 12 tracks match. The replacement has 3 extra tracks."
    );
    let compare::Details::Tracks(discs) = compare::details(&now, Some(&last), MediaType::Music)
    else {
        panic!("tracks");
    };
    assert!(discs.len() == 1 && discs[0].head.is_none());
    let extra: Vec<usize> = discs[0]
        .tracks
        .iter()
        .filter(|l| l.title.1)
        .map(|l| l.number)
        .collect();
    assert_eq!(extra, [13, 14, 15]);

    let last = demo::severance(false, "tmdb:tv:1");
    let now = demo::severance(true, "tmdb:tv:2");
    let show = entry("shows/severance", "Severance", "tmdb:tv:1");
    assert_eq!(
        compare::evidence(&show, &last, &now),
        "Same IMDb ID (tt11280740). All 19 episodes match. The replacement also lists 1 special."
    );
    assert!(marked(compare::facts_line(&now, Some(&last))).contains("1 special"));
    let compare::Details::Seasons(seasons) = compare::details(&now, Some(&last), MediaType::Shows)
    else {
        panic!("seasons");
    };
    let extra: Vec<&str> = seasons
        .iter()
        .filter(|s| s.name.1)
        .map(|s| s.name.0.as_str())
        .collect();
    assert_eq!(extra, ["Specials"]);
}

#[test]
fn the_demo_is_what_the_file_can_hold() {
    let mut library = Library::default();
    let mut rows = Matches::default();
    demo::show(&mut library, &mut rows, day("2026-12-22"));
    let text = matches::encode(&rows);
    assert_eq!(matches::decode(&text).unwrap(), rows);
    assert_eq!(rows.suggestions(&library).len(), 5);
    assert_eq!(rows.broken(&library).len(), 2);
    assert_eq!(rows.relinked(&library).len(), 3);
    assert_eq!(rows.quiet(&library).len(), 4);
    assert_eq!(rows.unseen(&library).len(), 10);
}

// In the app.

use crate::app::{App, LinksMessage, Message as AppMessage};
use crate::matches::Reason as Why;
use crate::model::Track;
use crate::repo::Operation;
use crate::screens::library_data::{self, Message as Data, broken};
use crate::screens::{Screen, settings};

const ALBUM: &str = "music/evil-urges";

/// Evil Urges in the library, one of its tracks rated, with its dead link
/// checked for the third time against a catalog with `others`.
fn with_dead_album(others: &[(u32, &[(&str, u32)])]) -> App {
    let mut app = App::new(Screen::Library);
    app.today = day(TODAY);
    let (service, mut ask) = dead_album(others);
    ask.entry.tracks = Some(vec![Track::rated(
        "Highly Suspicious",
        Some("deezer:track:102".into()),
        9,
    )]);
    ask.entry.cover_from = Some("repo:music/evil-urges.jpg".into());
    app.apply(Operation::AddEntry(ask.entry.clone()));
    checked(&mut app, &service, &ask);
    app
}

/// Hands the app the answer to a check.
fn checked(app: &mut App, service: &Service, ask: &Ask) {
    let result = look(service, ask).map(Box::new);
    let _ = app.update(AppMessage::Links(LinksMessage::Checked {
        id: ask.entry.id.clone(),
        source: ask.entry.source.clone().unwrap(),
        result: result.map_err(|failure| failure.is_transient()),
    }));
}

fn album(app: &App) -> &Entry {
    app.repo.library().entry(ALBUM).unwrap()
}

fn page(app: &mut App, message: Data) {
    let _ = app.update(AppMessage::Settings(settings::Message::Data(message)));
}

fn open_page(app: &mut App) {
    app.screen = Screen::Settings;
    let _ = app.update(AppMessage::Settings(settings::Message::OpenLibraryData));
}

fn shows(app: &App, words: &str) -> bool {
    let size = iced::Size::new(1600.0, 900.0);
    let mut ui = iced_test::Simulator::with_size(crate::app::settings(), size, app.view());
    ui.find(words).is_ok()
}

#[test]
fn a_relinked_album_keeps_what_is_the_owners_and_undo_puts_it_back() {
    let mut app = with_dead_album(&[(2, &SONGS)]);
    let before = {
        let mut album = album(&app).clone();
        assert_eq!(album.source.as_deref(), Some("deezer:album:2"));
        assert_eq!(
            album.cover_from.as_deref(),
            Some("repo:music/evil-urges.jpg")
        );
        let rated = &album.tracks.as_ref().unwrap()[0];
        assert_eq!(
            (rated.id.as_deref(), rated.rating),
            (Some("deezer:track:202"), Some(9))
        );
        let row = app.matches.matches.relinked_link(&album).expect("logged");
        assert_eq!(
            (row.reason, row.seen, row.split),
            (Why::Reissued, false, false)
        );
        album.source = Some("deezer:album:1".into());
        album.tracks.as_mut().unwrap()[0].id = Some("deezer:track:102".into());
        album
    };
    assert_eq!(app.unseen_links().len(), 1);

    open_page(&mut app);
    assert!(app.unseen_links().is_empty(), "opening the page is looking");
    page(&mut app, Data::Relinked);
    assert!(shows(&app, "Evil Urges"));
    page(&mut app, Data::Undo(ALBUM.into()));
    assert_eq!(album(&app), &before);
    let matches = &app.matches.matches;
    let row = matches
        .broken_link(album(&app))
        .expect("under Broken links");
    assert_eq!(row.replacement.as_ref().unwrap().source, "deezer:album:2");
    assert_eq!(row.not_found, [day(TODAY)]);
    assert!(matches.relinked(app.repo.library()).is_empty());
    let page = app.settings_page.data.as_ref().unwrap();
    assert!(page.dialog.is_none(), "the list was left empty");
}

#[test]
fn undo_on_another_computer_keeps_the_ratings() {
    let mut app = with_dead_album(&[(2, &SONGS)]);
    // What the links showed is known where the relink was made alone.
    app.links = Store::default();
    app.undo_relink(ALBUM);
    assert_eq!(album(&app).source.as_deref(), Some("deezer:album:1"));
    let tracks = album(&app).tracks.clone().unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(
        (tracks[0].title.as_str(), tracks[0].rating),
        ("Highly Suspicious", Some(9))
    );
}

#[test]
fn a_broken_link_changes_nothing_until_the_owner_decides() {
    let longer = [SONGS[0], SONGS[1], SONGS[2], SONGS[3], ("Live", 100)];
    let broken = || {
        let mut app = with_dead_album(&[(2, &longer)]);
        assert_eq!(album(&app).source.as_deref(), Some("deezer:album:1"));
        open_page(&mut app);
        page(&mut app, Data::Broken);
        assert!(shows(&app, "This link stopped working"));
        assert!(shows(&app, "Use replacement"));
        app
    };
    let on = |app: &mut App, message| page(app, Data::OnBroken(message));

    let mut app = broken();
    on(&mut app, broken::Message::Use);
    assert_eq!(album(&app).source.as_deref(), Some("deezer:album:2"));
    assert_eq!(album(&app).tracks.as_ref().unwrap()[0].rating, Some(9));
    assert!(album(&app).cover_from.is_some());
    assert!(app.matches.matches.broken(app.repo.library()).is_empty());
    assert!(app.settings_page.data.as_ref().unwrap().dialog.is_none());

    let mut app = broken();
    let before = album(&app).clone();
    on(&mut app, broken::Message::Unlink);
    assert_eq!(
        album(&app),
        &Entry {
            source: None,
            ..before.clone()
        }
    );
    assert!(app.matches.matches.broken(app.repo.library()).is_empty());

    let mut app = broken();
    on(&mut app, broken::Message::Keep);
    assert_eq!(album(&app), &before);
    assert!(app.matches.matches.is_kept(album(&app)));
    // Another "not found" says nothing; once it works the flag goes.
    let (service, mut ask) = dead_album(&[]);
    ask.standing = Standing::Kept;
    checked(&mut app, &service, &ask);
    assert!(app.matches.matches.is_kept(album(&app)));
    let alive = Catalog::new("deezer", &[MediaType::Music])
        .with("deezer:album:1", deezer_album(1, "Evil Urges", &SONGS));
    checked(&mut app, &alive.service(), &ask);
    assert!(!app.matches.matches.is_kept(album(&app)));
}

#[test]
fn unlink_takes_what_came_with_the_link_alone() {
    let mut app = App::new(Screen::Library);
    let mut anime = entry("anime/frieren-2023", "Frieren", "anilist:1");
    anime.tmdb = Some("tmdb:tv:209867".into());
    anime.cover_from = anime.tmdb.clone();
    anime.seasons = Some(vec![season(1, "2023-09-29")]);
    app.apply(Operation::AddEntry(anime.clone()));
    app.unlink(&anime.id);
    let after = app.repo.library().entry(&anime.id).unwrap().clone();
    let bare = Entry {
        source: None,
        tmdb: None,
        cover_from: None,
        ..anime
    };
    assert_eq!(after, bare);
}

#[test]
fn a_changed_split_waits_for_the_owner() {
    let mut app = App::new(Screen::Library);
    let mut anime = entry("anime/frieren-2023", "Frieren", "anilist:1");
    let own = vec![season(1, "2023-09-29"), season(2, "2026-01-16")];
    anime.seasons = Some(own.clone());
    app.apply(Operation::AddEntry(anime.clone()));
    let mut catalog = Catalog::new("anilist", &[MediaType::Anime]).with(
        "anilist:2",
        json!({"Media": {"id": 2, "idMal": 52991, "title": {"english": "Frieren"}}}),
    );
    catalog.by = json!({"Page": {"media": [{"id": 2}]}});
    catalog.seasons = vec![season(1, "2023-09-29")];
    let last = Snapshot {
        mal: Some(52991),
        ..Snapshot::new("anilist:1", "Frieren")
    };
    let ask = ask(anime.clone(), last, &TWICE, TODAY);
    checked(&mut app, &catalog.service(), &ask);
    let now = app.repo.library().entry(&anime.id).unwrap();
    assert_eq!(now.source.as_deref(), Some("anilist:2"));
    assert_eq!(now.season_list(), own, "the seasons stay");
    let split = |app: &App| {
        let now = app.repo.library().entry(&anime.id).unwrap();
        app.matches.matches.relinked_link(now).unwrap().split
    };
    assert!(split(&app));
    open_page(&mut app);
    page(&mut app, Data::Relinked);
    assert!(shows(&app, "Review season split"));
    app.split_looked_at(&anime.id);
    assert!(!split(&app));
    assert!(!shows(&app, "Review season split"));
}

#[test]
fn an_answer_about_a_link_changed_meanwhile_says_nothing() {
    let (service, ask) = dead_album(&[(2, &SONGS)]);
    let mut app = App::new(Screen::Library);
    let other = Entry {
        source: Some("deezer:album:9".into()),
        ..ask.entry.clone()
    };
    app.apply(Operation::AddEntry(other.clone()));
    checked(&mut app, &service, &ask);
    assert_eq!(album(&app), &other);
    assert_eq!(app.matches.matches, Matches::default());
}

#[test]
fn the_page_lists_what_the_design_lists() {
    let mut app = App::new(Screen::Library);
    let _ = app.show_links("nudge");
    assert!(shows(&app, "10 online links changed since you last looked"));
    let _ = app.show_links("settings");
    assert!(shows(&app, "5 suggestions and 2 broken links to review"));
    let _ = app.show_links("page");
    for words in [
        "Suggestions",
        "Broken links",
        "Relinked automatically",
        "Not suggesting",
    ] {
        assert!(shows(&app, words), "{words}");
    }
    assert!(!app.links_nudge, "opening it is looking");
    // What was new when it opened stays counted while it is open.
    assert_eq!(app.settings_page.data.as_ref().unwrap().fresh.len(), 3);

    let _ = app.show_links("broken");
    assert!(shows(&app, "1 of 2"));
    assert!(shows(&app, "Show details"));
    page(&mut app, Data::OnBroken(broken::Message::Step(-1)));
    assert!(shows(&app, "2 of 2"), "around the end");
    page(&mut app, Data::OnBroken(broken::Message::Details));
    assert!(shows(&app, "Hide details"));
    assert!(!shows(&app, "Cold Harbor"));
    page(&mut app, Data::OnBroken(broken::Message::Season(2)));
    assert!(shows(&app, "Cold Harbor"));

    page(&mut app, Data::Stopped);
    let quiet = |app: &App| app.matches.matches.quiet(app.repo.library()).len();
    assert_eq!(quiet(&app), 4);
    let first = {
        let rows = app.matches.matches.quiet(app.repo.library());
        rows[0].0.id.clone()
    };
    page(&mut app, Data::Resume(first));
    assert_eq!(quiet(&app), 3);

    // Esc: the dialog, then the page.
    assert!(library_data::dismiss(&mut app));
    assert!(app.settings_page.data.is_some());
    assert!(library_data::dismiss(&mut app));
    assert!(app.settings_page.data.is_none());
}

#[test]
fn closing_the_toast_marks_everything_seen() {
    let mut app = App::new(Screen::Library);
    let _ = app.show_links("nudge");
    assert_eq!(app.unseen_links().len(), 10);
    let _ = app.update(AppMessage::Links(LinksMessage::Dismiss));
    assert!(app.unseen_links().is_empty());
    assert!(!app.links_nudge);
    let _ = app.show_links("nudge");
    let _ = app.update(AppMessage::Links(LinksMessage::Review));
    assert!(app.settings_page.data.is_some());
    assert_eq!(app.screen, Screen::Settings);
}
