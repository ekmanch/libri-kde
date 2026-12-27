//! Covers and the other things the lookups fetch for the
//! screens (a season's episodes, a series' parts, an album's track list,
//! IGDB's platforms), as the app keeps them between frames. The screens
//! say what they show (`Wants`), the app queues what is missing, runs a
//! few lookups at a time on tokio's blocking pool and hands the answers
//! back as messages; the views read the results here and draw the
//! placeholder until the image is on disk.
//!
//! The phone's rules (its DESIGN.md 10c): an entry with a `source` asks
//! that provider for its cover, one without is matched by title, year and
//! creator (a song by its album), except an album: it is linked to an
//! online match only when the owner connects it (`album_match`), so one
//! without a `source` shows its own cover (`cover_from`) or the
//! placeholder and its own tracks. The result goes into `artwork.json`
//! under the cache folder keyed to the title, year, creator, album, source
//! and `cover_from`, so an edit to any of those means a new lookup. Only a
//! real answer of no cover is a miss, tried again after fourteen days (a
//! day while the title is not out yet, since its art comes later); a
//! lookup that did not work out (offline, rate limited, not set up, a
//! server error) is kept in memory only and asked again a little later.
//! Image files live under `images/<sha1 of the url>.<format>`; a failed
//! download is not retried for six hours (thirty seconds when offline).
//!
//! One of the owner's own covers (`cover_from` naming a file in the
//! library repo, `covers`) is an image like the others, keyed by that
//! `repo:` value: it needs no lookup, and its file comes from GitHub or
//! is on this computer already, which the app sees to (`repo_wanted`,
//! `set_image`). A song shows the cover of its album when the album is
//! in the library and has one, whatever the song's own would be.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Task;
use iced::widget::image;
use serde_json::{Value, json};

use crate::clock::Timestamp;
use crate::covers;
use crate::lookup::split;
use crate::lookup::store::{
    self, IMAGE_RETRY, IMAGE_RETRY_OFFLINE, ImageFailure, ImageStore, JsonFile, Stores,
};
use crate::lookup::{
    self, Episode, FailureKind, GamePlatform, Reply, SeriesParts, Service, TrackInfo,
};
use crate::model::{Entry, EntryKind, Library, MediaType, Season};

/// How many cover and photo lookups run at once.
const CONCURRENCY: usize = 2;
/// How many image downloads run at once; the cover viewer's sharper copy
/// starts over that.
const DOWNLOADS: usize = 4;
/// How many track lists are fetched at a time.
const TRACK_LISTS_AT_ONCE: usize = 6;
/// How long a miss stands before the cover is looked for again.
const MISS_RETRY: i64 = 14 * 86_400;
/// And for a title that is not out yet, or has no date: its art is often
/// added between the announcement and the release.
const MISS_RETRY_UPCOMING: i64 = 86_400;
/// How long a lookup that did not work out waits before it is asked again
/// in this session.
const FAILURE_RETRY: Duration = Duration::from_secs(10 * 60);
/// How long `artwork.json` waits for more changes before it is written.
const WRITE_DELAY: Duration = Duration::from_secs(2);
/// The `artwork.json` format: 2 since misses are only real answers.
const VERSION: i64 = 2;
/// How long a stored series list is trusted before the lookup is asked
/// again, since a series grows.
const SERIES_REFRESH: i64 = 7 * 86_400;
/// How long after a season's last episode its stored list is trusted for
/// good.
const EPISODES_SETTLE: i64 = 30;
/// The source of a track list state for an album without a `source` the
/// fake has no list for.
const FAKE_UNLINKED: &str = "fake:unlinked";
/// And for one it answers for.
const FAKE_MATCHED: &str = "fake";
/// The session's prune runs this long after the start.
pub const PRUNE_DELAY: Duration = Duration::from_secs(15);

/// What the screens show right now, so the missing pieces are fetched:
/// entries whose covers are on screen, image
/// URLs the form shows (match thumbnails), and the entries whose series,
/// season or track list is open. `large` are the cover viewer's sharper
/// copies, fetched ahead of everything else and without waiting for a
/// free download; `sizes` the images whose width and height are read
/// from the file once it is here; `backdrops` the images a poster frame
/// shows (an album among posters), blurred once each (`blur`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wants {
    pub large: Vec<String>,
    pub sizes: Vec<String>,
    pub backdrops: Vec<String>,
    pub covers: Vec<String>,
    pub images: Vec<String>,
    pub series: Vec<String>,
    pub episodes: Vec<(String, u32)>,
    pub tracks: Vec<String>,
    pub platforms: bool,
    /// The entries whose details show, for their public rating
    /// (`public_rating`, which `App` asks for; nothing of `Artwork`'s).
    pub ratings: Vec<String>,
    /// The title Discover found whose preview is open, once it is out.
    pub found_ratings: Vec<crate::public_rating::Ask>,
}

/// One remembered answer: the URL, or a miss (no URL), with when it was
/// looked for and the id the entry was matched to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Record {
    key: String,
    url: Option<String>,
    source: Option<String>,
    /// The entry's `cover_from` found no image and `url` is the match's
    /// own cover (`Found::nothing`).
    nothing: bool,
    resolved: Timestamp,
}

impl Record {
    fn from_json(json: &Value) -> Option<Record> {
        use crate::lookup::http::str_at;
        Some(Record {
            key: str_at(json, "key")?.to_owned(),
            url: str_at(json, "url").map(str::to_owned),
            source: str_at(json, "source").map(str::to_owned),
            nothing: json.get("cover_from_missing").and_then(Value::as_bool) == Some(true),
            resolved: Timestamp::parse(str_at(json, "resolved")?)?,
        })
    }

    fn to_json(&self) -> Value {
        let mut json = json!({"key": self.key, "resolved": self.resolved.to_rfc3339()});
        if let Some(url) = &self.url {
            json["url"] = Value::String(url.clone());
        }
        if let Some(source) = &self.source {
            json["source"] = Value::String(source.clone());
        }
        if self.nothing {
            json["cover_from_missing"] = Value::Bool(true);
        }
        json
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ImageState {
    Ready(PathBuf),
    Failed(Instant),
}

/// Something fetched for an entry: loading, failed, none, or the value.
#[derive(Debug, Clone, PartialEq)]
pub enum Loaded<T> {
    /// Nothing known yet, and a lookup on its way (or waiting for the
    /// cover match that gives the id).
    Loading,
    /// The lookup gave no answer, and nothing is stored.
    Failed(FailureKind),
    /// The lookup knows nothing for this entry.
    None,
    Ready(T),
}

/// A season's episodes as the page shows them.
#[derive(Debug, Clone, PartialEq)]
pub struct EpisodesState {
    /// The id the episodes were asked for, so a changed source asks again.
    source: String,
    pub loaded: Loaded<Vec<Episode>>,
    loading: bool,
}

/// A series' parts as the inspector and the series page show them.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesState {
    source: String,
    asked: Option<String>,
    pub loaded: Loaded<SeriesParts>,
    /// The stored list is all there is: asking for a newer one failed.
    pub update_failed: bool,
    loading: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TracksState {
    source: String,
    pub loaded: Loaded<Vec<TrackInfo>>,
    loading: bool,
    /// This computer has no list, or one from before discs: the album is
    /// still to be asked for one.
    ask: bool,
}

/// What this computer's files hold of an album's track list.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredTracks {
    id: String,
    source: String,
    /// The list, and whether its discs are known
    /// (`Stores::read_track_list`).
    list: Option<(Vec<TrackInfo>, bool)>,
}

impl StoredTracks {
    fn read(stores: &Stores, albums: Vec<(String, String)>) -> Vec<StoredTracks> {
        let read = |(id, source): (String, String)| StoredTracks {
            list: stores.read_track_list(&source),
            id,
            source,
        };
        albums.into_iter().map(read).collect()
    }
}

/// An album's track list as the details show it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrackList<'a> {
    /// The lookup, or the match that gives the album its id, is on its
    /// way.
    Loading,
    /// The lookup or the match gave no answer: "Couldn't load the track
    /// list." with Retry.
    Failed,
    /// The tracks are the owner's own, in `Entry::tracks`, and nothing
    /// is looked up: the album has no online match, or its list was made
    /// by hand and wins over the match's.
    Own,
    /// The album is matched and its source has no track list.
    Missing,
    Ready(&'a [TrackInfo]),
}

/// A track list state forced for a look (`LIBRI_TRACKS`, the captures),
/// on every album with an online match until Retry is pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForcedTracks {
    Loading,
    Failed,
}

impl ForcedTracks {
    pub fn from_env(value: &str) -> Option<ForcedTracks> {
        match value {
            "loading" => Some(ForcedTracks::Loading),
            "failed" => Some(ForcedTracks::Failed),
            _ => None,
        }
    }
}

/// What a lookup task hands back.
#[derive(Debug, Clone)]
pub enum Message {
    CoverResolved {
        id: String,
        key: String,
        outcome: Result<Found, FailureKind>,
    },
    ImageFetched {
        url: String,
        outcome: Result<PathBuf, ImageFailure>,
    },
    Episodes {
        id: String,
        season: u32,
        source: String,
        step: Step<Vec<Episode>>,
    },
    Series {
        id: String,
        source: String,
        step: Step<SeriesParts>,
    },
    Tracks {
        id: String,
        source: String,
        outcome: Reply<Vec<TrackInfo>>,
    },
    /// What this computer's files hold of many albums' track lists.
    StoredTracks(Vec<StoredTracks>),
    Platforms(Reply<Vec<GamePlatform>>),
    /// An image's blurred copy for a poster frame, with how bright the
    /// image's edges are; none when it did not decode.
    Blurred {
        url: String,
        backdrop: Option<crate::blur::Backdrop>,
    },
    /// The session's prune, due; the app answers it with `prune` and
    /// Discover's covers.
    Prune,
    /// The image files the prune removed, by `key_for` of their URLs.
    Pruned(HashSet<String>),
}

/// One step of a load that shows what is stored before what is fetched.
#[derive(Debug, Clone, PartialEq)]
pub enum Step<T> {
    /// The stored value, with more to come when `more` is set.
    Stored {
        value: T,
        more: bool,
    },
    Fetched(Option<T>),
    /// The fetch failed; with a stored value shown, that stays.
    Failed(FailureKind),
}

/// The splits found from the seasons' shape, by entry id, shared with
/// the episode loads.
type FoundSplits = Arc<std::sync::Mutex<std::collections::BTreeMap<String, String>>>;

