//! Movies and shows from TMDB (`tmdb_source.dart`). Ids are
//! "tmdb:movie:603" and "tmdb:tv:1399". The search gives title, date,
//! overview and poster; the director or the show's creators, the genres,
//! the cast, a show's seasons and a movie's collection (its series) come
//! with `details`, fetched when a match is picked.
//!
//! A show's seasons can be split several ways (`split`; the phone's
//! DESIGN.md section 10c): its own season list ("tmdb:seasons") and its
//! episode groups (`tmdb:group:<id>`), which an anime's entry can be in
//! too, through its TMDB show.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;

use super::announced::{Announced, Stage, Via};
use super::evidence::TitleFacts;
use super::http::{self, Http, int_at, objects_at, str_at};
use super::split::{self, SeasonSpan, SeasonSplit};
use super::text::{collection_name, pick_by_title_and_year};
use super::{
    CreatorMatch, Episode, Failure, FailureKind, FollowKind, Hits, Match, Reply, SeriesPart,
    SeriesParts, ShowSeasons, Source, is_recent_or_ahead,
};
use crate::clock::Timestamp;
use crate::model::{Date, MediaType, Released, Season, Series};
use crate::movie_dates::MovieDates;
use crate::public_rating::{Ask, Provider, PublicRating};

const API: &str = "https://api.themoviedb.org/3/";
const IMAGES: &str = "https://image.tmdb.org/t/p/";
/// Poster widths: rows show a small thumbnail, the cache keeps the list
/// and details size.
/// How long after its first release a credit's movie is still listed.
const DIGITAL_WINDOW: i64 = 120;
/// How many of a title's cast tell what series it is of.
const EVIDENCE_CAST: usize = 10;
const ROW_POSTER: &str = "w185";
const COVER_POSTER: &str = "w342";
/// How many of the billed cast a match carries.
const TOP_BILLED: usize = 3;

/// The episode group types in the order their splits are offered after
/// the show's own season list: Production, TV, Digital (a streaming
/// service's seasons, named after it), then Story arc (one season per
/// arc, the one Libri picks for a long run). Original air date, DVD and
/// Absolute groups are left out (the phone's `_groupTypes`).
const GROUP_TYPES: [i64; 4] = [6, 7, 4, 5];
const ARCS_TYPE: i64 = 5;
const DIGITAL_TYPE: i64 = 4;
/// The streaming services a digital group can be named after, as the
/// group's network or a word of its name. The first found stands.
const SERVICES: [&str; 10] = [
    "Netflix",
    "Crunchyroll",
    "Hulu",
    "Funimation",
    "Disney+",
    "Prime Video",
    "Apple TV",
    "Max",
    "HBO",
    "BBC iPlayer",
];
/// How many episodes one season may hold before the show's own list is
/// one long run.
const LONG_RUN: u32 = 100;
/// How long a show's episode groups serve once read: a window left open
/// for days still learns of a season added to one.
const GROUPS_AGE: i64 = 12 * 3_600;

/// How long a season's episodes serve [`Tmdb::episodes_from`] once read.
const EPISODES_AGE: i64 = 3_600;

/// One season of an episode group: its name as the group gives it, its
/// episodes in the group's order, numbered from 1, and the date of its
/// first episode.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupSeason {
    pub name: Option<String>,
    pub episodes: Vec<Episode>,
    pub released: Option<Released>,
}

/// Seasons' episodes as last read, by show id and season number.
type SeasonEpisodes = HashMap<(String, u32), (Vec<Episode>, i64)>;

/// An episode group as TMDB has it: its type, the service it follows and
/// its seasons in order, specials left out.
#[derive(Debug, Clone, PartialEq)]
pub struct EpisodeGroup {
    pub kind: i64,
    pub service: Option<String>,
    pub seasons: Vec<GroupSeason>,
}

pub struct Tmdb {
    token: String,
    http: Http,
    /// The groups' details and the shows' group lists as last read, each
    /// with the second it was read.
    groups: Mutex<HashMap<String, (Option<EpisodeGroup>, i64)>>,
    group_lists: Mutex<HashMap<String, (Vec<String>, i64)>>,
    season_episodes: Mutex<SeasonEpisodes>,
}

impl Tmdb {
    pub fn new(token: &str) -> Tmdb {
        Tmdb {
            token: token.trim().to_owned(),
            http: Http::new(Duration::from_millis(50)),
            groups: Mutex::new(HashMap::new()),
            group_lists: Mutex::new(HashMap::new()),
            season_episodes: Mutex::new(HashMap::new()),
        }
    }

