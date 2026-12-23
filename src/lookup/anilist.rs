//! Anime from AniList's GraphQL API (`anilist_source.dart`). No key. Ids
//! are "anilist:21". The search carries everything the form needs for an
//! anime movie; an anime series (AniList's TV, TV short, ONA and OVA
//! formats) also gets its seasons with `details`, the same way a show
//! does.
//!
//! The seasons are the phone's, rule for rule (2026-12-05; its DESIGN.md
//! section 10c), since both apps write them into `library.json`: the
//! series' entries are walked back along AniList's prequel relations to
//! the first one, then forward along the sequels, by the phone's ranks
//! and its date guard ([`AniList::pick`]); every TV, TV short or ONA
//! entry is a season, and ARM (`arm`) maps each to its TMDB show and its
//! TVDB season, so consecutive entries of one TVDB season (a "Part 2")
//! fold into one season ([`AniList::season_groups`]). That is the
//! "anilist" split, the provider's own; "anilist:parts" is the entries
//! one by one, and the TMDB show's season list and episode groups are the
//! others (`split`). The later parts of a season still to come
//! (`season_parts`) are numbered in the own split.
//!
//! The TMDB show is ARM's for the series' first entry, else that entry
//! looked for on TMDB by title and year; the link is kept in
//! `anime_links.json`. The episodes are still read from that show's own
//! season list when there is one, else from the chain: "Episode N" with
//! the air dates of AniList's airing schedule. AniList allows about 30
//! requests a minute.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::arm::{Arm, ArmRow};
use super::http::{Http, int_at, objects_at, str_at};
use super::split::{self, SeasonSpan, SeasonSplit};
use super::store::JsonFile;
use super::text::{language_of_country, pick_by_title_and_year, strip_html};
use super::tmdb::Tmdb;
use super::{ComingSeasonPart, Episode, Failure, Hits, Match, Reply, ShowSeasons, Source};
use crate::clock::Timestamp;
use crate::model::{Date, EntryKind, MediaType, Released, Season};
use crate::public_rating::{Ask, Provider, PublicRating};

const API: &str = "https://graphql.anilist.co";
/// How long a "no TMDB match" is believed before TMDB is asked again.
const RETRY_AFTER: i64 = 14 * 86_400;
/// How far a prequel or sequel chain is followed, each way.
const MAX_HOPS: usize = 60;
/// How old a walked chain may be for the seasons and their coming parts:
/// a window left open for days still learns of a season or a part
/// announced since.
const CHAIN_AGE: i64 = 12 * 3_600;
/// How many episodes one season may hold before the chain is one long
/// run, and how long an entry may air without a count before it is.
const LONG_RUN: u32 = 100;
const LONG_RUN_DAYS: i64 = 730;
/// Episodes per airing-schedule page, and how many pages are read at most.
const SCHEDULE_PAGE: usize = 50;
const SCHEDULE_PAGES: usize = 10;

const FIELDS: &str = "id format title { romaji english } startDate { year month day } \
    description(asHtml: false) coverImage { large extraLarge } \
    studios(isMain: true) { nodes { name } } countryOfOrigin genres";
const NODE: &str = "id format status title { romaji english } startDate { year month day } \
    endDate { year month day } episodes duration";

fn search_query() -> String {
    format!(
        "query ($search: String, $perPage: Int) {{ Page(perPage: $perPage) {{ \
         media(search: $search, type: ANIME, sort: SEARCH_MATCH) {{ {FIELDS} }} }} }}"
    )
}

fn by_id_query() -> String {
    format!("query ($id: Int) {{ Media(id: $id, type: ANIME) {{ {FIELDS} }} }}")
}

/// An entry with its relations two deep, so a short chain costs one
/// request and a long one a request every two hops.
fn chain_query() -> String {
    format!(
        "query ($id: Int) {{ Media(id: $id, type: ANIME) {{ {NODE} relations {{ edges {{ \
         relationType node {{ {NODE} relations {{ edges {{ relationType node {{ {NODE} }} }} }} \
         }} }} }} }} }}"
    )
}

const RATING_QUERY: &str = "query ($id: Int) { Media(id: $id, type: ANIME) { averageScore } }";

const SCHEDULE_QUERY: &str = "query ($id: Int, $page: Int, $perPage: Int) { \
    Media(id: $id, type: ANIME) { airingSchedule(page: $page, perPage: $perPage) { \
    pageInfo { hasNextPage } nodes { episode airingAt } } } }";

/// One AniList entry in a prequel and sequel chain. `prequels` and
/// `sequels` are `None` until the entry was fetched with its relations.
#[derive(Debug, Clone, PartialEq)]
pub struct AniNode {
    pub id: i64,
    pub format: Option<String>,
    pub status: Option<String>,
    pub english: Option<String>,
    pub romaji: Option<String>,
    pub start: Option<Released>,
    pub episodes: Option<u32>,
    pub duration: Option<u32>,
    pub prequels: Option<Vec<i64>>,
    pub sequels: Option<Vec<i64>>,
    /// ARM's map of the entry: the TMDB show, the TVDB show and the TVDB
    /// season it is.
    pub tmdb: Option<String>,
    pub tvdb: Option<i64>,
    pub tvdb_season: Option<i64>,
}

impl AniNode {
    fn loaded(&self) -> bool {
        self.prequels.is_some()
    }

    pub fn is_series(&self) -> bool {
        AniList::kind_of(self.format.as_deref()) == Some(EntryKind::Series)
    }

    /// A TV, TV short or ONA entry, or a sequel announced without a
    /// format yet: what [`AniList::season_groups`] makes seasons of.
    pub fn is_season_entry(&self) -> bool {
        AniList::rank_of(self) < 2 && !self.is_recap()
    }

    /// A recap entry, by its title; left out of the seasons.
    pub fn is_recap(&self) -> bool {
        let text = format!(
            "{} {}",
            self.english.as_deref().unwrap_or_default(),
            self.romaji.as_deref().unwrap_or_default()
        )
        .to_lowercase();
        text.split(|c: char| !c.is_alphanumeric())
            .any(|w| w == "recap")
    }

    /// Whether a title of the entry ends by naming a later part of a
    /// season: "One Punch Man 3 Part 2", "… 2nd Cour", "… Part II". What
    /// folds an entry ARM has no TVDB season for yet (a part announced
    /// weeks ago) into the season before it.
    pub fn names_later_part(&self) -> bool {
        [self.english.as_deref(), self.romaji.as_deref()]
            .into_iter()
            .flatten()
            .any(|title| {
                let text = title.to_lowercase();
                let mut words = text
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|w| !w.is_empty())
                    .rev();
                let (Some(last), Some(before)) = (words.next(), words.next()) else {
                    return false;
                };
                let part = |w: &str| w == "part" || w == "cour";
                let later = |w: &str| {
                    matches!(w, "ii" | "iii" | "iv" | "2nd" | "3rd" | "4th")
                        || w.parse::<u32>().is_ok_and(|n| (2..=9).contains(&n))
                };
                (part(before) && later(last)) || (part(last) && later(before))
            })
    }
}

/// What Libri learned about an anime: its kind, the TMDB show its seasons
/// come from when one was found, and when it was last checked.
#[derive(Debug, Clone, PartialEq)]
struct Link {
    tmdb: Option<String>,
    kind: Option<EntryKind>,
    checked: Timestamp,
}

/// A chain and the second it was walked.
type Walked = (Arc<Vec<AniNode>>, i64);
/// The entries seen on a walk, by id.
type Nodes = HashMap<i64, AniNode>;

pub struct AniList {
    http: Http,
    tmdb: Option<Arc<Tmdb>>,
    arm: Option<Arm>,
    links_file: Option<JsonFile>,
    links: Mutex<HashMap<i64, Link>>,
    /// The chains walked this session, by any entry in them, each with
    /// the second it was walked.
    chains: Mutex<HashMap<i64, Walked>>,
}

