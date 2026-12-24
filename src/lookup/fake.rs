//! The fake lookup: a small fixed catalog the tests and the mock runs
//! search, with track lists, series parts and episodes for the fixture
//! library. It answers at once and never touches the network, so the app
//! asks it on the spot (`Service::is_instant`).

use super::split::{self, SeasonSpan, SeasonSplit};
use super::{
    ArtistHit, Catalog, CreatorMatch, Episode, FollowKind, GamePlatform, Hits, MATCHING_ARTISTS,
    Match, MusicList, MusicPage, MusicRequest, MusicScope, Record, Reply, SeriesPart, SeriesParts,
    Source, TrackInfo,
};
use crate::album_match::Candidate;
use crate::model::{
    Date, DiscNames, Entry, EntryKind, EntryStatus, MediaType, Released, Season, Series, Track,
    text,
};
use crate::public_rating::{Ask, Provider, PublicRating};

/// One match of the catalog, as a constant.
struct Row {
    media: MediaType,
    title: &'static str,
    creator: &'static str,
    released: &'static str,
    description: &'static str,
    /// Tag suggestions, already in the library's spelling.
    tags: &'static [&'static str],
    platforms: &'static [&'static str],
    kind: Option<EntryKind>,
    source: &'static str,
    edition: Option<&'static str>,
    ebook_dated: bool,
    cast: &'static [&'static str],
    /// A language code ("ko"), when the lookup says and it is not English.
    language: Option<&'static str>,
    /// A show's first network as TMDB names it ("Netflix").
    network: Option<&'static str>,
}

impl Row {
    fn to_match(&self) -> Match {
        Match {
            released: Released::parse(self.released),
            ebook_dated: self.ebook_dated,
            creator: Some(self.creator.to_owned()),
            description: self.description.to_owned(),
            platforms: self.platforms.iter().map(|p| (*p).to_owned()).collect(),
            cast: self.cast.iter().map(|c| (*c).to_owned()).collect(),
            tags: self.tags.iter().map(|t| (*t).to_owned()).collect(),
            kind: self.kind,
            language: self.language.map(str::to_owned),
            network: self.network.map(str::to_owned),
            edition: self.edition.map(str::to_owned),
            // A made-up image per match, so the cover picker has choices;
            // nothing is ever fetched for it.
            cover_url: Some(format!("fake://cover/{}", self.source)),
            platform_releases: RELEASED_ON
                .iter()
                .filter(|(source, _, _)| *source == self.source)
                .filter_map(|(_, platform, date)| {
                    Some(((*platform).to_owned(), Released::parse(date)?))
                })
                .collect(),
            ..Match::new(self.media, self.title, self.source)
        }
    }
}

/// The games the fake dates per platform (the id, the platform, its
/// release there): Lords of Shadow came to the PC three years after the
/// consoles. A platform left out has no date yet.
const RELEASED_ON: &[(&str, &str, &str)] = &[
    ("igdb:2012", "PlayStation 3", "2010-10-05"),
    ("igdb:2012", "Xbox 360", "2010-10-05"),
    ("igdb:2012", "PC", "2013-08-27"),
];

/// The game platforms the fake knows, A to Z: the name and its other
/// names, which a search matches too.
const PLATFORMS: &[(&str, &str)] = &[
    ("Arcade", ""),
    ("Game Boy", "GB"),
    ("Game Boy Advance", "GBA"),
    ("Mega Drive", "Genesis"),
    ("Nintendo 64", "N64"),
    ("Nintendo Switch", "Switch"),
    ("PC", "Windows · Steam"),
    ("PlayStation", "PS1 · PSX"),
    ("PlayStation 2", "PS2"),
    ("PlayStation 5", "PS5"),
    (
        "Super Nintendo",
        "SNES · Super Famicom · Super Nintendo Entertainment System",
    ),
    ("Xbox Series X|S", "Xbox"),
];

/// The fake's platforms as the picker lists them.
pub fn platforms() -> Vec<GamePlatform> {
    PLATFORMS
        .iter()
        .enumerate()
        .map(|(i, (name, others))| GamePlatform {
            id: i as i64 + 1,
            name: (*name).to_owned(),
            aka: others
                .split(" · ")
                .filter(|o| !o.is_empty())
                .map(str::to_owned)
                .collect(),
        })
        .collect()
}

const fn game(
    title: &'static str,
    creator: &'static str,
    released: &'static str,
    description: &'static str,
    tags: &'static [&'static str],
    platforms: &'static [&'static str],
    source: &'static str,
) -> Row {
    Row {
        media: MediaType::Games,
        title,
        creator,
        released,
        description,
        tags,
        platforms,
        kind: None,
        source,
        edition: None,
        ebook_dated: false,
        cast: &[],
        language: None,
        network: None,
    }
}

const fn other(
    media: MediaType,
    title: &'static str,
    creator: &'static str,
    released: &'static str,
    description: &'static str,
    tags: &'static [&'static str],
    source: &'static str,
) -> Row {
    Row {
        media,
        title,
        creator,
        released,
        description,
        tags,
        platforms: &[],
        kind: if matches!(media, MediaType::Music) {
            Some(EntryKind::Album)
        } else {
            None
        },
        source,
        edition: None,
        ebook_dated: false,
        cast: &[],
        language: None,
        network: None,
    }
}

