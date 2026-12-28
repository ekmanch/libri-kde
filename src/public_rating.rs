//! A title's public rating, the line under the details' Rating label
//! ("☆ TMDB 7.6 / 10"; FigCraft "Public rating rules (desktop)"): one
//! score from one source, never several. Movies, shows and anime take
//! TMDB's, out of 10 (an anime falls back to AniList's); games IGDB's,
//! out of 100 (else Steam's share of positive reviews); books Apple
//! Books', out of 5 (else Open Library's). Music has none. A fallback
//! answers only when the preferred source does not know the title or
//! has no rating for it, never because it could not be reached.
//!
//! The score is asked for when a title's details open, on the blocking
//! pool, and kept on this computer in `public_ratings.json` under the
//! cache folder, by entry id, with the day it was asked and what it was
//! asked for; never in `library.json` or `settings.json`. A title with
//! no rating anywhere is remembered too, so it is not asked about on
//! every look. After [`MAX_AGE_DAYS`] days it is asked again, the old
//! score showing meanwhile. A cleared cache only means asking again.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value, json};

use crate::lookup::store::JsonFile;
use crate::model::{Date, Entry, EntryKind, MediaType};

/// How long a score is shown before it is asked for again.
pub const MAX_AGE_DAYS: i64 = 7;

/// Who supplied a score, as the line names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Tmdb,
    AniList,
    Igdb,
    Steam,
    AppleBooks,
    OpenLibrary,
}

impl Provider {
    pub const ALL: [Provider; 6] = [
        Provider::Tmdb,
        Provider::AniList,
        Provider::Igdb,
        Provider::Steam,
        Provider::AppleBooks,
        Provider::OpenLibrary,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Provider::Tmdb => "TMDB",
            Provider::AniList => "AniList",
            Provider::Igdb => "IGDB",
            Provider::Steam => "Steam",
            Provider::AppleBooks => "Apple Books",
            Provider::OpenLibrary => "Open Library",
        }
    }

    /// The name in `public_ratings.json`.
    fn key(self) -> &'static str {
        match self {
            Provider::Tmdb => "tmdb",
            Provider::AniList => "anilist",
            Provider::Igdb => "igdb",
            Provider::Steam => "steam",
            Provider::AppleBooks => "apple_books",
            Provider::OpenLibrary => "open_library",
        }
    }

    fn from_key(key: &str) -> Option<Provider> {
        Provider::ALL.into_iter().find(|p| p.key() == key)
    }

    /// What the score is out of.
    pub fn scale(self) -> u32 {
        match self {
            Provider::Tmdb | Provider::AniList => 10,
            Provider::Igdb | Provider::Steam => 100,
            Provider::AppleBooks | Provider::OpenLibrary => 5,
        }
    }

    /// A score out of 100 is a whole number; the others show one decimal.
    fn decimals(self) -> usize {
        if self.scale() == 100 { 0 } else { 1 }
    }
}

/// One score on its source's own scale, rounded as it is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PublicRating {
    pub provider: Provider,
    pub score: f64,
}

impl PublicRating {
    /// `score` on `provider`'s scale; `None` for no score at all (zero,
    /// which the sources give a title nobody rated) or one off the scale.
    pub fn new(provider: Provider, score: f64) -> Option<PublicRating> {
        let unit = 10f64.powi(provider.decimals() as i32);
        let score = (score * unit).round() / unit;
        (score.is_finite() && score > 0.0 && score <= f64::from(provider.scale()))
            .then_some(PublicRating { provider, score })
    }

    /// "7.6", "84".
    pub fn score_text(&self) -> String {
        format!("{:.*}", self.provider.decimals(), self.score)
    }

    /// "/ 10".
    pub fn scale_text(&self) -> String {
        format!("/ {}", self.provider.scale())
    }

    /// What the line's tooltip says: the source that answered, and for
    /// Steam what its number is, "Steam, 98% positive", since that one is
    /// a share of reviews and not an average.
    pub fn source_text(&self) -> String {
        match self.provider {
            Provider::Steam => format!("Steam, {}% positive", self.score_text()),
            provider => provider.name().to_owned(),
        }
    }

    fn from_json(json: &Value) -> Option<PublicRating> {
        let provider = Provider::from_key(json["source"].as_str()?)?;
        PublicRating::new(provider, json["score"].as_f64()?)
    }
}

