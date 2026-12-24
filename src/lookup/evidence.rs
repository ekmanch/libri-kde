//! Whether a title named after a followed series is of that series (pure;
//! the phone's `series_evidence.dart`, rule for rule; the cases both run
//! are `evidence` in `coming_titles.json`). The franchise check searches
//! a series' name in the other types, and a name alone proves nothing:
//! Donna Grant's book "Dragon Blade" holds "Blade" and has nothing to do
//! with the vampire hunter (2026-12-24). A title counts when its name
//! holds the series' and one of these says the same:
//!
//! - the provider groups it under the series' name (an IGDB franchise, a
//!   TMDB collection);
//! - it shares a maker with the series: someone the library's parts of it
//!   are by, or the lookup's record of one, is credited on it or named in
//!   its title or description;
//! - its title or description names another part of the series ("after the
//!   events of Blade Runner 2049"), or speaks of the series as one ("the
//!   Resident Evil franchise"), not of some other name that ends in it.
//!
//! An unofficial guide to a game is of no series, whatever it names
//! (`is_unofficial_guide`; owner, 2026-12-24).

use super::text;
use super::{Match, MediaType};
use crate::model::Series;
use crate::model::text::fold_to_ascii;

/// What is known of a followed series.
#[derive(Debug, Clone, Default)]
pub struct SeriesFacts {
    /// As shown, without TMDB's "Collection".
    pub name: String,
    pub media: Option<MediaType>,
    /// The titles of its parts, in the library and in the stored list.
    pub parts: Vec<String>,
    /// Who made them: people and companies.
    pub makers: Vec<String>,
}

/// What a lookup says of a title found by name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TitleFacts {
    /// Its type, which only a guide is asked for: a guide is a book.
    pub media: Option<MediaType>,
    pub title: String,
    pub description: String,
    /// Who it is by: its creator, those credited on it, its companies.
    pub people: Vec<String>,
    /// The franchises or the collection the provider has it in.
    pub groups: Vec<String>,
}

impl TitleFacts {
    /// What a match says itself. A book's own series is left out: a book
    /// series can well have the name of a movie series.
    pub fn of(found: &Match) -> TitleFacts {
        let group = found.series.as_ref().map(|s| s.name.clone());
        TitleFacts {
            media: Some(found.media),
            title: found.title.clone(),
            description: found.description.clone(),
            people: (found.creator.iter())
                .chain(&found.companies)
                .chain(&found.cast)
                .cloned()
                .collect(),
            groups: group
                .filter(|_| found.media != MediaType::Books)
                .into_iter()
                .collect(),
        }
    }
}

/// Names that say nothing about who made a title.
const NOBODY: [&str; 4] = ["various", "various authors", "various artists", "unknown"];
/// What a series is called whatever its type.
const FRANCHISE: [&str; 2] = ["franchise", "universe"];
/// What a series of several words is called; "the Blade series" may be the
/// book's own.
const SERIES: [&str; 3] = ["series", "saga", "trilogy"];
/// Words that may stand between a series' name and what it is called.
const BETWEEN: [&str; 5] = ["video", "movie", "film", "tv", "game"];
/// Words before a name that are not a part of it.
const FUNCTION_WORDS: [&str; 20] = [
    "a", "an", "the", "of", "in", "to", "from", "by", "for", "with", "and", "or", "on", "at",
    "after", "before", "new", "official", "original", "this",
];

/// Words that make a book about a game a guide to it.
const GUIDE: [&str; 5] = [
    "guide",
    "guides",
    "guidebook",
    "walkthrough",
    "walkthroughs",
];
/// Words that say a guide is to a game, when its series is not of games.
const GAME: [&str; 6] = [
    "game",
    "games",
    "gameplay",
    "videogame",
    "walkthrough",
    "walkthroughs",
];

/// What a series of `media` is made of, in a word.
fn nouns(media: MediaType) -> &'static [&'static str] {
    match media {
        MediaType::Movies => &["movie", "movies", "film", "films"],
        MediaType::Shows => &["show", "shows"],
        MediaType::Anime => &["anime"],
        MediaType::Games => &["game", "games", "videogame", "videogames"],
        MediaType::Books => &["book", "books", "novel", "novels", "manga", "comics"],
        MediaType::Music => &[],
    }
}