    /// TMDB answering from recorded answers, with a token that is never
    /// sent.
    #[cfg(test)]
    pub fn replaying(replay: http::Replay) -> Tmdb {
        Tmdb {
            http: Http::replaying(replay),
            ..Tmdb::new("recorded")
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
    /// out. A season without a date is an announced one, so it is left out
    /// when the show has ended with nothing dated after it; one with an
    /// episode on the air already is dated by that episode's year.
    pub fn seasons_of(json: &Value) -> Vec<Season> {
        let aired = &json["last_episode_to_air"];
        let on_air = int_at(aired, "season_number").zip(
            str_at(aired, "air_date")
                .and_then(Released::parse)
                .map(|date| Released {
                    month: None,
                    day: None,
                    ..date
                }),
        );
        let mut seasons: Vec<Season> = objects_at(json, "seasons")
            .filter_map(|s| {
                let number = int_at(s, "season_number").filter(|n| *n > 0)?;
                Some(Season {
                    season: u32::try_from(number).ok()?,
                    released: str_at(s, "air_date").and_then(Released::parse).or_else(|| {
                        on_air
                            .filter(|(season, _)| *season == number)
                            .map(|(_, year)| year)
                    }),
                    status: None,
                    fresh: None,
                    manual: None,
                })
            })
            .collect();
        if matches!(str_at(json, "status"), Some("Ended" | "Canceled")) {
            let dated = seasons.iter().filter(|s| s.released.is_some());
            let last = dated.map(|s| s.season).max().unwrap_or(0);
            seasons.retain(|s| s.released.is_some() || s.season < last);
        }
        seasons
    }

    /// How far along a movie or a show is, by its own record.
    pub fn stage_of(json: &Value) -> Stage {
        match str_at(json, "status") {
            Some("Released" | "Returning Series" | "Ended") => Stage::Released,
            Some("In Production" | "Post Production") => Stage::Production,
            Some("Canceled") => Stage::Canceled,
            _ => Stage::Planned,
        }
    }

    /// A show's own seasons with their episode counts, specials left out:
    /// the "tmdb:seasons" split, marked long for one season of more than
    /// a hundred episodes (the phone's `seasonSpans`).
    pub fn own_split(json: &Value) -> SeasonSplit {
        let episodes = |season: u32| {
            objects_at(json, "seasons")
                .find(|s| int_at(s, "season_number") == Some(i64::from(season)))
                .and_then(|s| int_at(s, "episode_count"))
                .and_then(|n| u32::try_from(n).ok())
        };
        let spans: Vec<SeasonSpan> = Tmdb::seasons_of(json)
            .into_iter()
            .map(|s| SeasonSpan::new(s.season, episodes(s.season), s.released))
            .collect();
        let long = matches!(spans.as_slice(), [only] if only.episodes.unwrap_or(0) > LONG_RUN);
        SeasonSplit {
            long,
            ..SeasonSplit::new(split::TMDB_SEASONS, spans)
        }
    }

    /// The ids of a show's episode groups from `/tv/{id}/episode_groups`,
    /// those of [`GROUP_TYPES`] in that order.
    pub fn group_ids_of(json: &Value) -> Vec<String> {
        let rank = |kind: i64| GROUP_TYPES.iter().position(|t| *t == kind);
        let mut groups: Vec<(usize, String)> = objects_at(json, "results")
            .filter_map(|g| Some((rank(int_at(g, "type")?)?, str_at(g, "id")?.to_owned())))
            .collect();
        groups.sort_by_key(|(rank, _)| *rank);
        groups.into_iter().map(|(_, id)| id).collect()
    }

    /// One episode group from `/tv/episode_group/{id}`: its groups in
    /// order, those named as specials or extras and those without
    /// episodes left out, each dated by its first episode.
    pub fn parse_group(json: &Value) -> EpisodeGroup {
        let order = |v: &Value| v["order"].as_f64().unwrap_or(0.0);
        let mut groups: Vec<&Value> = objects_at(json, "groups")
            .filter(|g| {
                let name = str_at(g, "name").unwrap_or_default().to_lowercase();
                !["special", "extra", "ova"].iter().any(|w| name.contains(w))
            })
            .collect();
        groups.sort_by(|a, b| order(a).total_cmp(&order(b)));
        let seasons = groups
            .into_iter()
            .filter_map(|g| {
                let mut episodes: Vec<&Value> = objects_at(g, "episodes").collect();
                if episodes.is_empty() {
                    return None;
                }
                episodes.sort_by(|a, b| order(a).total_cmp(&order(b)));
                let mut first: Option<Released> = None;
                for episode in &episodes {
                    if let Some(aired) = str_at(episode, "air_date").and_then(Released::parse)
                        && first.is_none_or(|f| aired.available_from() < f.available_from())
                    {
                        first = Some(aired);
                    }
                }
                Some(GroupSeason {
                    name: str_at(g, "name").map(str::to_owned),
                    episodes: episodes
                        .iter()
                        .enumerate()
                        .map(|(i, e)| Tmdb::episode(e, i as u32 + 1))
                        .collect(),
                    released: first,
                })
            })
            .collect();
        let kind = int_at(json, "type").unwrap_or(0);
        let service = (kind == DIGITAL_TYPE)
            .then(|| Tmdb::service_of(str_at(&json["network"], "name"), str_at(json, "name")))
            .flatten();
        EpisodeGroup {
            kind,
            service,
            seasons,
        }
    }

    /// The service a digital group follows: its network, else the first
    /// of [`SERVICES`] in its name.
    fn service_of(network: Option<&str>, name: Option<&str>) -> Option<String> {
        SERVICES.iter().find_map(|service| {
            [network, name]
                .into_iter()
                .flatten()
                .any(|text| text.to_lowercase().contains(&service.to_lowercase()))
                .then(|| (*service).to_owned())
        })
    }

    /// A season's name as the group names it, worth showing: an arc's
    /// without a trailing "Arc" ("Hunter Exam Arc" reads "Hunter Exam"),
    /// a service's without an episode range ("East Blue (1-61)" reads
    /// "East Blue"); `None` for a bare "Season 3", "Temporada 3" or
    /// "S03", which the rows say themselves (the phone's `_seasonName`).
    pub fn season_name(name: Option<&str>) -> Option<String> {
        let mut short = name?.trim();
        // A trailing "(…)" with a digit in it.
        if let Some(inner) = short.strip_suffix(')') {
            let from = inner.rfind(')').map_or(0, |i| i + 1);
            if let Some(open) = inner[from..].find('(').map(|i| from + i)
                && inner[open..].bytes().any(|b| b.is_ascii_digit())
            {
                short = inner[..open].trim_end();
            }
        }
        let lower = short.to_lowercase();
        if lower.len() == short.len()
            && let Some(head) = lower.strip_suffix("arc")
            && head.ends_with(char::is_whitespace)
        {
            short = short[..head.len()].trim_end();
        }
        let short = short.trim();
        if short.is_empty() {
            return None;
        }
        let lower = short.to_lowercase();
        let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        let bare = [
            "season",
            "temporada",
            "staffel",
            "saison",
            "stagione",
            "cour",
            "part",
            "s",
            "",
        ]
        .iter()
        .any(|word| {
            lower
                .strip_prefix(word)
                .is_some_and(|rest| digits(rest.trim_start()))
        });
        (!bare).then(|| short.to_owned())
    }

    /// The split an episode group gives: one season per group, numbered
    /// from 1, with its episode count and the date of its first episode;
    /// a story-arc group's seasons carry the arc names, a service's its
    /// season names, and the service.
    pub fn group_split(group_id: &str, group: &EpisodeGroup) -> SeasonSplit {
        let arcs = group.kind == ARCS_TYPE;
        let named = arcs || group.service.is_some();
        SeasonSplit {
            arcs,
            service: group.service.clone(),
            ..SeasonSplit::new(
                &format!("{}{group_id}", split::TMDB_GROUP_PREFIX),
                group
                    .seasons
                    .iter()
                    .enumerate()
                    .map(|(i, season)| SeasonSpan {
                        name: named
                            .then(|| Tmdb::season_name(season.name.as_deref()))
                            .flatten(),
                        ..SeasonSpan::new(
                            i as u32 + 1,
                            Some(season.episodes.len() as u32),
                            season.released,
                        )
                    })
                    .collect(),
            )
        }
    }

    /// The ids of the show's episode groups, in the order their splits
    /// are offered; none when it has none (a 404 too).
    fn group_ids(&self, id: &str) -> Reply<Vec<String>> {
        let now = Timestamp::now().0;
        let read = |lists: &Mutex<HashMap<String, (Vec<String>, i64)>>| {
            let lists = lists.lock().unwrap_or_else(|e| e.into_inner());
            lists
                .get(id)
                .filter(|(_, at)| now - at < GROUPS_AGE)
                .map(|(ids, _)| ids.clone())
        };
        if let Some(ids) = read(&self.group_lists) {
            return Ok(ids);
        }
        let ids = match self.get(&format!("tv/{id}/episode_groups"), &[]) {
            Ok(json) => Tmdb::group_ids_of(&json),
            Err(failure) if failure.status == Some(404) => Vec::new(),
            Err(failure) => return Err(failure),
        };
        let mut lists = self.group_lists.lock().unwrap_or_else(|e| e.into_inner());
        lists.insert(id.to_owned(), (ids.clone(), now));
        Ok(ids)
    }

    /// One episode group; `None` when TMDB no longer has it.
    fn group(&self, group_id: &str) -> Reply<Option<EpisodeGroup>> {
        let now = Timestamp::now().0;
        {
            let groups = self.groups.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((group, at)) = groups.get(group_id)
                && now - at < GROUPS_AGE
            {
                return Ok(group.clone());
            }
        }
        let group = match self.get(&format!("tv/episode_group/{group_id}"), &[]) {
            Ok(json) => Some(Tmdb::parse_group(&json)),
            Err(failure) if failure.status == Some(404) => None,
            Err(failure) => return Err(failure),
        };
        let mut groups = self.groups.lock().unwrap_or_else(|e| e.into_inner());
        groups.insert(group_id.to_owned(), (group.clone(), now));
        Ok(group)
    }

    /// The show `source` is, or an anime's `tmdb` show; `None` for
    /// neither.
    fn show_of<'s>(source: &'s str, tmdb: Option<&'s str>) -> Option<&'s str> {
        if source.starts_with("tmdb:tv:") {
            Some(source)
        } else {
            tmdb.filter(|show| show.starts_with("tmdb:tv:"))
        }
    }

    /// The show's own split, then one per episode group of the
    /// [`GROUP_TYPES`], in that order: `own` is read already.
    fn splits_with(&self, id: &str, own: SeasonSplit) -> Reply<Vec<SeasonSplit>> {
        let mut splits = vec![own];
        for group_id in self.group_ids(id)? {
            if let Some(group) = self.group(&group_id)?
                && !group.seasons.is_empty()
            {
                splits.push(Tmdb::group_split(&group_id, &group));
            }
        }
        Ok(splits)
    }

    /// A movie's dates by kind from its `release_dates` answer, over
    /// every country (the phone's `movieDatesFrom`; there is no region
    /// setting): in cinemas the earliest theatrical date (type 3), else
    /// the earliest limited one (2); digital the earliest digital date
    /// (4; a streaming premiere is recorded so).
    /// A movie's or a show's `vote_average`, out of 10. One nobody
    /// voted on has no rating, whatever average it carries.
    pub fn rating_from(json: &Value) -> Option<PublicRating> {
        if int_at(json, "vote_count").unwrap_or(0) <= 0 {
            return None;
        }
        PublicRating::new(Provider::Tmdb, json.get("vote_average")?.as_f64()?)
    }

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
                Some(Tmdb::episode(e, number))
            })
            .collect();
        episodes.sort_by_key(|e| e.number);
        episodes
    }

    /// One episode as TMDB lists it, numbered `number`. TMDB names an
    /// episode without a title "Episode 5"; that counts as no title.
    fn episode(e: &Value, number: u32) -> Episode {
        Episode {
            number,
            title: str_at(e, "name")
                .map(str::trim)
                .filter(|name| !name.is_empty() && *name != format!("Episode {number}"))
                .map(str::to_owned),
            aired: str_at(e, "air_date").and_then(Date::parse),
            runtime: int_at(e, "runtime")
                .filter(|m| *m > 0)
                .and_then(|m| u32::try_from(m).ok()),
        }
    }

    /// Where the search of [`Tmdb::episodes_from`] starts: the index of
    /// the last of `seasons` (in number order) out by the day after `day`.
    fn first_season_by(seasons: &[Season], day: Date) -> usize {
        let mut first = 0;
        for (i, s) in seasons.iter().enumerate() {
            if s.released
                .is_some_and(|r| r.available_from() <= day.add_days(1))
            {
                first = i;
            }
        }
        first
    }

    /// Where the episode that aired on `day`, give or take one, is in
    /// `read`.
    fn aired_on(read: &[Episode], day: Date) -> Option<usize> {
        read.iter().position(|e| {
            e.aired
                .is_some_and(|aired| day.days_until(aired).abs() <= 1)
        })
    }

    /// `count` episodes of the show with `source` in air order, from the
    /// one that aired on `start` (give or take a day, for time zones) on,
    /// across its seasons: how an anime season from AniList finds its
    /// episodes on a TMDB show that splits it otherwise (Frieren's season
    /// 2 is TMDB's season 1, episodes 29 to 38). The search starts at the
    /// last season out by `start` and reads at most three seasons. `None`
    /// when no episode aired on that day; fewer than `count` when TMDB
    /// has fewer (the phone's `episodesFrom`).
    pub fn episodes_from(
        &self,
        source: &str,
        start: Date,
        count: usize,
    ) -> Reply<Option<Vec<Episode>>> {
        let (kind, id) = Tmdb::parse(source)?;
        if kind != "tv" {
            return Ok(None);
        }
        let mut seasons = Tmdb::seasons_of(&self.get(&format!("tv/{id}"), &[])?);
        seasons.sort_by_key(|s| s.season);
        let first = Tmdb::first_season_by(&seasons, start);
        let mut read: Vec<Episode> = Vec::new();
        let mut at = None;
        for season in seasons.iter().skip(first).take(3) {
            read.extend(self.own_episodes(id, season.season)?);
            at = at.or_else(|| Tmdb::aired_on(&read, start));
            if at.is_some_and(|at| read.len() - at >= count) {
                break;
            }
        }
        Ok(at.map(|at| read[at..read.len().min(at + count)].to_vec()))
    }

    /// `/tv/{id}/season/{n}`, kept a while for [`Tmdb::episodes_from`]. A
    /// season TMDB does not know (404) has no episodes.
    fn own_episodes(&self, id: &str, season: u32) -> Reply<Vec<Episode>> {
        let now = Timestamp::now().0;
        let key = (id.to_owned(), season);
        {
            let kept = self
                .season_episodes
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some((episodes, at)) = kept.get(&key)
                && now - at < EPISODES_AGE
            {
                return Ok(episodes.clone());
            }
        }
        let episodes = match self.get(&format!("tv/{id}/season/{season}"), &[]) {
            Ok(json) => Tmdb::parse_episodes(&json),
            Err(failure) if failure.status == Some(404) => Vec::new(),
            Err(failure) => return Err(failure),
        };
        let mut kept = self
            .season_episodes
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        kept.insert(key, (episodes.clone(), now));
        Ok(episodes)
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
        // A show's seasons, in the split Libri picks on its own: its own
        // list, or its story arcs when that list is one long run.
        if tv {
            let (seasons, from) =
                split::for_new_entry(&Tmdb::own_split(&json), Tmdb::seasons_of(&json), || {
                    self.splits_with(id, Tmdb::own_split(&json)).map(Some)
                });
            full.seasons = seasons;
            full.seasons_from = Some(from);
        } else {
            full.seasons = Vec::new();
        }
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

    /// Who made it (its creators, directors, writers and producers), its
    /// billed cast and companies, and a movie's collection.
    fn evidence(&self, found: &Match) -> Reply<TitleFacts> {
        let (kind, id) = Tmdb::parse(&found.source)?;
        let json = self.get(
            &format!("{kind}/{id}"),
            &[("append_to_response", "credits")],
        )?;
        let credits = &json["credits"];
        let made = |c: &&Value| {
            matches!(
                str_at(c, "department"),
                Some("Directing" | "Writing" | "Production" | "Creator")
            )
        };
        let mut facts = TitleFacts::of(found);
        facts.people = objects_at(&json, "created_by")
            .chain(objects_at(credits, "crew").filter(made))
            .chain(objects_at(credits, "cast").take(EVIDENCE_CAST))
            .chain(objects_at(&json, "production_companies"))
            .filter_map(|c| str_at(c, "name"))
            .map(str::to_owned)
            .collect();
        if let Some(overview) = str_at(&json, "overview") {
            facts.description = overview.to_owned();
        }
        facts.groups = str_at(&json["belongs_to_collection"], "name")
            .map(str::to_owned)
            .into_iter()
            .collect();
        Ok(facts)
    }

    /// The record with its credits and its ids elsewhere, and a show's
    /// seasons with their episodes under "season/1" and so on, the
    /// specials too.
    fn raw_record(&self, source: &str) -> Reply<Value> {
        let (kind, id) = Tmdb::parse(source)?;
        let path = format!("{kind}/{id}");
        let more = [("append_to_response", "credits,external_ids")];
        let mut json = self.get(&path, &more)?;
        let seasons: Vec<String> = objects_at(&json, "seasons")
            .filter_map(|s| int_at(s, "season_number"))
            .map(|number| format!("season/{number}"))
            .collect();
        // TMDB takes twenty at a time.
        for some in seasons.chunks(20) {
            let answer = self.get(&path, &[("append_to_response", &some.join(","))])?;
            for key in some {
                if let Some(season) = answer.get(key) {
                    json[key.as_str()] = season.clone();
                }
            }
        }
        if let Some(cover) = Tmdb::poster(str_at(&json, "poster_path"), COVER_POSTER) {
            json[super::RAW_COVER] = cover.into();
        }
        Ok(json)
    }

    fn raw_by(&self, external: &str, _media: MediaType) -> Reply<Value> {
        let Some(imdb) = external.strip_prefix("imdb:") else {
            return Ok(Value::Null);
        };
        self.get(
            &format!("find/{}", http::encode(imdb)),
            &[("external_source", "imdb_id")],
        )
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

    /// The show's own season list, then every episode group of the
    /// [`GROUP_TYPES`] in that order: the list is one request and each
    /// group one more. An anime's `tmdb` show stands in for a source that
    /// is not a show.
    fn season_splits(&self, source: &str, tmdb: Option<&str>) -> Reply<Option<Vec<SeasonSplit>>> {
        let Some(show) = Tmdb::show_of(source, tmdb) else {
            return Ok(None);
        };
        let (_, id) = Tmdb::parse(show)?;
        let json = self.get(&format!("tv/{id}"), &[])?;
        self.splits_with(id, Tmdb::own_split(&json)).map(Some)
    }

    /// "tmdb:seasons": the show's own list; `tmdb:group:<id>`: that
    /// group's seasons, dated by their first episodes.
    fn split_seasons(
        &self,
        source: &str,
        from: &str,
        tmdb: Option<&str>,
    ) -> Reply<Option<ShowSeasons>> {
        let Some(show) = Tmdb::show_of(source, tmdb) else {
            return Ok(None);
        };
        if from == split::TMDB_SEASONS {
            return self.seasons(show);
        }
        let Some(group_id) = from.strip_prefix(split::TMDB_GROUP_PREFIX) else {
            return Ok(None);
        };
        Ok(self.group(group_id)?.map(|group| ShowSeasons {
            seasons: Tmdb::group_split(group_id, &group).to_seasons(),
            canceled: false,
            kind: None,
        }))
    }

    fn is_own_split(&self, from: Option<&str>) -> bool {
        matches!(from, None | Some(split::TMDB_SEASONS))
    }

    /// `/tv/{id}/season/{n}`. A season TMDB does not know (404) has no
    /// episodes. In an episode group's split (`from` `tmdb:group:<id>`),
    /// the group's `season`th season instead, its episodes numbered from
    /// 1. An anime's `tmdb` show stands in for a source that is not one.
    fn season_episodes(
        &self,
        source: &str,
        season: u32,
        tmdb: Option<&str>,
        from: Option<&str>,
    ) -> Reply<Option<Vec<Episode>>> {
        let Some(show) = Tmdb::show_of(source, tmdb) else {
            return Ok(None);
        };
        let (_, id) = Tmdb::parse(show)?;
        if let Some(group_id) = from.and_then(|f| f.strip_prefix(split::TMDB_GROUP_PREFIX)) {
            let seasons = self.group(group_id)?.map(|g| g.seasons).unwrap_or_default();
            let at = (season as usize).checked_sub(1);
            return Ok(Some(
                at.and_then(|at| seasons.into_iter().nth(at))
                    .map(|s| s.episodes)
                    .unwrap_or_default(),
            ));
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
    /// a month ago on. A credit without a date is asked how far along
    /// it is, and kept only while it is in production; a company's list
    /// has no titles without a date.
    fn creator_releases(
        &self,
        provider_id: &str,
        kind: FollowKind,
        today: Date,
    ) -> Reply<Vec<Match>> {
        if let Some(id) = provider_id.strip_prefix("tmdb:company:") {
            let from = today.add_days(-super::RECENT_DAYS).to_string();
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
                    super::RECENT_DAYS
                };
                m.released.is_none() || is_recent_or_ahead(m.released, today, days)
            })
            .collect();
        let mut kept = Vec::new();
        for m in found.drain(..) {
            if m.released.is_none()
                && !self
                    .announced(&m.source, None)?
                    .is_some_and(|a| a.is_listed(Via::Person, false))
            {
                continue;
            }
            kept.push(m);
        }
        kept.sort_by_key(|m| {
            (
                m.released.is_none(),
                m.released.map(Released::available_from),
            )
        });
        Ok(kept)
    }

    /// The status of `/movie/{id}` or `/tv/{id}`.
    fn announced(&self, source: &str, _platform: Option<&str>) -> Reply<Option<Announced>> {
        let (kind, id) = Tmdb::parse(source)?;
        let json = super::none_if_missing(self.get(&format!("{kind}/{id}"), &[]))?;
        let date = if kind == "tv" {
            "first_air_date"
        } else {
            "release_date"
        };
        Ok(json.map(|json| Announced {
            stage: Tmdb::stage_of(&json),
            released: str_at(&json, date).and_then(Released::parse),
            listed: true,
        }))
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

    /// `vote_average` of the movie or the show: the entry's own, an
    /// anime's TMDB show, else the one a search by title and year finds.
    fn public_rating(&self, ask: &Ask) -> Reply<Option<PublicRating>> {
        let linked = match ask.media {
            MediaType::Anime => ask.tmdb.as_deref().or(ask.source.as_deref()),
            _ => ask.source.as_deref(),
        };
        let found;
        let (kind, id) = match linked.and_then(|source| Tmdb::parse(source).ok()) {
            Some(linked) => linked,
            None => {
                if !ask.is_clear() {
                    return Ok(None);
                }
                let tv =
                    ask.media == MediaType::Shows || (ask.media == MediaType::Anime && !ask.movie);
                let media = if tv {
                    MediaType::Shows
                } else {
                    MediaType::Movies
                };
                let hits = self.search_hits(&ask.title, media)?;
                let hit =
                    pick_by_title_and_year(&hits, &ask.title, ask.year, |m| &m.title, Match::year);
                let Some(hit) = hit else {
                    return Ok(None);
                };
                found = hits[hit].source.clone();
                Tmdb::parse(&found)?
            }
        };
        let json = super::none_if_missing(self.get(&format!("{kind}/{id}"), &[]))?;
        Ok(json.as_ref().and_then(Tmdb::rating_from))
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
    use serde_json::json;

    #[test]
    fn the_rating_is_the_vote_average_unless_nobody_voted() {
        let rated = json!({"id": 694, "vote_average": 8.199, "vote_count": 19882});
        let rating = Tmdb::rating_from(&rated).expect("a rating");
        assert_eq!(rating.provider, Provider::Tmdb);
        assert_eq!(rating.score_text(), "8.2");
        // An average with no votes behind it is no rating.
        let unvoted = json!({"id": 1, "vote_average": 6.0, "vote_count": 0});
        assert_eq!(Tmdb::rating_from(&unvoted), None);
        assert_eq!(Tmdb::rating_from(&json!({"id": 1})), None);
    }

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

    /// The phone's fixture (`tmdb_source_test.dart`, "splits"): one plain
    /// season of 38; a story-arc group of two, a "Seasons" group (type 7)
    /// that splits it in two with a specials group, its groups out of
    /// order, an absolute order of one (left out), and a Netflix group
    /// (type 4) with named seasons.
    fn phone_group(id: &str) -> Value {
        let episode =
            |order: u32, aired: &str| json!({"order": order, "air_date": aired, "runtime": 24});
        match id {
            "nf" => {
                json!({"type": 4, "name": "Streaming", "network": {"name": "Netflix"}, "groups": [
                {"name": "Journey (1-2)", "order": 0,
                 "episodes": [episode(0, "2023-09-29"), episode(1, "2023-10-06")]},
                {"name": "Season 2", "order": 1, "episodes": [episode(0, "2024-01-05")]}]})
            }
            "tv" => json!({"type": 7, "groups": [
                {"name": "Season 2", "order": 2, "episodes": [
                    {"order": 1, "air_date": "2026-01-23", "name": "Episode 2", "runtime": 24},
                    {"order": 0, "air_date": "2026-01-16", "name": "The Journey North", "runtime": 24}]},
                {"name": "Specials", "order": 0, "episodes": [episode(0, "2023-10-01")]},
                {"name": "Season 1", "order": 1, "episodes": [episode(0, "2023-09-29")]}]}),
            "arcs" => json!({"type": 5, "groups": [
                {"name": "Journey Arc", "order": 0,
                 "episodes": [episode(0, "2023-09-29"), episode(1, "2023-10-06")]},
                {"name": "Exam Arc", "order": 1, "episodes": [episode(0, "2024-01-05")]}]}),
            _ => json!({"type": 2, "groups": [
                {"name": "All", "order": 0, "episodes": [episode(0, "2023-09-29")]}]}),
        }
    }

    #[test]
    fn the_season_list_then_the_groups_by_type_arcs_and_a_service_named() {
        let show = json!({"status": "Returning Series", "seasons": [
            {"season_number": 0, "air_date": "2023-10-01", "episode_count": 4},
            {"season_number": 1, "air_date": "2023-09-29", "episode_count": 38}]});
        let own = Tmdb::own_split(&show);
        assert_eq!(own.id(), split::TMDB_SEASONS);
        assert!(!own.long);
        assert_eq!(
            own.seasons,
            [SeasonSpan::new(1, Some(38), Released::parse("2023-09-29"))]
        );
        // Absolute orders are left out, and the types come in the
        // phone's order: TV, Digital, Story arc.
        let list = json!({"results": [
            {"id": "arcs", "name": "Story Arcs", "type": 5, "group_count": 2},
            {"id": "abs", "name": "Absolute", "type": 2, "group_count": 1},
            {"id": "tv", "name": "Seasons", "type": 7, "group_count": 3},
            {"id": "nf", "name": "Streaming", "type": 4, "group_count": 2}]});
        let ids = Tmdb::group_ids_of(&list);
        assert_eq!(ids, ["tv", "nf", "arcs"]);
        let splits: Vec<SeasonSplit> = ids
            .iter()
            .map(|id| Tmdb::group_split(id, &Tmdb::parse_group(&phone_group(id))))
            .collect();
        // Numbered from 1 in the group's order, specials left out, dated
        // by the first episode, unnamed.
        assert_eq!(splits[0].id(), "tmdb:group:tv");
        assert!(!splits[0].arcs);
        assert_eq!(
            splits[0].seasons,
            [
                SeasonSpan::new(1, Some(1), Released::parse("2023-09-29")),
                SeasonSpan::new(2, Some(2), Released::parse("2026-01-16")),
            ]
        );
        assert_eq!(
            splits[0].to_seasons()[1].released,
            Released::parse("2026-01-16")
        );
        // The Netflix group: its service, its names cleaned, a bare one
        // dropped.
        let names = |s: &SeasonSplit| -> Vec<Option<String>> {
            s.seasons.iter().map(|s| s.name.clone()).collect()
        };
        assert_eq!(splits[1].service.as_deref(), Some("Netflix"));
        assert!(!splits[1].arcs);
        assert_eq!(names(&splits[1]), [Some("Journey".to_owned()), None]);
        assert!(splits[2].arcs);
        assert_eq!(splits[2].service, None);
        assert_eq!(
            names(&splits[2]),
            [Some("Journey".to_owned()), Some("Exam".to_owned())]
        );
        // One season of more than a hundred episodes is a long run.
        let long = json!({"seasons": [{"season_number": 1, "episode_count": 148}]});
        assert!(Tmdb::own_split(&long).long);
    }

    #[test]
    fn a_groups_season_names_are_cleaned_as_on_the_phone() {
        let name = |text: &str| Tmdb::season_name(Some(text));
        assert_eq!(name("Hunter Exam Arc").as_deref(), Some("Hunter Exam"));
        assert_eq!(name("East Blue (1-61)").as_deref(), Some("East Blue"));
        assert_eq!(
            name("Monarch (Part One)").as_deref(),
            Some("Monarch (Part One)")
        );
        for bare in [
            "Season 3",
            "Temporada 3",
            "S03",
            "Cour 2",
            "12",
            " ",
            "Part 2 (13-24)",
        ] {
            assert_eq!(name(bare), None, "{bare}");
        }
        assert_eq!(Tmdb::season_name(None), None);
        assert_eq!(
            Tmdb::service_of(None, Some("Crunchyroll on Prime Video")).as_deref(),
            Some("Crunchyroll"),
            "the first of the services in the phone's order"
        );
    }

    #[test]
    fn the_own_split_is_the_season_list_and_a_group_is_not() {
        let tmdb = Tmdb::new("");
        assert!(tmdb.is_own_split(None));
        assert!(tmdb.is_own_split(Some(split::TMDB_SEASONS)));
        assert!(!tmdb.is_own_split(Some("tmdb:group:tv")));
        assert_eq!(Tmdb::show_of("tmdb:tv:7", None), Some("tmdb:tv:7"));
        assert_eq!(
            Tmdb::show_of("anilist:1", Some("tmdb:tv:7")),
            Some("tmdb:tv:7")
        );
        assert_eq!(Tmdb::show_of("anilist:1", None), None);
        // Another source's split means nothing here.
        assert_eq!(
            tmdb.split_seasons("tmdb:tv:7", split::ANILIST, None)
                .unwrap(),
            None
        );
    }

    /// The phone's "a split's seasons and episodes" and its `episodesFrom`
    /// case: a group's season has its episodes in the group's order,
    /// numbered from 1, and an anime season finds its episodes on the
    /// show by the day it started, give or take one.
    #[test]
    fn a_groups_episodes_are_numbered_from_one_and_a_season_is_found_by_its_start() {
        let group = Tmdb::parse_group(&phone_group("tv"));
        let day = |text: &str| Date::parse(text).unwrap();
        assert_eq!(
            group.seasons[1].episodes,
            [
                Episode {
                    number: 1,
                    title: Some("The Journey North".into()),
                    aired: Some(day("2026-01-16")),
                    runtime: Some(24),
                },
                Episode {
                    number: 2,
                    title: None,
                    aired: Some(day("2026-01-23")),
                    runtime: Some(24),
                },
            ]
        );
        assert_eq!(group.seasons.len(), 2, "no third season");
        // The search starts at the last season out by the start day.
        let season = |n: u32, date: &str| Season {
            season: n,
            released: Released::parse(date),
            status: None,
            fresh: None,
            manual: None,
        };
        let seasons = [
            season(1, "2023-09-29"),
            season(2, "2026-01-16"),
            season(3, ""),
        ];
        assert_eq!(Tmdb::first_season_by(&seasons, day("2024-01-05")), 0);
        assert_eq!(Tmdb::first_season_by(&seasons, day("2026-01-15")), 1);
        assert_eq!(Tmdb::first_season_by(&seasons, day("2023-01-01")), 0);
        // A day off, for time zones, is the same day; two are not.
        let read = &group.seasons[1].episodes;
        assert_eq!(Tmdb::aired_on(read, day("2026-01-22")), Some(1));
        assert_eq!(Tmdb::aired_on(read, day("2026-01-17")), Some(0));
        assert_eq!(Tmdb::aired_on(read, day("2026-01-20")), None);
    }
}
