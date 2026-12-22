//! The real providers, asked once each: AniList, Open Library with Apple
//! Books, Deezer and Wikidata always; TMDB and IGDB with their keys
//! (`secrets.json`). Skipped by a plain `cargo test`; run it by hand with:
//!
//! ```fish
//! cargo test --test lookup_live -- --ignored --nocapture
//! ```

use libri::lookup::{FollowKind, Keys, Service};
use libri::model::{Date, MediaType};

#[test]
#[ignore = "asks the real providers; run with --ignored"]
fn the_real_providers_answer_a_search_and_a_pick() {
    let keys = Keys::load();
    let service = Service::real(&keys, None);
    let cases = [
        (MediaType::Anime, "mushishi"),
        (MediaType::Books, "dracula"),
        (MediaType::Music, "mezzanine massive attack"),
        (MediaType::Movies, "the shining"),
        (MediaType::Shows, "adolescence"),
        (MediaType::Games, "street fighter ii"),
    ];
    for (media, query) in cases {
        if service.sources_for(media).is_empty() {
            println!("{media:?}: not set up, skipped");
            continue;
        }
        let result = service.search(query, media, None);
        println!(
            "{media:?} \"{query}\": {} matches, state {:?}, failures {:?}",
            result.matches.len(),
            result.state(),
            result.failures
        );
        assert!(
            !result.matches.is_empty(),
            "{media:?}: no matches for {query}: {:?}",
            result.failures
        );
        let first = &result.matches[0];
        let source = service
            .source_of(&first.source)
            .expect("a source for the id");
        let full = source
            .details(first)
            .unwrap_or_else(|e| panic!("{media:?} details: {e}"));
        println!(
            "  {} ({}) by {:?}, {} tags, cover {:?}, series {:?}, seasons {}",
            full.title,
            full.year_text(),
            full.creator,
            full.tags.len(),
            full.cache_cover_url().map(|u| &u[..u.len().min(60)]),
            full.series.as_ref().map(|s| &s.name),
            full.seasons.len()
        );
        assert!(full.cache_cover_url().is_some(), "{media:?}: no cover");
        let cover = source
            .cover_url(&full.source, media)
            .unwrap_or_else(|e| panic!("{media:?} cover: {e}"));
        assert!(cover.is_some(), "{media:?}: cover_url gave nothing");
    }
    if service.sources_for(MediaType::Games).is_empty() {
        return;
    }
    let platforms = service.platforms().expect("the platform list");
    println!(
        "{} platforms, e.g. {:?}",
        platforms.len(),
        platforms.iter().find(|p| p.name == "Super Nintendo")
    );
    assert!(platforms.len() > 100);
    // A game is dated per platform by its full release: Hades left early
    // access on the PC in 2020, two years after it started.
    let hades = service.search("hades", MediaType::Games, None);
    let hit = hades
        .matches
        .iter()
        .find(|m| m.source == "igdb:113112")
        .expect("Hades among the matches");
    println!("  Hades per platform: {:?}", hit.platform_releases);
    assert_eq!(
        hit.released_on(["PC"]).map(|r| r.to_string()).as_deref(),
        Some("2020-09-17")
    );
    // The game by its id, for the daily check, and a studio's games with
    // a release on any platform still to come.
    let igdb = service.source_of("igdb:113112").expect("IGDB");
    let game = igdb.game("igdb:113112").expect("an answer").expect("Hades");
    assert_eq!(game.released_for(Some("PC")), hit.released_on(["PC"]));
    // Rockstar North, by its id.
    let today = Date::parse("2026-11-15").expect("a date");
    let coming = igdb
        .creator_releases("igdb:company:365", FollowKind::Studios, today)
        .expect("the studio's games");
    for game in &coming {
        println!(
            "  {}: first {:?}, on PC {:?}",
            game.title,
            game.released.map(|r| r.to_string()),
            game.released_for(Some("PC")).map(|r| r.to_string())
        );
    }
}

#[test]
#[ignore = "asks the real providers; run with --ignored"]
fn episodes_series_and_tracks_come_from_the_real_providers() {
    let keys = Keys::load();
    let service = Service::real(&keys, None);
    if let Some(tmdb) = service.source_of("tmdb:tv:66732")
        && tmdb.is_configured()
    {
        let episodes = tmdb
            .season_episodes("tmdb:tv:66732", 1, None, None)
            .unwrap()
            .unwrap();
        println!(
            "Stranger Things S1: {} episodes, first {:?}",
            episodes.len(),
            episodes.first()
        );
        assert_eq!(episodes.len(), 8);
        let parts = tmdb.series_parts("tmdb:movie:121", None).unwrap().unwrap();
        println!("{}: {} parts", parts.name, parts.parts.len());
        assert_eq!(parts.parts.len(), 3);
    }
    let deezer = service.music().expect("Deezer");
    let tracks = deezer.album_tracks("deezer:album:302127").unwrap();
    println!("Mezzanine: {} tracks", tracks.len());
    assert!(tracks.len() >= 11);
    let photo = deezer.artist_photo_url("Massive Attack").unwrap();
    println!("photo {photo:?}");
    assert!(photo.is_some());
    let books = service.source_of("openlibrary:OL17405W").expect("books");
    let series = books.series_parts("openlibrary:OL27448W", None).unwrap();
    println!(
        "Fellowship series: {:?}",
        series.as_ref().map(|s| (&s.name, s.parts.len()))
    );
    let anime = service.source_of("anilist:154587").expect("AniList");
    let seasons = anime.seasons("anilist:154587").unwrap().unwrap();
    println!(
        "Frieren: {} seasons, kind {:?}",
        seasons.seasons.len(),
        seasons.kind
    );
    assert!(!seasons.seasons.is_empty());
}

