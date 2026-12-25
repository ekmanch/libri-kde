//! Timings, not checks: how long the app takes over a scroll, a tick, a
//! keystroke, an edit and a sync check on a real library, to compare a
//! change's before and after. The library file `LIBRI_LIBRARY` names is
//! only read; the files an edit writes go to a folder of their own under
//! `LIBRI_TIMINGS_DIR` (the temp dir without it, where a tmpfs makes the
//! flush to disk free), removed at the end. `LIBRI_TIMINGS_DISCOVER` names
//! a `discover.json` whose rows the Coming soon page is timed with (a copy
//! of it is read); without it the page has the library's rows alone.
//! `LIBRI_TIMINGS_TRACKS` names the cache folder whose `tracks/` hold the
//! albums' track lists, which a search under Songs goes through (they are
//! only read); without it a search finds the rated tracks alone, and the
//! timings that need the covers and photos too are skipped:
//! `timings_at_once` (what a frame waits for beside a scroll, on the
//! library and on one three times as large) and `timings_back_to_home`
//! (Home's tiles, on the graphics card). Those run on a folder of links to
//! that cache's files.
//!
//! ```fish
//! LIBRI_LIBRARY=~/.local/share/libri/library.json LIBRI_TIMINGS_DIR=~/.cache cargo test --release --lib timings -- --ignored --nocapture
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::widget::image::{Allocation, Handle};

use crate::app::{App, Message};
use crate::artwork::Artwork;
use crate::clock::Timestamp;
use crate::connection::{Connection, Target};
use crate::covers::Covers;
use crate::github;
use crate::lookup::Service;
use crate::model::{Library, MediaType, codec};
use crate::music;
use crate::repo::{LibraryRepository, LocalLibraryRepository, Operation};
use crate::screens::library::{self, MusicTab, Scroll, View};
use crate::screens::{Screen, entry};
use crate::sync::{Answer, Base, Engine, Kind};

/// The timings run one after the other, whatever the test threads.
static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The median and the longest of `runs` calls, in milliseconds.
fn timed(runs: usize, mut call: impl FnMut(usize)) -> (f64, f64) {
    let mut times: Vec<Duration> = (0..runs)
        .map(|run| {
            let start = Instant::now();
            call(run);
            start.elapsed()
        })
        .collect();
    times.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    (ms(times[times.len() / 2]), ms(times[times.len() - 1]))
}

fn report(what: &str, (median, longest): (f64, f64)) {
    println!("{what:<44} {median:>8.3} ms   (longest {longest:>8.3})");
}

fn lib(message: library::Message) -> Message {
    Message::Library(message)
}

fn app_with(library: &Library) -> App {
    let mut app = App::new(Screen::Library);
    app.repo.replace(library.clone());
    app.artwork.library_changed();
    // The albums' track lists of `LIBRI_TIMINGS_TRACKS`, which a search
    // on Music's Songs tab goes through.
    if let Some(cache) = std::env::var_os("LIBRI_TIMINGS_TRACKS") {
        let stores = crate::lookup::store::Stores::at(Some(PathBuf::from(cache)));
        for entry in &library.entries {
            let source = entry.source.as_deref().filter(|_| music::is_album(entry));
            if let Some(tracks) = source.and_then(|source| stores.read_tracks(source)) {
                app.artwork.set_tracks(&entry.id, tracks);
            }
        }
    }
    app
}

/// The library's list scrolled to `offset`.
fn scrolled(offset: f32) -> Message {
    lib(library::Message::Scrolled(Scroll {
        offset,
        viewport: 800.0,
        content: 40_000.0,
    }))
}

/// A scroll step, the view and the view with its layout for the list
/// `show` leaves on screen.
fn list(name: &str, library: &Library, show: &[library::Message]) {
    let show: Vec<Message> = show.iter().cloned().map(lib).collect();
    screen(name, library, &show, scrolled);
}

