//! Renders every screen headless, in Graphite, Light and Glass at the
//! default window size, to `screenshots/` (git-ignored), to compare with
//! the mockup. Glass comes out see-through, on nothing; the desktop
//! behind it is KWin's. Skipped by a plain `cargo test`; run it with:
//!
//! ```fish
//! cargo test --test screenshots -- --ignored
//! ```
//!
//! `LIBRI_SHOT=settings` renders only the captures whose name contains
//! it, `LIBRI_SHOT_THEME=charcoal,mocha` other themes than the three, and
//! `LIBRI_SHOT_FLAT=1` the flat style.

use std::path::PathBuf;

use libri::app::{self, App, Message};
use libri::browse::Sort;
use libri::follows::Kind;
use libri::lookup::LookupState;
use libri::model::{Date, EntryKind, EntryStatus, MediaType, Released, Season, TagCategory};
use libri::repo::Operation;
use libri::screens::library::{self, DetailsPop, Page, SeasonMenu, View};
use libri::screens::notice::{self, Notice};
use libri::screens::setup::{self, Step, Which};
use libri::screens::{Screen, entry, following, plans};
use libri::settings::{Missing, SyncState, ThemeChoice};
use libri::tags::PickerMessage;
use libri::theme::Theme;

/// A capture: its file name and how it differs from the screen's start.
/// The captures are drawn on the GPU, as the app is, where the other
/// tests use the software renderer (`.cargo/config.toml`). The first
/// renderer is started here, by one thread alone: two capture tests
/// starting Vulkan at once can crash in its loader.
fn on_the_gpu() {
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        // SAFETY: the capture tests call this before anything else, and
        // `Once` lets no other of them run until it is done; nothing else
        // in the process reads or writes the environment meanwhile.
        unsafe { std::env::set_var("ICED_TEST_BACKEND", "wgpu") };
        let first: iced_test::Simulator<'_, ()> = iced_test::simulator(iced::widget::space());
        drop(first);
    });
}

