//! The states the tour captures, in its order: how each is reached from
//! the app's start, by the app's own messages.

use std::sync::Arc;
use std::time::Instant;

use iced::Task;

use crate::app::{App, Message as AppMessage};
use crate::browse::Sort;
use crate::covers;
use crate::follows::Kind;
use crate::keymap::Action;
use crate::lookup::LookupState;
use crate::model::{
    Date, Entry, EntryKind, EntryStatus, Library, MediaType, Released, Season, TagCategory,
};
use crate::repo::Operation;
use crate::screens::library::menu::{Sub, Target};
use crate::screens::library::{
    self, DetailsPop, MusicTab, OpenSeries, Page, Popup, SeasonMenu, Slice, View,
};
use crate::screens::notice::{self, Notice};
use crate::screens::setup::{self, Busy, Choice, Which};
use crate::screens::{Screen, entry, following, library_data, plans, settings, your_covers};
use crate::settings::{Missing, SyncState};
use crate::tags::PickerMessage;

/// What a state starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// The owner's library.
    Library,
    /// A library with nothing in it, for the empty states.
    Empty,
}

type Stage = Box<dyn Fn(&mut Ctx<'_>)>;

/// A state: where its capture goes, what it shows, and the stages that
/// reach it, each run once the one before has settled.
pub struct Step {
    /// The folder under `design/screenshots/`.
    pub area: &'static str,
    /// The file's name, before `-dark.png`.
    pub name: String,
    /// What is on screen, for the checklist.
    pub about: String,
    pub start: Start,
    /// A spinner or a bar moves on purpose: captured after a moment,
    /// not once it stands still.
    pub moving: bool,
    pub stages: Vec<Stage>,
    /// Why the state cannot be shown, known before it is tried.
    pub skip: Option<String>,
}

impl Step {
    pub fn key(&self) -> String {
        format!("{}/{}", self.area, self.name)
    }
}

/// The app while a stage runs: the messages it sends are the app's own,
/// and the tasks they return are run.
pub struct Ctx<'a> {
    pub app: &'a mut App,
    tasks: Vec<Task<AppMessage>>,
    failed: Option<String>,
}

impl<'a> Ctx<'a> {
    pub fn new(app: &'a mut App) -> Ctx<'a> {
        Ctx {
            app,
            tasks: Vec::new(),
            failed: None,
        }
    }

    pub fn done(self) -> (Task<AppMessage>, Option<String>) {
        (Task::batch(self.tasks), self.failed)
    }

    pub fn send(&mut self, message: AppMessage) {
        let task = self.app.update_at(message, Instant::now());
        self.tasks.push(task);
    }

    pub fn show(&mut self, screen: Screen) {
        self.send(AppMessage::Show(screen));
    }

    pub fn lib(&mut self, message: library::Message) {
        self.send(AppMessage::Library(message));
    }

    pub fn entry(&mut self, message: entry::Message) {
        self.send(AppMessage::Entry(message));
    }

    pub fn plans(&mut self, message: plans::Message) {
        self.send(AppMessage::Plans(message));
    }

    pub fn settings(&mut self, message: settings::Message) {
        self.send(AppMessage::Settings(message));
    }

    pub fn links(&mut self, look: &str) {
        let task = self.app.show_links(look);
        self.tasks.push(task);
    }

    pub fn following(&mut self, message: following::Message) {
        self.send(AppMessage::Following(message));
    }

    /// The state cannot be shown after all: nothing is captured, and the
    /// checklist says why.
    pub fn fail(&mut self, why: impl Into<String>) {
        self.failed.get_or_insert(why.into());
    }

    pub fn library(&self) -> &Library {
        self.app.repo.library()
    }

    /// A type's list, in the list view.
    fn list(&mut self, media: MediaType) {
        self.lib(library::Message::ShowType(Some(media)));
        self.lib(library::Message::SetView(View::List));
    }

    fn view(&mut self, view: View) {
        self.lib(library::Message::SetView(view));
    }

    fn select(&mut self, id: &str) {
        self.lib(library::Message::Select(id.to_owned()));
    }

    /// A title's details: its type's list with the title selected.
    fn details(&mut self, entry: &Picked) {
        self.list(entry.media);
        if entry.media == MediaType::Music {
            let tab = if entry.song {
                MusicTab::Songs
            } else {
                MusicTab::Albums
            };
            self.lib(library::Message::MusicTab(tab));
            self.view(View::List);
        }
        self.select(&entry.id);
    }

    /// Music on a tab, in a view.
    fn music(&mut self, tab: MusicTab, view: View) {
        self.lib(library::Message::ShowType(Some(MediaType::Music)));
        self.lib(library::Message::MusicTab(tab));
        self.view(view);
    }

    /// The right-click menu for `target`, as if the pointer were at `at`.
    fn menu(&mut self, target: Target, at: (f32, f32), sub: Option<Sub>) {
        self.lib(library::Message::Pointer(iced::Point::new(at.0, at.1)));
        self.lib(library::Message::OpenMenu(target));
        if let Some(sub) = sub {
            self.lib(library::Message::MenuSub(sub));
        }
    }

    /// The Coming soon page on a slice, in the list view.
    fn soon(&mut self, slice: Slice) {
        self.lib(library::Message::ShowSoon);
        self.lib(library::Message::SoonSlice(slice));
        self.view(View::List);
    }

    /// The Add dialog on a type with `query` typed in its lookup.
    fn add(&mut self, media: MediaType, query: &str) {
        self.list(media);
        self.entry(entry::Message::Add);
        self.entry(entry::Message::Type(media));
        self.entry(entry::Message::Query(query.to_owned()));
    }

    /// The Edit dialog on a title, over its type's list.
    fn edit(&mut self, entry: &Picked) {
        self.list(entry.media);
        self.entry(entry::Message::Edit(entry.id.clone()));
    }

    fn picker(&mut self, message: PickerMessage) {
        self.entry(entry::Message::Picker(message));
    }

    /// Files three composers under Composers on `album`, in the copy in
    /// memory, so the optional group is there whatever the library holds.
    fn composers(&mut self, album: &Picked) {
        let Some(entry) = self.app.repo.library().entry(&album.id).cloned() else {
            return;
        };
        let mut tags = entry.tags.clone();
        for tag in ["beethoven", "mozart", "saint-saëns"] {
            if self.app.repo.library().all_tags().any(|t| t == tag) {
                continue;
            }
            self.app.apply(Operation::CreateTag {
                name: tag.to_owned(),
                categories: vec![TagCategory::Composers],
            });
            tags.push(tag.to_owned());
        }
        self.app.apply(Operation::SetTags {
            id: entry.id.clone(),
            tags,
            tag_categories: entry.tag_categories.clone(),
        });
    }

    /// The first title Discover lists, if it lists any.
    fn found(&mut self) -> Option<String> {
        let (visible, _) = self
            .app
            .discover
            .lists(self.app.repo.library(), &self.app.shared.settings);
        let key = visible.first().map(|found| found.key.clone());
        if key.is_none() {
            self.fail("Discover lists no title at the moment");
        }
        key
    }

    /// Replaces a show's seasons in the copy in memory.
    fn set_seasons(&mut self, id: &str, seasons: Vec<Season>) {
        let today = self.app.today;
        self.app.apply(Operation::SetSeasons {
            id: id.to_owned(),
            seasons,
            today,
        });
    }
}

/// A title picked from the library for a state.
#[derive(Debug, Clone)]
struct Picked {
    id: String,
    media: MediaType,
    song: bool,
    title: String,
    creator: String,
}

impl Picked {
    fn of(entry: &Entry) -> Picked {
        Picked {
            id: entry.id.clone(),
            media: entry.media,
            song: entry.kind == Some(EntryKind::Song),
            title: entry.title.clone(),
            creator: entry.creator.clone().unwrap_or_default(),
        }
    }
}

/// The title of a type that says the most about itself: rated, tagged,
/// described, with a note, and then the first such in the file.
fn best(library: &Library, wanted: impl Fn(&Entry) -> bool) -> Option<Picked> {
    let score = |entry: &Entry| {
        u32::from(entry.rating.is_some()) * 4
            + u32::from(!entry.tags.is_empty()) * 2
            + u32::from(!entry.description.is_empty()) * 2
            + u32::from(!entry.note.is_empty())
            + u32::from(entry.source.is_some()) * 2
    };
    let mut pick: Option<&Entry> = None;
    for entry in library.entries.iter().filter(|entry| wanted(entry)) {
        if pick.is_none_or(|held| score(entry) > score(held)) {
            pick = Some(entry);
        }
    }
    pick.map(Picked::of)
}

fn season(n: u32, released: &str, status: Option<EntryStatus>) -> Season {
    Season {
        season: n,
        released: Released::parse(released),
        status,
        fresh: None,
        manual: None,
    }
}

/// A picture for the upload states, as PNG: a wide blend of two colors.
fn wide_picture() -> Vec<u8> {
    let (width, height) = (1920, 1080);
    let picture = image::RgbImage::from_fn(width, height, |x, y| {
        let t = (x as f32 / width as f32 + y as f32 / height as f32) / 2.0;
        let mix = |a: f32, b: f32| (a * (1.0 - t) + b * t) as u8;
        image::Rgb([mix(200.0, 30.0), mix(120.0, 40.0), mix(40.0, 90.0)])
    });
    let mut bytes = Vec::new();
    let _ = image::DynamicImage::ImageRgb8(picture).write_to(
        &mut std::io::Cursor::new(&mut bytes),
        image::ImageFormat::Png,
    );
    bytes
}

/// The file name of a label: "What We Do" as "what-we-do".
fn slug(text: &str) -> String {
    let mut slug = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').to_owned()
}

/// The list being put together.
struct Steps {
    list: Vec<Step>,
}

impl Steps {
    /// Adds a state reached in one stage.
    fn add(
        &mut self,
        area: &'static str,
        name: impl Into<String>,
        about: impl Into<String>,
        stage: impl Fn(&mut Ctx<'_>) + 'static,
    ) -> &mut Step {
        self.list.push(Step {
            area,
            name: name.into(),
            about: about.into(),
            start: Start::Library,
            moving: false,
            stages: vec![Box::new(stage)],
            skip: None,
        });
        self.list.last_mut().expect("just pushed")
    }
}

impl Step {
    /// A further stage, run once the ones before have settled.
    fn then(&mut self, stage: impl Fn(&mut Ctx<'_>) + 'static) -> &mut Step {
        self.stages.push(Box::new(stage));
        self
    }

    fn empty(&mut self) -> &mut Step {
        self.start = Start::Empty;
        self
    }

    fn moving(&mut self) -> &mut Step {
        self.moving = true;
        self
    }
}

impl Steps {
    /// A state about something picked from the library; without it the
    /// state is listed as not captured.
    fn with<T: Clone + 'static>(
        &mut self,
        area: &'static str,
        name: impl Into<String>,
        about: impl Into<String>,
        picked: &Option<T>,
        stage: impl Fn(&mut Ctx<'_>, &T) + 'static,
    ) -> &mut Step {
        match picked.clone() {
            Some(picked) => self.add(area, name, about, move |c| stage(c, &picked)),
            None => {
                let step = self.add(area, name, about, |_| {});
                step.skip = Some("the library has no title to show it with".into());
                step
            }
        }
    }
}

const TYPES: [MediaType; 6] = [
    MediaType::Movies,
    MediaType::Shows,
    MediaType::Books,
    MediaType::Games,
    MediaType::Music,
    MediaType::Anime,
];

const VIEWS: [(View, &str); 3] = [
    (View::Grid, "grid"),
    (View::List, "list"),
    (View::Text, "text"),
];

/// What the states are shown with, picked from the library.
struct Picks {
    movie: Option<Picked>,
    show: Option<Picked>,
    book: Option<Picked>,
    game: Option<Picked>,
    album: Option<Picked>,
    song: Option<Picked>,
    anime: Option<Picked>,
    /// A movie and a book series with the most parts: the name and a part.
    movie_series: Option<(String, Picked)>,
    book_series: Option<(String, Picked)>,
    /// The artist with the most albums.
    artist: Option<String>,
    /// A tag of the sidebar, and one that is a director's name.
    tag: Option<String>,
    director: Option<String>,
    /// A language's tag, for a tag that another category can take.
    language: Option<String>,
    /// An album with no online match, for the Tracks dialog.
    unmatched: Option<Picked>,
    /// A song whose album is not in the library: the album and artist.
    loose_song: Option<(String, String)>,
    /// A saved album and a track of it that is no song in the library.
    album_track: Option<(Picked, String)>,
    /// A title that shows a cover of the owner's own.
    own_cover: Option<Picked>,
    plans: Vec<(String, String)>,
}

impl Picks {
    fn of(app: &App) -> Picks {
        let library = app.repo.library();
        let is = |media: MediaType| move |entry: &Entry| entry.media == media;
        let kind = |kind: EntryKind| {
            move |entry: &Entry| entry.media == MediaType::Music && entry.kind == Some(kind)
        };
        let series = |media: MediaType| {
            let mut counts: Vec<(&str, usize)> = Vec::new();
            for entry in library.entries_of(media) {
                let Some(series) = &entry.series else {
                    continue;
                };
                match counts.iter_mut().find(|(name, _)| *name == series.name) {
                    Some((_, count)) => *count += 1,
                    None => counts.push((&series.name, 1)),
                }
            }
            let (name, _) = counts.into_iter().max_by_key(|(_, count)| *count)?;
            let part = best(library, |entry| {
                entry.media == media
                    && entry
                        .series
                        .as_ref()
                        .is_some_and(|series| series.name == name)
            })?;
            Some((name.to_owned(), part))
        };
        let mut artists: Vec<(&str, usize)> = Vec::new();
        for entry in library
            .entries
            .iter()
            .filter(|entry| kind(EntryKind::Album)(entry))
        {
            let name = crate::music::artist_of(entry);
            match artists.iter_mut().find(|(known, _)| *known == name) {
                Some((_, count)) => *count += 1,
                None => artists.push((name, 1)),
            }
        }
        let artist = artists
            .into_iter()
            .filter(|(name, _)| !name.eq_ignore_ascii_case("various artists"))
            .max_by_key(|(_, count)| *count)
            .map(|(name, _)| name.to_owned());
        let tag = app.library.pins.first().cloned().or_else(|| {
            let counts = library.tag_counts();
            let most = counts.iter().max_by_key(|(_, count)| *count);
            most.map(|(tag, _)| (*tag).to_owned())
        });
        let directors = library.tags.get(&TagCategory::Directors);
        let director = directors.and_then(|tags| {
            let used = |tag: &&String| {
                library
                    .entries
                    .iter()
                    .filter(|entry| entry.has_tag_as(tag, TagCategory::Directors))
                    .count()
            };
            tags.iter().max_by_key(used).cloned()
        });
        let language = library.tags.get(&TagCategory::Languages).and_then(|tags| {
            let used = |tag: &&String| library.count_tag_as(tag, TagCategory::Languages);
            tags.iter().max_by_key(used).cloned()
        });
        let has_album = |song: &Entry| {
            library.entries.iter().any(|entry| {
                kind(EntryKind::Album)(entry)
                    && Some(&entry.title) == song.album.as_ref()
                    && entry.creator == song.creator
            })
        };
        let loose_song = library
            .entries
            .iter()
            .find(|entry| {
                kind(EntryKind::Song)(entry) && entry.album.is_some() && !has_album(entry)
            })
            .map(|song| {
                let artist = song.creator.clone().unwrap_or_default();
                (song.album.clone().unwrap_or_default(), artist)
            });
        let album_track = library
            .entries
            .iter()
            .filter(|entry| kind(EntryKind::Album)(entry) && entry.source.is_some())
            .find_map(|album| {
                let track = album.tracks.as_ref()?.iter().find(|track| {
                    !library
                        .entries
                        .iter()
                        .any(|entry| kind(EntryKind::Song)(entry) && entry.title == track.title)
                })?;
                Some((Picked::of(album), track.title.clone()))
            });
        Picks {
            movie: best(library, |entry| {
                is(MediaType::Movies)(entry) && entry.series.is_none()
            }),
            show: best(library, |entry| {
                is(MediaType::Shows)(entry) && (3..=8).contains(&entry.season_list().len())
            }),
            book: best(library, |entry| {
                is(MediaType::Books)(entry) && entry.series.is_none()
            }),
            game: best(library, |entry| {
                is(MediaType::Games)(entry) && entry.platform.is_some()
            }),
            album: best(library, |entry| {
                kind(EntryKind::Album)(entry) && entry.tracks.is_some() && entry.source.is_some()
            }),
            song: best(library, |entry| {
                kind(EntryKind::Song)(entry) && entry.album.is_some()
            }),
            anime: best(library, |entry| {
                is(MediaType::Anime)(entry) && entry.season_list().len() >= 2
            }),
            movie_series: series(MediaType::Movies),
            book_series: series(MediaType::Books),
            artist,
            tag,
            director,
            language,
            unmatched: best(library, |entry| {
                kind(EntryKind::Album)(entry) && entry.source.is_none()
            }),
            loose_song,
            album_track,
            own_cover: best(library, |entry| {
                covers::is_repo(entry.cover_from.as_deref()) && entry.media != MediaType::Music
            })
            .or_else(|| {
                best(library, |entry| {
                    covers::is_repo(entry.cover_from.as_deref())
                })
            }),
            plans: (library.plans.iter())
                .map(|plan| (plan.id.clone(), plan.title()))
                .collect(),
        }
    }