/// `list` for any screen: `show` puts it on screen and `scroll` is the
/// message its list sends when scrolled to an offset.
fn screen(name: &str, library: &Library, show: &[Message], scroll: fn(f32) -> Message) {
    let mut app = app_with(library);
    // The list as measured in the window (`ui::Groups`), which the long
    // lists' sections and folded series go by.
    let _ = app.update(lib(library::Message::GroupsMeasured(crate::ui::Measure {
        tops: Vec::new(),
        height: 0.0,
        viewport: 800.0,
        width: 1100.0,
    })));
    for message in show {
        let _ = app.update(message.clone());
    }
    let scroll = |run: usize| scroll(40.0 * run as f32);
    println!("{name}");
    report(
        "  update, a scroll step",
        timed(60, |run| drop(app.update(scroll(run)))),
    );
    report(
        "  update, a spinner tick",
        timed(60, |_| drop(app.update(Message::Tick))),
    );
    report(
        "  the library's listing, as a view asks",
        timed(30, |_| drop(library::listed(&app, &app.library))),
    );
    if app.library.single() == Some(MediaType::Music) {
        // What Music's tabs make of the listing at every view.
        let listing = library::listed(&app, &app.library);
        let state = &app.library;
        report(
            "  Music's entries in a tab, as a view asks",
            timed(30, |_| {
                drop(state.shown_in_tab(&listing, MusicTab::Artists))
            }),
        );
        let shown = state.shown_in_tab(&listing, MusicTab::Artists);
        let sort = state.music_sorts.get(MusicTab::Artists);
        report(
            "  Music's artists, as a view asks",
            timed(30, |_| drop(crate::music::artists(&shown, sort))),
        );
        let shown = state.shown_in_tab(&listing, MusicTab::Songs);
        report(
            "  Music's songs, made anew",
            timed(30, |_| drop(state.songs(&shown, &app.artwork))),
        );
    }
    report("  view", timed(30, |_| drop(app.view())));
    // As the app does after a message: the interface built again from
    // the new view over the state the widgets kept, which lays it out.
    use iced::advanced::renderer::Headless;
    use iced_test::runtime::user_interface::{Cache, UserInterface};
    let mut renderer =
        iced_test::futures::futures::executor::block_on(<iced::Renderer as Headless>::new(
            crate::theme::font::REGULAR,
            iced::Pixels(14.0),
            Some("tiny-skia"),
        ))
        .expect("a renderer");
    let mut cache = Some(Cache::default());
    let mut build = |app: &App| {
        let ui = UserInterface::build(
            app.view(),
            crate::app::WINDOW_SIZE,
            cache.take().expect("the cache"),
            &mut renderer,
        );
        cache = Some(ui.into_cache());
    };
    let start = Instant::now();
    build(&app);
    let first = start.elapsed().as_secs_f64() * 1000.0;
    report("  view and layout, the first time", (first, first));
    report("  view and layout, again", timed(30, |_| build(&app)));
    // A wheel's steps, each a message and the interface built again.
    report(
        "  a scroll step with its view and layout",
        timed(60, |run| {
            drop(app.update(scroll(60 + run)));
            build(&app);
        }),
    );
    // A scrollbar dragged from the top to the bottom in forty jumps.
    report(
        "  a jump of 1,000 px with its view and layout",
        timed(40, |run| {
            drop(app.update(scroll(25 * run)));
            build(&app);
        }),
    );
    // The first time again, with nothing kept of the widgets but with
    // the renderer that has drawn the screen: what of the first time is
    // the widgets' own (their texts shaped), the rest being what a
    // renderer does once (the icons read).
    report(
        "  view and layout, the widgets new",
        timed(10, |_| {
            let ui = UserInterface::build(
                app.view(),
                crate::app::WINDOW_SIZE,
                Cache::default(),
                &mut renderer,
            );
            drop(ui.into_cache());
        }),
    );
}

/// Typing in the search field over Music's Songs tab: each key is another
/// search, with nothing kept for it.
fn search_keys(library: &Library) {
    let mut app = app_with(library);
    for message in [
        library::Message::ShowType(Some(MediaType::Music)),
        library::Message::MusicTab(MusicTab::Songs),
        library::Message::SetView(View::List),
    ] {
        let _ = app.update(lib(message));
    }
    println!("Music, Songs, the search typed");
    report(
        "  a key, its update and view",
        timed(40, |run| {
            let typed = ["r", "ro", "roc", "rock", "rock "][run % 5];
            drop(app.update(lib(library::Message::Search(typed.into()))));
            drop(app.view());
        }),
    );
}

/// Music's tabs sliding sideways (a side-scroll, or Shift and an arrow):
/// the step to the next tab with the first frame of its slide, where the
/// lists beside the picked one come on, and a frame of the slide, each
/// with its view and layout.
/// `query` is the search the tabs are under, empty for none.
fn tab_slide(name: &str, library: &Library, view: View, query: &str) {
    use iced::advanced::renderer::Headless;
    use iced_test::runtime::user_interface::{Cache, UserInterface};

    let mut app = app_with(library);
    app.speed = crate::animation::Speed::NORMAL;
    for message in [
        library::Message::GroupsMeasured(crate::ui::Measure {
            tops: Vec::new(),
            height: 0.0,
            viewport: 800.0,
            width: 1100.0,
        }),
        library::Message::ShowType(Some(MediaType::Music)),
        library::Message::SetView(view),
        library::Message::Search(query.into()),
    ] {
        let _ = app.update(lib(message));
    }
    // Every tab scrolled a little way down, as after some use.
    for tab in MusicTab::ALL {
        let _ = app.update(lib(library::Message::MusicTab(tab)));
        let _ = app.update(scrolled(2400.0));
    }
    let mut renderer =
        iced_test::futures::futures::executor::block_on(<iced::Renderer as Headless>::new(
            crate::theme::font::REGULAR,
            iced::Pixels(14.0),
            Some("tiny-skia"),
        ))
        .expect("a renderer");
    let mut cache = Some(Cache::default());
    let mut build = |app: &App| {
        let ui = UserInterface::build(
            app.view(),
            crate::app::WINDOW_SIZE,
            cache.take().expect("the cache"),
            &mut renderer,
        );
        cache = Some(ui.into_cache());
    };
    build(&app);
    let step = |app: &mut App, run: usize| {
        let next = MusicTab::ALL[(app.library.music_tab.index() + 1 + run % 2) % 3];
        app.library.tab_slide = None;
        app.library.tab_step = true;
        let _ = app.update(lib(library::Message::MusicTab(next)));
        assert!(app.library.tab_slide.is_some(), "the tabs slide");
    };
    println!("{name}");
    report(
        "  a step to another tab with its first frame",
        timed(12, |run| {
            step(&mut app, run);
            build(&app);
        }),
    );
    step(&mut app, 0);
    report(
        "  a frame of the slide with its view and layout",
        timed(40, |run| {
            if app.library.tab_slide.is_none() {
                step(&mut app, run);
            }
            drop(app.update(Message::Frame(Instant::now())));
            build(&app);
        }),
    );
    // The wheel turned while the tabs slide: the list on show scrolls.
    report(
        "  a scroll step during the slide",
        timed(40, |run| {
            if app.library.tab_slide.is_none() {
                step(&mut app, run);
            }
            drop(app.update(scrolled(2400.0 + 40.0 * (1 + run % 5) as f32)));
            build(&app);
        }),
    );
}