impl AniList {
    pub fn new(tmdb: Option<Arc<Tmdb>>, cache: Option<&std::path::Path>) -> AniList {
        AniList {
            http: Http::new(Duration::from_secs(2)),
            tmdb,
            arm: Some(Arm::new(cache)),
            links_file: cache.map(|dir| JsonFile(dir.join("anime_links.json"))),
            links: Mutex::new(HashMap::new()),
            chains: Mutex::new(HashMap::new()),
        }
    }

    /// AniList and ARM answering from recorded answers, nothing kept in
    /// a file.
    #[cfg(test)]
    pub fn replaying(tmdb: Option<Arc<Tmdb>>, replay: super::http::Replay) -> AniList {
        AniList {
            http: Http::replaying(replay.clone()),
            arm: Some(Arm::replaying(replay)),
            ..AniList::new(tmdb, None)
        }
    }

    /// An AniList format as a kind: TV, TV short, ONA and OVA are a series
    /// (seasons, like a show); a movie, a special or a music video is a
    /// movie. `None` for no format, or one that is neither.
    pub fn kind_of(format: Option<&str>) -> Option<EntryKind> {
        match format? {
            "TV" | "TV_SHORT" | "ONA" | "OVA" => Some(EntryKind::Series),
            "MOVIE" | "SPECIAL" | "MUSIC" => Some(EntryKind::Movie),
            _ => None,
        }
    }

    fn query(&self, query: &str, variables: Value) -> Reply<Value> {
        let body = json!({"query": query, "variables": variables}).to_string();
        let response = self.http.post(
            API,
            &[
                ("Content-Type", "application/json"),
                ("Accept", "application/json"),
            ],
            &body,
        )?;
        // AniList answers 404 for an unknown id with an errors array.
        self.http.check(&response, &[200, 404])?;
        let json = response.object()?;
        match json.get("data").filter(|d| d.is_object()) {
            Some(data) => Ok(data.clone()),
            None => Err(Failure {
                kind: super::FailureKind::Other,
                status: Some(response.status),
                message: objects_at(&json, "errors")
                    .next()
                    .and_then(|e| str_at(e, "message"))
                    .unwrap_or("no data")
                    .to_owned(),
            }),
        }
    }

    fn date(value: &Value) -> Option<Released> {
        let year = u16::try_from(int_at(value, "year")?).ok()?;
        Some(Released {
            year,
            month: int_at(value, "month").and_then(|m| u8::try_from(m).ok()),
            day: int_at(value, "day").and_then(|d| u8::try_from(d).ok()),
        })
    }

    fn hit(media: &Value) -> Option<Match> {
        let id = int_at(media, "id")?;
        let titles = &media["title"];
        let title = str_at(titles, "english").or_else(|| str_at(titles, "romaji"))?;
        let studios: Vec<String> = objects_at(&media["studios"], "nodes")
            .filter_map(|s| str_at(s, "name"))
            .map(str::to_owned)
            .collect();
        let cover = &media["coverImage"];
        Some(Match {
            released: AniList::date(&media["startDate"]),
            creator: (!studios.is_empty()).then(|| studios.join(", ")),
            companies: studios,
            description: strip_html(str_at(media, "description").unwrap_or_default()),
            tags: super::http::strings_at(media, "genres")
                .map(str::to_owned)
                .collect(),
            kind: AniList::kind_of(str_at(media, "format")),
            language: language_of_country(str_at(media, "countryOfOrigin")).map(str::to_owned),
            cover_url: str_at(cover, "large").map(str::to_owned),
            large_cover_url: str_at(cover, "extraLarge").map(str::to_owned),
            ..Match::new(MediaType::Anime, title, format!("anilist:{id}"))
        })
    }

    fn search_hits(&self, query: &str, limit: usize) -> Reply<Vec<Match>> {
        let data = self.query(&search_query(), json!({"search": query, "perPage": limit}))?;
        Ok(objects_at(&data["Page"], "media")
            .filter_map(AniList::hit)
            .collect())
    }

    /// The answer to [`RATING_QUERY`] as a score out of 10.
    pub fn rating_from(data: &Value) -> Option<PublicRating> {
        let score = data["Media"]["averageScore"].as_f64()?;
        PublicRating::new(Provider::AniList, score / 10.0)
    }

    fn parse(source: &str) -> Reply<i64> {
        source
            .strip_prefix("anilist:")
            .and_then(|id| id.parse().ok())
            .ok_or_else(|| Failure::other(format!("not an AniList id: {source}")))
    }

    // Seasons.

    /// Parses an entry and, when its relations came with it, the entries
    /// they point at, into `nodes`. An entry seen with its relations is
    /// kept over the same one seen without.
    pub fn parse_node(media: &Value, nodes: &mut HashMap<i64, AniNode>) -> Option<AniNode> {
        let id = int_at(media, "id")?;
        let titles = &media["title"];
        let (mut prequels, mut sequels) = (None, None);
        if let Some(relations) = media.get("relations").filter(|r| r.is_object()) {
            let (mut p, mut s) = (Vec::new(), Vec::new());
            for edge in objects_at(relations, "edges") {
                let Some(related) = edge.get("node").filter(|n| n.is_object()) else {
                    continue;
                };
                let Some(related) = AniList::parse_node(related, nodes) else {
                    continue;
                };
                match str_at(edge, "relationType") {
                    Some("PREQUEL") => p.push(related.id),
                    Some("SEQUEL") => s.push(related.id),
                    _ => {}
                }
            }
            prequels = Some(p);
            sequels = Some(s);
        }
        let parsed = AniNode {
            id,
            format: str_at(media, "format").map(str::to_owned),
            status: str_at(media, "status").map(str::to_owned),
            english: str_at(titles, "english").map(str::to_owned),
            romaji: str_at(titles, "romaji").map(str::to_owned),
            start: AniList::date(&media["startDate"]),
            episodes: int_at(media, "episodes").and_then(|e| u32::try_from(e).ok()),
            duration: int_at(media, "duration").and_then(|d| u32::try_from(d).ok()),
            prequels,
            sequels,
            tmdb: None,
            tvdb: None,
            tvdb_season: None,
        };
        let keep = nodes
            .get(&id)
            .is_none_or(|known| !known.loaded() || parsed.loaded());
        if keep {
            nodes.insert(id, parsed);
        }
        nodes.get(&id).cloned()
    }

    /// How much a related entry is wanted as the next in a chain: a TV
    /// season over a TV short or an ONA, those over an OVA, and any series
    /// over a movie or a special. A sequel announced before AniList gives
    /// it a format counts as a TV short: it is a season, not a special
    /// (the phone's `_rank`).
    fn rank(format: Option<&str>, status: Option<&str>) -> u8 {
        match format {
            Some("TV") => 0,
            Some("TV_SHORT" | "ONA") => 1,
            Some("OVA") => 2,
            None if status == Some("NOT_YET_RELEASED") => 1,
            _ => 3,
        }
    }

    fn rank_of(node: &AniNode) -> u8 {
        AniList::rank(node.format.as_deref(), node.status.as_deref())
    }

    /// Whether `node` starts before (or, with `before` false, after) `of`,
    /// as far as both dates go; undated entries pass.
    fn in_order(node: &AniNode, of: &AniNode, before: bool) -> bool {
        let (Some(a), Some(b)) = (node.start, of.start) else {
            return true;
        };
        let (x, y) = (a.available_from(), b.available_from());
        if before { x <= y } else { x >= y }
    }

    /// Among related entries, the one [`AniList::rank`] wants most (a TV
    /// sequel over a recap movie), the first of equals; among them only
    /// those that come `before` or after the entry they relate to, when
    /// both are dated: AniList lists One Piece's 2024 MONSTERS short as
    /// its prequel, and a chain that followed it would make MONSTERS
    /// season 1 (the phone's `_pick`).
    fn pick(ids: &[i64], nodes: &HashMap<i64, AniNode>, of: &AniNode, before: bool) -> Option<i64> {
        let mut best = None;
        let mut best_rank = 4;
        for id in ids {
            let Some(node) = nodes.get(id) else {
                continue;
            };
            if !AniList::in_order(node, of, before) {
                continue;
            }
            let rank = AniList::rank_of(node);
            if rank < best_rank {
                best = Some(*id);
                best_rank = rank;
            }
        }
        best
    }