#[test]
#[ignore = "asks the real providers; run with --ignored"]
fn wikidata_knows_a_books_series() {
    let wikidata = libri::lookup::wikidata::Wikidata::new();
    let found = wikidata.series_of("The Fellowship of the Ring", Some("J. R. R. Tolkien"));
    println!(
        "{:?}",
        found
            .as_ref()
            .map(|f| f.as_ref().map(|(p, n)| (&p.name, p.parts.len(), n)))
    );
    let (parts, number) = found.unwrap().expect("a series");
    assert_eq!(parts.name, "The Lord of the Rings");
    assert_eq!(number, Some(1));
}

#[test]
#[ignore = "asks the real providers; run with --ignored"]
fn a_cover_is_resolved_and_its_image_fetched() {
    use libri::lookup::store::ImageStore;
    let service = Service::real(&Keys::load(), None);
    let library = libri::model::codec::decode(libri::fixtures::LIBRARY_JSON).unwrap();
    let thing = library
        .entry("movies/the-thing-1982")
        .expect("the fixture's Thing");
    let (url, matched) = libri::artwork::resolve_cover(&service, thing).unwrap();
    println!("The Thing: {url:?} matched to {matched:?}");
    assert!(
        matched
            .as_deref()
            .unwrap_or_default()
            .starts_with("tmdb:movie:")
    );
    let url = url.expect("a cover");
    let dir = std::env::temp_dir().join(format!("libri-live-{}", std::process::id()));
    let store = ImageStore::at(Some(dir.clone()));
    let path = store.fetch(&url).expect("the download");
    let size = std::fs::metadata(&path).unwrap().len();
    println!("{} bytes at {}", size, path.display());
    assert!(size > 5_000);
    assert!(store.cached(&url).is_some());
    let photo = libri::artwork::resolve_artist(&service, "Alice in Chains").unwrap();
    println!("Alice in Chains: {photo:?}");
    assert!(photo.is_some());
    let _ = std::fs::remove_dir_all(dir);
}

/// The match suggested for an album without one: Mezzanine with its tracks
/// typed by hand, a typo among them, finds the album and not its deluxe
/// edition; a compilation with hundreds of namesakes finds nothing that
/// does not share its songs.
#[test]
#[ignore = "asks the real providers; run with --ignored"]
fn an_albums_match_is_found_by_its_tracks() {
    use libri::album_match;
    use libri::model::{Released, Track};
    let service = Service::real(&Keys::load(), None);
    let own = libri::lookup::fake::irish_pub_songs();
    let found = album_match::look(&service, &own, &[]).unwrap();
    println!("Irish Pub Songs: {:?}", found.map(|f| f.source));
    let mut album = own;
    album.id = "music/mezzanine-massive-attack".into();
    album.title = "Mezzanine".into();
    album.creator = Some("Massive Attack".into());
    album.released = Released::parse("1998");
    let titles = [
        "Angel",
        "Risingson",
        "Teardop",
        "Inertia Creeps",
        "Exchange",
        "Dissolved Girl",
        "Man Next Door",
        "Black Milk",
        "Mezzanine",
        "Group Four",
        "(Exchange)",
    ];
    let tracks = titles.iter().zip(1..).map(|(title, n)| Track {
        n: Some(n),
        title: (*title).to_owned(),
        ..Track::default()
    });
    album.tracks = Some(tracks.collect());
    let found = album_match::look(&service, &album, &[]).unwrap();
    let found = found.expect("a clear winner");
    let matched = album_match::matched(&album, &found);
    println!("{} · {} · {matched} of 11", found.source, found.summary());
    println!("{:?} {:?}", found.cover_url, found.tracks.first());
    assert!(found.source.starts_with("deezer:album:"));
    assert_eq!(found.tracks.len(), 11);
    assert!(matched >= 10);
    // Declined, it never comes again.
    let declined = [found.source.clone()];
    let next = album_match::look(&service, &album, &declined).unwrap();
    assert_ne!(next.map(|next| next.source), Some(found.source));
}