const CATALOG: &[Row] = &[
    game(
        "Street Fighter II: The World Warrior",
        "Capcom",
        "1992-06-10",
        "Eight world warriors fight their way to M. Bison. The arcade hit comes home.",
        &["fighting", "arcade"],
        &["Super Nintendo", "Arcade", "Game Boy", "Mega Drive", "PC"],
        "igdb:1098",
    ),
    game(
        "Street Fighter II Turbo",
        "Capcom",
        "1993-07-11",
        "The faster Street Fighter II, with the four bosses playable.",
        &["fighting"],
        &["Super Nintendo"],
        "igdb:3185",
    ),
    game(
        "Super Street Fighter II",
        "Capcom",
        "1994-06-25",
        "Four new world warriors join the fight.",
        &["fighting", "arcade"],
        &["Super Nintendo", "Mega Drive", "Arcade"],
        "igdb:3186",
    ),
    Row {
        cast: &["Julia Garner", "Josh Brolin", "Alden Ehrenreich"],
        ..other(
            MediaType::Movies,
            "Weapons",
            "Zach Cregger",
            "2025-08-08",
            "When all but one child from the same class vanish on the same night, a town tries to find out why.",
            &["horror", "mystery"],
            "tmdb:movie:1078605",
        )
    },
    other(
        MediaType::Movies,
        "Weapons of Mass Distraction",
        "Stephen Surjik",
        "1997-05-18",
        "Two media moguls fight over a football team.",
        &["comedy"],
        "tmdb:movie:74436",
    ),
    Row {
        cast: &["Song Kang-ho", "Lee Sun-kyun", "Cho Yeo-jeong"],
        language: Some("ko"),
        ..other(
            MediaType::Movies,
            "Parasite",
            "Bong Joon-ho",
            "2019-05-30",
            "A poor family schemes its way into the household of a wealthy one.",
            &["thriller", "dark"],
            "tmdb:movie:496243",
        )
    },
    Row {
        cast: &["Stephen Graham", "Owen Cooper", "Ashley Walters"],
        network: Some("Netflix"),
        ..other(
            MediaType::Shows,
            "Adolescence",
            "Jack Thorne, Stephen Graham",
            "2025-03-13",
            "A 13-year-old is arrested for the murder of a classmate, and his family tries to understand why.",
            &["drama", "crime"],
            "tmdb:tv:249042",
        )
    },
    other(
        MediaType::Shows,
        "Adolescence of Utena",
        "Kunihiko Ikuhara",
        "1999-08-14",
        "Utena's story retold as a film.",
        &["fantasy"],
        "tmdb:tv:40891",
    ),
    Row {
        edition: Some("Ebook"),
        ebook_dated: true,
        ..other(
            MediaType::Books,
            "A Christmas Carol",
            "Charles Dickens",
            "2012-10-10",
            "A miser is visited by three spirits on Christmas Eve.",
            &["christmas", "classic", "ghosts"],
            "itunes:570254606",
        )
    },
    other(
        MediaType::Books,
        "A Christmas Carol and Other Christmas Writings",
        "Charles Dickens",
        "2003-11-04",
        "The Carol with Dickens's other Christmas stories.",
        &["christmas", "classic"],
        "openlibrary:OL8193416W",
    ),
    Row {
        edition: Some("Ebook"),
        ebook_dated: true,
        ..other(
            MediaType::Books,
            "A Christmas Carol (Illustrated)",
            "Charles Dickens",
            "2017-12-01",
            "The Carol with the original illustrations.",
            &["christmas", "classic"],
            "itunes:1319049962",
        )
    },
    Row {
        edition: Some("Hardcover"),
        ..other(
            MediaType::Books,
            "Dracula",
            "Bram Stoker",
            "1897-05-26",
            "Jonathan Harker travels to Transylvania to meet a client who is not what he seems.",
            &["horror", "classic", "gothic"],
            "openlibrary:OL17405W",
        )
    },
    Row {
        edition: Some("Paperback"),
        ..other(
            MediaType::Books,
            "Dracula",
            "Bram Stoker",
            "2003-02-25",
            "The Penguin Classics edition.",
            &["horror", "classic"],
            "openlibrary:OL24241M",
        )
    },
    Row {
        edition: Some("Ebook"),
        ebook_dated: true,
        ..other(
            MediaType::Books,
            "Dracula",
            "Bram Stoker",
            "2012-03-13",
            "The ebook edition.",
            &["horror", "classic"],
            "itunes:498187584",
        )
    },
    game(
        "Castlevania: Belmont's Curse",
        "Evil Empire",
        "2026-10-15",
        "A new Castlevania from the team behind Dead Cells, with Motion Twin advising.",
        &["metroidvania", "action", "platformer", "soulslike"],
        &["PC", "PlayStation 5", "Xbox Series X|S", "Switch"],
        "igdb:305611",
    ),
    game(
        "Castlevania: Symphony of the Night",
        "Konami",
        "1997-03-20",
        "Alucard explores Dracula's castle in the game that shaped the metroidvania.",
        &["metroidvania", "classic", "dark"],
        &["PlayStation", "Xbox 360"],
        "igdb:1128",
    ),
    game(
        "Castlevania: Lords of Shadow",
        "MercurySteam",
        "2010-10-05",
        "Gabriel Belmont fights the Lords of Shadow to bring back his murdered wife.",
        &["action", "dark"],
        &["PlayStation 3", "Xbox 360", "PC"],
        "igdb:2012",
    ),
    game(
        "Castlevania Advance Collection",
        "Konami",
        "2021-09-23",
        "Four Castlevania games from the Game Boy Advance and Super Famicom.",
        &["metroidvania", "classic"],
        &["PC", "Switch", "PlayStation 4", "Xbox One"],
        "igdb:152237",
    ),
    game(
        "Hollow Knight",
        "Team Cherry",
        "2017-02-24",
        "A knight descends into the ruined insect kingdom of Hallownest.",
        &["metroidvania", "dark", "soulslike"],
        &["PC", "Switch"],
        "igdb:14593",
    ),
    other(
        MediaType::Movies,
        "Dune",
        "Denis Villeneuve",
        "2021-10-22",
        "Paul Atreides travels to the desert planet Arrakis, where his family is betrayed.",
        &["scifi", "epic"],
        "tmdb:movie:438631",
    ),
    other(
        MediaType::Movies,
        "Dune: Part Three",
        "Denis Villeneuve",
        "2026-12-18",
        "The final chapter of Villeneuve's Dune adaptation.",
        &["scifi", "epic"],
        "tmdb:movie:1170608",
    ),
    other(
        MediaType::Movies,
        "The Shining",
        "Stanley Kubrick",
        "1980-05-23",
        "A writer takes a winter caretaker job at an isolated mountain hotel.",
        &["horror", "classic", "psychological"],
        "tmdb:movie:694",
    ),
    other(
        MediaType::Shows,
        "The Fall of the House of Usher",
        "Mike Flanagan",
        "2023-10-12",
        "The ruthless heirs of a pharmaceutical dynasty start dying one by one.",
        &["horror", "dark", "gothic"],
        "tmdb:tv:157065",
    ),
    other(
        MediaType::Books,
        "The Shining",
        "Stephen King",
        "1977-01-28",
        "Jack Torrance takes his family to the Overlook Hotel for the winter.",
        &["horror", "classic"],
        "openlibrary:OL81631W",
    ),
    other(
        MediaType::Books,
        "Piranesi",
        "Susanna Clarke",
        "2020-09-15",
        "A man lives alone in a house of endless halls and tides.",
        &["fantasy", "mystery"],
        "openlibrary:OL20811929W",
    ),
    other(
        MediaType::Music,
        "Mezzanine",
        "Massive Attack",
        "1998-04-20",
        "The third album by Massive Attack.",
        &["electronic", "trip-hop", "dark"],
        "deezer:album:302127",
    ),
    other(
        MediaType::Shows,
        "Severance",
        "Dan Erickson",
        "2022-02-18",
        "Mark leads a team whose memories are split between their work and their outside lives.",
        &["scifi", "dark", "mystery"],
        "fake:show:severance",
    ),
    other(
        MediaType::Movies,
        "The Lord of the Rings: The Hunt for Gollum",
        "Andy Serkis",
        "2027-12-17",
        "Andy Serkis directs and stars in a return to Middle-earth, following Gollum in the years before the Fellowship.",
        &["fantasy", "epic"],
        "fake:movie:hunt-for-gollum",
    ),
    // A show named after the fixture's movie series, for Discover's
    // search of a followed series in the other types (the phone's fake
    // has it too).
    other(
        MediaType::Shows,
        "The Lord of the Rings: The Northern Kingdom",
        "",
        "2027-02-01",
        "A new series set in the north of Middle-earth, long before the Fellowship.",
        &["fantasy", "epic"],
        "fake:show:northern-kingdom",
    ),
    other(
        MediaType::Anime,
        "Mushishi",
        "Hiroshi Nagahama",
        "2005-10-23",
        "Ginko wanders the countryside studying mushi, the most basic forms of life.",
        &["fantasy", "cozy", "melancholic"],
        "anilist:457",
    ),
];

/// Track lists for albums the fixture has, by artist and album title.
const TRACK_LISTS: &[(&str, &str, &[&str])] = &[
    (
        "Alice in Chains",
        "Dirt",
        &[
            "Them Bones",
            "Dam That River",
            "Rain When I Die",
            "Down in a Hole",
            "Sickman",
            "Rooster",
            "Junkhead",
            "Dirt",
            "God Smack",
            "Iron Gland",
            "Hate to Feel",
            "Angry Chair",
            "Would?",
        ],
    ),
    (
        "Metallica",
        "Master of Puppets",
        &[
            "Battery",
            "Master of Puppets",
            "The Thing That Should Not Be",
            "Welcome Home (Sanitarium)",
            "Disposable Heroes",
            "Leper Messiah",
            "Orion",
            "Damage, Inc.",
        ],
    ),
    (
        "Pink Floyd",
        "The Dark Side of the Moon",
        &[
            "Speak to Me",
            "Breathe",
            "On the Run",
            "Time",
            "The Great Gig in the Sky",
            "Money",
            "Us and Them",
            "Any Colour You Like",
            "Brain Damage",
            "Eclipse",
        ],
    ),
    (
        "Radiohead",
        "In Rainbows",
        &[
            "15 Step",
            "Bodysnatchers",
            "Nude",
            "Weird Fishes/Arpeggi",
            "All I Need",
            "Faust Arp",
            "Reckoner",
            "House of Cards",
            "Jigsaw Falling into Place",
            "Videotape",
        ],
    ),
    (
        "The Beatles",
        "Abbey Road",
        &[
            "Come Together",
            "Something",
            "Maxwell's Silver Hammer",
            "Oh! Darling",
            "Octopus's Garden",
            "I Want You (She's So Heavy)",
            "Here Comes the Sun",
            "Because",
            "You Never Give Me Your Money",
            "Sun King",
            "Mean Mr. Mustard",
            "Polythene Pam",
            "She Came In Through the Bathroom Window",
            "Golden Slumbers",
            "Carry That Weight",
            "The End",
            "Her Majesty",
        ],
    ),
];