    /// The chain of entries the anime `id` is part of, first to last,
    /// walked back along the prequels and forward along the sequels;
    /// `load` gives an entry with its relations. A movie, a special or
    /// anything else that is not a series is its own chain.
    pub fn walk(
        id: i64,
        load: &mut dyn FnMut(i64, &mut Nodes) -> Reply<AniNode>,
    ) -> Reply<Vec<AniNode>> {
        let mut nodes: HashMap<i64, AniNode> = HashMap::new();
        let mut current = load(id, &mut nodes)?;
        if !current.is_series() {
            return Ok(vec![current]);
        }
        let mut behind = vec![id];
        for _ in 0..MAX_HOPS {
            let prequels = current.prequels.as_deref().unwrap_or_default();
            let Some(previous) = AniList::pick(prequels, &nodes, &current, true) else {
                break;
            };
            if behind.contains(&previous) {
                break;
            }
            behind.push(previous);
            current = load(previous, &mut nodes)?;
        }
        let mut chain = vec![current.clone()];
        let mut ahead = vec![current.id];
        for _ in 0..MAX_HOPS {
            let sequels = current.sequels.as_deref().unwrap_or_default();
            let Some(next) = AniList::pick(sequels, &nodes, &current, false) else {
                break;
            };
            if ahead.contains(&next) {
                break;
            }
            ahead.push(next);
            current = load(next, &mut nodes)?;
            chain.push(current.clone());
        }
        Ok(chain)
    }

    /// `chain` with ARM's map on each season entry; once ARM cannot be
    /// asked (offline, rate limited) the rest stay unmapped, and the next
    /// walk asks again (the phone's `_mapped`).
    pub fn mapped(chain: Vec<AniNode>, row: &mut dyn FnMut(i64) -> Reply<ArmRow>) -> Vec<AniNode> {
        let mut reachable = true;
        chain
            .into_iter()
            .map(|mut node| {
                if node.is_season_entry() && reachable {
                    match row(node.id) {
                        Ok(found) => {
                            node.tmdb = found.tmdb;
                            node.tvdb = found.tvdb;
                            node.tvdb_season = found.tvdb_season;
                        }
                        Err(_) => reachable = false,
                    }
                }
                node
            })
            .collect()
    }

    /// The chain of `id`, walked now unless it was walked this session.
    fn chain(&self, id: i64) -> Reply<Arc<Vec<AniNode>>> {
        self.chain_within(id, None)
    }

    /// The chain of `id`; one walked more than `age` seconds ago is
    /// walked again.
    fn chain_within(&self, id: i64, age: Option<i64>) -> Reply<Arc<Vec<AniNode>>> {
        let now = Timestamp::now().0;
        if let Some((chain, walked)) = self
            .chains
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            && age.is_none_or(|age| now - walked < age)
        {
            return Ok(chain.clone());
        }
        let mut load = |id: i64, nodes: &mut HashMap<i64, AniNode>| -> Reply<AniNode> {
            if let Some(known) = nodes.get(&id).filter(|n| n.loaded()) {
                return Ok(known.clone());
            }
            let data = self.query(&chain_query(), json!({"id": id}))?;
            let media = &data["Media"];
            if !media.is_object() || int_at(media, "id").is_none() {
                return Err(Failure::other(format!("no anime {id}")));
            }
            AniList::parse_node(media, nodes).ok_or_else(|| Failure::other("no anime"))
        };
        let mut chain = AniList::walk(id, &mut load)?;
        if let Some(arm) = &self.arm {
            chain = AniList::mapped(chain, &mut |id| arm.row(id));
        }
        let chain = Arc::new(chain);
        let mut chains = self.chains.lock().unwrap_or_else(|e| e.into_inner());
        for node in chain.iter() {
            chains.insert(node.id, (chain.clone(), now));
        }
        chains.insert(id, (chain.clone(), now));
        Ok(chain)
    }

    /// The entries of a chain that are seasons, each a group of the parts
    /// that make one season: TV, TV short and ONA entries, recaps left
    /// out, and consecutive entries ARM maps to the same TVDB season
    /// folded into one (Attack on Titan's Season 3 and Season 3 Part 2);
    /// an entry ARM has no TVDB season for yet folds into the season
    /// before it when its title names a later part
    /// ([`AniNode::names_later_part`]) and ARM does map that season, so a
    /// part just announced is never a season of its own until ARM maps
    /// it; with ARM out of reach nothing folds.
    /// A chain with none of those (a series made only of OVAs) has its
    /// OVAs as seasons, one each (the phone's `seasonGroups`).
    pub fn season_groups(chain: &[AniNode]) -> Vec<Vec<&AniNode>> {
        let entries: Vec<&AniNode> = chain.iter().filter(|n| n.is_season_entry()).collect();
        if entries.is_empty() {
            let ovas = chain
                .iter()
                .filter(|n| n.format.as_deref() == Some("OVA") && !n.is_recap());
            return ovas.map(|node| vec![node]).collect();
        }
        let mut groups: Vec<Vec<&AniNode>> = Vec::new();
        for node in entries {
            match groups.last_mut() {
                Some(last)
                    if (node.tvdb.is_some()
                        && node.tvdb_season.is_some()
                        && last[0].tvdb == node.tvdb
                        && last[0].tvdb_season == node.tvdb_season)
                        || (node.tvdb_season.is_none()
                            && last[0].tvdb_season.is_some()
                            && node.names_later_part()) =>
                {
                    last.push(node);
                }
                _ => groups.push(vec![node]),
            }
        }
        groups
    }

    /// The parts of a series' seasons still to come on `today`: in each
    /// season group with a part out, every later part not out yet that
    /// AniList dates, numbered within the season. A season with no part
    /// out is an announced season already, not a part (the phone's
    /// `seasonParts`).
    pub fn coming_parts(chain: &[AniNode], today: Date) -> Vec<ComingSeasonPart> {
        let mut parts = Vec::new();
        for (i, group) in AniList::season_groups(chain).iter().enumerate() {
            if !group[0].start.is_some_and(|s| s.is_released_on(today)) {
                continue;
            }
            for (j, node) in group.iter().enumerate().skip(1) {
                if node.status.as_deref() != Some("NOT_YET_RELEASED") {
                    continue;
                }
                if let Some(released) = node.start.filter(|s| !s.is_released_on(today)) {
                    parts.push(ComingSeasonPart {
                        season: i as u32 + 1,
                        part: j as u32 + 1,
                        released,
                    });
                }
            }
        }
        parts
    }

    /// The season entries one by one, parts not folded.
    pub fn season_entries(chain: &[AniNode]) -> Vec<&AniNode> {
        AniList::season_groups(chain)
            .into_iter()
            .flatten()
            .collect()
    }

    /// One season per group, dated by its first part's start (the phone's
    /// `chainSeasons`).
    pub fn chain_seasons(chain: &[AniNode]) -> Vec<Season> {
        let groups = AniList::season_groups(chain);
        AniList::listed(groups.iter().map(|group| group[0]).collect())
    }

    /// The seasons these entries start, numbered in their order. One
    /// without a date is listed while it is announced, or when a later one
    /// is dated; AniList calls the rest canceled, finished or airing, and
    /// their numbers stay theirs.
    fn listed(starts: Vec<&AniNode>) -> Vec<Season> {
        let last = starts.iter().rposition(|node| node.start.is_some());
        let announced =
            |node: &AniNode| matches!(node.status.as_deref(), None | Some("NOT_YET_RELEASED"));
        starts
            .iter()
            .enumerate()
            .filter(|(i, node)| node.start.is_some() || Some(*i) < last || announced(node))
            .map(|(i, node)| season(i, node.start))
            .collect()
    }

    /// The episodes of a group: the parts' counts added up as far as they
    /// are known; `None` when the first part's is not.
    fn group_episodes(group: &[&AniNode]) -> Option<u32> {
        group[0].episodes?;
        Some(group.iter().filter_map(|node| node.episodes).sum())
    }