/// The rows of the Coming soon page that are built, and of them the ones
/// in the list's view.
struct SoonRows {
    ids: Vec<iced::advanced::widget::Id>,
    offset: f32,
    view: Option<(f32, f32)>,
    rows: Vec<(f32, f32)>,
}

impl iced::advanced::widget::Operation for SoonRows {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&iced::advanced::widget::Id>,
        bounds: iced::Rectangle,
        content_bounds: iced::Rectangle,
        _translation: iced::Vector,
        _state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        if id == Some(&iced::advanced::widget::Id::new(library::LIST_ID)) {
            self.view = Some((content_bounds.y + self.offset, bounds.height));
        }
    }

    fn container(&mut self, id: Option<&iced::advanced::widget::Id>, bounds: iced::Rectangle) {
        if id.is_some_and(|id| self.ids.contains(id)) {
            self.rows.push((bounds.y, bounds.height));
        }
    }
}

/// The Coming soon page in `view` on `slice`: scrolled up and down (a
/// wheel's step, a scrollbar's jump), and moved sideways between its
/// slices (a step with the first frame of its slide, a frame of the
/// slide, and a click on the segment two over, which swaps at once), each
/// with its view and layout; and how many of its rows are built against
/// how many are in view.
fn soon(library: &Library, discover: &crate::discover::State, view: View, slice: library::Slice) {
    use iced::advanced::renderer::Headless;
    use iced_test::runtime::user_interface::{Cache, UserInterface};

    let mut app = app_with(library);
    app.discover = discover.clone();
    app.speed = crate::animation::Speed::NORMAL;
    for message in [
        library::Message::GroupsMeasured(crate::ui::Measure {
            tops: Vec::new(),
            height: 0.0,
            viewport: 800.0,
            width: 1100.0,
        }),
        library::Message::ShowSoon,
        library::Message::SetView(view),
        library::Message::SoonSlice(slice),
    ] {
        let _ = app.update(lib(message));
    }
    let mut renderer =
        iced_test::futures::futures::executor::block_on(<iced::Renderer as Headless>::new(
            crate::theme::font::REGULAR,
            iced::Pixels(14.0),
            Some("tiny-skia"),
        ))
        .expect("a renderer");
    let mut cache = Some(Cache::default());
    // The view built and laid out; with `count`, the rows built and the
    // ones of them in the list's view.
    let mut build = |app: &App, count: bool| -> (usize, usize) {
        let mut ui = UserInterface::build(
            app.view(),
            crate::app::WINDOW_SIZE,
            cache.take().expect("the cache"),
            &mut renderer,
        );
        let mut counted = (0, 0);
        if count {
            let lists = library::soon::Lists::of(app);
            let mut rows = SoonRows {
                ids: lists
                    .pool(library::Slice::All)
                    .iter()
                    .chain(&lists.hidden)
                    .map(|row| library::soon::row_key(&row.key()).into())
                    .collect(),
                offset: app.library.scroll.offset,
                view: None,
                rows: Vec::new(),
            };
            ui.operate(&renderer, &mut rows);
            let (top, height) = rows.view.unwrap_or((0.0, 0.0));
            let seen = rows
                .rows
                .iter()
                .filter(|(y, h)| y + h > top && *y < top + height)
                .count();
            counted = (rows.rows.len(), seen);
        }
        cache = Some(ui.into_cache());
        counted
    };
    let rows = {
        let lists = library::soon::Lists::of(&app);
        lists.count(slice, &Default::default())
    };
    println!("Coming soon, {}, {view:?}: {rows} rows", slice.label());
    report(
        "  the page's lists, as a view asks",
        timed(30, |_| drop(library::soon::Lists::of(&app))),
    );
    report(
        "  update, a scroll step",
        timed(60, |run| drop(app.update(scrolled(40.0 * run as f32)))),
    );
    drop(app.update(scrolled(0.0)));
    report("  view", timed(30, |_| drop(app.view())));
    let start = Instant::now();
    let _ = build(&app, false);
    let first = start.elapsed().as_secs_f64() * 1000.0;
    report("  view and layout, the first time", (first, first));
    report(
        "  view and layout, again",
        timed(30, |_| {
            let _ = build(&app, false);
        }),
    );
    // Up and down.
    report(
        "  down: a scroll step, view and layout",
        timed(60, |run| {
            drop(app.update(scrolled(40.0 * run as f32)));
            let _ = build(&app, false);
        }),
    );
    report(
        "  down: a jump of 1,000 px, view and layout",
        timed(40, |run| {
            drop(app.update(scrolled(1000.0 * (run % 8) as f32)));
            let _ = build(&app, false);
        }),
    );
    for offset in [0.0, 1200.0] {
        drop(app.update(scrolled(offset)));
        let (built, seen) = build(&app, true);
        println!("  at {offset:>5} px: {built} rows built, {seen} in view");
    }
    // Sideways.
    let step = |app: &mut App, by: isize| {
        app.library.slide = None;
        let _ = app.update(lib(library::Message::SoonStep(by)));
        assert!(app.library.slide.is_some(), "the slices slide");
    };
    report(
        "  sideways: a step, its first frame",
        timed(12, |run| {
            step(&mut app, if run % 2 == 0 { 1 } else { -1 });
            let _ = build(&app, false);
        }),
    );
    step(&mut app, 1);
    let (built, seen) = build(&app, true);
    println!("  while sliding: {built} rows built in the two lists, {seen} in view");
    report(
        "  sideways: a frame of the slide",
        timed(40, |run| {
            if app.library.slide.is_none() {
                step(&mut app, if run % 2 == 0 { 1 } else { -1 });
            }
            drop(app.update(Message::Frame(Instant::now())));
            let _ = build(&app, false);
        }),
    );
    // The wheel turned while the slices slide: the list on show scrolls.
    report(
        "  sideways: a scroll step during the slide",
        timed(40, |run| {
            if app.library.slide.is_none() {
                step(&mut app, if run % 2 == 0 { 1 } else { -1 });
            }
            drop(app.update(scrolled(40.0 * (1 + run % 5) as f32)));
            let _ = build(&app, false);
        }),
    );
    report(
        "  sideways: a click two slices over",
        timed(12, |_| {
            let over = app.library.slice.step(2);
            drop(app.update(lib(library::Message::SoonSlice(over))));
            assert!(app.library.slide.is_none(), "a click swaps at once");
            let _ = build(&app, false);
        }),
    );
}