/// Frieren as the phone's standing check leaves it: an anime whose
/// `cover_from` is its TMDB show. The desktop shows that poster, the
/// AniList cover once it is picked under the entry's own id, and offers
/// a larger copy of each in the viewer.
#[test]
#[ignore = "asks the real providers; run with --ignored"]
fn an_animes_tmdb_cover_from_is_shown() {
    use libri::model::MediaType;
    let service = Service::real(&Keys::load(), None);
    let library = libri::model::codec::decode(libri::fixtures::LIBRARY_JSON).unwrap();
    let mut frieren = library
        .entry("anime/frieren-beyond-journeys-end-2023")
        .expect("the fixture's Frieren")
        .clone();
    frieren.source = Some("anilist:154587".into());
    frieren.tmdb = Some("tmdb:tv:209867".into());
    frieren.cover_from = frieren.tmdb.clone();
    let (poster, _) = libri::artwork::resolve_cover(&service, &frieren).unwrap();
    println!("Frieren, cover_from its TMDB show: {poster:?}");
    let poster = poster.expect("TMDB's poster");
    assert!(poster.starts_with("https://image.tmdb.org/"), "{poster}");
    frieren.cover_from = frieren.source.clone();
    let (own, _) = libri::artwork::resolve_cover(&service, &frieren).unwrap();
    println!("Frieren, cover_from its own AniList id: {own:?}");
    let own = own.expect("AniList's cover");
    assert!(own.contains("anilist"), "{own}");
    for url in [&poster, &own] {
        let width = libri::lookup::largest_cover_width(url, false);
        println!("  largest width of {url}: {width:?}");
    }
    assert_eq!(frieren.media, MediaType::Anime);
}

/// The whole daily check on the real library and the real `settings.json`,
/// writing only to `LIBRI_LIVE_DIR`:
///
/// ```fish
/// LIBRI_LIVE_SETTINGS=../library/settings.json LIBRI_LIVE_DIR=/tmp/live \
///     cargo test --test lookup_live -- --ignored --nocapture the_daily_check
/// ```
#[test]
#[ignore = "asks the real providers; run with --ignored"]
fn the_daily_check_runs_on_the_real_library() {
    use libri::discover;
    use libri::model::{Date, codec};

    let dir = std::path::PathBuf::from(std::env::var("LIBRI_LIVE_DIR").expect("LIBRI_LIVE_DIR"));
    let settings = std::env::var("LIBRI_LIVE_SETTINGS").expect("LIBRI_LIVE_SETTINGS");
    let settings = libri::shared::decode(&std::fs::read_to_string(settings).unwrap()).unwrap();
    let path = libri::storage::data_dir().unwrap().join("library.json");
    let library = codec::decode(&std::fs::read_to_string(path).unwrap()).unwrap();
    let service = Service::real(&Keys::load(), Some(&dir));
    let file = dir.join("discover.json");
    // Goes on from what an earlier run in that folder left, as a retry does.
    let previous = discover::State::at(Some(&dir)).record().clone();
    let start = std::time::Instant::now();
    let outcome = discover::run(
        &service,
        &library,
        Date::today(),
        &settings,
        &previous,
        Some(&file),
    );
    println!("took {:?}", start.elapsed());
    println!(
        "complete: {}, stopped: {:?}",
        outcome.complete, outcome.stopped
    );
    println!("asked: {}", outcome.sources.join(", "));
    println!("{} items", outcome.items.len());
    for item in &outcome.items {
        println!(
            "  {:?} {} [{}] {}",
            item.released.map(|r| r.to_string()),
            item.full_title(),
            item.provider,
            item.why
        );
    }
}

#[test]
#[ignore = "asks Deezer; run with --ignored"]
fn deezer_pages_a_search_and_an_artists_albums_and_songs() {
    use libri::lookup::{MusicList, MusicRequest, MusicScope};
    let service = Service::real(&Keys::default(), None);
    let search = |scope, cursor| MusicRequest {
        list: MusicList::Search("ghost".into()),
        scope,
        cursor,
        catalog: libri::lookup::Catalog::Standard,
    };
    let first = service.music_page(&search(MusicScope::Albums, 0)).unwrap();
    let names: Vec<&str> = first.artists.iter().map(|a| a.name.as_str()).collect();
    println!("albums: {:?} total, artists {names:?}", first.total);
    assert!(!first.matches.is_empty() && first.next == Some(25));
    assert!(names.contains(&"Ghost"), "Ghost among {names:?}");
    let next = service
        .music_page(&search(MusicScope::Albums, first.next.unwrap()))
        .unwrap();
    assert!(next.artists.is_empty());
    assert_ne!(next.matches[0].source, first.matches[0].source);
    let year = service
        .album_released(&first.matches[0].source)
        .unwrap()
        .map(|r| r.year);
    println!("first album {} from {year:?}", first.matches[0].title);
    assert!(year.is_some());

    let ghost = first.artists.iter().find(|a| a.name == "Ghost").unwrap();
    let artist = |scope| MusicRequest {
        list: MusicList::Artist {
            source: ghost.source.clone(),
            name: ghost.name.clone(),
        },
        scope,
        cursor: 0,
        catalog: libri::lookup::Catalog::Standard,
    };
    let albums = service.music_page(&artist(MusicScope::Albums)).unwrap();
    let years: Vec<u16> = albums.matches.iter().filter_map(|m| m.year()).collect();
    println!(
        "Ghost: {:?} albums, {:?}",
        albums.total,
        &years[..years.len().min(8)]
    );
    assert!(years.windows(2).all(|w| w[0] >= w[1]), "newest first");
    let songs = service.music_page(&artist(MusicScope::Songs)).unwrap();
    println!(
        "Ghost's songs: {} on the first page, next {:?}, first {:?}",
        songs.matches.len(),
        songs.next,
        songs.matches.first().map(|m| (&m.title, &m.album))
    );
    assert!(songs.matches.len() >= 25);
}