    /// The seven kinds of title, each with its name in a file.
    fn titles(&self) -> [(&'static str, &Option<Picked>); 7] {
        [
            ("movie", &self.movie),
            ("show", &self.show),
            ("book", &self.book),
            ("game", &self.game),
            ("album", &self.album),
            ("song", &self.song),
            ("anime", &self.anime),
        ]
    }
}

/// Every state, with the titles it shows picked from the library the
/// app holds.
pub fn all(app: &App) -> Vec<Step> {
    let picks = Picks::of(app);
    let mut steps = Steps { list: Vec::new() };
    start(&mut steps);
    home(&mut steps, &picks);
    lists(&mut steps, &picks);
    details(&mut steps, &picks);
    covers_and_photos(&mut steps, &picks);
    add_and_edit(&mut steps, &picks);
    dialogs(&mut steps, &picks);
    menus(&mut steps, &picks);
    coming_soon(&mut steps);
    plan_pages(&mut steps, &picks);
    tags(&mut steps, &picks);
    settings_page(&mut steps);
    sync_states(&mut steps);
    empty(&mut steps);
    steps.list
}

/// The splash and the setup.
fn start(steps: &mut Steps) {
    steps
        .add(
            "splash",
            "splash",
            "The splash while the library loads",
            |c| c.show(Screen::Splash),
        )
        .moving();
    steps
        .add(
            "splash",
            "splash-first-run",
            "The splash on a first run, with no repository yet",
            |c| {
                c.app.source = None;
                c.show(Screen::Splash);
            },
        )
        .moving();
    let at = |step: setup::Step| {
        move |c: &mut Ctx<'_>| {
            c.app.setup = setup::State::at(step, c.app.source.as_ref());
            c.show(Screen::Setup);
        }
    };
    use setup::Step as S;
    steps.add(
        "setup",
        "welcome",
        "Setup: the welcome step",
        at(S::Welcome),
    );
    steps.add(
        "setup",
        "connect",
        "Setup: the repository and the token",
        at(S::Connect),
    );
    steps
        .add(
            "setup",
            "connect-checking",
            "Setup: Connect while GitHub is asked",
            |c| {
                c.app.setup = setup::State::at(S::Connect, c.app.source.as_ref());
                c.app.setup.busy = Some(Busy::Connecting);
                c.show(Screen::Setup);
            },
        )
        .moving();
    steps.add(
        "setup",
        "connect-refused",
        "Setup: Connect after GitHub refused the token",
        |c| {
            c.app.setup = setup::State::at(S::Connect, c.app.source.as_ref());
            c.app.setup.error = Some("GitHub refused the token. Check it and try again.".into());
            c.show(Screen::Setup);
        },
    );
    steps.add("setup", "branch", "Setup: pick a branch", at(S::Branch));
    steps.add(
        "setup",
        "file",
        "Setup: a new file or an existing one",
        at(S::File),
    );
    steps.add(
        "setup",
        "create",
        "Setup: create a new library file",
        at(S::Create),
    );
    steps
        .add(
            "setup",
            "create-creating",
            "Setup: Create while the file is pushed",
            |c| {
                c.app.setup = setup::State::at(S::Create, c.app.source.as_ref());
                c.app.setup.busy = Some(Busy::Creating);
                c.show(Screen::Setup);
            },
        )
        .moving();
    steps.add(
        "setup",
        "existing",
        "Setup: pick an existing library file",
        |c| {
            c.app.setup = setup::State::at(S::Existing, c.app.source.as_ref());
            c.app.setup.choice = Choice::Existing;
            c.show(Screen::Setup);
        },
    );
    steps.add(
        "setup",
        "which-library",
        "Setup: which library to keep, this computer's or GitHub's",
        |c| {
            c.app.kept_locally = true;
            c.app.setup = setup::State::at(S::Existing, c.app.source.as_ref());
            c.app.setup.choice = Choice::Existing;
            c.app.setup.which = Some(Which::Here);
            c.show(Screen::Setup);
        },
    );
    steps.add("setup", "done", "Setup: connected", at(S::Done));
}

fn home(steps: &mut Steps, picks: &Picks) {
    for (view, name) in VIEWS {
        steps.add(
            "home",
            format!("home-{name}"),
            format!("Home in the {name} view: the shelves, the active plan and Recently added"),
            move |c| c.view(view),
        );
    }
    steps.with(
        "home",
        "home-selected",
        "Home with a title selected: its details in the side column",
        &picks.movie,
        |c, movie| c.select(&movie.id),
    );
    steps.with(
        "home",
        "home-list-selected",
        "Home in the list view with a title selected",
        &picks.movie,
        |c, movie| {
            c.view(View::List);
            c.select(&movie.id);
        },
    );
    steps.add(
        "home",
        "home-no-plan",
        "Home with no active plan (the plans removed in memory)",
        |c| {
            let ids: Vec<String> = (c.library().plans.iter().map(|plan| plan.id.clone())).collect();
            for id in ids {
                c.app.apply(Operation::DeletePlan { id });
            }
        },
    );
    steps.add(
        "home",
        "just-released",
        "Home's Just released with six titles and See all",
        |c| c.app.look_just_released(6),
    );
    steps.add(
        "home",
        "just-released-3",
        "Home's Just released with three titles and Dismiss all",
        |c| c.app.look_just_released(3),
    );
    steps.add(
        "home",
        "just-released-all",
        "Home's Just released drilled in: the whole list",
        |c| {
            c.app.look_just_released(9);
            c.lib(library::Message::ReleasedAll);
        },
    );
    steps.add(
        "home",
        "just-released-list",
        "Home's Just released in the list view",
        |c| {
            c.app.look_just_released(6);
            c.view(View::List);
        },
    );
    for section in [
        (
            crate::browse::Section::RecentlyAdded,
            "recently-added",
            "Recently added",
        ),
        (crate::browse::Section::TopRated, "top-rated", "Top rated"),
        (
            crate::browse::Section::InProgress,
            "in-progress",
            "In progress",
        ),
    ] {
        steps.add(
            "home",
            format!("see-all-{}", section.1),
            format!("Home's {} shelf opened with See all", section.2),
            move |c| c.lib(library::Message::SeeAll(section.0)),
        );
    }
}

/// Every type in the three views, Music's tabs, and what a list can do.
fn lists(steps: &mut Steps, picks: &Picks) {
    for media in TYPES {
        for (view, name) in VIEWS {
            let about = if media == MediaType::Music {
                format!("Music, the Artists tab, in the {name} view")
            } else {
                format!("{} in the {name} view", media.label())
            };
            steps.add(
                "library",
                format!("{}-{name}", media.key()),
                about,
                move |c| {
                    c.lib(library::Message::ShowType(Some(media)));
                    c.view(view);
                },
            );
        }
    }
    for (tab, tab_name) in [(MusicTab::Albums, "albums"), (MusicTab::Songs, "songs")] {
        for (view, name) in VIEWS {
            steps.add(
                "library",
                format!("music-{tab_name}-{name}"),
                format!("Music, the {tab_name} tab, in the {name} view"),
                move |c| c.music(tab, view),
            );
        }
    }
    steps.with(
        "library",
        "music-artist",
        "An artist's page: their albums and songs",
        &picks.artist,
        |c, artist| {
            c.music(MusicTab::Artists, View::Grid);
            c.lib(library::Message::OpenArtist(artist.clone()));
        },
    );
    steps.add(
        "library",
        "several-types",
        "Movies and Shows together, grouped by type",
        |c| {
            c.lib(library::Message::ShowType(Some(MediaType::Movies)));
            c.lib(library::Message::ToggleType(MediaType::Shows));
            c.view(View::Grid);
        },
    );
    steps.add(
        "library",
        "panel-unpinned",
        "A list with the details panel unpinned: the list at full width",
        |c| {
            c.list(MediaType::Movies);
            c.lib(library::Message::TogglePanel);
        },
    );
    steps.with(
        "library",
        "panel-drawer",
        "The details as a drawer over the grid, the panel unpinned",
        &picks.movie,
        |c, movie| {
            c.lib(library::Message::ShowType(Some(MediaType::Movies)));
            c.view(View::Grid);
            c.lib(library::Message::TogglePanel);
            c.select(&movie.id);
        },
    );
    steps.add(
        "library",
        "sorted-by-title",
        "Movies in the grid by title, with the section rail's letters",
        |c| {
            c.lib(library::Message::ShowType(Some(MediaType::Movies)));
            c.view(View::Grid);
            c.lib(library::Message::Sort(Sort::TitleAz));
        },
    );
    steps.add(
        "library",
        "sorted-by-year",
        "Movies in the list by year, with the section rail's decades",
        |c| {
            c.list(MediaType::Movies);
            c.lib(library::Message::Sort(Sort::YearNewest));
        },
    );
    steps.add(
        "library",
        "status-want",
        "Movies with the Want status chip picked",
        |c| {
            c.list(MediaType::Movies);
            c.lib(library::Message::Status(Some(EntryStatus::Want)));
        },
    );
    steps.add(
        "library",
        "search",
        "A search across everything, with the tags it names as chips",
        |c| c.lib(library::Message::Search("ro".into())),
    );
    steps.add(
        "library",
        "search-music",
        "A search under Music's Songs tab",
        |c| {
            c.music(MusicTab::Songs, View::List);
            c.lib(library::Message::Search("love".into()));
        },
    );
    steps.add(
        "library",
        "search-nothing",
        "A search that finds nothing",
        |c| c.lib(library::Message::Search("qqzzxx".into())),
    );
    steps.with(
        "library",
        "filtered-by-tag",
        "Movies filtered by a tag",
        &picks.tag,
        |c, tag| {
            c.list(MediaType::Movies);
            c.lib(library::Message::ToggleTag(tag.clone(), None));
        },
    );
    steps.with(
        "library",
        "filtered-by-director",
        "Movies filtered by a director's tag",
        &picks.director,
        |c, tag| {
            c.list(MediaType::Movies);
            c.lib(library::Message::ToggleTag(
                tag.clone(),
                Some(TagCategory::Directors),
            ));
        },
    );
}

/// The details pane for each kind of title, its popovers and its pages.
fn details(steps: &mut Steps, picks: &Picks) {
    for (name, picked) in picks.titles() {
        let article = if name == "album" || name == "anime" {
            "an"
        } else {
            "a"
        };
        steps.with(
            "details",
            name,
            format!("The details of {article} {name}, beside its list"),
            picked,
            |c, entry| c.details(entry),
        );
    }
    let pop = |pop: fn(&Picked) -> DetailsPop| {
        move |c: &mut Ctx<'_>, movie: &Picked| {
            c.details(movie);
            c.entry(entry::Message::TogglePop(pop(movie)));
        }
    };
    steps.with(
        "details",
        "status-menu",
        "The details' status menu under its pill",
        &picks.movie,
        pop(|_| DetailsPop::Status),
    );
    steps.with(
        "details",
        "tags-popover",
        "The details' popover with every tag",
        &picks.movie,
        pop(|_| DetailsPop::Tags),
    );
    steps.with(
        "details",
        "about-popover",
        "The details' popover with the whole About text",
        &picks.movie,
        pop(|_| DetailsPop::About),
    );
    steps.with(
        "details",
        "note-popover",
        "The details' note editor",
        &picks.movie,
        pop(|movie| DetailsPop::Note(movie.id.clone())),
    );
    steps.with(
        "details",
        "rating-picker",
        "The details' rating picker",
        &picks.movie,
        |c, movie| {
            c.details(movie);
            c.entry(entry::Message::ToggleDetailsRating);
        },
    );
    steps.with(
        "details",
        "tag-picker",
        "The details' + Tag picker over the library",
        &picks.movie,
        |c, movie| {
            c.details(movie);
            c.entry(entry::Message::EditTags(movie.id.clone()));
        },
    );
    steps.with(
        "details",
        "track-rating",
        "An album's track list with a track's rating picker open",
        &picks.album,
        |c, album| {
            c.details(album);
            c.entry(entry::Message::ToggleTrackRating(0));
        },
    );
    steps.with(
        "details",
        "tracks-failed",
        "An album whose track list could not be loaded, with Retry",
        &picks.album,
        |c, album| {
            c.app.artwork.forced_tracks = Some(crate::artwork::ForcedTracks::Failed);
            c.details(album);
        },
    );
    steps.with(
        "details",
        "tracks-unmatched",
        "An album with no online match: its tracks are added by hand",
        &picks.unmatched,
        |c, album| c.details(album),
    );
    // The design's album, whose match only the fake knows: added to the
    // copy in memory, with the match as the look would have found it.
    for (name, about, message) in [
        (
            "match-card",
            "An album with a possible online match: the card in its details",
            None,
        ),
        (
            "match-review",
            "The Review dialog: an album beside its possible online match",
            Some(entry::review::Message::Open as fn(String) -> entry::review::Message),
        ),
    ] {
        steps.add("details", name, about, move |c| {
            // An id of its own: the owner may have the real one.
            let mut album = crate::lookup::fake::irish_pub_songs();
            album.id = "music/irish-pub-songs-tour".into();
            let picked = Picked::of(&album);
            c.app.apply(crate::repo::Operation::AddEntry(album.clone()));
            let found = crate::lookup::fake::irish_pub_songs_match();
            let matches = c.app.matches.matches.clone();
            c.app.album_matches.remember(&album, &matches, found);
            c.details(&picked);
            if let Some(message) = message {
                c.entry(entry::Message::Review(message(picked.id.clone())));
            }
        });
    }
    // An album whose match has a disc more.
    steps.add(
        "details",
        "match-review-discs",
        "The Review dialog on a match with a disc the album doesn't have",
        |c| {
            let mut album = crate::lookup::fake::fame_monster();
            album.id = "music/the-fame-monster-tour".into();
            let picked = Picked::of(&album);
            c.app.apply(crate::repo::Operation::AddEntry(album.clone()));
            let found = crate::lookup::fake::fame_monster_match();
            let matches = c.app.matches.matches.clone();
            c.app.album_matches.remember(&album, &matches, found);
            c.details(&picked);
            c.entry(entry::Message::Review(entry::review::Message::Open(
                picked.id,
            )));
        },
    );
    steps.add(
        "details",
        "tracks-discs",
        "An album of 13 discs with work headings: Disc 1 open, the others closed",
        |c| {
            many_discs(c);
        },
    );
    // Seasons.
    steps.with(
        "details",
        "season-menu",
        "A season's status menu in a show's details",
        &picks.show,
        |c, show| {
            c.details(show);
            c.lib(library::Message::SeasonMenu(Some(SeasonMenu {
                id: show.id.clone(),
                season: 1,
                in_page: false,
            })));
        },
    );
    steps.with(
        "details",
        "page-all-seasons",
        "The All seasons page of a show",
        &picks.show,
        |c, show| {
            c.details(show);
            c.lib(library::Message::OpenPage(Page::Seasons {
                id: show.id.clone(),
            }));
        },
    );
    steps.with(
        "details",
        "page-season",
        "A season's page with its episodes",
        &picks.show,
        |c, show| {
            c.details(show);
            c.lib(library::Message::OpenPage(Page::Season {
                id: show.id.clone(),
                number: 1,
            }));
        },
    );
    steps.with(
        "details",
        "page-season-anime",
        "A season's page of an anime series",
        &picks.anime,
        |c, anime| {
            c.details(anime);
            c.lib(library::Message::OpenPage(Page::Season {
                id: anime.id.clone(),
                number: 1,
            }));
        },
    );
    steps.with(
        "details",
        "show-many-seasons",
        "A show with 29 seasons, the latest airing (seasons set in memory)",
        &picks.show,
        |c, show| {
            let mut seasons: Vec<Season> = (1..=28)
                .map(|n| season(n, &format!("{}-10-07", 1997 + n), Some(EntryStatus::Done)))
                .collect();
            seasons.push(season(29, "2026-10-07", Some(EntryStatus::InProgress)));
            c.set_seasons(&show.id, seasons);
            c.details(show);
        },
    );
    steps.with(
        "details",
        "show-season-announced",
        "A show with its next season announced (set in memory)",
        &picks.show,
        |c, show| {
            let next = c.app.today.add_days(400);
            c.set_seasons(
                &show.id,
                vec![
                    season(1, "2019-03-27", Some(EntryStatus::Done)),
                    season(2, &format!("{}", next.year), None),
                ],
            );
            c.details(show);
        },
    );
    // Series.
    let part = |c: &mut Ctx<'_>, (_, part): &(String, Picked)| c.details(part);
    steps.with(
        "details",
        "movie-in-series",
        "A movie that is part of a series, with the series in its details",
        &picks.movie_series,
        part,
    );
    steps.with(
        "details",
        "book-in-series",
        "A book of a long series, with the series in its details",
        &picks.book_series,
        part,
    );
    let series = |highlight: bool| {
        move |c: &mut Ctx<'_>, (name, part): &(String, Picked)| {
            c.list(part.media);
            if highlight {
                c.select(&part.id);
            }
            c.lib(library::Message::OpenSeries(OpenSeries {
                media: part.media,
                name: name.clone(),
                highlight: highlight.then(|| part.id.clone()),
            }));
        }
    };
    steps.with(
        "details",
        "series-pane",
        "A movie series in the details pane",
        &picks.movie_series,
        series(false),
    );
    steps.with(
        "details",
        "series-all-volumes",
        "A long book series in the details pane, one volume marked",
        &picks.book_series,
        series(true),
    );
    steps
        .with(
            "details",
            "series-part",
            "A part of a series opened from the series pane",
            &picks.movie_series,
            series(false),
        )
        .then({
            let part = picks.movie_series.clone();
            move |c| {
                if let Some((_, part)) = &part {
                    c.lib(library::Message::OpenSeriesPart(part.id.clone()));
                }
            }
        });
}

/// The cover viewer, Pick a cover, the owner's own covers and the
/// artists' photos.
fn covers_and_photos(steps: &mut Steps, picks: &Picks) {
    let viewer = |c: &mut Ctx<'_>, entry: &Picked| {
        c.details(entry);
        c.entry(entry::Message::ViewCover(entry.id.clone()));
    };
    steps.with(
        "covers",
        "viewer",
        "The cover viewer: a movie's cover large over the window",
        &picks.movie,
        viewer,
    );
    steps.with(
        "covers",
        "viewer-album",
        "The cover viewer on an album's square cover",
        &picks.album,
        viewer,
    );
    steps.with(
        "covers",
        "viewer-series",
        "The cover viewer on a part of a series, with ‹ and › through the parts",
        &picks.book_series,
        move |c, (_, part)| viewer(c, part),
    );
    let change = |c: &mut Ctx<'_>| c.entry(entry::Message::ChangeCover);
    for (name, picked, about) in [
        (
            "pick-movie",
            &picks.movie,
            "Pick a cover beside the viewer, for a movie",
        ),
        (
            "pick-book",
            &picks.book,
            "Pick a cover for a book, with the covers of its sources",
        ),
        (
            "pick-album",
            &picks.album,
            "Pick a cover for an album: square tiles",
        ),
        ("pick-game", &picks.game, "Pick a cover for a game"),
        (
            "pick-yours",
            &picks.own_cover,
            "Pick a cover for a title that shows a cover of the owner's own",
        ),
    ] {
        steps
            .with("covers", name, about, picked, viewer)
            .then(change);
    }
    let upload = |c: &mut Ctx<'_>| {
        let original = Arc::new(wide_picture());
        match covers::picture::prepare(&original, covers::picture::LONG_SIDE) {
            Ok(prepared) => {
                let upload = entry::pick::Upload {
                    prepared: Arc::new(prepared),
                    original,
                };
                let message = entry::pick::Message::Prepared(Ok(Some(upload)));
                c.entry(entry::Message::Covers(message));
            }
            Err(error) => c.fail(format!("the upload could not be prepared: {error}")),
        }
    };
    steps
        .with(
            "covers",
            "pick-uploaded",
            "Pick a cover after a wide picture was uploaded (to the copy), which offers Adjust",
            &picks.movie,
            viewer,
        )
        .then(change)
        .then(upload);
    let adjust = |c: &mut Ctx<'_>, id: &str| {
        let shown = c
            .library()
            .entry(id)
            .and_then(|entry| entry.cover_from.clone());
        match shown.as_deref().and_then(covers::repo_path) {
            Some(path) => {
                let message = entry::pick::Message::Adjust(path.to_owned());
                c.entry(entry::Message::Covers(message));
            }
            None => c.fail("the uploaded picture was not taken as the cover"),
        }
    };
    if let Some(movie) = picks.movie.clone() {
        let id = movie.id.clone();
        steps
            .with(
                "covers",
                "fit-your-cover",
                "Fit your cover: the uploaded picture cropped to fill",
                &picks.movie,
                viewer,
            )
            .then(change)
            .then(upload)
            .then(move |c| adjust(c, &id));
        let id = movie.id.clone();
        steps
            .with(
                "covers",
                "fit-your-cover-whole",
                "Fit your cover: the whole picture over its blur",
                &picks.movie,
                viewer,
            )
            .then(change)
            .then(upload)
            .then(move |c| adjust(c, &id))
            .then(|c| {
                let fit = entry::pick::Message::FitMode(covers::picture::Fit::Whole);
                c.entry(entry::Message::Covers(fit));
            });
    }
    steps
        .with(
            "covers",
            "pick-other-files",
            "Pick a cover with the folder's other files unfolded",
            &picks.own_cover,
            viewer,
        )
        .then(change)
        .then(|c| c.entry(entry::Message::Covers(entry::pick::Message::ToggleOther)));
    steps.with(
        "covers",
        "series-cover",
        "Which part's cover stands for a series",
        &picks.movie_series,
        |c, (name, part)| {
            c.list(part.media);
            c.lib(library::Message::OpenSeriesCover(part.media, name.clone()));
        },
    );
    let artist = |message: entry::artist::Message| entry::Message::Artist(message);
    let photo = move |c: &mut Ctx<'_>, name: &String| {
        c.music(MusicTab::Artists, View::Grid);
        c.entry(artist(entry::artist::Message::View(name.clone())));
    };
    steps.with(
        "covers",
        "artist-photo",
        "An artist's photo large over the window",
        &picks.artist,
        photo,
    );
    steps
        .with(
            "covers",
            "artist-photo-pick",
            "Pick a cover for an artist's photo",
            &picks.artist,
            photo,
        )
        .then(move |c| c.entry(artist(entry::artist::Message::Change)));
    steps
        .with(
            "covers",
            "artist-photo-others",
            "Pick a cover for an artist, with the other artists of the name",
            &picks.artist,
            photo,
        )
        .then(move |c| c.entry(artist(entry::artist::Message::Change)))
        .then(move |c| c.entry(artist(entry::artist::Message::ShowOthers)));
}

