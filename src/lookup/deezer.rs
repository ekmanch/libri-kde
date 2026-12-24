//! Albums, songs, track lists, covers and artist photos from Deezer's
//! public API (`deezer_source.dart`). No key. Ids are "deezer:album:302127"
//! and "deezer:track:3135556"; a song match also carries its album's id.
//! The search has no release date or genres, so `details` fetches the
//! album when a match is picked. Deezer answers errors as 200 with an
//! `error` object, which `data` turns into failures.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;

use super::http::{self, Http, int_at, objects_at, str_at};
use super::text::{minutes, pick_by_title_and_year, same_title};
use super::{
    ArtistHit, CreatorMatch, Failure, FailureKind, FollowKind, Hits, MATCHING_ARTISTS, Match,
    MusicList, MusicPage, MusicRequest, MusicScope, Record, Reply, Source, TrackInfo,
    is_recent_or_ahead, songs,
};
use crate::model::{Date, EntryKind, MediaType, Released};

const API: &str = "https://api.deezer.com";

/// Names that are not an artist.
pub const NO_PHOTO: [&str; 2] = ["various artists", "unknown artist"];

pub struct Deezer {
    http: Http,
    /// The album records asked this session, by Deezer's id: a search
    /// row's year and a pick's details read the same record.
    albums: Mutex<HashMap<String, Value>>,
    /// An artist's albums, newest first, by Deezer's id: paged through
    /// without asking again.
    discographies: Mutex<HashMap<String, Vec<Value>>>,
}

/// How many album records are kept before the cache starts over.
const ALBUM_CACHE: usize = 500;
/// How many artists a search asks for, to pick the known ones from.
const ARTIST_HITS: &str = "25";
/// An artist this far below the best known match is left out (a
/// hundredth of its fans).
const ARTIST_FAN_SHARE: i64 = 100;
/// How many albums a page of song hits asks for the copies of its songs
/// that the search left out.
const HIDDEN_ALBUMS: usize = 6;
/// How many albums a song search asks the album search for, to look for
/// those copies on.
const NAMED_ALBUMS: &str = "10";
/// How many albums one page of a title's search holds, and how many pages
/// of it are read for a compilation (`albums_titled`).
const TITLED_PAGE: &str = "100";
const TITLED_PAGES: usize = 3;
/// How many songs one title-and-artist search is asked for.
const FIELD_HITS: &str = "10";

impl Deezer {
    pub fn new() -> Deezer {
        Deezer {
            http: Http::new(Duration::from_millis(120)),
            albums: Mutex::new(HashMap::new()),
            discographies: Mutex::new(HashMap::new()),
        }
    }

