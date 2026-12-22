//! What each source says about one of its ids: the record is there, it was
//! merged into another one, or there is no such record. Everything that is
//! particular to a source is read here; anything but a clear answer (no
//! network, a timeout, a rate limit, a 5xx) is a failure, from which
//! nothing is concluded.
//!
//! - TMDB answers 404 for an id it does not have, and never redirects: a
//!   record merged into another is found by its IMDb ID.
//! - AniList has no `Media` for it, and never redirects either: a merged
//!   record is found by its MyAnimeList id.
//! - IGDB answers with an empty list, Deezer with its error 800 ("no
//!   data"), Apple with no results in either store asked.
//! - Open Library answers 404, or with a record of the type "redirect"
//!   (and where to) or "delete".
//! - Google Books answers 404.

use serde_json::Value;

use super::snapshot::{SeenEpisode, SeenSeason, SeenTrack, Snapshot};
use crate::lookup::http::{int_at, objects_at, str_at, strings_at};
use crate::lookup::text::minutes;
use crate::lookup::{Failure, FailureKind, Match, RAW_COVER, Reply, Service};
use crate::model::{Date, Entry, MediaType, Released, Season};

/// How much of the cast a snapshot keeps.
const CAST: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Alive(Box<Snapshot>),
    /// The record is another one's now: its lookup id.
    Moved(String),
    Gone,
}

/// Asks the source of `source` for its record; `entry` is the title it is
/// the link of, or would be.
pub fn check(service: &Service, source: &str, entry: &Entry) -> Reply<Verdict> {
    let Some(asked) = service.source_of(source).filter(|s| s.is_configured()) else {
        return Err(Failure::new(
            FailureKind::NotConfigured,
            "no source for this link",
        ));
    };
    let mut verdict = read(source, asked.raw_record(source))?;
    // AniList's record is one season's: the series is its chain, split as
    // the entry has it.
    if let Verdict::Alive(snapshot) = &mut verdict
        && entry.media == MediaType::Anime
        && entry.uses_seasons()
        && snapshot.seasons.is_empty()
    {
        let tmdb = entry.tmdb.as_deref();
        let from = entry.seasons_from.as_deref();
        for season in seasons_in(service, source, entry)?.unwrap_or_default() {
            let episodes = asked.season_episodes(source, season.season, tmdb, from)?;
            let episodes = episodes.unwrap_or_default().into_iter();
            snapshot.seasons.push(SeenSeason {
                number: season.season,
                episodes: episodes
                    .map(|episode| SeenEpisode {
                        number: episode.number,
                        title: episode.title,
                        aired: episode.aired,
                    })
                    .collect(),
            });
        }
    }
    Ok(verdict)
}

/// The seasons of the record `source` in the split the entry's are in, or
/// the source's own when the entry names none; `None` when the record has
/// no such split.
pub fn seasons_in(service: &Service, source: &str, entry: &Entry) -> Reply<Option<Vec<Season>>> {
    let Some(asked) = service.source_of(source) else {
        return Ok(None);
    };
    let seasons = match entry.seasons_from.as_deref() {
        Some(from) => asked.split_seasons(source, from, entry.tmdb.as_deref())?,
        None => asked.seasons(source)?,
    };
    Ok(seasons.map(|show| show.seasons))
}