/// The album's track list, when the fake has one, with made-up ids.
pub fn track_list(artist: &str, album: &str) -> Option<Vec<TrackInfo>> {
    TRACK_LISTS
        .iter()
        .find(|(a, t, _)| a.eq_ignore_ascii_case(artist) && t.eq_ignore_ascii_case(album))
        .map(|(_, _, tracks)| {
            tracks
                .iter()
                .enumerate()
                .map(|(i, title)| TrackInfo {
                    id: format!("fake:track:{}:{}", text::slugify(album), i + 1),
                    title: (*title).to_owned(),
                    ..TrackInfo::default()
                })
                .collect()
        })
}

/// The compilations the fake suggests as an album's online match
/// (`album_match`), the design's among them: Irish Pub Songs as the owner
/// has it but for two songs and one spelling, and another album of the
/// same name. The title, the year, the id, and each track with its
/// seconds.
type CompilationRow = (
    &'static str,
    &'static str,
    &'static str,
    &'static [(&'static str, u32)],
);

const COMPILATIONS: &[CompilationRow] = &[
    (
        "Irish Pub Songs",
        "1999",
        "fake:album:irish-pub-songs",
        &[
            ("The Irish Rover", 257),
            ("Whiskey in the Jar", 235),
            ("The Wild Rover", 244),
            ("Dirty Ol' Town", 250),
            ("Molly Malone", 256),
            ("The Fields of Athenry", 188),
            ("The Black Velvet Band", 271),
            ("Danny Boy", 203),
            ("The Leaving of Liverpool", 214),
            ("Finnegan's Wake", 178),
            ("Seven Drunken Nights", 246),
            ("The Rocky Road to Dublin", 159),
            ("Galway Bay", 192),
            ("I'll Tell Me Ma", 141),
            ("Star of the County Down", 197),
            ("Whiskey, You're the Devil", 168),
        ],
    ),
    (
        "Irish Pub Songs",
        "2012",
        "fake:album:irish-pub-songs-2012",
        &[
            ("The Foggy Dew", 221),
            ("Carrickfergus", 262),
            ("The Irish Rover", 249),
            ("Raglan Road", 243),
        ],
    ),
];

/// The design's example album as its owner saved it: Irish Pub Songs, a
/// compilation of 1999 with 16 tracks entered by hand and no online match,
/// one of them rated. The first of `COMPILATIONS` is its match.
pub fn irish_pub_songs() -> Entry {
    let tracks = [
        ("The Irish Rover", "4:17"),
        ("Whiskey in the Jar", "3:55"),
        ("The Wild Rover", "4:04"),
        ("Dirty Old Town", "4:10"),
        ("Molly Malone", "4:16"),
        ("The Fields of Athenry", "3:08"),
        ("Black Velvet Band", "4:31"),
        ("Danny Boy", "3:23"),
        ("The Leaving of Liverpool", "3:34"),
        ("Finnegan's Wake", "2:58"),
        ("Seven Drunken Nights", "4:06"),
        ("The Rocky Road to Dublin", "2:39"),
        ("Galway Bay", "3:12"),
        ("I'll Tell Me Ma", "2:21"),
        ("The Holy Ground", "3:05"),
        ("The Parting Glass", "2:44"),
    ];
    let tracks = tracks
        .into_iter()
        .zip(1..)
        .map(|((title, length), n)| Track {
            n: Some(n),
            title: title.to_owned(),
            length: Some(length.to_owned()),
            rating: (title == "Whiskey in the Jar").then_some(9),
            ..Track::default()
        });
    Entry {
        id: "music/irish-pub-songs-various-artists".to_owned(),
        media: MediaType::Music,
        kind: Some(EntryKind::Album),
        title: "Irish Pub Songs".to_owned(),
        creator: Some("Various Artists".to_owned()),
        released: Released::parse("1999"),
        status: EntryStatus::Done,
        rating: None,
        tags: Vec::new(),
        tag_categories: None,
        note: String::new(),
        description: String::new(),
        seasonal_only: false,
        added: Date::parse("2026-12-01").expect("a date"),
        source: None,
        tmdb: None,
        cover_from: None,
        cover_keep_mine: None,
        platform: None,
        formats: None,
        pages: None,
        series: None,
        album: None,
        disc_names: None,
        tracks: Some(tracks.collect()),
        seasons_from: None,
        seasons: None,
    }
}

/// The design's example of an album of many discs: Karajan's Beethoven box
/// with the works of its 13 discs and two tracks rated, made of the
/// Discogs list the paste is tested with.
pub fn karajan() -> Entry {
    let pasted = crate::track_paste::parse(DISCOGS_KARAJAN);
    let discs = pasted.discs.into_iter();
    let tracks = discs.flat_map(|disc| {
        let number = disc.number;
        disc.tracks.into_iter().map(move |track| Track {
            disc: number,
            rating: match track.title.as_str() {
                "2. Larghetto" if number == Some(1) => Some(8),
                "1. Allegro Con Brio" if number == Some(2) => Some(9),
                _ => None,
            },
            title: track.title,
            work: track.work,
            length: Some(track.length),
            ..Track::default()
        })
    });
    let (tracks, _) = crate::discs::numbered(tracks.collect(), &DiscNames::new());
    Entry {
        id: "music/beethoven-karajan-berliner-philharmoniker".to_owned(),
        title: "Beethoven: Complete Symphonies, Overtures & Concertos".to_owned(),
        creator: Some("Herbert von Karajan".to_owned()),
        released: Released::parse("2011"),
        tracks: Some(tracks),
        ..irish_pub_songs()
    }
}

/// Discogs' list of release 28162270, as pasted (`track_paste`).
pub const DISCOGS_KARAJAN: &str = include_str!("../../assets/fixtures/discogs_28162270.txt");

/// The design's example of an album whose match has a disc more: The Fame
/// Monster's eight tracks as entered by hand, two of them rated. Its match
/// in `TWO_DISCS` is the deluxe edition.
pub fn fame_monster() -> Entry {
    let tracks = TWO_DISCS.3[0].iter().zip(1..);
    let tracks = tracks.map(|((title, seconds), n)| Track {
        n: Some(n),
        title: (*title).to_owned(),
        length: Some(super::text::minutes(*seconds)),
        rating: match *title {
            "Bad Romance" => Some(10),
            "Telephone" => Some(8),
            _ => None,
        },
        ..Track::default()
    });
    Entry {
        id: "music/the-fame-monster-lady-gaga".to_owned(),
        title: TWO_DISCS.0.to_owned(),
        creator: Some("Lady Gaga".to_owned()),
        released: Released::parse("2009"),
        tracks: Some(tracks.collect()),
        ..irish_pub_songs()
    }
}

/// An album of two discs in the catalog: the title, the artist, the id, and
/// the tracks of each disc with their seconds.
type TwoDiscRow = (
    &'static str,
    &'static str,
    &'static str,
    [&'static [(&'static str, u32)]; 2],
);

const TWO_DISCS: TwoDiscRow = (
    "The Fame Monster (Deluxe Edition)",
    "Lady Gaga",
    "fake:album:the-fame-monster-deluxe",
    [
        &[
            ("Bad Romance", 294),
            ("Alejandro", 274),
            ("Monster", 249),
            ("Speechless", 270),
            ("Dance in the Dark", 288),
            ("Telephone", 220),
            ("So Happy I Could Die", 235),
            ("Teeth", 223),
        ],
        &[
            ("Just Dance", 242),
            ("LoveGame", 216),
            ("Paparazzi", 208),
            ("Poker Face", 237),
            ("I Like It Rough", 203),
            ("Eh, Eh (Nothing Else I Can Say)", 175),
            ("Starstruck", 217),
            ("Beautiful, Dirty, Rich", 172),
            ("The Fame", 222),
            ("Money Honey", 170),
            ("Boys Boys Boys", 200),
            ("Paper Gangsta", 263),
            ("Brown Eyes", 243),
            ("Summerboy", 253),
        ],
    ],
);

fn two_discs_match() -> Match {
    let (title, artist, source, _) = TWO_DISCS;
    Match {
        creator: Some(artist.to_owned()),
        released: Released::parse("2009"),
        kind: Some(EntryKind::Album),
        record: Some(Record::Album),
        cover_url: Some(format!("fake://cover/{source}")),
        ..Match::new(MediaType::Music, title, source)
    }
}

/// The match the fake finds for The Fame Monster.
pub fn fame_monster_match() -> Candidate {
    Candidate {
        tracks: tracks_by_source(TWO_DISCS.2),
        ..Candidate::of(&two_discs_match(), None)
    }
}