/// Deezer's search lists a recording once, so "Picture You" comes from
/// the 2014 single alone; the 2015 album's copy is added from its tracks.
#[test]
#[ignore = "asks Deezer; run with --ignored"]
fn deezer_search_shows_a_song_on_its_single_and_on_its_album() {
    use libri::lookup::{MusicList, MusicRequest, MusicScope};
    let service = Service::real(&Keys::default(), None);
    let page = service
        .music_page(&MusicRequest {
            list: MusicList::Search("the amazing".into()),
            scope: MusicScope::Songs,
            cursor: 0,
            catalog: libri::lookup::Catalog::Standard,
        })
        .unwrap();
    let copies: Vec<&str> = page
        .matches
        .iter()
        .filter(|m| m.title == "Picture You" && m.creator.as_deref() == Some("The Amazing"))
        .filter_map(|m| m.album_source.as_deref())
        .collect();
    println!("Picture You on {copies:?}");
    assert!(copies.contains(&"deezer:album:679137691"), "the single");
    assert!(copies.contains(&"deezer:album:9682786"), "the album");

    // The album comes after more singles than records are asked about.
    let page = service
        .music_page(&MusicRequest {
            list: MusicList::Search("Panda desiigner".into()),
            scope: MusicScope::Songs,
            cursor: 0,
            catalog: libri::lookup::Catalog::Standard,
        })
        .unwrap();
    let copies: Vec<&str> = page
        .matches
        .iter()
        .filter(|m| m.title == "Panda" && m.creator.as_deref() == Some("Desiigner"))
        .filter_map(|m| m.album_source.as_deref())
        .collect();
    println!("Panda on {copies:?}");
    assert!(copies.contains(&"deezer:album:12511986"), "the single");
    assert!(copies.contains(&"deezer:album:13476107"), "New English");

    // The one hit is on the studio album; the best-of has no hit of its
    // own, and is found through the album search for the same words.
    let page = service
        .music_page(&MusicRequest {
            list: MusicList::Search("tainted love marilyn manson".into()),
            scope: MusicScope::Songs,
            cursor: 0,
            catalog: libri::lookup::Catalog::Standard,
        })
        .unwrap();
    let rows: Vec<(&str, &str)> = page
        .matches
        .iter()
        .filter_map(|m| Some((m.creator.as_deref()?, m.album_source.as_deref()?)))
        .collect();
    println!("Tainted Love on {rows:?}");
    assert_eq!(rows[0], ("Marilyn Manson", "deezer:album:246972"));
    assert_eq!(rows[1], ("Marilyn Manson", "deezer:album:123378"));

    // The same for the album behind a single, with the song's name alone.
    let page = service
        .music_page(&MusicRequest {
            list: MusicList::Search("picture you".into()),
            scope: MusicScope::Songs,
            cursor: 0,
            catalog: libri::lookup::Catalog::Standard,
        })
        .unwrap();
    let copies: Vec<&str> = page
        .matches
        .iter()
        .filter(|m| m.title == "Picture You" && m.creator.as_deref() == Some("The Amazing"))
        .filter_map(|m| m.album_source.as_deref())
        .collect();
    println!("Picture You on {copies:?}");
    assert!(copies.contains(&"deezer:album:679137691"), "the single");
    assert!(copies.contains(&"deezer:album:9682786"), "the album");
}

