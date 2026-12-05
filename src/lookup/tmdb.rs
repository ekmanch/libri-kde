//! Movies and shows from TMDB (`tmdb_source.dart`). Ids are
//! "tmdb:movie:603" and "tmdb:tv:1399". The search gives title, date,
//! overview and poster; the director or the show's creators, the genres,
//! the cast, a show's seasons and a movie's collection (its series) come
//! with `details`, fetched when a match is picked.

use std::time::Duration;

use serde_json::Value;

use super::http::{self, Http, int_at, objects_at, str_at};
use super::text::{collection_name, pick_by_title_and_year};
use super::{
    CreatorMatch, Episode, Failure, FailureKind, FollowKind, Hits, Match, Reply, SeriesPart,
    SeriesParts, ShowSeasons, Source, is_recent_or_ahead,
};
use crate::model::{Date, MediaType, Released, Season, Series};
use crate::movie_dates::MovieDates;

const API: &str = "https://api.themoviedb.org/3/";
const IMAGES: &str = "https://image.tmdb.org/t/p/";
/// Poster widths: rows show a small thumbnail, the cache keeps the list
/// and details size.
/// How long after its first release a credit's movie is still listed.
const DIGITAL_WINDOW: i64 = 120;
const ROW_POSTER: &str = "w185";
const COVER_POSTER: &str = "w342";
/// How many of the billed cast a match carries.
const TOP_BILLED: usize = 3;

pub struct Tmdb {
    token: String,
    http: Http,
}

impl Tmdb {
    pub fn new(token: &str) -> Tmdb {
        Tmdb {
            token: token.trim().to_owned(),
            http: Http::new(Duration::from_millis(50)),
        }
    }

    fn require_configured(&self) -> Reply<()> {
        if self.is_configured() {
            Ok(())
        } else {
            Err(Failure::new(FailureKind::NotConfigured, ""))
        }
    }

    fn get(&self, path: &str, query: &[(&str, &str)]) -> Reply<Value> {
        self.require_configured()?;
        let auth = format!("Bearer {}", self.token);
        let url = http::url(&format!("{API}{path}"), query);
        let response = self.http.get(
            &url,
            &[("Authorization", &auth), ("Accept", "application/json")],
        )?;
        self.http.check(&response, &[200])?;
        response.object()
    }