/// Whether `title` is of the series `series`.
pub fn belongs(title: &TitleFacts, series: &SeriesFacts) -> bool {
    if !text::names_series(&title.title, &series.name) {
        return false;
    }
    let name = name_of(&series.name);
    if is_unofficial_guide(title, series, &name) {
        return false;
    }
    let grouped = (title.groups.iter())
        .any(|group| text::same_title(&Series::display_name(group), &series.name));
    grouped || shares_maker(title, series, &name) || names_the_series(title, series, &name)
}

/// Whether `title` is a book that guides through a game and is not by
/// those who made it: shops are full of them, each naming the game it is
/// about ("BioShock Infinite Guide" by Independent Game Guides). An
/// official one says so in its title, or is credited to a maker of the
/// series. A "Guide" in the series' own name makes no guide.
fn is_unofficial_guide(title: &TitleFacts, series: &SeriesFacts, name: &[String]) -> bool {
    if title.media != Some(MediaType::Books) {
        return false;
    }
    let own = words_of(&title.title);
    let text = words_of(&title.description);
    let has = |words: &[Word], list: &[&str]| words.iter().any(|w| list.contains(&w.text.as_str()));
    let named: Vec<usize> = places(&own, name)
        .flat_map(|at| at..at + name.len())
        .collect();
    let guides = (own.iter().enumerate())
        .any(|(at, word)| GUIDE.contains(&word.text.as_str()) && !named.contains(&at));
    let to_a_game = series.media == Some(MediaType::Games) || has(&own, &GAME) || has(&text, &GAME);
    if !guides || !to_a_game {
        return false;
    }
    if has(&own, &["unofficial"]) || has(&text, &["unofficial"]) {
        return true;
    }
    let by = TitleFacts {
        people: title.people.clone(),
        ..TitleFacts::default()
    };
    !has(&own, &["official"]) && !shares_maker(&by, series, name)
}

fn shares_maker(title: &TitleFacts, series: &SeriesFacts, name: &[String]) -> bool {
    let texts: Vec<Vec<Word>> = (title.people.iter())
        .chain([&title.title, &title.description])
        .map(|text| words_of(text))
        .collect();
    (series.makers.iter())
        .filter(|maker| !NOBODY.contains(&maker.trim().to_lowercase().as_str()))
        .map(|maker| words_of(maker))
        .map(|maker| maker.into_iter().map(|w| w.text).collect::<Vec<_>>())
        // A maker named as the series is says no more than the name.
        .filter(|maker| !maker.is_empty() && !holds(maker, name))
        .filter(|maker| maker.len() > 1 || maker[0].chars().count() >= 4)
        .any(|maker| {
            texts.iter().any(|text| {
                // One word is a name only with its capital: "Valve".
                places(text, &maker).any(|at| maker.len() > 1 || text[at].capital)
            })
        })
}

fn names_the_series(title: &TitleFacts, series: &SeriesFacts, name: &[String]) -> bool {
    let parts: Vec<Vec<String>> = (series.parts.iter())
        .map(|part| name_of(part))
        .filter(|part| part.len() > 1 && part != name)
        .collect();
    let own = words_of(&title.title);
    let part_in = |text: &[Word], skip: &[bool]| {
        parts.iter().any(|part| {
            places(text, part).any(|at| stands_alone(text, at) && !skip.get(at).unwrap_or(&false))
        })
    };
    if part_in(&own, &[]) {
        return true;
    }
    // The description names the title itself: that is not evidence.
    let text = words_of(&title.description);
    let mut skip = vec![false; text.len()];
    let whole = name_of(&title.title);
    for at in places(&text, &whole) {
        skip[at..at + whole.len()].fill(true);
    }
    if part_in(&text, &skip) {
        return true;
    }
    let called = |at: usize| {
        let mut next = at + name.len();
        let is = |next: usize, list: &[&str]| {
            (text.get(next)).is_some_and(|w| !w.breaks && list.contains(&w.text.as_str()))
        };
        let noun = |next: usize| {
            is(next, &FRANCHISE)
                || (series.media).is_some_and(|media| is(next, nouns(media)))
                || (name.len() > 1 && is(next, &SERIES))
        };
        if noun(next) {
            return true;
        }
        if is(next, &BETWEEN) {
            next += 1;
        }
        noun(next)
    };
    places(&text, name).any(|at| !skip[at] && stands_alone(&text, at) && called(at))
}