/// What is typed in the Add dialog's lookup for each type.
const QUERIES: [(MediaType, &str, &str); 6] = [
    (MediaType::Movies, "movie", "alien"),
    (MediaType::Shows, "show", "severance"),
    (MediaType::Books, "book", "dracula"),
    (MediaType::Games, "game", "castlevania"),
    (MediaType::Music, "album", "rumours"),
    (MediaType::Anime, "anime", "frieren"),
];

fn add_and_edit(steps: &mut Steps, picks: &Picks) {
    steps.add(
        "add",
        "add-empty",
        "Add entry as it opens, before anything is typed",
        |c| {
            c.list(MediaType::Movies);
            c.entry(entry::Message::Add);
        },
    );
    for (media, name, query) in QUERIES {
        steps.add(
            "add",
            format!("add-{name}-results"),
            format!("Add: the online matches for a {name} (\"{query}\")"),
            move |c| c.add(media, query),
        );
        steps
            .add(
                "add",
                format!("add-{name}-picked"),
                format!("Add: a {name} filled in from its online match"),
                move |c| c.add(media, query),
            )
            .then(|c| c.entry(entry::Message::Pick(0)));
    }
    steps
        .add(
            "add",
            "add-song-results",
            "Add: Music's lookup on Songs",
            |c| {
                c.add(MediaType::Music, "dreams");
            },
        )
        .then(|c| c.entry(entry::Message::Kind(EntryKind::Song)));
    steps
        .add(
            "add",
            "add-song-picked",
            "Add: a song filled in from its online match",
            |c| c.add(MediaType::Music, "dreams"),
        )
        .then(|c| c.entry(entry::Message::Kind(EntryKind::Song)))
        .then(|c| c.entry(entry::Message::Pick(0)));
    steps
        .add(
            "add",
            "add-music-artist",
            "Add: Music's lookup inside a matching artist",
            |c| c.add(MediaType::Music, "fleetwood mac"),
        )
        .then(|c| c.entry(entry::Message::OpenArtist(0)));
    steps
        .add(
            "add",
            "add-music-extended",
            "Add: Music's lookup after the extended search",
            |c| c.add(MediaType::Music, "oats in the water ben howard"),
        )
        .then(|c| c.entry(entry::Message::Kind(EntryKind::Song)))
        .then(|c| c.entry(entry::Message::ExtendedSearch));
    steps
        .add(
            "add",
            "add-song-versions",
            "Add: the releases of a song (\"2 versions\")",
            |c| c.add(MediaType::Music, "dreams fleetwood mac"),
        )
        .then(|c| c.entry(entry::Message::Kind(EntryKind::Song)))
        .then(|c| c.entry(entry::Message::OpenVersions(0)));
    steps
        .add(
            "add",
            "add-music-all-songs-filter",
            "Add: an artist's songs in their sections, filtered",
            |c| c.add(MediaType::Music, "fleetwood mac"),
        )
        .then(|c| c.entry(entry::Message::Kind(EntryKind::Song)))
        .then(|c| c.entry(entry::Message::OpenArtist(0)))
        .then(|c| c.entry(entry::Message::SongFilter("dreams".into())));
    steps
        .add(
            "add",
            "add-song-results-checking",
            "Add: a song search while the releases are checked (held)",
            |c| c.add(MediaType::Music, "dreams fleetwood mac"),
        )
        .then(|c| c.entry(entry::Message::Kind(EntryKind::Song)))
        .then(|c| c.entry(entry::Message::HoldSongs(Some(entry::Held::Checking))));
    steps
        .add(
            "add",
            "add-song-versions-checking",
            "Add: the releases of a song while more may come (held)",
            |c| c.add(MediaType::Music, "dreams fleetwood mac"),
        )
        .then(|c| c.entry(entry::Message::Kind(EntryKind::Song)))
        .then(|c| c.entry(entry::Message::OpenVersions(0)))
        .then(|c| c.entry(entry::Message::HoldSongs(Some(entry::Held::Checking))));
    steps
        .add(
            "add",
            "add-music-all-songs-loading",
            "Add: an artist's songs still loading, filtered (held)",
            |c| c.add(MediaType::Music, "fleetwood mac"),
        )
        .then(|c| c.entry(entry::Message::Kind(EntryKind::Song)))
        .then(|c| c.entry(entry::Message::OpenArtist(0)))
        .then(|c| c.entry(entry::Message::SongFilter("dreams".into())))
        .then(|c| {
            c.entry(entry::Message::HoldSongs(Some(entry::Held::Loading {
                loaded: 180,
                total: 412,
            })))
        });
    steps.add(
        "add",
        "add-by-hand",
        "Add: the form filled in by hand, no lookup",
        |c| {
            c.list(MediaType::Books);
            c.entry(entry::Message::Add);
            c.entry(entry::Message::Type(MediaType::Books));
            c.entry(entry::Message::Manual);
            c.entry(entry::Message::Title("A book typed by hand".into()));
            c.entry(entry::Message::Creator("Its author".into()));
            c.entry(entry::Message::Released("2024".into()));
        },
    );
    steps.add(
        "add",
        "add-no-matches",
        "Add: a lookup with no matches",
        |c| {
            c.add(MediaType::Games, "qqzzxxqq");
        },
    );
    steps
        .add(
            "add",
            "add-platform-picker",
            "Add: the game lookup's platform picker",
            |c| c.add(MediaType::Games, "street fighter"),
        )
        .then(|c| c.entry(entry::Message::TogglePlatformPicker));
    steps
        .add(
            "add",
            "add-platform-picker-search",
            "Add: the platform picker while searching it",
            |c| c.add(MediaType::Games, "street fighter"),
        )
        .then(|c| {
            c.entry(entry::Message::TogglePlatformPicker);
            c.entry(entry::Message::PlatformQuery("snes".into()));
        });
    for (state, name, about) in [
        (LookupState::Offline, "offline", "Add: the lookup offline"),
        (
            LookupState::NotSetUp,
            "not-set-up",
            "Add: the lookup with no API key set up",
        ),
        (LookupState::Failed, "failed", "Add: the lookup failed"),
        (
            LookupState::Partial,
            "partial",
            "Add: one of the lookup's sources did not answer",
        ),
        (
            LookupState::PartialNone,
            "partial-none",
            "Add: no matches, and one source did not answer",
        ),
    ] {
        steps.add("add", format!("add-lookup-{name}"), about, move |c| {
            c.app.lookup = state;
            // Few matches, so the note under them is on screen.
            c.add(MediaType::Games, "silksong");
        });
    }
    steps
        .add(
            "add",
            "add-lookup-loading",
            "Add: the lookup while it searches",
            |c| {
                c.app.lookup = LookupState::Loading;
                c.add(MediaType::Games, "castlevania");
            },
        )
        .moving();
    steps.with(
        "add",
        "add-song-from-saved-album",
        "Add: a song from an album that is saved, and what to do about it",
        &picks.album_track,
        |c, (album, track)| {
            use entry::Message as E;
            c.list(MediaType::Music);
            for message in [
                E::Add,
                E::Type(MediaType::Music),
                E::Manual,
                E::Kind(EntryKind::Song),
                E::Title(track.clone()),
                E::Creator(album.creator.clone()),
                E::Album(album.title.clone()),
                E::Rate(Some(9)),
                E::Save,
            ] {
                c.entry(message);
            }
        },
    );
    steps.with(
        "add",
        "add-album-with-saved-songs",
        "Add: an album some of whose songs are saved, and what to do about them",
        &picks.loose_song,
        |c, (album, artist)| {
            use entry::Message as E;
            c.list(MediaType::Music);
            for message in [
                E::Add,
                E::Type(MediaType::Music),
                E::Manual,
                E::Title(album.clone()),
                E::Creator(artist.clone()),
                E::Save,
            ] {
                c.entry(message);
            }
        },
    );
    // Edit.
    for (name, picked) in picks.titles() {
        steps.with(
            "edit",
            format!("edit-{name}"),
            format!("Edit entry on a {name}"),
            picked,
            |c, entry| c.edit(entry),
        );
    }
    steps.with(
        "edit",
        "edit-book-in-series",
        "Edit entry on a book of a series, with the series fields",
        &picks.book_series,
        |c, (_, part)| c.edit(part),
    );
    steps
        .with(
            "edit",
            "edit-look-up-again",
            "Edit: Look up again, with the matches beside the form",
            &picks.book,
            |c, book| c.edit(book),
        )
        .then(|c| c.entry(entry::Message::LookAgain));
    steps
        .with(
            "edit",
            "edit-pick-cover",
            "Edit: Pick a cover from the form",
            &picks.movie,
            |c, movie| c.edit(movie),
        )
        .then(|c| c.entry(entry::Message::OpenCover));
    steps
        .with(
            "edit",
            "edit-rating",
            "Edit: the form's rating picker",
            &picks.movie,
            |c, movie| c.edit(movie),
        )
        .then(|c| c.entry(entry::Message::ToggleRating));
    let tags = |c: &mut Ctx<'_>, movie: &Picked| {
        c.edit(movie);
        c.entry(entry::Message::OpenPicker);
    };
    steps.with(
        "edit",
        "edit-tag-picker",
        "Edit: the form's tag picker",
        &picks.movie,
        tags,
    );
    steps
        .with(
            "edit",
            "edit-tag-picker-search",
            "Edit: the tag picker with a search that names tags",
            &picks.movie,
            tags,
        )
        .then(|c| c.picker(PickerMessage::Query("an".into())));
    steps
        .with(
            "edit",
            "edit-tag-picker-group",
            "Edit: the tag picker inside a long group",
            &picks.movie,
            tags,
        )
        .then(|c| c.picker(PickerMessage::Drill(TagCategory::Genres)));
    steps
        .with(
            "edit",
            "edit-new-tag",
            "Edit: a new tag, and which group it goes in",
            &picks.movie,
            tags,
        )
        .then(|c| {
            c.picker(PickerMessage::Query("gothic revival".into()));
            c.entry(entry::Message::CreateTag);
        });
    if let Some(director) = picks.director.clone() {
        let (menu, categories) = (director.clone(), director);
        steps
            .with(
                "edit",
                "edit-tag-menu",
                "Edit: the right-click menu on a tag in the picker",
                &picks.movie,
                tags,
            )
            .then(move |c| {
                let on = Some((menu.clone(), TagCategory::Directors));
                c.picker(PickerMessage::Menu(on));
            });
        steps
            .with(
                "edit",
                "edit-tag-categories",
                "Edit: a tag's Categories dialog",
                &picks.movie,
                tags,
            )
            .then(move |c| c.picker(PickerMessage::Categories(categories.clone())));
    }
    if let Some(language) = picks.language.clone() {
        let (query, categories) = (language.clone(), language);
        steps
            .with(
                "edit",
                "edit-tag-add-to",
                "Edit: the tag picker searching a tag by its name, with Add to another category",
                &picks.movie,
                tags,
            )
            .then(move |c| c.picker(PickerMessage::Query(query.clone())));
        steps
            .with(
                "edit",
                "edit-tag-categories-shared",
                "Edit: the Categories dialog from Add to another category, a second one picked",
                &picks.movie,
                tags,
            )
            .then(move |c| {
                c.picker(PickerMessage::AddElsewhere(categories.clone()));
                c.entry(entry::Message::CategoryDraft(TagCategory::MusicGenres));
            });
    }
    // The optional Composers group (2026-12-20), on music alone: offered
    // for a new tag once Settings › Music turns it on, and a group of the
    // picker while the library has composer tags.
    steps
        .with(
            "edit",
            "edit-music-new-tag-composers",
            "Edit: a new tag on an album with the Composers group turned on",
            &picks.album,
            |c, album| {
                c.app.shared.settings.composers = true;
                c.edit(album);
                c.entry(entry::Message::OpenPicker);
            },
        )
        .then(|c| {
            c.picker(PickerMessage::Query("arvo pärt".into()));
            c.entry(entry::Message::CreateTag);
            c.entry(entry::Message::NewTagCategory(TagCategory::Composers));
        });
    steps.with(
        "edit",
        "edit-music-tag-picker-composers",
        "Edit: an album's tag picker with composers in the Composers group",
        &picks.album,
        |c, album| {
            c.composers(album);
            c.edit(album);
            c.entry(entry::Message::OpenPicker);
        },
    );
    steps
        .with(
            "edit",
            "edit-season-menu",
            "Edit: a season's status menu in the form",
            &picks.show,
            |c, show| c.edit(show),
        )
        .then(|c| c.entry(entry::Message::FormSeasonMenu(Some(1))));
    for (name, picked, about) in [
        (
            "edit-split-show",
            &picks.show,
            "Edit: the Split into dialog for a show",
        ),
        (
            "edit-split-anime",
            &picks.anime,
            "Edit: the Split into dialog for an anime series",
        ),
    ] {
        steps
            .with("edit", name, about, picked, |c, show| c.edit(show))
            .then(|c| c.entry(entry::Message::OpenSplit));
    }
    steps
        .with(
            "edit",
            "edit-split-by-hand",
            "Edit: Split into with the last way picked",
            &picks.anime,
            |c, anime| c.edit(anime),
        )
        .then(|c| c.entry(entry::Message::OpenSplit))
        .then(|c| c.entry(entry::Message::SelectSplit(3)));
    steps
        .with(
            "edit",
            "tracks-dialog",
            "The Tracks dialog on an album with no online match, with rows typed and lines pasted",
            &picks.unmatched,
            |c, album| c.details(album),
        )
        .then({
            let album = picks.unmatched.clone();
            move |c| {
                use entry::tracks::Message as T;
                use iced::widget::text_editor::{Action as Edit, Edit as Change};
                let Some(album) = &album else {
                    return;
                };
                let track = |c: &mut Ctx<'_>, message| c.entry(entry::Message::Tracks(message));
                c.entry(entry::Message::EditTracks(album.id.clone()));
                let rows = [
                    ("First track", "4:12"),
                    ("Second track", "3:48"),
                    ("Third", ""),
                ];
                for (index, (title, length)) in rows.into_iter().enumerate() {
                    let disc = entry::tracks::disc_key(c.app, 0);
                    track(c, T::Add(disc));
                    let row = entry::tracks::row_key(c.app, index);
                    track(c, T::Title(row, title.into()));
                    track(c, T::Length(row, length.into()));
                }
                let paste = "4. A pasted track 5:01\n5. Another pasted track 2:59";
                track(
                    c,
                    T::Paste(Edit::Edit(Change::Paste(Arc::new(paste.into())))),
                );
            }
        });
    // An album of many discs, added to the copy in memory.
    for (name, about, menu) in [
        (
            "tracks-dialog-discs",
            "The Tracks dialog on an album of 13 discs with work headings",
            false,
        ),
        (
            "tracks-disc-menu",
            "The menu of a disc in the Tracks dialog",
            true,
        ),
    ] {
        steps.add("edit", name, about, move |c| {
            use entry::tracks::{Message as T, disc_key};
            let id = many_discs(c);
            c.entry(entry::Message::EditTracks(id));
            if menu {
                // Disc 1 closed, so the menu's disc is on screen.
                let first = disc_key(c.app, 0);
                c.entry(entry::Message::Tracks(T::ToggleDisc(first)));
                let disc = disc_key(c.app, 1);
                c.entry(entry::Message::Tracks(T::Menu(Some(disc))));
            }
        });
    }
}