/// A folder of its own under `LIBRI_TIMINGS_DIR`, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let root = std::env::var_os("LIBRI_TIMINGS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = root.join(format!("libri-timings-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the timings folder");
        Folder(dir)
    }

    /// The cache folder `cache` as the app reads it, and the owner's
    /// covers beside the library: the pictures and the track lists under
    /// second names (hard links), the records copied, so nothing done
    /// here reaches the app's own files.
    fn of_cache(cache: &Path, library: &Path) -> Folder {
        let folder = Folder::new("cache");
        let link = |from: PathBuf, to: PathBuf| {
            let Ok(entries) = std::fs::read_dir(&from) else {
                return;
            };
            std::fs::create_dir_all(&to).expect("a folder of the cache");
            for file in entries.flatten().filter(|f| f.path().is_file()) {
                let to = to.join(file.file_name());
                std::fs::hard_link(file.path(), &to)
                    .or_else(|_| std::fs::copy(file.path(), &to).map(|_| ()))
                    .expect("a file of the cache");
            }
        };
        for name in ["images", "tracks", "artists"] {
            link(cache.join(name), folder.0.join(name));
        }
        for name in ["artwork.json", "covers.json"] {
            let _ = std::fs::copy(cache.join(name), folder.0.join(name));
        }
        if let Some(beside) = library.parent() {
            for media in std::fs::read_dir(beside.join("covers"))
                .into_iter()
                .flatten()
                .flatten()
            {
                let to = folder.0.join("covers").join(media.file_name());
                link(media.path(), to);
            }
        }
        folder
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The app on `library` with the covers, photos and track lists of
/// `cache`. Its lookups have no provider, and what they come to is
/// dropped with the tasks, so nothing is asked of anyone.
fn app_on(library: &Library, cache: &Folder) -> App {
    let mut app = App::new(Screen::Library);
    app.repo.replace(library.clone());
    app.lookups = Arc::new(Service::with(Vec::new(), false));
    app.artwork = Artwork::at(Some(cache.0.clone()));
    app.covers = Covers::at(Some(cache.0.join("covers")), Some(&cache.0));
    app.today = Timestamp::now().local_date();
    app.refresh_follows();
    app
}

/// `library` with every entry `times` over, the copies by makers of
/// their own: how the app takes a library that has grown.
fn grown(library: &Library, times: usize) -> Library {
    let mut grown = library.clone();
    for n in 1..times {
        grown.entries.extend(library.entries.iter().map(|entry| {
            let mut entry = entry.clone();
            entry.id = format!("{}-{n}", entry.id);
            entry.title = format!("{} {n}", entry.title);
            entry.creator = entry.creator.map(|creator| format!("{creator} {n}"));
            entry
        }));
    }
    grown
}

/// What the app does beside a scroll that a frame has to wait for: the
/// daily check's changes with the files they write, the phone's change
/// coming in, the first search under Songs, and the artists.
fn at_once(library: &Library, cache: &Folder) {
    println!("== {} entries", library.entries.len());
    let text = codec::encode(library);
    let sha = github::blob_sha(text.as_bytes());
    let base = || Base {
        target: target().key(),
        etag: Some(format!("\"{sha}\"")),
        remote_sha: sha.clone(),
        canonical_sha: sha.clone(),
        commit_sha: None,
        last_synced: None,
        last_checked: None,
    };

    let files = Folder::new("files");
    let open = LocalLibraryRepository::open(files.0.join("library.json"), &text);
    let mut app = app_on(library, cache);
    app.repo = Box::new(open.expect("a copy"));
    let mut engine = Engine::open(Some(&files.0), target());
    engine.set_base(base());
    app.engine = Some(engine);
    app.connection = Some(Connection::new(target()));
    crate::storage::tests::IN_BACKGROUND.store(true, std::sync::atomic::Ordering::Relaxed);
    for changes in [1, 10] {
        report(
            &format!("a daily check that found {changes} changes"),
            timed(12, |run| {
                let entries = library.entries.iter().take(changes);
                app.check_found(crate::discover::FoundChanges {
                    operations: entries
                        .map(|entry| Operation::SetRating {
                            id: entry.id.clone(),
                            rating: Some(1 + (run % 9) as u8),
                        })
                        .collect(),
                    ..Default::default()
                });
            }),
        );
    }
    crate::storage::settle();
    crate::storage::tests::IN_BACKGROUND.store(false, std::sync::atomic::Ordering::Relaxed);

    let mut app = app_on(library, cache);
    let mut remote = library.clone();
    remote.entries[0].rating = Some(3);
    let changed = codec::encode(&remote).into_bytes();
    report(
        "a sync, the phone's change comes in",
        timed(8, |_| {
            let mut engine = Engine::open(None, target());
            engine.set_base(base());
            let _ = engine.begin(Kind::Sync);
            let raw = github::RawFile::new(changed.clone(), Some("\"changed\"".into()));
            let answer = Answer::Raw(Ok(Some(raw)));
            let came = engine.answer_as(answer, app.repo.library(), &sha).library;
            app.repo.replace(came.expect("the phone's change"));
            app.artwork.library_changed();
            app.refresh_follows();
            drop(app.view());
        }),
    );

    let music = |app: &mut App, tab: MusicTab, view: View| {
        for message in [
            library::Message::ShowType(Some(MediaType::Music)),
            library::Message::MusicTab(tab),
            library::Message::SetView(view),
            library::Message::GroupsMeasured(crate::ui::Measure {
                tops: Vec::new(),
                height: 0.0,
                viewport: 800.0,
                width: 1100.0,
            }),
        ] {
            let _ = app.update(lib(message));
        }
    };
    let search = |app: &mut App| {
        drop(app.update(lib(library::Message::Search("rock".into()))));
    };
    let mut apps: Vec<App> = (0..6)
        .map(|_| {
            let mut app = app_on(library, cache);
            music(&mut app, MusicTab::Songs, View::Grid);
            app
        })
        .collect();
    report(
        "the first search under Songs, its update",
        timed(6, |run| search(&mut apps[run])),
    );
    let mut read = Vec::new();
    report(
        "  the lists read, in the background",
        timed(6, |run| read.push(apps[run].artwork.read_stored())),
    );
    report(
        "  the lists taken in, their update",
        timed(6, |run| {
            let read = Message::Lookup(read[run].clone());
            drop(apps[run].update(read));
        }),
    );
    drop(apps);

    report(
        "the artists left for a photo (every 5 s)",
        timed(10, |_| {
            let (today, tried) = (app.today, Default::default());
            let library = app.repo.library();
            drop(crate::covers::backfill::todo(
                library,
                &app.covers,
                today,
                &tried,
                false,
            ));
        }),
    );
    for (name, view) in [("grid", View::Grid), ("list", View::List)] {
        music(&mut app, MusicTab::Artists, view);
        report(
            &format!("Music, artists, {name}: a scroll step and its view"),
            timed(60, |run| {
                drop(app.update(scrolled(40.0 * run as f32)));
                drop(app.view());
            }),
        );
    }
}

#[test]
#[ignore = "times the app on a library file; run with --ignored --nocapture"]
fn timings_at_once() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let Some((library, cache)) = library_and_cache() else {
        return;
    };
    for times in [1, 3] {
        at_once(&grown(&library, times), &cache);
    }
}