/// The song search as the Add dialog ranks it (2026-12-21): Deezer's
/// plain search with its title-and-artist search for the splits of the
/// words, one row per song, the original release first.
#[test]
#[ignore = "asks Deezer; run with --ignored"]
fn deezer_songs_are_grouped_and_ranked_by_the_words() {
    use libri::lookup::{MusicList, MusicRequest, MusicScope, songs};
    let service = Service::real(&Keys::default(), None);
    for (words, title, artist) in [
        ("dreams fleetwood mac", "Dreams", "Fleetwood Mac"),
        ("blinding lights weeknd", "Blinding Lights", "The Weeknd"),
        // The plain search lists it from The Highlights alone, and the
        // strict title-and-artist search not at all.
        ("the hills weeknd", "The Hills", "The Weeknd"),
    ] {
        let page = service
            .music_page(&MusicRequest::first(
                MusicList::Search(words.into()),
                MusicScope::Songs,
            ))
            .unwrap();
        let marked = page.matches.iter().filter(|m| m.field_hit).count();
        println!(
            "{words}: {} hits, {marked} from the field search",
            page.matches.len()
        );
        assert!(marked > 0, "the title-and-artist search found some");
        assert!(page.matches.iter().all(|m| m.duration.is_some()));
        // The albums' dates and kinds, as the dialog asks them after.
        let hits = page.matches.into_iter().map(|m| {
            let (released, record) = service
                .album_facts(m.album_source.as_deref().unwrap())
                .unwrap_or_default();
            libri::lookup::Match {
                released: m.released.or(released),
                record: m.record.or(record),
                ..m
            }
        });
        let mut groups = songs::group(hits);
        // Every album answered: the songs are settled.
        groups.iter_mut().for_each(songs::Group::settle);
        songs::rank(&mut groups, words);
        for group in groups.iter().take(4) {
            let row = group.row();
            println!(
                "  {} {} · {} · {} versions",
                group.score,
                row.title,
                row.creator.as_deref().unwrap_or("?"),
                group.versions.len()
            );
            for m in group.releases() {
                println!(
                    "      {} · {} · {:?} · {:?}",
                    m.album.as_deref().unwrap_or("?"),
                    m.year_text(),
                    m.record,
                    songs::edition(m)
                );
            }
        }
        let first = groups[0].row();
        assert_eq!(first.title, title);
        assert_eq!(first.creator.as_deref(), Some(artist));
        assert!(groups[0].versions.len() > 1, "on several releases");
        if title == "The Hills" {
            assert_eq!(
                first.album.as_deref(),
                Some("Beauty Behind The Madness"),
                "the studio album is the original"
            );
        }
    }
}

#[test]
#[ignore = "asks the real providers; run with --ignored"]
fn wikidata_knows_who_died() {
    use libri::lookup::FollowKind;
    let wikidata = libri::lookup::wikidata::Wikidata::new();
    let names = ["Eva Cassidy".to_owned(), "Massive Attack".to_owned()];
    let found = wikidata.inactive_of(FollowKind::Artists, &names);
    println!("{found:?}");
    let found = found.expect("an answer");
    assert_eq!(
        found.get("Eva Cassidy").map(String::as_str),
        Some("Died 1996")
    );
    assert!(!found.contains_key("Massive Attack"));
}

/// Apple Music for an artist's photo: one search, the namesakes' album
/// lists, one artist page and one image (DESIGN.md "Artist photos").
#[test]
#[ignore = "asks Apple and reads one artist page; run with --ignored"]
fn apple_finds_an_artists_photo_and_tells_a_namesake_apart() {
    use libri::covers::artists::Reason;
    use libri::lookup::apple_artists::{AppleArtists, Found};
    let apple = AppleArtists::new();
    let namesakes = apple.namesakes("Massive Attack").expect("Apple answers");
    println!("Massive Attack: {} namesake(s)", namesakes.len());
    for namesake in &namesakes {
        println!("  {} {} {}", namesake.id, namesake.name, namesake.page);
    }
    assert!(!namesakes.is_empty());
    match apple.find("Massive Attack", &["Mezzanine".to_owned()], &[], 640) {
        Ok(Found::Photo(bytes)) => {
            let size = libri::lookup::store::image_size(&bytes);
            println!("photo: {} bytes, {size:?}", bytes.len());
            assert_eq!(size, Some((640, 640)));
        }
        other => panic!("no photo of Massive Attack: {other:?}"),
    }
    // An album nobody of the name has: no match, and no page is read.
    let none = apple.find(
        "Massive Attack",
        &["Not An Album Of Theirs".to_owned()],
        &[],
        640,
    );
    // The same photo once more at the sharper size, from the match and
    // the address kept in memory: only the image is asked for.
    match apple.sharper("Massive Attack", &["Mezzanine".to_owned()], &[], 1200) {
        Ok(Some(bytes)) => {
            let size = libri::lookup::store::image_size(&bytes);
            println!("sharper photo: {} bytes, {size:?}", bytes.len());
            assert!(size.is_some_and(|(width, _)| width > 640), "{size:?}");
        }
        other => panic!("no sharper photo of Massive Attack: {other:?}"),
    }
    assert_eq!(none.ok(), Some(Found::Missing(Reason::NoMatch)));
    // No album saved, only a song: the song search tells who it is.
    let rows = apple
        .song_rows("Massive Attack", "Teardrop")
        .expect("Apple answers");
    println!("Teardrop: {} track(s)", rows.len());
    let ids: Vec<&str> = namesakes.iter().map(|n| n.id.as_str()).collect();
    assert!(
        rows.iter().any(|(id, track)| ids.contains(&id.as_str())
            && libri::covers::artists::same_title(track, "Teardrop")),
        "{rows:?}"
    );
}