/// Reads a source's answer about `source`.
pub fn read(source: &str, reply: Reply<Value>) -> Reply<Verdict> {
    let provider = Match::provider_of(source);
    let json = match reply {
        Ok(json) => json,
        Err(failure) => {
            // The sources that say it with the status alone.
            let says = matches!(provider, "tmdb" | "openlibrary" | "googlebooks");
            let gone = failure.kind == FailureKind::Other && failure.status == Some(404);
            return if says && gone {
                Ok(Verdict::Gone)
            } else {
                Err(failure)
            };
        }
    };
    let unread = || Failure::other(format!("an answer without the record {source}"));
    let snapshot = match provider {
        "tmdb" => tmdb(source, &json),
        "anilist" => match json.get("Media") {
            Some(Value::Null) => return Ok(Verdict::Gone),
            Some(media) => anilist(media),
            None => None,
        },
        "igdb" => match json.as_array().map(Vec::as_slice) {
            Some([]) => return Ok(Verdict::Gone),
            Some([game, ..]) => igdb(game),
            None => None,
        },
        "deezer" => {
            if int_at(&json["error"], "code") == Some(800) {
                return Ok(Verdict::Gone);
            }
            deezer(source, &json)
        }
        "itunes" => {
            if int_at(&json, "resultCount") == Some(0) {
                return Ok(Verdict::Gone);
            }
            apple(source, &json)
        }
        "openlibrary" => match str_at(&json["type"], "key") {
            Some("/type/redirect") => {
                let to = str_at(&json, "location");
                let to = to.and_then(|to| to.strip_prefix("/works/"));
                let to = to.ok_or_else(unread)?;
                return Ok(Verdict::Moved(format!("openlibrary:{to}")));
            }
            Some("/type/delete") => return Ok(Verdict::Gone),
            _ => open_library(source, &json),
        },
        "googlebooks" => google(source, &json),
        _ => None,
    };
    let snapshot = snapshot.ok_or_else(unread)?;
    // A source that answers an old id with the record it is part of now.
    if snapshot.source != source {
        return Ok(Verdict::Moved(snapshot.source));
    }
    Ok(Verdict::Alive(Box::new(snapshot)))
}

fn owned(json: &Value, key: &str) -> Option<String> {
    str_at(json, key).map(str::to_owned)
}

fn count(json: &Value, key: &str) -> Option<u32> {
    let count = int_at(json, key).filter(|n| *n > 0)?;
    u32::try_from(count).ok()
}

/// The names in a list of objects, one line; none for an empty list.
fn names<'a>(items: impl Iterator<Item = &'a Value>) -> Option<String> {
    let names: Vec<&str> = items.filter_map(|item| str_at(item, "name")).collect();
    (!names.is_empty()).then(|| names.join(", "))
}

fn tmdb(source: &str, json: &Value) -> Option<Snapshot> {
    let show = source.starts_with("tmdb:tv:");
    let kind = if show { "tv" } else { "movie" };
    let id = int_at(json, "id")?;
    let crew = || objects_at(&json["credits"], "crew");
    let director = names(crew().filter(|c| str_at(c, "job") == Some("Director")));
    let cast = objects_at(&json["credits"], "cast");
    let cast = cast.filter_map(|c| owned(c, "name")).take(CAST);
    let imdb = owned(json, "imdb_id").or_else(|| owned(&json["external_ids"], "imdb_id"));
    let date = if show {
        "first_air_date"
    } else {
        "release_date"
    };
    Some(Snapshot {
        creator: if show {
            names(objects_at(json, "created_by"))
        } else {
            director.clone()
        },
        released: str_at(json, date).and_then(Released::parse),
        cover: owned(json, RAW_COVER),
        seasons: objects_at(json, "seasons")
            .filter_map(|season| {
                let number = u32::try_from(int_at(season, "season_number")?).ok()?;
                let episodes = objects_at(&json[format!("season/{number}").as_str()], "episodes");
                let episodes = episodes.filter_map(|episode| {
                    let number = count(episode, "episode_number")?;
                    Some(SeenEpisode {
                        number,
                        title: owned(episode, "name").filter(|t| *t != format!("Episode {number}")),
                        aired: str_at(episode, "air_date").and_then(Date::parse),
                    })
                });
                let episodes: Vec<SeenEpisode> = episodes.collect();
                (!episodes.is_empty()).then_some(SeenSeason { number, episodes })
            })
            .collect(),
        runtime: count(json, "runtime").filter(|_| !show),
        director: director.filter(|_| !show),
        cast: if show { Vec::new() } else { cast.collect() },
        imdb,
        ..Snapshot::new(
            format!("tmdb:{kind}:{id}"),
            str_at(json, if show { "name" } else { "title" })?,
        )
    })
}

fn anilist(media: &Value) -> Option<Snapshot> {
    let titles = &media["title"];
    let title = str_at(titles, "english").or_else(|| str_at(titles, "romaji"))?;
    let date = &media["startDate"];
    let part = |key: &str| int_at(date, key).and_then(|n| u8::try_from(n).ok());
    let movie = matches!(str_at(media, "format"), Some("MOVIE" | "SPECIAL" | "MUSIC"));
    Some(Snapshot {
        creator: names(objects_at(&media["studios"], "nodes")),
        released: int_at(date, "year").and_then(|year| {
            Some(Released {
                year: u16::try_from(year).ok()?,
                month: part("month"),
                day: part("day"),
            })
        }),
        cover: owned(media, RAW_COVER),
        runtime: count(media, "duration").filter(|_| movie),
        mal: int_at(media, "idMal").and_then(|id| u64::try_from(id).ok()),
        ..Snapshot::new(format!("anilist:{}", int_at(media, "id")?), title)
    })
}