    /// A GET that reads Deezer's answer: a failure for its `error` object
    /// (quota is rate limited, "no data" is `None`), else the JSON.
    fn data(&self, path: &str, query: &[(&str, &str)]) -> Reply<Option<Value>> {
        let url = http::url(&format!("{API}{path}"), query);
        // Deezer names genres in the language of the caller's country
        // ("Alternativmusik" from Sweden) unless told which one to use.
        let response = self.http.get(
            &url,
            &[("Accept", "application/json"), ("Accept-Language", "en")],
        )?;
        self.http.check(&response, &[200])?;
        let json = response.object()?;
        if let Some(error) = json.get("error").filter(|e| e.is_object()) {
            let code = int_at(error, "code");
            if code == Some(800) {
                return Ok(None);
            }
            return Err(Failure {
                kind: if code == Some(4) {
                    FailureKind::RateLimited
                } else {
                    FailureKind::Other
                },
                status: Some(response.status),
                message: str_at(error, "message")
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("Deezer error {}", code.unwrap_or_default())),
            });
        }
        Ok(Some(json))
    }

    fn list(&self, path: &str, query: &[(&str, &str)]) -> Reply<Vec<Value>> {
        Ok(self
            .data(path, query)?
            .map(|json| objects_at(&json, "data").cloned().collect())
            .unwrap_or_default())
    }

    fn artist_name(item: &Value) -> Option<String> {
        str_at(&item["artist"], "name").map(str::to_owned)
    }

    /// An album's cover at `size`. Deezer leaves the cover fields of an
    /// album that is not out yet empty while its art is there already,
    /// under the image id (`md5_image`) the fields are made of; the URL is
    /// then built as Deezer builds it.
    fn cover(album: &Value, size: Size) -> Option<String> {
        let (field, side) = match size {
            Size::Medium => ("cover_medium", 250),
            Size::Big => ("cover_big", 500),
        };
        if let Some(url) = str_at(album, field).filter(|url| !url.is_empty()) {
            return Some(url.to_owned());
        }
        let image = str_at(album, "md5_image").filter(|id| !id.is_empty())?;
        Some(format!(
            "https://cdn-images.dzcdn.net/images/cover/{image}/{side}x{side}-000000-80-0-0.jpg"
        ))
    }

    fn album(item: &Value) -> Option<Match> {
        let id = int_at(item, "id")?;
        let title = str_at(item, "title")?;
        Some(Match {
            creator: Deezer::artist_name(item),
            kind: Some(EntryKind::Album),
            record: Deezer::record(item),
            cover_url: Deezer::cover(item, Size::Medium),
            large_cover_url: Deezer::cover(item, Size::Big),
            ..Match::new(MediaType::Music, title, format!("deezer:album:{id}"))
        })
    }

    /// What Deezer calls an album, where its record says; a search's
    /// song hit does not.
    fn record(album: &Value) -> Option<Record> {
        match str_at(album, "record_type")? {
            "album" => Some(Record::Album),
            "single" => Some(Record::Single),
            "ep" => Some(Record::Ep),
            "compile" => Some(Record::Compilation),
            _ => None,
        }
    }

    fn duration(track: &Value) -> Option<u32> {
        int_at(track, "duration")
            .and_then(|seconds| u32::try_from(seconds).ok())
            .filter(|seconds| *seconds > 0)
    }

    fn track(item: &Value) -> Option<Match> {
        let id = int_at(item, "id")?;
        let title = str_at(item, "title")?;
        let album = &item["album"];
        Some(Match {
            creator: Deezer::artist_name(item),
            kind: Some(EntryKind::Song),
            album: str_at(album, "title").map(str::to_owned),
            album_source: int_at(album, "id").map(|id| format!("deezer:album:{id}")),
            released: Deezer::released(album),
            record: Deezer::record(album),
            duration: Deezer::duration(item),
            cover_url: Deezer::cover(album, Size::Medium),
            large_cover_url: Deezer::cover(album, Size::Big),
            ..Match::new(MediaType::Music, title, format!("deezer:track:{id}"))
        })
    }

    /// ("album", "302127") from "deezer:album:302127".
    fn parse(source: &str) -> Reply<(&str, &str)> {
        let parts: Vec<&str> = source.split(':').collect();
        match parts.as_slice() {
            ["deezer", kind @ ("album" | "track"), id] if id.parse::<u64>().is_ok() => {
                Ok((kind, id))
            }
            _ => Err(Failure::other(format!("not a Deezer id: {source}"))),
        }
    }

    /// The album record for an album or a track id.
    fn album_of(&self, source: &str) -> Reply<Option<Value>> {
        let (kind, id) = Deezer::parse(source)?;
        if kind == "album" {
            return self.album_record(id);
        }
        let Some(track) = self.data(&format!("/track/{id}"), &[])? else {
            return Ok(None);
        };
        match int_at(&track["album"], "id") {
            Some(album_id) => self.album_record(&album_id.to_string()),
            None => Ok(None),
        }
    }

    /// The album with Deezer's id `id`, asked once a session.
    fn album_record(&self, id: &str) -> Reply<Option<Value>> {
        if let Some(album) = self
            .albums
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
        {
            return Ok(Some(album.clone()));
        }
        let album = self.data(&format!("/album/{id}"), &[])?;
        if let Some(album) = &album {
            let mut albums = self.albums.lock().unwrap_or_else(|e| e.into_inner());
            if albums.len() >= ALBUM_CACHE {
                albums.clear();
            }
            albums.insert(id.to_owned(), album.clone());
        }
        Ok(album)
    }

    /// A page of one of Deezer's lists: its items, its `total` and
    /// whether a `next` page follows. A page may hold fewer items than
    /// asked (Deezer drops what is not available) and the next still
    /// starts a whole page on.
    fn page(&self, path: &str, query: &[(&str, &str)]) -> Reply<(Vec<Value>, Option<usize>, bool)> {
        Ok(self
            .data(path, query)?
            .map(|json| {
                let items = objects_at(&json, "data").cloned().collect();
                let total = int_at(&json, "total").and_then(|t| usize::try_from(t).ok());
                (items, total, str_at(&json, "next").is_some())
            })
            .unwrap_or_default())
    }

    /// Up to three artists for a search: those named as the search is
    /// first, then the best known. Deezer ranks a search's artists poorly
    /// ("Ghost & Gale" before Ghost) and loosely (Pink Floyd for
    /// "pinback"), so the hits go by their fans, and one with a hundredth
    /// of the best's fans or fewer is left out. An artist with the
    /// search's own name is measured against its namesakes only, so a
    /// far better known near-miss never hides it.
    fn matching_artists(&self, query: &str) -> Reply<Vec<ArtistHit>> {
        let hits = self.list("/search/artist", &[("q", query), ("limit", ARTIST_HITS)])?;
        Ok(Deezer::best_artists(&hits, query))
    }

    fn best_artists(hits: &[Value], query: &str) -> Vec<ArtistHit> {
        let mut hits: Vec<(bool, i64, &Value)> = hits
            .iter()
            .map(|hit| {
                let named = str_at(hit, "name").is_some_and(|name| same_title(name, query));
                (named, int_at(hit, "nb_fan").unwrap_or_default(), hit)
            })
            .collect();
        // Stable, so equal fans keep Deezer's order.
        hits.sort_by_key(|(named, fans, _)| (!*named, std::cmp::Reverse(*fans)));
        let best_of = |named: bool| {
            hits.iter()
                .filter(|(n, ..)| !named || *n)
                .map(|(_, fans, _)| *fans)
                .max()
                .unwrap_or(0)
        };
        let (best_named, best) = (best_of(true), best_of(false));
        hits.iter()
            .filter(|(named, fans, _)| {
                *fans * ARTIST_FAN_SHARE > if *named { best_named } else { best }
            })
            .filter_map(|(_, _, hit)| {
                let name = str_at(hit, "name")?;
                if NO_PHOTO.contains(&name.trim().to_lowercase().as_str()) {
                    return None;
                }
                Some(ArtistHit {
                    source: format!("deezer:artist:{}", int_at(hit, "id")?),
                    name: name.to_owned(),
                    picture_url: str_at(hit, "picture_medium").map(str::to_owned),
                    albums: int_at(hit, "nb_album").and_then(|n| u32::try_from(n).ok()),
                })
            })
            .take(MATCHING_ARTISTS)
            .collect()
    }

    /// Every album, EP and single of the artist with Deezer's id `id`,
    /// newest first (Deezer lists the albums, then the EPs, then the
    /// singles, each newest first); asked once a session.
    fn discography(&self, id: &str) -> Reply<Vec<Value>> {
        if let Some(albums) = self
            .discographies
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
        {
            return Ok(albums.clone());
        }
        let mut albums = self.list(&format!("/artist/{id}/albums"), &[("limit", "1000")])?;
        Deezer::newest_first(&mut albums);
        self.discographies
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.to_owned(), albums.clone());
        Ok(albums)
    }

    /// Newest first by the release date; undated last, in Deezer's order.
    fn newest_first(albums: &mut [Value]) {
        albums.sort_by_key(|album| {
            std::cmp::Reverse(Deezer::released(album).map(Released::available_from))
        });
    }

    /// An album of an artist's list, which names no artist: `artist`'s.
    fn artist_album(item: &Value, artist: &str) -> Option<Match> {
        let mut album = Deezer::album(item)?;
        album.creator = Some(artist.to_owned());
        album.released = Deezer::released(item);
        Some(album)
    }

    /// The artist's songs from their albums, newest album first, from the
    /// album at `cursor` until `limit` songs are found; songs by others
    /// on the artist's records (a soundtrack's) are left out.
    fn artist_songs(
        &self,
        artist_id: &str,
        artist: &str,
        cursor: usize,
        limit: usize,
    ) -> Reply<MusicPage> {
        let albums = self.discography(artist_id)?;
        let mut page = MusicPage::default();
        let mut at = cursor;
        while at < albums.len() && page.matches.len() < limit {
            let album = &albums[at];
            at += 1;
            let Some(album_id) = int_at(album, "id") else {
                continue;
            };
            let tracks = self.list(&format!("/album/{album_id}/tracks"), &[("limit", "200")])?;
            for item in &tracks {
                if int_at(&item["artist"], "id")
                    .map(|id| id.to_string())
                    .as_deref()
                    != Some(artist_id)
                {
                    continue;
                }
                let (Some(id), Some(title)) = (int_at(item, "id"), str_at(item, "title")) else {
                    continue;
                };
                page.matches.push(Match {
                    creator: Some(artist.to_owned()),
                    kind: Some(EntryKind::Song),
                    album: str_at(album, "title").map(str::to_owned),
                    album_source: Some(format!("deezer:album:{album_id}")),
                    released: Deezer::released(album),
                    record: Deezer::record(album),
                    duration: Deezer::duration(item),
                    cover_url: Deezer::cover(album, Size::Medium),
                    large_cover_url: Deezer::cover(album, Size::Big),
                    ..Match::new(MediaType::Music, title, format!("deezer:track:{id}"))
                });
            }
        }
        page.next = (at < albums.len()).then_some(at);
        Ok(page)
    }

    /// The albums that may hold a copy of a song hit that the search left
    /// out, as Deezer describes them (id, title, covers). Deezer's search
    /// lists a recording once: a song out as a single and on its album,
    /// or on an album and a compilation (one ISRC), comes from one of
    /// them only. An album is worth asking when its artist has a hit on
    /// another record: the albums of the hits themselves, then `named`,
    /// the albums Deezer's album search finds for the same words, which
    /// is how a record with no hit of its own on the page is found
    /// ("tainted love marilyn manson" names the best-of beside the studio
    /// album the one hit is on). The records that are more than a single
    /// come first, in that order, since only so many are asked: an
    /// artist's page of hits is mostly singles, which hold no other hit's
    /// copy.
    fn albums_to_ask(hits: &[Value], named: &[Value]) -> Vec<Value> {
        // A hit's artist, its record, and whether the record is named
        // after the song (a single, as far as a hit can tell).
        let records: Vec<(i64, i64, bool)> = hits
            .iter()
            .filter_map(|hit| {
                let album = &hit["album"];
                let named_after = match (str_at(hit, "title"), str_at(album, "title")) {
                    (Some(song), Some(record)) => song.to_lowercase() == record.to_lowercase(),
                    _ => false,
                };
                Some((
                    int_at(&hit["artist"], "id")?,
                    int_at(album, "id")?,
                    named_after,
                ))
            })
            .collect();
        // The album search says what a record is; a hit does not.
        let is_single = |id: i64| {
            let found = named.iter().find(|album| int_at(album, "id") == Some(id));
            match found.and_then(|album| str_at(album, "record_type")) {
                Some(record_type) => record_type == "single",
                None => records
                    .iter()
                    .filter(|(_, album, _)| *album == id)
                    .all(|(_, _, named_after)| *named_after),
            }
        };
        let of_hits = hits
            .iter()
            .map(|hit| (int_at(&hit["artist"], "id"), &hit["album"]));
        let of_search = named
            .iter()
            .map(|album| (int_at(&album["artist"], "id"), album));
        let mut albums: Vec<(i64, &Value)> = Vec::new();
        for (artist, album) in of_hits.chain(of_search) {
            let (Some(artist), Some(id)) = (artist, int_at(album, "id")) else {
                continue;
            };
            let elsewhere = records.iter().any(|(a, b, _)| *a == artist && *b != id);
            if elsewhere && !albums.iter().any(|(listed, _)| *listed == id) {
                albums.push((id, album));
            }
        }
        // Stable: the singles keep their order after the rest.
        albums.sort_by_key(|(id, _)| is_single(*id));
        albums.truncate(HIDDEN_ALBUMS);
        albums.into_iter().map(|(_, album)| album.clone()).collect()
    }

    /// A page of song hits as matches, each followed by the copies of the
    /// same recording (the same ISRC) on the other albums in `lists`
    /// (an album as Deezer describes it, and its tracks) that the search
    /// did not show.
    fn songs_with_copies(hits: &[Value], lists: &[(Value, Vec<Value>)]) -> Vec<Match> {
        let mut listed: HashSet<i64> = hits.iter().filter_map(|hit| int_at(hit, "id")).collect();
        let mut matches = Vec::new();
        for hit in hits {
            let Some(found) = Deezer::track(hit) else {
                continue;
            };
            matches.push(found);
            let Some(isrc) = str_at(hit, "isrc").filter(|isrc| !isrc.is_empty()) else {
                continue;
            };
            let own = int_at(&hit["album"], "id");
            for (album, tracks) in lists {
                if int_at(album, "id") == own {
                    continue;
                }
                for track in tracks {
                    if str_at(track, "isrc") != Some(isrc) {
                        continue;
                    }
                    let Some(id) = int_at(track, "id") else {
                        continue;
                    };
                    if !listed.insert(id) {
                        continue;
                    }
                    // An album's track list names no album.
                    let mut copy = track.clone();
                    copy["album"] = album.clone();
                    matches.extend(Deezer::track(&copy));
                }
            }
        }
        matches
    }

    /// A page of the song hits for `query` with the copies the search
    /// left out. The album search or a track list that does not come
    /// only leaves its copies out.
    fn songs(&self, hits: &[Value], query: &str) -> Vec<Match> {
        let named = self
            .list("/search/album", &[("q", query), ("limit", NAMED_ALBUMS)])
            .unwrap_or_default();
        let lists: Vec<(Value, Vec<Value>)> = Deezer::albums_to_ask(hits, &named)
            .into_iter()
            .filter_map(|album| {
                let id = int_at(&album, "id")?;
                let tracks = self.list(&format!("/album/{id}/tracks"), &[("limit", "200")]);
                Some((album, tracks.ok()?))
            })
            .collect();
        Deezer::songs_with_copies(hits, &lists)
    }

    fn released(album: &Value) -> Option<Released> {
        str_at(album, "release_date").and_then(Released::parse)
    }

    /// Deezer's own query syntax for a song by an artist.
    fn track_query(title: &str, artist: &str) -> String {
        format!("track:\"{title}\" artist:\"{artist}\"")
    }

    /// The same with the title as plain words. Deezer answers this from
    /// another index than the plain search and the strict one: it finds
    /// The Hills on Beauty Behind The Madness for "the hills weeknd",
    /// which the plain search lists from The Highlights alone and the
    /// strict one not at all (2026-12-21). It answers the same however
    /// the words are split, so one split is asked.
    fn loose_query(title: &str, artist: &str) -> String {
        format!("{title} artist:\"{artist}\"")
    }

    /// The song hits of the plain search with those of the
    /// title-and-artist searches for the same words (`songs::field_splits`:
    /// the loose form once, the strict form for every split) that it did
    /// not list, and the ids of all the latter. A field search that does
    /// not come only leaves its hits out.
    fn with_field_hits(&self, mut hits: Vec<Value>, query: &str) -> (Vec<Value>, HashSet<i64>) {
        let mut found: HashSet<i64> = HashSet::new();
        let splits = songs::field_splits(query);
        let loose = splits
            .first()
            .map(|(title, artist)| Deezer::loose_query(title, artist));
        let strict = splits
            .iter()
            .map(|(title, artist)| Deezer::track_query(title, artist));
        for asked in loose.into_iter().chain(strict) {
            let Ok(more) = self.list("/search/track", &[("q", &asked), ("limit", FIELD_HITS)])
            else {
                continue;
            };
            for hit in more {
                let Some(id) = int_at(&hit, "id") else {
                    continue;
                };
                found.insert(id);
                if !hits.iter().any(|h| int_at(h, "id") == Some(id)) {
                    hits.push(hit);
                }
            }
        }
        (hits, found)
    }

    /// The matches of song hits, those of `found` and their copies on
    /// other albums marked as the title-and-artist search's.
    fn mark_field_hits(found: &HashSet<i64>, matches: &mut [Match]) {
        if found.is_empty() {
            return;
        }
        let ids: HashSet<String> = found
            .iter()
            .map(|id| format!("deezer:track:{id}"))
            .collect();
        let keys: HashSet<String> = matches
            .iter()
            .filter(|m| ids.contains(&m.source))
            .map(songs::key)
            .collect();
        for found in matches.iter_mut() {
            found.field_hit = keys.contains(&songs::key(found));
        }
    }

    /// Deezer's own query syntax, for an album by a known artist.
    fn album_query(title: &str, artist: Option<&str>) -> String {
        match artist.filter(|a| !a.is_empty()) {
            Some(artist) => format!("artist:\"{artist}\" album:\"{title}\""),
            None => format!("album:\"{title}\""),
        }
    }
}