/// The owner's case of 2026-11-22: Deezer's songs have no "Oats In the
/// Water", and the extended search finds it on Burgh Island (2012); its
/// cover, its date and its album's track list then come from Apple by
/// the ids alone.
#[test]
#[ignore = "asks Deezer and Apple; run with --ignored"]
fn extended_search_finds_a_song_deezer_does_not_show() {
    use libri::lookup::{MusicList, MusicRequest, MusicScope};
    let service = Service::real(&Keys::default(), None);
    let words = "oats in the water ben howard";
    let page = service
        .music_page(&MusicRequest {
            list: MusicList::Search(words.into()),
            scope: MusicScope::Songs,
            cursor: 0,
            catalog: libri::lookup::Catalog::Standard,
        })
        .unwrap();
    println!("Deezer: {} songs", page.matches.len());
    let extended = MusicRequest {
        list: MusicList::Search(words.into()),
        scope: MusicScope::Songs,
        cursor: 0,
        catalog: libri::lookup::Catalog::Extended,
    };
    let answer = service.music_page(&extended).unwrap();
    let found = answer.matches.clone();
    for hit in &found {
        println!(
            "{} · {} · {} · {} ({})",
            hit.title,
            hit.creator.as_deref().unwrap_or("?"),
            hit.album.as_deref().unwrap_or("?"),
            hit.year_text(),
            hit.source
        );
    }
    let song = found
        .iter()
        .find(|m| m.album.as_deref() == Some("Burgh Island"))
        .expect("the song on Burgh Island");
    assert_eq!(song.title.to_lowercase(), "oats in the water");
    assert_eq!(song.creator.as_deref(), Some("Ben Howard"));
    assert_eq!(song.year(), Some(2012));
    assert!(song.source.starts_with("itunes:track:"));
    assert!(
        !page
            .matches
            .iter()
            .any(|m| m.title == song.title && m.creator == song.creator && m.album == song.album),
        "Deezer does not show it"
    );
    // Asked once: the second ask is the remembered answer.
    assert_eq!(service.cached_music(&extended), Some(answer.clone()));
    // The artist the words name is offered, and their songs come from
    // Apple too, by its id or (asked from inside a Deezer artist) by the
    // name alone.
    let names: Vec<&str> = answer.artists.iter().map(|a| a.name.as_str()).collect();
    println!("artists: {names:?}");
    let ben = answer
        .artists
        .iter()
        .find(|a| a.name == "Ben Howard")
        .expect("Ben Howard among the artists");
    for source in [ben.source.clone(), "deezer:artist:1".to_owned()] {
        let songs = service
            .music_page(&MusicRequest {
                list: MusicList::Artist {
                    source,
                    name: "Ben Howard".into(),
                },
                scope: MusicScope::Songs,
                cursor: 0,
                catalog: libri::lookup::Catalog::Extended,
            })
            .unwrap();
        println!(
            "Ben Howard: {} songs, next {:?}",
            songs.matches.len(),
            songs.next
        );
        assert!(songs.matches.len() > 20 && songs.next.is_none());
        assert!(songs.matches.iter().all(|m| m.duration.is_some()));
    }

    let apple = service.source_of(&song.source).expect("Apple Music");
    assert_eq!(apple.name(), "Apple Music");
    let cover = apple.cover_url(&song.source, MediaType::Music).unwrap();
    println!("cover: {cover:?}");
    assert!(cover.is_some_and(|url| url.contains("mzstatic.com")));
    let album = song.album_source.as_deref().unwrap();
    assert_eq!(
        service.album_released(album).unwrap().map(|r| r.year),
        Some(2012)
    );
    let tracks = apple.album_tracks(album).unwrap();
    println!(
        "tracks: {:?}",
        tracks.iter().map(|t| &t.title).collect::<Vec<_>>()
    );
    assert!(
        tracks
            .iter()
            .any(|t| t.title.to_lowercase() == "oats in the water")
    );
}