/// The match the fake finds for it.
pub fn irish_pub_songs_match() -> Candidate {
    let row = &COMPILATIONS[0];
    Candidate {
        tracks: tracks_by_source(row.2),
        ..Candidate::of(&compilation_match(row), None)
    }
}

fn compilation_match(row: &CompilationRow) -> Match {
    let (title, released, source, _) = *row;
    Match {
        creator: Some("Various Artists".to_owned()),
        released: Released::parse(released),
        kind: Some(EntryKind::Album),
        record: Some(Record::Compilation),
        cover_url: Some(format!("fake://cover/{source}")),
        ..Match::new(MediaType::Music, title, source)
    }
}

/// The track list of an album the fake's searches find, by its id.
fn tracks_by_source(source: &str) -> Vec<TrackInfo> {
    let track = |n: usize, title: &str, seconds: u32, artist: Option<&str>| TrackInfo {
        id: format!("fake:track:{}:{}", text::slugify(source), n + 1),
        title: title.to_owned(),
        length: Some(super::text::minutes(seconds)),
        artist: artist.map(str::to_owned),
        disc: None,
    };
    if source == TWO_DISCS.2 {
        let discs = TWO_DISCS.3.iter().zip(1..);
        let tracks = discs.flat_map(|(tracks, disc)| tracks.iter().map(move |t| (disc, t)));
        return tracks
            .enumerate()
            .map(|(n, (disc, (title, seconds)))| TrackInfo {
                disc: Some(disc),
                ..track(n, title, *seconds, Some(TWO_DISCS.1))
            })
            .collect();
    }
    if let Some(row) = COMPILATIONS.iter().find(|row| row.2 == source) {
        let tracks = row.3.iter().enumerate();
        return tracks.map(|(n, (t, s))| track(n, t, *s, None)).collect();
    }
    if let Some((artist, album, .., songs)) = ALBUMS.iter().find(|row| row.3 == source) {
        let songs = songs.iter().enumerate();
        return songs
            .map(|(n, song)| track(n, song, duration_of(song, album), Some(artist)))
            .collect();
    }
    EXTENDED
        .iter()
        .filter(|row| format!("itunes:album:{}", row.6) == source)
        .enumerate()
        .map(|(n, row)| track(n, row.0, duration_of(row.0, row.2), Some(row.1)))
        .collect()
}

/// Whether the album stands for one with an online match: the fixture's
/// albums carry no `source`, and the fake lists the tracks of some.
pub fn stands_linked(entry: &Entry) -> bool {
    track_list(crate::music::artist_of(entry), &entry.title).is_some()
}

/// The parts of a series of `media`, in series order, when the fake knows
/// it: The Lord of the Rings and Berserk.
pub fn series_parts(media: MediaType, name: &str) -> Option<SeriesParts> {
    let part = |number: u32, title: &str, year: u16, source: Option<&str>| SeriesPart {
        number: Some(number),
        title: title.to_owned(),
        year: Some(year),
        released: Some(Released {
            year,
            month: None,
            day: None,
        }),
        source: source.map(str::to_owned),
        creator: None,
        cover: None,
        extra: false,
    };
    match (media, Series::display_name(name).to_lowercase().as_str()) {
        (MediaType::Movies, "the lord of the rings") => Some(SeriesParts {
            name: "The Lord of the Rings".into(),
            parts: vec![
                part(
                    1,
                    "The Lord of the Rings: The Fellowship of the Ring",
                    2001,
                    Some("tmdb:movie:120"),
                ),
                part(
                    2,
                    "The Lord of the Rings: The Two Towers",
                    2002,
                    Some("tmdb:movie:121"),
                ),
                part(
                    3,
                    "The Lord of the Rings: The Return of the King",
                    2003,
                    Some("tmdb:movie:122"),
                ),
                // Still to come, for Discover (the phone's fake has it too).
                SeriesPart {
                    number: Some(4),
                    title: "The Lord of the Rings: The Hunt for Gollum".into(),
                    year: Some(2027),
                    released: Released::parse("2027-12-17"),
                    source: Some("fake:movie:hunt-for-gollum".into()),
                    creator: Some("Andy Serkis".into()),
                    cover: None,
                    extra: false,
                },
            ],
        }),
        (MediaType::Books, "berserk") => {
            const YEARS: [u16; 43] = [
                1990, 1991, 1991, 1992, 1993, 1993, 1994, 1994, 1995, 1995, 1996, 1996, 1997, 1997,
                1998, 1998, 1999, 1999, 2000, 2000, 2001, 2001, 2002, 2002, 2003, 2003, 2004, 2005,
                2005, 2005, 2006, 2007, 2008, 2009, 2010, 2011, 2013, 2016, 2017, 2018, 2021, 2021,
                2025,
            ];
            let mut parts: Vec<SeriesPart> = YEARS
                .iter()
                .enumerate()
                .map(|(i, &year)| {
                    let n = i as u32 + 1;
                    part(n, &format!("Berserk, Vol. {n}"), year, None)
                })
                .collect();
            // Volume 44, announced for a month, for Discover.
            parts.push(SeriesPart {
                number: Some(44),
                title: "Berserk, Vol. 44".into(),
                year: Some(2027),
                released: Released::parse("2027-03"),
                source: None,
                creator: Some("Kentaro Miura, Kouji Mori".into()),
                cover: None,
                extra: false,
            });
            Some(SeriesParts {
                name: "Berserk".into(),
                parts,
            })
        }
        _ => None,
    }
}

/// The episodes of `season`, made up for the fixture: a weekly season
/// when the season's date is a full day and it is not the first, every
/// episode on the season's day otherwise.
pub fn episodes(entry: &Entry, season: &Season) -> Vec<Episode> {
    const FILLER: [&str; 10] = [
        "Pilot",
        "Arrival",
        "The Long Night",
        "Small Hours",
        "Undertow",
        "Homecoming",
        "Static",
        "Open House",
        "Fault Lines",
        "The Last One",
    ];
    let full_date = season
        .released
        .is_some_and(|r| r.month.is_some() && r.day.is_some());
    let (count, weekly, runtime) = match (entry.media, season.season) {
        (MediaType::Anime, _) => (10, full_date, 24),
        (_, n) => (8, full_date && n > 1, 50),
    };
    let start = season.released.map(|r| r.available_from());
    (0..count)
        .map(|i| {
            let aired = start.map(|day| {
                if weekly {
                    day.add_days(i64::from(i) * 7)
                } else {
                    day
                }
            });
            Episode {
                number: i + 1,
                title: Some(FILLER[i as usize % FILLER.len()].to_owned()),
                aired,
                runtime: Some(runtime),
            }
        })
        .collect()
}

/// The matches for `query` among `media`: titles that contain it, case
/// ignored, narrowed to `platform` for games. Nothing for an empty query.
pub fn search(media: MediaType, query: &str, platform: Option<&str>) -> Vec<Match> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    CATALOG
        .iter()
        .filter(|m| m.media == media && m.title.to_lowercase().contains(&query))
        .filter(|m| {
            platform.is_none_or(|platform| {
                m.platforms
                    .iter()
                    .any(|p| text::normalize_platform(p).eq_ignore_ascii_case(platform))
            })
        })
        .map(Row::to_match)
        .collect()
}

/// What the creators of the fixture library have on the way, for
/// Discover: the type, the creator as the library spells them, the
/// title, the release ("" for none yet), the description and the id.
const CREATOR_RELEASES: &[(MediaType, &str, &str, &str, &str, &str)] = &[
    (
        MediaType::Books,
        "Stephen King",
        "Stephen King: new novel",
        "2027-05",
        "Announced for spring 2027; title and details to follow.",
        "fake:book:king-2027",
    ),
    (
        MediaType::Books,
        "Patrick Rothfuss",
        "The Doors of Stone",
        "",
        "The third book of The Kingkiller Chronicle. No date yet.",
        "fake:book:doors-of-stone",
    ),
    (
        MediaType::Music,
        "Radiohead",
        "Radiohead: new album",
        "2027-02",
        "The band's first record since A Moon Shaped Pool.",
        "fake:album:radiohead-2027",
    ),
    (
        MediaType::Music,
        "Alice in Chains",
        "Alice in Chains: new album",
        "",
        "The band has confirmed a new record is in the works. No date yet.",
        "fake:album:alice-in-chains",
    ),
    // The phone's fake has these three too. Clint Eastwood is tagged as a
    // director and as an actor, so with the actor ticked his movie is
    // found for two follows.
    (
        MediaType::Movies,
        "Clint Eastwood",
        "The Last Round",
        "2027-03",
        "An aging trainer takes on one more fighter. Announced for spring 2027.",
        "fake:movie:the-last-round",
    ),
    (
        MediaType::Movies,
        "Studio Ghibli",
        "Studio Ghibli: new film",
        "2027",
        "The studio's next feature. No title yet.",
        "fake:movie:ghibli-2027",
    ),
    (
        MediaType::Games,
        "FromSoftware",
        "FromSoftware: new game",
        "",
        "The studio has a new project in development. No date yet.",
        "fake:game:fromsoftware-next",
    ),
];