/// The design's album of 13 discs on the tour's copy, under an id of its
/// own, with its details open. Its id.
fn many_discs(c: &mut Ctx<'_>) -> String {
    let mut album = crate::lookup::fake::karajan();
    album.id = "music/karajan-tour".into();
    let picked = Picked::of(&album);
    if c.app.repo.library().entry(&album.id).is_none() {
        c.app.apply(crate::repo::Operation::AddEntry(album));
    }
    c.details(&picked);
    picked.id
}

/// The dialogs and windows over the app that belong to no one screen.
fn dialogs(steps: &mut Steps, picks: &Picks) {
    steps.with(
        "dialogs",
        "delete-entry",
        "Delete entry: the confirmation",
        &picks.movie,
        |c, movie| {
            c.details(movie);
            c.entry(entry::Message::Delete(movie.id.clone()));
        },
    );
    steps.with(
        "dialogs",
        "delete-entry-with-covers",
        "Delete entry on a title with covers of the owner's own, which it offers to delete too",
        &picks.own_cover,
        |c, entry| {
            c.details(entry);
            c.entry(entry::Message::Delete(entry.id.clone()));
        },
    );
    steps.with(
        "dialogs",
        "add-to-plan",
        "Add to plan: the plans to tick",
        &picks.movie,
        |c, movie| {
            c.details(movie);
            c.entry(entry::Message::AddToPlan(movie.id.clone()));
        },
    );
    steps.with(
        "dialogs",
        "season-dropped",
        "A season the lookup no longer lists: keep it or remove it",
        &picks.show,
        |c, show| {
            c.details(show);
            c.app.dialog = Some(entry::Dialog::SeasonDropped {
                id: show.id.clone(),
                season: 2,
            });
        },
    );
    steps.add(
        "dialogs",
        "token-warning",
        "The token expiry warning over the window",
        |c| {
            c.app.sync = SyncState::ExpiresIn(6);
            c.app.token_warning = true;
        },
    );
    steps.add(
        "dialogs",
        "conflict",
        "Keep which copy? The sync conflict dialog",
        |c| {
            if let Some(sync) = SyncState::from_env("conflict") {
                c.app.sync = sync;
            }
            c.app.conflict_open = true;
        },
    );
    steps.add(
        "dialogs",
        "unreadable",
        "The dialog for a library file on GitHub that cannot be read",
        |c| {
            if let Some(sync) = SyncState::from_env("unreadable") {
                c.app.sync = sync;
            }
            c.app.conflict_open = true;
        },
    );
    steps.add(
        "dialogs",
        "changes-not-saved",
        "The queued changes GitHub's copy left no place for",
        |c| c.app.notices.extend(Notice::lost(&notice::demo())),
    );
    steps.add(
        "dialogs",
        "file-put-aside",
        "A file on this computer that could not be read",
        |c| {
            let aside = notice::demo_aside();
            c.app.notices.push(Notice::aside(&aside, false));
        },
    );
    steps.add(
        "dialogs",
        "disconnect",
        "Disconnect repository: the confirmation",
        |c| {
            c.show(Screen::Settings);
            c.settings(settings::Message::Disconnect);
        },
    );
    steps.add(
        "dialogs",
        "disconnect-keep-or-delete",
        "Disconnect: keep the library on this computer or delete it",
        |c| {
            c.show(Screen::Settings);
            c.settings(settings::Message::Disconnect);
            // The second step only: the dialog asks, and nothing is
            // answered.
            c.app.settings_page.disconnect = Some(settings::DisconnectStep::KeepOrDelete);
        },
    );
    steps.add(
        "dialogs",
        "licenses",
        "The open-source licenses dialog",
        |c| {
            c.show(Screen::Settings);
            c.settings(settings::Message::OpenLicenses);
        },
    );
    steps.add(
        "dialogs",
        "keys",
        "Keyboard and mouse: every shortcut",
        |c| {
            c.show(Screen::Settings);
            c.settings(settings::Message::OpenKeys);
        },
    );
    steps.add(
        "dialogs",
        "keys-recording",
        "Keyboard and mouse: a shortcut waiting for its new keys",
        |c| {
            c.show(Screen::Settings);
            c.settings(settings::Message::OpenKeys);
            c.settings(settings::Message::Record(Action::Panel));
        },
    );
    steps.add(
        "dialogs",
        "keys-changed",
        "Keyboard and mouse: a shortcut changed, with Reset to defaults",
        |c| {
            c.show(Screen::Settings);
            c.settings(settings::Message::OpenKeys);
            c.settings(settings::Message::Record(Action::Panel));
            c.send(AppMessage::KeyPressed(
                iced::keyboard::Key::Character("p".into()),
                iced::keyboard::Modifiers::CTRL,
                None,
            ));
        },
    );
    steps.add(
        "dialogs",
        "keys-clash",
        "Keyboard and mouse: keys another shortcut has",
        |c| {
            c.show(Screen::Settings);
            c.settings(settings::Message::OpenKeys);
            c.settings(settings::Message::Record(Action::Panel));
            c.send(AppMessage::KeyPressed(
                iced::keyboard::Key::Character("k".into()),
                iced::keyboard::Modifiers::CTRL,
                None,
            ));
        },
    );
    for (kind, name) in [
        (Kind::Shows, "shows"),
        (Kind::Series, "series"),
        (Kind::Authors, "authors"),
        (Kind::Artists, "artists"),
        (Kind::Directors, "directors"),
        (Kind::Studios, "studios"),
        (Kind::Actors, "actors"),
    ] {
        steps.add(
            "dialogs",
            format!("following-{name}"),
            format!("The Following window on {name}"),
            move |c| {
                c.show(Screen::Settings);
                c.following(following::Message::Open(Some(kind)));
            },
        );
    }
    steps.add(
        "dialogs",
        "following-search",
        "The Following window while searching the artists",
        |c| {
            c.show(Screen::Settings);
            c.following(following::Message::Open(Some(Kind::Artists)));
            c.following(following::Message::Search("al".into()));
        },
    );
    steps.add(
        "dialogs",
        "following-from-coming-soon",
        "The Following window opened from Coming soon",
        |c| {
            c.soon(Slice::Discover);
            c.following(following::Message::Open(None));
        },
    );
}

