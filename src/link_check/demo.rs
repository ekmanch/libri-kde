//! The design's online links for a look at Library data (`LIBRI_LINKS`, the
//! captures and the screenshot tour): five suggestions, two broken links,
//! three relinked and four albums without suggestions, on this run's copy of
//! the library alone.

use super::snapshot::{SeenEpisode, SeenSeason, SeenTrack, Snapshot, minutes};
use crate::album_match::Candidate;
use crate::lookup::fake;
use crate::matches::{Broken, Edit, Matches, Reason, Relinked};
use crate::model::{
    Date, Entry, EntryKind, EntryStatus, Library, MediaType, Released, Season, Track,
};

pub const EVIL_URGES: &str = "music/evil-urges-my-morning-jacket";
pub const SEVERANCE: &str = "shows/severance-2022";
pub const FRIEREN: &str = "anime/frieren-beyond-journeys-end-2023";
pub const SKY_CITY: &str = "music/sky-city-amason";
pub const OKONOKOS: &str = "music/okonokos-my-morning-jacket";

const TRACKS: [(&str, u32); 15] = [
    ("Evil Urges", 321),
    ("Touch Me I'm Going to Scream Pt. 1", 237),
    ("Highly Suspicious", 187),
    ("I'm Amazed", 274),
    ("Thank You Too!", 252),
    ("Sec Walkin", 219),
    ("Two Halves", 157),
    ("Librarian", 261),
    ("Look at You", 221),
    ("Aluminum Park", 223),
    ("Remnants", 228),
    ("Touch Me I'm Going to Scream Pt. 2", 531),
    ("Evil Urges (Live)", 348),
    ("I'm Amazed (Demo)", 242),
    ("Librarian (Demo)", 112),
];

const EPISODES: [(&str, &str); 10] = [
    ("Hello, Ms. Cobel", "2025-01-17"),
    ("Goodbye, Mrs. Selvig", "2025-01-24"),
    ("Who Is Alive?", "2025-01-31"),
    ("Woe's Hollow", "2025-02-07"),
    ("Trojan's Horse", "2025-02-14"),
    ("Attila", "2025-02-21"),
    ("Chikhai Bardo", "2025-02-28"),
    ("Sweet Vitriol", "2025-03-07"),
    ("The After Hours", "2025-03-14"),
    ("Cold Harbor", "2025-03-21"),
];

fn entry(id: &str, title: &str, creator: &str, released: &str) -> Entry {
    let media = MediaType::ALL
        .into_iter()
        .find(|media| id.starts_with(&format!("{}/", media.key())))
        .expect("a type");
    Entry {
        id: id.to_owned(),
        media,
        kind: match media {
            MediaType::Music => Some(EntryKind::Album),
            MediaType::Anime => Some(EntryKind::Series),
            _ => None,
        },
        title: title.to_owned(),
        creator: Some(creator.to_owned()),
        released: Released::parse(released),
        tracks: None,
        status: EntryStatus::Done,
        ..fake::irish_pub_songs()
    }
}

fn linked(entry: Entry, source: &str) -> Entry {
    Entry {
        source: Some(source.to_owned()),
        ..entry
    }
}

fn season(number: u32, episodes: Vec<SeenEpisode>) -> SeenSeason {
    SeenSeason { number, episodes }
}

fn plain_episodes(count: u32) -> Vec<SeenEpisode> {
    let episode = |number| SeenEpisode {
        number,
        title: Some(format!("Episode {number}")),
        aired: None,
    };
    (1..=count).map(episode).collect()
}

/// The album the design's dialog compares, as its dead link had it.
pub fn evil_urges(tracks: usize, source: &str, title: &str) -> Snapshot {
    let track = |(title, seconds): &(&str, u32)| SeenTrack {
        title: (*title).to_owned(),
        length: Some(minutes(*seconds)),
        id: None,
        disc: None,
    };
    Snapshot {
        creator: Some("My Morning Jacket".to_owned()),
        released: Released::parse("2008"),
        tracks: TRACKS[..tracks].iter().map(track).collect(),
        ..Snapshot::new(source, title)
    }
}

/// The show the design's dialog compares, with a special or without.
pub fn severance(special: bool, source: &str) -> Snapshot {
    let episodes = EPISODES.iter().zip(1..);
    let episodes = episodes.map(|((title, aired), number)| SeenEpisode {
        number,
        title: Some((*title).to_owned()),
        aired: Date::parse(aired),
    });
    let mut seasons = vec![season(1, plain_episodes(9)), season(2, episodes.collect())];
    if special {
        seasons.insert(0, season(0, plain_episodes(1)));
    }
    Snapshot {
        creator: Some("Dan Erickson".to_owned()),
        released: Released::parse("2022"),
        imdb: Some("tt11280740".to_owned()),
        seasons,
        ..Snapshot::new(source, "Severance")
    }
}