/// A report, not a check: for every show and anime series of the library
/// file `LIBRI_LIBRARY` names (read, never written), the split its
/// seasons are in as the daily check reads it (`lookup::split::in_split`,
/// the phone's rule), every split its sources offer and the one Libri
/// would pick on its own. Anime are listed whole, shows only when their
/// seasons are not simply TMDB's own list.
///
/// ```fish
/// LIBRI_LIBRARY=~/.local/share/libri/library.json cargo test --test lookup_live the_splits_of_a_library -- --ignored --nocapture
/// ```
#[test]
#[ignore = "asks the real providers about a library file; run with --ignored"]
fn the_splits_of_a_library() {
    use libri::lookup::split::{self, SeasonSplit};
    use libri::model::{Season, codec};

    let Ok(path) = std::env::var("LIBRI_LIBRARY") else {
        println!("LIBRI_LIBRARY is not set, skipped");
        return;
    };
    let text = std::fs::read_to_string(&path).expect("the library file");
    let library = codec::decode(&text).expect("a library");
    let service = Service::real(&Keys::load(), None);
    let today = Date::today();
    let list = |seasons: &[Season]| -> String {
        let seasons = seasons.iter().map(|s| {
            let date = s.released.map(|r| r.to_string()).unwrap_or_default();
            let manual = if s.manual == Some(true) { "!" } else { "" };
            format!("{}:{date}{manual}", s.season)
        });
        seasons.collect::<Vec<_>>().join(" ")
    };
    for entry in &library.entries {
        let Some(id) = entry.source.as_deref().filter(|_| entry.uses_seasons()) else {
            continue;
        };
        let Some(source) = service.source_of(id).filter(|s| s.is_configured()) else {
            continue;
        };
        let anime = entry.media == MediaType::Anime;
        let existing = entry.season_list();
        if split::by_hand(existing) {
            println!("{} | by hand, not asked", entry.id);
            continue;
        }
        let regular = match source.seasons(id) {
            Ok(Some(regular)) => regular,
            other => {
                println!("{} | no seasons: {other:?}", entry.id);
                continue;
            }
        };
        let found = split::in_split(source, entry, &regular, today);
        let plain = !anime
            && entry
                .seasons_from
                .as_deref()
                .is_none_or(|from| source.is_own_split(Some(from)))
            && matches!(&found, Ok(Some(in_split)) if in_split.own);
        if plain {
            continue;
        }
        println!(
            "\n{} | {id} | tmdb {:?} | from {:?}",
            entry.id, entry.tmdb, entry.seasons_from
        );
        println!("  has:      {}", list(existing));
        println!("  own list: {}", list(&regular.seasons));
        match &found {
            Ok(Some(in_split)) => println!(
                "  in split: {} (own: {}, writes {:?})",
                list(&in_split.seasons),
                in_split.own,
                in_split.from
            ),
            other => println!("  in split: {other:?}"),
        }
        match source.season_splits(id, entry.tmdb.as_deref()) {
            Ok(Some(splits)) => {
                let splits = SeasonSplit::distinct(splits);
                let auto = SeasonSplit::automatic(&splits).map(|s| s.id().to_owned());
                let fits = SeasonSplit::fitting(&splits, existing, today).map(SeasonSplit::id);
                println!("  automatic: {auto:?} | by shape: {fits:?}");
                for s in &splits {
                    println!(
                        "    {:?}{}{} {:?} | {}",
                        s.ids,
                        if s.long { " long" } else { "" },
                        if s.arcs { " arcs" } else { "" },
                        s.shape(),
                        list(&s.to_seasons())
                    );
                }
            }
            other => println!("  splits: {other:?}"),
        }
    }
}

/// An anime season's episodes in AniList's own split: Frieren's season 2
/// is ten episodes that TMDB lists as episodes 29 to 38 of its one
/// season, found there by the day the season started.
#[test]
#[ignore = "asks the real providers; run with --ignored"]
fn an_anime_seasons_episodes_are_its_own_splits() {
    let service = Service::real(&Keys::load(), None);
    let id = "anilist:154587";
    let anilist = service.source_of(id).expect("AniList");
    let tmdb = Some("tmdb:tv:209867");
    let episodes = anilist.season_episodes(id, 2, tmdb, None).unwrap().unwrap();
    for e in &episodes {
        println!("{} {:?} {:?} {:?}", e.number, e.aired, e.runtime, e.title);
    }
    assert_eq!(episodes.len(), 10);
    assert_eq!(episodes[0].number, 1);
    assert_eq!(episodes[0].aired, Date::parse("2026-01-16"));
    if service.sources_for(MediaType::Shows).is_empty() {
        println!("TMDB is not set up: no titles");
        return;
    }
    assert!(
        episodes[0].title.is_some(),
        "TMDB's title, found by air date"
    );
    // In the TMDB show's own split, season 1 is all 38.
    let all = anilist.season_episodes(id, 1, tmdb, Some("tmdb:seasons"));
    assert_eq!(all.unwrap().unwrap().len(), 38);
}