pub struct Artwork {
    /// The split each show's seasons were found to be in from their
    /// shape while its episodes were read, by entry id
    /// (`split::episodes_split`); the next change to the entry writes it.
    found_splits: FoundSplits,
    stores: Stores,
    images: Arc<ImageStore>,
    file: Option<JsonFile>,
    records: HashMap<String, Record>,
    failures: HashMap<String, (FailureKind, Instant)>,
    resolving: HashSet<String>,
    queue: Vec<Job>,
    image_states: HashMap<String, ImageState>,
    downloading: HashSet<String>,
    image_queue: Vec<String>,
    /// The owner's own covers the screens show that are not on this
    /// computer yet, by their `repo:` key; the app fetches them.
    repo_wanted: Vec<String>,
    /// The album entry each song shown belongs to (none when its album
    /// is not in the library), found once and kept until the library
    /// changes.
    albums: HashMap<String, Option<Entry>>,
    /// Images' widths and heights by URL, read once each (none when the
    /// header was not understood).
    sizes: HashMap<String, Option<(u32, u32)>>,
    /// The poster frames' blurred copies by URL, in memory only (none
    /// when the image did not decode), and the ones being made.
    backdrops: HashMap<String, Option<crate::blur::Backdrop>>,
    blurring: HashSet<String>,
    /// The artists' photos at the size of a disc, by URL: small copies
    /// of the files, which are kept whole for the viewer. `discs_wanted`
    /// are the photos that came and have no copy yet, `discs_making`
    /// the ones the app is making.
    discs: HashMap<String, PathBuf>,
    discs_wanted: Vec<String>,
    discs_making: HashSet<String>,
    series: HashMap<String, SeriesState>,
    episodes: HashMap<(String, u32), EpisodesState>,
    tracks: TrackLists,
    /// The albums whose lists are being read from this computer's files,
    /// with the `source` they are read for.
    reading: HashMap<String, String>,
    pub forced_tracks: Option<ForcedTracks>,
    platforms: Option<Reply<Vec<GamePlatform>>>,
    platforms_loading: bool,
    dirty: bool,
    changed_at: Option<Instant>,
    pruned: bool,
}

/// The albums' track lists by entry, with a number that is a new one after
/// every change (`Artwork::tracks_revision`): read as the map it is,
/// changed through `edit` alone.
#[derive(Default)]
struct TrackLists {
    lists: HashMap<String, TracksState>,
    revision: u64,
}

impl TrackLists {
    fn edit(&mut self) -> &mut HashMap<String, TracksState> {
        self.revision = crate::repo::next_revision();
        &mut self.lists
    }
}

impl std::ops::Deref for TrackLists {
    type Target = HashMap<String, TracksState>;

    fn deref(&self) -> &Self::Target {
        &self.lists
    }
}

/// Whether `url` is an artist's photo in the repo (`covers::artists`).
fn is_artist_photo(url: &str) -> bool {
    covers::repo_path(url)
        .and_then(covers::artists::slug_of_path)
        .is_some()
}

#[derive(Debug, Clone)]
enum Job {
    Entry(Box<Entry>),
}

impl std::fmt::Debug for Artwork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Artwork")
            .field("records", &self.records.len())
            .field("images", &self.image_states.len())
            .finish_non_exhaustive()
    }
}

impl Default for Artwork {
    fn default() -> Self {
        Artwork::at(None)
    }
}

impl Artwork {
    /// The cache folder's files, for a lookup the form runs itself (the
    /// splits of the show being edited).
    pub fn stores(&self) -> &Stores {
        &self.stores
    }

    /// The split the seasons of the entry `id` were found to be in when
    /// its episodes were read.
    pub fn found_split(&self, id: &str) -> Option<String> {
        let found = self.found_splits.lock().unwrap_or_else(|e| e.into_inner());
        found.get(id).cloned()
    }

    /// The state over the cache folder `dir`; none keeps everything in
    /// memory (the tests, the mock runs).
    pub fn at(dir: Option<PathBuf>) -> Artwork {
        let file = dir.as_ref().map(|d| JsonFile(d.join("artwork.json")));
        let mut artwork = Artwork {
            found_splits: FoundSplits::default(),
            stores: Stores::at(dir.clone()),
            images: Arc::new(ImageStore::at(dir)),
            file,
            records: HashMap::new(),
            failures: HashMap::new(),
            resolving: HashSet::new(),
            queue: Vec::new(),
            image_states: HashMap::new(),
            downloading: HashSet::new(),
            image_queue: Vec::new(),
            repo_wanted: Vec::new(),
            albums: HashMap::new(),
            sizes: HashMap::new(),
            backdrops: HashMap::new(),
            blurring: HashSet::new(),
            discs: HashMap::new(),
            discs_wanted: Vec::new(),
            discs_making: HashSet::new(),
            series: HashMap::new(),
            episodes: HashMap::new(),
            tracks: TrackLists::default(),
            reading: HashMap::new(),
            forced_tracks: None,
            platforms: None,
            platforms_loading: false,
            dirty: false,
            changed_at: None,
            pruned: false,
        };
        artwork.load();
        artwork
    }

    /// Reads `artwork.json` once. The misses of a version 1 file, which
    /// could be failed lookups, are dropped and looked for again.
    fn load(&mut self) {
        let Some(json) = self.file.as_ref().and_then(JsonFile::read) else {
            return;
        };
        let read = |into: &mut HashMap<String, Record>, value: Option<&Value>| {
            if let Some(Value::Object(map)) = value {
                for (key, value) in map {
                    if let Some(record) = Record::from_json(value) {
                        into.insert(key.clone(), record);
                    }
                }
            }
        };
        read(&mut self.records, json.get("entries"));
        if lookup::http::int_at(&json, "version") != Some(VERSION) {
            self.records.retain(|_, r| r.url.is_some());
            self.mark_dirty();
        }
    }

    fn mark_dirty(&mut self) {
        if self.file.is_some() {
            self.dirty = true;
            self.changed_at.get_or_insert_with(Instant::now);
        }
    }

    /// Writes the records when something changed a moment ago, or at once
    /// with `now`.
    fn flush(&mut self, now: bool) {
        if !self.dirty {
            return;
        }
        if !now && self.changed_at.is_some_and(|at| at.elapsed() < WRITE_DELAY) {
            return;
        }
        let Some(file) = &self.file else {
            self.dirty = false;
            return;
        };
        let map = |records: &HashMap<String, Record>| {
            Value::Object(
                records
                    .iter()
                    .map(|(k, r)| (k.clone(), r.to_json()))
                    .collect(),
            )
        };
        let _ = file.write(&json!({
            "version": VERSION,
            "entries": map(&self.records),
        }));
        self.dirty = false;
        self.changed_at = None;
    }

    /// Whether a lookup, a download or a blur is queued or on its way
    /// (the screenshot tour and the check of the online links wait for
    /// none).
    pub fn busy(&self) -> bool {
        !self.resolving.is_empty()
            || !self.queue.is_empty()
            || !self.downloading.is_empty()
            || !self.image_queue.is_empty()
            || !self.blurring.is_empty()
            || self.platforms_loading
            || self.series.values().any(|state| state.loading)
            || self.episodes.values().any(|state| state.loading)
            || self.tracks.values().any(|state| state.loading)
            || !self.reading.is_empty()
    }

    // What the views read.

    /// What identifies the entry for its record: a change to any of these
    /// means a new lookup.
    pub fn key_for(entry: &Entry) -> String {
        [
            entry.title.as_str(),
            &entry.year().map(|y| y.to_string()).unwrap_or_default(),
            entry.creator.as_deref().unwrap_or_default(),
            entry.album.as_deref().unwrap_or_default(),
            entry.source.as_deref().unwrap_or_default(),
            entry.cover_from.as_deref().unwrap_or_default(),
        ]
        .join("|")
    }

    fn record_of(&self, entry: &Entry) -> Option<&Record> {
        self.records
            .get(&entry.id)
            .filter(|r| r.key == Artwork::key_for(entry))
            // Found by a build that matched albums by itself: neither its
            // id nor its cover is the album's.
            .filter(|r| r.source.is_none() || !crate::music::is_unlinked_album(entry))
    }

    /// The cover's image key when it is already known: the URL the
    /// lookup gave, or the `repo:` value of one of the owner's files. A
    /// song has its album's while the album is in the library with a
    /// cover.
    pub fn cover_url<'a>(&'a self, entry: &'a Entry) -> Option<&'a str> {
        if let Some(Some(album)) = self.albums.get(&entry.id)
            && let Some(url) = self.own_cover_url(album)
        {
            return Some(url);
        }
        self.own_cover_url(entry)
    }

    /// The entry's own cover, a song's album left aside.
    pub fn own_cover_url<'a>(&'a self, entry: &'a Entry) -> Option<&'a str> {
        if let Some(cover_from) = entry.cover_from.as_deref()
            && covers::repo_path(cover_from).is_some()
        {
            return Some(cover_from);
        }
        self.record_of(entry).and_then(|r| r.url.as_deref())
    }

    /// Whether the entry's `cover_from` is known to find no image: its
    /// source answered that it has none, and the match's own cover is
    /// shown. The form's next Save then removes the `cover_from`.
    pub fn cover_from_finds_nothing(&self, entry: &Entry) -> bool {
        self.record_of(entry).is_some_and(|r| r.nothing)
    }

    /// The album entry in the library the song `id` shows the cover of,
    /// once a screen has shown the song.
    pub fn album_of(&self, id: &str) -> Option<&Entry> {
        self.albums.get(id).and_then(Option::as_ref)
    }

    /// The library changed: which album a song belongs to is found
    /// again.
    pub fn library_changed(&mut self) {
        self.albums.clear();
    }

    /// The owner's covers the screens asked for since the last call that
    /// are not on this computer.
    pub fn take_repo_wanted(&mut self) -> Vec<String> {
        std::mem::take(&mut self.repo_wanted)
    }

    /// One of the owner's covers is on this computer, at `path`.
    pub fn set_image(&mut self, url: &str, path: PathBuf) {
        self.sizes.remove(url);
        self.backdrops.remove(url);
        self.discs.remove(url);
        if is_artist_photo(url) && !self.discs_wanted.iter().any(|wanted| wanted == url) {
            self.discs_wanted.push(url.to_owned());
        }
        self.image_states
            .insert(url.to_owned(), ImageState::Ready(path));
    }

    /// One of the owner's covers could not be fetched; it is asked for
    /// again after a while.
    pub fn set_image_failed(&mut self, url: &str) {
        self.image_states.insert(
            url.to_owned(),
            ImageState::Failed(Instant::now() + IMAGE_RETRY_OFFLINE),
        );
    }

    /// Forgets an image's file, size and blurred copy: the file was
    /// deleted, moved or replaced.
    pub fn forget_image(&mut self, url: &str) {
        self.image_states.remove(url);
        self.sizes.remove(url);
        self.backdrops.remove(url);
        self.discs.remove(url);
    }

