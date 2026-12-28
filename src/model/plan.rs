use serde::{Deserialize, Serialize};

use super::{Date, lenient};

/// A named list of entries, for example "Halloween 2026". An entry matches
/// the plan's tags if it has any of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub id: String,
    pub name: String,
    #[serde(default, deserialize_with = "lenient::maybe_whole")]
    pub year: Option<i32>,
    #[serde(default, deserialize_with = "lenient::or_default")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "lenient::or_default")]
    pub timeline: bool,
    #[serde(default, deserialize_with = "lenient::or_default")]
    pub seasonal_theme: bool,
    /// Set by the Started switch, and by the app when the plan's first date
    /// arrives. Never cleared on its own.
    #[serde(default, deserialize_with = "lenient::or_default")]
    pub started: bool,
    /// The plan's own dates, from its first day to its last. Written only
    /// while set (never `null`); without them the plan goes by its items'.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<PlanWhen>,
    /// The day the owner finished the plan. Written only while it is
    /// finished; "Reopen plan" takes it out again. Nothing else ends a
    /// plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished: Option<Date>,
    #[serde(default, deserialize_with = "lenient::or_default")]
    pub items: Vec<PlanItem>,
}

impl Plan {
    /// The name with the year, as the UI shows it: "Halloween 2026".
    pub fn title(&self) -> String {
        match self.year {
            Some(year) => format!("{} {year}", self.name),
            None => self.name.clone(),
        }
    }

    pub fn item_for(&self, entry_id: &str) -> Option<&PlanItem> {
        self.items.iter().find(|item| item.entry == entry_id)
    }

    /// The plan's dates when it has them, else the span of its items'
    /// "When", from the first day to the last; none without either.
    pub fn span(&self) -> Option<PlanWhen> {
        self.when.or_else(|| {
            let whens = || self.items.iter().filter_map(|item| item.when);
            Some(PlanWhen {
                from: whens().map(|when| when.from).min()?,
                to: whens().map(|when| when.to).max()?,
            })
        })
    }

    /// The day the plan starts by itself: the first day of its span.
    pub fn first_date(&self) -> Option<Date> {
        self.span().map(|span| span.from)
    }

    /// The last day of its span, which Home counts the days left to.
    pub fn last_date(&self) -> Option<Date> {
        self.span().map(|span| span.to)
    }
}

/// One entry inside a plan. `entry` is the entry id. `repeat` is set when
/// the entry was already done when it was added: a rewatch or re-read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanItem {
    pub entry: String,
    #[serde(default, deserialize_with = "lenient::or_default")]
    pub done: bool,
    #[serde(default, deserialize_with = "lenient::or_default")]
    pub repeat: bool,
    #[serde(default, deserialize_with = "lenient::or_default")]
    pub note: String,
    #[serde(default)]
    pub when: Option<PlanWhen>,
}

/// When a plan item is scheduled: a single day (`from` equals `to`) or a
/// period.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanWhen {
    pub from: Date,
    pub to: Date,
}

impl PlanWhen {
    pub fn is_single_day(&self) -> bool {
        self.from == self.to
    }
}