/// A word of a text, folded, and how it was written.
struct Word {
    text: String,
    /// It starts with a capital or a digit.
    capital: bool,
    /// Something else than a space, a hyphen or an "&" is before it.
    breaks: bool,
}

/// The words of a title or a name, without a leading "The".
fn name_of(title: &str) -> Vec<String> {
    let mut words: Vec<String> = words_of(title).into_iter().map(|w| w.text).collect();
    if words.len() > 1 && words[0] == "the" {
        words.remove(0);
    }
    words
}

/// The words of `text`; "Capcom's" is "Capcom".
fn words_of(text: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut raw = String::new();
    let mut breaks = false;
    let mut push = |raw: &mut String, breaks: &mut bool| {
        let folded = fold_to_ascii(raw);
        if !folded.is_empty() {
            words.push(Word {
                text: folded,
                capital: (raw.chars().next()).is_some_and(|c| c.is_uppercase() || c.is_numeric()),
                breaks: *breaks,
            });
            *breaks = false;
        }
        raw.clear();
    };
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        at += 1;
        match c {
            '\'' | '’' => {
                let possessive = matches!(chars.get(at), Some('s' | 'S'))
                    && !(chars.get(at + 1)).is_some_and(|c| c.is_alphanumeric());
                if possessive {
                    at += 1;
                }
            }
            c if c.is_alphanumeric() => raw.push(c),
            c => {
                push(&mut raw, &mut breaks);
                breaks |= !c.is_whitespace() && c != '-' && c != '&';
            }
        }
    }
    push(&mut raw, &mut breaks);
    words
}

/// Where `wanted` stands in `text`, word for word.
fn places<'a>(text: &'a [Word], wanted: &'a [String]) -> impl Iterator<Item = usize> + 'a {
    let last = (text.len() + 1).saturating_sub(wanted.len().max(1));
    (0..last).filter(move |&at| {
        !wanted.is_empty() && (wanted.iter().zip(&text[at..])).all(|(w, word)| *w == word.text)
    })
}

fn holds(words: &[String], wanted: &[String]) -> bool {
    !wanted.is_empty() && words.windows(wanted.len()).any(|w| w == wanted)
}

/// Whether the name at `at` is a name of its own and not the end of a
/// longer one: "the Blade movies", not "the Dragon Blade movies".
fn stands_alone(text: &[Word], at: usize) -> bool {
    at == 0 || text[at].breaks || {
        let before = &text[at - 1];
        !before.capital || FUNCTION_WORDS.contains(&before.text.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::coming_titles;

    /// The cases the phone runs too.
    #[test]
    fn a_shared_word_is_no_evidence_and_these_are() {
        for case in coming_titles()["evidence"].as_array().unwrap() {
            let list = |json: &serde_json::Value| -> Vec<String> {
                serde_json::from_value(json.clone()).unwrap_or_default()
            };
            let text = |json: &serde_json::Value| json.as_str().unwrap_or_default().to_owned();
            let series = &case["series"];
            let title = &case["title"];
            let found = belongs(
                &TitleFacts {
                    media: serde_json::from_value(title["type"].clone()).ok(),
                    title: text(&title["title"]),
                    description: text(&title["description"]),
                    people: list(&title["people"]),
                    groups: list(&title["groups"]),
                },
                &SeriesFacts {
                    name: text(&series["name"]),
                    media: serde_json::from_value(series["type"].clone()).ok(),
                    parts: list(&series["parts"]),
                    makers: list(&series["makers"]),
                },
            );
            assert_eq!(found, case["belongs"], "{}", case["name"]);
        }
    }
}