    fn kind(media: MediaType) -> &'static str {
        if media == MediaType::Shows {
            "tv"
        } else {
            "movie"
        }
    }

    fn poster(path: Option<&str>, width: &str) -> Option<String> {
        path.map(|p| format!("{IMAGES}{width}{p}"))
    }

    /// A search hit as a match.
    fn hit(item: &Value, media: MediaType) -> Option<Match> {
        let tv = media == MediaType::Shows;
        let title = str_at(item, if tv { "name" } else { "title" })?;
        let id = int_at(item, "id")?;
        let date = str_at(item, if tv { "first_air_date" } else { "release_date" });
        let poster = str_at(item, "poster_path");
        Some(Match {
            released: date.and_then(Released::parse),
            description: str_at(item, "overview").unwrap_or_default().to_owned(),
            language: str_at(item, "original_language").map(str::to_owned),
            cover_url: Tmdb::poster(poster, ROW_POSTER),
            large_cover_url: Tmdb::poster(poster, COVER_POSTER),
            ..Match::new(media, title, format!("tmdb:{}:{id}", Tmdb::kind(media)))
        })
    }

    /// What one title is among a person's credits: its type and id.
    fn credit_key(credit: &Value) -> (String, Option<i64>) {
        (
            str_at(credit, "media_type").unwrap_or_default().to_owned(),
            int_at(credit, "id"),
        )
    }

    /// How a crew job ranks for `media_type`, or `None` for one that does
    /// not make a title the person's: directing and creating first, then
    /// producing and writing (the phone's rule of 2026-11-29, after Blade
    /// Runner 2099, which Ridley Scott produces and does not direct).
    fn job_rank(media_type: &str, job: &str) -> Option<usize> {
        const LEAD: [&str; 3] = ["Director", "Creator", "Showrunner"];
        let more: &[&str] = match media_type {
            "tv" => &["Executive Producer", "Producer", "Writer"],
            "movie" => &["Writer", "Screenplay", "Producer"],
            _ => &[],
        };
        LEAD.iter().chain(more).position(|known| *known == job)
    }

    /// "Executive producer" for the job "Executive Producer"; nothing for
    /// directing or creating, which a followed director is taken to do.
    pub fn credit_role(job: &str) -> Option<String> {
        if matches!(job, "Director" | "Creator" | "Showrunner") {
            return None;
        }
        let lower = job.to_lowercase();
        let mut letters = lower.chars();
        let first = letters.next()?;
        Some(first.to_uppercase().chain(letters).collect())
    }

    /// The crew credits that count, one per title in the order first
    /// listed, each with the role its row names: of a person's several
    /// jobs on a title the best ranked one stands, so a movie someone
    /// directed and produced is one they directed.
    pub fn crew_credits<'j>(
        crew: impl Iterator<Item = &'j Value>,
    ) -> Vec<(&'j Value, Option<String>)> {
        let mut best: Vec<(usize, &Value)> = Vec::new();
        for credit in crew {
            let key = Tmdb::credit_key(credit);
            let Some(rank) = Tmdb::job_rank(&key.0, str_at(credit, "job").unwrap_or_default())
            else {
                continue;
            };
            match best
                .iter_mut()
                .find(|(_, known)| Tmdb::credit_key(known) == key)
            {
                Some(entry) if rank < entry.0 => *entry = (rank, credit),
                Some(_) => {}
                None => best.push((rank, credit)),
            }
        }
        best.into_iter()
            .map(|(_, credit)| {
                let job = str_at(credit, "job").unwrap_or_default();
                (credit, Tmdb::credit_role(job))
            })
            .collect()
    }

    fn search_hits(&self, query: &str, media: MediaType) -> Reply<Vec<Match>> {
        let json = self.get(
            &format!("search/{}", Tmdb::kind(media)),
            &[("query", query), ("include_adult", "false")],
        )?;
        Ok(objects_at(&json, "results")
            .filter_map(|item| Tmdb::hit(item, media))
            .collect())
    }

    /// ("movie", "603") from "tmdb:movie:603".
    fn parse(source: &str) -> Reply<(&str, &str)> {
        let parts: Vec<&str> = source.split(':').collect();
        match parts.as_slice() {
            ["tmdb", kind @ ("movie" | "tv"), id] if !id.is_empty() => Ok((kind, id)),
            _ => Err(Failure::other(format!("not a TMDB id: {source}"))),
        }
    }

    /// A show's seasons with their air dates; season 0 (specials) is left
    /// out, and a season not dated yet has none.
    pub fn seasons_of(json: &Value) -> Vec<Season> {
        objects_at(json, "seasons")
            .filter_map(|s| {
                let number = int_at(s, "season_number").filter(|n| *n > 0)?;
                Some(Season {
                    season: u32::try_from(number).ok()?,
                    released: str_at(s, "air_date").and_then(Released::parse),
                    status: None,
                    fresh: None,
                    manual: None,
                })
            })
            .collect()
    }

    /// A movie's dates by kind from its `release_dates` answer, over
    /// every country (the phone's `movieDatesFrom`; there is no region
    /// setting): in cinemas the earliest theatrical date (type 3), else
    /// the earliest limited one (2); digital the earliest digital date
    /// (4; a streaming premiere is recorded so).
    fn movie_dates_from(json: &Value) -> MovieDates {
        let earlier = |a: Option<Released>, b: Released| match a {
            Some(a) if a.available_from() <= b.available_from() => Some(a),
            _ => Some(b),
        };
        let (mut theatrical, mut limited, mut digital) = (None, None, None);
        for country in objects_at(json, "results") {
            for release in objects_at(country, "release_dates") {
                let Some(date) = str_at(release, "release_date")
                    .and_then(|d| d.split('T').next())
                    .and_then(Released::parse)
                else {
                    continue;
                };
                match int_at(release, "type") {
                    Some(3) => theatrical = earlier(theatrical, date),
                    Some(2) => limited = earlier(limited, date),
                    Some(4) => digital = earlier(digital, date),
                    _ => {}
                }
            }
        }
        MovieDates {
            cinema: theatrical.or(limited),
            digital,
        }
    }

    /// `/collection/{id}` for the collection a movie record names: the
    /// parts in date order, numbered from 1, a part without a date last.
    /// TMDB names collections "X Collection"; the series is "X".
    fn collection_of(&self, movie: &Value) -> Reply<Option<SeriesParts>> {
        let collection = &movie["belongs_to_collection"];
        if !collection.is_object() {
            return Ok(None);
        }
        let Some(id) = int_at(collection, "id") else {
            return Ok(None);
        };
        let json = self.get(&format!("collection/{id}"), &[])?;
        Ok(Tmdb::parse_collection(&json, str_at(collection, "name")))
    }

    /// The parts of a collection record, as `collection_of` lists them.
    pub fn parse_collection(json: &Value, fallback_name: Option<&str>) -> Option<SeriesParts> {
        let name = collection_name(str_at(json, "name").or(fallback_name).unwrap_or_default());
        if name.is_empty() {
            return None;
        }
        let mut parts: Vec<(i64, String, Option<Released>, Option<String>)> =
            objects_at(json, "parts")
                .filter_map(|p| {
                    Some((
                        int_at(p, "id")?,
                        str_at(p, "title")?.to_owned(),
                        str_at(p, "release_date").and_then(Released::parse),
                        str_at(p, "poster_path").map(str::to_owned),
                    ))
                })
                .collect();
        parts.sort_by(|a, b| match (a.2, b.2) {
            (Some(x), Some(y)) => x.available_from().cmp(&y.available_from()),
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, None) => std::cmp::Ordering::Equal,
        });
        Some(SeriesParts {
            name,
            parts: parts
                .into_iter()
                .enumerate()
                .map(|(i, (id, title, released, poster))| SeriesPart {
                    number: Some(i as u32 + 1),
                    title,
                    year: released.map(|r| r.year),
                    released,
                    source: Some(format!("tmdb:movie:{id}")),
                    creator: None,
                    cover: Tmdb::poster(poster.as_deref(), COVER_POSTER),
                    extra: false,
                })
                .collect(),
        })
    }

    /// The episodes of a season record, in number order. TMDB names an
    /// episode without a title "Episode 5"; that counts as no title.
    pub fn parse_episodes(json: &Value) -> Vec<Episode> {
        let mut episodes: Vec<Episode> = objects_at(json, "episodes")
            .filter_map(|e| {
                let number = u32::try_from(int_at(e, "episode_number")?).ok()?;
                let title = str_at(e, "name")
                    .map(str::trim)
                    .filter(|name| !name.is_empty() && *name != format!("Episode {number}"))
                    .map(str::to_owned);
                Some(Episode {
                    number,
                    title,
                    aired: str_at(e, "air_date").and_then(crate::model::Date::parse),
                    runtime: int_at(e, "runtime")
                        .filter(|m| *m > 0)
                        .and_then(|m| u32::try_from(m).ok()),
                })
            })
            .collect();
        episodes.sort_by_key(|e| e.number);
        episodes
    }
}