type Variant = (&'static str, fn(&mut App));

fn nothing(_: &mut App) {}

/// Deletes every plan, so Home has no active one.
fn no_plans(app: &mut App) {
    let ids: Vec<String> = (app.repo.library().plans.iter().map(|p| p.id.clone())).collect();
    for id in ids {
        app.apply(libri::repo::Operation::DeletePlan { id });
    }
}

fn setup_at(step: Step) -> impl Fn(&mut App) {
    move |app| app.setup = setup::State::at(step, app.source.as_ref())
}

/// The movie list with Million Dollar Baby, whose #clint-eastwood is a
/// director and an actor.
fn movies(app: &mut App) {
    let _ = app.update(Message::Library(library::Message::ShowType(Some(
        MediaType::Movies,
    ))));
    let _ = app.update(Message::Library(library::Message::SetView(View::List)));
}

const BABY: &str = "movies/million-dollar-baby-2004";

/// Edit Million Dollar Baby with the form's tag picker open.
fn edit_baby_tags(app: &mut App) {
    movies(app);
    let _ = app.update(Message::Entry(entry::Message::Edit(BABY.into())));
    let _ = app.update(Message::Entry(entry::Message::OpenPicker));
}

/// Million Dollar Baby selected with the details pane's "+ Tag" picker
/// open.
fn details_baby_tags(app: &mut App) {
    movies(app);
    select(app, BABY);
    let _ = app.update(Message::Entry(entry::Message::EditTags(BABY.into())));
}

/// Three composers filed under Composers as Kind of Blue's only tags,
/// so the optional group is there, and the one open in the album's picker.
fn composers(app: &mut App) {
    let album = app.repo.library().entry(KIND_OF_BLUE).unwrap().clone();
    let mut tags = Vec::new();
    for tag in ["beethoven", "mozart", "saint-saëns"] {
        app.apply(libri::repo::Operation::CreateTag {
            name: tag.to_owned(),
            categories: vec![TagCategory::Composers],
        });
        tags.push(tag.to_owned());
    }
    app.apply(libri::repo::Operation::SetTags {
        id: album.id.clone(),
        tags,
        tag_categories: None,
    });
}

/// Edit Kind of Blue with the form's tag picker open.
fn edit_album_tags(app: &mut App) {
    let _ = app.update(Message::Library(library::Message::ShowType(Some(
        MediaType::Music,
    ))));
    let _ = app.update(Message::Entry(entry::Message::Edit(KIND_OF_BLUE.into())));
    let _ = app.update(Message::Entry(entry::Message::OpenPicker));
}

fn picker(app: &mut App, message: PickerMessage) {
    let _ = app.update(Message::Entry(entry::Message::Picker(message)));
}

const SEVERANCE: &str = "shows/severance-2022";
const FRIEREN: &str = "anime/frieren-beyond-journeys-end-2023";
const STRANGER: &str = "shows/stranger-things-2016";
const BERSERK_43: &str = "books/berserk-vol-43-2025";
const DIRT: &str = "music/dirt-alice-in-chains";
const FELLOWSHIP: &str = "movies/the-lord-of-the-rings-the-fellowship-of-the-ring-2001";

const DRACULA: &str = "books/dracula-1897";
const STEELBOOK: &str = "movies/million-dollar-baby-2004.steelbook.jpg";

/// A picture for the cover captures, as PNG: a diagonal blend of two
/// colors with a lighter band across it, so a crop and a blur show.
fn picture(width: u32, height: u32, from: [u8; 3], to: [u8; 3]) -> Vec<u8> {
    let image = image::RgbImage::from_fn(width, height, |x, y| {
        let t = (x as f32 / width as f32 + y as f32 / height as f32) / 2.0;
        let band = if (y as f32 / height as f32 - 0.45).abs() < 0.08 {
            40.0
        } else {
            0.0
        };
        let mix = |a: u8, b: u8| (f32::from(a) * (1.0 - t) + f32::from(b) * t + band).min(255.0);
        image::Rgb([
            mix(from[0], to[0]) as u8,
            mix(from[1], to[1]) as u8,
            mix(from[2], to[2]) as u8,
        ])
    });
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image)
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

/// The owner's covers as real files in a folder of their own, so the
/// captures draw them: a steelbook cover for Million Dollar Baby, one for
/// Dracula, and a few files in Movies named after no title.
fn own_covers(app: &mut App) {
    let dir = std::env::temp_dir().join(format!("libri-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.covers = libri::covers::Covers::at(Some(dir.join("covers")), None);
    // The path, the size, and the two colors of the blend.
    type Demo = (&'static str, (u32, u32), [u8; 3], [u8; 3]);
    let files: [Demo; 6] = [
        (STEELBOOK, (600, 900), [150, 40, 30], [30, 20, 40]),
        (
            "books/dracula-1897.first-edition.jpg",
            (600, 900),
            [90, 20, 20],
            [20, 10, 10],
        ),
        (
            "movies/old-poster.png",
            (600, 900),
            [40, 90, 130],
            [20, 30, 60],
        ),
        (
            "movies/bluray-front.jpg",
            (600, 760),
            [50, 110, 80],
            [20, 40, 30],
        ),
        (
            "movies/scan-2.jpg",
            (600, 900),
            [120, 100, 60],
            [50, 40, 20],
        ),
        (
            "movies/untitled.png",
            (500, 500),
            [90, 70, 120],
            [30, 20, 50],
        ),
    ];
    for (path, (w, h), from, to) in files {
        // Each file in the format its name says, as iced reads it.
        let png = picture(w, h, from, to);
        if path.ends_with(".png") {
            app.add_cover_file(path, &png);
        } else {
            let prepared =
                libri::covers::picture::prepare(&png, libri::covers::picture::LONG_SIDE).unwrap();
            app.add_cover_file(path, &prepared.bytes);
        }
    }
}

/// The entry shows the owner's file at `path`; with `keep`, no online
/// cover is offered for it.
fn show_own(app: &mut App, id: &str, path: &str, keep: bool) {
    let entry = app.repo.library().entry(id).unwrap();
    let changed = libri::model::Entry {
        cover_from: Some(libri::covers::cover_from(path)),
        cover_keep_mine: keep.then_some(true),
        ..entry.clone()
    };
    app.apply(Operation::UpdateEntry(changed));
}

fn pick(app: &mut App, message: entry::pick::Message) {
    let _ = app.update(Message::Entry(entry::Message::Covers(message)));
}

/// Pick a cover from the viewer on Million Dollar Baby, which shows its
/// steelbook cover.
fn pick_a_cover(app: &mut App) {
    movies(app);
    own_covers(app);
    show_own(app, BABY, STEELBOOK, true);
    select(app, BABY);
    let _ = app.update(Message::Entry(entry::Message::ViewCover(BABY.into())));
    let _ = app.update(Message::Entry(entry::Message::ChangeCover));
}

/// The same with a wide picture uploaded, which the tile offers to
/// adjust; gives the upload's path.
fn upload_wide(app: &mut App) -> String {
    pick_a_cover(app);
    let original = std::sync::Arc::new(picture(1920, 1080, [200, 120, 40], [30, 40, 90]));
    let prepared =
        libri::covers::picture::prepare(&original, libri::covers::picture::LONG_SIDE).unwrap();
    pick(
        app,
        entry::pick::Message::Prepared(Ok(Some(entry::pick::Upload {
            prepared: std::sync::Arc::new(prepared),
            original,
        }))),
    );
    let shown = app.repo.library().entry(BABY).unwrap().cover_from.clone();
    libri::covers::repo_path(&shown.unwrap())
        .unwrap()
        .to_owned()
}

fn show_type(app: &mut App, media: MediaType) {
    let _ = app.update(Message::Library(library::Message::ShowType(Some(media))));
    let _ = app.update(Message::Library(library::Message::SetView(View::List)));
}

fn select(app: &mut App, id: &str) {
    let _ = app.update(Message::Library(library::Message::Select(id.into())));
}

/// Lets the list measure itself, as on the window's first redraw: a
/// grid's section rail goes by the list's width.
fn measure(app: &mut App) {
    let messages: Vec<Message> = {
        let mut ui = iced_test::Simulator::with_size(app::settings(), app::WINDOW_SIZE, app.view());
        let redraw = iced::window::Event::RedrawRequested(std::time::Instant::now());
        let _ = ui.simulate([iced::Event::Window(redraw)]);
        ui.into_messages().collect()
    };
    for message in messages {
        let _ = app.update(message);
    }
}

/// The movies in the grid, in title order, long enough for the section
/// rail.
fn movie_grid(app: &mut App) {
    app.library.force_long = true;
    show_type(app, MediaType::Movies);
    let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
    let _ = app.update(Message::Library(library::Message::Sort(Sort::TitleAz)));
}

fn open_page(app: &mut App, page: Page) {
    let _ = app.update(Message::Library(library::Message::OpenPage(page)));
}

/// A series in the details pane, marking `highlight`.
fn open_series(app: &mut App, media: MediaType, name: &str, highlight: Option<&str>) {
    let open = library::OpenSeries {
        media,
        name: name.into(),
        highlight: highlight.map(Into::into),
    };
    let _ = app.update(Message::Library(library::Message::OpenSeries(open)));
}

/// The Add dialog on `media` with `query` typed and its first match picked.
fn add_from(app: &mut App, media: MediaType, query: &str) {
    show_type(app, media);
    let _ = app.update(Message::Entry(entry::Message::Add));
    let _ = app.update(Message::Entry(entry::Message::Type(media)));
    let _ = app.update(Message::Entry(entry::Message::Query(query.into())));
    let _ = app.update(Message::Entry(entry::Message::Pick(0)));
}

/// The Add dialog on Music with `query` typed, on Songs with `songs`, in
/// the matching artist at `artist`, and the first row picked.
fn music_lookup(app: &mut App, query: &str, songs: bool, artist: Option<usize>) {
    show_type(app, MediaType::Music);
    let _ = app.update(Message::Entry(entry::Message::Add));
    let _ = app.update(Message::Entry(entry::Message::Type(MediaType::Music)));
    let _ = app.update(Message::Entry(entry::Message::Query(query.into())));
    if songs {
        let _ = app.update(Message::Entry(entry::Message::Kind(EntryKind::Song)));
    }
    if let Some(index) = artist {
        let _ = app.update(Message::Entry(entry::Message::OpenArtist(index)));
    }
    let _ = app.update(Message::Entry(entry::Message::Pick(0)));
}

/// The open music lookup's extended search as it is while the second
/// catalog is asked, the ring an eighth of a turn on.
fn extended_running(app: &mut App) {
    if let Some(entry::Dialog::Form(form)) = &mut app.dialog {
        form.music.extended = entry::Extended::Searching;
    }
    app.ring_phase = 0.125;
}

/// The Add dialog with a lookup state faked and nothing picked.
fn add_in_state(app: &mut App, state: LookupState) {
    show_type(app, MediaType::Games);
    app.lookup = state;
    let _ = app.update(Message::Entry(entry::Message::Add));
    let _ = app.update(Message::Entry(entry::Message::Type(MediaType::Games)));
    let _ = app.update(Message::Entry(entry::Message::Query("castlevania".into())));
}

/// Music's Albums tab in `view`.
fn search(app: &mut App, text: &str) {
    let _ = app.update(Message::Library(library::Message::Search(text.into())));
}

use library::menu::Target as MenuTarget;

/// What the pointer is on in the captures that show a hover.
const HOVERED: [(&str, &str); 3] = [
    ("plan-row-menu-hover", "Remove from this plan"),
    ("plan-removed-toast-hover", "Undo"),
    ("sort-menu-hover", "Title, A to Z"),
];

/// The right-click menu for `target`, as if the pointer were at `at`,
/// with a submenu open.
fn menu(app: &mut App, target: MenuTarget, at: (f32, f32), sub: Option<library::menu::Sub>) {
    let point = iced::Point::new(at.0, at.1);
    let _ = app.update(Message::Library(library::Message::Pointer(point)));
    let _ = app.update(Message::Library(library::Message::OpenMenu(target)));
    if let Some(sub) = sub {
        let _ = app.update(Message::Library(library::Message::MenuSub(sub)));
    }
}

fn albums(app: &mut App, view: View) {
    show_type(app, MediaType::Music);
    let _ = app.update(Message::Library(library::Message::MusicTab(
        library::MusicTab::Albums,
    )));
    let _ = app.update(Message::Library(library::Message::SetView(view)));
}

const KIND_OF_BLUE: &str = "music/kind-of-blue-miles-davis";

fn review(app: &mut App, message: entry::review::Message) {
    let _ = app.update(Message::Entry(entry::Message::Review(message)));
}

/// Irish Pub Songs with a cover of the owner's and its possible online
/// match, in its details or, with `dialog`, in the Review dialog. Its id.
fn album_match(app: &mut App, dialog: bool) -> String {
    const COVER: &str = "music/irish-pub-songs-various-artists.jpg";
    own_covers(app);
    let png = picture(700, 700, [40, 90, 60], [20, 30, 25]);
    let side = libri::covers::picture::LONG_SIDE;
    let prepared = libri::covers::picture::prepare(&png, side).unwrap();
    app.add_cover_file(COVER, &prepared.bytes);
    app.show_album(libri::lookup::fake::irish_pub_songs(), false);
    let id = libri::lookup::fake::irish_pub_songs().id;
    show_own(app, &id, COVER, false);
    // The first frame asks for the pictures, the next for their sizes.
    if dialog {
        review(app, entry::review::Message::Open(id.clone()));
        let _ = app.update(Message::Entry(entry::Message::ClosePop));
    }
    id
}

/// The Library data page with the design's online links and its files, on
/// what `look` names (`App::show_links`).
fn library_data(app: &mut App, look: &str) {
    // The design's dates.
    app.today = Date::parse("2026-12-22").unwrap();
    own_covers(app);
    show_own(app, BABY, STEELBOOK, true);
    let _ = app.show_links(look);
}

fn track(app: &mut App, message: entry::tracks::Message) {
    let _ = app.update(Message::Entry(entry::Message::Tracks(message)));
}

/// The Tracks dialog on Kind of Blue with three rows typed and two lines
/// pasted.
fn tracks_dialog(app: &mut App) {
    use entry::tracks::Message as T;
    use iced::widget::text_editor::{Action, Edit};
    let _ = app.update(Message::Entry(entry::Message::EditTracks(
        KIND_OF_BLUE.into(),
    )));
    for (index, (title, length)) in [
        ("So What", "9:22"),
        ("Freddie Freeloader", "9:46"),
        ("Blue in Green", ""),
    ]
    .into_iter()
    .enumerate()
    {
        track(app, T::Add(entry::tracks::disc_key(app, 0)));
        let row = entry::tracks::row_key(app, index);
        track(app, T::Title(row, title.into()));
        track(app, T::Length(row, length.into()));
    }
    let paste = "4. All Blues 11:33\n5. Flamenco Sketches 9:26";
    track(
        app,
        T::Paste(Action::Edit(Edit::Paste(std::sync::Arc::new(paste.into())))),
    );
}

/// Karajan's Beethoven box of 13 discs with its Tracks dialog, and the
/// Discogs list pasted that it was made of.
fn discs_dialog(app: &mut App, paste: bool) {
    use entry::tracks::Message as T;
    use iced::widget::text_editor::{Action, Edit};
    let album = libri::lookup::fake::karajan();
    let id = album.id.clone();
    app.show_album(album, false);
    let _ = app.update(Message::Entry(entry::Message::EditTracks(id)));
    if paste {
        let list = libri::lookup::fake::DISCOGS_KARAJAN;
        track(
            app,
            T::Paste(Action::Edit(Edit::Paste(std::sync::Arc::new(list.into())))),
        );
    }
}

/// Runs the daily check against the fake, so Discover has rows.
fn check(app: &mut App) {
    let _ = app.update(Message::Discover(libri::discover::Message::Check));
}

/// The Coming soon page on `slice` with Discover's rows and Stranger
/// Things' second season announced, as the lists have it.
fn soon(app: &mut App, slice: library::Slice) {
    check(app);
    announced(app, None);
    let _ = app.update(Message::Library(library::Message::ShowSoon));
    let _ = app.update(Message::Library(library::Message::SoonSlice(slice)));
    let _ = app.update(Message::Library(library::Message::SetView(View::List)));
    measure(app);
}

/// The day moved on to when some of the fake's titles are out.
fn just_out(app: &mut App) {
    app.today = libri::model::Date::parse("2027-03-01").expect("a date");
    measure(app);
}

/// Two of the wanted titles just out, for "Out now" in the library's own
/// list.
fn wanted_out(app: &mut App) {
    for (id, days) in [("movies/the-mummy-1999", 3), ("games/elden-ring-2022", 12)] {
        let Some(mut entry) = app.repo.library().entry(id).cloned() else {
            panic!("{id} is in the fixture");
        };
        entry.status = EntryStatus::Want;
        entry.released = Released::parse(&app.today.add_days(-days).to_string());
        app.apply(Operation::UpdateEntry(entry));
    }
    measure(app);
}

/// Christmas 2026 on All plans, finished, with its toast.
fn finish_christmas(app: &mut App) {
    let finish = plans::Message::Finish("christmas-2026".into(), true);
    let _ = app.update(Message::Plans(finish));
}

fn following(app: &mut App, message: following::Message) {
    let _ = app.update(Message::Following(message));
}

/// The right-click menu on the found title `key`, at `at`.
fn found_menu(app: &mut App, key: &str, at: iced::Point) {
    let _ = app.update(Message::Library(library::Message::Pointer(at)));
    let _ = app.update(Message::Library(library::Message::OpenMenu(
        library::menu::Target::Found(key.into()),
    )));
}

fn hide(app: &mut App, key: &str) {
    let _ = app.update(Message::Library(library::Message::HideFound(key.into())));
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

/// Replaces a show's seasons, for states the fixture lacks.
fn set_seasons(app: &mut App, id: &str, seasons: Vec<Season>) {
    app.apply(Operation::SetSeasons {
        id: id.into(),
        seasons,
        today: app.today,
    });
}

/// Stranger Things with 29 seasons, the latest airing, like the mockup's
/// South Park.
fn many_seasons(app: &mut App) {
    let mut seasons: Vec<Season> = (1..=28)
        .map(|n| season(n, &format!("{}-10-07", 1997 + n), Some(EntryStatus::Done)))
        .collect();
    seasons.push(season(29, "2026-10-07", Some(EntryStatus::InProgress)));
    set_seasons(app, STRANGER, seasons);
}

/// Stranger Things with a second season announced for 2027.
fn announced(app: &mut App, status: Option<EntryStatus>) {
    set_seasons(
        app,
        STRANGER,
        vec![
            season(1, "2016-07-15", Some(EntryStatus::Done)),
            season(2, "2027", status),
        ],
    );
}

#[test]
#[ignore = "writes PNGs; run with --ignored"]
fn capture_every_screen() {
    on_the_gpu();
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("screenshots");
    std::fs::create_dir_all(&folder).unwrap();

    let variants: Vec<(Screen, Variant)> = vec![
        (Screen::Splash, ("splash", nothing)),
        (
            Screen::Splash,
            ("splash-first-run", |app| app.source = None),
        ),
        (Screen::Setup, ("setup", nothing)),
        (
            Screen::Setup,
            ("setup-connect", |app| setup_at(Step::Connect)(app)),
        ),
        (
            Screen::Setup,
            ("setup-branch", |app| setup_at(Step::Branch)(app)),
        ),
        (
            Screen::Setup,
            ("setup-file", |app| setup_at(Step::File)(app)),
        ),
        (
            Screen::Setup,
            ("setup-create", |app| setup_at(Step::Create)(app)),
        ),
        // Phase 3: the wizard waiting on GitHub, and a refused token.
        (
            Screen::Setup,
            ("setup-connect-checking", |app| {
                setup_at(Step::Connect)(app);
                app.setup.busy = Some(setup::Busy::Connecting);
            }),
        ),
        (
            Screen::Setup,
            ("setup-connect-refused", |app| {
                setup_at(Step::Connect)(app);
                app.setup.error = Some("GitHub refused the token. Check it and try again.".into());
            }),
        ),
        (
            Screen::Setup,
            ("setup-create-creating", |app| {
                setup_at(Step::Create)(app);
                app.setup.busy = Some(setup::Busy::Creating);
            }),
        ),
        (
            Screen::Setup,
            ("setup-existing", |app| {
                setup_at(Step::Existing)(app);
                app.setup.choice = setup::Choice::Existing;
            }),
        ),
        (
            Screen::Setup,
            ("setup-done", |app| setup_at(Step::Done)(app)),
        ),
        (
            Screen::Setup,
            ("setup-which-library", |app| {
                app.kept_locally = true;
                setup_at(Step::Existing)(app);
                app.setup.choice = setup::Choice::Existing;
                app.setup.which = Some(Which::Here);
            }),
        ),
        (
            Screen::Setup,
            ("setup-which-library-connected", |app| {
                // Pick a file from Settings while connected, on another
                // file than the connected one.
                setup_at(Step::Existing)(app);
                app.setup.from = Some((Screen::Settings, Step::File));
                app.setup.choice = setup::Choice::Existing;
                app.setup.file = 1;
                app.setup.which = Some(Which::Here);
            }),
        ),
        (Screen::Library, ("library", nothing)),
        (
            Screen::Library,
            ("library-token-warning", |app| {
                app.sync = SyncState::ExpiresIn(6);
                app.token_warning = true;
            }),
        ),
        (
            Screen::Library,
            ("library-token-expired", |app| {
                app.sync = SyncState::TokenExpired;
            }),
        ),
        // Phase 1k: the sync states, the conflict, local mode, Disconnect
        // and About.
        (
            Screen::Library,
            ("library-sync-saving", |app| {
                app.sync = SyncState::Saving { changes: 2 }
            }),
        ),
        (
            Screen::Library,
            ("library-sync-offline", |app| {
                app.sync = SyncState::Offline { kept: 3 }
            }),
        ),
        (
            Screen::Library,
            ("library-sync-failed", |app| {
                app.sync = SyncState::Failed { kept: 3 }
            }),
        ),
        (
            Screen::Library,
            ("library-sync-not-found", |app| {
                app.sync = SyncState::NotFound(Missing::File);
            }),
        ),
        (
            Screen::Library,
            ("library-sync-conflict", |app| {
                app.sync = SyncState::from_env("conflict").unwrap();
            }),
        ),
        (
            Screen::Library,
            ("library-conflict-dialog", |app| {
                app.sync = SyncState::from_env("conflict").unwrap();
                app.conflict_open = true;
            }),
        ),
        (
            Screen::Library,
            ("library-unreadable-dialog", |app| {
                app.sync = SyncState::from_env("unreadable").unwrap();
                app.conflict_open = true;
            }),
        ),
        (
            Screen::Library,
            ("library-settings-unreadable", |app| {
                app.sync = SyncState::from_env("settings-unreadable").unwrap();
            }),
        ),
        (
            Screen::Library,
            ("library-changes-not-saved", |app| {
                app.notices.extend(Notice::lost(&notice::demo()));
            }),
        ),
        (
            Screen::Library,
            ("library-file-put-aside", |app| {
                let aside = notice::demo_aside();
                app.notices.push(Notice::aside(&aside, false));
            }),
        ),
        (
            Screen::Settings,
            ("settings-source-settings-unreadable", |app| {
                app.sync = SyncState::from_env("settings-unreadable").unwrap();
            }),
        ),
        (
            Screen::Plans,
            ("plans-sync-conflict", |app| {
                app.sync = SyncState::from_env("conflict").unwrap();
            }),
        ),
        (
            Screen::Library,
            ("library-local", |app| {
                app.source = None;
                app.kept_locally = true;
            }),
        ),
        (
            Screen::Settings,
            ("settings-source-conflict", |app| {
                app.sync = SyncState::from_env("conflict").unwrap();
            }),
        ),
        (
            Screen::Settings,
            ("settings-source-unreadable", |app| {
                app.sync = SyncState::from_env("unreadable").unwrap();
            }),
        ),
        (
            Screen::Settings,
            ("settings-source-not-found", |app| {
                app.sync = SyncState::NotFound(Missing::File);
            }),
        ),
        (
            Screen::Settings,
            ("settings-source-local", |app| {
                app.source = None;
                app.kept_locally = true;
            }),
        ),
        (
            Screen::Settings,
            ("settings-disconnect-confirm", |app| {
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::Disconnect,
                ));
            }),
        ),
        (
            Screen::Settings,
            ("settings-disconnect-keep-or-delete", |app| {
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::Disconnect,
                ));
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::ConfirmDisconnect,
                ));
            }),
        ),
        // Discover: while a check runs (the mockup's numbers) and switched
        // off; the Following window on Authors (with those no longer
        // active), on Actors (off until ticked) and searching artists.
        (
            Screen::Settings,
            ("settings-discover-checking", |app| {
                check(app);
                app.discover.look_checking(184, 423);
            }),
        ),
        (
            Screen::Settings,
            ("settings-discover-off", |app| {
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::Discover(false),
                ));
            }),
        ),
        // Music › Composers tag group (2026-12-20): turned on with no
        // composer tag yet, and on and held while the library has some
        // (off is the plain "settings" capture).
        (
            Screen::Settings,
            ("settings-composers-on", |app| {
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::Composers(true),
                ));
            }),
        ),
        (Screen::Settings, ("settings-composers-held", composers)),
        (
            Screen::Settings,
            ("following-authors", |app| {
                check(app);
                following(app, following::Message::Open(None));
            }),
        ),
        (
            Screen::Settings,
            ("following-actors", |app| {
                check(app);
                following(app, following::Message::Open(Some(Kind::Actors)));
            }),
        ),
        (
            Screen::Settings,
            ("following-search", |app| {
                check(app);
                following(app, following::Message::Open(Some(Kind::Artists)));
                following(app, following::Message::Search("al".into()));
            }),
        ),
        // The same window from the Following button on Coming soon, and
        // the right-click menu on a title Discover found: for one follow,
        // and for two with the submenu open.
        (
            Screen::Library,
            ("coming-soon-following", |app| {
                soon(app, library::Slice::Discover);
                following(app, following::Message::Open(None));
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-menu-one-follow", |app| {
                soon(app, library::Slice::Discover);
                found_menu(app, "fake:book:king-2027", iced::Point::new(640.0, 418.0));
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-menu-several-follows", |app| {
                soon(app, library::Slice::Discover);
                // Clint Eastwood followed as an actor too: his movie is
                // then found for the director and for the actor.
                following(
                    app,
                    following::Message::Set {
                        kind: Kind::Actors,
                        id: "clint-eastwood".into(),
                        on: true,
                    },
                );
                let _ = app.update(Message::Discover(libri::discover::Message::Now));
                found_menu(
                    app,
                    "fake:movie:the-last-round",
                    iced::Point::new(640.0, 300.0),
                );
                let _ = app.update(Message::Library(library::Message::MenuHover(
                    library::menu::Sub::Unfollow,
                )));
            }),
        ),
        // Keyboard and mouse: the shortcuts' window, with one changed
        // (Reset to defaults), waiting for a shortcut's new keys, and keys
        // another shortcut has.
        (
            Screen::Settings,
            ("settings-keys", |app| {
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::OpenKeys,
                ));
            }),
        ),
        (
            Screen::Settings,
            ("settings-keys-changed", |app| {
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::OpenKeys,
                ));
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::Record(libri::keymap::Action::Panel),
                ));
                let _ = app.update(Message::KeyPressed(
                    iced::keyboard::Key::Character("p".into()),
                    iced::keyboard::Modifiers::CTRL,
                    None,
                ));
            }),
        ),
        (
            Screen::Settings,
            ("settings-keys-recording", |app| {
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::OpenKeys,
                ));
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::Record(libri::keymap::Action::Panel),
                ));
            }),
        ),
        (
            Screen::Settings,
            ("settings-keys-clash", |app| {
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::OpenKeys,
                ));
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::Record(libri::keymap::Action::Panel),
                ));
                let _ = app.update(Message::KeyPressed(
                    iced::keyboard::Key::Character("k".into()),
                    iced::keyboard::Modifiers::CTRL,
                    None,
                ));
            }),
        ),
        // A plain letter would start a search.
        (
            Screen::Settings,
            ("settings-keys-plain", |app| {
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::OpenKeys,
                ));
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::Record(libri::keymap::Action::Edit),
                ));
                let _ = app.update(Message::KeyPressed(
                    iced::keyboard::Key::Character("e".into()),
                    iced::keyboard::Modifiers::empty(),
                    Some("e".into()),
                ));
            }),
        ),
        (
            Screen::Settings,
            ("settings-licenses", |app| {
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::OpenLicenses,
                ));
            }),
        ),
        (
            Screen::Library,
            ("library-long-text", |app| {
                app.library.force_long = true;
                let _ = app.update(Message::Library(library::Message::ShowType(Some(
                    MediaType::Movies,
                ))));
                let _ = app.update(Message::Library(library::Message::SetView(View::Text)));
                let _ = app.update(Message::Library(library::Message::Sort(Sort::TitleAz)));
                measure(app);
            }),
        ),
        (
            Screen::Library,
            ("library-long-list", |app| {
                app.library.force_long = true;
                let _ = app.update(Message::Library(library::Message::ShowType(Some(
                    MediaType::Games,
                ))));
                let _ = app.update(Message::Library(library::Message::SetView(View::List)));
                let _ = app.update(Message::Library(library::Message::Sort(Sort::YearNewest)));
                measure(app);
            }),
        ),
        // The grid's section rail (mockup "Grid: section rail, dragging"):
        // beside the pinned panel, by decade, and with the button held on
        // K, the bubble beside it.
        (
            Screen::Library,
            ("library-grid-rail", |app| {
                movie_grid(app);
                measure(app);
            }),
        ),
        (
            Screen::Library,
            ("library-grid-rail-decades", |app| {
                movie_grid(app);
                let _ = app.update(Message::Library(library::Message::Sort(Sort::YearNewest)));
                measure(app);
            }),
        ),
        (
            Screen::Library,
            ("library-grid-rail-drag", |app| {
                movie_grid(app);
                let _ = app.update(Message::Library(library::Message::TogglePanel));
                measure(app);
                let _ = app.update(Message::Library(library::Message::JumpToSection {
                    label: "K".into(),
                    offset: 0.0,
                    held: true,
                }));
            }),
        ),
        (
            Screen::Library,
            ("music-artists-grid-rail", |app| {
                app.library.force_long = true;
                let _ = app.update(Message::Library(library::Message::ShowType(Some(
                    MediaType::Music,
                ))));
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                measure(app);
            }),
        ),
        (
            Screen::Library,
            ("music-artists-long", |app| {
                app.library.force_long = true;
                let _ = app.update(Message::Library(library::Message::ShowType(Some(
                    MediaType::Music,
                ))));
                let _ = app.update(Message::Library(library::Message::SetView(View::Text)));
                measure(app);
            }),
        ),
        // Two types grouped in the grid, the first group's header pinned
        // (the capture cannot scroll, so it sits over the header itself).
        (
            Screen::Library,
            ("library-grouped-pinned", |app| {
                let _ = app.update(Message::Library(library::Message::ShowType(Some(
                    MediaType::Movies,
                ))));
                let _ = app.update(Message::Library(library::Message::ToggleType(
                    MediaType::Shows,
                )));
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                // The type rail by the groups' heights: movies two thirds.
                app.library.group_tops = vec![0.0, 2000.0];
                app.library.groups_height = 3000.0;
                app.library.scroll = library::Scroll {
                    offset: 40.0,
                    viewport: 700.0,
                    content: 3028.0,
                };
            }),
        ),
        // Phase 1h: tags in several categories, the long groups and the
        // dialogs around them.
        (
            Screen::Library,
            ("library-tag-roles", |app| {
                movies(app);
                let _ = app.update(Message::Library(library::Message::Select(
                    "movies/million-dollar-baby-2004".into(),
                )));
            }),
        ),
        (
            Screen::Library,
            ("library-filter-director", |app| {
                movies(app);
                let _ = app.update(Message::Library(library::Message::ToggleTag(
                    "clint-eastwood".into(),
                    Some(TagCategory::Directors),
                )));
            }),
        ),
        (
            Screen::Library,
            ("tags-filter-picker", |app| {
                let _ = app.update(Message::Library(library::Message::OpenPicker));
                let _ = app.update(Message::Library(library::Message::Picker(
                    PickerMessage::Toggle("clint-eastwood".into(), Some(TagCategory::Directors)),
                )));
            }),
        ),
        (
            Screen::Library,
            ("tags-filter-picker-long", |app| {
                app.library.force_long = true;
                let _ = app.update(Message::Library(library::Message::OpenPicker));
            }),
        ),
        (
            Screen::Library,
            ("tags-filter-picker-drill", |app| {
                app.library.force_long = true;
                let _ = app.update(Message::Library(library::Message::OpenPicker));
                let _ = app.update(Message::Library(library::Message::Picker(
                    PickerMessage::Drill(TagCategory::Genres),
                )));
            }),
        ),
        // Home with a title selected: its details in the side column where
        // the plan and Recently added were; nothing else moves. In the list
        // view they take the right column.
        (
            Screen::Library,
            ("home-selected", |app| {
                select(app, "books/project-hail-mary-2021");
            }),
        ),
        (
            Screen::Library,
            ("home-list-selected", |app| {
                let _ = app.update(Message::Library(library::Message::SetView(View::List)));
                select(app, "books/project-hail-mary-2021");
            }),
        ),
        // Home's right column starts on the line of the first header on
        // the left in every view, with the plan card ("library" is the
        // grid) and without one: no room is kept for a missing card.
        (
            Screen::Library,
            ("home-list", |app| {
                let _ = app.update(Message::Library(library::Message::SetView(View::List)));
            }),
        ),
        (
            Screen::Library,
            ("home-text", |app| {
                let _ = app.update(Message::Library(library::Message::SetView(View::Text)));
            }),
        ),
        (Screen::Library, ("home-no-plan", no_plans)),
        // Just released (decided 2026-12-05): six titles with "See all",
        // three with "Dismiss all", the whole list drilled in, first in
        // the panel with no plan, and in the list and text views.
        (
            Screen::Library,
            ("home-just-released", |app| app.look_just_released(6)),
        ),
        (
            Screen::Library,
            ("home-just-released-3", |app| app.look_just_released(3)),
        ),
        (
            Screen::Library,
            ("home-just-released-all", |app| {
                app.look_just_released(9);
                app.library.released.all = true;
            }),
        ),
        (
            Screen::Library,
            ("home-just-released-off", |app| {
                app.look_just_released(6);
                app.library.released.on_home = false;
            }),
        ),
        (
            Screen::Library,
            ("home-just-released-no-plan", |app| {
                no_plans(app);
                app.look_just_released(6);
            }),
        ),
        (
            Screen::Library,
            ("home-just-released-list", |app| {
                app.look_just_released(6);
                let _ = app.update(Message::Library(library::Message::SetView(View::List)));
            }),
        ),
        (
            Screen::Library,
            ("home-just-released-text", |app| {
                app.look_just_released(6);
                let _ = app.update(Message::Library(library::Message::SetView(View::Text)));
            }),
        ),
        // With an album first in Recently added: its square thumbnail
        // still starts level with the shelf's covers.
        (
            Screen::Library,
            ("home-no-plan-album", |app| {
                no_plans(app);
                let first = ["Berserk, Vol. 43", "Silent Hill f", "Paddington 2"];
                let ids: Vec<String> = (app.repo.library().entries.iter())
                    .filter(|e| first.contains(&e.title.as_str()))
                    .map(|e| e.id.clone())
                    .collect();
                for id in ids {
                    app.apply(libri::repo::Operation::DeleteEntry { id });
                }
            }),
        ),
        (
            Screen::Library,
            ("home-list-no-plan", |app| {
                no_plans(app);
                let _ = app.update(Message::Library(library::Message::SetView(View::List)));
            }),
        ),
        (
            Screen::Library,
            ("home-text-no-plan", |app| {
                no_plans(app);
                let _ = app.update(Message::Library(library::Message::SetView(View::Text)));
            }),
        ),
        // The details panel elsewhere: pinned with nothing selected (At a
        // glance), unpinned with nothing selected (the list at full
        // width), and the drawer over the grid.
        (
            Screen::Library,
            ("panel-glance", |app| {
                show_type(app, MediaType::Movies);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
            }),
        ),
        (
            Screen::Library,
            ("panel-glance-text", |app| {
                show_type(app, MediaType::Shows);
                let _ = app.update(Message::Library(library::Message::SetView(View::Text)));
            }),
        ),
        (
            Screen::Library,
            ("panel-unpinned", |app| {
                show_type(app, MediaType::Movies);
                let _ = app.update(Message::Library(library::Message::TogglePanel));
            }),
        ),
        (
            Screen::Library,
            ("panel-drawer", |app| {
                show_type(app, MediaType::Movies);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                let _ = app.update(Message::Library(library::Message::TogglePanel));
                select(app, BABY);
            }),
        ),
        // An artist's photo large (Ctrl+click), Pick a cover for it, the
        // other artists of the name, and a picture of the owner's own
        // with Use automatic.
        (
            Screen::Library,
            ("artist-photo", |app| {
                show_type(app, MediaType::Music);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                let artist = |message| Message::Entry(entry::Message::Artist(message));
                let _ = app.update(artist(entry::artist::Message::View("Pink Floyd".into())));
            }),
        ),
        (
            Screen::Library,
            ("artist-photo-pick", |app| {
                show_type(app, MediaType::Music);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                let artist = |message| Message::Entry(entry::Message::Artist(message));
                let _ = app.update(artist(entry::artist::Message::View("Pink Floyd".into())));
                let _ = app.update(artist(entry::artist::Message::Change));
            }),
        ),
        (
            Screen::Library,
            ("artist-photo-others", |app| {
                show_type(app, MediaType::Music);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                let artist = |message| Message::Entry(entry::Message::Artist(message));
                let _ = app.update(artist(entry::artist::Message::View("Pink Floyd".into())));
                let _ = app.update(artist(entry::artist::Message::Change));
                let _ = app.update(artist(entry::artist::Message::ShowOthers));
            }),
        ),
        (
            Screen::Library,
            ("artist-photo-own", |app| {
                show_type(app, MediaType::Music);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                let artist = |message| Message::Entry(entry::Message::Artist(message));
                let _ = app.update(artist(entry::artist::Message::View("Pink Floyd".into())));
                let _ = app.update(artist(entry::artist::Message::Change));
                let _ = app.update(artist(entry::artist::Message::Pick(
                    entry::artist::Source::Deezer("fake:deezer".into()),
                )));
            }),
        ),
        // The cover viewer from details, and Pick a cover beside it.
        (
            Screen::Library,
            ("cover-viewer", |app| {
                movies(app);
                select(app, BABY);
                let _ = app.update(Message::Entry(entry::Message::ViewCover(BABY.into())));
            }),
        ),
        (
            Screen::Library,
            ("cover-viewer-change", |app| {
                show_type(app, MediaType::Books);
                select(app, "books/dracula-1897");
                let _ = app.update(Message::Entry(entry::Message::ViewCover(
                    "books/dracula-1897".into(),
                )));
                let _ = app.update(Message::Entry(entry::Message::ChangeCover));
                let _ = app.update(Message::Entry(entry::Message::SetCover(Some(
                    "itunes:498187584".into(),
                ))));
            }),
        ),
        // Your own covers (mockup "Cover: your covers and Upload" and the
        // boards after it): the picker with the owner's files, a wide
        // upload that offers Adjust, Fit your cover both ways, the
        // folder's other files, a song on its album, the online cover
        // question, the picker from the form, and Delete's offer.
        (Screen::Library, ("cover-pick-yours", pick_a_cover)),
        (
            Screen::Library,
            ("cover-pick-adjust", |app| {
                upload_wide(app);
            }),
        ),
        (
            Screen::Library,
            ("cover-pick-fit", |app| {
                let path = upload_wide(app);
                pick(app, entry::pick::Message::Adjust(path));
            }),
        ),
        (
            Screen::Library,
            ("cover-pick-fit-whole", |app| {
                let path = upload_wide(app);
                pick(app, entry::pick::Message::Adjust(path));
                pick(
                    app,
                    entry::pick::Message::FitMode(libri::covers::picture::Fit::Whole),
                );
            }),
        ),
        (
            Screen::Library,
            ("cover-pick-other", |app| {
                pick_a_cover(app);
                pick(app, entry::pick::Message::ToggleOther);
            }),
        ),
        (
            Screen::Library,
            ("cover-pick-song", |app| {
                albums(app, View::List);
                own_covers(app);
                let song = "music/bad-moon-rising-creedence-clearwater-revival";
                let album = libri::model::Entry {
                    id: "music/green-river-creedence-clearwater-revival".into(),
                    title: "Green River".into(),
                    kind: Some(EntryKind::Album),
                    album: None,
                    ..app.repo.library().entry(song).unwrap().clone()
                };
                app.apply(Operation::AddEntry(album));
                let cover = libri::covers::picture::prepare(
                    &picture(700, 700, [60, 110, 60], [20, 40, 30]),
                    libri::covers::picture::LONG_SIDE,
                )
                .unwrap();
                let path = "music/green-river-creedence-clearwater-revival.vinyl.jpg";
                app.add_cover_file(path, &cover.bytes);
                show_own(
                    app,
                    "music/green-river-creedence-clearwater-revival",
                    path,
                    true,
                );
                let _ = app.update(Message::Entry(entry::Message::ViewCover(song.into())));
                let _ = app.update(Message::Entry(entry::Message::ChangeCover));
            }),
        ),
        (
            Screen::Library,
            ("cover-pick-online", |app| {
                show_type(app, MediaType::Books);
                own_covers(app);
                show_own(app, DRACULA, "books/dracula-1897.first-edition.jpg", false);
                select(app, DRACULA);
                let _ = app.update(Message::Entry(entry::Message::ViewCover(DRACULA.into())));
                let _ = app.update(Message::Entry(entry::Message::ChangeCover));
            }),
        ),
        (
            Screen::Library,
            ("cover-pick-form", |app| {
                movies(app);
                own_covers(app);
                show_own(app, BABY, STEELBOOK, true);
                let _ = app.update(Message::Entry(entry::Message::Edit(BABY.into())));
                let _ = app.update(Message::Entry(entry::Message::OpenCover));
            }),
        ),
        (
            Screen::Library,
            ("cover-pick-delete", |app| {
                movies(app);
                own_covers(app);
                show_own(app, BABY, STEELBOOK, true);
                select(app, BABY);
                let _ = app.update(Message::Entry(entry::Message::Delete(BABY.into())));
            }),
        ),
        // A part of a series: ‹ and › through the parts' covers.
        (
            Screen::Library,
            ("cover-viewer-series", |app| {
                show_type(app, MediaType::Books);
                let _ = app.update(Message::Entry(entry::Message::ViewCover(
                    "books/berserk-vol-42-2021".into(),
                )));
            }),
        ),
        // Albums: square covers in the grid, the list and details, and
        // the viewer with Pick a cover beside it.
        (
            Screen::Library,
            ("music-albums-grid", |app| {
                albums(app, View::Grid);
                select(app, DIRT);
            }),
        ),
        (
            Screen::Library,
            ("music-albums-list", |app| {
                albums(app, View::List);
            }),
        ),
        // An artist searched under Songs: every track of their albums.
        (
            Screen::Library,
            ("music-songs-search", |app| {
                albums(app, View::Grid);
                let _ = app.update(Message::Library(library::Message::MusicTab(
                    library::MusicTab::Songs,
                )));
                let _ = app.update(Message::Library(library::Message::Search(
                    "alice in".into(),
                )));
            }),
        ),
        // Each music tab has its own sort; Albums and Songs can go by
        // artist.
        (
            Screen::Library,
            ("music-albums-by-artist", |app| {
                albums(app, View::List);
                let _ = app.update(Message::Library(library::Message::Sort(Sort::ArtistAz)));
                let _ = app.update(Message::Library(library::Message::Toggle(
                    library::Popup::Sort,
                )));
            }),
        ),
        // The artists by how many of their albums are saved.
        (
            Screen::Library,
            ("music-artists-most-albums", |app| {
                let _ = app.update(Message::Library(library::Message::ShowType(Some(
                    MediaType::Music,
                ))));
                let _ = app.update(Message::Library(library::Message::Sort(Sort::MostAlbums)));
                let _ = app.update(Message::Library(library::Message::Toggle(
                    library::Popup::Sort,
                )));
            }),
        ),
        // A rail for every sort (mockup 2026-11-15, the "Rail: …" demo
        // starts): the artists by count, the albums by artist and by
        // when they were added, the songs by year.
        (
            Screen::Library,
            ("music-artists-most-songs-rail", |app| {
                app.library.force_long = true;
                show_type(app, MediaType::Music);
                let _ = app.update(Message::Library(library::Message::Sort(Sort::MostSongs)));
                measure(app);
            }),
        ),
        (
            Screen::Library,
            ("music-albums-rail-artist", |app| {
                app.library.force_long = true;
                albums(app, View::Grid);
                let _ = app.update(Message::Library(library::Message::Sort(Sort::ArtistAz)));
                measure(app);
            }),
        ),
        (
            Screen::Library,
            ("music-albums-rail-added", |app| {
                app.library.force_long = true;
                albums(app, View::List);
                let _ = app.update(Message::Library(library::Message::Sort(Sort::NewestAdded)));
                measure(app);
            }),
        ),
        (
            Screen::Library,
            ("music-songs-rail-year", |app| {
                app.library.force_long = true;
                albums(app, View::List);
                let _ = app.update(Message::Library(library::Message::MusicTab(
                    library::MusicTab::Songs,
                )));
                let _ = app.update(Message::Library(library::Message::Sort(Sort::YearNewest)));
                measure(app);
            }),
        ),
        // A rail with room for five labels only: decades in place of the
        // years, thinned, the bubble on one the rail skips.
        (
            Screen::Library,
            ("library-rail-thinned", |app| {
                app.library.force_long = true;
                show_type(app, MediaType::Movies);
                let _ = app.update(Message::Library(library::Message::SetView(View::List)));
                let _ = app.update(Message::Library(library::Message::Sort(Sort::YearNewest)));
                measure(app);
                app.library.viewport = 120.0;
                let _ = app.update(Message::Library(library::Message::JumpToSection {
                    label: "2010s".into(),
                    offset: 0.0,
                    held: true,
                }));
            }),
        ),
        (
            Screen::Library,
            ("cover-viewer-album", |app| {
                albums(app, View::Grid);
                select(app, DIRT);
                let _ = app.update(Message::Entry(entry::Message::ViewCover(DIRT.into())));
                let _ = app.update(Message::Entry(entry::Message::ChangeCover));
            }),
        ),
        // The Coming soon page (mockup "Coming soon" and its states): the
        // three slices, the views, a Discover title open, one type, the
        // type panel's popover and nothing to show.
        (
            Screen::Library,
            ("coming-soon", |app| {
                soon(app, library::Slice::Library);
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-discover", |app| {
                soon(app, library::Slice::Discover);
                hide(app, "fake:album:alice-in-chains");
            }),
        ),
        // Wanted titles that are out: first, under "Out now", the menu
        // with Hide from Coming soon and the toast after it; Home too.
        (
            Screen::Library,
            ("coming-soon-library-out", |app| {
                soon(app, library::Slice::Library);
                wanted_out(app);
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-menu-out", |app| {
                soon(app, library::Slice::Library);
                wanted_out(app);
                let target = MenuTarget::Out("movies/the-mummy-1999".into());
                menu(app, target, (560.0, 250.0), None);
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-hidden-toast", |app| {
                soon(app, library::Slice::Library);
                wanted_out(app);
                let hide = library::Message::HideReleased("movies/the-mummy-1999".into());
                let _ = app.update(Message::Library(hide));
            }),
        ),
        (
            Screen::Library,
            ("home-coming-soon-out", |app| wanted_out(app)),
        ),
        // The toasts after Unfollow and after Not interested.
        (
            Screen::Library,
            ("coming-soon-unfollowed-toast", |app| {
                soon(app, library::Slice::Discover);
                found_menu(app, "fake:book:king-2027", iced::Point::new(640.0, 418.0));
                let reason = library::menu::Action::Unfollow(Kind::Authors, "stephen-king".into());
                let _ = app.update(Message::Library(library::Message::Menu(reason)));
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-not-interested-toast", |app| {
                soon(app, library::Slice::Discover);
                hide(app, "fake:book:king-2027");
            }),
        ),
        // A movie that is out: the public rating under its date.
        (
            Screen::Library,
            ("coming-soon-out-rating", |app| {
                soon(app, library::Slice::Discover);
                app.today = Date::parse("2027-12-28").unwrap();
                let _ = app.update(Message::Library(library::Message::SelectFound(
                    "fake:movie:hunt-for-gollum".into(),
                )));
                measure(app);
            }),
        ),
        // What came out within the last month, marked as out.
        (
            Screen::Library,
            ("coming-soon-out", |app| {
                soon(app, library::Slice::Discover);
                just_out(app);
                let _ = app.update(Message::Library(library::Message::SelectFound(
                    "fake:album:radiohead-2027".into(),
                )));
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-out-grid", |app| {
                soon(app, library::Slice::Discover);
                just_out(app);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                measure(app);
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-all-grid", |app| {
                soon(app, library::Slice::All);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                measure(app);
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-text", |app| {
                soon(app, library::Slice::All);
                let _ = app.update(Message::Library(library::Message::SetView(View::Text)));
                measure(app);
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-discover-title", |app| {
                soon(app, library::Slice::Discover);
                let _ = app.update(Message::Library(library::Message::SelectFound(
                    "fake:movie:hunt-for-gollum".into(),
                )));
            }),
        ),
        // Ctrl+click on a found title: its cover, and no Change cover….
        (
            Screen::Library,
            ("cover-viewer-discover", |app| {
                soon(app, library::Slice::Discover);
                let _ = app.update(Message::Entry(entry::Message::ViewFoundCover(
                    "fake:game:fromsoftware-next".into(),
                )));
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-games", |app| {
                soon(app, library::Slice::All);
                let _ = app.update(Message::Library(library::Message::SoonType(
                    MediaType::Games,
                )));
                measure(app);
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-hidden", |app| {
                soon(app, library::Slice::All);
                hide(app, "fake:album:alice-in-chains");
                let _ = app.update(Message::Library(library::Message::ShowHidden));
                measure(app);
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-type-popover", |app| {
                check(app);
                show_type(app, MediaType::Movies);
                let _ = app.update(Message::Library(library::Message::OpenTypePop));
            }),
        ),
        (
            Screen::Library,
            ("coming-soon-empty", |app| {
                app.today = Date::parse("2030-01-01").unwrap();
                soon(app, library::Slice::Library);
            }),
        ),
        (Screen::Library, ("edit-tag-picker", edit_baby_tags)),
        (Screen::Library, ("details-tag-picker", details_baby_tags)),
        // The public rating's line with its tooltip (the loop below points
        // at the line of a "-tooltip" capture).
        (
            Screen::Library,
            ("details-rating-tooltip", |app| {
                show_type(app, MediaType::Movies);
                select(app, "movies/die-hard-1988");
            }),
        ),
        (
            Screen::Library,
            ("details-new-tag", |app| {
                details_baby_tags(app);
                picker(app, PickerMessage::Query("gothic".into()));
                let _ = app.update(Message::Entry(entry::Message::CreateTag));
            }),
        ),
        // The details' popovers over their section: the note editor, the
        // full About, every tag, and the status menu under its pill.
        (
            Screen::Library,
            ("details-note-popover", |app| {
                movies(app);
                select(app, BABY);
                let _ = app.update(Message::Entry(entry::Message::TogglePop(DetailsPop::Note(
                    BABY.into(),
                ))));
            }),
        ),
        (
            Screen::Library,
            ("details-about-popover", |app| {
                movies(app);
                select(app, BABY);
                let _ = app.update(Message::Entry(entry::Message::TogglePop(DetailsPop::About)));
            }),
        ),
        (
            Screen::Library,
            ("details-tags-popover", |app| {
                movies(app);
                select(app, BABY);
                let _ = app.update(Message::Entry(entry::Message::TogglePop(DetailsPop::Tags)));
            }),
        ),
        // An album: the track list takes what is left and scrolls within it.
        (
            Screen::Library,
            ("details-album", |app| {
                show_type(app, MediaType::Music);
                let _ = app.update(Message::Library(library::Message::MusicTab(
                    library::MusicTab::Albums,
                )));
                select(app, "music/master-of-puppets-metallica");
            }),
        ),
        // Album tracks (mockup 2026-11-14): a list that could not be
        // loaded, an album without an online match, the Tracks dialog and
        // the list made in it.
        (
            Screen::Library,
            ("tracks-failed", |app| {
                albums(app, View::List);
                app.artwork.forced_tracks = Some(libri::artwork::ForcedTracks::Failed);
                select(app, DIRT);
            }),
        ),
        (
            Screen::Library,
            ("tracks-unmatched", |app| {
                albums(app, View::List);
                select(app, KIND_OF_BLUE);
            }),
        ),
        // An album's possible online match (design: Details › Album,
        // possible match; Dialogs › Album match review; Menus › Album menu,
        // find online match), with a cover of the owner's own.
        (
            Screen::Library,
            ("match-card", |app| {
                album_match(app, false);
            }),
        ),
        (
            Screen::Library,
            ("match-review", |app| {
                album_match(app, true);
            }),
        ),
        (
            Screen::Library,
            ("match-review-lost", |app| {
                let album = album_match(app, true);
                let _ = app.update(Message::Entry(entry::Message::RateTrack {
                    album,
                    title: "The Parting Glass".into(),
                    track_id: None,
                    place: Default::default(),
                    rating: Some(10),
                }));
                review(app, entry::review::Message::KeepTracks);
                review(app, entry::review::Message::Expand);
            }),
        ),
        (
            Screen::Library,
            ("match-lookup", |app| {
                album_match(app, true);
                review(app, entry::review::Message::Another);
            }),
        ),
        (
            Screen::Library,
            ("match-menu", |app| {
                let id = album_match(app, false);
                menu(app, MenuTarget::Entry(id), (420.0, 300.0), None);
            }),
        ),
        (
            Screen::Library,
            ("tracks-dialog", |app| {
                albums(app, View::List);
                select(app, KIND_OF_BLUE);
                tracks_dialog(app);
            }),
        ),
        // Albums of several discs (design: Details › Album, multi-disc;
        // Edit › Tracks dialog, multi-disc; Menus › Disc menu; Dialogs ›
        // Album match review, per disc).
        (
            Screen::Library,
            ("discs-details", |app| {
                app.show_album(libri::lookup::fake::karajan(), false);
            }),
        ),
        (
            Screen::Library,
            ("discs-dialog", |app| discs_dialog(app, true)),
        ),
        (
            Screen::Library,
            ("discs-menu", |app| {
                use entry::tracks::Message as T;
                discs_dialog(app, false);
                track(app, T::ToggleDisc(entry::tracks::disc_key(app, 0)));
                track(app, T::Menu(Some(entry::tracks::disc_key(app, 1))));
            }),
        ),
        (
            Screen::Library,
            ("discs-removed", |app| {
                use entry::tracks::Message as T;
                discs_dialog(app, false);
                track(app, T::ToggleDisc(entry::tracks::disc_key(app, 0)));
                let named = entry::tracks::disc_key(app, 4);
                track(app, T::DiscName(named, "The Ninth".into()));
                let disc = entry::tracks::disc_key(app, 1);
                track(app, T::DiscName(disc, "Bonus tracks".into()));
                track(app, T::Rename(disc));
                track(app, T::RemoveDisc(entry::tracks::disc_key(app, 2)));
            }),
        ),
        // The second work heading removed: its tracks are under none, so an
        // empty heading without a ✕ parts them from the first work.
        (
            Screen::Library,
            ("discs-heading-removed", |app| {
                use entry::tracks::Message as T;
                discs_dialog(app, false);
                track(app, T::Remove(entry::tracks::row_key(app, 5)));
            }),
        ),
        (
            Screen::Library,
            ("discs-review", |app| {
                app.show_album(libri::lookup::fake::fame_monster(), true);
            }),
        ),
        (
            Screen::Library,
            ("tracks-own", |app| {
                albums(app, View::List);
                select(app, KIND_OF_BLUE);
                tracks_dialog(app);
                track(app, entry::tracks::Message::AddPasted);
                track(app, entry::tracks::Message::Save);
                let _ = app.update(Message::Entry(entry::Message::RateTrack {
                    album: KIND_OF_BLUE.into(),
                    title: "Blue in Green".into(),
                    track_id: None,
                    place: Default::default(),
                    rating: Some(9),
                }));
            }),
        ),
        (
            Screen::Library,
            ("details-status-menu", |app| {
                movies(app);
                select(app, BABY);
                let _ = app.update(Message::Entry(entry::Message::TogglePop(
                    DetailsPop::Status,
                )));
            }),
        ),
        (
            Screen::Library,
            ("edit-tag-menu", |app| {
                edit_baby_tags(app);
                picker(
                    app,
                    PickerMessage::Menu(Some(("clint-eastwood".into(), TagCategory::Directors))),
                );
            }),
        ),
        (
            Screen::Library,
            ("edit-tag-categories", |app| {
                edit_baby_tags(app);
                picker(app, PickerMessage::Categories("clint-eastwood".into()));
            }),
        ),
        (
            Screen::Library,
            ("edit-tag-add-to", |app| {
                edit_baby_tags(app);
                picker(app, PickerMessage::Query("freeman".into()));
            }),
        ),
        // The form's picker inside a long group: a search that names no
        // tag offers to create it, and one that names a tag of another
        // group lists it under that group.
        (
            Screen::Library,
            ("edit-tag-drill-create", |app| {
                app.library.force_long = true;
                edit_baby_tags(app);
                picker(app, PickerMessage::Drill(TagCategory::Genres));
                picker(app, PickerMessage::DrillQuery("gothic".into()));
            }),
        ),
        (
            Screen::Library,
            ("edit-tag-drill-elsewhere", |app| {
                app.library.force_long = true;
                edit_baby_tags(app);
                picker(app, PickerMessage::Drill(TagCategory::Genres));
                picker(app, PickerMessage::DrillQuery("cozy".into()));
            }),
        ),
        // Any tag under any group but Season (2026-12-20): a language
        // named in a movie's picker with its "+ Add to another category"
        // row, and the Categories dialog it opens taking Music genres too.
        (
            Screen::Library,
            ("edit-tag-add-to-any", |app| {
                edit_baby_tags(app);
                picker(app, PickerMessage::Query("french".into()));
            }),
        ),
        (
            Screen::Library,
            ("edit-tag-categories-shared", |app| {
                edit_baby_tags(app);
                picker(app, PickerMessage::AddElsewhere("french".into()));
                let _ = app.update(Message::Entry(entry::Message::CategoryDraft(
                    TagCategory::MusicGenres,
                )));
            }),
        ),
        (
            Screen::Library,
            ("edit-new-tag-two-categories", |app| {
                edit_baby_tags(app);
                picker(app, PickerMessage::Query("gothic".into()));
                let _ = app.update(Message::Entry(entry::Message::CreateTag));
                let _ = app.update(Message::Entry(entry::Message::NewTagCategory(
                    TagCategory::MusicGenres,
                )));
            }),
        ),
        // The optional Composers group on an album: among the picker's
        // groups while the library has composer tags, and a chip of the
        // New tag dialog once the group is active.
        (
            Screen::Library,
            ("edit-music-tag-picker-composers", |app| {
                composers(app);
                edit_album_tags(app);
            }),
        ),
        (
            Screen::Library,
            ("edit-music-new-tag-composers", |app| {
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::Composers(true),
                ));
                edit_album_tags(app);
                picker(app, PickerMessage::Query("arvo pärt".into()));
                let _ = app.update(Message::Entry(entry::Message::CreateTag));
                let _ = app.update(Message::Entry(entry::Message::NewTagCategory(
                    TagCategory::Composers,
                )));
            }),
        ),
        (
            Screen::Library,
            ("edit-show-tag-picker", |app| {
                let _ = app.update(Message::Library(library::Message::ShowType(Some(
                    MediaType::Shows,
                ))));
                let _ = app.update(Message::Entry(entry::Message::EditTags(
                    "shows/stranger-things-2016".into(),
                )));
            }),
        ),
        // Phase 1i: seasons, series (in the details pane) and the pages in
        // the content pane.
        (
            Screen::Library,
            ("shows-list", |app| show_type(app, MediaType::Shows)),
        ),
        (
            Screen::Library,
            ("anime-seasons", |app| {
                show_type(app, MediaType::Anime);
                select(app, FRIEREN);
            }),
        ),
        (
            Screen::Library,
            ("anime-season-menu", |app| {
                show_type(app, MediaType::Anime);
                select(app, FRIEREN);
                let _ = app.update(Message::Library(library::Message::SeasonMenu(Some(
                    SeasonMenu {
                        id: FRIEREN.into(),
                        season: 2,
                        in_page: false,
                    },
                ))));
            }),
        ),
        (
            Screen::Library,
            ("show-many-seasons", |app| {
                many_seasons(app);
                show_type(app, MediaType::Shows);
                select(app, STRANGER);
            }),
        ),
        (
            Screen::Library,
            ("page-all-seasons", |app| {
                many_seasons(app);
                show_type(app, MediaType::Shows);
                select(app, STRANGER);
                open_page(
                    app,
                    Page::Seasons {
                        id: STRANGER.into(),
                    },
                );
            }),
        ),
        (
            Screen::Library,
            ("page-season-weekly", |app| {
                set_seasons(
                    app,
                    FRIEREN,
                    vec![
                        season(1, "2023-09-29", Some(EntryStatus::Done)),
                        season(2, "2026-09-24", Some(EntryStatus::InProgress)),
                    ],
                );
                show_type(app, MediaType::Anime);
                select(app, FRIEREN);
                open_page(
                    app,
                    Page::Season {
                        id: FRIEREN.into(),
                        number: 2,
                    },
                );
            }),
        ),
        (
            Screen::Library,
            ("page-season-all-out", |app| {
                show_type(app, MediaType::Anime);
                select(app, FRIEREN);
                open_page(
                    app,
                    Page::Season {
                        id: FRIEREN.into(),
                        number: 1,
                    },
                );
            }),
        ),
        (
            Screen::Library,
            ("show-one-season", |app| {
                show_type(app, MediaType::Shows);
                select(app, STRANGER);
            }),
        ),
        (
            Screen::Library,
            ("show-season-announced", |app| {
                announced(app, None);
                show_type(app, MediaType::Shows);
                select(app, STRANGER);
            }),
        ),
        (
            Screen::Library,
            ("season-dropped", |app| {
                announced(app, Some(EntryStatus::Want));
                show_type(app, MediaType::Shows);
                select(app, STRANGER);
                app.dialog = Some(entry::Dialog::SeasonDropped {
                    id: STRANGER.into(),
                    season: 2,
                });
            }),
        ),
        (
            Screen::Library,
            ("movies-series-row", |app| {
                app.library.force_long = true;
                show_type(app, MediaType::Movies);
                let _ = app.update(Message::Library(library::Message::Sort(Sort::YearOldest)));
            }),
        ),
        (
            Screen::Library,
            ("movies-series-grid", |app| {
                app.library.force_long = true;
                show_type(app, MediaType::Movies);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
            }),
        ),
        (
            Screen::Library,
            ("movie-in-series", |app| {
                show_type(app, MediaType::Movies);
                select(app, FELLOWSHIP);
            }),
        ),
        (
            Screen::Library,
            ("series-pane", |app| {
                app.library.force_long = true;
                show_type(app, MediaType::Movies);
                open_series(app, MediaType::Movies, "The Lord of the Rings", None);
            }),
        ),
        (
            Screen::Library,
            ("series-part", |app| {
                app.library.force_long = true;
                show_type(app, MediaType::Movies);
                open_series(app, MediaType::Movies, "The Lord of the Rings", None);
                let _ = app.update(Message::Library(library::Message::OpenSeriesPart(
                    FELLOWSHIP.into(),
                )));
            }),
        ),
        (
            Screen::Library,
            ("series-cover", |app| {
                show_type(app, MediaType::Movies);
                open_series(app, MediaType::Movies, "The Lord of the Rings", None);
                let _ = app.update(Message::Library(library::Message::OpenSeriesCover(
                    MediaType::Movies,
                    "The Lord of the Rings".into(),
                )));
            }),
        ),
        (
            Screen::Library,
            ("book-long-series", |app| {
                show_type(app, MediaType::Books);
                select(app, BERSERK_43);
            }),
        ),
        (
            Screen::Library,
            ("series-all-volumes", |app| {
                show_type(app, MediaType::Books);
                select(app, BERSERK_43);
                open_series(app, MediaType::Books, "Berserk", Some(BERSERK_43));
            }),
        ),
        (
            Screen::Library,
            ("edit-book-series", |app| {
                show_type(app, MediaType::Books);
                let _ = app.update(Message::Entry(entry::Message::Edit(BERSERK_43.into())));
            }),
        ),
        (
            Screen::Library,
            ("edit-anime-seasons", |app| {
                show_type(app, MediaType::Anime);
                let _ = app.update(Message::Entry(entry::Message::Edit(FRIEREN.into())));
            }),
        ),
        (
            Screen::Library,
            ("edit-anime-season-menu", |app| {
                show_type(app, MediaType::Anime);
                let _ = app.update(Message::Entry(entry::Message::Edit(FRIEREN.into())));
                let _ = app.update(Message::Entry(entry::Message::FormSeasonMenu(Some(2))));
            }),
        ),
        // Split into: the dialog over Edit, for an anime series (with
        // the TMDB show field under the seasons) and for a show.
        (
            Screen::Library,
            ("edit-split-into", |app| {
                show_type(app, MediaType::Anime);
                let _ = app.update(Message::Entry(entry::Message::Edit(FRIEREN.into())));
                let _ = app.update(Message::Entry(entry::Message::OpenSplit));
                let _ = app.update(Message::Entry(entry::Message::SelectSplit(1)));
            }),
        ),
        (
            Screen::Library,
            ("edit-split-into-by-hand", |app| {
                show_type(app, MediaType::Anime);
                let _ = app.update(Message::Entry(entry::Message::Edit(FRIEREN.into())));
                let _ = app.update(Message::Entry(entry::Message::OpenSplit));
                let _ = app.update(Message::Entry(entry::Message::SelectSplit(3)));
            }),
        ),
        (
            Screen::Library,
            ("edit-show-seasons", |app| {
                show_type(app, MediaType::Shows);
                let _ = app.update(Message::Entry(entry::Message::Edit(SEVERANCE.into())));
            }),
        ),
        (
            Screen::Library,
            ("edit-show-split-into", |app| {
                show_type(app, MediaType::Shows);
                let _ = app.update(Message::Entry(entry::Message::Edit(SEVERANCE.into())));
                let _ = app.update(Message::Entry(entry::Message::OpenSplit));
            }),
        ),
        // Phase 1j: the Add and Edit dialog's lookup pane, cover and platform.
        (
            Screen::Library,
            ("add-game-from-match", |app| {
                add_from(app, MediaType::Games, "castlevania")
            }),
        ),
        (
            Screen::Library,
            ("add-game-on-platform", |app| {
                show_type(app, MediaType::Games);
                let _ = app.update(Message::Entry(entry::Message::Add));
                let _ = app.update(Message::Entry(entry::Message::Type(MediaType::Games)));
                let _ = app.update(Message::Entry(entry::Message::PickPlatform(Some(
                    "Super Nintendo".into(),
                ))));
                let _ = app.update(Message::Entry(entry::Message::Query(
                    "street fighter".into(),
                )));
                let _ = app.update(Message::Entry(entry::Message::Pick(0)));
            }),
        ),
        (
            Screen::Library,
            ("add-platform-picker", |app| {
                show_type(app, MediaType::Games);
                let _ = app.update(Message::Entry(entry::Message::Add));
                let _ = app.update(Message::Entry(entry::Message::Type(MediaType::Games)));
                let _ = app.update(Message::Entry(entry::Message::Query(
                    "street fighter".into(),
                )));
                let _ = app.update(Message::Entry(entry::Message::TogglePlatformPicker));
            }),
        ),
        (
            Screen::Library,
            ("add-platform-picker-searching", |app| {
                show_type(app, MediaType::Games);
                let _ = app.update(Message::Entry(entry::Message::Add));
                let _ = app.update(Message::Entry(entry::Message::Type(MediaType::Games)));
                let _ = app.update(Message::Entry(entry::Message::Query(
                    "street fighter".into(),
                )));
                let _ = app.update(Message::Entry(entry::Message::TogglePlatformPicker));
                let _ = app.update(Message::Entry(entry::Message::PlatformQuery("snes".into())));
            }),
        ),
        (
            Screen::Library,
            ("add-movie-actors", |app| {
                add_from(app, MediaType::Movies, "weapons")
            }),
        ),
        (
            Screen::Library,
            ("add-show-streaming", |app| {
                add_from(app, MediaType::Shows, "adolescence")
            }),
        ),
        (
            Screen::Library,
            ("add-book-ebook-year", |app| {
                add_from(app, MediaType::Books, "a christmas carol")
            }),
        ),
        (
            Screen::Library,
            ("add-looking-up", |app| {
                add_in_state(app, LookupState::Loading)
            }),
        ),
        (
            Screen::Library,
            ("add-offline", |app| add_in_state(app, LookupState::Offline)),
        ),
        (
            Screen::Library,
            ("add-not-set-up", |app| {
                add_in_state(app, LookupState::NotSetUp)
            }),
        ),
        (
            Screen::Library,
            ("add-partial", |app| add_in_state(app, LookupState::Partial)),
        ),
        (
            Screen::Library,
            ("add-partial-none", |app| {
                add_in_state(app, LookupState::PartialNone)
            }),
        ),
        // The music lookup (mockup 2026-11-08, "Add: music, …").
        (
            Screen::Library,
            ("add-music-albums", |app| {
                music_lookup(app, "ghost", false, None)
            }),
        ),
        (
            Screen::Library,
            ("add-music-songs", |app| {
                music_lookup(app, "ghost", true, None)
            }),
        ),
        (
            Screen::Library,
            ("add-music-artist-albums", |app| {
                music_lookup(app, "ghost", false, Some(0))
            }),
        ),
        (
            Screen::Library,
            ("add-music-artist-songs", |app| {
                music_lookup(app, "ghost", true, Some(0));
                if let Some(entry::Dialog::Form(form)) = &mut app.dialog {
                    form.music.loading_more = true;
                }
            }),
        ),
        // Extended search (mockup 2026-11-15 and 2026-11-22, "Add: music,
        // match not shown (Try extended search)", "… extended search
        // running", "… extended search results").
        (
            Screen::Library,
            ("add-music-extended-link", |app| {
                music_lookup(app, "ghost", false, None)
            }),
        ),
        (
            Screen::Library,
            ("add-music-extended-link-running", |app| {
                music_lookup(app, "ghost", false, None);
                extended_running(app);
            }),
        ),
        (
            Screen::Library,
            ("add-music-extended-artist", |app| {
                music_lookup(app, "oats in the water ben howard", true, None);
                let _ = app.update(Message::Entry(entry::Message::ExtendedSearch));
                let _ = app.update(Message::Entry(entry::Message::OpenArtist(0)));
            }),
        ),
        (
            Screen::Library,
            ("add-music-extended-button", |app| {
                music_lookup(app, "oats in the water ben howard", true, None)
            }),
        ),
        (
            Screen::Library,
            ("add-music-extended-button-running", |app| {
                music_lookup(app, "oats in the water ben howard", true, None);
                extended_running(app);
            }),
        ),
        (
            Screen::Library,
            ("add-music-extended-results", |app| {
                music_lookup(app, "oats in the water ben howard", true, None);
                let _ = app.update(Message::Entry(entry::Message::ExtendedSearch));
            }),
        ),
        // The song search (FigCraft 2026-12-21: "Add › Song, results",
        // "Add › Song, versions", "Add › Music, all songs, filter").
        (
            Screen::Library,
            ("add-song-results", |app| {
                show_type(app, MediaType::Music);
                let _ = app.update(Message::Entry(entry::Message::Add));
                let _ = app.update(Message::Entry(entry::Message::Type(MediaType::Music)));
                let _ = app.update(Message::Entry(entry::Message::Query("dreams".into())));
                let _ = app.update(Message::Entry(entry::Message::Kind(EntryKind::Song)));
            }),
        ),
        (
            Screen::Library,
            ("add-song-versions", |app| {
                music_lookup(app, "dreams", true, None);
                let _ = app.update(Message::Entry(entry::Message::OpenVersions(0)));
            }),
        ),
        (
            Screen::Library,
            ("add-music-all-songs-filter", |app| {
                music_lookup(app, "fleetwood mac", true, Some(0));
                let _ = app.update(Message::Entry(entry::Message::SongFilter("dreams".into())));
                let _ = app.update(Message::Entry(entry::Message::Pick(0)));
            }),
        ),
        // The same lists while they are not whole (mockup: "Add › Song,
        // results, checking", "Add › Song, versions, checking", "Add ›
        // Music, all songs, loading"), held since the fake answers at
        // once.
        (
            Screen::Library,
            ("add-song-results-checking", |app| {
                music_lookup(app, "dreams", true, None);
                let held = Some(entry::Held::Checking);
                let _ = app.update(Message::Entry(entry::Message::HoldSongs(held)));
            }),
        ),
        (
            Screen::Library,
            ("add-song-versions-checking", |app| {
                music_lookup(app, "dreams", true, None);
                let _ = app.update(Message::Entry(entry::Message::OpenVersions(0)));
                let held = Some(entry::Held::Checking);
                let _ = app.update(Message::Entry(entry::Message::HoldSongs(held)));
                let _ = app.update(Message::Entry(entry::Message::Pick(0)));
            }),
        ),
        (
            Screen::Library,
            ("add-music-all-songs-loading", |app| {
                music_lookup(app, "fleetwood mac", true, Some(0));
                let _ = app.update(Message::Entry(entry::Message::SongFilter("dreams".into())));
                let held = Some(entry::Held::Loading {
                    loaded: 180,
                    total: 412,
                });
                let _ = app.update(Message::Entry(entry::Message::HoldSongs(held)));
                let _ = app.update(Message::Entry(entry::Message::Pick(0)));
            }),
        ),
        // The music overlap question (mockup: Library › Add: a song from
        // a saved album, Add: an album with saved songs).
        (
            Screen::Library,
            ("add-song-from-saved-album", |app| {
                use entry::Message as E;
                show_type(app, MediaType::Music);
                for message in [
                    E::Add,
                    E::Type(MediaType::Music),
                    E::Kind(EntryKind::Song),
                    E::Title("Angry Chair".into()),
                    E::Creator("Alice in Chains".into()),
                    E::Album("Dirt".into()),
                    E::Rate(Some(9)),
                    E::Save,
                ] {
                    let _ = app.update(Message::Entry(message));
                }
            }),
        ),
        (
            Screen::Library,
            ("add-song-from-saved-album-replace", |app| {
                use entry::Message as E;
                show_type(app, MediaType::Music);
                for message in [
                    E::Add,
                    E::Type(MediaType::Music),
                    E::Kind(EntryKind::Song),
                    E::Title("Angry Chair".into()),
                    E::Creator("Alice in Chains".into()),
                    E::Album("Dirt".into()),
                    E::Rate(Some(9)),
                    E::Save,
                    E::ReplacePick(entry::ReplaceChoice::Replace),
                ] {
                    let _ = app.update(Message::Entry(message));
                }
            }),
        ),
        (
            Screen::Library,
            ("add-album-with-saved-songs", |app| {
                use entry::Message as E;
                show_type(app, MediaType::Music);
                for message in [
                    E::Add,
                    E::Type(MediaType::Music),
                    E::Title("Bad Music for Bad People".into()),
                    E::Creator("The Cramps".into()),
                    E::Save,
                ] {
                    let _ = app.update(Message::Entry(message));
                }
            }),
        ),
        (
            Screen::Library,
            ("add-no-matches", |app| {
                show_type(app, MediaType::Games);
                let _ = app.update(Message::Entry(entry::Message::Add));
                let _ = app.update(Message::Entry(entry::Message::Type(MediaType::Games)));
                let _ = app.update(Message::Entry(entry::Message::Query("zork".into())));
            }),
        ),
        (
            Screen::Library,
            ("edit-look-up-again", |app| {
                show_type(app, MediaType::Books);
                let _ = app.update(Message::Entry(entry::Message::Edit(
                    "books/dracula-1897".into(),
                )));
                let _ = app.update(Message::Entry(entry::Message::LookAgain));
                let _ = app.update(Message::Entry(entry::Message::Pick(0)));
            }),
        ),
        (
            Screen::Library,
            ("edit-cover-from-other", |app| {
                show_type(app, MediaType::Books);
                let _ = app.update(Message::Entry(entry::Message::Edit(
                    "books/dracula-1897".into(),
                )));
                let _ = app.update(Message::Entry(entry::Message::LookAgain));
                let _ = app.update(Message::Entry(entry::Message::Pick(0)));
                let _ = app.update(Message::Entry(entry::Message::CancelLookAgain));
                let _ = app.update(Message::Entry(entry::Message::PickCover(Some(
                    "itunes:498187584".into(),
                ))));
            }),
        ),
        (
            Screen::Library,
            ("edit-pick-cover", |app| {
                show_type(app, MediaType::Books);
                let _ = app.update(Message::Entry(entry::Message::Edit(
                    "books/dracula-1897".into(),
                )));
                let _ = app.update(Message::Entry(entry::Message::LookAgain));
                let _ = app.update(Message::Entry(entry::Message::Pick(0)));
                let _ = app.update(Message::Entry(entry::Message::CancelLookAgain));
                let _ = app.update(Message::Entry(entry::Message::OpenCover));
            }),
        ),
        // An album's edit sheet: square thumbnails in the lookup, the
        // square cover, and Pick a cover's square tiles.
        (
            Screen::Library,
            ("edit-album-look-again", |app| {
                albums(app, View::Grid);
                let _ = app.update(Message::Entry(entry::Message::Edit(DIRT.into())));
                let _ = app.update(Message::Entry(entry::Message::LookAgain));
                // The fake's one album.
                let _ = app.update(Message::Entry(entry::Message::Query("mezzanine".into())));
                let _ = app.update(Message::Entry(entry::Message::Pick(0)));
            }),
        ),
        (
            Screen::Library,
            ("edit-album-pick-cover", |app| {
                albums(app, View::Grid);
                let _ = app.update(Message::Entry(entry::Message::Edit(DIRT.into())));
                let _ = app.update(Message::Entry(entry::Message::LookAgain));
                let _ = app.update(Message::Entry(entry::Message::Query("mezzanine".into())));
                let _ = app.update(Message::Entry(entry::Message::Pick(0)));
                let _ = app.update(Message::Entry(entry::Message::CancelLookAgain));
                let _ = app.update(Message::Entry(entry::Message::OpenCover));
            }),
        ),
        (Screen::Plans, ("plans", nothing)),
        // The plan dialog's Dates field (2026-12-12): empty, set on Edit
        // plan (the header's range follows it after Save), and with its
        // calendar open on New plan.
        (
            Screen::Plans,
            ("plan-new", |app| {
                let _ = app.update(Message::Plans(plans::Message::NewPlan));
            }),
        ),
        (
            Screen::Plans,
            ("plan-edit-dates", |app| {
                let day = |text| libri::model::Date::parse(text).unwrap();
                let plans = |app: &mut App, message| {
                    let _ = app.update(Message::Plans(message));
                };
                plans(app, plans::Message::ShowPlan("christmas-2026".into()));
                plans(app, plans::Message::EditPlan);
                plans(app, plans::Message::PickDate(day("2026-12-01")));
                plans(app, plans::Message::PickDate(day("2026-12-26")));
                plans(app, plans::Message::Save);
                plans(app, plans::Message::EditPlan);
            }),
        ),
        (
            Screen::Plans,
            ("plan-new-dates", |app| {
                let day = |text| libri::model::Date::parse(text).unwrap();
                let plans = |app: &mut App, message| {
                    let _ = app.update(Message::Plans(message));
                };
                plans(app, plans::Message::NewPlan);
                plans(app, plans::Message::Name("Summer reading".into()));
                plans(app, plans::Message::Year("2027".into()));
                plans(app, plans::Message::PickDate(day("2027-06-21")));
                plans(app, plans::Message::PickDate(day("2027-06-30")));
                plans(app, plans::Message::ToggleDates);
            }),
        ),
        // Halloween 2026 is the fixture's timeline plan.
        (
            Screen::Plans,
            ("plan-timeline", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowPlan(
                    "halloween-2026".into(),
                )));
            }),
        ),
        // The plan page's panel (2026-11-14): the header is the same on
        // both tabs; the All tab's glance and its popover, a title's
        // details pinned, and the drawer while unpinned.
        (
            Screen::Plans,
            ("plan-all", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowCollection(
                    "halloween-2026".into(),
                )));
            }),
        ),
        (
            Screen::Plans,
            ("plan-all-covers", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowCollection(
                    "halloween-2026".into(),
                )));
                let _ = app.update(Message::Plans(plans::Message::SetCovers(true)));
            }),
        ),
        (
            Screen::Plans,
            ("plan-all-seeall", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowCollection(
                    "halloween-2026".into(),
                )));
                let _ = app.update(Message::Plans(plans::Message::ToggleGlancePop(
                    plans::GlancePop::Left,
                )));
            }),
        ),
        (
            Screen::Plans,
            ("plan-all-entry", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowCollection(
                    "halloween-2026".into(),
                )));
                let _ = app.update(Message::Plans(plans::Message::Select(
                    "movies/the-thing-1982".into(),
                )));
            }),
        ),
        (
            Screen::Plans,
            ("plan-entry", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowPlan(
                    "halloween-2026".into(),
                )));
                let _ = app.update(Message::Plans(plans::Message::Select(
                    "movies/the-thing-1982".into(),
                )));
            }),
        ),
        (
            Screen::Plans,
            ("plan-drawer", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowPlan(
                    "halloween-2026".into(),
                )));
                let _ = app.update(Message::Plans(plans::Message::TogglePanel));
                let _ = app.update(Message::Plans(plans::Message::Select(
                    "movies/the-thing-1982".into(),
                )));
            }),
        ),
        (
            Screen::Plans,
            ("plan-unpinned", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowCollection(
                    "halloween-2026".into(),
                )));
                let _ = app.update(Message::Plans(plans::Message::TogglePanel));
            }),
        ),
        (
            Screen::Plans,
            ("plan-note-draft", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowPlan(
                    "christmas-2026".into(),
                )));
                let _ = app.update(Message::Plans(plans::Message::Select(
                    "movies/die-hard-1988".into(),
                )));
                let _ = app.update(Message::Plans(plans::Message::ItemNote(
                    "Christmas Eve, with the family".into(),
                )));
            }),
        ),
        // A plan's right-click menu in All plans, the plan finished with
        // its toast, and a finished plan's page and dialog.
        (
            Screen::Plans,
            ("plan-menu", |app| {
                let target = MenuTarget::Plan("christmas-2026".into());
                menu(app, target, (760.0, 330.0), None);
            }),
        ),
        (Screen::Plans, ("plan-finished-toast", finish_christmas)),
        (
            Screen::Plans,
            ("plan-finished", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowPlan(
                    "halloween-2025".into(),
                )));
            }),
        ),
        (
            Screen::Plans,
            ("plan-finished-edit", |app| {
                let edit = plans::Message::Edit("christmas-2026".into());
                let _ = app.update(Message::Plans(edit));
                finish_christmas(app);
            }),
        ),
        // A plan row's right-click menu, on This plan and (for a title
        // outside the plan) on All, and the Undo toast after a removal.
        (
            Screen::Plans,
            ("plan-row-menu", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowPlan(
                    "christmas-2026".into(),
                )));
                let target = MenuTarget::PlanRow {
                    plan: "christmas-2026".into(),
                    entry: "movies/klaus-2019".into(),
                };
                menu(app, target, (520.0, 250.0), Some(library::menu::Sub::Move));
            }),
        ),
        (
            Screen::Plans,
            ("plan-all-menu", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowCollection(
                    "halloween-2026".into(),
                )));
                let outside = {
                    let library = app.repo.library();
                    let plan = library.plan("halloween-2026").unwrap();
                    let found = library.entries.iter().find(|entry| {
                        plan.item_for(&entry.id).is_none()
                            && plan.tags.iter().any(|tag| entry.tags.contains(tag))
                    });
                    found.map(|entry| entry.id.clone())
                };
                if let Some(entry) = outside {
                    let target = MenuTarget::PlanRow {
                        plan: "halloween-2026".into(),
                        entry,
                    };
                    menu(app, target, (560.0, 420.0), None);
                }
            }),
        ),
        (
            Screen::Plans,
            ("plan-removed-toast", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowPlan(
                    "christmas-2026".into(),
                )));
                let _ = app.update(Message::Plans(plans::Message::DropItem(
                    "movies/klaus-2019".into(),
                )));
            }),
        ),
        // The same menu and toast under the pointer, and a dropdown's row
        // (`HOVERED` says on what).
        (
            Screen::Plans,
            ("plan-row-menu-hover", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowPlan(
                    "christmas-2026".into(),
                )));
                let target = MenuTarget::PlanRow {
                    plan: "christmas-2026".into(),
                    entry: "movies/klaus-2019".into(),
                };
                menu(app, target, (520.0, 250.0), None);
            }),
        ),
        (
            Screen::Plans,
            ("plan-removed-toast-hover", |app| {
                let _ = app.update(Message::Plans(plans::Message::ShowPlan(
                    "christmas-2026".into(),
                )));
                let _ = app.update(Message::Plans(plans::Message::DropItem(
                    "movies/klaus-2019".into(),
                )));
            }),
        ),
        (
            Screen::Library,
            ("sort-menu-hover", |app| {
                movies(app);
                let _ = app.update(Message::Library(library::Message::Toggle(
                    library::Popup::Sort,
                )));
            }),
        ),
        // Library source › Library data: the row with its count, the page
        // and its dialogs, and Home's toast.
        (
            Screen::Settings,
            ("settings-library-data", |app| library_data(app, "settings")),
        ),
        (
            Screen::Settings,
            ("library-data", |app| library_data(app, "page")),
        ),
        (
            Screen::Settings,
            ("library-data-review", |app| library_data(app, "review")),
        ),
        (
            Screen::Settings,
            ("library-data-broken", |app| library_data(app, "broken")),
        ),
        (
            Screen::Settings,
            ("library-data-broken-details", |app| {
                library_data(app, "details")
            }),
        ),
        (
            Screen::Settings,
            ("library-data-broken-show", |app| library_data(app, "show")),
        ),
        (
            Screen::Settings,
            ("library-data-relinked", |app| library_data(app, "relinked")),
        ),
        (
            Screen::Settings,
            ("library-data-stopped", |app| library_data(app, "stopped")),
        ),
        (
            Screen::Library,
            ("library-data-nudge", |app| library_data(app, "nudge")),
        ),
        // Library data › Your covers: the group, the check's hits and
        // the unused files.
        (
            Screen::Settings,
            ("settings-covers", |app| {
                own_covers(app);
                let _ = app.show_links("page");
                show_own(app, BABY, STEELBOOK, true);
                show_own(app, DRACULA, "books/dracula-1897.first-edition.jpg", false);
            }),
        ),
        // The Artist photos row while the fetch runs, and after Apple
        // stopped answering (the mockup's numbers).
        (
            Screen::Settings,
            ("settings-covers-photos", |app| {
                own_covers(app);
                let _ = app.show_links("page");
                app.photos.look = Some(libri::covers::backfill::Look::Fetching);
            }),
        ),
        (
            Screen::Settings,
            ("settings-covers-photos-stopped", |app| {
                own_covers(app);
                let _ = app.show_links("page");
                app.photos.look = Some(libri::covers::backfill::Look::Stopped);
            }),
        ),
        // The sharper photos on offer, and while they are fetched (the
        // mockup's numbers).
        (
            Screen::Settings,
            ("settings-covers-photos-sharper", |app| {
                own_covers(app);
                let _ = app.show_links("page");
                app.photos.look = Some(libri::covers::backfill::Look::Sharper);
            }),
        ),
        (
            Screen::Settings,
            ("settings-covers-photos-sharpening", |app| {
                own_covers(app);
                let _ = app.show_links("page");
                app.photos.look = Some(libri::covers::backfill::Look::Sharpening);
            }),
        ),
        (
            Screen::Settings,
            ("settings-covers-found", |app| {
                own_covers(app);
                let _ = app.show_links("page");
                show_own(app, BABY, STEELBOOK, false);
                show_own(app, DRACULA, "books/dracula-1897.first-edition.jpg", false);
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::Covers(
                        libri::screens::your_covers::Message::Check,
                    ),
                ));
            }),
        ),
        (
            Screen::Settings,
            ("settings-covers-unused", |app| {
                own_covers(app);
                let _ = app.show_links("page");
                show_own(app, BABY, STEELBOOK, true);
                let _ = app.update(Message::Settings(
                    libri::screens::settings::Message::Covers(
                        libri::screens::your_covers::Message::Review,
                    ),
                ));
            }),
        ),
        (Screen::Settings, ("settings", nothing)),
        (
            Screen::Settings,
            ("settings-flat", |app| app.settings.flat = true),
        ),
        // The search: a ✕ and the accent outline while it holds text,
        // and the tags it names as chips after the status chips.
        (
            Screen::Library,
            ("search-tags", |app| {
                albums(app, View::Grid);
                search(app, "ro");
            }),
        ),
        (
            Screen::Library,
            ("search-tags-picked", |app| {
                albums(app, View::Grid);
                search(app, "ro");
                let pick = library::Message::ToggleTag("rock".into(), None);
                let _ = app.update(Message::Library(pick));
            }),
        ),
        (
            Screen::Library,
            ("search-tags-artists", |app| {
                show_type(app, MediaType::Music);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                search(app, "ro");
            }),
        ),
        (
            Screen::Library,
            ("search-tags-everything", |app| search(app, "an")),
        ),
        // The right-click menu: on a title in the grid, with each of its
        // submenus, on a song's row, an artist, a series and on Home.
        (
            Screen::Library,
            ("menu-title", |app| {
                show_type(app, MediaType::Movies);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                menu(app, MenuTarget::Entry(BABY.into()), (548.0, 236.0), None);
            }),
        ),
        (
            Screen::Library,
            ("menu-status", |app| {
                show_type(app, MediaType::Movies);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                let sub = Some(library::menu::Sub::Status);
                menu(app, MenuTarget::Entry(BABY.into()), (548.0, 236.0), sub);
            }),
        ),
        (
            Screen::Library,
            ("menu-plan", |app| {
                show_type(app, MediaType::Movies);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                let sub = Some(library::menu::Sub::Plan);
                menu(app, MenuTarget::Entry(BABY.into()), (1300.0, 620.0), sub);
            }),
        ),
        (
            Screen::Library,
            ("menu-song", |app| {
                show_type(app, MediaType::Music);
                let songs = library::Message::MusicTab(library::MusicTab::Songs);
                let _ = app.update(Message::Library(songs));
                let song = "music/bad-moon-rising-creedence-clearwater-revival";
                menu(app, MenuTarget::Entry(song.into()), (620.0, 300.0), None);
            }),
        ),
        (
            Screen::Library,
            ("menu-artist", |app| {
                show_type(app, MediaType::Music);
                let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                let artist = MenuTarget::Artist("The Pogues".into());
                menu(app, artist, (900.0, 250.0), None);
            }),
        ),
        (
            Screen::Library,
            ("menu-series", |app| {
                app.library.force_long = true;
                show_type(app, MediaType::Books);
                let series = MenuTarget::Series {
                    media: MediaType::Books,
                    name: "Berserk".into(),
                };
                menu(app, series, (930.0, 250.0), None);
            }),
        ),
        (
            Screen::Library,
            ("menu-home", |app| {
                menu(app, MenuTarget::Entry(BABY.into()), (700.0, 300.0), None);
            }),
        ),
    ];

    // `LIBRI_SHOT=settings` renders only the variants whose name contains it.
    let only = std::env::var("LIBRI_SHOT").ok();
    let themes = match std::env::var("LIBRI_SHOT_THEME") {
        Ok(names) => names
            .split(',')
            .map(|name| {
                // "mocha" names Catppuccin Mocha.
                let name = name.trim().to_lowercase();
                Theme::ALL
                    .into_iter()
                    .find(|theme| {
                        theme
                            .label()
                            .to_lowercase()
                            .split_whitespace()
                            .any(|word| word == name)
                    })
                    .unwrap_or_else(|| panic!("no theme {name}"))
            })
            .collect(),
        Err(_) => vec![Theme::Graphite, Theme::Light, Theme::Glass],
    };
    let flat = std::env::var_os("LIBRI_SHOT_FLAT").is_some();
    for (screen, (name, change)) in variants {
        if only
            .as_ref()
            .is_some_and(|only| !name.contains(only.as_str()))
        {
            continue;
        }
        for &theme in &themes {
            let mut app = App::new(screen);
            app.settings.theme = ThemeChoice::Fixed(theme);
            app.settings.flat = flat;
            // The fixture's dates are set around this day.
            app.today = Date::parse("2026-10-19").unwrap();
            change(&mut app);
            // Settings is taller than the window; capture all of it.
            let size = if screen == Screen::Settings && !name.starts_with("library-data") {
                iced::Size::new(app::WINDOW_SIZE.width, 3200.0)
            } else {
                app::WINDOW_SIZE
            };
            let mut ui = iced_test::Simulator::with_size(app::settings(), size, app.view());
            let iced_theme = app.tokens().iced_theme();
            if screen == Screen::Settings
                || ["cover-pick", "match-"]
                    .iter()
                    .any(|shows| name.starts_with(shows))
            {
                // iced decodes images (the About logos, the owner's own
                // covers) on a worker thread and asks for a redraw when
                // they are ready, which the headless shell ignores: render
                // once, wait, then take the capture.
                let _ = ui.snapshot(&iced_theme).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            if name.ends_with("-tooltip") {
                // A tooltip opens half a second after the pointer comes.
                let line = ui.find("/ 10").expect("the public rating").bounds();
                let moved = || {
                    [iced::Event::Mouse(iced::mouse::Event::CursorMoved {
                        position: line.center(),
                    })]
                };
                ui.point_at(line.center());
                let _ = ui.simulate(moved());
                std::thread::sleep(std::time::Duration::from_millis(600));
                let _ = ui.simulate(moved());
            }
            if let Some((_, words)) = HOVERED.iter().find(|(shot, _)| *shot == name) {
                let at = ui.find(*words).expect("what is hovered").bounds().center();
                ui.point_at(at);
                let _ = ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
                    position: at,
                })]);
            }
            let snapshot = ui.snapshot(&iced_theme).unwrap();

            // `matches_image` writes the file when it is missing and adds the
            // renderer to the name ("library-light-wgpu.png").
            let style = if flat { "-flat" } else { "" };
            let theme_name = theme.label().to_lowercase().replace(' ', "-");
            let name = format!("{name}-{theme_name}{style}");
            let path = folder.join(format!("{name}.png"));
            let written = folder.join(format!("{name}-wgpu.png"));
            let _ = std::fs::remove_file(&written);
            snapshot.matches_image(&path).unwrap();
            assert!(written.exists() || path.exists(), "no capture for {name}");
        }
    }
}