impl Default for Deezer {
    fn default() -> Self {
        Deezer::new()
    }
}

impl Source for Deezer {
    fn id(&self) -> &'static str {
        "deezer"
    }

    fn name(&self) -> &'static str {
        "Deezer"
    }

    fn types(&self) -> &'static [MediaType] {
        &[MediaType::Music]
    }

    fn is_music(&self) -> bool {
        true
    }

    fn search(&self, query: &str, _media: MediaType, limit: usize) -> Reply<Hits> {
        let each = limit.div_ceil(2).to_string();
        let albums = self.list("/search/album", &[("q", query), ("limit", &each)])?;
        let tracks = self.list("/search/track", &[("q", query), ("limit", &each)])?;
        Ok(Hits::of(
            albums
                .iter()
                .filter_map(Deezer::album)
                .chain(tracks.iter().filter_map(Deezer::track))
                .collect(),
        ))
    }

    /// The plain album before a remaster or a deluxe edition of it; the
    /// artist must agree when one is known.
    fn match_title(
        &self,
        title: &str,
        _media: MediaType,
        _year: Option<u16>,
        creator: Option<&str>,
    ) -> Reply<Option<Match>> {
        let query = Deezer::album_query(title, creator);
        let hits: Vec<Match> = self
            .list("/search/album", &[("q", &query), ("limit", "10")])?
            .iter()
            .filter_map(Deezer::album)
            .filter(|hit| match creator.filter(|c| !c.is_empty()) {
                Some(creator) => hit
                    .creator
                    .as_deref()
                    .is_some_and(|c| same_title(c, creator)),
                None => true,
            })
            .collect();
        Ok(
            pick_by_title_and_year(&hits, title, None, |m| &m.title, |_| None)
                .map(|i| hits[i].clone()),
        )
    }

    fn details(&self, found: &Match) -> Reply<Match> {
        let Some(album) = self.album_of(&found.source)? else {
            return Ok(found.clone());
        };
        let mut full = found.clone();
        full.released = Deezer::released(&album).or(found.released);
        full.tags = objects_at(&album["genres"], "data")
            .filter_map(|g| str_at(g, "name"))
            .map(str::to_owned)
            .collect();
        if let Some(cover) = Deezer::cover(&album, Size::Medium) {
            full.cover_url = Some(cover);
        }
        if let Some(cover) = Deezer::cover(&album, Size::Big) {
            full.large_cover_url = Some(cover);
        }
        Ok(full)
    }

    fn cover_url(&self, source: &str, _media: MediaType) -> Reply<Option<String>> {
        Ok(self
            .album_of(source)?
            .and_then(|album| Deezer::cover(&album, Size::Big)))
    }

    /// The album with its tracks, or the song; Deezer's own "no data"
    /// for an id it does not have.
    fn raw_record(&self, source: &str) -> Reply<Value> {
        let (kind, id) = Deezer::parse(source)?;
        let Some(mut json) = self.data(&format!("/{kind}/{id}"), &[])? else {
            return Ok(serde_json::json!({"error": {"code": 800}}));
        };
        let album = if kind == "album" {
            &json
        } else {
            &json["album"]
        };
        if let Some(cover) = Deezer::cover(album, Size::Big) {
            json[super::RAW_COVER] = cover.into();
        }
        // The album's own copy of its tracks leaves the discs out, which
        // its track list has.
        if kind == "album" && objects_at(&json["tracks"], "data").next().is_some() {
            let tracks = self.list(&format!("/album/{id}/tracks"), &[("limit", "200")])?;
            if !tracks.is_empty() {
                json["tracks"]["data"] = Value::Array(tracks);
            }
        }
        Ok(json)
    }

    fn album_tracks(&self, album_source: &str) -> Reply<Vec<TrackInfo>> {
        let (kind, id) = Deezer::parse(album_source)?;
        if kind != "album" {
            return Err(Failure::other(format!("not an album id: {album_source}")));
        }
        let items = self.list(&format!("/album/{id}/tracks"), &[("limit", "200")])?;
        let tracks = items.iter().filter_map(|item| {
            Some(TrackInfo {
                id: format!("deezer:track:{}", int_at(item, "id")?),
                title: str_at(item, "title")?.to_owned(),
                length: Deezer::duration(item).map(minutes),
                artist: Deezer::artist_name(item),
                disc: int_at(item, "disk_number").and_then(|n| u32::try_from(n).ok()),
            })
        });
        Ok(crate::discs::tidy(tracks.collect()))
    }

    /// Deezer's own album query is strict and finds few of the copies of a
    /// compilation, or an accent typed as a plain letter not at all, so
    /// the plain search is read too; a compilation's title brings hundreds
    /// of others, so a few pages of it.
    fn albums_titled(&self, title: &str, artist: Option<&str>) -> Reply<Vec<(Match, Option<u32>)>> {
        let count = |item: &Value| int_at(item, "nb_tracks").and_then(|n| u32::try_from(n).ok());
        let mut hits = self.list(
            "/search/album",
            &[
                ("q", &Deezer::album_query(title, artist)),
                ("limit", TITLED_PAGE),
            ],
        )?;
        let (plain, pages) = match artist {
            Some(artist) => (format!("{artist} {title}"), 1),
            None => (title.to_owned(), TITLED_PAGES),
        };
        let size: usize = TITLED_PAGE.parse().unwrap_or(100);
        for page in 0..pages {
            let index = (page * size).to_string();
            let query = [
                ("q", plain.as_str()),
                ("index", index.as_str()),
                ("limit", TITLED_PAGE),
            ];
            let (items, _, more) = self.page("/search/album", &query)?;
            hits.extend(items);
            if !more {
                break;
            }
        }
        Ok(hits
            .iter()
            .filter_map(|item| Some((Deezer::album(item)?, count(item))))
            .collect())
    }

    fn music_page(&self, request: &MusicRequest, limit: usize) -> Reply<MusicPage> {
        let cursor = request.cursor;
        match &request.list {
            MusicList::Search(query) => {
                let path = match request.scope {
                    MusicScope::Albums => "/search/album",
                    MusicScope::Songs => "/search/track",
                };
                let (index, count) = (cursor.to_string(), limit.to_string());
                let (items, total, more) =
                    self.page(path, &[("q", query), ("index", &index), ("limit", &count)])?;
                let matches = match request.scope {
                    MusicScope::Albums => items.iter().filter_map(Deezer::album).collect(),
                    MusicScope::Songs if cursor == 0 => {
                        let (items, found) = self.with_field_hits(items, query);
                        let mut matches = self.songs(&items, query);
                        Deezer::mark_field_hits(&found, &mut matches);
                        matches
                    }
                    MusicScope::Songs => self.songs(&items, query),
                };
                let artists = if cursor == 0 {
                    self.matching_artists(query)?
                } else {
                    Vec::new()
                };
                Ok(MusicPage {
                    matches,
                    total,
                    next: more.then_some(cursor + limit),
                    artists,
                })
            }
            MusicList::Artist { source, name } => {
                let Some(id) = source.strip_prefix("deezer:artist:") else {
                    return Err(Failure::other(format!("not a Deezer artist id: {source}")));
                };
                match request.scope {
                    MusicScope::Albums => {
                        let albums = self.discography(id)?;
                        let end = (cursor + limit).min(albums.len());
                        Ok(MusicPage {
                            matches: albums
                                .get(cursor..end)
                                .unwrap_or_default()
                                .iter()
                                .filter_map(|item| Deezer::artist_album(item, name))
                                .collect(),
                            total: Some(albums.len()),
                            next: (end < albums.len()).then_some(end),
                            artists: Vec::new(),
                        })
                    }
                    MusicScope::Songs => self.artist_songs(id, name, cursor, limit),
                }
            }
        }
    }

    fn album_record(&self, album_source: &str) -> Reply<Option<Record>> {
        Ok(self
            .album_of(album_source)?
            .and_then(|album| Deezer::record(&album)))
    }

    fn album_released(&self, album_source: &str) -> Reply<Option<Released>> {
        Ok(self
            .album_of(album_source)?
            .as_ref()
            .and_then(Deezer::released))
    }

    fn artist_photo_url(&self, name: &str) -> Reply<Option<String>> {
        Ok(self
            .artist(name)?
            .and_then(|hit| str_at(&hit, "picture_big").map(str::to_owned)))
    }

    fn creator_kinds(&self) -> &'static [FollowKind] {
        &[FollowKind::Artists]
    }

    /// The artist named exactly `name`, else the first hit.
    fn find_creator(&self, _kind: FollowKind, name: &str) -> Reply<Option<CreatorMatch>> {
        let hits = self.list("/search/artist", &[("q", name), ("limit", "5")])?;
        let found = hits
            .iter()
            .find(|hit| str_at(hit, "name").is_some_and(|n| n.eq_ignore_ascii_case(name)))
            .or(hits.first());
        Ok(found
            .and_then(|hit| int_at(hit, "id"))
            .map(|id| CreatorMatch {
                provider_id: format!("deezer:artist:{id}"),
                inactive: None,
            }))
    }

    /// The artist's albums and EPs (`/artist/{id}/albums`), singles and
    /// compilations left out, each dated as Deezer lists it, soonest
    /// first. One request: the name comes from the check.
    fn creator_releases(
        &self,
        provider_id: &str,
        _kind: FollowKind,
        today: Date,
    ) -> Reply<Vec<Match>> {
        let Some(id) = provider_id.strip_prefix("deezer:artist:") else {
            return Err(Failure::other(format!(
                "not a Deezer artist id: {provider_id}"
            )));
        };
        let albums = self.list(&format!("/artist/{id}/albums"), &[("limit", "50")])?;
        let mut found: Vec<Match> = albums
            .iter()
            .filter(|item| matches!(str_at(item, "record_type"), Some("album" | "ep")))
            .filter_map(|item| {
                let released = Deezer::released(item)?;
                if !is_recent_or_ahead(Some(released), today, super::RECENT_DAYS) {
                    return None;
                }
                let mut album = Deezer::album(item)?;
                album.released = Some(released);
                Some(album)
            })
            .collect();
        found.sort_by_key(|m| m.released.map(Released::available_from));
        Ok(found)
    }
}

