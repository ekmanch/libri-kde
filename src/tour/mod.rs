//! The screenshot tour (`LIBRI_SHOT_TOUR=1 cargo run`, debug builds only):
//! every screen and state of the app as a PNG of the real window, so the
//! design can be rebuilt from the app itself.
//!
//! The tour works on a copy. Before anything is opened, the library, its
//! `settings.json`, the owner's covers and the cache folder are copied to
//! a folder of the tour's own under the temporary folder, and `storage`
//! is pointed there for the rest of the run; the real files are only ever
//! read. The library is then kept in memory (`FixtureLibraryRepository`),
//! with no sync engine, no token and no GitHub client, and the app runs
//! as a mock run does: no daily check, no artist photos, no matches
//! written back. A state the library lacks is made on that copy in
//! memory.
//!
//! Each state (`steps`) is reached by the app's own messages, in stages
//! where one has to wait for an answer (a lookup's results before a
//! match is picked). A stage has settled once nothing is being fetched
//! and two captures in a row are the same picture; then the window is
//! captured with `window::screenshot` and saved to
//! `design/screenshots/<area>/<screen>-dark.png` or `-light.png`
//! (`LIBRI_THEME=light` for the light run). `LIBRI_SHOT=<text>` runs only
//! the states whose area or name contains it. The checklist
//! `design/screens.md` is written again at the end of every run.

mod steps;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::{Subscription, Task, time, window};

use crate::app::{self, App, Message as AppMessage};
use crate::artwork::Artwork;
use crate::clock::Timestamp;
use crate::connection::ConnectionFile;
use crate::covers::{self, Covers};
use crate::decoration::Decoration;
use crate::discover;
use crate::lookup::{self, Service};
use crate::model::{Library, codec};
use crate::movie_dates;
use crate::preferences::{Preferences, PreferencesFile};
use crate::repo::FixtureLibraryRepository;
use crate::screens::{Screen, entry, setup};
use crate::season_parts;
use crate::settings::{Source, ThemeChoice};
use crate::shared;
use crate::storage;
use crate::theme::Theme;

pub use steps::{Ctx, Step};

/// Where the captures and the checklist go: the checkout the app was
/// built from.
const SHOTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/design/screenshots");
const CHECKLIST: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/design/screens.md");

/// How often the tour looks at where it is.
const TICK: Duration = Duration::from_millis(120);
/// The window opens and is measured before the first state.
const OPENING: Duration = Duration::from_millis(1800);
/// A stage's messages are drawn before the first capture of it.
const DRAWN: Duration = Duration::from_millis(280);
/// A state with a spinner on purpose is captured this long after it was
/// reached, settled or not.
const MOVING: Duration = Duration::from_millis(900);
/// A stage that has not settled by then is captured as it is, and marked.
const PATIENCE: Duration = Duration::from_secs(25);

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Shot(window::Screenshot),
}

/// What the app starts from before each state.
struct Base {
    library: Library,
    preferences: Option<Preferences>,
    theme: Option<ThemeChoice>,
    flat: bool,
    source: Option<Source>,
    lookups: Arc<Service>,
    apple: Arc<lookup::apple_artists::AppleArtists>,
    /// The copies' folders.
    data: PathBuf,
    cache: PathBuf,
}

pub struct Tour {
    base: Base,
    /// The copy of the files, removed at the end.
    root: PathBuf,
    steps: Vec<Step>,
    /// `LIBRI_SHOT`: only the states that contain it.
    only: Option<String>,
    /// "dark" or "light", the end of the file names.
    look: &'static str,
    index: usize,
    stage: usize,
    phase: Phase,
    /// Why the state under way did not settle, if a stage of it did not.
    unsettled: Option<String>,
    /// What came of each state run, by `area/name`.
    results: BTreeMap<String, Outcome>,
}