/// Puts the design's entries in `library`, over the ones with their ids,
/// and its rows in `matches`; what the suggested albums are matched with
/// comes back.
pub fn show(library: &mut Library, matches: &mut Matches, today: Date) -> Vec<(Entry, Candidate)> {
    let ago = |days: i64| today.add_days(-days);
    let mut put = |entry: Entry| match library.entries.iter_mut().find(|e| e.id == entry.id) {
        Some(there) => *there = entry,
        None => library.entries.push(entry),
    };
    // The suggestions, Irish Pub Songs the third.
    let suggested = [
        (
            "music/at-dawn-my-morning-jacket",
            "At Dawn",
            "My Morning Jacket",
            "2001",
        ),
        (
            "music/live-1975-85-bruce-springsteen",
            "Live 1975–85",
            "Bruce Springsteen",
            "1986",
        ),
        ("", "", "", ""),
        (
            "music/roots-radicals-rancid",
            "Roots Radicals",
            "Rancid",
            "1995",
        ),
        (
            "music/winter-songs-various-artists",
            "Winter Songs",
            "Various Artists",
            "2004",
        ),
    ];
    let mut found = Vec::new();
    for (at, (id, title, creator, released)) in suggested.into_iter().enumerate() {
        let (album, candidate) = if id.is_empty() {
            (fake::irish_pub_songs(), fake::irish_pub_songs_match())
        } else {
            let mut album = entry(id, title, creator, released);
            let track = |n: u32| Track {
                n: Some(n),
                title: format!("Track {n}"),
                length: Some("3:30".to_owned()),
                ..Track::default()
            };
            album.tracks = Some((1..=8).map(track).collect());
            let mut record = Snapshot::of_entry(&album, &[]);
            record.source = format!("fake:album:{id}");
            (album, record.candidate())
        };
        matches.apply(&Edit::Suggest {
            id: album.id.clone(),
            source: candidate.source.clone(),
            date: ago(20 - at as i64),
        });
        put(album.clone());
        found.push((album, candidate));
    }
    // The broken links.
    let not_found = vec![ago(8), ago(4), ago(1)];
    let broken = |last_seen: Snapshot, replacement: Snapshot| {
        Box::new(Broken {
            source: last_seen.source.clone(),
            not_found: not_found.clone(),
            last_seen,
            replacement: Some(Snapshot {
                seen: Some(ago(1)),
                ..replacement
            }),
            seen: false,
        })
    };
    let last = evil_urges(12, "deezer:album:1", "Evil Urges");
    let now = evil_urges(15, "deezer:album:2", "Evil Urges (Deluxe)");
    let album = entry(EVIL_URGES, "Evil Urges", "My Morning Jacket", "2008");
    put(linked(album, &last.source));
    matches.apply(&Edit::Break {
        id: EVIL_URGES.to_owned(),
        row: broken(last, now),
    });
    let last = severance(false, "tmdb:tv:1");
    let mut show = entry(SEVERANCE, "Severance", "Dan Erickson", "2022");
    show.released = None;
    let dates = [(1, "2022-02-18"), (2, "2025-01-17")];
    let own = |(number, released)| Season {
        released: Released::parse(released),
        season: number,
        status: Some(EntryStatus::Done),
        fresh: None,
        manual: None,
    };
    show.seasons = Some(dates.into_iter().map(own).collect());
    put(linked(show.clone(), &last.source));
    matches.apply(&Edit::Break {
        id: SEVERANCE.to_owned(),
        row: broken(last, severance(true, "tmdb:tv:2")),
    });
    // The ones relinked.
    let relinked = [
        (
            entry(SKY_CITY, "Sky City", "Amason", "2015"),
            ("deezer:album:3", "deezer:album:4"),
            (Reason::Reissued, 2),
        ),
        (
            entry("movies/weapons-2025", "Weapons", "Zach Cregger", "2025"),
            ("tmdb:movie:3", "tmdb:movie:4"),
            (Reason::Merged, 5),
        ),
        (
            Entry {
                released: None,
                seasons: show.seasons.clone(),
                ..entry(FRIEREN, "Frieren: Beyond Journey's End", "Madhouse", "2023")
            },
            ("anilist:3", "anilist:4"),
            (Reason::Merged, 10),
        ),
    ];
    for (entry, (from, to), (reason, days)) in relinked {
        let row = Relinked {
            from: from.to_owned(),
            to: to.to_owned(),
            reason,
            date: ago(days),
            split: entry.media == MediaType::Anime,
            seen: false,
        };
        let id = entry.id.clone();
        put(linked(entry, to));
        matches.apply(&Edit::Relink { id, row });
    }
    // The albums without suggestions.
    let quiet = [
        (
            "music/fourth-of-july-various-artists",
            "Fourth of July",
            "Various Artists",
            0,
        ),
        (
            "music/christmas-classics-various-artists",
            "Christmas Classics",
            "Various Artists",
            3,
        ),
        (OKONOKOS, "Okonokos", "My Morning Jacket", 8),
        (
            "music/mtv-unplugged-alice-in-chains",
            "MTV Unplugged",
            "Alice in Chains",
            13,
        ),
    ];
    for (id, title, creator, days) in quiet {
        put(entry(id, title, creator, "2006"));
        matches.apply(&Edit::Stop {
            id: id.to_owned(),
            date: Some(ago(days)),
        });
    }
    found
}