impl Deezer {
    /// Deezer's record of the artist called exactly `name` (case aside);
    /// none for "Various Artists" and "Unknown artist".
    fn artist(&self, name: &str) -> Reply<Option<Value>> {
        if NO_PHOTO.contains(&name.trim().to_lowercase().as_str()) {
            return Ok(None);
        }
        let hits = self.list("/search/artist", &[("q", name), ("limit", "5")])?;
        Ok(hits
            .into_iter()
            .find(|hit| str_at(hit, "name").is_some_and(|n| same_title(n, name))))
    }
}

/// The two sizes of an album cover the lookups keep (`cover_medium`,
/// `cover_big`).
#[derive(Clone, Copy)]
enum Size {
    Medium,
    Big,
}

/// The album cover size the cover viewer asks for (Deezer's `cover_xl`).
const VIEWER_COVER: u32 = 1000;

impl Deezer {
    /// The same cover at `cover_xl`'s size, when `url` is a smaller Deezer
    /// image ("…/500x500-000000-80-0-0.jpg").
    pub fn viewer_urls(url: &str) -> Option<Vec<String>> {
        let (head, file) = url.rsplit_once('/')?;
        let host = url.split('/').nth(2)?;
        if !host.ends_with(".dzcdn.net") {
            return None;
        }
        let (size, tail) = file.split_once('-')?;
        let (w, h) = size.split_once('x')?;
        let (w, _): (u32, u32) = (w.parse().ok()?, h.parse().ok()?);
        Some(if w < VIEWER_COVER {
            vec![format!("{head}/{VIEWER_COVER}x{VIEWER_COVER}-{tail}")]
        } else {
            Vec::new()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ids of the albums asked for a page of hits.
    fn asked(hits: &[Value], named: &[Value]) -> Vec<i64> {
        Deezer::albums_to_ask(hits, named)
            .iter()
            .filter_map(|album| int_at(album, "id"))
            .collect()
    }

    #[test]
    fn albums_and_tracks_become_matches() {
        let album: Value = serde_json::from_str(
            r#"{"id": 302127, "title": "Mezzanine", "artist": {"name": "Massive Attack"},
                "cover_medium": "m.jpg", "cover_big": "b.jpg"}"#,
        )
        .unwrap();
        let found = Deezer::album(&album).unwrap();
        assert_eq!(found.source, "deezer:album:302127");
        assert_eq!(found.kind, Some(EntryKind::Album));
        assert_eq!(found.cache_cover_url(), Some("b.jpg"));
        // An album not out yet: no cover fields, the art under its id.
        let coming: Value = serde_json::from_str(
            r#"{"id": 7, "title": "Poison Pop", "cover": "", "cover_medium": null,
                "cover_big": null, "md5_image": "08a9"}"#,
        )
        .unwrap();
        assert_eq!(
            Deezer::album(&coming).unwrap().cache_cover_url(),
            Some("https://cdn-images.dzcdn.net/images/cover/08a9/500x500-000000-80-0-0.jpg")
        );
        let bare: Value =
            serde_json::from_str(r#"{"id": 8, "title": "Bare", "md5_image": ""}"#).unwrap();
        assert_eq!(Deezer::album(&bare).unwrap().cache_cover_url(), None);
        let track: Value = serde_json::from_str(
            r#"{"id": 1, "title": "Teardrop", "artist": {"name": "Massive Attack"},
                "album": {"id": 302127, "title": "Mezzanine", "cover_medium": "m.jpg"}}"#,
        )
        .unwrap();
        let song = Deezer::track(&track).unwrap();
        assert_eq!(song.album_source.as_deref(), Some("deezer:album:302127"));
        assert_eq!(song.kind, Some(EntryKind::Song));
        assert_eq!(Deezer::parse("deezer:track:3").unwrap(), ("track", "3"));
        assert!(Deezer::parse("deezer:artist:3").is_err());
        assert_eq!(
            Deezer::album_query("Dirt", Some("Alice in Chains")),
            "artist:\"Alice in Chains\" album:\"Dirt\""
        );
    }

    #[test]
    fn a_searchs_artists_go_by_their_fans_and_albums_newest_first() {
        let hits: Vec<Value> = serde_json::from_str(
            r#"[{"id": 1, "name": "Ghost & Gale", "nb_fan": 45, "nb_album": 1},
                {"id": 2, "name": "Ghost", "nb_fan": 615851, "nb_album": 30,
                 "picture_medium": "p.jpg"},
                {"id": 3, "name": "Ghostface Killah", "nb_fan": 402118, "nb_album": 17},
                {"id": 4, "name": "Various Artists", "nb_fan": 900000},
                {"id": 5, "name": "Ghost Town", "nb_fan": 52340, "nb_album": 3},
                {"id": 6, "name": "Ghost B.C.", "nb_fan": 6000}]"#,
        )
        .unwrap();
        let best = Deezer::best_artists(&hits, "ghost");
        let names: Vec<&str> = best.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Ghost", "Ghostface Killah", "Ghost Town"]);
        assert_eq!(best[0].source, "deezer:artist:2");
        assert_eq!(best[0].albums, Some(30));
        assert_eq!(best[0].picture_url.as_deref(), Some("p.jpg"));

        // The artist the search names comes first, however well known a
        // near-miss is; its namesake with no fans stays out.
        let hits: Vec<Value> = serde_json::from_str(
            r#"[{"id": 1997, "name": "Pinback", "nb_fan": 9021, "nb_album": 13},
                {"id": 860, "name": "Pink Floyd", "nb_fan": 6852025, "nb_album": 65},
                {"id": 6248, "name": "Laid Back", "nb_fan": 9347, "nb_album": 7},
                {"id": 382395121, "name": "Pinback", "nb_fan": 1, "nb_album": 1}]"#,
        )
        .unwrap();
        let best = Deezer::best_artists(&hits, " pinback");
        let names: Vec<&str> = best.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Pinback", "Pink Floyd"]);
        assert_eq!(best[0].source, "deezer:artist:1997");