/// The popovers of the toolbar and the right-click menus.
fn menus(steps: &mut Steps, picks: &Picks) {
    let toolbar = |popup: Popup| {
        move |c: &mut Ctx<'_>| {
            c.lib(library::Message::ShowType(Some(MediaType::Movies)));
            c.view(View::Grid);
            c.lib(library::Message::Toggle(popup));
        }
    };
    steps.add(
        "menus",
        "filter",
        "The Filter popover",
        toolbar(Popup::Filter),
    );
    steps
        .add(
            "menus",
            "filter-rating",
            "The Filter popover with a rating and a decade picked",
            toolbar(Popup::Filter),
        )
        .then(|c| {
            c.lib(library::Message::PickRating(8));
            c.lib(library::Message::ToggleDecade(crate::browse::Decade::From(
                1990,
            )));
        });
    steps.add("menus", "sort", "The Sort menu", toolbar(Popup::Sort));
    steps.add(
        "menus",
        "sort-music",
        "The Sort menu on Music's Albums tab",
        |c| {
            c.music(MusicTab::Albums, View::List);
            c.lib(library::Message::Toggle(Popup::Sort));
        },
    );
    steps.add(
        "menus",
        "tag-filter-picker",
        "The toolbar's tag picker, to filter by tags",
        |c| {
            c.list(MediaType::Movies);
            c.lib(library::Message::OpenPicker);
        },
    );
    steps
        .add(
            "menus",
            "tag-filter-picker-group",
            "The toolbar's tag picker inside a long group",
            |c| {
                c.list(MediaType::Movies);
                c.lib(library::Message::OpenPicker);
            },
        )
        .then(|c| {
            c.lib(library::Message::Picker(PickerMessage::Drill(
                TagCategory::Genres,
            )))
        });
    let grid = |c: &mut Ctx<'_>| {
        c.lib(library::Message::ShowType(Some(MediaType::Movies)));
        c.view(View::Grid);
    };
    steps.with(
        "menus",
        "menu-title",
        "The right-click menu on a title",
        &picks.movie,
        move |c, movie| {
            grid(c);
            c.menu(Target::Entry(movie.id.clone()), (548.0, 236.0), None);
        },
    );
    steps.with(
        "menus",
        "menu-title-status",
        "The right-click menu with its Status submenu",
        &picks.movie,
        move |c, movie| {
            grid(c);
            c.menu(
                Target::Entry(movie.id.clone()),
                (548.0, 236.0),
                Some(Sub::Status),
            );
        },
    );
    steps.with(
        "menus",
        "menu-title-plan",
        "The right-click menu with its Add to plan submenu",
        &picks.movie,
        move |c, movie| {
            grid(c);
            c.menu(
                Target::Entry(movie.id.clone()),
                (1300.0, 620.0),
                Some(Sub::Plan),
            );
        },
    );
    steps.with(
        "menus",
        "menu-song",
        "The right-click menu on a song's row",
        &picks.song,
        |c, song| {
            c.music(MusicTab::Songs, View::List);
            c.menu(Target::Entry(song.id.clone()), (620.0, 300.0), None);
        },
    );
    steps.with(
        "menus",
        "menu-artist",
        "The right-click menu on an artist",
        &picks.artist,
        |c, artist| {
            c.music(MusicTab::Artists, View::Grid);
            c.menu(Target::Artist(artist.clone()), (900.0, 250.0), None);
        },
    );
    steps.with(
        "menus",
        "menu-series",
        "The right-click menu on a series' row",
        &picks.book_series,
        |c, (name, part)| {
            c.list(part.media);
            let series = Target::Series {
                media: part.media,
                name: name.clone(),
            };
            c.menu(series, (930.0, 250.0), None);
        },
    );
    steps.with(
        "menus",
        "menu-home",
        "The right-click menu on a title on Home",
        &picks.movie,
        |c, movie| c.menu(Target::Entry(movie.id.clone()), (700.0, 300.0), None),
    );
    steps.add(
        "menus",
        "menu-found",
        "The right-click menu on a title Discover found",
        |c| {
            c.soon(Slice::Discover);
            if let Some(key) = c.found() {
                c.menu(Target::Found(key), (640.0, 418.0), None);
            }
        },
    );
    steps.add(
        "menus",
        "menu-just-released",
        "The right-click menu on a row of Just released",
        |c| {
            c.app.look_just_released(6);
            let first = c
                .app
                .shared
                .settings
                .just_released()
                .first()
                .map(|item| item.key());
            match first {
                Some(key) => c.menu(Target::Released(key), (2180.0 / 2.0, 520.0), None),
                None => c.fail("nothing in the library came out lately"),
            }
        },
    );
    steps.add(
        "menus",
        "type-coming-soon-popover",
        "A type's Coming soon popover, from its panel",
        |c| {
            c.lib(library::Message::ShowType(Some(MediaType::Movies)));
            c.view(View::Grid);
            c.lib(library::Message::OpenTypePop);
        },
    );
}