/// The accent picker's picks: Home, Settings › Appearance and a plan open
/// (a plain one and a seasonal one) in Light and Graphite with Soft Green,
/// Pastel Mauve, Vivid Amber and Mono, to `screenshots/accents/`; with `LIBRI_SHOT_ACCENTS=all` every accent instead,
/// on Home, the movies (the grid with a title open) and the music (the
/// albums with one open).
/// Every icon, large, in the ink of Graphite and of Light, to
/// `screenshots/icons/`: for a change to the SVG renderer
/// (`vendor/iced_wgpu`), whose captures before and after must be the
/// same to the byte.
#[test]
#[ignore = "renders every icon to screenshots/icons/; run with --ignored"]
fn capture_the_icons() {
    use iced::widget::{column, container, row};
    on_the_gpu();
    let folder = PathBuf::from("screenshots/icons");
    std::fs::create_dir_all(&folder).unwrap();
    for (name, theme) in [("graphite", Theme::Graphite), ("light", Theme::Light)] {
        let mut app = App::new(Screen::Library);
        app.settings.theme = ThemeChoice::Fixed(theme);
        let tokens = app.tokens();
        let sheet = |size: f32| {
            let rows = libri::ui::Icon::ALL.chunks(7).map(|icons| {
                let icons = icons
                    .iter()
                    .map(|&which| libri::ui::icon::<()>(which, size, tokens.text));
                row(icons).spacing(16).into()
            });
            column(rows).spacing(16)
        };
        let sheets = column![sheet(64.0), sheet(16.0), sheet(13.0)].spacing(32);
        let page: iced::Element<'_, ()> = container(sheets).padding(32).into();
        let mut ui =
            iced_test::Simulator::with_size(app::settings(), iced::Size::new(640.0, 640.0), page);
        let iced_theme = tokens.iced_theme();
        // Twice: the first draw only asks for the icons.
        let _ = ui.snapshot(&iced_theme).unwrap();
        let snapshot = ui.snapshot(&iced_theme).unwrap();
        // `matches_image` adds the renderer to the name.
        let path = folder.join(format!("icons-{name}.png"));
        let written = folder.join(format!("icons-{name}-wgpu.png"));
        let _ = std::fs::remove_file(&written);
        snapshot.matches_image(&path).unwrap();
        assert!(written.exists(), "no capture for {name}");
    }
    // The SVG renderer knows the bundled Figtree and no other font: a
    // text in Figtree is drawn, one in a font of the system's is not.
    let svg = |family: &str| {
        let file = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="60" viewBox="0 0 300 60"><text x="8" y="42" font-family="{family}" font-size="36" font-weight="700" fill="#202020">{family}</text></svg>"##
        );
        iced::widget::svg(iced::widget::svg::Handle::from_memory(file.into_bytes()))
            .width(300)
            .height(60)
    };
    let page: iced::Element<'_, ()> = container(column![svg("Figtree"), svg("DejaVu Sans")])
        .padding(32)
        .into();
    let mut ui =
        iced_test::Simulator::with_size(app::settings(), iced::Size::new(364.0, 184.0), page);
    let mut light = App::new(Screen::Library);
    light.settings.theme = ThemeChoice::Fixed(Theme::Light);
    let iced_theme = light.tokens().iced_theme();
    let _ = ui.snapshot(&iced_theme).unwrap();
    let snapshot = ui.snapshot(&iced_theme).unwrap();
    let written = folder.join("svg-text-wgpu.png");
    let _ = std::fs::remove_file(&written);
    snapshot.matches_image(folder.join("svg-text.png")).unwrap();
    assert!(written.exists(), "no capture for the SVG text");
}