    /// A long run: one season (one entry, or the parts of one) of more
    /// than 100 episodes, or still airing with no count after two years
    /// (One Piece). Streaming services show such an anime by story arc,
    /// so its automatic split is TMDB's arcs (the phone's `isLongRun`).
    pub fn is_long_run(groups: &[Vec<&AniNode>], today: Date) -> bool {
        let [group] = groups else {
            return false;
        };
        if let Some(episodes) = AniList::group_episodes(group) {
            return episodes > LONG_RUN;
        }
        let airing = group.last().and_then(|n| n.status.as_deref()) == Some("RELEASING");
        airing
            && group[0]
                .start
                .is_some_and(|s| s.available_from().days_until(today) > LONG_RUN_DAYS)
    }

    /// The chain's seasons with their episode counts: the "anilist"
    /// split, parts folded.
    pub fn chain_spans(chain: &[AniNode]) -> Vec<SeasonSpan> {
        AniList::season_groups(chain)
            .iter()
            .enumerate()
            .map(|(i, group)| {
                SeasonSpan::new(i as u32 + 1, AniList::group_episodes(group), group[0].start)
            })
            .collect()
    }

    /// Every season entry its own season: the "anilist:parts" split.
    pub fn part_spans(chain: &[AniNode]) -> Vec<SeasonSpan> {
        AniList::season_entries(chain)
            .iter()
            .enumerate()
            .map(|(i, node)| SeasonSpan::new(i as u32 + 1, node.episodes, node.start))
            .collect()
    }

    /// The chain's own split: its seasons with the parts folded, marked
    /// long for a long run.
    fn own_split(chain: &[AniNode], today: Date) -> SeasonSplit {
        SeasonSplit {
            long: AniList::is_long_run(&AniList::season_groups(chain), today),
            ..SeasonSplit::new(split::ANILIST, AniList::chain_spans(chain))
        }
    }

    /// The chain's split first, then its parts one by one when that
    /// differs (the phone's `seasonSplits`, before TMDB's).
    pub fn chain_splits(chain: &[AniNode], today: Date) -> Vec<SeasonSplit> {
        let groups = AniList::season_groups(chain);
        if groups.is_empty() {
            return Vec::new();
        }
        let mut splits = vec![AniList::own_split(chain, today)];
        if groups.iter().any(|g| g.len() > 1) {
            splits.push(SeasonSplit::new(
                split::ANILIST_PARTS,
                AniList::part_spans(chain),
            ));
        }
        splits
    }

    /// A title without a year a database tacks on to tell remakes apart:
    /// "Hunter x Hunter (2011)" is "Hunter x Hunter" (the phone's
    /// `withoutYear`).
    pub fn without_year(title: &str) -> &str {
        let trimmed = title.trim_end();
        let Some(open) = trimmed.rfind('(') else {
            return title;
        };
        let year = trimmed[open + 1..].strip_suffix(')');
        if year.is_some_and(|y| y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit())) {
            trimmed[..open].trim_end()
        } else {
            title
        }
    }

    /// The TMDB show the series' other splits are read from: the entry's
    /// own (`linked`, its `tmdb`), else ARM's for the series' first
    /// entry, else the one the series matched; `None` without one, or
    /// without TMDB set up (the phone's `_tmdbShow`).
    fn tmdb_show(&self, id: i64, linked: Option<&str>) -> Reply<Option<String>> {
        if !self.tmdb_ready() {
            return Ok(None);
        }
        if let Some(linked) = linked {
            return Ok(Some(linked.to_owned()));
        }
        let chain = self.chain_within(id, Some(CHAIN_AGE))?;
        if let Some(show) = chain.first().and_then(|root| root.tmdb.clone()) {
            return Ok(Some(show));
        }
        Ok(self.link(id)?.tmdb)
    }

    fn tmdb_ready(&self) -> bool {
        self.tmdb.as_ref().is_some_and(|t| t.is_configured())
    }

    fn read_link(&self, id: i64) -> Option<Link> {
        if let Some(link) = self
            .links
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
        {
            return Some(link.clone());
        }
        let json = self.links_file.as_ref()?.read()?;
        let link = json.get(id.to_string())?;
        let checked = Timestamp::parse(str_at(link, "checked")?)?;
        Some(Link {
            tmdb: str_at(link, "tmdb").map(str::to_owned),
            kind: match str_at(link, "kind") {
                Some("series") => Some(EntryKind::Series),
                Some("movie") => Some(EntryKind::Movie),
                _ => None,
            },
            checked,
        })
    }

    fn write_link(&self, id: i64, link: Link) {
        if let Some(file) = &self.links_file {
            let mut json = file
                .read()
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({}));
            json[id.to_string()] = json!({
                "tmdb": link.tmdb,
                "kind": link.kind.map(|k| match k {
                    EntryKind::Series => "series",
                    EntryKind::Movie => "movie",
                    EntryKind::Album => "album",
                    EntryKind::Song => "song",
                }),
                "checked": link.checked.to_rfc3339(),
            });
            let _ = file.write(&json);
        }
        self.links
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, link);
    }

    /// The anime's kind and the TMDB show of its chain (ARM's for the
    /// first entry, else that entry matched by title and year), from the
    /// store when it was answered before (a match for good, a miss for
    /// two weeks), else from AniList, ARM and TMDB now. Nothing is stored when
    /// TMDB gave no answer, so it is asked again.
    fn link(&self, id: i64) -> Reply<Link> {
        let now = Timestamp::now();
        if let Some(stored) = self.read_link(id)
            && (stored.tmdb.is_some()
                || stored.kind == Some(EntryKind::Movie)
                || now.0 - stored.checked.0 < RETRY_AFTER)
        {
            return Ok(stored);
        }
        let chain = self.chain(id)?;
        let entry = chain.iter().find(|n| n.id == id).or(chain.first());
        let kind = AniList::kind_of(entry.and_then(|n| n.format.as_deref()));
        let mut linked = chain.first().and_then(|root| root.tmdb.clone());
        if linked.is_none()
            && kind == Some(EntryKind::Series)
            && let (Some(tmdb), Some(root)) = (&self.tmdb, chain.first())
            && tmdb.is_configured()
        {
            for title in [root.english.as_deref(), root.romaji.as_deref()]
                .into_iter()
                .flatten()
            {
                if let Some(hit) = tmdb.match_title(
                    AniList::without_year(title),
                    MediaType::Shows,
                    root.start.map(|r| r.year),
                    None,
                )? {
                    linked = Some(hit.source);
                    break;
                }
            }
        }
        let link = Link {
            tmdb: linked,
            kind,
            checked: now,
        };
        self.write_link(id, link.clone());
        Ok(link)
    }

    /// One entry's episodes, numbered from 1 (the phone's
    /// `_nodeEpisodes`): as many as AniList counts, else as many as its
    /// airing schedule lists; dated by the `schedule`, else by TMDB's
    /// episode, else, for a finished entry, the entry's start; titled and
    /// timed by `titled`, TMDB's episodes from the one that aired on the
    /// entry's start day, "Episode N" with the entry's episode length
    /// without them.
    pub fn node_episodes(
        node: &AniNode,
        titled: &[Episode],
        schedule: &HashMap<u32, Date>,
    ) -> Vec<Episode> {
        let count = node
            .episodes
            .unwrap_or_else(|| schedule.keys().copied().max().unwrap_or(0));
        let finished = (node.status.as_deref() == Some("FINISHED"))
            .then(|| node.start.map(|r| r.available_from()))
            .flatten();
        (1..=count)
            .map(|n| {
                let from_tmdb = titled.get(n as usize - 1);
                Episode {
                    number: n,
                    title: from_tmdb.and_then(|e| e.title.clone()),
                    aired: schedule
                        .get(&n)
                        .copied()
                        .or(from_tmdb.and_then(|e| e.aired))
                        .or(finished),
                    runtime: from_tmdb.and_then(|e| e.runtime).or(node.duration),
                }
            })
            .collect()
    }

    /// Whether a finished entry needs no airing schedule: TMDB dates
    /// every one of its episodes.
    fn dated_by(node: &AniNode, titled: &[Episode]) -> bool {
        node.status.as_deref() == Some("FINISHED")
            && node
                .episodes
                .is_some_and(|known| titled.len() >= known as usize)
            && titled.iter().all(|e| e.aired.is_some())
    }

    /// The air dates AniList's airing schedule has for the entry, by
    /// episode number.
    fn schedule(&self, node: &AniNode) -> Reply<HashMap<u32, Date>> {
        let mut schedule: HashMap<u32, Date> = HashMap::new();
        for page in 1..=SCHEDULE_PAGES {
            let data = self.query(
                SCHEDULE_QUERY,
                json!({"id": node.id, "page": page, "perPage": SCHEDULE_PAGE}),
            )?;
            let airing = &data["Media"]["airingSchedule"];
            for item in objects_at(airing, "nodes") {
                if let (Some(episode), Some(at)) =
                    (int_at(item, "episode"), int_at(item, "airingAt"))
                    && let Ok(number) = u32::try_from(episode)
                {
                    schedule.insert(number, Date::from_days(at.div_euclid(86_400)));
                }
            }
            if airing["pageInfo"]["hasNextPage"] != Value::Bool(true) {
                break;
            }
        }
        Ok(schedule)
    }

    /// The show a chain entry's TMDB episodes are on: the entry's own
    /// when ARM maps it to another show than the series' first entry
    /// (Naruto's seasons on Naruto Shippuden), else the entry's TMDB show
    /// (`linked`), else the series'.
    fn episodes_show(
        &self,
        id: i64,
        node: &AniNode,
        root: &AniNode,
        linked: Option<&str>,
    ) -> Option<String> {
        match &node.tmdb {
            Some(own) if node.tmdb != root.tmdb => Some(own.clone()),
            _ => self.tmdb_show(id, linked).ok().flatten(),
        }
    }

    /// TMDB's episodes for the chain entry `node`, `count` of them from
    /// the one that aired on its start day; none when there is no show or
    /// no such episode, or TMDB cannot answer now (the titles are a
    /// bonus: the episodes still come from AniList).
    fn tmdb_episodes(
        &self,
        id: i64,
        node: &AniNode,
        root: &AniNode,
        count: u32,
        linked: Option<&str>,
    ) -> Vec<Episode> {
        let Some(start) = node.start.filter(|s| s.day.is_some() && count > 0) else {
            return Vec::new();
        };
        let (Some(provider), true) = (&self.tmdb, self.tmdb_ready()) else {
            return Vec::new();
        };
        let Some(show) = self.episodes_show(id, node, root, linked) else {
            return Vec::new();
        };
        provider
            .episodes_from(&show, start.available_from(), count as usize)
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    /// One entry's episodes, asked of TMDB and AniList.
    fn episodes_of(
        &self,
        id: i64,
        node: &AniNode,
        root: &AniNode,
        linked: Option<&str>,
    ) -> Reply<Vec<Episode>> {
        let mut titled = match node.episodes {
            Some(known) => self.tmdb_episodes(id, node, root, known, linked),
            None => Vec::new(),
        };
        let schedule = if AniList::dated_by(node, &titled) {
            HashMap::new()
        } else {
            self.schedule(node)?
        };
        if node.episodes.is_none() {
            let count = schedule.keys().copied().max().unwrap_or(0);
            titled = self.tmdb_episodes(id, node, root, count, linked);
        }
        Ok(AniList::node_episodes(node, &titled, &schedule))
    }
}