/// The library of `LIBRI_LIBRARY` and a copy of the cache folder
/// `LIBRI_TIMINGS_TRACKS` names.
fn library_and_cache() -> Option<(Library, Folder)> {
    let (Ok(path), Some(cache)) = (
        std::env::var("LIBRI_LIBRARY"),
        std::env::var_os("LIBRI_TIMINGS_TRACKS"),
    ) else {
        println!("LIBRI_LIBRARY or LIBRI_TIMINGS_TRACKS is not set, skipped");
        return None;
    };
    let text = std::fs::read_to_string(&path).expect("the library file");
    let library = codec::decode(&text).expect("a library");
    let cache = Folder::of_cache(Path::new(&cache), Path::new(&path));
    Some((library, cache))
}

/// The window as the app has it on the graphics card, at the size of the
/// owner's screen, without a compositor: frames are drawn offscreen, and
/// the pictures are decoded, kept and let go as in the app.
struct Screened {
    renderer: iced::Renderer,
    cache: Option<iced_test::runtime::user_interface::Cache>,
    held: HashMap<iced::advanced::image::Id, Allocation>,
    came: std::sync::mpsc::Receiver<Allocation>,
    comes: std::sync::mpsc::Sender<Allocation>,
}

impl Screened {
    const SIZE: iced::Size = iced::Size::new(1920.0, 1080.0);
    const SCALE: f32 = 2.0;

