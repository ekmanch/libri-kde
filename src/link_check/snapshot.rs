//! What an online link showed: the record as its source had it when it was
//! last read, in the shape the Broken link dialog compares and
//! `matches.json` keeps (`broken.last_seen`, `broken.replacement`). Every
//! field but the source and the title is left out while it is unknown.

use serde_json::Value;

use crate::album_match::Candidate;
use crate::lookup::{Match, TrackInfo};
use crate::model::{Date, Entry, EntryKind, MediaType, Released};
use crate::shared::Json;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// The lookup id it is the record of.
    pub source: String,
    pub title: String,
    pub creator: Option<String>,
    pub released: Option<Released>,
    /// The cover's address, as the image cache keeps it.
    pub cover: Option<String>,
    /// The day the record was read.
    pub seen: Option<Date>,
    // Music: a song's album and length, an album's tracks.
    pub album: Option<String>,
    pub length: Option<String>,
    pub tracks: Vec<SeenTrack>,
    // Shows and anime series, the specials as season 0.
    pub seasons: Vec<SeenSeason>,
    // Movies (the runtime in minutes), and the ids other catalogs know a
    // title by.
    pub runtime: Option<u32>,
    pub director: Option<String>,
    pub cast: Vec<String>,
    pub imdb: Option<String>,
    pub mal: Option<u64>,
    // Games.
    pub developer: Option<String>,
    pub platforms: Vec<String>,
    // Books.
    pub pages: Option<u32>,
    pub publisher: Option<String>,
    pub edition: Option<String>,
    pub isbn: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SeenTrack {
    /// Its disc, on an album of two or more.
    pub disc: Option<u32>,
    pub title: String,
    pub length: Option<String>,
    /// The track's lookup id, which a rating moved to it is stored under.
    pub id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SeenSeason {
    /// 0 for the specials.
    pub number: u32,
    pub episodes: Vec<SeenEpisode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SeenEpisode {
    pub number: u32,
    pub title: Option<String>,
    pub aired: Option<Date>,
}

impl Snapshot {
    pub fn new(source: impl Into<String>, title: impl Into<String>) -> Snapshot {
        Snapshot {
            source: source.into(),
            title: title.into(),
            ..Snapshot::default()
        }
    }

    /// What the library itself knows of the entry's link: for a link that
    /// was dead before this computer ever read it.
    pub fn of_entry(entry: &Entry, tracks: &[TrackInfo]) -> Snapshot {
        let own = entry.tracks.iter().flatten().filter(|t| t.n.is_some());
        let own = own.map(|track| SeenTrack {
            disc: track.disc,
            title: track.title.clone(),
            length: track.length.clone(),
            id: None,
        });
        let music = entry.media == MediaType::Music;
        Snapshot {
            creator: entry.creator.clone().filter(|c| !c.trim().is_empty()),
            released: entry.first_released(),
            album: entry.album.clone(),
            tracks: if !music {
                Vec::new()
            } else if tracks.is_empty() {
                own.collect()
            } else {
                tracks.iter().map(SeenTrack::of).collect()
            },
            seasons: entry
                .season_list()
                .iter()
                .map(|season| SeenSeason {
                    number: season.season,
                    episodes: Vec::new(),
                })
                .collect(),
            pages: entry.pages,
            platforms: entry.platform.iter().cloned().collect(),
            ..Snapshot::new(
                entry.source.clone().unwrap_or_default(),
                entry.title.clone(),
            )
        }
    }

    /// A search's hit, before its own record is read.
    pub fn of_match(found: &Match) -> Snapshot {
        Snapshot {
            creator: found.creator.clone(),
            released: found.released,
            cover: found.cache_cover_url().map(str::to_owned),
            album: found.album.clone(),
            platforms: found.platforms.clone(),
            pages: found.pages,
            edition: found.edition.clone(),
            ..Snapshot::new(found.source.clone(), found.title.clone())
        }
    }

    pub fn of_candidate(candidate: &Candidate) -> Snapshot {
        Snapshot {
            creator: Some(candidate.artist.clone()).filter(|a| !a.is_empty()),
            released: candidate.released,
            cover: candidate.cover_url.clone(),
            tracks: candidate.tracks.iter().map(SeenTrack::of).collect(),
            ..Snapshot::new(candidate.source.clone(), candidate.title.clone())
        }
    }

    /// The album as the Album match review compares it.
    pub fn candidate(&self) -> Candidate {
        Candidate {
            source: self.source.clone(),
            title: self.title.clone(),
            artist: self.creator.clone().unwrap_or_default(),
            released: self.released,
            count: u32::try_from(self.tracks.len()).ok().filter(|n| *n > 0),
            cover_url: self.cover.clone(),
            tracks: self.track_infos(),
        }
    }

    pub fn track_infos(&self) -> Vec<TrackInfo> {
        let tracks = self.tracks.iter().map(|track| TrackInfo {
            id: track.id.clone().unwrap_or_default(),
            title: track.title.clone(),
            length: track.length.clone(),
            artist: None,
            disc: track.disc,
        });
        tracks.collect()
    }

    /// How many seasons it has and how many episodes in them, the
    /// specials aside.
    pub fn season_counts(&self) -> (usize, usize) {
        let regular = self.seasons.iter().filter(|s| s.number > 0);
        let episodes = regular.clone().map(|s| s.episodes.len()).sum();
        (regular.count(), episodes)
    }

    pub fn specials(&self) -> usize {
        let specials = self.seasons.iter().find(|s| s.number == 0);
        specials.map_or(0, |s| s.episodes.len())
    }

    /// How long the tracks are together, when every length is known.
    pub fn total_length(&self) -> Option<u32> {
        let seconds = |track: &SeenTrack| {
            let length = track.length.as_deref()?;
            crate::album_match::seconds_of(length)
        };
        if self.tracks.is_empty() {
            return None;
        }
        self.tracks.iter().map(seconds).sum()
    }

    /// How many discs its tracks are on.
    pub fn disc_count(&self) -> usize {
        crate::discs::count(self.tracks.iter().map(|track| track.disc))
    }

    /// Whether it is of a song or an album.
    pub fn is_song(&self) -> bool {
        self.source.contains(":track:")
    }

    pub(crate) fn to_json(&self) -> Json {
        let text = |value: &Option<String>| value.clone().map(Json::Text);
        let number = |value: Option<u32>| value.map(|n| Json::Number(n.into()));
        let texts = |items: &[String]| {
            let list = items.iter().cloned().map(Json::Text).collect();
            (!items.is_empty()).then_some(Json::List(list))
        };
        let tracks = self.tracks.iter().map(|track| {
            object([
                ("disc", number(track.disc)),
                ("title", Some(Json::Text(track.title.clone()))),
                ("length", text(&track.length)),
                ("id", text(&track.id)),
            ])
        });
        let seasons = self.seasons.iter().map(|season| {
            let episodes = season.episodes.iter().map(|episode| {
                object([
                    ("n", number(Some(episode.number))),
                    ("title", text(&episode.title)),
                    ("aired", episode.aired.map(|d| Json::Text(d.to_string()))),
                ])
            });
            object([
                ("season", number(Some(season.number))),
                ("episodes", list(episodes.collect())),
            ])
        });
        object([
            ("source", Some(Json::Text(self.source.clone()))),
            ("title", Some(Json::Text(self.title.clone()))),
            ("creator", text(&self.creator)),
            ("released", self.released.map(|r| Json::Text(r.to_string()))),
            ("cover", text(&self.cover)),
            ("seen_on", self.seen.map(|d| Json::Text(d.to_string()))),
            ("album", text(&self.album)),
            ("length", text(&self.length)),
            ("tracks", list(tracks.collect())),
            ("seasons", list(seasons.collect())),
            ("runtime", number(self.runtime)),
            ("director", text(&self.director)),
            ("cast", texts(&self.cast)),
            ("imdb", text(&self.imdb)),
            ("mal", self.mal.map(|n| Json::Number(n.into()))),
            ("developer", text(&self.developer)),
            ("platforms", texts(&self.platforms)),
            ("pages", number(self.pages)),
            ("publisher", text(&self.publisher)),
            ("edition", text(&self.edition)),
            ("isbn", text(&self.isbn)),
        ])
    }

    /// Reads what [`Snapshot::to_json`] wrote; `None` without a source
    /// and a title. A field of another shape counts as unknown.
    pub(crate) fn from_json(json: &Json) -> Option<Snapshot> {
        let text = |json: &Json, key: &str| -> Option<String> {
            let value = json.get(key)?.as_str()?;
            (!value.is_empty()).then(|| value.to_owned())
        };
        let number = |json: &Json, key: &str| -> Option<u32> {
            json.get(key)?.as_u64().and_then(|n| u32::try_from(n).ok())
        };
        let date = |json: &Json, key: &str| text(json, key).and_then(|d| Date::parse(&d));
        let texts = |key: &str| -> Vec<String> {
            let items = json.get(key).map(Json::items).unwrap_or_default();
            items
                .iter()
                .filter_map(Json::as_str)
                .map(str::to_owned)
                .collect()
        };
        let items = |json: &Json, key: &str| -> Vec<Json> {
            json.get(key).map(Json::items).unwrap_or_default().to_vec()
        };
        let track = |json: &Json| {
            Some(SeenTrack {
                disc: number(json, "disc"),
                title: text(json, "title")?,
                length: text(json, "length"),
                id: text(json, "id"),
            })
        };
        let episode = |json: &Json| {
            Some(SeenEpisode {
                number: number(json, "n")?,
                title: text(json, "title"),
                aired: date(json, "aired"),
            })
        };
        let season = |json: &Json| {
            Some(SeenSeason {
                number: number(json, "season")?,
                episodes: items(json, "episodes").iter().filter_map(episode).collect(),
            })
        };
        Some(Snapshot {
            source: text(json, "source")?,
            title: text(json, "title")?,
            creator: text(json, "creator"),
            released: text(json, "released").and_then(|r| Released::parse(&r)),
            cover: text(json, "cover"),
            seen: date(json, "seen_on"),
            album: text(json, "album"),
            length: text(json, "length"),
            tracks: items(json, "tracks").iter().filter_map(track).collect(),
            seasons: items(json, "seasons").iter().filter_map(season).collect(),
            runtime: number(json, "runtime"),
            director: text(json, "director"),
            cast: texts("cast"),
            imdb: text(json, "imdb"),
            mal: json.get("mal").and_then(Json::as_u64),
            developer: text(json, "developer"),
            platforms: texts("platforms"),
            pages: number(json, "pages"),
            publisher: text(json, "publisher"),
            edition: text(json, "edition"),
            isbn: text(json, "isbn"),
        })
    }

    /// The same as text, for this computer's own copy and the queue.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self.to_json()).unwrap_or_default()
    }

    pub fn from_value(value: &Value) -> Option<Snapshot> {
        let json: Json = serde_json::from_value(value.clone()).ok()?;
        Snapshot::from_json(&json)
    }
}

impl SeenTrack {
    pub fn of(track: &TrackInfo) -> SeenTrack {
        SeenTrack {
            disc: track.disc,
            title: track.title.clone(),
            length: track.length.clone(),
            id: Some(track.id.clone()).filter(|id| !id.is_empty()),
        }
    }
}

/// An object of the fields there are, in the order given.
pub(crate) fn object<const N: usize>(fields: [(&str, Option<Json>); N]) -> Json {
    let known = fields
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_owned(), value?)));
    Json::Object(known.collect())
}