#[test]
#[ignore = "writes PNGs; run with --ignored"]
fn capture_the_accents() {
    use libri::theme::{Accent, Hue, Strength};

    on_the_gpu();
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("screenshots/accents");
    std::fs::create_dir_all(&folder).unwrap();
    let all = std::env::var("LIBRI_SHOT_ACCENTS").as_deref() == Ok("all");
    let accents: Vec<Accent> = if all {
        Strength::ALL
            .into_iter()
            .flat_map(|strength| Hue::ALL.map(|hue| Accent::Color(strength, hue)))
            .chain([Accent::Mono])
            .collect()
    } else {
        vec![
            Accent::Color(Strength::Soft, Hue::Green),
            Accent::DEFAULT,
            Accent::Color(Strength::Vivid, Hue::Peach),
            Accent::Mono,
        ]
    };
    let pages: Vec<(Screen, Variant)> = if all {
        // Every accent is for judging the colors in use: Home and two types
        // with a title open in the panel.
        vec![
            (Screen::Library, ("home", nothing)),
            (
                Screen::Library,
                ("movies", |app| {
                    show_type(app, MediaType::Movies);
                    let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
                    select(app, "movies/die-hard-1988");
                }),
            ),
            (
                Screen::Library,
                ("music", |app| {
                    albums(app, View::List);
                    select(app, KIND_OF_BLUE);
                }),
            ),
        ]
    } else {
        // The sidebar's open plan row too: a plain plan (the seasonal
        // touches off) and a seasonal one.
        vec![
            (Screen::Library, ("home", nothing)),
            (Screen::Settings, ("appearance", nothing)),
            (
                Screen::Plans,
                ("plan", |app| {
                    app.settings.seasonal = false;
                    let _ = app.update(Message::Plans(plans::Message::ShowPlan(
                        "halloween-2026".into(),
                    )));
                }),
            ),
            (
                Screen::Plans,
                ("plan-seasonal", |app| {
                    let _ = app.update(Message::Plans(plans::Message::ShowPlan(
                        "christmas-2026".into(),
                    )));
                }),
            ),
        ]
    };
    for (screen, (what, change)) in pages {
        for (theme, look) in [(Theme::Light, "light"), (Theme::Graphite, "dark")] {
            for accent in accents.iter().copied() {
                let mut app = App::new(screen);
                app.settings.theme = ThemeChoice::Fixed(theme);
                app.settings.accent = accent;
                app.today = Date::parse("2026-10-19").unwrap();
                change(&mut app);
                // A little taller for Settings, so the picker is whole.
                let size = if screen == Screen::Settings {
                    iced::Size::new(app::WINDOW_SIZE.width, 1000.0)
                } else {
                    app::WINDOW_SIZE
                };
                let mut ui = iced_test::Simulator::with_size(app::settings(), size, app.view());
                let iced_theme = app.tokens().iced_theme();
                let snapshot = ui.snapshot(&iced_theme).unwrap();
                let pick = accent.name().to_lowercase().replace(' ', "-");
                let name = format!("{what}-{look}-{pick}");
                let path = folder.join(format!("{name}.png"));
                let written = folder.join(format!("{name}-wgpu.png"));
                let _ = std::fs::remove_file(&written);
                snapshot.matches_image(&path).unwrap();
                assert!(written.exists() || path.exists(), "no capture for {name}");
            }
        }
    }
}

