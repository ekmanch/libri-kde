//! The queued changes to the library on top of another copy of it from
//! GitHub (the phone's `replay.dart`; the cases are in
//! `assets/fixtures/replay.json`, which both apps run).
//!
//! An added title or plan may meet its own id there. When it is the same
//! one, saved already by a save whose answer was lost, it is not added
//! again. When it is another one, both are kept: the one added here gets
//! the next number ("-2"), and every change queued after it follows.
//!
//! Nothing goes missing without a word: a change that cannot be made, and
//! an added title that is there with other details, are listed for the
//! owner ([`Lost`]).

use serde_json::Value;

use crate::covers::Change;
use crate::model::{Entry, Library, Plan};
use crate::repo::{Operation, RepoError, json as operation_json};

use super::Pending;

/// Why a queued change was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The added title or plan is on GitHub already with other details,
    /// which stand.
    There,
    /// What it changes is not in GitHub's copy any more.
    Gone,
}

/// A queued change that was not made, by its summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lost {
    pub summary: String,
    pub why: Why,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Entry,
    Plan,
}

/// An added title or plan that goes by another id: every change queued
/// after `after` follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    after: u64,
    kind: Kind,
    from: String,
    to: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    pub library: Library,
    /// The changes that were made, as they are to wait in the queue.
    pub queue: Vec<Pending>,
    pub renames: Vec<Rename>,
    pub lost: Vec<Lost>,
}

/// Makes the `queued` changes on `library`, GitHub's copy.
pub fn onto(library: Library, queued: &[Pending]) -> Replay {
    let mut replay = Replay {
        library,
        queue: Vec::with_capacity(queued.len()),
        renames: Vec::new(),
        lost: Vec::new(),
    };
    for pending in queued {
        replay.make(pending);
    }
    replay
}

impl Replay {
    fn make(&mut self, pending: &Pending) {
        let mut operation = renamed(&pending.operation, &self.renames);
        // The place of an added title or plan, and whether the one there
        // already differs.
        let (kind, from, place, differs) = match &operation {
            Operation::AddEntry(entry) => {
                let mut mine = entry.clone();
                mine.settle_only_season();
                let there = |id: &str| self.library.entry(id);
                let place = place(&entry.id, |id| there(id).map(|e| same_entry(&mine, e)));
                mine.id.clone_from(&place.id);
                let differs = there(&place.id).is_some_and(|e| *e != mine);
                (Kind::Entry, entry.id.clone(), place, differs)
            }
            Operation::AddPlan(plan) => {
                let there = |id: &str| self.library.plan(id);
                let place = place(&plan.id, |id| there(id).map(|p| same_plan(plan, p)));
                let differs = there(&place.id).is_some_and(|p| !holds_plan(p, plan));
                (Kind::Plan, plan.id.clone(), place, differs)
            }
            _ => return self.apply(pending, operation),
        };
        if place.id != from {
            self.renames.push(Rename {
                after: pending.id,
                kind,
                from,
                to: place.id.clone(),
            });
        }
        if place.taken {
            if differs {
                self.lose(pending, Why::There);
            }
            return;
        }
        match &mut operation {
            Operation::AddEntry(entry) => entry.id = place.id,
            Operation::AddPlan(plan) => plan.id = place.id,
            _ => {}
        }
        self.apply(pending, operation);
    }

    fn apply(&mut self, pending: &Pending, operation: Operation) {
        let mut library = self.library.clone();
        match operation.clone().apply_to(&mut library) {
            Ok(()) => {
                self.library = library;
                self.queue.push(Pending {
                    id: pending.id,
                    operation,
                    summary: pending.summary.clone(),
                });
            }
            // Made already, on another device or by a save that landed.
            Err(RepoError::DuplicateTag(_)) => {}
            Err(_)
                if matches!(
                    operation,
                    Operation::DeleteEntry { .. }
                        | Operation::DeletePlan { .. }
                        | Operation::RemovePlanItem { .. }
                ) => {}
            Err(error) => {
                super::log(format_args!(
                    "dropping \"{}\", it no longer applies: {error}",
                    pending.summary
                ));
                self.lose(pending, Why::Gone);
            }
        }
    }