    fn new() -> Option<Screened> {
        use iced::advanced::renderer::Headless;
        let renderer =
            iced_test::futures::futures::executor::block_on(<iced::Renderer as Headless>::new(
                crate::theme::font::REGULAR,
                iced::Pixels(14.0),
                Some("wgpu"),
            ))?;
        let (comes, came) = std::sync::mpsc::channel();
        Some(Screened {
            renderer,
            cache: Some(Default::default()),
            held: HashMap::new(),
            came,
            comes,
        })
    }

    /// The view laid out and drawn; with `present` the frame is made,
    /// after which the renderer lets go of the pictures not in it.
    fn draw(&mut self, app: &App, present: bool) {
        use iced::advanced::renderer::Headless;
        let theme = app.tokens().iced_theme();
        let mut ui = iced_test::runtime::user_interface::UserInterface::build(
            app.view(),
            Screened::SIZE,
            self.cache.take().expect("the cache"),
            &mut self.renderer,
        );
        ui.draw(
            &mut self.renderer,
            &theme,
            &iced::advanced::renderer::Style {
                text_color: iced::Color::WHITE,
            },
            iced::mouse::Cursor::Unavailable,
        );
        self.cache = Some(ui.into_cache());
        if present {
            let size = iced::Size::new(
                (Screened::SIZE.width * Screened::SCALE) as u32,
                (Screened::SIZE.height * Screened::SCALE) as u32,
            );
            let color = iced::Color::BLACK;
            drop(self.renderer.screenshot(size, Screened::SCALE, color));
        }
    }

    /// Keeps what the app keeps decoded (`App::keep_pictures`).
    fn keep(&mut self, app: &App) {
        use iced::advanced::Renderer;
        let (on_show, beside) = crate::screens::kept(app, true, &[]);
        let home = app.kept.home.iter().cloned();
        let wanted: Vec<Handle> = on_show.into_iter().chain(beside).chain(home).collect();
        let ids: std::collections::HashSet<_> = wanted.iter().map(Handle::id).collect();
        self.held.retain(|id, _| ids.contains(id));
        for handle in &wanted {
            if !self.held.contains_key(&handle.id()) {
                let comes = self.comes.clone();
                self.renderer.allocate_image(handle, move |result| {
                    if let Ok(allocation) = result {
                        let _ = comes.send(allocation);
                    }
                });
            }
        }
        self.take();
    }

    fn take(&mut self) {
        for allocation in self.came.try_iter() {
            self.held.insert(allocation.handle().id(), allocation);
        }
    }

    /// How many of `handles` the renderer has ready to draw.
    fn ready(&self, handles: &[Handle]) -> usize {
        use iced::advanced::image::Renderer;
        let ready = |handle: &&Handle| self.renderer.measure_image(handle).is_some();
        handles.iter().filter(ready).count()
    }

    /// Frames until the pictures on show and the kept ones are here.
    fn settle(&mut self, app: &App) {
        let shown = covers_of(app);
        for _ in 0..200 {
            self.draw(app, true);
            self.take();
            if self.ready(&shown) == shown.len() {
                break;
            }
        }
        // And a few more, which let go of the ones of the page before.
        for _ in 0..12 {
            self.draw(app, true);
            self.take();
        }
    }

    /// The memory of `handles`, decoded, in MB.
    fn size_of(&self, handles: &[Handle]) -> f64 {
        use iced::advanced::image::Renderer;
        let sizes = handles
            .iter()
            .filter_map(|h| self.renderer.measure_image(h));
        sizes
            .map(|size| f64::from(size.width) * f64::from(size.height) * 4.0)
            .sum::<f64>()
            / 1e6
    }

    /// The memory of the kept pictures, decoded, in MB.
    fn megabytes(&self) -> f64 {
        let bytes = |a: &Allocation| f64::from(a.size().width) * f64::from(a.size().height) * 4.0;
        self.held.values().map(bytes).sum::<f64>() / 1e6
    }
}

/// The covers the screen on show draws, each once.
fn covers_of(app: &App) -> Vec<Handle> {
    let wants = crate::screens::wanted(app);
    let library = app.repo.library();
    let entries = wants.covers.iter().filter_map(|id| library.entry(id));
    let mut seen = std::collections::HashSet::new();
    entries
        .filter_map(|entry| app.artwork.cover(entry))
        .filter(|handle| seen.insert(handle.id()))
        .collect()
}