fn igdb(game: &Value) -> Option<Snapshot> {
    let companies = objects_at(game, "involved_companies");
    let developers = companies.filter(|c| c["developer"].as_bool() == Some(true));
    let developer = names(developers.map(|c| &c["company"]));
    let epoch = Date::parse("1970-01-01")?;
    let released =
        int_at(game, "first_release_date").map(|at| epoch.add_days(at.div_euclid(86_400)));
    let platforms = objects_at(game, "platforms").filter_map(|p| str_at(p, "name"));
    Some(Snapshot {
        creator: developer.clone(),
        released: released.and_then(|day| Released::parse(&day.to_string())),
        cover: owned(game, RAW_COVER),
        developer,
        // "PC (Microsoft Windows)": the note says nothing here.
        platforms: platforms
            .map(|name| name.split(" (").next().unwrap_or(name).to_owned())
            .collect(),
        ..Snapshot::new(
            format!("igdb:{}", int_at(game, "id")?),
            str_at(game, "name")?,
        )
    })
}

/// The tracks with their discs as the app counts them (`discs::told`).
fn tidy(mut tracks: Vec<SeenTrack>) -> Vec<SeenTrack> {
    let discs: Vec<Option<u32>> = tracks.iter().map(|track| track.disc).collect();
    for (track, disc) in tracks.iter_mut().zip(crate::discs::told(&discs)) {
        track.disc = disc;
    }
    tracks.sort_by_key(|track| track.disc);
    tracks
}

fn deezer(source: &str, json: &Value) -> Option<Snapshot> {
    let song = source.contains(":track:");
    let kind = if song { "track" } else { "album" };
    let length = |item: &Value| count(item, "duration").map(minutes);
    let tracks = objects_at(&json["tracks"], "data").filter_map(|track| {
        Some(SeenTrack {
            disc: count(track, "disk_number"),
            title: owned(track, "title")?,
            length: length(track),
            id: Some(format!("deezer:track:{}", int_at(track, "id")?)),
        })
    });
    Some(Snapshot {
        creator: owned(&json["artist"], "name"),
        released: str_at(json, "release_date").and_then(Released::parse),
        cover: owned(json, RAW_COVER),
        album: owned(&json["album"], "title").filter(|_| song),
        length: length(json).filter(|_| song),
        tracks: tidy(tracks.collect()),
        ..Snapshot::new(
            format!("deezer:{kind}:{}", int_at(json, "id")?),
            str_at(json, "title")?,
        )
    })
}

fn apple(source: &str, json: &Value) -> Option<Snapshot> {
    let results = || objects_at(json, "results");
    let released = |item: &Value| {
        let date = str_at(item, "releaseDate")?;
        Released::parse(date.split('T').next().unwrap_or(date))
    };
    let length = |item: &Value| {
        let millis = int_at(item, "trackTimeMillis")?;
        let seconds = u32::try_from((millis + 500) / 1000).ok()?;
        (seconds > 0).then(|| minutes(seconds))
    };
    let cover = |item: &Value| {
        let art = str_at(item, "artworkUrl100")?;
        Some(crate::lookup::books::ITunes::artwork_at(art, 600))
    };
    let named = |item: &Value, id: String, title: &str| Snapshot {
        creator: owned(item, "artistName"),
        released: released(item),
        cover: cover(item),
        ..Snapshot::new(id, title)
    };
    // "Boss Bitch - Single": the note is no part of the title.
    let plain = |title: &str| {
        let title = title.strip_suffix(" - Single").unwrap_or(title);
        title.strip_suffix(" - EP").unwrap_or(title).to_owned()
    };
    if source.contains(":album:") {
        let album = results().find(|item| str_at(item, "wrapperType") == Some("collection"))?;
        let mut songs: Vec<&Value> = results()
            .filter(|item| str_at(item, "wrapperType") == Some("track"))
            .collect();
        songs.sort_by_key(|song| (int_at(song, "discNumber"), int_at(song, "trackNumber")));
        let tracks = songs.into_iter().filter_map(|song| {
            Some(SeenTrack {
                disc: count(song, "discNumber"),
                title: owned(song, "trackName")?,
                length: length(song),
                id: Some(format!("itunes:track:{}", int_at(song, "trackId")?)),
            })
        });
        let id = format!("itunes:album:{}", int_at(album, "collectionId")?);
        return Some(Snapshot {
            tracks: tidy(tracks.collect()),
            ..named(album, id, &plain(str_at(album, "collectionName")?))
        });
    }
    let item = results().next()?;
    let id = int_at(item, "trackId")?;
    let title = str_at(item, "trackName")?;
    if source.contains(":track:") {
        return Some(Snapshot {
            album: str_at(item, "collectionName").map(plain),
            length: length(item),
            ..named(item, format!("itunes:track:{id}"), title)
        });
    }
    Some(Snapshot {
        edition: Some("Ebook".to_owned()),
        ..named(item, format!("itunes:{id}"), title)
    })
}