        let mut albums: Vec<Value> = serde_json::from_str(
            r#"[{"title": "Impera", "release_date": "2022-03-11", "record_type": "album"},
                {"title": "Popestar", "release_date": "2016-09-16", "record_type": "ep"},
                {"title": "Undated"},
                {"title": "It's A Sin", "release_date": "2026-01-16", "record_type": "single"}]"#,
        )
        .unwrap();
        Deezer::newest_first(&mut albums);
        let titles: Vec<&str> = albums.iter().filter_map(|a| str_at(a, "title")).collect();
        assert_eq!(titles, ["It's A Sin", "Impera", "Popestar", "Undated"]);
    }

    #[test]
    fn a_song_hit_is_followed_by_its_copy_on_an_album_the_search_hid() {
        // "the amazing": the single's Picture You, then the album's
        // other songs; the album's own copy is not among the hits.
        let hits: Vec<Value> = serde_json::from_str(
            r#"[{"id": 31, "title": "Picture You", "isrc": "USBQU1300308",
                 "artist": {"id": 7, "name": "The Amazing"},
                 "album": {"id": 100, "title": "Picture You", "cover_medium": "single.jpg"}},
                {"id": 11, "title": "Broken", "isrc": "USBQU1300307",
                 "artist": {"id": 7, "name": "The Amazing"},
                 "album": {"id": 200, "title": "Picture You", "cover_medium": "album.jpg"}},
                {"id": 50, "title": "Amazing", "isrc": "X1",
                 "artist": {"id": 8, "name": "Someone"},
                 "album": {"id": 300, "title": "Else"}}]"#,
        )
        .unwrap();
        // Only the artist with two records in the hits is asked about,
        // the record that is more than a single first.
        assert_eq!(asked(&hits, &[]), [200, 100]);

        let lists: Vec<(Value, Vec<Value>)> = vec![
            (
                hits[0]["album"].clone(),
                serde_json::from_str(
                    r#"[{"id": 31, "title": "Picture You", "isrc": "USBQU1300308",
                         "artist": {"id": 7, "name": "The Amazing"}}]"#,
                )
                .unwrap(),
            ),
            (
                hits[1]["album"].clone(),
                serde_json::from_str(
                    r#"[{"id": 11, "title": "Broken", "isrc": "USBQU1300307",
                         "artist": {"id": 7, "name": "The Amazing"}},
                        {"id": 12, "title": "Picture You", "isrc": "USBQU1300308",
                         "artist": {"id": 7, "name": "The Amazing"}},
                        {"id": 13, "title": "Circles", "isrc": "USBQU1300309",
                         "artist": {"id": 7, "name": "The Amazing"}}]"#,
                )
                .unwrap(),
            ),
        ];
        let songs = Deezer::songs_with_copies(&hits, &lists);
        let rows: Vec<(&str, &str)> = songs
            .iter()
            .map(|m| (m.source.as_str(), m.album_source.as_deref().unwrap()))
            .collect();
        assert_eq!(
            rows,
            [
                ("deezer:track:31", "deezer:album:100"),
                ("deezer:track:12", "deezer:album:200"),
                ("deezer:track:11", "deezer:album:200"),
                ("deezer:track:50", "deezer:album:300"),
            ]
        );
        assert_eq!(songs[1].title, "Picture You");
        assert_eq!(songs[1].creator.as_deref(), Some("The Amazing"));
        assert_eq!(songs[1].cover_url.as_deref(), Some("album.jpg"));
        // With no track lists the hits come as they are.
        assert_eq!(Deezer::songs_with_copies(&hits, &[]).len(), 3);
    }

    #[test]
    fn an_album_is_asked_before_the_singles_ahead_of_it() {
        // "Panda desiigner": seven singles, then a song of the album
        // that holds Panda too. Only six records are asked.
        let mut hits: Vec<Value> = (0..7)
            .map(|n| {
                serde_json::json!({
                    "id": n, "title": format!("Single {n}"), "isrc": format!("S{n}"),
                    "artist": {"id": 7, "name": "Desiigner"},
                    "album": {"id": 100 + n, "title": format!("single {n}")},
                })
            })
            .collect();
        hits.push(serde_json::json!({
            "id": 50, "title": "Caliber", "isrc": "C1",
            "artist": {"id": 7, "name": "Desiigner"},
            "album": {"id": 200, "title": "New English"},
        }));
        assert_eq!(asked(&hits, &[]), [200, 100, 101, 102, 103, 104]);
    }

    #[test]
    fn an_album_the_album_search_names_is_asked_for_a_hits_copy() {
        // "tainted love marilyn manson": one hit by the artist, on the
        // studio album; the album search names the best-of as well.
        let hits: Vec<Value> = serde_json::from_str(
            r#"[{"id": 2516603, "title": "Tainted Love", "isrc": "USIR10120378",
                 "artist": {"id": 482, "name": "Marilyn Manson"},
                 "album": {"id": 246972, "title": "The Golden Age Of Grotesque"}},
                {"id": 397244952, "title": "Tainted Love", "isrc": "USQY51769707",
                 "artist": {"id": 5174833, "name": "Midnite String Quartet"},
                 "album": {"id": 46660982, "title": "MSQ Performs Marilyn Manson"}}]"#,
        )
        .unwrap();
        let named: Vec<Value> = serde_json::from_str(
            r#"[{"id": 246972, "title": "The Golden Age Of Grotesque", "record_type": "album",
                 "artist": {"id": 482, "name": "Marilyn Manson"}},
                {"id": 123378, "title": "Lest We Forget (The Best Of)", "record_type": "album",
                 "cover_medium": "best-of.jpg", "artist": {"id": 482, "name": "Marilyn Manson"}},
                {"id": 9376196, "title": "Sing Tainted Love Like Marilyn Manson",
                 "record_type": "single", "artist": {"id": 321401, "name": "The Karaoke Channel"}}]"#,
        )
        .unwrap();
        // Not the album the hit is on, nor one by an artist with no hit.
        assert!(asked(&hits, &[]).is_empty());
        let albums = Deezer::albums_to_ask(&hits, &named);
        assert_eq!(albums.len(), 1);
        assert_eq!(int_at(&albums[0], "id"), Some(123378));

        let tracks: Vec<Value> = serde_json::from_str(
            r#"[{"id": 1151612, "title": "The Fight Song", "isrc": "USIR10001297",
                 "artist": {"id": 482, "name": "Marilyn Manson"}},
                {"id": 1151613, "title": "Tainted Love", "isrc": "USIR10120378",
                 "artist": {"id": 482, "name": "Marilyn Manson"}}]"#,
        )
        .unwrap();
        let songs = Deezer::songs_with_copies(&hits, &[(albums[0].clone(), tracks)]);
        let rows: Vec<(&str, Option<&str>)> = songs
            .iter()
            .map(|m| (m.source.as_str(), m.album.as_deref()))
            .collect();
        assert_eq!(
            rows,
            [
                ("deezer:track:2516603", Some("The Golden Age Of Grotesque")),
                ("deezer:track:1151613", Some("Lest We Forget (The Best Of)")),
                (
                    "deezer:track:397244952",
                    Some("MSQ Performs Marilyn Manson")
                ),
            ]
        );
        assert_eq!(songs[1].creator.as_deref(), Some("Marilyn Manson"));
        assert_eq!(songs[1].cover_url.as_deref(), Some("best-of.jpg"));

        // The album search says what a record is: a single of the
        // artist's comes after their albums, the hits' own first.
        let mut hits = hits;
        hits.push(serde_json::json!({
            "id": 7, "title": "mOBSCENE", "isrc": "USIR10300204",
            "artist": {"id": 482, "name": "Marilyn Manson"},
            "album": {"id": 300, "title": "mOBSCENE"},
        }));
        let mut named = named;
        named.insert(
            0,
            serde_json::json!({
                "id": 300, "title": "mOBSCENE", "record_type": "ep",
                "artist": {"id": 482, "name": "Marilyn Manson"},
            }),
        );
        named.insert(
            0,
            serde_json::json!({
                "id": 287715, "title": "Personal Jesus", "record_type": "single",
                "artist": {"id": 482, "name": "Marilyn Manson"},
            }),
        );
        assert_eq!(asked(&hits, &named), [246972, 300, 123378, 287715]);
    }
}