    /// An artist's photo as a disc draws it: the small copy once it is
    /// made, the file itself until then.
    pub fn disc(&self, url: &str) -> Option<image::Handle> {
        match self.discs.get(url) {
            Some(path) => Some(image::Handle::from_path(path)),
            None => self.image(url),
        }
    }

    /// The artists' photos that came since the last call and have no
    /// small copy yet, each with its file; the app makes the copies.
    pub fn take_discs_wanted(&mut self) -> Vec<(String, PathBuf)> {
        let wanted = std::mem::take(&mut self.discs_wanted);
        let mut photos = Vec::new();
        for url in wanted {
            if let Some(path) = self.image_path(&url)
                && self.discs_making.insert(url.clone())
            {
                photos.push((url, path));
            }
        }
        photos
    }

    /// The small copy of the photo at `url` was made from `file` (none:
    /// the file is small already, or the copy could not be made). One
    /// made from a file replaced meanwhile is dropped; the new file's is
    /// on its way.
    pub fn set_disc(&mut self, url: &str, file: &Path, disc: Option<PathBuf>) {
        self.discs_making.remove(url);
        let current = self.image_path(url).is_some_and(|path| path == file);
        match disc {
            Some(disc) if current => {
                self.discs.insert(url.to_owned(), disc);
            }
            _ if !current
                && self.image_path(url).is_some()
                && !self.discs_wanted.iter().any(|wanted| wanted == url) =>
            {
                self.discs_wanted.push(url.to_owned());
            }
            _ => {}
        }
    }

    /// Every small copy is made again: the discs' size in pixels changed
    /// (the window moved to a screen with another scale).
    pub fn remake_discs(&mut self) {
        self.discs.clear();
        self.discs_wanted = (self.image_states.iter())
            .filter(|(url, state)| matches!(state, ImageState::Ready(_)) && is_artist_photo(url))
            .map(|(url, _)| url.clone())
            .collect();
    }

    /// Forgets every one of the owner's covers, so each is looked for
    /// again (a new list came from GitHub).
    pub fn forget_repo_images(&mut self) {
        let is_repo = |url: &String| covers::repo_path(url).is_some();
        self.image_states.retain(|url, _| !is_repo(url));
        self.sizes.retain(|url, _| !is_repo(url));
        self.backdrops.retain(|url, _| !is_repo(url));
        self.discs.clear();
        self.discs_wanted.clear();
    }

    /// The lookup id the entry was matched to on this computer, when
    /// known, for its series, episodes and track list: its own `source`,
    /// else the id its cover was matched to. An album has its own
    /// `source` or none.
    pub fn source_of(&self, entry: &Entry) -> Option<String> {
        entry
            .source
            .clone()
            .or_else(|| self.record_of(entry).and_then(|r| r.source.clone()))
    }

    /// The entry's cover, once it is on this computer.
    pub fn cover(&self, entry: &Entry) -> Option<image::Handle> {
        self.image(self.cover_url(entry)?)
    }

    /// An image by URL, once it is on this computer.
    pub fn image(&self, url: &str) -> Option<image::Handle> {
        match self.image_states.get(url) {
            Some(ImageState::Ready(path)) => Some(image::Handle::from_path(path)),
            _ => None,
        }
    }

    /// Where an image is on this computer, once it is.
    pub fn image_path(&self, url: &str) -> Option<PathBuf> {
        match self.image_states.get(url) {
            Some(ImageState::Ready(path)) => Some(path.clone()),
            _ => None,
        }
    }

    /// An image's width and height, once it is on this computer and was
    /// wanted in `Wants::sizes`.
    pub fn image_size(&self, url: &str) -> Option<(u32, u32)> {
        self.sizes.get(url).copied().flatten()
    }

    /// An image's blurred copy for a poster frame, and whether the image
    /// is light at its edges, once it is made (it was wanted in
    /// `Wants::backdrops`).
    pub fn backdrop(&self, url: &str) -> Option<crate::blur::Backdrop> {
        self.backdrops.get(url).cloned().flatten()
    }

    /// Whether the image's download failed and is not to be tried again
    /// yet.
    pub fn image_failed(&self, url: &str) -> bool {
        matches!(self.image_states.get(url), Some(ImageState::Failed(until)) if Instant::now() < *until)
    }

    pub fn series_for(&self, entry: &Entry) -> Option<&SeriesState> {
        self.series.get(&entry.id)
    }

    pub fn episodes_for(&self, entry: &Entry, season: u32) -> Option<&EpisodesState> {
        self.episodes.get(&(entry.id.clone(), season))
    }

    pub fn tracks_for(&self, entry: &Entry) -> Option<&TracksState> {
        self.tracks.get(&entry.id)
    }

    /// The tracks of the album's online match as this computer has them:
    /// in memory, else in the cache. Nothing is asked for them.
    pub fn known_tracks(&self, entry: &Entry) -> Vec<TrackInfo> {
        match self.tracks.get(&entry.id).map(|state| &state.loaded) {
            Some(Loaded::Ready(tracks)) => tracks.clone(),
            _ => {
                let source = entry.source.as_deref();
                let stored = source.and_then(|source| self.stores.read_tracks(source));
                stored.unwrap_or_default()
            }
        }
    }