fn open_library(source: &str, json: &Value) -> Option<Snapshot> {
    // The edition that says the most stands for the work.
    let said = |edition: &&Value| {
        let keys = [
            "number_of_pages",
            "publishers",
            "physical_format",
            "isbn_13",
        ];
        keys.iter()
            .filter(|key| edition.get(**key).is_some())
            .count()
    };
    let edition =
        objects_at(json, "editions").fold(None, |best: Option<&Value>, edition| match best {
            Some(best) if said(&best) >= said(&edition) => Some(best),
            _ => Some(edition),
        });
    let first = |key: &str| {
        let listed = strings_at(edition?, key).next()?;
        Some(listed.to_owned())
    };
    let named = edition.and_then(|e| owned(e, "edition_name").or(owned(e, "physical_format")));
    let key = str_at(json, "key").and_then(|key| key.strip_prefix("/works/"));
    Some(Snapshot {
        creator: owned(json, "creator"),
        released: str_at(json, "released").and_then(Released::parse),
        cover: owned(json, RAW_COVER),
        pages: edition.and_then(|e| count(e, "number_of_pages")),
        publisher: first("publishers"),
        edition: named,
        isbn: first("isbn_13").or_else(|| first("isbn_10")),
        ..Snapshot::new(
            key.map_or(source.to_owned(), |key| format!("openlibrary:{key}")),
            str_at(json, "title")?,
        )
    })
}

fn google(source: &str, json: &Value) -> Option<Snapshot> {
    let info = &json["volumeInfo"];
    let mut isbns: Vec<(&str, &str)> = objects_at(info, "industryIdentifiers")
        .filter_map(|id| Some((str_at(id, "type")?, str_at(id, "identifier")?)))
        .filter(|(kind, _)| kind.starts_with("ISBN"))
        .collect();
    isbns.sort_by_key(|(kind, _)| *kind != "ISBN_13");
    let authors: Vec<&str> = strings_at(info, "authors").collect();
    Some(Snapshot {
        creator: (!authors.is_empty()).then(|| authors.join(", ")),
        released: str_at(info, "publishedDate").and_then(Released::parse),
        cover: str_at(&info["imageLinks"], "thumbnail")
            .map(|url| url.replace("http://", "https://")),
        pages: count(info, "pageCount"),
        publisher: owned(info, "publisher"),
        isbn: isbns.first().map(|(_, isbn)| (*isbn).to_owned()),
        ..Snapshot::new(
            owned(json, "id").map_or(source.to_owned(), |id| format!("googlebooks:{id}")),
            str_at(info, "title")?,
        )
    })
}

/// The lookup ids in an answer to [`crate::lookup::Source::raw_by`].
pub fn ids_in(json: &Value, media: MediaType) -> Vec<String> {
    let of = |key: &str, id: &str| -> Vec<String> {
        let found = objects_at(json, key).filter_map(|item| int_at(item, "id"));
        found.map(|n| format!("{id}{n}")).collect()
    };
    match media {
        MediaType::Movies => of("movie_results", "tmdb:movie:"),
        MediaType::Shows => of("tv_results", "tmdb:tv:"),
        MediaType::Anime => {
            let found = objects_at(&json["Page"], "media").filter_map(|item| int_at(item, "id"));
            found.map(|n| format!("anilist:{n}")).collect()
        }
        _ => Vec::new(),
    }
}