    fn lose(&mut self, pending: &Pending, why: Why) {
        self.lost.push(Lost {
            summary: pending.summary.clone(),
            why,
        });
    }
}

struct Place {
    id: String,
    /// The same title or plan is there already.
    taken: bool,
}

/// Where what was added as `id` goes: `there` says whether an id is
/// taken, and by the same one.
fn place(id: &str, there: impl Fn(&str) -> Option<bool>) -> Place {
    let mut at = id.to_owned();
    let mut number = 1;
    loop {
        match there(&at) {
            Some(false) => number += 1,
            taken => {
                return Place {
                    id: at,
                    taken: taken.is_some(),
                };
            }
        }
        at = format!("{id}-{number}");
    }
}

/// Whether two entries with one id are the same title: by their online
/// links, or for one added by hand by what does not change after it was
/// added.
fn same_entry(mine: &Entry, theirs: &Entry) -> bool {
    match (&mine.source, &theirs.source) {
        (Some(mine), Some(theirs)) => mine == theirs,
        _ => {
            mine.title == theirs.title
                && mine.creator == theirs.creator
                && mine.released == theirs.released
                && mine.kind == theirs.kind
                && mine.added == theirs.added
        }
    }
}

/// Whether two plans with one id are the same: the name and the year, and
/// everything in mine is in theirs.
fn same_plan(mine: &Plan, theirs: &Plan) -> bool {
    mine.name == theirs.name
        && mine.year == theirs.year
        && (mine.items.iter()).all(|item| theirs.item_for(&item.entry).is_some())
}

/// Whether `theirs` has all that `mine` says. Items it has beside those
/// were put in it since, and so was it started or finished.
fn holds_plan(theirs: &Plan, mine: &Plan) -> bool {
    let bare = |plan: &Plan| Plan {
        id: String::new(),
        started: false,
        finished: None,
        items: Vec::new(),
        ..plan.clone()
    };
    bare(mine) == bare(theirs)
        && (theirs.started || !mine.started)
        && (mine.finished.is_none() || mine.finished == theirs.finished)
        && mine.items.iter().all(|item| theirs.items.contains(item))
}

/// The operation with the ids that changed before it.
fn renamed(operation: &Operation, renames: &[Rename]) -> Operation {
    if renames.is_empty() {
        return operation.clone();
    }
    let mut json = operation_json::encode(operation);
    for rename in renames {
        rename.on(&mut json);
    }
    operation_json::decode(&json).unwrap_or_else(|error| {
        super::log(format_args!("a queued change keeps its id: {error}"));
        operation.clone()
    })
}

/// A change to a file beside the library (`settings.json`,
/// `matches.json`), queued as `id`, with the ids that changed before it.
pub fn renamed_beside(id: u64, change: &Change, renames: &[Rename]) -> Option<Change> {
    let mut json = change.to_json();
    for rename in renames.iter().filter(|rename| rename.after < id) {
        rename.on(&mut json);
    }
    Change::from_json(&json).filter(|renamed| renamed != change)
}

impl Rename {
    fn on(&self, json: &mut Value) {
        match self.kind {
            // An entry's id is like no other text ("movies/dune-2021"),
            // so it is told wherever it stands.
            Kind::Entry => self.everywhere(json),
            // A plan's may be a tag's too ("halloween"): only where a
            // plan is meant.
            Kind::Plan => {
                for at in ["/planId", "/plan/id"] {
                    if let Some(id) = json.pointer_mut(at)
                        && id.as_str() == Some(&self.from)
                    {
                        *id = self.to.as_str().into();
                    }
                }
            }
        }
    }