/// Coming back to Home from another page: how long its tiles stay empty
/// while their covers are decoded, and what is kept decoded meanwhile.
#[test]
#[ignore = "times the app on the graphics card; run with --ignored --nocapture"]
fn timings_back_to_home() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let Some((library, cache)) = library_and_cache() else {
        return;
    };
    let mut app = app_on(&library, &cache);
    app.window = Screened::SIZE;
    app.scale = Screened::SCALE;
    let Some(mut window) = Screened::new() else {
        println!("no graphics card, skipped");
        return;
    };
    let home = || lib(library::Message::ShowType(None));
    let _ = app.update(home());
    window.keep(&app);
    window.settle(&app);
    let covers = covers_of(&app);
    let (count, size) = (covers.len(), window.size_of(&covers));
    println!("Home shows {count} covers, {size:.0} MB decoded");
    let plan = library.plans.first().expect("a plan").id.clone();
    let show = |media| lib(library::Message::ShowType(Some(media)));
    for (name, page) in [
        ("Movies", vec![show(MediaType::Movies)]),
        ("Music", vec![show(MediaType::Music)]),
        ("Coming soon", vec![lib(library::Message::ShowSoon)]),
        (
            "a plan",
            vec![
                Message::Show(Screen::Plans),
                Message::Plans(crate::screens::plans::Message::ShowPlan(plan)),
                Message::Plans(crate::screens::plans::Message::SetCovers(true)),
            ],
        ),
        ("Settings", vec![Message::Show(Screen::Settings)]),
    ] {
        let (mut first, mut half, mut last) = (Vec::new(), Vec::new(), Vec::new());
        let mut empty = 0;
        let (mut kept, mut memory) = (0, 0.0);
        for run in 0..7 {
            // The page, scrolled a way down: the renderer lets go of
            // pictures only when others come.
            for message in &page {
                let _ = app.update(message.clone());
            }
            window.keep(&app);
            window.settle(&app);
            for step in 1..=3 {
                if app.screen == Screen::Library {
                    let _ = app.update(scrolled((run * 3 + step) as f32 * 900.0));
                    window.keep(&app);
                    window.settle(&app);
                }
            }
            (kept, memory) = (window.held.len(), window.megabytes());
            let start = Instant::now();
            if app.screen != Screen::Library {
                let _ = app.update(Message::Show(Screen::Library));
            }
            let _ = app.update(home());
            window.keep(&app);
            window.draw(&app, false);
            let ms = || start.elapsed().as_secs_f64() * 1000.0;
            first.push(ms());
            let shown = covers_of(&app);
            empty = empty.max(shown.len() - window.ready(&shown));
            let mut halfway = None;
            loop {
                let ready = window.ready(&shown);
                if ready * 2 >= shown.len() {
                    halfway.get_or_insert_with(ms);
                }
                if ready == shown.len() || start.elapsed() > Duration::from_secs(5) {
                    break;
                }
                std::thread::sleep(Duration::from_micros(200));
            }
            half.push(halfway.unwrap_or_default());
            last.push(ms());
            window.settle(&app);
        }
        let median = |times: &mut Vec<f64>| {
            times.sort_by(f64::total_cmp);
            (times[times.len() / 2], times[times.len() - 1])
        };
        println!("Back from {name}: up to {empty} covers missing in the first frame");
        report("  the first frame laid out and drawn", median(&mut first));
        report("  half of the covers there after", median(&mut half));
        report("  every cover there after", median(&mut last));
        println!("  kept decoded on {name}: {kept} pictures, {memory:.0} MB");
    }
}

fn target() -> Target {
    Target {
        repository: "ekmanch/libri-scratch".into(),
        file: "library.json".into(),
        branch: "main".into(),
    }
}