fn list(items: Vec<Json>) -> Option<Json> {
    (!items.is_empty()).then_some(Json::List(items))
}

/// What a type calls one of its titles in a sentence: "this album".
pub fn noun(entry: &Entry) -> &'static str {
    match (entry.media, entry.kind) {
        (MediaType::Movies, _) => "movie",
        (MediaType::Shows, _) => "show",
        (MediaType::Books, _) => "book",
        (MediaType::Games, _) => "game",
        (MediaType::Music, Some(EntryKind::Song)) => "song",
        (MediaType::Music, _) => "album",
        (MediaType::Anime, _) => "anime",
    }
}

/// The name of the source behind a lookup id, as the dialogs say it.
pub fn source_name(source: &str) -> &'static str {
    match source.split(':').next().unwrap_or_default() {
        "tmdb" => "TMDB",
        "igdb" => "IGDB",
        "anilist" => "AniList",
        "deezer" => "Deezer",
        "openlibrary" => "Open Library",
        "googlebooks" => "Google Books",
        "itunes" if source.contains(":album:") || source.contains(":track:") => "Apple Music",
        "itunes" => "Apple Books",
        _ => "The source",
    }
}

/// An album's length in minutes and seconds, over an hour too: "54:20",
/// "66:02".
pub fn minutes(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// "Dec 14", with the year when it is another one.
pub fn day(date: Date, today: Date) -> String {
    let day = format!("{} {}", &date.month_name()[..3], date.day);
    if date.year == today.year {
        day
    } else {
        format!("{day}, {}", date.year)
    }
}