/// A dry run of the season check on a library file, which is only read:
/// what the next real check would change (seasons added, redated and
/// dropped, statuses), the seasons it would ask about, and the splits it
/// told from the seasons' shape, which the next change to each entry
/// writes as its `seasons_from`. `settings.json` beside the library says
/// what is followed. Nothing is written anywhere.
///
/// ```fish
/// LIBRI_LIBRARY=~/.local/share/libri/library.json cargo test --test lookup_live what_the_season_check_would_change -- --ignored --nocapture
/// ```
#[test]
#[ignore = "asks the real providers about a library file; run with --ignored"]
fn what_the_season_check_would_change() {
    use libri::discover::{self, Record};
    use libri::model::codec;
    use libri::repo::Operation;

    let Ok(path) = std::env::var("LIBRI_LIBRARY") else {
        println!("LIBRI_LIBRARY is not set, skipped");
        return;
    };
    let path = std::path::PathBuf::from(path);
    let text = std::fs::read_to_string(&path).expect("the library file");
    let library = codec::decode(&text).expect("a library");
    let settings = std::fs::read_to_string(path.with_file_name("settings.json"))
        .ok()
        .and_then(|text| libri::shared::decode(&text).ok())
        .unwrap_or_default();
    let service = Service::real(&Keys::load(), None);
    let today = Date::today();
    // The season stage alone, every show: the others count as done.
    let mut previous = Record::default();
    for stage in ["series", "franchises", "creators"] {
        previous.done.insert(stage.to_owned(), today);
    }
    let outcome = discover::run(&service, &library, today, &settings, &previous, None);
    let dates = |seasons: &[libri::model::Season]| {
        let seasons = seasons.iter().map(|s| {
            let date = s.released.map(|r| r.to_string()).unwrap_or_default();
            format!("{}: {date}", s.season)
        });
        seasons.collect::<Vec<_>>().join(", ")
    };
    println!("complete: {} {:?}", outcome.complete, outcome.failures);
    for operation in &outcome.operations {
        let detail = match operation {
            Operation::AddSeasons { seasons, from, .. } => {
                let from = from.as_deref().map(|f| format!(", seasons_from {f}"));
                format!(" ({}{})", dates(seasons), from.unwrap_or_default())
            }
            Operation::SetSeasonDates { id, dates: new, .. } => {
                let old = library
                    .entry(id)
                    .map(|e| e.season_list())
                    .unwrap_or_default();
                let old: Vec<_> = old
                    .iter()
                    .filter(|s| new.iter().any(|n| n.season == s.season))
                    .cloned()
                    .collect();
                format!(" ({} -> {})", dates(&old), dates(new))
            }
            _ => String::new(),
        };
        println!("{}{detail}", operation.summary(&library));
    }
    for (id, season) in &outcome.dropped {
        println!("asks about: {id} season {season}");
    }
    let record = outcome.record.expect("the record");
    println!("missing once: {:?}", record.missing);
    println!("splits told by shape ({}):", record.splits.len());
    for (id, split) in &record.splits {
        println!("  {id}: {split}");
    }
}

#[test]
#[ignore = "asks the real providers; run with --ignored"]
fn the_public_ratings_come_from_the_real_providers() {
    use libri::public_rating::{Ask, Provider};

    let keys = Keys::load();
    let service = Service::real(&keys, None);
    let ask = |media, title: &str, year, creator: Option<&str>, source: Option<&str>| Ask {
        id: title.to_owned(),
        media,
        movie: false,
        title: title.to_owned(),
        year,
        creator: creator.map(str::to_owned),
        source: source.map(str::to_owned),
        tmdb: None,
    };
    let frieren = Ask {
        tmdb: Some("tmdb:tv:209867".into()),
        ..ask(
            MediaType::Anime,
            "Frieren: Beyond Journey's End",
            Some(2023),
            None,
            Some("anilist:154587"),
        )
    };
    // Each by its lookup id, then by a search; the expected source is the
    // type's preferred one, which all of these have a rating at.
    let cases = [
        (
            ask(
                MediaType::Movies,
                "The Shining",
                Some(1980),
                None,
                Some("tmdb:movie:694"),
            ),
            Provider::Tmdb,
        ),
        (
            ask(MediaType::Movies, "The Shining", Some(1980), None, None),
            Provider::Tmdb,
        ),
        (
            ask(MediaType::Shows, "Breaking Bad", Some(2008), None, None),
            Provider::Tmdb,
        ),
        (frieren, Provider::Tmdb),
        (
            ask(
                MediaType::Anime,
                "Mushishi",
                Some(2005),
                None,
                Some("anilist:457"),
            ),
            // No TMDB show on the entry: TMDB by the title, else AniList.
            Provider::AniList,
        ),
        (
            ask(
                MediaType::Games,
                "The Witcher 3: Wild Hunt",
                Some(2015),
                None,
                Some("igdb:1942"),
            ),
            Provider::Igdb,
        ),
        (
            ask(
                MediaType::Books,
                "Dracula",
                Some(1897),
                Some("Bram Stoker"),
                None,
            ),
            Provider::AppleBooks,
        ),
    ];
    for (ask, expected) in cases {
        if service.sources_for(ask.media).is_empty() {
            println!("{:?}: not set up, skipped", ask.media);
            continue;
        }
        let rating = service
            .public_rating(&ask)
            .unwrap_or_else(|failure| panic!("{}: {failure}", ask.title))
            .unwrap_or_else(|| panic!("{}: no rating", ask.title));
        println!(
            "{:?} \"{}\" ({}): {} {} {}",
            ask.media,
            ask.title,
            ask.source.as_deref().unwrap_or("by title"),
            rating.provider.name(),
            rating.score_text(),
            rating.scale_text()
        );
        // Mushishi may be found on TMDB by its title, which is as good.
        assert!(
            rating.provider == expected || rating.provider == Provider::Tmdb,
            "{}: {:?}",
            ask.title,
            rating.provider
        );
    }
    // A title with no year is not searched for: nothing rather than a guess.
    let vague = ask(MediaType::Movies, "The Shining", None, None, None);
    assert_eq!(service.public_rating(&vague), Ok(None));
}
