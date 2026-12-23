//! Which titles without a date count as announced (pure; decided
//! 2026-12-23): a missing date alone says neither that something is out
//! nor that it is on its way, so Discover goes by the stage the provider
//! gives. Listed are what is in production, by someone followed or in a
//! followed series, a followed series' next part even while it is only
//! planned or rumored, and a game without a date for the owner's platform.
//! Anything else planned or rumored stays out, and so does everything
//! canceled. The phone has the same rules (`lib/data/lookup/announced.dart`);
//! both run `coming_titles.json`.

use super::Match;
use crate::model::{Released, text::normalize_platform};

/// How far along a title is, as its provider says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Out, or a show on the air.
    Released,
    /// Being made: filming or done filming, or for a game announced with
    /// its release still to be decided.
    Production,
    /// Planned or rumored, or nothing more than a record of it.
    Planned,
    Canceled,
}

/// What a provider says of a title that its lists give no date for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Announced {
    pub stage: Stage,
    pub released: Option<Released>,
    /// For a game: listed for the owner's platform, or for none yet.
    /// Always true for the other types.
    pub listed: bool,
}

/// How a title was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// The work of someone followed.
    Person,
    /// Named after a followed series, in another type.
    Name,
}

impl Announced {
    /// A game found by a search or a company's list, for someone who
    /// plays on `platform`. One dated on another platform is still to
    /// come on this one, unless it was canceled.
    pub fn of_game(game: &Match, platform: Option<&str>) -> Announced {
        let stage = match game.stage {
            Some(Stage::Canceled) => Stage::Canceled,
            _ if game.released.is_some() => Stage::Production,
            Some(stage) => stage,
            None => Stage::Planned,
        };
        let listed = platform.is_none_or(|platform| {
            game.platforms.is_empty()
                || game
                    .platforms
                    .iter()
                    .any(|p| normalize_platform(p).eq_ignore_ascii_case(platform))
        });
        Announced {
            stage,
            released: game.released_for(platform),
            listed,
        }
    }

    /// Whether Discover lists the title without a date: `game` for a
    /// game, which has a stage of its own on every platform.
    pub fn is_listed(&self, via: Via, game: bool) -> bool {
        self.listed && self.stage == Stage::Production && (via == Via::Person || game)
    }
}

/// Which of a followed series' parts without a date Discover lists, in
/// the series' order (`None` for one its provider does not know): those
/// in production, and when nothing of the series is `coming` otherwise,
/// the first one planned or rumored, which is then its next part.
pub fn undated_parts(coming: bool, parts: &[Option<Announced>]) -> Vec<bool> {
    let is = |part: &Option<Announced>, stage| part.is_some_and(|p| p.listed && p.stage == stage);
    let mut next = !coming && !parts.iter().any(|part| is(part, Stage::Production));
    parts
        .iter()
        .map(|part| {
            is(part, Stage::Production)
                || (is(part, Stage::Planned) && std::mem::replace(&mut next, false))
        })
        .collect()
}

/// The shared cases of `coming_titles.json` that read a provider's
/// answer or pick a series' parts.
#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::fixtures::coming_titles;
    use crate::lookup::igdb::Igdb;
    use crate::lookup::split::listable;
    use crate::lookup::tmdb::Tmdb;

    fn stage(name: &str) -> Stage {
        match name {
            "released" => Stage::Released,
            "production" => Stage::Production,
            "planned" => Stage::Planned,
            "canceled" => Stage::Canceled,
            other => panic!("no stage {other}"),
        }
    }

    #[test]
    fn a_providers_answer_gives_the_stage_and_whether_it_is_listed() {
        for case in coming_titles()["stages"].as_array().unwrap() {
            let game = case["provider"] == "igdb";
            let found = if game {
                let hit = Igdb::hit(&case["json"]).unwrap();
                Announced::of_game(&hit, case["platform"].as_str())
            } else {
                Announced {
                    stage: Tmdb::stage_of(&case["json"]),
                    released: None,
                    listed: true,
                }
            };
            let name = &case["name"];
            assert_eq!(
                found.stage,
                stage(case["stage"].as_str().unwrap()),
                "{name}"
            );
            assert_eq!(found.listed, case["listed"], "{name}");
            assert_eq!(
                found.released.map(|r| r.to_string()).as_deref(),
                case["released"].as_str(),
                "{name}"
            );
            assert_eq!(found.is_listed(Via::Person, game), case["person"], "{name}");
            assert_eq!(found.is_listed(Via::Name, game), case["by_name"], "{name}");
        }
    }

    #[test]
    fn a_series_undated_parts_are_those_in_production_or_the_next_one() {
        for case in coming_titles()["series_parts"].as_array().unwrap() {
            let parts: Vec<Option<Announced>> = (case["parts"].as_array().unwrap().iter())
                .map(|part| {
                    Some(Announced {
                        stage: stage(part["stage"].as_str()?),
                        released: None,
                        listed: part["listed"].as_bool()?,
                    })
                })
                .collect();
            let listed = undated_parts(case["coming"].as_bool().unwrap(), &parts);
            assert_eq!(
                serde_json::json!(listed),
                case["listed"],
                "{}",
                case["name"]
            );
        }
    }

    #[test]
    fn a_shows_seasons_are_listed_with_the_announced_ones() {
        for case in coming_titles()["tmdb_seasons"].as_array().unwrap() {
            let seasons = listable(&Tmdb::seasons_of(&case["json"]), case["from"].as_str());
            let seasons: Vec<Value> = seasons
                .iter()
                .map(|s| serde_json::json!([s.season, s.released]))
                .collect();
            assert_eq!(Value::Array(seasons), case["seasons"], "{}", case["name"]);
        }
    }
}