fn coming_soon(steps: &mut Steps) {
    for (slice, name, about) in [
        (
            Slice::Library,
            "library",
            "what is coming of the library's own",
        ),
        (Slice::Discover, "discover", "what Discover found"),
        (Slice::All, "all", "both together"),
    ] {
        steps.add(
            "coming-soon",
            format!("{name}-list"),
            format!("Coming soon, {about}, in the list view"),
            move |c| c.soon(slice),
        );
    }
    steps.add(
        "coming-soon",
        "all-grid",
        "Coming soon, everything, in the grid view",
        |c| {
            c.soon(Slice::All);
            c.view(View::Grid);
        },
    );
    steps.add(
        "coming-soon",
        "all-text",
        "Coming soon, everything, in the text view",
        |c| {
            c.soon(Slice::All);
            c.view(View::Text);
        },
    );
    steps.add(
        "coming-soon",
        "discover-grid",
        "Coming soon's Discover in the grid view",
        |c| {
            c.soon(Slice::Discover);
            c.view(View::Grid);
        },
    );
    steps.add(
        "coming-soon",
        "discover-title",
        "A title Discover found, selected: its preview in the panel",
        |c| {
            c.soon(Slice::Discover);
            if let Some(key) = c.found() {
                c.lib(library::Message::SelectFound(key));
            }
        },
    );
    steps.add(
        "coming-soon",
        "discover-cover",
        "The cover of a title Discover found, large",
        |c| {
            c.soon(Slice::Discover);
            if let Some(key) = c.found() {
                c.entry(entry::Message::ViewFoundCover(key));
            }
        },
    );
    steps.add(
        "coming-soon",
        "one-type",
        "Coming soon with only Games",
        |c| {
            c.soon(Slice::All);
            c.lib(library::Message::SoonType(MediaType::Games));
        },
    );
    steps.add(
        "coming-soon",
        "hidden",
        "Coming soon with a title marked Not interested, and the hidden ones shown",
        |c| {
            c.soon(Slice::All);
            if let Some(key) = c.found() {
                c.lib(library::Message::HideFound(key));
                c.lib(library::Message::ShowHidden);
            }
        },
    );
    for (name, about, hide) in [
        (
            "out-menu",
            "The right-click menu on a wanted title that is out: Hide from Coming soon",
            false,
        ),
        (
            "out-hidden-toast",
            "A wanted title hidden from Coming soon: the Undo toast",
            true,
        ),
    ] {
        steps.add("coming-soon", name, about, move |c| {
            c.soon(Slice::Library);
            let state = &c.app.library;
            let (library, today) = (c.app.repo.library(), c.app.today);
            let rows =
                crate::upcoming::library_upcoming(library, today, &state.picked, &state.coming);
            let first = rows.first().filter(|row| row.is_out(today));
            match first.map(crate::upcoming::Upcoming::key) {
                Some(key) if hide => c.lib(library::Message::HideReleased(key)),
                Some(key) => c.menu(Target::Out(key), (640.0, 260.0), None),
                None => c.fail("nothing wanted came out in the last thirty days"),
            }
        });
    }
    steps.add(
        "coming-soon",
        "unfollowed-toast",
        "Someone unfollowed from a found title's menu: the Undo toast",
        |c| {
            c.soon(Slice::Discover);
            let reason = c.found().and_then(|key| {
                let reason = c.app.discover.item(&key)?.reasons.first()?.clone();
                Some((key, reason))
            });
            match reason {
                Some((key, reason)) => {
                    c.menu(Target::Found(key), (640.0, 418.0), None);
                    let unfollow = library::menu::Action::Unfollow(reason.kind, reason.id);
                    c.lib(library::Message::Menu(unfollow));
                }
                None => c.fail("Discover has nothing to unfollow"),
            }
        },
    );
    steps.add(
        "coming-soon",
        "not-interested-toast",
        "A title marked Not interested: the Undo toast",
        |c| {
            c.soon(Slice::Discover);
            match c.found() {
                Some(key) => c.lib(library::Message::HideFound(key)),
                None => c.fail("Discover has nothing"),
            }
        },
    );
    steps.add(
        "coming-soon",
        "selected",
        "Coming soon with one of the library's titles selected",
        |c| {
            c.soon(Slice::Library);
            let today = c.app.today;
            let coming = (c.library().entries.iter())
                .filter(|entry| !entry.is_released_on(today) && entry.released.is_some())
                .min_by_key(|entry| entry.released.map(Released::available_from))
                .map(|entry| entry.id.clone());
            match coming {
                Some(id) => c.select(&id),
                None => c.fail("nothing in the library is still to come"),
            }
        },
    );
    steps.add(
        "coming-soon",
        "nothing",
        "Coming soon with nothing on its way (a day far ahead, Discover off)",
        |c| {
            c.app.today = Date::parse("2040-01-01").unwrap_or(c.app.today);
            c.app.shared.settings.enabled = false;
            c.app.shared_changed();
            c.soon(Slice::Library);
        },
    );
}