/// The fixture library's creators who are no longer active, as Wikidata
/// would say it: by name in lower case.
const INACTIVE: &[(&str, &str)] = &[
    ("miles davis", "Died 1991"),
    ("kentaro miura", "Died 2021"),
    ("bram stoker", "Died 1912"),
    ("charles dickens", "Died 1870"),
];

/// Why each of `names` is no longer active, for those who are not.
pub fn inactive(names: &[String]) -> std::collections::HashMap<String, String> {
    names
        .iter()
        .filter_map(|name| {
            let key = name.trim().to_lowercase();
            let (_, why) = INACTIVE.iter().find(|(who, _)| *who == key)?;
            Some((name.clone(), (*why).to_owned()))
        })
        .collect()
}

/// The coming releases of the creator called `name` among `media`.
pub fn creator_releases(name: &str, media: &[MediaType]) -> Vec<Match> {
    CREATOR_RELEASES
        .iter()
        .filter(|(m, creator, ..)| media.contains(m) && creator.eq_ignore_ascii_case(name.trim()))
        .map(
            |(media, creator, title, released, description, source)| Match {
                released: Released::parse(released),
                creator: Some((*creator).to_owned()),
                description: (*description).to_owned(),
                kind: (*media == MediaType::Music).then_some(EntryKind::Album),
                ..Match::new(*media, *title, *source)
            },
        )
        .collect()
}

/// The seasons of a fixture show as the fake lists them: Severance with
/// its third season announced, for Discover.
pub fn seasons(source: &str) -> Option<super::ShowSeasons> {
    let season = |n: u32, released: &str| Season {
        season: n,
        released: Released::parse(released),
        status: None,
        fresh: None,
        manual: None,
    };
    match source {
        "fake:show:severance" => Some(super::ShowSeasons {
            seasons: vec![
                season(1, "2022-02-18"),
                season(2, "2025-01-17"),
                season(3, "2027"),
            ],
            canceled: false,
            kind: None,
        }),
        // Frieren as the fixture has it: nothing new, but a later part of
        // its second season on the way ([`season_parts`]).
        FRIEREN => Some(super::ShowSeasons {
            seasons: vec![season(1, "2023-09-29"), season(2, "2026-01-16")],
            canceled: false,
            kind: Some(EntryKind::Series),
        }),
        _ => None,
    }
}

/// The ways the fake splits a fixture show into seasons, for "Split
/// into": Frieren by AniList's chain (the automatic one, which the TMDB
/// list splits alike), by the chain's parts as a streaming service lists
/// them, and by story arc; Severance by its season list, as one run and
/// by a story-arc group that stops after its first season.
pub fn season_splits(source: &str) -> Option<Vec<SeasonSplit>> {
    let span = |n: u32, episodes: Option<u32>, released: &str| {
        SeasonSpan::new(n, episodes, Released::parse(released))
    };
    let arc = |n: u32, name: &str, episodes: u32, released: &str| SeasonSpan {
        name: Some(name.to_owned()),
        ..span(n, Some(episodes), released)
    };
    match source {
        FRIEREN => {
            let chain = vec![
                span(1, Some(28), "2023-09-29"),
                span(2, Some(22), "2026-01-16"),
            ];
            let parts = vec![
                span(1, Some(28), "2023-09-29"),
                span(2, Some(12), "2026-01-16"),
                span(3, Some(10), "2027-01-15"),
            ];
            Some(vec![
                SeasonSplit::new(split::ANILIST, chain.clone()),
                SeasonSplit::new(split::ANILIST_PARTS, parts.clone()),
                SeasonSplit::new(split::TMDB_SEASONS, chain),
                SeasonSplit {
                    service: Some("Crunchyroll".into()),
                    ..SeasonSplit::new("tmdb:group:fake-frieren-digital", parts)
                },
                SeasonSplit {
                    arcs: true,
                    ..SeasonSplit::new(
                        "tmdb:group:fake-frieren-arcs",
                        vec![
                            arc(1, "Journey's End", 10, "2023-09-29"),
                            arc(2, "Aura the Guillotine", 7, "2023-11-24"),
                            arc(3, "First-Class Mage Exam", 11, "2024-01-12"),
                            arc(4, "Northern Travels", 22, "2026-01-16"),
                        ],
                    )
                },
            ])
        }
        "fake:show:severance" => Some(vec![
            SeasonSplit::new(
                split::TMDB_SEASONS,
                vec![
                    span(1, Some(9), "2022-02-18"),
                    span(2, Some(10), "2025-01-17"),
                    span(3, None, "2027"),
                ],
            ),
            SeasonSplit::new(
                "tmdb:group:fake-severance-run",
                vec![span(1, Some(19), "2022-02-18")],
            ),
            // A group nobody kept up: the first season's episodes alone,
            // so the picker says how much of the show it covers.
            SeasonSplit {
                arcs: true,
                ..SeasonSplit::new(
                    "tmdb:group:fake-severance-arcs",
                    vec![
                        arc(1, "Orientation", 4, "2022-02-18"),
                        arc(2, "The Break Room", 5, "2022-03-11"),
                    ],
                )
            },
        ]),
        _ => None,
    }
}

/// The fixture's Frieren, which the fake knows by its title alone: it is
/// not in the catalog, so no search finds it.
const FRIEREN: &str = "fake:anime:frieren";

/// The later parts of a fixture anime's seasons still to come on
/// `today`: part 2 of Frieren's second season, for Coming soon's
/// "Season 2, Part 2" row.
pub fn season_parts(source: &str, today: Date) -> Vec<super::ComingSeasonPart> {
    let part = super::ComingSeasonPart {
        season: 2,
        part: 2,
        released: Released {
            year: 2027,
            month: Some(1),
            day: Some(15),
        },
    };
    if source == FRIEREN && !part.released.is_released_on(today) {
        vec![part]
    } else {
        Vec::new()
    }
}

/// The catalog's match with `source`.
pub fn by_source(source: &str) -> Option<Match> {
    CATALOG
        .iter()
        .find(|m| m.source == source)
        .map(Row::to_match)
}

/// The music the fake pages through (the mockup's "ghost" boards): the
/// artists with their fans, then each album with its artist, date, id and
/// songs, an artist's newest first.
const ARTISTS: &[(&str, u32)] = &[
    ("Ghost", 615_851),
    ("Ghostface Killah", 402_118),
    ("Ghost Town", 52_340),
    ("Massive Attack", 1_204_377),
    ("Fleetwood Mac", 4_310_552),
    ("The Cranberries", 2_870_113),
    ("Dreams", 18_204),
    ("The Dreams", 9_377),
];

type AlbumRow = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
);