    /// `text` when it is the id, or a season of it ("shows/dark-2017#3").
    fn follow(&self, text: &mut String) {
        let rest = text.strip_prefix(&self.from);
        if let Some(rest) = rest.filter(|rest| rest.is_empty() || rest.starts_with('#')) {
            *text = format!("{}{rest}", self.to);
        }
    }

    fn everywhere(&self, json: &mut Value) {
        match json {
            Value::String(text) => self.follow(text),
            Value::Array(items) => items.iter_mut().for_each(|item| self.everywhere(item)),
            Value::Object(fields) => {
                let renamed = std::mem::take(fields).into_iter();
                *fields = renamed
                    .map(|(mut key, mut value)| {
                        self.follow(&mut key);
                        self.everywhere(&mut value);
                        (key, value)
                    })
                    .collect();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use crate::model::codec;

    #[test]
    fn the_queue_goes_on_githubs_copy_as_on_the_phone() {
        let cases = fixtures::shared_cases("replay.json");
        for case in cases["cases"].as_array().unwrap() {
            let name = &case["name"];
            let library = codec::decode(&case["library"].to_string()).unwrap();
            let queued = case["queue"].as_array().unwrap().iter().enumerate();
            let queued: Vec<Pending> = queued
                .map(|(at, json)| Pending {
                    id: at as u64 + 1,
                    operation: operation_json::decode(json).unwrap(),
                    summary: json["summary"].as_str().unwrap().to_owned(),
                })
                .collect();
            let replay = onto(library.clone(), &queued);
            let saved: Value = serde_json::from_str(&codec::encode(&replay.library)).unwrap();
            for key in ["entries", "plans"] {
                let expected = case[key].as_array().unwrap();
                let rows = saved[key].as_array().unwrap();
                assert_eq!(rows.len(), expected.len(), "{name}: {key} {rows:?}");
                for (row, expected) in rows.iter().zip(expected) {
                    for (field, value) in expected.as_object().unwrap() {
                        let is = match field.as_str() {
                            "items" => {
                                let items = row[field].as_array().unwrap().iter();
                                items.map(|item| item["entry"].clone()).collect()
                            }
                            _ => row[field].clone(),
                        };
                        assert_eq!(is, *value, "{name}: {key} {field}");
                    }
                }
            }
            let told: Vec<Value> = (replay.lost.iter())
                .map(|lost| {
                    let why = match lost.why {
                        Why::There => "there",
                        Why::Gone => "gone",
                    };
                    serde_json::json!([lost.summary, why])
                })
                .collect();
            assert_eq!(Value::Array(told), case["told"], "{name}");
            // The queue as it waits now comes to the same on the same copy.
            let again = onto(library, &replay.queue);
            assert_eq!(again.library, replay.library, "{name}");
            // Nor does it add anything to the library it came to.
            let landed = onto(replay.library.clone(), &replay.queue);
            let count = |library: &Library| (library.entries.len(), library.plans.len());
            let deletes = case["queue"].to_string().contains("deleteEntry");
            if !deletes {
                assert_eq!(count(&landed.library), count(&replay.library), "{name}");
            }
        }
    }

    #[test]
    fn a_change_beside_the_library_follows_a_title_that_got_a_number() {
        let rename = Rename {
            after: 3,
            kind: Kind::Entry,
            from: "shows/dark-2017".into(),
            to: "shows/dark-2017-2".into(),
        };
        let hide = Change::Settings(crate::shared::Edit::Hide("shows/dark-2017#3".into()));
        let renames = std::slice::from_ref(&rename);
        assert_eq!(renamed_beside(2, &hide, renames), None, "queued before it");
        assert_eq!(
            renamed_beside(4, &hide, renames),
            Some(Change::Settings(crate::shared::Edit::Hide(
                "shows/dark-2017-2#3".into()
            )))
        );
        let other = Change::Settings(crate::shared::Edit::Hide("shows/dark-2017-us".into()));
        assert_eq!(renamed_beside(4, &other, renames), None);
    }
}