/// The `i`th season of a chain, dated.
fn season(i: usize, released: Option<Released>) -> Season {
    Season {
        season: i as u32 + 1,
        released,
        status: None,
        fresh: None,
        manual: None,
    }
}

/// Whether AniList marks the chain's last entry canceled.
fn canceled(chain: &[AniNode]) -> bool {
    chain
        .last()
        .is_some_and(|n| n.status.as_deref() == Some("CANCELLED"))
}

/// What `link_check` reads of an anime, and the anime a MyAnimeList id
/// stands for.
const LINK_QUERY: &str = "query ($id: Int) { Media(id: $id, type: ANIME) { id idMal \
    title { english romaji } format startDate { year month day } duration \
    studios(isMain: true) { nodes { name } } coverImage { extraLarge } } }";
const MAL_QUERY: &str = "query ($mal: Int) { Page(perPage: 5) { \
    media(idMal: $mal, type: ANIME) { id idMal } } }";

impl Source for AniList {
    fn id(&self) -> &'static str {
        "anilist"
    }

    fn name(&self) -> &'static str {
        "AniList"
    }

    fn types(&self) -> &'static [MediaType] {
        &[MediaType::Anime]
    }

    fn search(&self, query: &str, _media: MediaType, limit: usize) -> Reply<Hits> {
        Ok(Hits::of(self.search_hits(query, limit)?))
    }

    fn match_title(
        &self,
        title: &str,
        _media: MediaType,
        year: Option<u16>,
        _creator: Option<&str>,
    ) -> Reply<Option<Match>> {
        let hits = self.search_hits(title, 5)?;
        Ok(
            pick_by_title_and_year(&hits, title, year, |m| &m.title, Match::year)
                .map(|i| hits[i].clone()),
        )
    }

    /// A series gets its seasons, as a show does from TMDB, in the split
    /// Libri picks on its own (the chain's, or its TMDB show's arcs for a
    /// long run); a movie is complete from the search.
    fn details(&self, found: &Match) -> Reply<Match> {
        if found.kind != Some(EntryKind::Series) {
            return Ok(found.clone());
        }
        let chain = self.chain_within(AniList::parse(&found.source)?, Some(CHAIN_AGE))?;
        let own = AniList::own_split(&chain, Date::today());
        let (seasons, from) = split::for_new_entry(&own, AniList::chain_seasons(&chain), || {
            self.season_splits(&found.source, None)
        });
        let mut full = found.clone();
        full.seasons = seasons;
        full.seasons_from = Some(from);
        // The show the episode titles and the other splits come from,
        // which a pick writes as the entry's `tmdb` (the phone's
        // `LookupMatch.tmdb`); TMDB not answering leaves it out.
        full.tmdb = self
            .tmdb_show(AniList::parse(&found.source)?, None)
            .ok()
            .flatten();
        Ok(full)
    }

    /// The record alone; null under "Media" for an id AniList does not
    /// have.
    fn raw_record(&self, source: &str) -> Reply<Value> {
        let id = AniList::parse(source)?;
        let mut data = self.query(LINK_QUERY, json!({"id": id}))?;
        let cover = data["Media"]["coverImage"]["extraLarge"].clone();
        if cover.is_string() {
            data["Media"][super::RAW_COVER] = cover;
        }
        Ok(data)
    }

    /// The anime with a MyAnimeList id.
    fn raw_by(&self, external: &str, _media: MediaType) -> Reply<Value> {
        let mal = external.strip_prefix("mal:");
        let Some(mal) = mal.and_then(|id| id.parse::<i64>().ok()) else {
            return Ok(Value::Null);
        };
        self.query(MAL_QUERY, json!({"mal": mal}))
    }

    /// A series' seasons, one per season group of its AniList chain
    /// ([`AniList::season_groups`]). A movie has none.
    fn seasons(&self, source: &str) -> Reply<Option<ShowSeasons>> {
        let id = AniList::parse(source)?;
        let link = self.link(id)?;
        if link.kind == Some(EntryKind::Movie) {
            return Ok(Some(ShowSeasons {
                seasons: Vec::new(),
                canceled: false,
                kind: link.kind,
            }));
        }
        let chain = self.chain_within(id, Some(CHAIN_AGE))?;
        Ok(Some(ShowSeasons {
            seasons: AniList::chain_seasons(&chain),
            canceled: canceled(&chain),
            kind: link.kind,
        }))
    }

    /// The chain's split first (parts folded; marked long for a long
    /// run), then its parts one by one when that differs, then the TMDB
    /// show's season list and its episode groups; TMDB not answering
    /// leaves AniList's alone. A movie has no splits.
    fn season_splits(&self, source: &str, tmdb: Option<&str>) -> Reply<Option<Vec<SeasonSplit>>> {
        let id = AniList::parse(source)?;
        let chain = self.chain_within(id, Some(CHAIN_AGE))?;
        let mut splits = AniList::chain_splits(&chain, Date::today());
        if splits.is_empty() {
            return Ok(Some(splits));
        }
        // The other splits are a bonus: the chain's stands.
        if let (Ok(Some(show)), Some(provider)) = (self.tmdb_show(id, tmdb), &self.tmdb)
            && let Ok(Some(found)) = provider.season_splits(&show, None)
        {
            splits.extend(found);
        }
        Ok(Some(splits))
    }

    /// "anilist": the chain's seasons; "anilist:parts": its entries one
    /// by one; a TMDB split: that show's, through TMDB, with the kind
    /// series. `None` when there is no TMDB show.
    fn split_seasons(
        &self,
        source: &str,
        from: &str,
        tmdb: Option<&str>,
    ) -> Reply<Option<ShowSeasons>> {
        if from == split::ANILIST {
            return self.seasons(source);
        }
        let id = AniList::parse(source)?;
        if from == split::ANILIST_PARTS {
            let chain = self.chain_within(id, Some(CHAIN_AGE))?;
            return Ok(Some(ShowSeasons {
                seasons: AniList::listed(AniList::season_entries(&chain)),
                canceled: canceled(&chain),
                kind: Some(EntryKind::Series),
            }));
        }
        let (Some(show), Some(provider)) = (self.tmdb_show(id, tmdb)?, &self.tmdb) else {
            return Ok(None);
        };
        Ok(provider
            .split_seasons(&show, from, None)?
            .map(|found| ShowSeasons {
                kind: Some(EntryKind::Series),
                ..found
            }))
    }

    /// The episodes of the `season`th season of the chain: its parts'
    /// one after the other, numbered on (in the "anilist:parts" split,
    /// the `season`th entry's alone), with TMDB's titles where its show
    /// has an episode on the entry's start day. In one of the TMDB show's
    /// splits (`from` "tmdb:seasons" or a group), the episodes are TMDB's
    /// for that split's season (the phone's `seasonEpisodes`).
    fn season_episodes(
        &self,
        source: &str,
        season: u32,
        tmdb: Option<&str>,
        from: Option<&str>,
    ) -> Reply<Option<Vec<Episode>>> {
        let id = AniList::parse(source)?;
        if let Some(from) = from.filter(|from| !from.starts_with(split::ANILIST)) {
            let (Some(show), Some(provider)) = (self.tmdb_show(id, tmdb)?, &self.tmdb) else {
                return Ok(Some(Vec::new()));
            };
            return provider.season_episodes(&show, season, None, Some(from));
        }
        let chain = self.chain_within(id, Some(CHAIN_AGE))?;
        let groups = if from == Some(split::ANILIST_PARTS) {
            let entries = AniList::season_entries(&chain);
            entries.into_iter().map(|node| vec![node]).collect()
        } else {
            AniList::season_groups(&chain)
        };
        let Some(group) = (season as usize)
            .checked_sub(1)
            .and_then(|at| groups.get(at))
        else {
            return Ok(Some(Vec::new()));
        };
        let mut episodes: Vec<Episode> = Vec::new();
        for node in group {
            let part = self.episodes_of(id, node, &chain[0], tmdb)?;
            let before = episodes.len() as u32;
            episodes.extend(part.into_iter().map(|episode| Episode {
                number: before + episode.number,
                ..episode
            }));
        }
        Ok(Some(episodes))
    }

    fn season_parts(&self, source: &str, today: Date) -> Reply<Vec<ComingSeasonPart>> {
        let chain = self.chain_within(AniList::parse(source)?, Some(CHAIN_AGE))?;
        Ok(AniList::coming_parts(&chain, today))
    }

    fn is_own_split(&self, from: Option<&str>) -> bool {
        matches!(from, None | Some(split::ANILIST))
    }

    /// `averageScore` (out of 100) as a score out of 10, the anime's
    /// rating when TMDB has none: the entry's own, else the one a search
    /// by title and year finds.
    fn public_rating(&self, ask: &Ask) -> Reply<Option<PublicRating>> {
        let linked = ask
            .source_from("anilist")
            .and_then(|s| AniList::parse(s).ok());
        let id = match linked {
            Some(id) => id,
            None if !ask.is_clear() => return Ok(None),
            None => match self.match_title(&ask.title, ask.media, ask.year, None)? {
                Some(hit) => AniList::parse(&hit.source)?,
                None => return Ok(None),
            },
        };
        let data = self.query(RATING_QUERY, json!({"id": id}))?;
        Ok(AniList::rating_from(&data))
    }

    fn cover_url(&self, source: &str, _media: MediaType) -> Reply<Option<String>> {
        let data = self.query(&by_id_query(), json!({"id": AniList::parse(source)?}))?;
        let cover = &data["Media"]["coverImage"];
        Ok(str_at(cover, "extraLarge")
            .or_else(|| str_at(cover, "large"))
            .map(str::to_owned))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_average_score_is_shown_out_of_ten() {
        let rating =
            AniList::rating_from(&json!({"Media": {"averageScore": 86}})).expect("a rating");
        assert_eq!(
            (rating.provider, rating.score_text(), rating.scale_text()),
            (Provider::AniList, "8.6".into(), "/ 10".into())
        );
        assert_eq!(
            AniList::rating_from(&json!({"Media": {"averageScore": null}})),
            None
        );
        assert_eq!(AniList::rating_from(&json!({"Media": null})), None);
    }

    #[test]
    fn a_media_record_becomes_a_match_with_its_kind_and_language() {
        let media: Value = serde_json::from_str(
            r#"{"id": 457, "format": "TV", "title": {"romaji": "Mushishi", "english": null},
                "startDate": {"year": 2005, "month": 10, "day": 23}, "description": "Ginko<br>wanders.",
                "coverImage": {"large": "l.jpg", "extraLarge": "xl.jpg"},
                "studios": {"nodes": [{"name": "Artland"}]}, "countryOfOrigin": "JP", "genres": ["Fantasy"]}"#,
        )
        .unwrap();
        let found = AniList::hit(&media).unwrap();
        assert_eq!(found.source, "anilist:457");
        assert_eq!(
            found.title, "Mushishi",
            "romaji when there is no English title"
        );
        assert_eq!(found.kind, Some(EntryKind::Series));
        assert_eq!(found.description, "Ginko\nwanders.");
        assert_eq!(found.language.as_deref(), Some("ja"));
        assert_eq!(found.released.unwrap().to_string(), "2005-10-23");
        assert_eq!(AniList::kind_of(Some("MOVIE")), Some(EntryKind::Movie));
        assert_eq!(AniList::kind_of(Some("MANGA")), None);
    }

    #[test]
    fn a_chain_is_parsed_two_deep_and_gives_seasons_and_episodes() {
        let media: Value = serde_json::from_str(
            r#"{"id": 2, "format": "TV", "status": "FINISHED", "title": {"romaji": "Two"},
                "startDate": {"year": 2024, "month": 1, "day": 5}, "episodes": 2, "duration": 24,
                "relations": {"edges": [
                    {"relationType": "PREQUEL", "node": {"id": 1, "format": "TV", "title": {"romaji": "One"}, "startDate": {"year": 2023}, "relations": {"edges": []}}},
                    {"relationType": "SEQUEL", "node": {"id": 3, "format": "MOVIE", "title": {"romaji": "Recap Movie"}, "startDate": {"year": 2025}}}]}}"#,
        )
        .unwrap();
        let mut nodes = HashMap::new();
        let node = AniList::parse_node(&media, &mut nodes).unwrap();
        assert_eq!(node.prequels, Some(vec![1]));
        assert_eq!(node.sequels, Some(vec![3]));
        assert!(
            nodes[&1].loaded(),
            "a relation with its own relations counts as loaded"
        );
        assert!(!nodes[&3].loaded());
        assert!(nodes[&3].is_recap());

        let chain = vec![nodes[&1].clone(), node.clone(), nodes[&3].clone()];
        let seasons = AniList::chain_seasons(&chain);
        assert_eq!(seasons.len(), 2, "the movie is no season");
        assert_eq!(seasons[1].released.unwrap().to_string(), "2024-01-05");

        let mut schedule = HashMap::new();
        schedule.insert(2, Date::parse("2024-01-12").unwrap());
        let episodes = AniList::node_episodes(&node, &[], &schedule);
        assert_eq!(episodes.len(), 2);
        assert_eq!(
            episodes[0].aired,
            Date::parse("2024-01-05"),
            "a finished entry dates the rest at its start"
        );
        assert_eq!(episodes[1].aired, Date::parse("2024-01-12"));
        assert_eq!(episodes[1].runtime, Some(24));
        assert_eq!(
            AniList::pick(&[3, 1], &nodes, &node, true),
            Some(1),
            "a series over a movie"
        );
    }

    /// The phone's fixture (`anilist_arm_test.dart`): Attack on Titan,
    /// shortened. Three seasons, the third in two parts and a third part
    /// announced without a format; MONSTERS, an ONA from 2024, listed as
    /// season 1's prequel; and Hunter x Hunter (2011), one entry of 148.
    fn phone_media(id: i64, depth: u8) -> Value {
        let (format, status, title, start, episodes) = match id {
            1 => (
                Some("TV"),
                "FINISHED",
                "Attack on Titan",
                [2013, 4, 7],
                Some(25),
            ),
            2 => (Some("TV"), "FINISHED", "Season 2", [2017, 4, 1], Some(12)),
            3 => (Some("TV"), "FINISHED", "Season 3", [2018, 7, 23], Some(12)),
            4 => (
                Some("TV"),
                "FINISHED",
                "Season 3 Part 2",
                [2019, 4, 29],
                Some(10),
            ),
            5 => (
                None,
                "NOT_YET_RELEASED",
                "Season 3 Part 3",
                [2027, 1, 10],
                None,
            ),
            99 => (Some("ONA"), "FINISHED", "MONSTERS", [2024, 1, 21], Some(1)),
            _ => (
                Some("TV"),
                "FINISHED",
                "Hunter x Hunter (2011)",
                [2011, 10, 2],
                Some(148),
            ),
        };
        let relations: &[(&str, i64)] = match id {
            1 => &[("PREQUEL", 99), ("SEQUEL", 2)],
            2 => &[("PREQUEL", 1), ("SEQUEL", 3)],
            3 => &[("PREQUEL", 2), ("SEQUEL", 4)],
            4 => &[("PREQUEL", 3), ("SEQUEL", 5)],
            5 => &[("PREQUEL", 4)],
            99 => &[("SEQUEL", 1)],
            _ => &[],
        };
        let mut media = json!({
            "id": id, "format": format, "status": status,
            "title": {"english": title, "romaji": title},
            "startDate": {"year": start[0], "month": start[1], "day": start[2]},
            "episodes": episodes, "duration": 24,
        });
        if depth > 0 {
            let edges: Vec<Value> = relations
                .iter()
                .map(|(kind, other)| {
                    json!({"relationType": kind, "node": phone_media(*other, depth - 1)})
                })
                .collect();
            media["relations"] = json!({"edges": edges});
        }
        media
    }

    /// The chain of `id` in the phone's fixture, mapped by its ARM rows
    /// (`arm` false: ARM cannot be reached).
    fn phone_chain(id: i64, arm: bool) -> Vec<AniNode> {
        let mut load = |id: i64, nodes: &mut HashMap<i64, AniNode>| {
            AniList::parse_node(&phone_media(id, 2), nodes).ok_or_else(|| Failure::other("none"))
        };
        let chain = AniList::walk(id, &mut load).unwrap();
        AniList::mapped(chain, &mut |id| {
            if !arm {
                return Err(Failure::other("offline"));
            }
            Ok(match id {
                1..=5 => ArmRow {
                    tmdb: Some("tmdb:tv:1429".into()),
                    tvdb: Some(267440),
                    tvdb_season: Some((id).min(3)),
                },
                11061 => ArmRow {
                    tmdb: Some("tmdb:tv:46298".into()),
                    tvdb: Some(252322),
                    tvdb_season: None,
                },
                _ => ArmRow::default(),
            })
        })
    }

    /// The phone's cases, to the number: "the prequel guard", "parts
    /// folded by TVDB season" and "the coming parts: a later part of a
    /// season out" give season 3, part 3 on 2027-01-10 for Attack on
    /// Titan and nothing for Hunter x Hunter.
    #[test]
    fn the_coming_parts_are_numbered_as_on_the_phone() {
        let today = Date::parse("2026-12-05").unwrap();
        // From any entry of the chain: MONSTERS (2024) is no prequel of
        // 2013's season 1, and the sequel without a format is followed.
        for start in [1, 3, 5] {
            let chain = phone_chain(start, true);
            if start != 5 {
                let ids: Vec<i64> = chain.iter().map(|n| n.id).collect();
                assert_eq!(ids, [1, 2, 3, 4, 5], "from {start}");
            }
        }
        let chain = phone_chain(1, true);
        let groups = AniList::season_groups(&chain);
        let sizes: Vec<usize> = groups.iter().map(Vec::len).collect();
        assert_eq!(sizes, [1, 1, 3], "season 3 folds its three parts");
        assert_eq!(
            AniList::coming_parts(&chain, today),
            [ComingSeasonPart {
                season: 3,
                part: 3,
                released: Released::parse("2027-01-10").unwrap(),
            }]
        );
        // Once it is out it is no coming part.
        let later = Date::parse("2027-01-10").unwrap();
        assert!(AniList::coming_parts(&chain, later).is_empty());
        assert!(AniList::coming_parts(&phone_chain(11061, true), today).is_empty());
        // Without ARM nothing folds, so nothing is a part: never a wrong
        // number.
        let bare = phone_chain(1, false);
        assert_eq!(AniList::season_groups(&bare).len(), 5);
        assert!(AniList::coming_parts(&bare, today).is_empty());
        // A season with no part out is an announced season, not a part.
        let mut early = chain.clone();
        for node in early.iter_mut().filter(|n| n.id >= 3) {
            node.start = Released::parse("2027-01-10");
            node.status = Some("NOT_YET_RELEASED".into());
        }
        assert!(AniList::coming_parts(&early, today).is_empty());
    }

    /// One Punch Man on 2026-12-05: "One Punch Man 3 Part 2" is on
    /// AniList for 2027-01-09 and ARM has no TVDB season for it yet. It
    /// is season 3's second part, not a season 4.
    #[test]
    fn a_part_arm_does_not_map_yet_folds_by_its_title() {
        let node = |id: i64, title: &str, start: &str, season: Option<i64>| AniNode {
            id,
            format: Some("TV".into()),
            status: Some(
                if season.is_some() {
                    "FINISHED"
                } else {
                    "NOT_YET_RELEASED"
                }
                .into(),
            ),
            english: Some(title.into()),
            romaji: None,
            start: Released::parse(start),
            episodes: season.map(|_| 12),
            duration: Some(24),
            prequels: Some(Vec::new()),
            sequels: Some(Vec::new()),
            tmdb: season.map(|_| "tmdb:tv:63926".into()),
            tvdb: season.map(|_| 293088),
            tvdb_season: season,
        };
        let mut chain = vec![
            node(1, "One-Punch Man", "2015-10-05", Some(1)),
            node(2, "One-Punch Man Season 2", "2019-04-10", Some(2)),
            node(3, "One-Punch Man Season 3", "2025-10-12", Some(3)),
            node(4, "One Punch Man Season 3 Part 2", "2027-01-09", None),
        ];
        let today = Date::parse("2026-12-05").unwrap();
        assert_eq!(AniList::chain_seasons(&chain).len(), 3);
        assert_eq!(
            AniList::coming_parts(&chain, today),
            [ComingSeasonPart {
                season: 3,
                part: 2,
                released: Released::parse("2027-01-09").unwrap(),
            }]
        );
        // A season ARM does not map yet stays a season, and a part ARM
        // puts in a season of its own is that season.
        chain[3].english = Some("One Punch Man Season 4".into());
        assert_eq!(AniList::chain_seasons(&chain).len(), 4);
        chain[3] = node(4, "One Punch Man Season 3 Part 2", "2027-01-09", Some(4));
        assert_eq!(AniList::chain_seasons(&chain).len(), 4);
        for (title, part) in [
            ("Spy x Family Season 2 Cour 2", true),
            ("Bleach: Sennen Kessen-hen 2nd Cour", true),
            ("Mushoku Tensei Part II", true),
            ("JoJo's Bizarre Adventure Part 5: Golden Wind", false),
            ("Frieren Part 1", false),
            ("Mob Psycho 100 II", false),
        ] {
            assert_eq!(
                node(9, title, "2027-01-09", None).names_later_part(),
                part,
                "{title}"
            );
        }
    }

    /// The phone's "parts fold by TVDB season, a sequel without a format
    /// among them" and "the parts split: its own seasons": the seasons
    /// both apps write for Attack on Titan, and its two AniList splits.
    #[test]
    fn the_seasons_fold_their_parts_as_on_the_phone() {
        let today = Date::parse("2026-12-05").unwrap();
        let chain = phone_chain(1, true);
        let dates = |seasons: &[Season]| -> Vec<String> {
            seasons
                .iter()
                .map(|s| format!("{} {}", s.season, s.released.unwrap()))
                .collect()
        };
        assert_eq!(
            dates(&AniList::chain_seasons(&chain)),
            ["1 2013-04-07", "2 2017-04-01", "3 2018-07-23"]
        );
        assert_eq!(chain[3].tmdb.as_deref(), Some("tmdb:tv:1429"), "ARM's show");
        let splits = AniList::chain_splits(&chain, today);
        let ids: Vec<&str> = splits.iter().map(SeasonSplit::id).collect();
        assert_eq!(ids, [split::ANILIST, split::ANILIST_PARTS]);
        assert_eq!(splits[0].shape(), [25, 12, 22]);
        assert!(!splits[0].long);
        let parts: Vec<Option<u32>> = splits[1].seasons.iter().map(|s| s.episodes).collect();
        assert_eq!(parts, [Some(25), Some(12), Some(12), Some(10), None]);
        assert_eq!(splits[1].seasons[4].released, Released::parse("2027-01-10"));
        // The folded chain and a TMDB list of three split alike: one row,
        // AniList's id standing.
        let tmdb = SeasonSplit::new(
            split::TMDB_SEASONS,
            vec![
                SeasonSpan::new(1, Some(25), Released::parse("2013-04-07")),
                SeasonSpan::new(2, Some(12), Released::parse("2017-04-01")),
                SeasonSpan::new(3, Some(22), Released::parse("2018-07-23")),
            ],
        );
        let mut all = splits.clone();
        all.push(tmdb);
        let distinct = SeasonSplit::distinct(all);
        assert_eq!(distinct.len(), 2);
        assert_eq!(distinct[0].ids, [split::ANILIST, split::TMDB_SEASONS]);
        // Without ARM, the chain alone: nothing folds.
        let bare = phone_chain(1, false);
        assert_eq!(AniList::chain_seasons(&bare).len(), 5);
        assert_eq!(AniList::chain_splits(&bare, today).len(), 1);
    }

    /// The phone's "a long run is marked so" and "isLongRun: over 100
    /// episodes, or airing for years without a count".
    #[test]
    fn a_long_run_is_one_season_of_many_episodes_or_years_on_air() {
        let today = Date::parse("2026-11-04").unwrap();
        let chain = phone_chain(11061, true);
        let splits = AniList::chain_splits(&chain, today);
        assert!(splits[0].long);
        assert_eq!(splits[0].count(), 1);
        let node = |episodes: Option<u32>, status: &str, year: u16| AniNode {
            status: Some(status.to_owned()),
            start: Released::parse(&format!("{year}-10-02")),
            episodes,
            ..chain[0].clone()
        };
        let long = |nodes: &[AniNode]| {
            let groups: Vec<Vec<&AniNode>> = nodes.iter().map(|n| vec![n]).collect();
            AniList::is_long_run(&groups, today)
        };
        assert!(long(&[node(Some(148), "FINISHED", 2011)]));
        assert!(!long(&[node(Some(64), "FINISHED", 2011)]));
        assert!(long(&[node(None, "RELEASING", 1999)]));
        assert!(!long(&[node(None, "RELEASING", 2026)]));
        assert!(!long(&[
            node(Some(148), "FINISHED", 2011),
            node(Some(148), "FINISHED", 2011)
        ]));
        // The parts of one season count together.
        let (a, b) = (
            node(Some(60), "FINISHED", 2011),
            node(Some(60), "FINISHED", 2012),
        );
        assert!(AniList::is_long_run(&[vec![&a, &b]], today));
    }

    #[test]
    fn a_title_is_matched_without_the_year_a_database_tacks_on() {
        assert_eq!(
            AniList::without_year("Hunter x Hunter (2011)"),
            "Hunter x Hunter"
        );
        assert_eq!(AniList::without_year("86 EIGHTY-SIX"), "86 EIGHTY-SIX");
        assert_eq!(AniList::without_year("Monster (TV)"), "Monster (TV)");
    }

    /// The phone's `_nodeEpisodes`: TMDB gives the titles and lengths,
    /// AniList's schedule the dates first, and a finished entry's start
    /// dates what neither does.
    #[test]
    fn an_entrys_episodes_take_tmdbs_titles_and_anilists_dates() {
        let day = |text: &str| Date::parse(text);
        let chain = phone_chain(1, true);
        let node = AniNode {
            episodes: Some(3),
            ..chain[3].clone()
        };
        let titled = [
            Episode {
                number: 50,
                title: Some("The Town Where Everything Began".into()),
                aired: day("2019-04-28"),
                runtime: Some(25),
            },
            Episode {
                number: 51,
                title: None,
                aired: None,
                runtime: None,
            },
        ];
        let mut schedule = HashMap::new();
        schedule.insert(1, Date::parse("2019-04-29").unwrap());
        let episodes = AniList::node_episodes(&node, &titled, &schedule);
        let numbers: Vec<u32> = episodes.iter().map(|e| e.number).collect();
        assert_eq!(numbers, [1, 2, 3], "numbered from 1 within the entry");
        assert_eq!(
            episodes[0].title.as_deref(),
            Some("The Town Where Everything Began")
        );
        assert_eq!(episodes[0].aired, day("2019-04-29"), "the schedule first");
        assert_eq!(episodes[0].runtime, Some(25));
        // TMDB has no title, date or length: the entry's own.
        assert_eq!(episodes[1].title, None);
        assert_eq!(episodes[1].aired, day("2019-04-29"), "finished: its start");
        assert_eq!(episodes[1].runtime, Some(24));
        assert_eq!(episodes[2].title, None, "TMDB has fewer");
        // A finished entry TMDB dates every episode of needs no schedule.
        assert!(!AniList::dated_by(&node, &titled));
        assert!(AniList::dated_by(
            &AniNode {
                episodes: Some(1),
                ..node.clone()
            },
            &titled[..1]
        ));
        // No count yet: as many as the schedule lists, undated until
        // scheduled while it airs.
        let airing = AniNode {
            episodes: None,
            status: Some("RELEASING".into()),
            ..node
        };
        schedule.insert(2, Date::parse("2019-05-06").unwrap());
        let episodes = AniList::node_episodes(&airing, &[], &schedule);
        assert_eq!(episodes.len(), 2);
        assert_eq!(episodes[1].aired, day("2019-05-06"));
        assert!(AniList::node_episodes(&airing, &[], &HashMap::new()).is_empty());
    }
}