const ALBUMS: &[AlbumRow] = &[
    (
        "Ghost",
        "Skeletá",
        "2025-04-25",
        "fake:album:skeleta",
        &[
            "Peacefield",
            "Lachryma",
            "Satanized",
            "Guiding Lights",
            "De Profundis Borealis",
        ],
    ),
    (
        "Ghost",
        "Impera",
        "2022-03-11",
        "fake:album:impera",
        &[
            "Kaisarion",
            "Spillways",
            "Call Me Little Sunshine",
            "Hunter's Moon",
            "Watcher in the Sky",
        ],
    ),
    (
        "Ghost",
        "Seven Inches of Satanic Panic",
        "2019-09-13",
        "fake:album:seven-inches",
        &["Mary on a Cross", "Kiss the Go-Goat"],
    ),
    (
        "Ghost",
        "Prequelle",
        "2018-06-01",
        "fake:album:prequelle",
        &[
            "Rats",
            "Faith",
            "Dance Macabre",
            "Pro Memoria",
            "See the Light",
        ],
    ),
    (
        "Ghost",
        "Meliora",
        "2015-08-21",
        "fake:album:meliora",
        &[
            "Spirit",
            "From the Pinnacle to the Pit",
            "Cirice",
            "He Is",
            "Mummy Dust",
        ],
    ),
    (
        "Ghost",
        "Infestissumam",
        "2013-04-10",
        "fake:album:infestissumam",
        &[
            "Per Aspera ad Inferi",
            "Secular Haze",
            "Year Zero",
            "Ghuleh / Zombie Queen",
        ],
    ),
    (
        "Ghost",
        "Opus Eponymous",
        "2010-10-18",
        "fake:album:opus-eponymous",
        &[
            "Deus Culpa",
            "Con Clavi Con Dio",
            "Ritual",
            "Elizabeth",
            "Stand by Him",
        ],
    ),
    (
        "Ghostface Killah",
        "Fishscale",
        "2006-03-28",
        "fake:album:fishscale",
        &["Shakey Dog", "Back Like That"],
    ),
    (
        "Ghostface Killah",
        "Supreme Clientele",
        "2000-02-08",
        "fake:album:supreme-clientele",
        &["Nutmeg", "Cherchez LaGhost"],
    ),
    (
        "Ghostface Killah",
        "Ironman",
        "1996-10-29",
        "fake:album:ironman",
        &["Daytona 500", "All That I Got Is You"],
    ),
    (
        "Ghost Town",
        "Evolution",
        "2015-03-10",
        "fake:album:evolution",
        &["Bad Dreams"],
    ),
    (
        "Ghost Town",
        "The After Party",
        "2013-09-17",
        "fake:album:the-after-party",
        &["Universe Is Laughing"],
    ),
    (
        "Ghost Town",
        "Party in the Graveyard",
        "2011-11-01",
        "fake:album:party-in-the-graveyard",
        &["You're So Creepy"],
    ),
    (
        "Coldplay",
        "Ghost Stories",
        "2014-05-16",
        "fake:album:ghost-stories",
        &["Magic", "A Sky Full of Stars"],
    ),
    (
        "Nine Inch Nails",
        "Ghosts I–IV",
        "2008-03-02",
        "fake:album:ghosts-i-iv",
        &["1 Ghosts I", "2 Ghosts I"],
    ),
    (
        "The Police",
        "Ghost in the Machine",
        "1981-10-02",
        "fake:album:ghost-in-the-machine",
        &[
            "Spirits in the Material World",
            "Every Little Thing She Does Is Magic",
        ],
    ),
    (
        "Fleetwood Mac",
        "Rumours",
        "1977-02-04",
        "fake:album:rumours",
        &[
            "Second Hand News",
            "Dreams (2004 Remaster)",
            "Don't Stop",
            "Go Your Own Way",
            "The Chain",
        ],
    ),
    (
        "Fleetwood Mac",
        "Tusk",
        "1979-10-12",
        "fake:album:tusk",
        &["Sara", "Tusk"],
    ),
    (
        "Fleetwood Mac",
        "Greatest Hits",
        "1988-11-21",
        "fake:album:fleetwood-mac-greatest-hits",
        &["Rhiannon", "Dreams", "Go Your Own Way", "Sara"],
    ),
    (
        "Fleetwood Mac",
        "The Dance",
        "1997-08-19",
        "fake:album:the-dance",
        &["The Chain (Live)", "Dreams (Live)"],
    ),
    (
        "Fleetwood Mac",
        "Albatross",
        "1968-11-22",
        "fake:album:albatross",
        &["Albatross"],
    ),
    (
        "The Cranberries",
        "Everybody Else Is Doing It, So Why Can't We?",
        "1993-03-01",
        "fake:album:everybody-else-is-doing-it",
        &["Dreams", "Linger"],
    ),
    (
        "The Cranberries",
        "Stars: The Best of 1992–2002",
        "2002-09-16",
        "fake:album:stars-the-best-of",
        &["Dreams", "Linger", "Zombie"],
    ),
    (
        "2 Brothers On the 4th Floor",
        "Best of 2 Brothers",
        "1994-06-06",
        "fake:album:best-of-2-brothers",
        &["Dreams (Will Come Alive)"],
    ),
    (
        "The Dreams",
        "Revolt",
        "2010-01-25",
        "fake:album:revolt",
        &["Under the Sun"],
    ),
    (
        "Dreams",
        "Dreams",
        "1970-10-01",
        "fake:album:dreams-1970",
        &["Holli Be Home"],
    ),
    (
        "Massive Attack",
        "Mezzanine",
        "1998-04-20",
        "deezer:album:302127",
        &["Angel", "Teardrop", "Inertia Creeps"],
    ),
];

/// The records of the fixture that are no album.
fn record_of(album_source: &str) -> Record {
    match album_source {
        "fake:album:seven-inches" => Record::Ep,
        "fake:album:albatross" => Record::Single,
        _ => Record::Album,
    }
}

/// A song's length: the mockup's for Dreams, else made up from its name
/// and the same on every run.
fn duration_of(song: &str, album: &str) -> u32 {
    match (song, album) {
        ("Dreams (2004 Remaster)", "Rumours") => 257,
        ("Dreams", "Greatest Hits") => 254,
        _ => {
            150 + song
                .bytes()
                .chain(album.bytes())
                .map(u32::from)
                .sum::<u32>()
                % 150
        }
    }
}

fn album_match(row: &AlbumRow) -> Match {
    let (artist, title, released, source, _) = *row;
    by_source(source).unwrap_or_else(|| Match {
        creator: Some(artist.to_owned()),
        released: Released::parse(released),
        kind: Some(EntryKind::Album),
        record: Some(record_of(source)),
        description: format!("An album by {artist}."),
        cover_url: Some(format!("fake://cover/{source}")),
        ..Match::new(MediaType::Music, title, source)
    })
}

fn song_matches(row: &AlbumRow) -> impl Iterator<Item = Match> + '_ {
    let (artist, album, released, source, songs) = *row;
    // A song on a second record has that record in its id.
    let earlier = ALBUMS
        .iter()
        .take_while(move |other| other.3 != source)
        .filter(move |other| other.0 == artist);
    songs.iter().map(move |song| {
        let id = if earlier.clone().any(|other| other.4.contains(song)) {
            format!("{artist} {song} {album}")
        } else {
            format!("{artist} {song}")
        };
        Match {
            creator: Some(artist.to_owned()),
            released: Released::parse(released),
            kind: Some(EntryKind::Song),
            album: Some(album.to_owned()),
            album_source: Some(source.to_owned()),
            record: Some(record_of(source)),
            duration: Some(duration_of(song, album)),
            cover_url: Some(format!("fake://cover/{source}")),
            ..Match::new(
                MediaType::Music,
                *song,
                format!("fake:track:{}", text::slugify(&id)),
            )
        }
    })
}

/// A music page of the fake: a search finds albums and songs whose title
/// or artist holds the query, and artists whose name does; an artist's
/// list is theirs, newest first.
pub fn music_page(request: &MusicRequest, limit: usize) -> MusicPage {
    if request.catalog == Catalog::Extended {
        return extended_page(request);
    }
    let holds = |text: &str, query: &str| text.to_lowercase().contains(query);
    let (rows, artists): (Vec<Match>, Vec<ArtistHit>) = match &request.list {
        MusicList::Search(query) => {
            let query = query.trim().to_lowercase();
            let albums = ALBUMS
                .iter()
                .filter(|row| holds(row.0, &query) || holds(row.1, &query));
            let rows = match request.scope {
                MusicScope::Albums => albums
                    .map(album_match)
                    .chain(
                        COMPILATIONS
                            .iter()
                            .filter(|row| {
                                holds(row.0, &query) || query.contains(&row.0.to_lowercase())
                            })
                            .map(compilation_match),
                    )
                    .collect(),
                MusicScope::Songs => ALBUMS
                    .iter()
                    .flat_map(song_matches)
                    .filter(|m| {
                        holds(&m.title, &query)
                            || m.creator.as_deref().is_some_and(|c| holds(c, &query))
                    })
                    .collect(),
            };
            let mut artists: Vec<&(&str, u32)> = ARTISTS
                .iter()
                .filter(|(name, _)| holds(name, &query))
                .collect();
            artists.sort_by_key(|(_, fans)| std::cmp::Reverse(*fans));
            let artists = artists
                .into_iter()
                .take(MATCHING_ARTISTS)
                .map(|(name, _)| ArtistHit {
                    source: format!("fake:artist:{}", text::slugify(name)),
                    name: (*name).to_owned(),
                    picture_url: None,
                    albums: Some(ALBUMS.iter().filter(|row| row.0 == *name).count() as u32),
                })
                .collect();
            (rows, artists)
        }
        MusicList::Artist { name, .. } => {
            let albums = ALBUMS.iter().filter(|row| row.0 == name);
            let rows = match request.scope {
                MusicScope::Albums => albums.map(album_match).collect(),
                MusicScope::Songs => albums.flat_map(song_matches).collect(),
            };
            (rows, Vec::new())
        }
    };
    let end = (request.cursor + limit).min(rows.len());
    MusicPage {
        matches: rows.get(request.cursor..end).unwrap_or_default().to_vec(),
        total: Some(rows.len()),
        next: (end < rows.len()).then_some(end),
        artists: if request.cursor == 0 {
            artists
        } else {
            Vec::new()
        },
    }
}