impl Source for Tmdb {
    fn id(&self) -> &'static str {
        "tmdb"
    }

    fn name(&self) -> &'static str {
        "TMDB"
    }

    fn types(&self) -> &'static [MediaType] {
        &[MediaType::Movies, MediaType::Shows]
    }

    fn is_configured(&self) -> bool {
        !self.token.is_empty()
    }

    fn search(&self, query: &str, media: MediaType, limit: usize) -> Reply<Hits> {
        let mut hits = self.search_hits(query, media)?;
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
        let hits = self.search_hits(title, media)?;
        Ok(
            pick_by_title_and_year(&hits, title, year, |m| &m.title, Match::year)
                .map(|i| hits[i].clone()),
        )
    }

    /// The credits carry the director (movies) and the billed cast (both).
    fn details(&self, found: &Match) -> Reply<Match> {
        let (kind, id) = Tmdb::parse(&found.source)?;
        let json = self.get(
            &format!("{kind}/{id}"),
            &[("append_to_response", "credits")],
        )?;
        let credits = &json["credits"];
        let tv = kind == "tv";
        let creators: Vec<&str> = if tv {
            objects_at(&json, "created_by")
                .filter_map(|c| str_at(c, "name"))
                .collect()
        } else {
            objects_at(credits, "crew")
                .filter(|c| str_at(c, "job") == Some("Director"))
                .filter_map(|c| str_at(c, "name"))
                .collect()
        };
        let cast: Vec<String> = objects_at(credits, "cast")
            .take(TOP_BILLED)
            .filter_map(|c| str_at(c, "name"))
            .map(str::to_owned)
            .collect();
        let date = str_at(&json, if tv { "first_air_date" } else { "release_date" });
        let poster = str_at(&json, "poster_path");
        let series = if tv {
            None
        } else {
            self.collection_of(&json)?.map(|parts| Series {
                number: parts
                    .parts
                    .iter()
                    .find(|p| p.source.as_deref() == Some(found.source.as_str()))
                    .and_then(|p| p.number),
                name: parts.name,
                cover: None,
            })
        };
        let mut full = found.clone();
        if !creators.is_empty() {
            full.creator = Some(creators.join(", "));
        }
        full.released = date.and_then(Released::parse).or(found.released);
        if let Some(overview) = str_at(&json, "overview") {
            full.description = overview.to_owned();
        }
        full.companies = objects_at(&json, "production_companies")
            .filter_map(|c| str_at(c, "name"))
            .map(str::to_owned)
            .collect();
        full.cast = cast;
        full.tags = objects_at(&json, "genres")
            .filter_map(|g| str_at(g, "name"))
            .map(str::to_owned)
            .collect();
        full.seasons = if tv {
            Tmdb::seasons_of(&json)
        } else {
            Vec::new()
        };
        full.series = series;
        if let Some(language) = str_at(&json, "original_language") {
            full.language = Some(language.to_owned());
        }
        full.network = tv
            .then(|| objects_at(&json, "networks").find_map(|n| str_at(n, "name")))
            .flatten()
            .map(str::to_owned);
        if poster.is_some() {
            full.cover_url = Tmdb::poster(poster, ROW_POSTER);
            full.large_cover_url = Tmdb::poster(poster, COVER_POSTER);
        }
        Ok(full)
    }

    fn seasons(&self, source: &str) -> Reply<Option<ShowSeasons>> {
        let (kind, id) = Tmdb::parse(source)?;
        if kind != "tv" {
            return Ok(None);
        }
        let json = self.get(&format!("tv/{id}"), &[])?;
        Ok(Some(ShowSeasons {
            seasons: Tmdb::seasons_of(&json),
            canceled: str_at(&json, "status") == Some("Canceled"),
            kind: None,
        }))
    }

    /// `/tv/{id}/season/{n}`. A season TMDB does not know (404) has no
    /// episodes.
    fn season_episodes(&self, source: &str, season: u32) -> Reply<Option<Vec<Episode>>> {
        let (kind, id) = Tmdb::parse(source)?;
        if kind != "tv" {
            return Ok(None);
        }
        match self.get(&format!("tv/{id}/season/{season}"), &[]) {
            Ok(json) => Ok(Some(Tmdb::parse_episodes(&json))),
            Err(failure) if failure.status == Some(404) => Ok(Some(Vec::new())),
            Err(failure) => Err(failure),
        }
    }

    /// A movie's collection; `None` for a show or a movie in none.
    fn series_parts(&self, source: &str, _name: Option<&str>) -> Reply<Option<SeriesParts>> {
        let (kind, id) = Tmdb::parse(source)?;
        if kind != "movie" {
            return Ok(None);
        }
        let json = self.get(&format!("movie/{id}"), &[])?;
        self.collection_of(&json)
    }

    fn creator_kinds(&self) -> &'static [FollowKind] {
        &[
            FollowKind::Directors,
            FollowKind::Actors,
            FollowKind::Studios,
        ]
    }

    /// People: the most popular of that name, with `deathday` saying
    /// whether they have died. Studios: the company named exactly, else
    /// the first.
    fn find_creator(&self, kind: FollowKind, name: &str) -> Reply<Option<CreatorMatch>> {
        if kind == FollowKind::Studios {
            let json = self.get("search/company", &[("query", name)])?;
            let hits: Vec<&Value> = objects_at(&json, "results").collect();
            let company = hits
                .iter()
                .find(|c| str_at(c, "name").is_some_and(|n| n.eq_ignore_ascii_case(name)))
                .or(hits.first());
            return Ok(company
                .and_then(|c| int_at(c, "id"))
                .map(|id| CreatorMatch {
                    provider_id: format!("tmdb:company:{id}"),
                    inactive: None,
                }));
        }
        let json = self.get(
            "search/person",
            &[("query", name), ("include_adult", "false")],
        )?;
        let Some(id) = objects_at(&json, "results")
            .next()
            .and_then(|p| int_at(p, "id"))
        else {
            return Ok(None);
        };
        let person = self.get(&format!("person/{id}"), &[])?;
        Ok(Some(CreatorMatch {
            provider_id: format!("tmdb:person:{id}"),
            inactive: str_at(&person, "deathday").map(|day| match Released::parse(day) {
                Some(day) => format!("Died {}", day.year),
                None => "Died".to_owned(),
            }),
        }))
    }

    /// A person's credits: the movies and shows they acted in, or directed,
    /// created, produced or wrote (`crew_credits`); a company's movies from
    /// thirty days ago on.
    fn creator_releases(
        &self,
        provider_id: &str,
        kind: FollowKind,
        today: Date,
    ) -> Reply<Vec<Match>> {
        if let Some(id) = provider_id.strip_prefix("tmdb:company:") {
            let from = today.add_days(-30).to_string();
            let json = self.get(
                "discover/movie",
                &[
                    ("with_companies", id),
                    ("sort_by", "primary_release_date.asc"),
                    ("primary_release_date.gte", &from),
                    ("include_adult", "false"),
                ],
            )?;
            return Ok(objects_at(&json, "results")
                .filter_map(|item| Tmdb::hit(item, MediaType::Movies))
                .collect());
        }
        let Some(id) = provider_id.strip_prefix("tmdb:person:") else {
            return Err(Failure::other(format!(
                "not a TMDB creator id: {provider_id}"
            )));
        };
        let json = self.get(&format!("person/{id}/combined_credits"), &[])?;
        let credits: Vec<(&Value, Option<String>)> = if kind == FollowKind::Actors {
            let mut seen = std::collections::BTreeSet::new();
            objects_at(&json, "cast")
                .filter(|c| seen.insert(Tmdb::credit_key(c)))
                .map(|c| (c, None))
                .collect()
        } else {
            Tmdb::crew_credits(objects_at(&json, "crew"))
        };
        let mut found: Vec<Match> = credits
            .into_iter()
            .filter_map(|(c, role)| {
                let hit = match str_at(c, "media_type") {
                    Some("movie") => Tmdb::hit(c, MediaType::Movies),
                    Some("tv") => Tmdb::hit(c, MediaType::Shows),
                    _ => None,
                }?;
                Some(Match {
                    credit_role: role,
                    ..hit
                })
            })
            .filter(|m| {
                // A movie stays a while, since its digital date comes
                // months after the cinemas.
                let days = if m.media == MediaType::Movies {
                    DIGITAL_WINDOW
                } else {
                    30
                };
                is_recent_or_ahead(m.released, today, days)
            })
            .collect();
        found.sort_by_key(|m| m.released.map(Released::available_from));
        Ok(found)
    }

    /// A movie's dates by kind, by `/movie/{id}/release_dates`.
    fn movie_dates(&self, source: &str) -> Reply<Option<MovieDates>> {
        let (kind, id) = Tmdb::parse(source)?;
        if kind != "movie" {
            return Ok(None);
        }
        let json = self.get(&format!("movie/{id}/release_dates"), &[])?;
        Ok(Some(Tmdb::movie_dates_from(&json)))
    }

    fn cover_url(&self, source: &str, _media: MediaType) -> Reply<Option<String>> {
        let (kind, id) = Tmdb::parse(source)?;
        let json = self.get(&format!("{kind}/{id}"), &[])?;
        Ok(Tmdb::poster(str_at(&json, "poster_path"), COVER_POSTER))
    }
}