enum Phase {
    Opening(Instant),
    Settling {
        since: Instant,
        last: Option<Vec<u8>>,
        asked: bool,
    },
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Outcome {
    Captured,
    /// Captured before the view settled, and what was still going on.
    Unsettled(String),
    Skipped(String),
}

impl Outcome {
    fn line(&self) -> String {
        match self {
            Outcome::Captured => "ok\t".into(),
            Outcome::Unsettled(why) => format!("unsettled\t{why}"),
            Outcome::Skipped(why) => format!("skipped\t{why}"),
        }
    }

    fn parse(status: &str, note: &str) -> Option<Outcome> {
        Some(match status {
            "ok" => Outcome::Captured,
            "unsettled" => Outcome::Unsettled(note.into()),
            "skipped" => Outcome::Skipped(note.into()),
            _ => return None,
        })
    }
}

/// Starts the tour in place of the app's own start.
pub fn boot() -> (App, Task<AppMessage>) {
    let var = |name| std::env::var(name).ok();
    // The real files are read here and nowhere after: the keys, the
    // connection's name for the sidebar, the preferences, and the copy.
    let keys = lookup::Keys::load();
    let connection =
        storage::data_dir().and_then(|dir| ConnectionFile::at(dir.join("connection.json")).load());
    let preferences = storage::config_dir()
        .and_then(|dir| PreferencesFile::at(dir.join("preferences.json")).load());
    let root = std::env::temp_dir().join(format!("libri-tour-{}", std::process::id()));
    if let Err(error) = snapshot(&root) {
        eprintln!("libri: the tour could not copy the library: {error}");
        let _ = std::fs::remove_dir_all(&root);
        std::process::exit(1);
    }
    storage::use_root(root.clone());
    let (data, cache) = (root.join("data"), root.join("cache"));
    let library = std::fs::read_to_string(data.join("library.json"))
        .map_err(|error| error.to_string())
        .and_then(|text| codec::decode(&text).map_err(|error| error.to_string()));
    let library = match library {
        Ok(library) => library,
        Err(error) => {
            eprintln!("libri: the tour could not read the library: {error}");
            let _ = std::fs::remove_dir_all(&root);
            std::process::exit(1);
        }
    };
    let base = Base {
        library,
        preferences,
        theme: var("LIBRI_THEME").and_then(|value| ThemeChoice::from_key(&value)),
        flat: var("LIBRI_FLAT").is_some(),
        source: connection.map(|connection| Source::of(&connection.target, "github_pat_…")),
        lookups: Arc::new(Service::real(&keys, Some(&cache))),
        apple: Arc::new(lookup::apple_artists::AppleArtists::at(Some(&cache))),
        data,
        cache,
    };
    let mut app = base.fresh(steps::Start::Library);
    app.artwork = Artwork::at(Some(base.cache.clone()));
    let look = if app.theme() == Theme::Light {
        "light"
    } else {
        "dark"
    };
    let steps = steps::all(&app);
    eprintln!(
        "libri: the screenshot tour, {} states in {look}, on a copy in {}",
        steps.len(),
        root.display()
    );
    app.tour = Some(Box::new(Tour {
        base,
        root,
        steps,
        only: var("LIBRI_SHOT"),
        look,
        index: 0,
        stage: 0,
        phase: Phase::Opening(Instant::now()),
        unsettled: None,
        results: BTreeMap::new(),
    }));
    (app, Decoration::take().map(AppMessage::Decoration))
}

/// Copies what the tour reads to `root`: the library, its settings, the
/// matches declined and the owner's covers under `data`, the whole cache under `cache`.
fn snapshot(root: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_dir_all(root);
    let (data, cache) = (root.join("data"), root.join("cache"));
    std::fs::create_dir_all(&data)?;
    std::fs::create_dir_all(&cache)?;
    std::fs::create_dir_all(root.join("config"))?;
    let real = storage::data_dir().ok_or_else(|| std::io::Error::other("no home folder"))?;
    std::fs::copy(real.join("library.json"), data.join("library.json"))?;
    let settings = real.join("settings.json");
    if settings.is_file() {
        std::fs::copy(settings, data.join("settings.json"))?;
    }
    let matches = real.join(crate::matches::FILE);
    if matches.is_file() {
        std::fs::copy(matches, data.join(crate::matches::FILE))?;
    }
    copy_folder(&real.join(covers::FOLDER), &data.join(covers::FOLDER))?;
    if let Some(real) = storage::cache_dir() {
        copy_folder(&real, &cache)?;
    }
    Ok(())
}

/// Copies the files of `from` into `to`, folders and all; a folder that
/// is not there copies nothing.
fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

impl Base {
    /// The app as each state starts from it: the library in memory, the
    /// owner's preferences and settings, the copies' folders, and nothing
    /// that syncs.
    fn fresh(&self, start: steps::Start) -> App {
        let mut app = App::new(Screen::Library);
        let library = match start {
            steps::Start::Library => self.library.clone(),
            steps::Start::Empty => Library::default(),
        };
        app.repo = Box::new(FixtureLibraryRepository::of(library));
        if let Some(preferences) = &self.preferences {
            preferences.apply_to(&mut app);
        }
        if let Some(theme) = self.theme {
            app.settings.theme = theme;
        }
        app.settings.flat |= self.flat;
        app.source = self.source.clone();
        app.setup = setup::State::at(setup::Step::Welcome, app.source.as_ref());
        app.today = Timestamp::now().local_date();
        app.lookups = self.lookups.clone();
        app.apple = self.apple.clone();
        app.discover = discover::State::at(Some(&self.cache));
        app.movie_dates = movie_dates::Store::at(Some(&self.cache));
        app.public_ratings = crate::public_rating::Store::at(Some(&self.cache));
        app.season_parts = season_parts::read(Some(&self.cache));
        app.shared = shared::Store::at(&self.data);
        app.shared_changed();
        app.matches = crate::matches::Store::at(&self.data);
        app.album_matches = crate::album_match::Store::at(Some(&self.cache));
        app.covers = Covers::at(Some(self.data.join(covers::FOLDER)), Some(&self.cache));
        app.refresh_follows();
        app
    }
}

/// The view under a layer that takes the pointer, so nothing in a
/// capture is hovered when the pointer happens to rest on the window.
pub fn view(view: iced::Element<'_, AppMessage>) -> iced::Element<'_, AppMessage> {
    let cover = iced::widget::opaque(iced::widget::space().width(iced::Fill).height(iced::Fill));
    iced::widget::stack![view, cover].into()
}

pub fn subscription() -> Subscription<AppMessage> {
    time::every(TICK).map(|_| AppMessage::Tour(Message::Tick))
}

/// Every message of a tour run comes here first. The keyboard and the
/// mouse's Back and Forward are left out, so a key pressed while the
/// window has the focus does not change what is captured; the pointer
/// is let through the window for the same reason (`start`).
pub fn update(app: &mut App, message: AppMessage) -> Task<AppMessage> {
    match message {
        AppMessage::Tour(message) => {
            let Some(mut tour) = app.tour.take() else {
                return Task::none();
            };
            let task = tour.on(app, message);
            app.tour = Some(tour);
            task
        }
        AppMessage::KeyPressed(..) | AppMessage::Modifiers(_) | AppMessage::History(_) => {
            Task::none()
        }
        AppMessage::Window(window::Event::CloseRequested) => {
            if let Some(tour) = &app.tour {
                let _ = std::fs::remove_dir_all(&tour.root);
            }
            app::quit()
        }
        message => app.update_at(message, Instant::now()),
    }
}

impl Tour {
    fn on(&mut self, app: &mut App, message: Message) -> Task<AppMessage> {
        match message {
            Message::Tick => self.tick(app),
            Message::Shot(shot) => self.shot(app, shot),
        }
    }

    fn tick(&mut self, app: &mut App) -> Task<AppMessage> {
        match &mut self.phase {
            Phase::Opening(since) if since.elapsed() >= OPENING => {
                let through = window::latest().and_then(window::enable_mouse_passthrough);
                Task::batch([through, self.begin(app)])
            }
            Phase::Settling { since, asked, .. } if !*asked && since.elapsed() >= DRAWN => {
                *asked = true;
                window::latest()
                    .and_then(window::screenshot)
                    .map(|shot| AppMessage::Tour(Message::Shot(shot)))
            }
            _ => Task::none(),
        }
    }

    /// Starts the state at `index`, or the next one that is run; at the
    /// end, writes the checklist and closes the app.
    fn begin(&mut self, app: &mut App) -> Task<AppMessage> {
        loop {
            let Some(step) = self.steps.get(self.index) else {
                return self.finish();
            };
            let key = step.key();
            if self
                .only
                .as_ref()
                .is_some_and(|only| !key.contains(only.as_str()))
            {
                self.index += 1;
                continue;
            }
            if let Some(why) = &step.skip {
                eprintln!("libri: tour {key}: skipped, {why}");
                self.results.insert(key, Outcome::Skipped(why.clone()));
                self.index += 1;
                continue;
            }
            self.reset(app, step.start);
            self.stage = 0;
            self.unsettled = None;
            return self.run_stage(app);
        }
    }

    /// The app as it starts, with what is costly to make again carried
    /// over: the artwork's answers, the decoded pictures, the window.
    fn reset(&self, app: &mut App, start: steps::Start) {
        let mut next = self.base.fresh(start);
        std::mem::swap(&mut next.artwork, &mut app.artwork);
        std::mem::swap(&mut next.kept, &mut app.kept);
        next.artwork.forced_tracks = None;
        next.artwork.library_changed();
        next.decoration = app.decoration.take();
        next.scale = app.scale;
        next.window = app.window;
        next.plasma_dark = app.plasma_dark;
        next.plasma_fixed = app.plasma_fixed;
        // The Settings page's widgets live on between states and only
        // report their sections' places when those change.
        next.settings_page.place.tops = std::mem::take(&mut app.settings_page.place.tops);
        *app = next;
    }

    /// Runs the stage under way and waits for it to settle. A stage that
    /// finds the state cannot be shown ends the state there.
    fn run_stage(&mut self, app: &mut App) -> Task<AppMessage> {
        let step = &self.steps[self.index];
        let mut ctx = Ctx::new(app);
        (step.stages[self.stage])(&mut ctx);
        let (tasks, failed) = ctx.done();
        if let Some(why) = failed {
            eprintln!("libri: tour {}: skipped, {why}", step.key());
            self.results.insert(step.key(), Outcome::Skipped(why));
            self.index += 1;
            return Task::batch([tasks, self.begin(app)]);
        }
        self.phase = Phase::Settling {
            since: Instant::now(),
            last: None,
            asked: false,
        };
        tasks
    }

    fn shot(&mut self, app: &mut App, shot: window::Screenshot) -> Task<AppMessage> {
        let Phase::Settling { since, last, asked } = &mut self.phase else {
            return Task::none();
        };
        *asked = false;
        let step = &self.steps[self.index];
        let final_stage = self.stage + 1 == step.stages.len();
        let waited = since.elapsed();
        let settled = if step.moving && final_stage {
            waited >= MOVING
        } else if let Some(what) = busy(app) {
            *last = None;
            if waited >= PATIENCE {
                self.unsettled = Some(format!("still {what} after {} s", PATIENCE.as_secs()));
            }
            waited >= PATIENCE
        } else if last.as_deref() == Some(&shot.rgba[..]) {
            true
        } else {
            *last = Some(shot.rgba.to_vec());
            if waited >= PATIENCE {
                self.unsettled = Some(format!(
                    "the picture still changed after {} s",
                    PATIENCE.as_secs()
                ));
            }
            waited >= PATIENCE
        };
        if !settled {
            return Task::none();
        }
        if !final_stage {
            self.stage += 1;
            return self.run_stage(app);
        }
        let key = step.key();
        let path = self.path(step);
        let outcome = match save(&path, &shot) {
            Ok(()) => match self.unsettled.take() {
                Some(why) => Outcome::Unsettled(why),
                None => Outcome::Captured,
            },
            Err(error) => Outcome::Skipped(format!("the file could not be written: {error}")),
        };
        eprintln!(
            "libri: tour {}/{} {key}: {}",
            self.index + 1,
            self.steps.len(),
            outcome.line().trim()
        );
        self.results.insert(key, outcome);
        self.index += 1;
        self.begin(app)
    }

    fn path(&self, step: &Step) -> PathBuf {
        Path::new(SHOTS)
            .join(step.area)
            .join(format!("{}-{}.png", step.name, self.look))
    }

    /// The end: this run's outcomes join the ones on file for the look,
    /// the checklist is written from both looks, the copy is removed and
    /// the app closes.
    fn finish(&mut self) -> Task<AppMessage> {
        if matches!(self.phase, Phase::Done) {
            return Task::none();
        }
        self.phase = Phase::Done;
        let mut outcomes = read_outcomes(self.look);
        outcomes.extend(std::mem::take(&mut self.results));
        // A state that is no longer in the tour is forgotten.
        outcomes.retain(|key, _| self.steps.iter().any(|step| step.key() == *key));
        write_outcomes(self.look, &outcomes);
        let other = if self.look == "dark" { "light" } else { "dark" };
        let both = [(self.look, outcomes), (other, read_outcomes(other))];
        if let Err(error) = std::fs::write(CHECKLIST, checklist(&self.steps, &both)) {
            eprintln!("libri: {CHECKLIST} could not be written: {error}");
        }
        let _ = std::fs::remove_dir_all(&self.root);
        eprintln!("libri: the tour is done");
        app::quit()
    }
}

/// What the app is still waiting for, if anything: a lookup, a download,
/// a picture the renderer was asked for.
fn busy(app: &App) -> Option<&'static str> {
    if app.artwork.busy() {
        Some("fetching covers or lists")
    } else if app.public_ratings.busy() {
        Some("asking for a public rating")
    } else if app.kept.waiting() {
        Some("decoding pictures")
    } else if app.lookup_running() || entry::is_busy(app) {
        Some("looking up")
    } else if match &app.dialog {
        Some(entry::Dialog::Cover(view)) => view.loading,
        Some(entry::Dialog::Artist(view)) => view.loading || view.others_loading || view.saving,
        _ => false,
    } {
        Some("looking for covers")
    } else if app.discover.running || app.loading {
        Some("checking")
    } else {
        None
    }
}

fn save(path: &Path, shot: &window::Screenshot) -> Result<(), String> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    image::save_buffer(
        path,
        &shot.rgba,
        shot.size.width,
        shot.size.height,
        image::ColorType::Rgba8,
    )
    .map_err(|error| error.to_string())
}