/// The window sizes of phase 1g: the minimum, the common screens, and
/// 1080p and 1440p at KDE's 125 % and 150 % scaling (their logical sizes).
/// Captures the library with the details pane, the overview in its three
/// views (Recently added fills the column's height) and a plan page in
/// Graphite, to `screenshots/sizes/`.
#[test]
#[ignore = "writes PNGs; run with --ignored"]
fn capture_window_sizes() {
    on_the_gpu();
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("screenshots/sizes");
    std::fs::create_dir_all(&folder).unwrap();

    let sizes = [
        ("min", app::MIN_WINDOW_SIZE),
        ("1280x720", iced::Size::new(1280.0, 720.0)),
        ("1366x768", iced::Size::new(1366.0, 768.0)),
        ("1536x864", iced::Size::new(1536.0, 864.0)),
        ("1706x960", iced::Size::new(1706.0, 960.0)),
        ("1920x1080", iced::Size::new(1920.0, 1080.0)),
        ("2048x1152", iced::Size::new(2048.0, 1152.0)),
        ("2560x1440", iced::Size::new(2560.0, 1440.0)),
    ];
    let pages: Vec<Variant> = vec![
        ("overview", nothing),
        ("overview-list", |app| {
            let _ = app.update(Message::Library(library::Message::SetView(View::List)));
        }),
        ("overview-text", |app| {
            let _ = app.update(Message::Library(library::Message::SetView(View::Text)));
        }),
        ("library", |app| {
            let _ = app.update(Message::Library(library::Message::ShowType(Some(
                MediaType::Movies,
            ))));
            let _ = app.update(Message::Library(library::Message::SetView(View::Grid)));
            let _ = app.update(Message::Library(library::Message::Select(
                "movies/die-hard-1988".into(),
            )));
        }),
        ("plan", |app| {
            let _ = app.update(Message::Plans(plans::Message::ShowPlan(
                "halloween-2026".into(),
            )));
            let _ = app.update(Message::Plans(plans::Message::Select(
                "movies/die-hard-1988".into(),
            )));
        }),
    ];
    for (size_name, size) in sizes {
        for (page, change) in &pages {
            let mut app = App::new(Screen::Library);
            app.settings.theme = ThemeChoice::Fixed(Theme::Graphite);
            app.today = Date::parse("2026-10-19").unwrap();
            change(&mut app);
            app.window = size;
            let mut ui = iced_test::Simulator::with_size(app::settings(), size, app.view());
            let snapshot = ui.snapshot(&app.tokens().iced_theme()).unwrap();
            let name = format!("{size_name}-{page}");
            let path = folder.join(format!("{name}.png"));
            let _ = std::fs::remove_file(folder.join(format!("{name}-wgpu.png")));
            snapshot.matches_image(&path).unwrap();
        }
    }
}