#[test]
#[ignore = "times the app on a library file; run with --ignored --nocapture"]
fn timings() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(path) = std::env::var("LIBRI_LIBRARY") else {
        println!("LIBRI_LIBRARY is not set, skipped");
        return;
    };
    let text = std::fs::read_to_string(&path).expect("the library file");
    let library = codec::decode(&text).expect("a library");
    println!("{} entries, {} bytes", library.entries.len(), text.len());

    let show = |media| library::Message::ShowType(Some(media));
    list("Movies, grid", &library, &[show(MediaType::Movies)]);
    list(
        "Movies, list",
        &library,
        &[
            show(MediaType::Movies),
            library::Message::SetView(View::List),
        ],
    );
    list(
        "Movies, text",
        &library,
        &[
            show(MediaType::Movies),
            library::Message::SetView(View::Text),
        ],
    );
    list(
        "Movies and games, list",
        &library,
        &[
            show(MediaType::Movies),
            library::Message::ToggleType(MediaType::Games),
            library::Message::SetView(View::List),
        ],
    );
    list(
        "Music, artists",
        &library,
        &[
            show(MediaType::Music),
            library::Message::MusicTab(MusicTab::Artists),
        ],
    );
    list(
        "Music, albums",
        &library,
        &[
            show(MediaType::Music),
            library::Message::MusicTab(MusicTab::Albums),
        ],
    );
    list(
        "Music, songs",
        &library,
        &[
            show(MediaType::Music),
            library::Message::MusicTab(MusicTab::Songs),
        ],
    );
    for (name, view) in [
        ("grid", View::Grid),
        ("list", View::List),
        ("text", View::Text),
    ] {
        list(
            &format!("Music, artists, {name}"),
            &library,
            &[
                show(MediaType::Music),
                library::Message::MusicTab(MusicTab::Artists),
                library::Message::SetView(view),
            ],
        );
        tab_slide(
            &format!("Music, the tabs sliding, {name}"),
            &library,
            view,
            "",
        );
    }
    // The same under a search, which is worked out from every entry and
    // every album's tracks.
    let search = |query: &str| library::Message::Search(query.into());
    for (name, view) in [("grid", View::Grid), ("list", View::List)] {
        for tab in MusicTab::ALL {
            list(
                &format!("Music, {tab:?} searched for rock, {name}"),
                &library,
                &[
                    show(MediaType::Music),
                    library::Message::MusicTab(tab),
                    library::Message::SetView(view),
                    search("rock"),
                ],
            );
        }
        tab_slide(
            &format!("Music searched for rock, the tabs sliding, {name}"),
            &library,
            view,
            "rock",
        );
    }
    // Words nearly every album's tracks hold, so a long list of songs.
    list(
        "Music, Songs searched for the, list",
        &library,
        &[
            show(MediaType::Music),
            library::Message::MusicTab(MusicTab::Songs),
            library::Message::SetView(View::List),
            search("the"),
        ],
    );
    search_keys(&library);
    // Once a session: the first search under Songs reads every album's
    // list the cache holds (`Artwork::refresh`).
    if let Some(cache) = std::env::var_os("LIBRI_TIMINGS_TRACKS") {
        let stores = crate::lookup::store::Stores::at(Some(PathBuf::from(cache)));
        let albums = library.entries.iter().filter(|e| music::is_album(e));
        let sources: Vec<&str> = albums.filter_map(|e| e.source.as_deref()).collect();
        report(
            "  the lists read, at the first search",
            timed(10, |_| {
                for source in &sources {
                    let _ = stores.read_track_list(source);
                }
            }),
        );
    }
    list(
        "Movies searched for the, grid",
        &library,
        &[show(MediaType::Movies), search("the")],
    );
    list(
        "All searched for rock, list",
        &library,
        &[
            library::Message::ShowType(None),
            library::Message::SetView(View::List),
            search("rock"),
        ],
    );
    list(
        "Home",
        &library,
        &[
            library::Message::ShowType(None),
            library::Message::SetView(View::List),
        ],
    );

    list("Coming soon", &library, &[library::Message::ShowSoon]);
    // The Discover rows of `LIBRI_TIMINGS_DISCOVER` (a `discover.json`,
    // only read: a copy of it is what the page is given).
    let discover = std::env::var_os("LIBRI_TIMINGS_DISCOVER")
        .map(|file| {
            let root = std::env::var_os("LIBRI_TIMINGS_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            let dir = root.join(format!("libri-timings-discover-{}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("the discover folder");
            std::fs::copy(file, dir.join("discover.json")).expect("a copy of discover.json");
            let state = crate::discover::State::at(Some(&dir));
            std::fs::remove_dir_all(&dir).expect("the discover folder removed");
            state
        })
        .unwrap_or_default();
    for view in [View::Text, View::List, View::Grid] {
        for slice in [library::Slice::Library, library::Slice::All] {
            soon(&library, &discover, view, slice);
        }
    }
    screen(
        "Plans",
        &library,
        &[Message::Show(Screen::Plans)],
        |offset| Message::Plans(crate::screens::plans::Message::Scrolled(offset)),
    );

    // A keystroke in Edit's title field.
    let first = library.entries.first().expect("an entry").id.clone();
    let mut app = app_with(&library);
    let _ = app.update(Message::Entry(entry::Message::Edit(first.clone())));
    println!("Edit dialog");
    report(
        "  update, a key in the title field",
        timed(60, |run| {
            drop(app.update(Message::Entry(entry::Message::Title(format!(
                "Title {run}"
            )))))
        }),
    );

    // An edit with the files it writes, and a sync check that finds
    // nothing changed.
    let root = std::env::var_os("LIBRI_TIMINGS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = root.join(format!("libri-timings-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the timings folder");
    // The files are written as in the app, on their own thread.
    crate::storage::tests::IN_BACKGROUND.store(true, std::sync::atomic::Ordering::Relaxed);
    let repo = LocalLibraryRepository::open(dir.join("library.json"), &text).expect("a copy");
    let mut app = App::new(Screen::Library);
    let sha = github::blob_sha(codec::encode(repo.library()).as_bytes());
    app.repo = Box::new(repo);
    let mut engine = Engine::open(Some(&dir), target());
    engine.set_base(Base {
        target: target().key(),
        etag: Some(format!("\"{sha}\"")),
        remote_sha: sha.clone(),
        canonical_sha: sha,
        commit_sha: None,
        last_synced: None,
        last_checked: None,
    });
    app.engine = Some(engine);
    app.connection = Some(Connection::new(target()));
    println!("With the files in {}", dir.display());
    report(
        "  a sync check, nothing changed",
        timed(20, |_| {
            let engine = app.engine.as_mut().expect("the engine");
            let _ = engine.begin(Kind::Sync);
            let sha = app.repo.canonical_sha();
            let _ = engine.answer_as(Answer::Raw(Ok(None)), app.repo.library(), &sha);
        }),
    );
    report(
        "  an edit (a rating)",
        timed(20, |run| {
            app.apply(Operation::SetRating {
                id: first.clone(),
                rating: Some(1 + (run % 9) as u8),
            })
        }),
    );
    let start = Instant::now();
    crate::storage::settle();
    let settled = start.elapsed().as_secs_f64() * 1000.0;
    report("  the files still to write after them", (settled, settled));
    crate::storage::tests::IN_BACKGROUND.store(false, std::sync::atomic::Ordering::Relaxed);
    let _ = std::fs::remove_dir_all(&dir);
}