/// The second catalog's own songs (the mockup's "oats" boards): the
/// title, the artist, the album, its year and record, and the ids.
type ExtendedRow = (
    &'static str,
    &'static str,
    &'static str,
    u16,
    Option<Record>,
    u32,
    u32,
);

const EXTENDED: &[ExtendedRow] = &[
    (
        "Oats In The Water",
        "Ben Howard",
        "The Burgh Island EP",
        2012,
        Some(Record::Ep),
        1_700_000_002,
        1_700_000_001,
    ),
    (
        "Oats In The Water (Live)",
        "Ben Howard",
        "Live at Glastonbury",
        2014,
        None,
        1_700_000_004,
        1_700_000_003,
    ),
    (
        "Only Love",
        "Ben Howard",
        "Every Kingdom (Deluxe Edition)",
        2011,
        None,
        1_700_000_011,
        1_700_000_010,
    ),
    (
        "Only Love",
        "Ben Howard",
        "Every Kingdom",
        2011,
        None,
        1_700_000_013,
        1_700_000_012,
    ),
    (
        "Under The Same Sun",
        "Ben Howard",
        "Every Kingdom (Deluxe Edition)",
        2011,
        None,
        1_700_000_014,
        1_700_000_010,
    ),
    (
        "In Dreams",
        "Ben Howard",
        "I Forget Where We Were",
        2014,
        None,
        1_700_000_021,
        1_700_000_020,
    ),
    (
        "Rivers In Your Mouth",
        "Ben Howard",
        "I Forget Where We Were",
        2014,
        None,
        1_700_000_022,
        1_700_000_020,
    ),
];

fn extended_song(row: &ExtendedRow) -> Match {
    let (title, artist, album, year, record, id, album_id) = *row;
    Match {
        creator: Some(artist.to_owned()),
        released: Released::parse(&year.to_string()),
        kind: Some(EntryKind::Song),
        album: Some(album.to_owned()),
        album_source: Some(format!("itunes:album:{album_id}")),
        record,
        duration: Some(duration_of(title, album)),
        cover_url: Some(format!("fake://cover/itunes:album:{album_id}")),
        ..Match::new(MediaType::Music, title, format!("itunes:track:{id}"))
    }
}

fn extended_album(row: &ExtendedRow) -> Match {
    let (_, artist, album, year, record, _, album_id) = *row;
    Match {
        creator: Some(artist.to_owned()),
        released: Released::parse(&year.to_string()),
        kind: Some(EntryKind::Album),
        record,
        cover_url: Some(format!("fake://cover/itunes:album:{album_id}")),
        ..Match::new(MediaType::Music, album, format!("itunes:album:{album_id}"))
    }
}

/// A list of the fake's second music catalog (the phone's fake): a
/// search finds the songs every word of which is in the title, the artist
/// or the album, and all of an artist the words name, with that artist
/// above them, so "oats in the water ben howard" finds the song the first
/// search has not, and Ben Howard's others; "ghost" finds the first
/// catalog's newest Ghost album or its first song under this catalog's
/// id; any other search finds nothing. An artist's list is theirs.
fn extended_page(request: &MusicRequest) -> MusicPage {
    let songs = request.scope == MusicScope::Songs;
    let albums_of = |rows: Vec<&ExtendedRow>| {
        let mut albums: Vec<Match> = Vec::new();
        for row in rows {
            let album = extended_album(row);
            if !albums.iter().any(|a| a.source == album.source) {
                albums.push(album);
            }
        }
        albums
    };
    let (matches, artists): (Vec<Match>, Vec<ArtistHit>) = match &request.list {
        _ if request.cursor > 0 => (Vec::new(), Vec::new()),
        MusicList::Search(query) => {
            let query = query.trim().to_lowercase();
            let typed = super::text::title_words(&query);
            let named = |artist: &str| {
                let name = super::text::title_words(artist);
                !name.is_empty() && name.iter().all(|w| typed.contains(w))
            };
            let rows: Vec<&ExtendedRow> = EXTENDED
                .iter()
                .filter(|row| {
                    let words = super::text::title_words(&format!("{} {} {}", row.0, row.1, row.2));
                    named(row.1) || (!typed.is_empty() && typed.iter().all(|w| words.contains(w)))
                })
                .collect();
            let mut artists: Vec<ArtistHit> = Vec::new();
            for row in &rows {
                if named(row.1) && !artists.iter().any(|a| a.name == row.1) {
                    artists.push(ArtistHit {
                        source: format!("itunes:artist:{}", text::slugify(row.1)),
                        name: row.1.to_owned(),
                        picture_url: None,
                        albums: None,
                    });
                }
            }
            let mut matches = if songs {
                rows.into_iter().map(extended_song).collect()
            } else {
                albums_of(rows)
            };
            if query.starts_with("ghost") {
                // What the first search lists too, under this catalog's id.
                let row = ALBUMS.iter().find(|row| row.0 == "Ghost");
                matches.extend(row.and_then(|row| {
                    if songs {
                        song_matches(row).next().map(|m| Match {
                            source: "itunes:track:1700000006".into(),
                            ..m
                        })
                    } else {
                        Some(Match {
                            source: "itunes:album:1700000005".into(),
                            ..album_match(row)
                        })
                    }
                }));
            }
            (matches, artists)
        }
        MusicList::Artist { name, .. } => {
            let rows: Vec<&ExtendedRow> = EXTENDED.iter().filter(|row| row.1 == name).collect();
            let matches = if songs {
                rows.into_iter().map(extended_song).collect()
            } else {
                albums_of(rows)
            };
            (matches, Vec::new())
        }
    };
    MusicPage {
        total: Some(matches.len()),
        matches,
        next: None,
        artists,
    }
}

/// The fake as a source.
/// A made-up score for every title but music, from the source its type
/// prefers and the same on every run: 6.0 to 8.9 from TMDB, 62 to 91 from
/// IGDB, 3.6 to 4.8 from Apple Books.
pub fn public_rating(ask: &Ask) -> Option<PublicRating> {
    let n = ask.title.bytes().map(f64::from).sum::<f64>() % 30.0;
    match ask.media {
        MediaType::Music => None,
        MediaType::Games => PublicRating::new(Provider::Igdb, 62.0 + n),
        MediaType::Books => PublicRating::new(Provider::AppleBooks, 3.6 + (n % 13.0) / 10.0),
        _ => PublicRating::new(Provider::Tmdb, 6.0 + n / 10.0),
    }
}

pub struct Fake;