    /// The album's track list as the details show it.
    pub fn track_list(&self, entry: &Entry) -> TrackList<'_> {
        let state = self.tracks.get(&entry.id);
        // The fake knows the lists of the fixture's albums, which carry
        // no `source`: they stand for linked ones.
        let linked = state.is_some_and(|state| state.source == FAKE_MATCHED);
        if crate::music::has_own_list(entry) || (crate::music::is_unlinked_album(entry) && !linked)
        {
            return TrackList::Own;
        }
        match (self.forced_tracks, state.map(|s| &s.loaded)) {
            (Some(ForcedTracks::Loading), _) => TrackList::Loading,
            (Some(ForcedTracks::Failed), _) => TrackList::Failed,
            (None, None | Some(Loaded::Loading)) => TrackList::Loading,
            (None, Some(Loaded::Failed(_))) => TrackList::Failed,
            (None, Some(Loaded::None)) => TrackList::Missing,
            (None, Some(Loaded::Ready(tracks))) => TrackList::Ready(tracks),
        }
    }

    /// What `track_list` answers by, besides the entry: the same as long as
    /// no album's list came, went or was forced to a state.
    pub fn tracks_revision(&self) -> (u64, Option<ForcedTracks>) {
        (self.tracks.revision, self.forced_tracks)
    }

    /// Retry on "Couldn't load the track list.": the failed lookup is
    /// forgotten, so the next refresh asks again.
    pub fn retry_tracks(&mut self, id: &str) {
        self.forced_tracks = None;
        self.reading.remove(id);
        self.tracks.edit().remove(id);
    }

    /// What the background read of the albums' lists hands back.
    #[cfg(test)]
    pub fn read_stored(&self) -> Message {
        let albums = self.reading.clone().into_iter().collect();
        Message::StoredTracks(StoredTracks::read(&self.stores, albums))
    }

    /// An album's track list as if a lookup had just answered.
    #[cfg(test)]
    pub fn set_tracks(&mut self, id: &str, tracks: Vec<TrackInfo>) {
        self.tracks.edit().insert(
            id.to_owned(),
            TracksState {
                source: "test".into(),
                loaded: Loaded::Ready(tracks),
                loading: false,
                ask: false,
            },
        );
    }

    /// IGDB's platforms, once loaded; `None` while loading or before.
    pub fn platforms(&self) -> Option<&Reply<Vec<GamePlatform>>> {
        self.platforms.as_ref()
    }

    pub fn platform_named(&self, name: &str) -> Option<GamePlatform> {
        self.platforms
            .as_ref()
            .and_then(|p| p.as_ref().ok())
            .and_then(|list| list.iter().find(|p| p.name == name))
            .cloned()
    }

    // What the app says.

    /// Forgets what was found for `id`, so the next look asks again (after
    /// a pick in the form set a source).
    pub fn forget(&mut self, id: &str) {
        if self.records.remove(id).is_some() {
            self.mark_dirty();
        }
        self.series.remove(id);
        self.reading.remove(id);
        self.tracks.edit().remove(id);
        self.episodes.retain(|(entry, _), _| entry != id);
    }

    /// Takes `wants` on board and starts what is missing, a few at a time.
    /// With an instant service (the fake) everything is answered on the
    /// spot and no task is returned.
    pub fn refresh(
        &mut self,
        wants: &Wants,
        library: &Library,
        service: &Arc<Service>,
    ) -> Task<Message> {
        self.queue.clear();
        self.image_queue.clear();
        let now = Instant::now();
        self.failures
            .retain(|_, (_, at)| now.duration_since(*at) < FAILURE_RETRY);
        for url in &wants.large {
            self.want_image(url);
        }
        // The viewer is open on them: they start whatever else is
        // downloading.
        let urgent = self.image_queue.len();
        for id in &wants.covers {
            if let Some(entry) = library.entry(id) {
                self.want_cover(entry);
                // A song shows its album's cover.
                if crate::music::is_song(entry) && entry.media == MediaType::Music {
                    let album = self.albums.entry(id.clone()).or_insert_with(|| {
                        crate::music::album_of_song(&library.entries, entry).cloned()
                    });
                    if let Some(album) = album.clone() {
                        self.want_cover(&album);
                    }
                }
            }
        }
        for url in &wants.images {
            self.want_image(url);
        }
        for url in &wants.sizes {
            if !self.sizes.contains_key(url)
                && let Some(ImageState::Ready(path)) = self.image_states.get(url)
            {
                let size = lookup::store::image_size_of(path);
                self.sizes.insert(url.clone(), size);
            }
        }
        let mut tasks = Vec::new();
        for url in &wants.backdrops {
            tasks.extend(self.want_backdrop(url));
        }
        for id in &wants.series {
            if let Some(entry) = library.entry(id) {
                tasks.extend(self.want_series(entry, service));
            }
        }
        for (id, season) in &wants.episodes {
            if let Some(entry) = library.entry(id)
                && let Some(season) = entry.season_list().iter().find(|s| s.season == *season)
            {
                tasks.extend(self.want_episodes(entry, season, service));
            }
        }
        // An album whose details open has its list read here, so it is in
        // their first frame. A Songs search wants every album's, hundreds
        // of files: those are read in the background, all in one answer.
        let unread = self.unread_tracks(wants, library, service);
        if unread.len() <= TRACK_LISTS_AT_ONCE {
            let read = StoredTracks::read(&self.stores, unread);
            self.take_stored(read);
        } else {
            let stores = self.stores.clone();
            let albums = unread.clone();
            tasks.push(Task::perform(
                crate::app::blocking(move || Ok(StoredTracks::read(&stores, albums))),
                move |read| {
                    // The read broke off: every album is asked instead.
                    Message::StoredTracks(read.unwrap_or_else(|_| {
                        let none = |(id, source)| StoredTracks {
                            id,
                            source,
                            list: None,
                        };
                        unread.clone().into_iter().map(none).collect()
                    }))
                },
            ));
        }
        // The ones not on this computer are fetched a few at a time, in
        // the order wanted.
        let fetching = self.tracks.values().filter(|s| s.loading).count();
        let room = TRACK_LISTS_AT_ONCE.saturating_sub(fetching);
        let ask = |id: &&String| {
            self.tracks.get(*id).is_some_and(|state| state.ask)
                && library
                    .entry(id)
                    .is_some_and(|e| !crate::music::has_own_list(e))
        };
        let ask: Vec<String> = wants
            .tracks
            .iter()
            .filter(ask)
            .take(room)
            .cloned()
            .collect();
        tasks.extend(ask.iter().filter_map(|id| self.fetch_tracks(id, service)));
        if wants.platforms {
            tasks.extend(self.want_platforms(service));
        }
        tasks.extend(self.start(service, urgent));
        self.flush(false);
        Task::batch(tasks)
    }

    fn want_cover(&mut self, entry: &Entry) {
        // One of the owner's files needs no lookup; an entry with no
        // source is still matched below, for its series.
        if let Some(cover_from) = entry.cover_from.as_deref()
            && covers::repo_path(cover_from).is_some()
        {
            self.want_image(cover_from);
            if entry.source.is_some() {
                return;
            }
        }
        // An album is never matched here: its own cover or none.
        if crate::music::is_unlinked_album(entry)
            && !entry
                .cover_from
                .as_deref()
                .is_some_and(|from| covers::repo_path(from).is_none())
        {
            return;
        }
        if let Some(record) = self.record_of(entry) {
            match &record.url {
                Some(url) => {
                    let url = url.clone();
                    self.want_image(&url);
                    return;
                }
                None if Timestamp::now().0 - record.resolved.0
                    < miss_retry(entry, Timestamp::now().local_date()) =>
                {
                    return;
                }
                None => {}
            }
        }
        let job = format!("entry:{}", entry.id);
        if self.failures.contains_key(&job) || self.resolving.contains(&job) {
            return;
        }
        if !self
            .queue
            .iter()
            .any(|j| matches!(j, Job::Entry(e) if e.id == entry.id))
        {
            self.queue.push(Job::Entry(Box::new(entry.clone())));
        }
    }

    /// Starts the blurred copy of an image that is on this computer.
    fn want_backdrop(&mut self, url: &str) -> Option<Task<Message>> {
        if self.backdrops.contains_key(url) || self.blurring.contains(url) {
            return None;
        }
        let Some(ImageState::Ready(path)) = self.image_states.get(url) else {
            return None;
        };
        let path = path.clone();
        let url = url.to_owned();
        self.blurring.insert(url.clone());
        Some(Task::perform(
            crate::app::blocking(move || Ok(crate::blur::backdrop(&path))),
            move |result| Message::Blurred {
                url: url.clone(),
                backdrop: result.ok().flatten(),
            },
        ))
    }

    fn want_image(&mut self, url: &str) {
        match self.image_states.get(url) {
            Some(ImageState::Ready(_)) => return,
            Some(ImageState::Failed(until)) if Instant::now() < *until => return,
            _ => {}
        }
        // The owner's own covers are the app's to fetch, from GitHub.
        if covers::repo_path(url).is_some() {
            if !self.repo_wanted.iter().any(|wanted| wanted == url) {
                self.repo_wanted.push(url.to_owned());
            }
            return;
        }
        if let Some(path) = self.images.cached(url) {
            self.image_states
                .insert(url.to_owned(), ImageState::Ready(path));
            return;
        }
        if !self.downloading.contains(url) && !self.image_queue.iter().any(|u| u == url) {
            self.image_queue.push(url.to_owned());
        }
    }

    /// Starts the queued lookups and downloads, within the limits; the
    /// first `urgent` downloads of the queue start over the limit.
    fn start(&mut self, service: &Arc<Service>, urgent: usize) -> Vec<Task<Message>> {
        let mut tasks = Vec::new();
        while self.resolving.len() < CONCURRENCY && !self.queue.is_empty() {
            let job = self.queue.remove(0);
            match job {
                Job::Entry(entry) => {
                    let id = entry.id.clone();
                    let key = Artwork::key_for(&entry);
                    if service.is_instant() {
                        let outcome = resolve(service, &entry).map_err(|f| f.kind);
                        self.cover_resolved(id, key, outcome);
                        continue;
                    }
                    self.resolving.insert(format!("entry:{id}"));
                    let service = service.clone();
                    tasks.push(Task::perform(
                        crate::app::blocking(move || Ok(resolve(&service, &entry))),
                        move |result| Message::CoverResolved {
                            id: id.clone(),
                            key: key.clone(),
                            outcome: result
                                .unwrap_or_else(|_| Err(lookup::Failure::other("no answer")))
                                .map_err(|f| f.kind),
                        },
                    ));
                }
            }
        }
        // The fake has no images to fetch; nothing leaves a mock run.
        if service.is_instant() {
            self.image_queue.clear();
        }
        let mut urgent = urgent;
        while !self.image_queue.is_empty() && (urgent > 0 || self.downloading.len() < DOWNLOADS) {
            urgent = urgent.saturating_sub(1);
            let url = self.image_queue.remove(0);
            self.downloading.insert(url.clone());
            let images = self.images.clone();
            let fetched = url.clone();
            tasks.push(Task::perform(
                crate::app::blocking(move || Ok(images.fetch(&fetched))),
                move |result| Message::ImageFetched {
                    url: url.clone(),
                    outcome: result.unwrap_or_else(|e| Err(ImageFailure::Other(e))),
                },
            ));
        }
        tasks
    }

    fn cover_resolved(&mut self, id: String, key: String, outcome: Result<Found, FailureKind>) {
        self.resolving.remove(&format!("entry:{id}"));
        match outcome {
            Ok(Found {
                url,
                source,
                nothing,
            }) => {
                self.failures.remove(&format!("entry:{id}"));
                if let Some(url) = &url {
                    self.want_image(url);
                }
                self.records.insert(
                    id,
                    Record {
                        key,
                        url,
                        source,
                        nothing,
                        resolved: Timestamp::now(),
                    },
                );
                self.mark_dirty();
            }
            Err(kind) => {
                self.failures
                    .insert(format!("entry:{id}"), (kind, Instant::now()));
            }
        }
    }

    /// A season's episodes: the stored list at once, and a fetch unless the
    /// list is settled.
    fn want_episodes(
        &mut self,
        entry: &Entry,
        season: &Season,
        service: &Arc<Service>,
    ) -> Option<Task<Message>> {
        let key = (entry.id.clone(), season.season);
        if service.is_instant() {
            let key_clone = key.clone();
            self.episodes
                .entry(key_clone)
                .or_insert_with(|| EpisodesState {
                    source: "fake".into(),
                    loaded: Loaded::Ready(lookup::fake::episodes(entry, season)),
                    loading: false,
                });
            return None;
        }
        // The id with the split and the TMDB show the entry names, so a
        // change to either (a sync from the phone) asks again.
        let asked = self.source_of(entry).map(|own| {
            let from = entry.seasons_from.as_deref().unwrap_or_default();
            format!("{own}|{from}|{}", entry.tmdb.as_deref().unwrap_or_default())
        });
        let Some(source) = asked else {
            // The cover match gives the id; until then, loading.
            self.episodes.entry(key).or_insert(EpisodesState {
                source: String::new(),
                loaded: Loaded::Loading,
                loading: false,
            });
            return None;
        };
        if let Some(state) = self.episodes.get(&key)
            && state.source == source
            && (state.loading || state.loaded != Loaded::Loading)
        {
            return None;
        }
        self.episodes.insert(
            key.clone(),
            EpisodesState {
                source: source.clone(),
                loaded: Loaded::Loading,
                loading: true,
            },
        );
        let service = service.clone();
        let stores = self.stores.clone();
        let (id, number) = key;
        let own = self.source_of(entry).unwrap_or_default();
        let show = entry.clone();
        let found = self.found_splits.clone();
        Some(
            crate::app::steps(move |step: &mut dyn FnMut(Step<Vec<Episode>>)| {
                load_episodes(&service, &stores, &own, &show, number, &found, step);
            })
            .map(move |step| Message::Episodes {
                id: id.clone(),
                season: number,
                source: source.clone(),
                step,
            }),
        )
    }

    /// A series' parts: the stored list at once, and a fetch once it is a
    /// week old or was asked for another name.
    fn want_series(&mut self, entry: &Entry, service: &Arc<Service>) -> Option<Task<Message>> {
        let asked = entry.series.as_ref().map(|s| s.name.clone());
        if service.is_instant() {
            if self.series.get(&entry.id).is_some_and(|s| s.asked == asked) {
                return None;
            }
            let parts = asked
                .as_deref()
                .and_then(|name| lookup::fake::series_parts(entry.media, name));
            self.series.insert(
                entry.id.clone(),
                SeriesState {
                    source: "fake".into(),
                    asked,
                    loaded: parts.map_or(Loaded::None, Loaded::Ready),
                    update_failed: false,
                    loading: false,
                },
            );
            return None;
        }
        let Some(source) = self.source_of(entry) else {
            self.series.entry(entry.id.clone()).or_insert(SeriesState {
                source: String::new(),
                asked: asked.clone(),
                loaded: Loaded::Loading,
                update_failed: false,
                loading: false,
            });
            return None;
        };
        if let Some(state) = self.series.get(&entry.id)
            && state.source == source
            && state.asked == asked
            && (state.loading || state.loaded != Loaded::Loading)
        {
            return None;
        }
        self.series.insert(
            entry.id.clone(),
            SeriesState {
                source: source.clone(),
                asked: asked.clone(),
                loaded: Loaded::Loading,
                update_failed: false,
                loading: true,
            },
        );
        let service = service.clone();
        let stores = self.stores.clone();
        let id = entry.id.clone();
        let own = source.clone();
        Some(
            crate::app::steps(move |step: &mut dyn FnMut(Step<SeriesParts>)| {
                load_series(&service, &stores, &own, asked.as_deref(), step);
            })
            .map(move |step| Message::Series {
                id: id.clone(),
                source: source.clone(),
                step,
            }),
        )
    }

    /// The albums of `wants` whose track lists this computer's files have
    /// to be looked at for, each with its `source`: not here yet, not
    /// being read. The fake's lists are here at once.
    fn unread_tracks(
        &mut self,
        wants: &Wants,
        library: &Library,
        service: &Arc<Service>,
    ) -> Vec<(String, String)> {
        let mut unread = Vec::new();
        for entry in wants.tracks.iter().filter_map(|id| library.entry(id)) {
            if service.is_instant() {
                self.fake_tracks(entry);
                continue;
            }
            // The album's own list, or no online match to ask.
            if crate::music::has_own_list(entry) {
                continue;
            }
            let Some(source) = &entry.source else {
                continue;
            };
            let state = self.tracks.get(&entry.id);
            if state.is_some_and(|state| state.source == *source)
                || self.reading.get(&entry.id) == Some(source)
            {
                continue;
            }
            if state.is_some() {
                // The list of the match the album had before.
                self.tracks.edit().remove(&entry.id);
            }
            self.reading.insert(entry.id.clone(), source.clone());
            unread.push((entry.id.clone(), source.clone()));
        }
        unread
    }

    /// Takes in what this computer's files hold. A list from before discs
    /// shows until its album is asked again.
    fn take_stored(&mut self, read: Vec<StoredTracks>) {
        for StoredTracks { id, source, list } in read {
            if self.reading.get(&id) != Some(&source) {
                continue;
            }
            self.reading.remove(&id);
            let ask = list.as_ref().is_none_or(|(_, discs)| !discs);
            let state = TracksState {
                source,
                loaded: list.map_or(Loaded::Loading, |(tracks, _)| Loaded::Ready(tracks)),
                loading: false,
                ask,
            };
            self.tracks.edit().insert(id, state);
        }
    }

    fn fake_tracks(&mut self, entry: &Entry) {
        if self.tracks.contains_key(&entry.id) {
            return;
        }
        let tracks = lookup::fake::track_list(crate::music::artist_of(entry), &entry.title);
        // The fixture's albums carry no `source`: one the fake
        // has a list for stands for a linked album.
        let source = if tracks.is_none() && entry.source.is_none() {
            FAKE_UNLINKED
        } else {
            FAKE_MATCHED
        };
        let state = TracksState {
            source: source.into(),
            loaded: tracks.map_or(Loaded::None, Loaded::Ready),
            loading: false,
            ask: false,
        };
        self.tracks.edit().insert(entry.id.clone(), state);
    }

    /// Asks the album `id` for its track list.
    fn fetch_tracks(&mut self, id: &str, service: &Arc<Service>) -> Option<Task<Message>> {
        let state = self.tracks.edit().get_mut(id)?;
        state.ask = false;
        state.loading = true;
        let source = state.source.clone();
        let service = service.clone();
        let stores = self.stores.clone();
        let id = id.to_owned();
        let album = source.clone();
        Some(Task::perform(
            crate::app::blocking(move || {
                // The album's own catalog lists it (an album saved from
                // the extended search is Apple Music's), else the music
                // source.
                let Some(music) = service
                    .source_of(&album)
                    .filter(|s| s.is_configured())
                    .or_else(|| service.music())
                else {
                    return Ok(Err(lookup::Failure::new(FailureKind::NotConfigured, "")));
                };
                let tracks = music.album_tracks(&album);
                if let Ok(tracks) = &tracks
                    && !tracks.is_empty()
                {
                    stores.write_tracks(&album, tracks);
                }
                Ok(tracks)
            }),
            move |result| Message::Tracks {
                id: id.clone(),
                source: source.clone(),
                outcome: result.unwrap_or_else(|e| Err(lookup::Failure::other(e))),
            },
        ))
    }

    fn want_platforms(&mut self, service: &Arc<Service>) -> Option<Task<Message>> {
        if self.platforms_loading || matches!(self.platforms, Some(Ok(_))) {
            return None;
        }
        if service.is_instant() {
            self.platforms = Some(service.platforms());
            return None;
        }
        self.platforms_loading = true;
        let service = service.clone();
        Some(Task::perform(
            crate::app::blocking(move || Ok(service.platforms())),
            |result| Message::Platforms(result.unwrap_or_else(|e| Err(lookup::Failure::other(e)))),
        ))
    }

    /// Asks for the platforms again after a failure ("Try again").
    pub fn retry_platforms(&mut self) {
        if matches!(self.platforms, Some(Err(_))) {
            self.platforms = None;
        }
    }

    /// A task's answer.
    pub fn update(&mut self, message: Message, library: &Library) -> Task<Message> {
        match message {
            Message::CoverResolved { id, key, outcome } => self.cover_resolved(id, key, outcome),
            Message::ImageFetched { url, outcome } => {
                self.downloading.remove(&url);
                let state = match outcome {
                    Ok(path) => ImageState::Ready(path),
                    Err(ImageFailure::Offline) => {
                        ImageState::Failed(Instant::now() + IMAGE_RETRY_OFFLINE)
                    }
                    Err(ImageFailure::Other(_)) => ImageState::Failed(Instant::now() + IMAGE_RETRY),
                };
                self.image_states.insert(url, state);
            }
            Message::Blurred { url, backdrop } => {
                self.blurring.remove(&url);
                self.backdrops.insert(url, backdrop);
            }
            Message::Episodes {
                id,
                season,
                source,
                step,
            } => {
                if let Some(state) = self.episodes.get_mut(&(id, season))
                    && state.source == source
                {
                    match step {
                        Step::Stored { value, more } => {
                            state.loaded = Loaded::Ready(value);
                            state.loading = more;
                        }
                        Step::Fetched(Some(value)) => {
                            state.loaded = Loaded::Ready(value);
                            state.loading = false;
                        }
                        Step::Fetched(None) => {
                            if !matches!(state.loaded, Loaded::Ready(_)) {
                                state.loaded = Loaded::None;
                            }
                            state.loading = false;
                        }
                        Step::Failed(kind) => {
                            if !matches!(state.loaded, Loaded::Ready(_)) {
                                state.loaded = Loaded::Failed(kind);
                            }
                            state.loading = false;
                        }
                    }
                }
            }
            Message::Series { id, source, step } => {
                if let Some(state) = self.series.get_mut(&id)
                    && state.source == source
                {
                    match step {
                        Step::Stored { value, more } => {
                            state.loaded = Loaded::Ready(value);
                            state.loading = more;
                        }
                        Step::Fetched(Some(value)) => {
                            state.loaded = Loaded::Ready(value);
                            state.loading = false;
                            state.update_failed = false;
                        }
                        Step::Fetched(None) => {
                            if !matches!(state.loaded, Loaded::Ready(_)) {
                                state.loaded = Loaded::None;
                            }
                            state.loading = false;
                        }
                        Step::Failed(kind) => {
                            if matches!(state.loaded, Loaded::Ready(_)) {
                                state.update_failed = true;
                            } else {
                                state.loaded = Loaded::Failed(kind);
                            }
                            state.loading = false;
                        }
                    }
                }
            }
            Message::Tracks {
                id,
                source,
                outcome,
            } => {
                if let Some(state) = self.tracks.edit().get_mut(&id)
                    && state.source == source
                {
                    state.loading = false;
                    let answer = match outcome {
                        Ok(tracks) if tracks.is_empty() => Loaded::None,
                        Ok(tracks) => Loaded::Ready(tracks),
                        Err(failure) => Loaded::Failed(failure.kind),
                    };
                    // A list from before discs that was asked again stays
                    // when there is no newer one.
                    let newer = matches!(answer, Loaded::Ready(_));
                    if newer || !matches!(state.loaded, Loaded::Ready(_)) {
                        state.loaded = answer;
                    }
                }
            }
            Message::StoredTracks(read) => self.take_stored(read),
            Message::Platforms(result) => {
                self.platforms_loading = false;
                self.platforms = Some(result);
            }
            Message::Prune => return self.prune(library, &[]),
            Message::Pruned(removed) => self.pruned_images(&removed),
        }
        self.flush(false);
        Task::none()
    }

    /// The images to keep: each cover and photo the records want, the
    /// `extra` URLs (Discover's covers, which no entry has), the cover
    /// viewer's sharper copies of all of them, and every image this
    /// session has shown or is fetching, so nothing on screen loses its
    /// file.
    fn kept_images(&self, extra: &[String]) -> Vec<String> {
        let wanted = self
            .records
            .values()
            .filter_map(|r| r.url.clone())
            .chain(extra.iter().cloned())
            .flat_map(|url| {
                let large = lookup::viewer_urls(&url);
                std::iter::once(url).chain(large)
            });
        let session = self
            .image_states
            .keys()
            .chain(&self.downloading)
            .chain(&self.image_queue)
            .cloned();
        wanted.chain(session).collect()
    }

    /// The prune removed these files: an image that was fetched while it
    /// ran is fetched again rather than drawn from a file that is gone.
    fn pruned_images(&mut self, removed: &HashSet<String>) {
        if removed.is_empty() {
            return;
        }
        self.image_states.retain(|url, state| {
            !matches!(state, ImageState::Ready(_)) || !removed.contains(&store::key_for(url))
        });
    }

    /// Once per session: drops the records and files of entries and
    /// artists that are gone, and every image whose URL nothing wants
    /// (see `kept_images`).
    pub fn prune(&mut self, library: &Library, extra: &[String]) -> Task<Message> {
        if self.pruned {
            return Task::none();
        }
        self.pruned = true;
        let ids: HashSet<&str> = library.entries.iter().map(|e| e.id.as_str()).collect();
        let before = self.records.len();
        self.records.retain(|id, _| ids.contains(id.as_str()));
        if self.records.len() != before {
            self.mark_dirty();
        }
        self.flush(true);
        let keep = self.kept_images(extra);
        let sources = |test: &dyn Fn(&Entry) -> bool| -> Vec<String> {
            library
                .entries
                .iter()
                .filter(|e| test(e))
                .filter_map(|e| self.source_of(e))
                .collect()
        };
        let albums = sources(&|e| e.kind == Some(EntryKind::Album));
        let shows = sources(&Entry::uses_seasons);
        let series = sources(&|e| e.series.is_some());
        let images = self.images.clone();
        let stores = self.stores.clone();
        if stores.dir().is_none() {
            return Task::none();
        }
        Task::perform(
            crate::app::blocking(move || {
                let removed = images.prune(&keep);
                stores.prune("tracks", &albums);
                stores.prune_episodes(&shows);
                stores.prune("series", &series);
                Ok(removed)
            }),
            |removed| Message::Pruned(removed.unwrap_or_default()),
        )
    }
}