fn plan_pages(steps: &mut Steps, picks: &Picks) {
    steps.add(
        "plans",
        "all-plans",
        "All plans: every plan as a card",
        |c| {
            c.show(Screen::Plans);
            c.plans(plans::Message::ShowOverview);
        },
    );
    for (id, title) in &picks.plans {
        let name = slug(id);
        let plan = id.clone();
        steps.add(
            "plans",
            format!("plan-{name}"),
            format!("The plan {title}: This plan, its checklist"),
            move |c| {
                c.show(Screen::Plans);
                c.plans(plans::Message::ShowPlan(plan.clone()));
            },
        );
        let plan = id.clone();
        steps.add(
            "plans",
            format!("plan-{name}-all"),
            format!("The plan {title}: the All tab, everything its tags match"),
            move |c| {
                c.show(Screen::Plans);
                c.plans(plans::Message::ShowCollection(plan.clone()));
            },
        );
    }
    let first = picks.plans.first().map(|(id, _)| id.clone());
    let open = |c: &mut Ctx<'_>, plan: &String| {
        c.show(Screen::Plans);
        c.plans(plans::Message::ShowPlan(plan.clone()));
    };
    // The first item of the plan on show.
    let item = |c: &mut Ctx<'_>, plan: &String| -> Option<String> {
        let item = (c.library().plan(plan))
            .and_then(|plan| plan.items.first())
            .map(|item| item.entry.clone());
        if item.is_none() {
            c.fail("the plan has no items");
        }
        item
    };
    for (name, about, message) in [
        (
            "plan-timeline",
            "A plan as a timeline (switched on in memory)",
            plans::Message::SetTimeline(true),
        ),
        (
            "plan-cards",
            "A plan's checklist as cards",
            plans::Message::SetCards(true),
        ),
        (
            "plan-covers",
            "A plan's checklist with covers",
            plans::Message::SetCovers(true),
        ),
        (
            "plan-no-cards",
            "A plan's checklist as plain rows",
            plans::Message::SetCards(false),
        ),
    ] {
        steps.with("plans", name, about, &first, move |c, plan| {
            open(c, plan);
            c.plans(message.clone());
        });
    }
    steps.with(
        "plans",
        "plan-all-covers",
        "A plan's All tab with covers",
        &first,
        |c, plan| {
            c.show(Screen::Plans);
            c.plans(plans::Message::ShowCollection(plan.clone()));
            c.plans(plans::Message::SetCovers(true));
        },
    );
    steps.with(
        "plans",
        "plan-entry",
        "A plan with one of its titles selected: the details and the plan's note",
        &first,
        move |c, plan| {
            open(c, plan);
            if let Some(entry) = item(c, plan) {
                c.plans(plans::Message::Select(entry));
            }
        },
    );
    steps.with(
        "plans",
        "plan-entry-note",
        "A plan's title with a note being typed for it",
        &first,
        move |c, plan| {
            open(c, plan);
            if let Some(entry) = item(c, plan) {
                c.plans(plans::Message::Select(entry));
                c.plans(plans::Message::ItemNote(
                    "With the family, on the 24th".into(),
                ));
            }
        },
    );
    steps.with(
        "plans",
        "plan-entry-calendar",
        "A plan's title with the calendar open, to say when",
        &first,
        move |c, plan| {
            open(c, plan);
            c.plans(plans::Message::SetTimeline(true));
            if let Some(entry) = item(c, plan) {
                c.plans(plans::Message::Select(entry));
                c.plans(plans::Message::ToggleWhen);
            }
        },
    );
    steps.with(
        "plans",
        "plan-drawer",
        "A plan with the panel unpinned: the details as a drawer",
        &first,
        move |c, plan| {
            open(c, plan);
            c.plans(plans::Message::TogglePanel);
            if let Some(entry) = item(c, plan) {
                c.plans(plans::Message::Select(entry));
            }
        },
    );
    steps.with(
        "plans",
        "plan-unpinned",
        "A plan with the panel unpinned and nothing selected",
        &first,
        move |c, plan| {
            open(c, plan);
            c.plans(plans::Message::TogglePanel);
        },
    );
    steps.with(
        "plans",
        "plan-add-search",
        "A plan while searching the titles to add",
        &first,
        move |c, plan| {
            open(c, plan);
            c.plans(plans::Message::PoolQuery("the".into()));
        },
    );
    for (name, about, pop) in [
        (
            "plan-glance-left",
            "The plan panel's What's left popover",
            plans::GlancePop::Left,
        ),
        (
            "plan-glance-types",
            "The plan panel's By type popover",
            plans::GlancePop::Types,
        ),
    ] {
        // What's left needs a plan with titles left: the last one is the
        // newest.
        let plan = match pop {
            plans::GlancePop::Left => picks.plans.last().map(|(id, _)| id.clone()),
            plans::GlancePop::Types => first.clone(),
        };
        steps.with("plans", name, about, &plan, move |c, plan| {
            c.show(Screen::Plans);
            c.plans(plans::Message::ShowCollection(plan.clone()));
            c.plans(plans::Message::ToggleGlancePop(pop));
        });
    }
    for (name, about, popup) in [
        ("plan-view-menu", "A plan's View menu", plans::Popup::View),
        ("plan-year-menu", "A plan's year menu", plans::Popup::Year),
    ] {
        steps.with("plans", name, about, &first, move |c, plan| {
            open(c, plan);
            c.plans(plans::Message::TogglePopup(popup));
        });
    }
    fn date(text: &str) -> crate::model::Date {
        crate::model::Date::parse(text).expect("a full date")
    }
    steps.add("plans", "new-plan", "New plan: the dialog", |c| {
        c.show(Screen::Plans);
        c.plans(plans::Message::ShowOverview);
        c.plans(plans::Message::NewPlan);
    });
    steps.add(
        "plans",
        "new-plan-filled",
        "New plan with a name, a year and the switches set",
        |c| {
            c.show(Screen::Plans);
            c.plans(plans::Message::ShowOverview);
            c.plans(plans::Message::NewPlan);
            c.plans(plans::Message::Name("Summer reading".into()));
            c.plans(plans::Message::Year("2027".into()));
            c.plans(plans::Message::PickDate(date("2027-06-21")));
            c.plans(plans::Message::PickDate(date("2027-08-31")));
            c.plans(plans::Message::Timeline(true));
        },
    );
    steps.add(
        "plans",
        "new-plan-dates",
        "New plan: the Dates field's calendar, a period picked",
        |c| {
            c.show(Screen::Plans);
            c.plans(plans::Message::ShowOverview);
            c.plans(plans::Message::NewPlan);
            c.plans(plans::Message::Name("Summer reading".into()));
            c.plans(plans::Message::Year("2027".into()));
            c.plans(plans::Message::PickDate(date("2027-06-21")));
            c.plans(plans::Message::PickDate(date("2027-06-30")));
            c.plans(plans::Message::ToggleDates);
        },
    );
    steps.add("plans", "new-plan-tags", "New plan: its tag picker", |c| {
        c.show(Screen::Plans);
        c.plans(plans::Message::ShowOverview);
        c.plans(plans::Message::NewPlan);
        c.plans(plans::Message::OpenTags);
    });
    steps.with(
        "plans",
        "edit-plan",
        "Edit plan: the dialog",
        &first,
        move |c, plan| {
            open(c, plan);
            c.plans(plans::Message::EditPlan);
        },
    );
    steps.with(
        "plans",
        "plan-menu",
        "The right-click menu on a plan in All plans",
        &first,
        move |c, plan| {
            c.show(Screen::Plans);
            c.plans(plans::Message::ShowOverview);
            c.menu(Target::Plan(plan.clone()), (640.0, 330.0), None);
        },
    );
    steps.with(
        "plans",
        "plan-finished-toast",
        "A plan just finished, on its page: the Undo toast",
        &first,
        move |c, plan| {
            // Finished already, it is reopened first.
            open(c, plan);
            c.plans(plans::Message::Finish(plan.clone(), false));
            c.plans(plans::Message::Finish(plan.clone(), true));
        },
    );
    steps.with(
        "plans",
        "delete-plan",
        "Delete plan: the confirmation",
        &first,
        move |c, plan| {
            open(c, plan);
            c.plans(plans::Message::EditPlan);
            c.plans(plans::Message::DeletePlan);
        },
    );
    steps.with(
        "plans",
        "remove-from-plan",
        "Remove from plan, or delete the title everywhere",
        &first,
        move |c, plan| {
            open(c, plan);
            if let Some(entry) = item(c, plan) {
                c.plans(plans::Message::RemoveItem(entry));
            }
        },
    );
    steps.with(
        "plans",
        "plan-row-menu",
        "The right-click menu on a plan's row",
        &first,
        move |c, plan| {
            open(c, plan);
            if let Some(entry) = item(c, plan) {
                let target = Target::PlanRow {
                    plan: plan.clone(),
                    entry,
                };
                c.menu(target, (520.0, 330.0), None);
            }
        },
    );
    steps.with(
        "plans",
        "plan-row-menu-move",
        "A plan row's menu with Move to plan open",
        &first,
        move |c, plan| {
            open(c, plan);
            if let Some(entry) = item(c, plan) {
                let target = Target::PlanRow {
                    plan: plan.clone(),
                    entry,
                };
                c.menu(target, (520.0, 330.0), Some(Sub::Move));
            }
        },
    );
    steps.with(
        "plans",
        "plan-removed-toast",
        "A title removed from a plan: the Undo toast",
        &first,
        move |c, plan| {
            open(c, plan);
            if let Some(entry) = item(c, plan) {
                c.plans(plans::Message::DropItem(entry));
            }
        },
    );
}