impl Source for Fake {
    fn id(&self) -> &'static str {
        "fake"
    }

    fn name(&self) -> &'static str {
        "Fake"
    }

    fn types(&self) -> &'static [MediaType] {
        &MediaType::ALL
    }

    fn issued(&self, _source: &str) -> bool {
        true
    }

    fn search(&self, query: &str, media: MediaType, limit: usize) -> Reply<Hits> {
        let mut hits = search(media, query, None);
        hits.truncate(limit);
        Ok(Hits::of(hits))
    }

    fn platforms(&self) -> Reply<Vec<GamePlatform>> {
        Ok(platforms())
    }

    fn search_on_platform(
        &self,
        query: &str,
        platform: &GamePlatform,
        limit: usize,
    ) -> Reply<Hits> {
        let mut hits = search(MediaType::Games, query, Some(&platform.name));
        for hit in &mut hits {
            hit.released = hit.released_on([platform.name.as_str()]);
            hit.searched_platform = Some(platform.name.clone());
        }
        hits.truncate(limit);
        Ok(Hits::of(hits))
    }

    fn match_title(
        &self,
        title: &str,
        media: MediaType,
        year: Option<u16>,
        _creator: Option<&str>,
    ) -> Reply<Option<Match>> {
        if media == MediaType::Anime && title.starts_with("Frieren") {
            return Ok(Some(Match::new(media, title, FRIEREN)));
        }
        let hits = search(media, title, None);
        Ok(
            super::text::pick_by_title_and_year(&hits, title, year, |m| &m.title, Match::year)
                .map(|i| hits[i].clone()),
        )
    }

    fn game(&self, source: &str) -> Reply<Option<Match>> {
        Ok(by_source(source).filter(|m| m.media == MediaType::Games))
    }

    fn details(&self, found: &Match) -> Reply<Match> {
        Ok(by_source(&found.source).unwrap_or_else(|| found.clone()))
    }

    /// The show named after the fixture's movies is one of theirs.
    fn evidence(&self, found: &Match) -> Reply<super::evidence::TitleFacts> {
        let mut facts = super::evidence::TitleFacts::of(found);
        if found.source == "fake:show:northern-kingdom" {
            facts.groups.push("The Lord of the Rings".into());
        }
        Ok(facts)
    }

    fn seasons(&self, source: &str) -> Reply<Option<super::ShowSeasons>> {
        Ok(seasons(source))
    }

    fn season_parts(&self, source: &str, today: Date) -> Reply<Vec<super::ComingSeasonPart>> {
        Ok(season_parts(source, today))
    }

    fn season_splits(&self, source: &str, _: Option<&str>) -> Reply<Option<Vec<SeasonSplit>>> {
        Ok(season_splits(source))
    }

    /// Another split than the own list: its seasons as the split dates
    /// them.
    fn split_seasons(
        &self,
        source: &str,
        from: &str,
        _: Option<&str>,
    ) -> Reply<Option<super::ShowSeasons>> {
        Ok(season_splits(source)
            .and_then(|splits| splits.into_iter().find(|s| s.has(from)))
            .map(|split| super::ShowSeasons {
                seasons: split.to_seasons(),
                canceled: false,
                kind: None,
            }))
    }

    /// The fake's own list is the regular one of either provider.
    fn is_own_split(&self, from: Option<&str>) -> bool {
        from.is_none_or(SeasonSplit::is_regular)
    }

    fn series_parts(&self, _source: &str, name: Option<&str>) -> Reply<Option<SeriesParts>> {
        let Some(name) = name else {
            return Ok(None);
        };
        Ok(series_parts(MediaType::Movies, name).or_else(|| series_parts(MediaType::Books, name)))
    }

    fn creator_kinds(&self) -> &'static [FollowKind] {
        &FollowKind::ALL
    }

    fn inactive_of(
        &self,
        _kind: FollowKind,
        names: &[String],
    ) -> Reply<Option<std::collections::HashMap<String, String>>> {
        Ok(Some(inactive(names)))
    }

    fn find_creator(&self, kind: FollowKind, name: &str) -> Reply<Option<CreatorMatch>> {
        Ok(Some(CreatorMatch {
            provider_id: format!("fake:{}:{name}", kind.key()),
            inactive: None,
        }))
    }

    fn creator_releases(
        &self,
        provider_id: &str,
        kind: FollowKind,
        _today: crate::model::Date,
    ) -> Reply<Vec<Match>> {
        let name = provider_id.rsplit(':').next().unwrap_or_default();
        let media: &[MediaType] = match kind {
            FollowKind::Authors => &[MediaType::Books],
            FollowKind::Artists => &[MediaType::Music],
            FollowKind::Directors | FollowKind::Actors => &[MediaType::Movies, MediaType::Shows],
            FollowKind::Studios => &[MediaType::Movies, MediaType::Games],
        };
        Ok(creator_releases(name, media))
    }

    fn cover_url(&self, _source: &str, _media: MediaType) -> Reply<Option<String>> {
        Ok(None)
    }

    fn cover_choices(&self, title: &str, media: MediaType, _creator: Option<&str>) -> Reply<Hits> {
        Ok(Hits::of(search(media, title, None)))
    }

    fn is_music(&self) -> bool {
        true
    }

    fn album_tracks(&self, album_source: &str) -> Reply<Vec<TrackInfo>> {
        Ok(tracks_by_source(album_source))
    }

    /// The compilations alone, so no album of the fixture is suggested a
    /// match: those the fake has a track list for stand for linked ones.
    fn albums_titled(
        &self,
        title: &str,
        _artist: Option<&str>,
    ) -> Reply<Vec<(Match, Option<u32>)>> {
        // The look asks without the edition note.
        if title.eq_ignore_ascii_case("The Fame Monster") {
            return Ok(vec![(two_discs_match(), Some(22))]);
        }
        Ok(COMPILATIONS
            .iter()
            .filter(|row| row.0.eq_ignore_ascii_case(title))
            .map(|row| (compilation_match(row), Some(row.3.len() as u32)))
            .collect())
    }

    fn music_page(&self, request: &MusicRequest, limit: usize) -> Reply<MusicPage> {
        Ok(music_page(request, limit))
    }

    fn is_second_catalog(&self) -> bool {
        true
    }

    fn album_record(&self, album_source: &str) -> Reply<Option<Record>> {
        Ok(ALBUMS
            .iter()
            .any(|row| row.3 == album_source)
            .then(|| record_of(album_source)))
    }

    fn public_rating(&self, ask: &Ask) -> Reply<Option<PublicRating>> {
        Ok(public_rating(ask))
    }

    fn album_released(&self, album_source: &str) -> Reply<Option<Released>> {
        let albums = ALBUMS.iter().map(|row| (row.3, row.2));
        let compilations = COMPILATIONS.iter().map(|row| (row.2, row.1));
        Ok(albums
            .chain(compilations)
            .find(|(source, _)| *source == album_source)
            .and_then(|(_, released)| Released::parse(released)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_titles_of_the_type() {
        let games = search(MediaType::Games, "castlevania", None);
        assert_eq!(games.len(), 4);
        assert!(search(MediaType::Movies, "castlevania", None).is_empty());
        assert!(search(MediaType::Games, "  ", None).is_empty());
        assert_eq!(by_source("tmdb:movie:694").unwrap().title, "The Shining");
    }

    #[test]
    fn the_fixture_series_and_track_lists_are_listed() {
        let berserk = series_parts(MediaType::Books, "Berserk").unwrap();
        assert_eq!(berserk.parts.len(), 44);
        assert_eq!(berserk.parts[42].year, Some(2025));
        assert_eq!(berserk.parts[43].released, Released::parse("2027-03"));
        assert!(series_parts(MediaType::Movies, "The Lord of the Rings Collection").is_some());
        assert!(series_parts(MediaType::Games, "Berserk").is_none());
        assert_eq!(track_list("Alice in Chains", "Dirt").unwrap().len(), 13);
        assert!(track_list("Nobody", "Nothing").is_none());
    }

    #[test]
    fn a_platform_narrows_the_games() {
        assert_eq!(search(MediaType::Games, "street fighter", None).len(), 3);
        assert_eq!(
            search(MediaType::Games, "street fighter", Some("Mega Drive")).len(),
            2
        );
        assert!(search(MediaType::Games, "street fighter", Some("Nintendo 64")).is_empty());
        let platforms = platforms();
        assert_eq!(platforms.iter().filter(|p| p.matches("snes")).count(), 1);
        assert_eq!(
            platforms
                .iter()
                .find(|p| p.matches("genesis"))
                .unwrap()
                .name,
            "Mega Drive"
        );
    }

    #[test]
    fn every_match_has_a_valid_release_date_and_a_language_code() {
        for row in CATALOG {
            assert!(Released::parse(row.released).is_some(), "{}", row.title);
            if let Some(code) = row.language {
                assert!(
                    super::super::text::language_tag(code).is_some(),
                    "{}",
                    row.title
                );
            }
        }
    }
}