/// What the sources are asked about: a title of the library as far as
/// they need it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// The entry's id, which the answer is kept under.
    pub id: String,
    pub media: MediaType,
    /// An anime that is a movie, which TMDB lists among its movies.
    pub movie: bool,
    pub title: String,
    pub year: Option<u16>,
    pub creator: Option<String>,
    /// The entry's lookup id, "tmdb:movie:694".
    pub source: Option<String>,
    /// An anime's TMDB show, "tmdb:tv:209867".
    pub tmdb: Option<String>,
}

impl Ask {
    /// `None` for music, which has no public rating.
    pub fn of(entry: &Entry) -> Option<Ask> {
        (entry.media != MediaType::Music).then(|| Ask {
            id: entry.id.clone(),
            media: entry.media,
            movie: entry.kind == Some(EntryKind::Movie),
            title: entry.title.clone(),
            year: entry.year(),
            creator: entry.creator.clone().filter(|c| !c.is_empty()),
            source: entry.source.clone(),
            tmdb: entry.tmdb.clone(),
        })
    }

    /// A title Discover found, kept under its lookup id; `None` for music.
    pub fn of_found(found: &crate::discover::Found) -> Option<Ask> {
        (found.media != MediaType::Music).then(|| Ask {
            id: found.key.clone(),
            media: found.media,
            movie: found.source.starts_with("tmdb:movie:"),
            title: found.title.clone(),
            year: found.date().map(|released| released.year),
            creator: found.creator.clone().filter(|c| !c.is_empty()),
            source: Some(found.source.clone()).filter(|s| !s.is_empty()),
            tmdb: None,
        })
    }

    /// What an answer was for: the lookup ids, else the title, year and
    /// creator a search goes by. An answer kept for another key is not
    /// this title's any more (the entry was matched again, or renamed).
    pub fn key(&self) -> String {
        match (&self.source, &self.tmdb) {
            (Some(source), Some(tmdb)) => format!("{source} {tmdb}"),
            (Some(source), None) => source.clone(),
            (None, Some(tmdb)) => tmdb.clone(),
            (None, None) => format!(
                "{}|{}|{}",
                self.title,
                self.year.map(|y| y.to_string()).unwrap_or_default(),
                self.creator.as_deref().unwrap_or_default()
            ),
        }
    }

    /// The entry's lookup id when `provider` ("tmdb") issued it.
    pub fn source_from(&self, provider: &str) -> Option<&str> {
        self.source
            .as_deref()
            .filter(|source| crate::lookup::Match::provider_of(source) == provider)
    }

    /// Whether a search by title can be trusted to find this very title:
    /// only with its year known (for a book, its author will do). Without
    /// that the same title is a guess, and nothing is shown.
    pub fn is_clear(&self) -> bool {
        self.year.is_some() || (self.media == MediaType::Books && self.creator.is_some())
    }
}

/// What came back for an [`Ask`]: the score, `Some(None)` when no source
/// has one, and `None` when a source could not say (offline, refused).
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub id: String,
    pub key: String,
    pub rating: Option<Option<PublicRating>>,
}

#[derive(Debug, Clone, PartialEq)]
struct Record {
    key: String,
    checked: Date,
    rating: Option<PublicRating>,
}

impl Record {
    fn from_json(json: &Value) -> Option<Record> {
        Some(Record {
            key: json["for"].as_str()?.to_owned(),
            checked: json["checked"].as_str().and_then(Date::parse)?,
            rating: PublicRating::from_json(json),
        })
    }

    fn to_json(&self) -> Value {
        let mut json = json!({"for": self.key, "checked": self.checked.to_string()});
        if let Some(rating) = self.rating {
            json["source"] = json!(rating.provider.key());
            json["score"] = json!(rating.score);
        }
        json
    }
}

/// The scores on this computer: `public_ratings.json`.
#[derive(Debug, Clone, Default)]
pub struct Store {
    records: BTreeMap<String, Record>,
    file: Option<JsonFile>,
    /// The entries asked about now.
    asking: BTreeSet<String>,
    /// The entries whose ask failed this session, by what was asked: left
    /// alone until the next start.
    failed: BTreeSet<(String, String)>,
}