/// What a lookup found for an entry's cover.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Found {
    /// The cover's URL.
    pub url: Option<String>,
    /// For an entry matched on this computer, the id it was matched to
    /// (the album's, for a song).
    pub source: Option<String>,
    /// The entry's `cover_from` finds no image: its source is set up and
    /// answered that it has none for that id, so `url` is the match's own
    /// cover. Never for one of the owner's files, a source this build
    /// does not know or has no key for, or a lookup that failed (that is
    /// an `Err`): only a real "no image" counts.
    pub nothing: bool,
}

impl Found {
    pub fn of(url: Option<String>, source: Option<String>) -> Found {
        Found {
            url,
            source,
            nothing: false,
        }
    }
}

/// The cover URL and, for an entry matched on this computer, the id it was
/// matched to (`resolve`, without the word on a `cover_from` that finds
/// nothing).
pub fn resolve_cover(service: &Service, entry: &Entry) -> Reply<(Option<String>, Option<String>)> {
    resolve(service, entry).map(|found| (found.url, found.source))
}

/// How long a miss stands for `entry`: a day while it is not out yet (or
/// not dated), fourteen days once it is.
fn miss_retry(entry: &Entry, today: crate::model::Date) -> i64 {
    match entry.first_released() {
        Some(released) if released.is_released_on(today) => MISS_RETRY,
        _ => MISS_RETRY_UPCOMING,
    }
}