/// The poster width the cover viewer asks for: 780 × 1170, enough for
/// its 400 × 600 at twice the scale.
const VIEWER_POSTER: u32 = 780;

impl Tmdb {
    /// The same poster at the viewer's width, when `url` is a smaller
    /// TMDB poster.
    pub fn viewer_urls(url: &str) -> Option<Vec<String>> {
        let rest = url.strip_prefix(IMAGES)?;
        let (size, path) = rest.split_once('/')?;
        let width: u32 = size.strip_prefix('w')?.parse().ok()?;
        Some(if width < VIEWER_POSTER {
            vec![format!("{IMAGES}w{VIEWER_POSTER}/{path}")]
        } else {
            Vec::new()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_hit_becomes_a_match_with_its_posters() {
        let item: Value = serde_json::from_str(
            r#"{"id": 694, "title": "The Shining", "release_date": "1980-05-23",
                "overview": "A writer…", "poster_path": "/x.jpg", "original_language": "en"}"#,
        )
        .unwrap();
        let found = Tmdb::hit(&item, MediaType::Movies).unwrap();
        assert_eq!(found.source, "tmdb:movie:694");
        assert_eq!(found.year(), Some(1980));
        assert_eq!(
            found.cover_url.as_deref(),
            Some("https://image.tmdb.org/t/p/w185/x.jpg")
        );
        assert_eq!(
            found.cache_cover_url(),
            Some("https://image.tmdb.org/t/p/w342/x.jpg")
        );
        assert!(
            Tmdb::hit(&item, MediaType::Shows).is_none(),
            "a show needs a name"
        );
        assert_eq!(Tmdb::parse("tmdb:tv:1399").unwrap(), ("tv", "1399"));
        assert!(Tmdb::parse("igdb:1").is_err());
    }

    #[test]
    fn collections_are_numbered_by_date_and_seasons_leave_out_specials() {
        let json: Value = serde_json::from_str(
            r#"{"name": "The Lord of the Rings Collection", "parts": [
                {"id": 122, "title": "Return", "release_date": "2003-12-01", "poster_path": "/r.jpg"},
                {"id": 120, "title": "Fellowship", "release_date": "2001-12-19"},
                {"id": 9, "title": "Untitled"}]}"#,
        )
        .unwrap();
        let parts = Tmdb::parse_collection(&json, None).unwrap();
        assert_eq!(parts.name, "The Lord of the Rings");
        assert_eq!(parts.parts[0].title, "Fellowship");
        assert_eq!(parts.parts[1].number, Some(2));
        assert_eq!(
            parts.parts[1].cover.as_deref(),
            Some("https://image.tmdb.org/t/p/w342/r.jpg")
        );
        assert_eq!(
            parts.parts[2].year, None,
            "a part without a date comes last"
        );

        let show: Value = serde_json::from_str(
            r#"{"seasons": [{"season_number": 0, "air_date": "2016-01-01"},
                {"season_number": 1, "air_date": "2016-07-15"}, {"season_number": 2}]}"#,
        )
        .unwrap();
        let seasons = Tmdb::seasons_of(&show);
        assert_eq!(seasons.len(), 2);
        assert_eq!(seasons[1].released, None);

        let season: Value = serde_json::from_str(
            r#"{"episodes": [{"episode_number": 2, "name": "Episode 2", "runtime": 0},
                {"episode_number": 1, "name": "Pilot", "air_date": "2016-07-15", "runtime": 49}]}"#,
        )
        .unwrap();
        let episodes = Tmdb::parse_episodes(&season);
        assert_eq!(episodes[0].title.as_deref(), Some("Pilot"));
        assert_eq!(episodes[1].title, None, "TMDB's placeholder counts as none");
        assert_eq!(episodes[1].runtime, None);
    }

    #[test]
    fn producing_and_writing_credits_count_and_directing_stands_first() {
        let crew = serde_json::json!([
            {"media_type": "tv", "id": 1, "job": "Executive Producer"},
            {"media_type": "movie", "id": 2, "job": "Producer"},
            {"media_type": "movie", "id": 2, "job": "Director"},
            {"media_type": "movie", "id": 3, "job": "Screenplay"},
            {"media_type": "tv", "id": 4, "job": "Screenplay"},
            {"media_type": "movie", "id": 5, "job": "Executive Producer"},
            {"media_type": "movie", "id": 6, "job": "Editor"},
            {"media_type": "tv", "id": 2, "job": "Writer"},
        ]);
        let credits = Tmdb::crew_credits(crew.as_array().unwrap().iter());
        let got: Vec<(&str, i64, Option<&str>)> = credits
            .iter()
            .map(|(c, role)| {
                (
                    str_at(c, "media_type").unwrap(),
                    int_at(c, "id").unwrap(),
                    role.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("tv", 1, Some("Executive producer")),
                // Directed and produced: directed, with no role named.
                ("movie", 2, None),
                ("movie", 3, Some("Screenplay")),
                // A show with the movie's id is another title.
                ("tv", 2, Some("Writer")),
            ]
        );
    }

    #[test]
    fn without_a_token_nothing_is_asked() {
        let tmdb = Tmdb::new("");
        assert!(!tmdb.is_configured());
        assert_eq!(
            tmdb.search("x", MediaType::Movies, 5).unwrap_err().kind,
            FailureKind::NotConfigured
        );
    }
}
