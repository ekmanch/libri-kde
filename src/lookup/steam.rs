//! Steam's share of positive user reviews, a game's public rating when
//! IGDB has none (`public_rating`). No key. The store's review histogram
//! (`appreviewhistogram/<app>`) lists the recommendations up and down
//! per month since the release; their totals give the share. The app id
//! is IGDB's own record of the game on Steam.

use std::time::Duration;

use serde_json::Value;

use super::http::{Http, int_at, objects_at};
use super::{Reply, none_if_missing};
use crate::public_rating::{Provider, PublicRating};

const STORE: &str = "https://store.steampowered.com";

pub struct Steam {
    http: Http,
}

impl Steam {
    pub(super) fn new() -> Steam {
        Steam {
            http: Http::new(Duration::from_millis(500)),
        }
    }

    /// The share of positive reviews of the app, out of 100; `None` for
    /// an app nobody reviewed, or one Steam does not have.
    pub fn rating(&self, app: u64) -> Reply<Option<PublicRating>> {
        let url = format!("{STORE}/appreviewhistogram/{app}?l=english");
        let json = none_if_missing(
            self.http
                .get_object(&url, &[("Accept", "application/json")]),
        )?;
        Ok(json.as_ref().and_then(Steam::share_from))
    }

    /// The histogram's totals as a score.
    pub fn share_from(json: &Value) -> Option<PublicRating> {
        let total = |key: &str| -> i64 {
            objects_at(&json["results"], "rollups")
                .filter_map(|month| int_at(month, key))
                .sum()
        };
        let (up, down) = (total("recommendations_up"), total("recommendations_down"));
        if up < 0 || down < 0 || up + down == 0 {
            return None;
        }
        PublicRating::new(Provider::Steam, 100.0 * up as f64 / (up + down) as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_share_is_the_positive_reviews_of_all() {
        let json = json!({"success": 1, "results": {"rollups": [
            {"date": 1, "recommendations_up": 60, "recommendations_down": 10},
            {"date": 2, "recommendations_up": 28, "recommendations_down": 2},
        ]}});
        let rating = Steam::share_from(&json).expect("a share");
        assert_eq!(rating.provider, Provider::Steam);
        assert_eq!(rating.score_text(), "88");
    }

    #[test]
    fn a_game_nobody_reviewed_has_no_share() {
        let json = json!({"success": 1, "results": {"rollups": []}});
        assert_eq!(Steam::share_from(&json), None);
        // An app that is all thumbs down has no score to show either.
        let json = json!({"results": {"rollups": [
            {"recommendations_up": 0, "recommendations_down": 0},
        ]}});
        assert_eq!(Steam::share_from(&json), None);
    }
}