/// The entry's cover. A cover picked from another match (`cover_from`) is
/// asked of that match's provider, and one that finds no image there
/// falls back to the match's own cover (an anime's TMDB show without a
/// poster shows AniList's) and is said to find nothing; an entry without
/// a source is still matched for its id, which its series goes by. An
/// album without a source is never matched: it has the cover picked for
/// it, or none.
pub fn resolve(service: &Service, entry: &Entry) -> Reply<Found> {
    if let Some(cover_from) = &entry.cover_from {
        let provider = service.source_of(cover_from);
        let url = match provider {
            Some(provider) => provider.picked_cover_url(cover_from, entry.media)?,
            None => None,
        };
        // One of the owner's files is never looked up, and never
        // replaced by a lookup's cover.
        let falls_back = url.is_none() && covers::repo_path(cover_from).is_none();
        if entry.source.is_some() && !falls_back {
            return Ok(Found::of(url, None));
        }
        if crate::music::is_unlinked_album(entry) {
            return Ok(Found {
                nothing: falls_back && provider.is_some_and(|provider| provider.is_configured()),
                url,
                source: None,
            });
        }
        let plain = Entry {
            cover_from: None,
            ..entry.clone()
        };
        let own = resolve(service, &plain)?;
        return Ok(Found {
            url: url.or(own.url.filter(|_| falls_back)),
            source: own.source,
            nothing: falls_back && provider.is_some_and(|provider| provider.is_configured()),
        });
    }
    if let Some(source) = &entry.source {
        return match service.source_of(source) {
            Some(provider) => Ok(Found::of(provider.cover_url(source, entry.media)?, None)),
            None => Ok(Found::default()),
        };
    }
    if crate::music::is_unlinked_album(entry) {
        return Ok(Found::default());
    }
    let is_song = entry.media == MediaType::Music && entry.kind == Some(EntryKind::Song);
    let title = if is_song {
        entry.album.as_deref().unwrap_or(&entry.title)
    } else {
        &entry.title
    };
    for provider in service.sources_for(entry.media) {
        let year = if is_song { None } else { entry.year() };
        if let Some(found) =
            provider.match_title(title, entry.media, year, entry.creator.as_deref())?
        {
            return Ok(Found::of(
                found.cache_cover_url().map(str::to_owned),
                Some(found.source),
            ));
        }
    }
    Ok(Found::default())
}

/// An artist's photo from the music source, for the artist's Pick a
/// cover alone ("Another photo"): it is never shown on its own any more
/// (DESIGN.md "Artist photos"). `None` when the source has no artist of
/// that name, or no music source is set up.
pub fn resolve_artist(service: &Service, name: &str) -> Reply<Option<String>> {
    match service.music() {
        Some(music) => music.artist_photo_url(name),
        None => Ok(None),
    }
}

/// Whether a list fetched at `fetched` is kept without asking again: it
/// was fetched today, or every episode has a title and an air date and it
/// was fetched thirty days past the last one.
pub fn episodes_settled(fetched: Timestamp, episodes: &[Episode], now: Timestamp) -> bool {
    if fetched.local_date() >= now.local_date() {
        return true;
    }
    if episodes.is_empty() {
        return false;
    }
    let mut last = None;
    for episode in episodes {
        let (Some(_), Some(aired)) = (&episode.title, episode.aired) else {
            return false;
        };
        if last.is_none_or(|l| aired > l) {
            last = Some(aired);
        }
    }
    last.is_some_and(|last| fetched.local_date() >= last.add_days(EPISODES_SETTLE))
}

/// The phone's `EpisodeService.load`: the stored episodes first, then the
/// fetched ones unless the stored list is settled. The episodes are those
/// of the split the show's seasons are in (`split::of_episodes`), kept
/// under the show's id for the provider's own split and under
/// `<id>|<split>` for another.
fn load_episodes(
    service: &Service,
    stores: &Stores,
    own: &str,
    show: &Entry,
    season: u32,
    found: &FoundSplits,
    step: &mut dyn FnMut(Step<Vec<Episode>>),
) {
    let now = Timestamp::now();
    let lookup = service.source_of(own);
    let split = lookup
        .map(|lookup| split::episodes_split(lookup, stores, own, show, now))
        .unwrap_or_default();
    // Told by the seasons' shape: kept for the entry's next change (an
    // entry carrying the lookup id itself only, not a title's match).
    if let Some(id) = split.found.filter(|_| show.source.as_deref() == Some(own)) {
        let mut found = found.lock().unwrap_or_else(|e| e.into_inner());
        found.insert(show.id.clone(), id);
    }
    let from = split.from;
    let key = split::episodes_key(own, from.as_deref());
    let stored = stores.read_episodes(&key, season);
    let settled = stored
        .as_ref()
        .is_some_and(|s| episodes_settled(s.fetched, &s.episodes, now));
    if let Some(stored) = &stored {
        step(Step::Stored {
            value: stored.episodes.clone(),
            more: !settled,
        });
        if settled {
            return;
        }
    }
    let Some(lookup) = lookup else {
        if stored.is_none() {
            step(Step::Fetched(None));
        }
        return;
    };
    if !lookup.is_configured() {
        if stored.is_none() {
            step(Step::Failed(FailureKind::NotConfigured));
        }
        return;
    }
    match lookup.season_episodes(own, season, show.tmdb.as_deref(), from.as_deref()) {
        Err(failure) => {
            if stored.is_none() {
                step(Step::Failed(failure.kind));
            }
        }
        Ok(None) => {
            if stored.is_none() {
                step(Step::Fetched(None));
            }
        }
        Ok(Some(episodes)) if episodes.is_empty() => {
            if stored.is_none() {
                step(Step::Fetched(None));
            }
        }
        Ok(Some(episodes)) => {
            stores.write_episodes(&key, season, &episodes, now, lookup.name());
            step(Step::Fetched(Some(episodes)));
        }
    }
}