fn outcomes_path(look: &str) -> PathBuf {
    Path::new(SHOTS).join(format!("tour-{look}.tsv"))
}

/// The outcomes of the last runs in `look`, by `area/name`.
fn read_outcomes(look: &str) -> BTreeMap<String, Outcome> {
    let text = std::fs::read_to_string(outcomes_path(look)).unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let key = parts.next()?;
            let outcome = Outcome::parse(parts.next()?, parts.next().unwrap_or_default())?;
            Some((key.to_owned(), outcome))
        })
        .collect()
}

fn write_outcomes(look: &str, outcomes: &BTreeMap<String, Outcome>) {
    let text: String = outcomes
        .iter()
        .map(|(key, outcome)| format!("{key}\t{}\n", outcome.line()))
        .collect();
    let path = outcomes_path(look);
    let _ = std::fs::create_dir_all(SHOTS);
    if let Err(error) = std::fs::write(&path, text) {
        eprintln!("libri: {} could not be written: {error}", path.display());
    }
}

/// `design/screens.md`: one line per capture, by area, in the tour's
/// order, with what is on screen and what was not captured and why.
fn checklist(steps: &[Step], looks: &[(&str, BTreeMap<String, Outcome>); 2]) -> String {
    let mut looks: Vec<&(&str, BTreeMap<String, Outcome>)> = looks.iter().collect();
    looks.sort_by_key(|(look, _)| *look);
    let mut areas: Vec<&str> = Vec::new();
    for step in steps {
        if !areas.contains(&step.area) {
            areas.push(step.area);
        }
    }
    let captured = |step: &Step, outcomes: &BTreeMap<String, Outcome>| {
        matches!(
            outcomes.get(&step.key()),
            Some(Outcome::Captured | Outcome::Unsettled(_))
        )
    };
    let mut text = String::from(
        "# Screens\n\n\
         The screenshot tour's checklist: every screen and state of Libri desktop as the\n\
         real app draws it, captured from the window at full resolution. Written by the\n\
         tour itself (`src/tour`); do not edit it by hand.\n\n\
         ```fish\n\
         LIBRI_SHOT_TOUR=1 cargo run                    # the dark captures (the theme in use)\n\
         LIBRI_SHOT_TOUR=1 LIBRI_THEME=light cargo run  # the light captures\n\
         LIBRI_SHOT_TOUR=1 LIBRI_SHOT=plans cargo run   # only the states whose area or name contains it\n\
         ```\n\n\
         The tour reads the real library and works on a copy of it in memory, so nothing\n\
         is committed, pushed or written to the library, `settings.json` or the cache.\n\
         The captures are in `design/screenshots/` (git-ignored). A ticked line was\n\
         captured; an unticked one says why not.\n\n\
         | Area | States | Dark | Light |\n|---|---|---|---|\n",
    );
    for area in &areas {
        let of_area: Vec<&Step> = steps.iter().filter(|step| step.area == *area).collect();
        let count = |look: &str| {
            let outcomes = looks.iter().find(|(name, _)| *name == look);
            of_area
                .iter()
                .filter(|step| outcomes.is_some_and(|(_, outcomes)| captured(step, outcomes)))
                .count()
        };
        text.push_str(&format!(
            "| {area} | {} | {} | {} |\n",
            of_area.len(),
            count("dark"),
            count("light")
        ));
    }
    let total = |look: &str| {
        let outcomes = looks.iter().find(|(name, _)| *name == look);
        steps
            .iter()
            .filter(|step| outcomes.is_some_and(|(_, outcomes)| captured(step, outcomes)))
            .count()
    };
    text.push_str(&format!(
        "| **All** | **{}** | **{}** | **{}** |\n",
        steps.len(),
        total("dark"),
        total("light")
    ));
    for area in &areas {
        text.push_str(&format!("\n## {area}\n\n"));
        for step in steps.iter().filter(|step| step.area == *area) {
            for (look, outcomes) in &looks {
                let path = format!("design/screenshots/{}/{}-{look}.png", step.area, step.name);
                let (tick, note) = match outcomes.get(&step.key()) {
                    Some(Outcome::Captured) => ("x", String::new()),
                    Some(Outcome::Unsettled(why)) => {
                        ("x", format!(" (captured before it settled: {why})"))
                    }
                    Some(Outcome::Skipped(why)) => (" ", format!(" **Not captured:** {why}.")),
                    None => (" ", " **Not captured:** not run yet.".to_owned()),
                };
                text.push_str(&format!(
                    "- [{tick}] `{path}` · {} · {}{note}\n",
                    step.area, step.about
                ));
            }
        }
    }
    text
}