impl Store {
    /// The file under the cache folder `cache`, read when it is there;
    /// kept nowhere with `None`.
    pub fn at(cache: Option<&Path>) -> Store {
        let file = cache.map(|dir| JsonFile(dir.join("public_ratings.json")));
        let records = file
            .as_ref()
            .and_then(JsonFile::read)
            .and_then(|json| {
                Some(
                    json["ratings"]
                        .as_object()?
                        .iter()
                        .filter_map(|(id, value)| Some((id.clone(), Record::from_json(value)?)))
                        .collect(),
                )
            })
            .unwrap_or_default();
        Store {
            records,
            file,
            ..Store::default()
        }
    }

    /// The score the details show for `entry`: the one kept for it as it
    /// is now, however old.
    pub fn of(&self, entry: &Entry) -> Option<PublicRating> {
        self.of_ask(&Ask::of(entry)?)
    }

    /// The same for what a preview asked about.
    pub fn of_ask(&self, ask: &Ask) -> Option<PublicRating> {
        let record = self.records.get(&ask.id)?;
        (record.key == ask.key()).then_some(record.rating?)
    }

    /// Whether `ask` has no answer yet, or one [`MAX_AGE_DAYS`] old.
    pub fn is_due(&self, ask: &Ask, today: Date) -> bool {
        self.records.get(&ask.id).is_none_or(|record| {
            record.key != ask.key() || record.checked.days_until(today).abs() >= MAX_AGE_DAYS
        })
    }

    /// Marks `ask` as asked when it is due and not out or failed
    /// already; the caller then asks the sources.
    pub fn start(&mut self, ask: &Ask, today: Date) -> bool {
        if !self.is_due(ask, today)
            || self.asking.contains(&ask.id)
            || self.failed.contains(&(ask.id.clone(), ask.key()))
        {
            return false;
        }
        self.asking.insert(ask.id.clone());
        true
    }

    /// Keeps an answer and writes the file. One that could not be had
    /// leaves the score as it was.
    pub fn take(&mut self, answer: Answer, today: Date) {
        self.asking.remove(&answer.id);
        let Some(rating) = answer.rating else {
            self.failed.insert((answer.id, answer.key));
            return;
        };
        self.records.insert(
            answer.id,
            Record {
                key: answer.key,
                checked: today,
                rating,
            },
        );
        self.write();
    }

    /// An ask is out.
    pub fn busy(&self) -> bool {
        !self.asking.is_empty()
    }