/// The phone's `SeriesService.load`: the stored parts first, then the
/// fetched ones once the list is a week old or was asked for another name.
fn load_series(
    service: &Service,
    stores: &Stores,
    source: &str,
    name: Option<&str>,
    step: &mut dyn FnMut(Step<SeriesParts>),
) {
    let now = Timestamp::now();
    let stored = stores.read_series(source);
    let fresh = stored
        .as_ref()
        .is_some_and(|s| now.0 - s.fetched.0 < SERIES_REFRESH && s.asked.as_deref() == name);
    if let Some(stored) = &stored {
        step(Step::Stored {
            value: stored.series.clone(),
            more: !fresh,
        });
        if fresh {
            return;
        }
    }
    let Some(lookup) = service.source_of(source) else {
        if stored.is_none() {
            step(Step::Fetched(None));
        }
        return;
    };
    if !lookup.is_configured() {
        if stored.is_none() {
            step(Step::Failed(FailureKind::NotConfigured));
        }
        return;
    }
    match lookup.series_parts(source, name) {
        Err(failure) => step(Step::Failed(failure.kind)),
        Ok(Some(parts)) if !parts.parts.is_empty() => {
            stores.write_series(source, &parts, now, name);
            step(Step::Fetched(Some(parts)));
        }
        Ok(_) => {
            if stored.is_none() {
                step(Step::Fetched(None));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Date, EntryStatus};

    fn entry(id: &str, title: &str, source: Option<&str>) -> Entry {
        Entry {
            id: id.into(),
            media: MediaType::Movies,
            title: title.into(),
            released: Some(crate::model::Released::parse("1999").unwrap()),
            creator: None,
            status: EntryStatus::Want,
            rating: None,
            tags: Vec::new(),
            tag_categories: None,
            note: String::new(),
            description: String::new(),
            seasonal_only: false,
            added: Date::parse("2026-10-01").unwrap(),
            source: source.map(str::to_owned),
            tmdb: None,
            cover_from: None,
            cover_keep_mine: None,
            platform: None,
            formats: None,
            pages: None,
            series: None,
            kind: None,
            album: None,
            disc_names: None,
            tracks: None,
            seasons_from: None,
            seasons: None,
        }
    }

    #[test]
    fn the_viewers_copies_are_kept_and_sizes_read_once_here() {
        let dir = crate::storage::TempDir::new("artwork-sizes");
        let mut artwork = Artwork::at(None);
        let e = entry("movies/x-1999", "X", Some("tmdb:movie:1"));
        let cached = "https://image.tmdb.org/t/p/w342/x.jpg";
        artwork.cover_resolved(
            e.id.clone(),
            Artwork::key_for(&e),
            Ok(Found::of(Some(cached.into()), None)),
        );
        let mut kept = artwork.kept_images(&[]);
        kept.sort();
        kept.dedup();
        assert_eq!(kept, [cached, "https://image.tmdb.org/t/p/w780/x.jpg"]);

        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend(342u32.to_be_bytes());
        png.extend(513u32.to_be_bytes());
        let path = dir.path("x.png");
        std::fs::write(&path, &png).unwrap();
        let library = Library::default();
        let service = Arc::new(Service::fake());
        let wants = Wants {
            sizes: vec![cached.into()],
            ..Wants::default()
        };
        let _ = artwork.refresh(&wants, &library, &service);
        assert_eq!(artwork.image_size(cached), None, "not here yet");
        let _ = artwork.update(
            Message::ImageFetched {
                url: cached.into(),
                outcome: Ok(path),
            },
            &library,
        );
        let _ = artwork.refresh(&wants, &library, &service);
        assert_eq!(artwork.image_size(cached), Some((342, 513)));
    }

    #[test]
    fn the_prune_keeps_discovers_covers_and_what_this_session_shows() {
        let dir = crate::storage::TempDir::new("artwork-prune");
        let mut artwork = Artwork::at(None);
        let library = Library::default();
        let discover = "https://image.tmdb.org/t/p/w342/discover.jpg";
        let thumbnail = "https://example.org/match.jpg";
        let path = dir.path("match.jpg");
        std::fs::write(&path, b"\xFF\xD8\xFF").unwrap();
        let _ = artwork.update(
            Message::ImageFetched {
                url: thumbnail.into(),
                outcome: Ok(path),
            },
            &library,
        );
        let kept = artwork.kept_images(&[discover.into()]);
        assert!(kept.iter().any(|u| u == discover), "a Discover cover");
        assert!(
            kept.iter()
                .any(|u| u == "https://image.tmdb.org/t/p/w780/discover.jpg"),
            "and its sharper copy"
        );
        assert!(
            kept.iter().any(|u| u == thumbnail),
            "an image already shown"
        );

        // A file the prune took anyway is fetched again, not drawn from
        // a path that is gone.
        assert!(artwork.image(thumbnail).is_some());
        let _ = artwork.update(
            Message::Pruned(HashSet::from([store::key_for(thumbnail)])),
            &library,
        );
        assert!(artwork.image(thumbnail).is_none());
    }

    #[test]
    fn a_linked_albums_track_list_ends_as_failed_instead_of_loading_for_good() {
        let mut library = Library::default();
        let source = "deezer:album:1".to_owned();
        let mut album = entry("music/live-adele", "Live", Some(&source));
        album.media = MediaType::Music;
        library.entries.push(album.clone());
        // Not the fake; the tasks are dropped unrun.
        let service = Arc::new(Service::with(Vec::new(), false));
        let mut artwork = Artwork::at(None);
        let wants = Wants {
            tracks: vec![album.id.clone()],
            ..Wants::default()
        };
        let _ = artwork.refresh(&wants, &library, &service);
        assert_eq!(artwork.track_list(&album), TrackList::Loading);
        let _ = artwork.update(
            Message::Tracks {
                id: album.id.clone(),
                source,
                outcome: Err(lookup::Failure::new(FailureKind::Offline, "")),
            },
            &library,
        );
        assert_eq!(artwork.track_list(&album), TrackList::Failed);
        artwork.retry_tracks(&album.id);
        let _ = artwork.refresh(&wants, &library, &service);
        assert_eq!(artwork.track_list(&album), TrackList::Loading);

        // A list made by hand wins over the match's: nothing is asked.
        album.tracks = Some(vec![crate::model::Track {
            n: Some(1),
            title: "Hello".into(),
            ..Default::default()
        }]);
        assert_eq!(artwork.track_list(&album), TrackList::Own);
        artwork.tracks.edit().clear();
        library.entries = vec![album];
        let _ = artwork.refresh(&wants, &library, &service);
        assert!(artwork.tracks.is_empty());
    }

    /// A Songs search wants every album's list: many are read in the
    /// background in one answer, a few (the album whose details open) at
    /// once, and only what this computer has no good list of is asked for.
    #[test]
    fn many_stored_track_lists_are_read_in_one_answer() {
        let dir = crate::storage::TempDir::new("stored-tracks");
        let mut library = Library::default();
        let mut artwork = Artwork::at(Some(dir.0.clone()));
        let service = Arc::new(Service::with(Vec::new(), false));
        let track = |title: &str| TrackInfo {
            id: format!("deezer:track:{title}"),
            title: title.into(),
            ..TrackInfo::default()
        };
        for n in 0..20 {
            let source = format!("deezer:album:{n}");
            let mut album = entry(&format!("music/{n}"), "Album", Some(&source));
            album.media = MediaType::Music;
            library.entries.push(album);
            // The last eight have no list on this computer.
            if n < 12 {
                let stores = artwork.stores();
                stores.write_tracks(&source, &[track(&format!("Song {n}"))]);
            }
        }
        let wants = |albums: std::ops::Range<usize>| Wants {
            tracks: albums.map(|n| format!("music/{n}")).collect(),
            ..Wants::default()
        };
        let ready = |artwork: &Artwork, library: &Library| {
            let lists = library.entries.iter().map(|e| artwork.track_list(e));
            lists.filter(|l| matches!(l, TrackList::Ready(_))).count()
        };
        let fetching = |artwork: &Artwork| artwork.tracks.values().filter(|s| s.loading).count();

        // One album: there at once, and nothing is asked.
        let _ = artwork.refresh(&wants(3..4), &library, &service);
        assert_eq!(
            artwork.track_list(&library.entries[3]),
            TrackList::Ready(&[track("Song 3")])
        );
        assert!(!artwork.busy());

        // All of them: read elsewhere, asked for once.
        let _ = artwork.refresh(&wants(0..20), &library, &service);
        assert_eq!((ready(&artwork, &library), artwork.reading.len()), (1, 19));
        assert!(artwork.busy() && fetching(&artwork) == 0);
        let revision = artwork.tracks_revision();
        let _ = artwork.refresh(&wants(0..20), &library, &service);
        assert_eq!(artwork.tracks_revision(), revision, "nothing new");

        // An album given another match meanwhile: the old one's list is
        // dropped, and its own is read.
        let read = artwork.read_stored();
        library.entries[0].source = Some("deezer:album:5".into());
        let _ = artwork.refresh(&wants(0..20), &library, &service);
        let _ = artwork.update(read, &library);
        assert_eq!(
            artwork.track_list(&library.entries[0]),
            TrackList::Ready(&[track("Song 5")])
        );
        assert_eq!(ready(&artwork, &library), 12);
        assert!(artwork.reading.is_empty());

        // The ones with no list are asked for, a few at a time.
        let _ = artwork.refresh(&wants(0..20), &library, &service);
        assert_eq!(fetching(&artwork), TRACK_LISTS_AT_ONCE);
        let _ = artwork.refresh(&wants(0..20), &library, &service);
        assert_eq!(fetching(&artwork), TRACK_LISTS_AT_ONCE);
        assert_eq!(
            artwork.track_list(&library.entries[19]),
            TrackList::Loading,
            "its turn comes"
        );
    }

    #[test]
    fn an_album_without_a_source_is_never_matched_by_itself() {
        let mut library = Library::default();
        let mut album = entry("music/live-adele", "Live", None);
        album.media = MediaType::Music;
        let movie = entry("movies/heat-1995", "Heat", None);
        library.entries = vec![album.clone(), movie.clone()];
        let service = Arc::new(Service::with(Vec::new(), false));
        let mut artwork = Artwork::at(None);
        let wants = Wants {
            covers: vec![album.id.clone(), movie.id.clone()],
            tracks: vec![album.id.clone()],
            ..Wants::default()
        };
        let _ = artwork.refresh(&wants, &library, &service);
        assert_eq!(artwork.track_list(&album), TrackList::Own);
        assert!(!artwork.resolving.contains("entry:music/live-adele"));
        assert!(artwork.resolving.contains("entry:movies/heat-1995"));

        // A match an earlier build cached is neither the album's id nor
        // its cover; a movie's stays what it was.
        let found = |n: u32| {
            Ok(Found::of(
                Some(format!("https://e.test/{n}.jpg")),
                Some(format!("deezer:album:{n}")),
            ))
        };
        artwork.cover_resolved(album.id.clone(), Artwork::key_for(&album), found(1));
        artwork.cover_resolved(movie.id.clone(), Artwork::key_for(&movie), found(2));
        assert_eq!(artwork.source_of(&album), None);
        assert_eq!(artwork.cover_url(&album), None);
        assert_eq!(artwork.track_list(&album), TrackList::Own);
        assert_eq!(artwork.cover_url(&movie), Some("https://e.test/2.jpg"));

        // With a cover of its own the album shows that one, looked up by
        // its id and never replaced by a match's.
        album.cover_from = Some("deezer:album:7".into());
        let cover = OneCover("deezer", Ok(Some("https://e.test/7.jpg")));
        let service = Service::with(vec![Arc::new(cover)], false);
        let own = resolve(&service, &album).unwrap();
        assert_eq!(own.url.as_deref(), Some("https://e.test/7.jpg"));
        assert_eq!(own.source, None);
        let none = Service::with(vec![Arc::new(OneCover("deezer", Ok(None)))], false);
        let own = resolve(&none, &album).unwrap();
        assert!(own.url.is_none() && own.source.is_none() && own.nothing);
        artwork.cover_resolved(
            album.id.clone(),
            Artwork::key_for(&album),
            Ok(Found::of(Some("https://e.test/7.jpg".into()), None)),
        );
        assert_eq!(artwork.cover_url(&album), Some("https://e.test/7.jpg"));
    }

    #[test]
    fn the_viewers_copy_starts_over_the_download_limit() {
        let library = Library::default();
        // Not the fake, whose images are never fetched; the tasks are
        // dropped unrun.
        let service = Arc::new(Service::with(Vec::new(), false));
        let mut artwork = Artwork::at(None);
        let cover = |n: usize| format!("https://image.tmdb.org/t/p/w342/{n}.jpg");
        let mut wants = Wants {
            images: (0..6).map(cover).collect(),
            ..Wants::default()
        };
        let _ = artwork.refresh(&wants, &library, &service);
        assert_eq!(artwork.downloading.len(), DOWNLOADS);
        assert_eq!(artwork.image_queue, [cover(4), cover(5)]);

        let large = "https://image.tmdb.org/t/p/w780/0.jpg";
        wants.large.push(large.into());
        let _ = artwork.refresh(&wants, &library, &service);
        assert!(artwork.downloading.contains(large));
        assert_eq!(artwork.downloading.len(), DOWNLOADS + 1);
        assert_eq!(artwork.image_queue, [cover(4), cover(5)], "the rest wait");
    }

    /// A lookup that knows one cover, or none, or does not answer.
    struct OneCover(&'static str, Reply<Option<&'static str>>);

    impl crate::lookup::Source for OneCover {
        fn id(&self) -> &'static str {
            self.0
        }

        fn name(&self) -> &'static str {
            self.0
        }

        fn types(&self) -> &'static [MediaType] {
            &MediaType::ALL
        }

        fn search(&self, _: &str, _: MediaType, _: usize) -> Reply<crate::lookup::Hits> {
            Ok(crate::lookup::Hits::of(Vec::new()))
        }

        fn cover_url(&self, _: &str, _: MediaType) -> Reply<Option<String>> {
            self.1.clone().map(|url| url.map(str::to_owned))
        }

        fn match_title(
            &self,
            _: &str,
            _: MediaType,
            _: Option<u16>,
            _: Option<&str>,
        ) -> Reply<Option<crate::lookup::Match>> {
            Ok(None)
        }
    }

    #[test]
    fn an_animes_cover_from_shows_its_tmdb_poster_and_falls_back_to_the_matchs() {
        let (poster, own) = (
            "https://image.tmdb.org/t/p/w342/frieren.jpg",
            "https://s4.anilist.co/file/anilistcdn/media/anime/cover/large/bx154587.jpg",
        );
        let service = |poster: Option<&'static str>| {
            Service::with(
                vec![
                    std::sync::Arc::new(OneCover("tmdb", Ok(poster))),
                    std::sync::Arc::new(OneCover("anilist", Ok(Some(own)))),
                ],
                true,
            )
        };
        // Frieren as the phone's standing check leaves it.
        let mut frieren = entry(
            "anime/frieren-beyond-journeys-end-2023",
            "Frieren: Beyond Journey's End",
            Some("anilist:154587"),
        );
        frieren.media = MediaType::Anime;
        frieren.tmdb = Some("tmdb:tv:209867".into());
        frieren.cover_from = frieren.tmdb.clone();
        let url = |service: &Service, entry: &Entry| resolve_cover(service, entry).unwrap().0;
        assert_eq!(
            url(&service(Some(poster)), &frieren).as_deref(),
            Some(poster)
        );
        assert!(!resolve(&service(Some(poster)), &frieren).unwrap().nothing);
        // A show without a poster: the match's own cover, and the word
        // that the `cover_from` finds nothing, which the next Save acts on.
        assert_eq!(url(&service(None), &frieren).as_deref(), Some(own));
        assert!(resolve(&service(None), &frieren).unwrap().nothing);
        // No answer is not "no image": nothing is shown and nothing said.
        let offline = Service::with(
            vec![
                std::sync::Arc::new(OneCover(
                    "tmdb",
                    Err(lookup::Failure::new(FailureKind::Offline, "no network")),
                )),
                std::sync::Arc::new(OneCover("anilist", Ok(Some(own)))),
            ],
            true,
        );
        assert!(resolve(&offline, &frieren).is_err());
        // A source this build does not know: the match's cover, and the
        // `cover_from` stays.
        let unknown = Entry {
            cover_from: Some("elsewhere:1".into()),
            ..frieren.clone()
        };
        let found = resolve(&service(Some(poster)), &unknown).unwrap();
        assert_eq!((found.url.as_deref(), found.nothing), (Some(own), false));
        // AniList's cover picked, stored under the entry's own id.
        frieren.cover_from = frieren.source.clone();
        assert_eq!(url(&service(Some(poster)), &frieren).as_deref(), Some(own));
        // One of the owner's files is never looked up.
        frieren.cover_from = Some("repo:anime/frieren-beyond-journeys-end-2023.jpg".into());
        assert_eq!(url(&service(Some(poster)), &frieren), None);
    }

    #[test]
    fn the_record_key_follows_the_fields_that_change_a_cover() {
        let mut e = entry("movies/x-1999", "X", Some("tmdb:movie:1"));
        let key = Artwork::key_for(&e);
        assert_eq!(key, "X|1999|||tmdb:movie:1|");
        e.cover_from = Some("itunes:1".into());
        assert_ne!(Artwork::key_for(&e), key);
    }

    #[test]
    fn a_resolved_cover_is_recorded_and_a_changed_entry_asks_again() {
        let mut artwork = Artwork::at(None);
        let e = entry("movies/x-1999", "X", None);
        artwork.cover_resolved(
            e.id.clone(),
            Artwork::key_for(&e),
            Ok(Found::of(
                Some("https://x/a.jpg".into()),
                Some("tmdb:movie:1".into()),
            )),
        );
        assert_eq!(artwork.cover_url(&e), Some("https://x/a.jpg"));
        assert_eq!(artwork.source_of(&e).as_deref(), Some("tmdb:movie:1"));
        assert!(artwork.cover(&e).is_none(), "not on disk yet");
        let renamed = Entry {
            title: "Y".into(),
            ..e.clone()
        };
        assert_eq!(artwork.cover_url(&renamed), None);
        artwork.forget(&e.id);
        assert_eq!(artwork.cover_url(&e), None);
    }

    #[test]
    fn a_miss_stands_a_day_for_a_title_not_out_yet_and_fourteen_for_one_that_is() {
        let out = entry("movies/x-1999", "X", Some("tmdb:movie:1"));
        let coming = Entry {
            id: "movies/y".into(),
            released: Some(crate::model::Released::parse("2999").unwrap()),
            ..out.clone()
        };
        let undated = Entry {
            id: "movies/z".into(),
            released: None,
            ..out.clone()
        };
        for (e, days, asked) in [
            (&out, 2, false),
            (&out, 15, true),
            (&coming, 0, false),
            (&coming, 2, true),
            (&undated, 2, true),
        ] {
            let mut artwork = Artwork::at(None);
            artwork.cover_resolved(e.id.clone(), Artwork::key_for(e), Ok(Found::default()));
            let record = artwork.records.get_mut(&e.id).unwrap();
            record.resolved = Timestamp(record.resolved.0 - days * 86_400 - 60);
            artwork.want_cover(e);
            assert_eq!(
                !artwork.queue.is_empty(),
                asked,
                "{} after {days} days",
                e.id
            );
        }
    }

    #[test]
    fn a_failed_lookup_is_not_recorded_and_waits_before_asking_again() {
        let mut artwork = Artwork::at(None);
        let e = entry("movies/x-1999", "X", None);
        artwork.cover_resolved(
            e.id.clone(),
            Artwork::key_for(&e),
            Err(FailureKind::Offline),
        );
        assert!(artwork.records.is_empty());
        artwork.want_cover(&e);
        assert!(artwork.queue.is_empty(), "not again right away");
        artwork.failures.clear();
        artwork.want_cover(&e);
        assert_eq!(artwork.queue.len(), 1);
    }

    #[test]
    fn the_fake_answers_wants_on_the_spot() {
        let library = crate::model::codec::decode(crate::fixtures::LIBRARY_JSON).unwrap();
        let service = Arc::new(Service::fake());
        let mut artwork = Artwork::at(None);
        let wants = Wants {
            covers: vec!["movies/the-mummy-1999".into()],
            series: vec!["books/berserk-vol-43-2025".into()],
            tracks: vec!["music/dirt-alice-in-chains".into()],
            platforms: true,
            ..Wants::default()
        };
        let _ = artwork.refresh(&wants, &library, &service);
        let berserk = library.entry("books/berserk-vol-43-2025").unwrap();
        assert!(matches!(
            &artwork.series_for(berserk).unwrap().loaded,
            Loaded::Ready(parts) if parts.parts.len() == 44
        ));
        let dirt = library.entry("music/dirt-alice-in-chains").unwrap();
        assert!(matches!(
            &artwork.tracks_for(dirt).unwrap().loaded,
            Loaded::Ready(tracks) if tracks.len() == 13
        ));
        assert!(artwork.platform_named("Super Nintendo").is_some());
        let mummy = library.entry("movies/the-mummy-1999").unwrap();
        assert!(
            artwork.records.contains_key(&mummy.id),
            "the fake has no Mummy, so a miss is recorded"
        );
        assert_eq!(artwork.cover_url(mummy), None);
    }

    #[test]
    fn episodes_settle_after_a_month_or_when_fetched_today() {
        let now = Timestamp::parse("2026-10-19T12:00:00Z").unwrap();
        let episode = |aired: &str, title: Option<&str>| Episode {
            number: 1,
            title: title.map(str::to_owned),
            aired: Date::parse(aired),
            runtime: None,
        };
        let today = Timestamp::parse("2026-10-19T08:00:00Z").unwrap();
        assert!(episodes_settled(today, &[], now));
        let old = Timestamp::parse("2026-09-01T08:00:00Z").unwrap();
        assert!(!episodes_settled(old, &[], now));
        assert!(episodes_settled(
            old,
            &[episode("2026-07-01", Some("Pilot"))],
            now
        ));
        assert!(!episodes_settled(
            old,
            &[episode("2026-08-20", Some("Pilot"))],
            now
        ));
        assert!(!episodes_settled(old, &[episode("2026-07-01", None)], now));
    }

    #[test]
    fn steps_update_the_states_and_a_failure_keeps_a_stored_list() {
        let library = crate::model::codec::decode(crate::fixtures::LIBRARY_JSON).unwrap();
        let mut artwork = Artwork::at(None);
        let id = "movies/x".to_owned();
        artwork.series.insert(
            id.clone(),
            SeriesState {
                source: "tmdb:movie:1".into(),
                asked: None,
                loaded: Loaded::Loading,
                update_failed: false,
                loading: true,
            },
        );
        let parts = SeriesParts {
            name: "X".into(),
            parts: Vec::new(),
        };
        let _ = artwork.update(
            Message::Series {
                id: id.clone(),
                source: "tmdb:movie:1".into(),
                step: Step::Stored {
                    value: parts.clone(),
                    more: true,
                },
            },
            &library,
        );
        let _ = artwork.update(
            Message::Series {
                id: id.clone(),
                source: "tmdb:movie:1".into(),
                step: Step::Failed(FailureKind::Offline),
            },
            &library,
        );
        let state = &artwork.series[&id];
        assert_eq!(state.loaded, Loaded::Ready(parts));
        assert!(state.update_failed && !state.loading);
        let _ = artwork.update(
            Message::Series {
                id: id.clone(),
                source: "other".into(),
                step: Step::Fetched(None),
            },
            &library,
        );
        assert!(
            matches!(artwork.series[&id].loaded, Loaded::Ready(_)),
            "another source's answer is dropped"
        );
    }

    #[test]
    fn an_artists_photo_is_drawn_from_its_small_copy_once_made() {
        let mut artwork = Artwork::default();
        let url = covers::cover_from("artists/massive-attack.jpg");
        let (file, new) = (PathBuf::from("/a/full.jpg"), PathBuf::from("/a/new.jpg"));
        artwork.set_image(&url, file.clone());
        assert_eq!(
            artwork.disc(&url),
            artwork.image(&url),
            "the file until then"
        );
        assert_eq!(artwork.take_discs_wanted(), [(url.clone(), file.clone())]);
        assert!(artwork.take_discs_wanted().is_empty(), "asked for once");
        // Replaced while its copy was made: that copy is dropped and the
        // new file's is asked for.
        artwork.set_image(&url, new.clone());
        artwork.set_disc(&url, &file, Some("/a/full.d300.jpg".into()));
        assert_eq!(artwork.disc(&url), artwork.image(&url));
        assert_eq!(artwork.take_discs_wanted(), [(url.clone(), new.clone())]);
        artwork.set_disc(&url, &new, Some("/a/new.d300.jpg".into()));
        assert_eq!(
            artwork.disc(&url),
            Some(image::Handle::from_path("/a/new.d300.jpg"))
        );
        assert_eq!(artwork.image(&url), Some(image::Handle::from_path(&new)));
        // Another scale: every copy is made again.
        artwork.remake_discs();
        assert_eq!(artwork.take_discs_wanted(), [(url.clone(), new)]);
        // A title's cover has no disc.
        let cover = covers::cover_from("movies/the-mummy-1999.jpg");
        artwork.set_image(&cover, "/a/mummy.jpg".into());
        assert!(artwork.take_discs_wanted().is_empty());
    }
}