fn tags(steps: &mut Steps, picks: &Picks) {
    steps.add(
        "tags",
        "all-tags",
        "All tags: every tag by group, from the sidebar",
        |c| {
            c.lib(library::Message::Toggle(Popup::AllTags));
        },
    );
    steps.add("tags", "all-tags-search", "All tags while searching", |c| {
        c.lib(library::Message::Toggle(Popup::AllTags));
        c.lib(library::Message::AllTagsSearch("an".into()));
    });
    for (view, name) in VIEWS {
        steps.with(
            "tags",
            format!("tag-{name}"),
            format!("A tag picked in the sidebar: everything with it, in the {name} view"),
            &picks.tag,
            move |c, tag| {
                c.lib(library::Message::PickTag(tag.clone()));
                c.view(view);
            },
        );
    }
    steps.with(
        "tags",
        "tag-from-all-tags",
        "A director picked from All tags: everything by them",
        &picks.director,
        |c, tag| {
            c.lib(library::Message::PickFromAllTags(
                tag.clone(),
                Some(TagCategory::Directors),
            ));
        },
    );
}

fn settings_page(steps: &mut Steps) {
    for (index, section) in settings::SECTIONS.into_iter().enumerate() {
        steps
            .add(
                "settings",
                format!("{}-{}", index + 1, slug(section)),
                format!("Settings, the {section} section"),
                |c| c.show(Screen::Settings),
            )
            .then(move |c| c.settings(settings::Message::Jump(index)));
    }
    let library_source = 1;
    let discover = settings::SECTIONS
        .iter()
        .position(|section| *section == "Discover")
        .unwrap_or(0);
    let at = move |index: usize, change: fn(&mut Ctx<'_>)| {
        move |c: &mut Ctx<'_>| {
            change(c);
            c.settings(settings::Message::Jump(index));
        }
    };
    let open = |c: &mut Ctx<'_>| c.show(Screen::Settings);
    // Music › Composers tag group: turned on with no composer tag yet,
    // and held on while the library has some (the section's own step
    // shows it as the library has it).
    let music = settings::SECTIONS
        .iter()
        .position(|section| *section == "Music")
        .unwrap_or(0);
    steps
        .add(
            "settings",
            "music-composers-on",
            "Settings, Music with the Composers tag group turned on",
            open,
        )
        .then(at(music, |c| c.app.shared.settings.composers = true));
    steps
        .add(
            "settings",
            "music-composers-held",
            "Settings, Music with composers in the library: the switch on and held",
            open,
        )
        .then(at(music, |c| {
            let library = c.app.repo.library();
            let album = library.entries_of(MediaType::Music).next().map(Picked::of);
            if let Some(album) = album {
                c.composers(&album);
            }
        }));
    steps
        .add(
            "settings",
            "theme-light-following-plasma",
            "Settings, Appearance on the System theme",
            open,
        )
        .then(|c| {
            c.settings(settings::Message::Theme(
                crate::settings::ThemeChoice::System,
            ))
        });
    steps
        .add(
            "settings",
            "source-local",
            "Settings, Library source with the library kept on this computer",
            open,
        )
        .then(at(library_source, |c| {
            c.app.source = None;
            c.app.kept_locally = true;
        }));
    steps
        .add(
            "settings",
            "source-not-connected",
            "Settings, Library source on a first run",
            open,
        )
        .then(at(library_source, |c| c.app.source = None));
    steps
        .add(
            "settings",
            "source-conflict",
            "Settings, Library source with a sync conflict",
            open,
        )
        .then(at(library_source, |c| {
            if let Some(sync) = SyncState::from_env("conflict") {
                c.app.sync = sync;
            }
        }));
    steps
        .add(
            "settings",
            "source-not-found",
            "Settings, Library source with the file not found",
            open,
        )
        .then(at(library_source, |c| {
            c.app.sync = SyncState::NotFound(Missing::File)
        }));
    steps
        .add(
            "settings",
            "source-token-expired",
            "Settings, Library source with the token expired",
            open,
        )
        .then(at(library_source, |c| c.app.sync = SyncState::TokenExpired));
    for (look, name, about) in [
        (
            covers::backfill::Look::Fetching,
            "fetching",
            "while the photos are fetched",
        ),
        (covers::backfill::Look::Paused, "paused", "paused"),
        (
            covers::backfill::Look::Stopped,
            "stopped",
            "after Apple stopped answering",
        ),
        (
            covers::backfill::Look::Sharper,
            "sharper",
            "with sharper photos on offer",
        ),
        (
            covers::backfill::Look::Sharpening,
            "sharpening",
            "while sharper photos are fetched",
        ),
    ] {
        steps
            .add(
                "settings",
                format!("artist-photos-{name}"),
                format!("Library data, the Artist photos row {about}"),
                open,
            )
            .then(move |c| {
                c.app.photos.look = Some(look);
                c.settings(settings::Message::OpenLibraryData);
            })
            // Once the page has said where its sections are.
            .then(|c| c.settings(settings::Message::Data(library_data::Message::Jump(1))));
    }
    steps
        .add(
            "settings",
            "covers-unused",
            "Library data, Your covers: the files no title uses",
            open,
        )
        .then(|c| {
            c.settings(settings::Message::OpenLibraryData);
            c.settings(settings::Message::Covers(your_covers::Message::Review));
        });
    // The online links as the design has them, put in the copy of the
    // library the run is on.
    for (look, name, about) in [
        (
            "settings",
            "library-data-row",
            "Settings, the Library data row",
        ),
        ("page", "library-data", "Library data"),
        (
            "review",
            "link-suggestions",
            "Library data, Review suggestions",
        ),
        ("broken", "link-broken", "Library data, a broken link"),
        (
            "details",
            "link-broken-details",
            "A broken album link, its tracks compared",
        ),
        (
            "show",
            "link-broken-show",
            "A broken show link, its seasons compared",
        ),
        (
            "relinked",
            "links-relinked",
            "Library data, Relinked automatically",
        ),
        (
            "stopped",
            "links-not-suggesting",
            "Library data, Not suggesting",
        ),
        (
            "nudge",
            "links-nudge",
            "Home, the toast about changed online links",
        ),
    ] {
        let start = if look == "nudge" {
            Screen::Library
        } else {
            Screen::Settings
        };
        steps
            .add("settings", name, about, move |c| c.show(start))
            .then(move |c| {
                c.links(look);
                if look == "settings" {
                    c.settings(settings::Message::Jump(library_source));
                }
            })
            // The design's titles have no covers to wait for.
            .moving();
    }
    steps
        .add(
            "settings",
            "discover-off",
            "Settings, Discover switched off (in memory)",
            open,
        )
        .then(at(discover, |c| {
            c.app.shared.settings.enabled = false;
            c.app.shared_changed();
        }));
    steps
        .add(
            "settings",
            "discover-checking",
            "Settings, Discover while a check runs",
            open,
        )
        .then(at(discover, |c| c.app.discover.look_checking(184, 423)))
        .moving();
}

/// The sync row's states in the sidebar, none of which asks GitHub.
fn sync_states(steps: &mut Steps) {
    type State = (&'static str, &'static str, fn() -> Option<SyncState>);
    let states: [State; 9] = [
        ("saving", "saving two changes", || {
            Some(SyncState::Saving { changes: 2 })
        }),
        ("offline", "offline with three changes kept", || {
            Some(SyncState::Offline { kept: 3 })
        }),
        ("failed", "a save that failed, with Retry", || {
            Some(SyncState::Failed { kept: 3 })
        }),
        ("not-found", "the library file not found", || {
            Some(SyncState::NotFound(Missing::File))
        }),
        ("conflict", "a conflict, with its banner", || {
            SyncState::from_env("conflict")
        }),
        ("unreadable", "a file on GitHub that cannot be read", || {
            SyncState::from_env("unreadable")
        }),
        (
            "settings-unreadable",
            "settings.json that cannot be read",
            || SyncState::from_env("settings-unreadable"),
        ),
        ("token-expired", "the token expired", || {
            Some(SyncState::TokenExpired)
        }),
        ("token-expires-soon", "the token about to expire", || {
            Some(SyncState::ExpiresIn(6))
        }),
    ];
    for (name, about, state) in states {
        steps.add("sync", name, format!("The sync row: {about}"), move |c| {
            if let Some(state) = state() {
                c.app.sync = state;
            }
        });
    }
    steps.add(
        "sync",
        "conflict-on-plans",
        "The conflict banner on a plan page",
        |c| {
            if let Some(sync) = SyncState::from_env("conflict") {
                c.app.sync = sync;
            }
            c.show(Screen::Plans);
        },
    );
    steps.add(
        "sync",
        "local",
        "The library kept on this computer, not connected",
        |c| {
            c.app.source = None;
            c.app.kept_locally = true;
        },
    );
}

/// The empty states, on a library with nothing in it (in memory).
fn empty(steps: &mut Steps) {
    steps
        .add("empty", "home", "Home with an empty library", |_| {})
        .empty();
    steps
        .add("empty", "movies", "Movies with none in the library", |c| {
            c.lib(library::Message::ShowType(Some(MediaType::Movies)));
        })
        .empty();
    steps
        .add("empty", "music", "Music with none in the library", |c| {
            c.lib(library::Message::ShowType(Some(MediaType::Music)));
        })
        .empty();
    steps
        .add(
            "empty",
            "coming-soon",
            "Coming soon with an empty library and Discover off",
            |c| {
                c.app.shared.settings.enabled = false;
                c.app.shared_changed();
                c.soon(Slice::Library);
            },
        )
        .empty();
    steps
        .add("empty", "plans", "All plans with no plan yet", |c| {
            c.show(Screen::Plans);
            c.plans(plans::Message::ShowOverview);
        })
        .empty();
    steps
        .add("empty", "all-tags", "All tags with no tag yet", |c| {
            c.lib(library::Message::Toggle(Popup::AllTags));
        })
        .empty();
    steps
        .add(
            "empty",
            "following",
            "The Following window with nothing to follow",
            |c| {
                c.show(Screen::Settings);
                c.following(following::Message::Open(None));
            },
        )
        .empty();
    steps.add(
        "empty",
        "plan-no-items",
        "A new plan with nothing in it yet (made in memory)",
        |c| {
            c.show(Screen::Plans);
            c.plans(plans::Message::NewPlan);
            c.plans(plans::Message::Name("An empty plan".into()));
            c.plans(plans::Message::Year("2031".into()));
            c.plans(plans::Message::Save);
        },
    );
    steps.add(
        "empty",
        "type-filtered-to-nothing",
        "A list filtered until nothing is left, with Reset",
        |c| {
            c.list(MediaType::Anime);
            c.lib(library::Message::PickRating(1));
            c.lib(library::Message::Status(Some(EntryStatus::Dnf)));
        },
    );
}