    fn write(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let ratings: serde_json::Map<String, Value> = self
            .records
            .iter()
            .map(|(id, record)| (id.clone(), record.to_json()))
            .collect();
        if let Err(error) = file.write(&json!({"ratings": ratings})) {
            eprintln!("libri: could not write {}: {error}", file.0.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::TempDir;

    fn ask(source: Option<&str>) -> Ask {
        Ask {
            id: "movies/alien-1979".into(),
            media: MediaType::Movies,
            movie: false,
            title: "Alien".into(),
            year: Some(1979),
            creator: None,
            source: source.map(str::to_owned),
            tmdb: None,
        }
    }

    fn answer(ask: &Ask, rating: Option<Option<PublicRating>>) -> Answer {
        Answer {
            id: ask.id.clone(),
            key: ask.key(),
            rating,
        }
    }

    fn day(text: &str) -> Date {
        Date::parse(text).expect("a date")
    }

    #[test]
    fn a_score_reads_as_its_source_shows_it() {
        let tmdb = PublicRating::new(Provider::Tmdb, 7.649).expect("a score");
        assert_eq!(
            (tmdb.provider.name(), tmdb.score_text(), tmdb.scale_text()),
            ("TMDB", "7.6".into(), "/ 10".into())
        );
        // Halves round up, as on the phone.
        let half = PublicRating::new(Provider::Tmdb, 8.35).expect("a score");
        assert_eq!(half.score_text(), "8.4");
        let igdb = PublicRating::new(Provider::Igdb, 83.6).expect("a score");
        assert_eq!(
            (igdb.score_text(), igdb.scale_text()),
            ("84".into(), "/ 100".into())
        );
        let apple = PublicRating::new(Provider::AppleBooks, 4.0).expect("a score");
        assert_eq!(
            (
                apple.provider.name(),
                apple.score_text(),
                apple.scale_text()
            ),
            ("Apple Books", "4.0".into(), "/ 5".into())
        );
    }

    #[test]
    fn the_tooltip_names_the_source_and_what_a_steam_score_is() {
        let text = |provider, score| {
            PublicRating::new(provider, score)
                .expect("a score")
                .source_text()
        };
        assert_eq!(text(Provider::Tmdb, 7.6), "TMDB");
        assert_eq!(text(Provider::Igdb, 84.0), "IGDB");
        assert_eq!(text(Provider::AppleBooks, 4.3), "Apple Books");
        assert_eq!(text(Provider::Steam, 97.6), "Steam, 98% positive");
        assert_eq!(text(Provider::AniList, 8.6), "AniList");
        assert_eq!(text(Provider::OpenLibrary, 4.1), "Open Library");
    }

    #[test]
    fn zero_and_a_score_off_the_scale_are_no_rating() {
        assert_eq!(PublicRating::new(Provider::Tmdb, 0.0), None);
        assert_eq!(PublicRating::new(Provider::Tmdb, 0.04), None);
        assert_eq!(PublicRating::new(Provider::AppleBooks, 7.0), None);
        assert_eq!(PublicRating::new(Provider::Igdb, f64::NAN), None);
    }

    #[test]
    fn a_search_is_trusted_only_with_a_year_or_a_books_author() {
        let mut movie = ask(None);
        assert!(movie.is_clear());
        movie.year = None;
        movie.creator = Some("Ridley Scott".into());
        assert!(!movie.is_clear());
        movie.media = MediaType::Books;
        assert!(movie.is_clear());
    }

    #[test]
    fn an_answer_is_kept_a_week_and_then_asked_again() {
        let mut store = Store::default();
        let ask = ask(Some("tmdb:movie:348"));
        let today = day("2026-12-19");
        assert!(store.start(&ask, today));
        assert!(store.busy());
        // Out already: not asked twice.
        assert!(!store.start(&ask, today));
        let rating = PublicRating::new(Provider::Tmdb, 8.2);
        store.take(answer(&ask, Some(rating)), today);
        assert!(!store.busy());
        assert!(!store.start(&ask, today.add_days(6)));
        assert!(store.start(&ask, today.add_days(7)));
    }

    #[test]
    fn no_rating_anywhere_is_remembered_and_a_failure_is_not() {
        let mut store = Store::default();
        let ask = ask(Some("tmdb:movie:348"));
        let today = day("2026-12-19");
        assert!(store.start(&ask, today));
        store.take(answer(&ask, None), today);
        // Failed: nothing kept, and left alone for the session.
        assert!(store.is_due(&ask, today));
        assert!(!store.start(&ask, today));

        let mut store = Store::default();
        assert!(store.start(&ask, today));
        store.take(answer(&ask, Some(None)), today);
        assert!(!store.is_due(&ask, today));
    }

    #[test]
    fn an_answer_for_another_match_is_asked_again() {
        let mut store = Store::default();
        let first = ask(Some("tmdb:movie:348"));
        let today = day("2026-12-19");
        store.take(
            answer(&first, Some(PublicRating::new(Provider::Tmdb, 8.2))),
            today,
        );
        assert!(store.is_due(&ask(Some("tmdb:movie:349")), today));
    }

    #[test]
    fn the_file_keeps_the_scores_and_the_misses() {
        let dir = TempDir::new("public-ratings");
        let today = day("2026-12-19");
        let rated = ask(Some("tmdb:movie:348"));
        let mut unrated = ask(Some("tmdb:movie:1"));
        unrated.id = "movies/unrated".into();
        let mut store = Store::at(Some(&dir.0));
        store.take(
            answer(&rated, Some(PublicRating::new(Provider::Tmdb, 8.2))),
            today,
        );
        store.take(answer(&unrated, Some(None)), today);

        let text = std::fs::read_to_string(dir.path("public_ratings.json")).expect("file");
        let json: Value = serde_json::from_str(&text).expect("json");
        assert_eq!(
            json["ratings"]["movies/alien-1979"],
            json!({"for": "tmdb:movie:348", "checked": "2026-12-19", "source": "tmdb", "score": 8.2})
        );
        assert_eq!(
            json["ratings"]["movies/unrated"],
            json!({"for": "tmdb:movie:1", "checked": "2026-12-19"})
        );

        let read = Store::at(Some(&dir.0));
        assert!(!read.is_due(&rated, today));
        assert!(!read.is_due(&unrated, today));
        assert_eq!(
            read.records["movies/alien-1979"].rating,
            PublicRating::new(Provider::Tmdb, 8.2)
        );
    }
}
