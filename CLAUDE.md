# Libri desktop

Desktop front end (KDE Plasma on CachyOS) for my personal media library: movies, shows, books, games, music and anime. It is the desktop sibling of the phone app `ekmanch/library-app` and reads and writes the same `library.json`.

## Read these first

- `TODO.md`: the build order. Work through it top to bottom unless I say otherwise.
- `libri-design/libri-desktop.figcraft` (locally at `/mnt/media/github/own/libri-design/libri-desktop.figcraft`): the desktop design, read with the FigCraft tools (the Components page, and the screens on a dark and a light page). The visual reference for every screen.
- `ekmanch/library-app` → `docs/DESIGN.md`: the data model (section 8), tag rules, sync rules (section 10b) and visual design (section 11). This app follows them rather than redefining them. Locally at `/mnt/media/github/own/library-app`.
- `docs/DESIGN.md`: decisions that only concern the desktop app.

## Stack

- System Rust 1.100 from the repos (cargo, rustfmt, clippy). No rustup.
- iced 0.14 with `svg`, `image` and `tokio`; serde and serde_json for the data; `iced_test` for headless screen tests. `vendor/iced_wgpu` is iced_wgpu 0.14.0 with three changes (the surface format keeps 8 bits of alpha; one relayout per run of loaded images, not one per image; the SVG renderer's font database is the bundled Figtree alone, never the system's fonts, so an SVG's text is converted to paths), patched in through `Cargo.toml`.
- System packages (and anything else installed on the machine) go through Shelly.

## Module layout

- `app`: state, `Message`, `update`, `view`, window settings and font loading.
- `theme`: design tokens from the mockup (backgrounds, type colors, accents, fonts, text sizes). Never hard-code a color or font in a screen; add it here.
- `ui`: widgets shared by every screen (buttons, headers, icons). UI that repeats across screens is one shared widget here, never copied. `ui::context` is the right-click menu: the layer that draws it at the pointer, and its rows; `screens::library::menu` says what the menu holds for a title, a series, an artist or a row of a plan page and what each item sends. `ui::arrow` wraps the whole view so the pointer stays an arrow over anything pressable (never the pointing hand, with no exceptions). `ui::menu_item_style` is the look of a row in any menu, submenu or dropdown (the selection gray under the pointer); `Tokens::in_menu` gives the same hover to a shared widget inside one. `ui::panel_style` is the one surface of every menu, popover and toast (`Tokens::popover`, the design's `surface/popover`, its shadow and no outline). `ui::picture` draws a cover or a photo filling its place and never reads the file to lay it out; use it, not iced's `Image`, for pictures in a list. `ui::rows` holds the rows of a long list, or the cells of its grid, of which only those near the view are built (`screens::library::entries` says which: `Span`, `Shape`, `windowed`); a list's rows and cards go through it, never a plain column or iced's grid. Never type a chevron character (`›`, `‹`, `»`, `«`, `>`, `<`) next to a label: it sits on the text's baseline and looks low. Use the chevron icon, centered on the text with a 4 px gap, through `ui::label_with_chevron` (`ui::open_chip` for a chip that opens a picker, `ui::back_button` for a dialog's Back). A `›` inside a sentence ("Settings › Discover") stays text.
- `screens`: one module per screen (splash, setup, library, plans, settings), the window shell, the token warning and the Following window (`screens::following`), which opens over Settings and over Coming soon.
- `model`: the `library.json` model and `model::codec`, the canonical JSON encoding.
- `repo`: the `LibraryRepository` trait, every change as an `Operation` with its summary, and the implementations: the local file (`LocalLibraryRepository`) and the fixture in memory for the tests.
- `storage`: the folders under the XDG homes, the atomic file write, and the thread that writes the files in order so the window never waits for the disk (`write_later`; `settle` waits for it, before a save is sent and before the app closes; a read through `storage` waits for that file).
- `preferences`: the display preferences file, what it holds and when it is written.
- `shared`: `settings.json` beside the library, which the phone reads too (the timeline default, the seasonal touches, the default platform, the movies' release dates, what Discover follows and hides, `last_opened` and `just_released`): the model, the canonical encoding, every change as an `Edit`, and the copy on this computer. Keys it does not know are kept where they were, and the key names are in `shared::names`. An edit is queued beside the cover files and merged into GitHub's copy when the commit is made.
- `matches`: `matches.json` beside the library, the owner's answers about albums' online matches (`declined` per entry, `no_suggestions`): the model, the canonical encoding, every change as an `Edit`, and the copy on this computer. Read, queued and merged as `settings.json` is; a deleted entry's rows go in the same save.
- `album_match`: the online match suggested for an album without a `source`: the rule (`suggest`, pure: title, artist, year, then the tracks compared fuzzily), how the ratings move to a fetched list, the look in the standard catalog and its answers in `album_matches.json` in the cache. Looking writes nothing; only Connect in the Review dialog (`screens::entry::review`, with the card in the details) writes `source`, as `Operation::ConnectAlbum`. Nothing else may link an album by itself.
- `just_released`: what counts as just released (a wanted entry or a followed show's new season with an exact date, out since Libri was last opened and at most a month ago), what no longer waits, and the rows Home lists; the list itself is `just_released` in `settings.json` (`shared`), and `screens::library::released` draws it in Home's panel with its drill-in.
- `public_rating`: a title's public rating, the line under the details' Rating label ("☆ 7.6 / 10", the source in its tooltip): one score from one source (TMDB, with AniList behind it for an anime; IGDB, then Steam; Apple Books, then Open Library; none for music), asked when the details open (`Service::public_rating`) and kept a week in `public_ratings.json` in the cache.
- `movie_dates`: the movies' cinema and digital dates from TMDB, asked once a day and kept in the cache, and the date Settings › Movies › Release dates picks from them (`Picked`), which every list of what is coming goes by.
- `follows`: what Discover follows, derived from the library (shows, series, authors, artists, directors, studios, actors) with `shared` saying which are on; the daily check, the Following window and the menus all read it.
- `connection`: `connection.json`, the repo, branch, file, local mode and the token's expiry.
- `github`: the REST client (blocking `ureq`, run on tokio's blocking pool from a Task) and the git blob sha.
- `lookup`: the providers (`tmdb`, `igdb`, `anilist`, `deezer`, `books` for Open Library with Apple Books and Google Books, `wikidata`), `steam` (Steam's share of positive reviews, a game's public rating when IGDB has none), `apple_artists` (an artist's photo from Apple Music: the match through the iTunes Search API, the photo from the artist's page), `apple_music` (Apple Music as the second music catalog, asked only by the Add dialog's extended search, whose lists it then answers, and for the entries saved from it, `itunes:album:<id>` and `itunes:track:<id>`), `songs` (a song search's rows: one per song and artist with its releases behind it, the original first, ranked by the words typed; an artist's songs in sections; the splits of the words the standard catalog's title-and-artist search is asked for; pure, the same for both catalogs), one `Source` each behind the `Service` that asks the right ones for a type and merges their answers; `arm` (ARM, arm.haglund.dev: which TMDB show and which TVDB season an AniList entry is, which folds a "Part 2" into its season so seasons and parts are numbered as on the phone), `split` (the ways the sources split a show into seasons, the phone's automatic pick, and which split an entry's seasons are in: its `seasons_from`, else their shape; the daily check, a pick and a season's episodes read within it and never re-split), `http` (one client and rate limiter per provider), `text` (the phone's title, book and tag rules), `keys` (`secrets.json`), `store` (the cache files) `fake` (the fixture catalog for the tests and mock runs) and `recorded` (tests only: the real `AniList` and `Tmdb` answering from answers recorded off them, `assets/fixtures/one_punch_man.json`, through `Http::replaying`).
- `blur`: the poster frame's backdrop, a cover decoded once, shrunk and blurred on the blocking pool.
- `keep`: the pictures kept decoded in the renderer (`Kept`, iced's image allocations): the covers on screen with a screen either side, and those of the tabs or slices beside the picked one (`screens::kept`), so a scroll or a side-scroll finds them ready.
- `artwork`: covers, episodes, series parts and track lists as the app keeps them between frames: the screens say what they show (`screens::wanted`), it queues what is missing, runs a few lookups at a time and remembers the answers (`artwork.json`, the image files).
- `covers`: the owner's own covers, files in `covers/<type>/` beside the library file in the repo: their names (`<slug>[.<label>].<ext>`, `cover_from: "repo:movies/…"`), GitHub's list of them and the copies on this computer; `picture` (an upload scaled and saved as JPEG, Fit your cover), `source` (Plasma's file dialog, the clipboard) and `artists` (the artist photo rules: the fixed file `covers/artists/<slug>.jpg`, the match on Apple Music, `_missing.json`; their cases in `assets/fixtures/artist_photos.json`, shared with the phone) and `backfill` (which artists Apple is asked about, and the batch of fifty held in `backfill.json` until it is queued whole). `sync::commit` pushes them in the commit that changes the library, through the Git Data API; an artist's photo only over the file this computer saw there, and `_missing.json` merged per artist.
- `season_parts`: the later parts of seasons still to come ("Season 3, Part 2") as the daily check records them for the anime series in the library, kept in `season_parts.json` in the cache (the phone's file and shape), never in `library.json`; a part's key is `anime/frieren#3.2` on both apps.
- `upcoming`: the one list of what is on its way (entries with a release ahead, announced seasons, the later parts of seasons), its order and its month groups; Home, the type panels, the type-panel popover and the Coming soon page all read it.
- `discover`: the daily check behind Coming soon's Discover (next seasons, next parts of followed series, titles of other types named after a followed series, new work by the creators followed), its record in `discover.json` with the reasons each title was found for; what is followed and hidden is in `settings.json` (`shared`). Its season stage also finds what to write to a show's seasons as the phone's season check does (seasons added, redated, dropped, a show's status: `Outcome::operations` and `dropped`), which the app applies.
- `sync`: the three-way sync engine (pure: requests out, answers in), `pending.json` and `sync.json`.
- `keymap`: the keyboard shortcuts Settings can change, their defaults and the fixed keys.
- `wallet`: the token in KDE Wallet over kwalletd's D-Bus interface.
- `clock`: timestamps as GitHub and the sync files write them, local dates, "5 minutes ago".
- `animation`: Plasma's animation speed (`AnimationDurationFactor` in `kdeglobals`, 0 is instant) and the timing of a slide; `ui::slide` moves a widget sideways for the details drawer.
- `fixtures`: the bundled fixture library.
- `tour` (debug builds only): the screenshot tour, `LIBRI_SHOT_TOUR`: the run on a read-only copy of the real files, the settle-and-capture loop and the checklist (`tour`), and every state as the messages that show it (`tour::steps`). A new screen, dialog or state gets a step there.

## Git rules

- **Never commit, amend, push, tag or create a branch unless I explicitly ask for it in that message.** Finishing a task is not a request to commit.
- When a task is done, end your reply with the suggested commits so I can run them myself, in the style `type(scope): Subject (phase N)` (types: feat, fix, doc, test, asset, git, chore, and `perf`: a change made to speed something up, with no change in behavior; `refactor`: restructuring code with no change in behavior or speed; `build`: the build system or dependencies (`Cargo.toml`, `Cargo.lock`, `build.rs`, `.cargo/`); `ci`: CI configuration and workflows; `style`: formatting only (whitespace, `cargo fmt`), no code change; `revert`: reverting an earlier commit, the message naming the reverted commit; `chore` is only for maintenance that fits none of the other types; the phase is the TODO.md phase with its letter, e.g. `phase 0d`; an item under Polish has no suffix at all).

## Working rules

- The desktop design source is `libri-design/libri-desktop.figcraft` (read it with FigCraft). There is no `design/canvas.html`; don't mention it or check against it.

- Tick off items in `TODO.md` as they are completed. Add new items there when you find missing work, instead of doing unplanned work silently. A new item goes under Polish (in the subsection of the area it touches) unless it is part of a phase's own planned scope; a phase only grows with work its title covers. Commits for Polish items have no phase suffix.
- The files on this computer, all written atomically through `storage`: the library `~/.local/share/libri/library.json` with `connection.json`, `pending.json`, `sync.json`, `backfill.json` (the artist photos' batch not queued yet), `settings.json` (the copy of the file the phone shares, `shared`), `matches.json` (the copy of the matches declined, `matches`) and the `covers/` folder (the copies of the owner's own covers) beside it, and the preferences `~/.config/libri/preferences.json`. The token is in KDE Wallet only. The tests never touch any of them: `App::new` keeps everything in memory, and file tests use `storage::TempDir`.
- The lookup keys come from `secrets.json` (the phone's file: `TMDB_READ_TOKEN`, `IGDB_CLIENT_ID`, `IGDB_CLIENT_SECRET`, optional `GOOGLE_BOOKS_KEY`), read at start from `~/.config/libri/secrets.json`, else the checkout's `secrets.json` (git-ignored), each overridable by the environment variable of the same name. Without a key that provider is "not set up"; AniList, ARM, Open Library, Apple Books, Deezer, Wikidata and Steam need none. What the lookups fetch lives under `~/.cache/libri/`: `images/`, `artwork.json`, `tracks/`, `episodes/`, `series/`, `igdb_token.json`, `igdb_platforms.json`, `anime_links.json`, `anime_arm.json` (ARM's rows), `season_parts.json` (the later parts of seasons the daily check recorded), `season_splits.json` (the splits of the shows whose episodes were read, the phone's file and shape), `discover.json` (the daily check's answer, the seasons it found missing and the splits it told from the seasons' shape), `movie_dates.json` (the movies' dates by kind), `public_ratings.json` (the titles' public ratings, each asked again after a week), `album_matches.json` (the online matches found for albums that have none), `covers.json` (GitHub's list of the owner's covers), `artists/` (the artists' photos as they are drawn, each a copy named after its blob, and beside it the small copy the discs draw, `<slug>.<sha>.d300.jpg` at 200 %), `apple_artists.json` (what Apple answered about an artist's namesakes and their photos, for Pick a cover); a cleared cache only means asking again. A mock run and the tests use the fake and never touch the network.
- Networking is GitHub's REST API through `github::Client` (the sync engine's requests and the setup) and the lookup providers through `lookup::http` (`src/lookup/`), run on tokio's blocking pool from Tasks; `artwork::Artwork` queues what the screens show (`screens::wanted`) a few at a time. The sync logic lives in `sync::Engine` and is tested with scripted answers, never against GitHub; the live checks run by hand against `ekmanch/libri-scratch`, never `ekmanch/library`.
- UI text uses American spelling ("color", "favorite") and sentence case.
- All `library.json` text goes through `model::codec`, which writes the same bytes as the phone's `lib/data/library_codec.dart`. Keep `assets/fixtures/library.json` byte-identical to the phone's copy; the round-trip test checks it is canonical.
- Ask before adding a crate. Say what it is for and what the alternative is.

## Run and test

```fish
cargo run                          # the real app: connection.json, KDE Wallet and GitHub; the setup on a first run
LIBRI_SCREEN=plans cargo run       # a mock run on another screen: splash, setup, library, plans, settings. LIBRI_SCREEN, LIBRI_SYNC, LIBRI_SETUP, LIBRI_FIRST_RUN, LIBRI_LOCAL, LIBRI_SOON, LIBRI_DISCOVER, LIBRI_JUST_RELEASED and LIBRI_MATCH all make the run a mock: the mockup's source, the fixture library, no GitHub and no wallet
LIBRI_SYNC=expired cargo run       # the sync row's state: synced, saving, offline, error, not-found, conflict, unreadable, expired; expires-in-6 shows the warning
LIBRI_LOCAL=1 cargo run            # disconnected with the library kept on this computer (local mode)
LIBRI_SHOT=settings cargo test --test screenshots -- --ignored capture_every_screen   # only the captures whose name contains it; LIBRI_SHOT_THEME=charcoal,mocha picks other themes than Graphite, Light and Glass, LIBRI_SHOT_FLAT=1 the flat style (named "-flat")
LIBRI_SHOT_TOUR=1 cargo run        # the screenshot tour: every screen and state of the real library, read-only (a copy under the temp dir; no sync, no wallet, no daily check), each window saved to design/screenshots/<area>/<name>-dark.png (git-ignored) and listed in design/screens.md; with LIBRI_THEME=light the -light set; LIBRI_SHOT=plans/ only the states whose area/name contains it. The window ignores the pointer and the keyboard while it runs
LIBRI_PLASMA=light cargo run       # a light Plasma, for the System theme (any value stops following the portal)
LIBRI_THEME=glass cargo run        # starts in a theme: system, graphite, charcoal, mocha, glass, light; LIBRI_FLAT=1 for the flat style; LIBRI_ACCENT=vivid:peach for an accent (the row soft, pastel or vivid, then mauve, magenta, rose, peach, green, cyan or blue; or mono). With LIBRI_THEME, LIBRI_FLAT, LIBRI_ACCENT or LIBRI_PLASMA set the preferences are read but never written
cargo test --test screenshots -- --ignored capture_the_accents   # Home and Settings › Appearance in Light and Graphite with Pastel Mauve, Vivid Amber and Mono, to screenshots/accents/; LIBRI_SHOT_ACCENTS=all captures every accent instead, on Home, the movies and the music with a title open
cargo test --test screenshots -- --ignored capture_the_icons   # every icon at three sizes in Graphite and Light, and an SVG text in Figtree beside one in a system font (which is not drawn), to screenshots/icons/; the same to the byte before and after a change to the SVG renderer
LIBRI_FIRST_RUN=1 cargo run        # no repository yet (the splash's first-run line, Settings not connected)
LIBRI_SETUP=branch cargo run       # with LIBRI_SCREEN=setup: welcome, connect, branch, file, create, existing, done
LIBRI_LONG_LISTS=1 cargo run       # section headers and the jump rail on every list, and tag groups of four or more as long groups, since the fixture is short
LIBRI_DROPPED=shows/stranger-things-2016:1 cargo run  # the "season no longer listed" dialog for a show's season
LIBRI_JUST_RELEASED=6 cargo run   # Home's Just released with that many titles (the library's last releases); 6:all drills the panel in; a mock run
LIBRI_MATCH=review cargo run       # Irish Pub Songs with its possible online match: card (in its details) or review (the dialog); a mock run
LIBRI_SOON=discover cargo run      # the Coming soon page on a slice (library, discover, all), with the fake's Discover rows; a mock run
LIBRI_TRACKS=failed cargo run      # an album's track list on a state: failed ("Couldn't load the track list." with Retry) or loading; in a mock run an album the fake has no list for (Kind of Blue) has no online match, so its tracks are added by hand
LIBRI_DISCOVER=checking cargo run  # Settings' Discover section on a state: checking (the mockup's numbers) or off; a mock run
LIBRI_PHOTOS=fetching cargo run    # Settings' Artist photos row on a state: fetching, paused, stopped, sharper, sharpening (the mockup's numbers; with it set, and in any mock run, Apple is never asked)
LIBRI_LOOKUP=offline cargo run     # forces the Add dialog's lookup state for a look: loading, offline, not-set-up, failed, partial, partial-none (a mock run searches the fixture catalog in src/lookup/fake.rs; a real run asks the providers)
cargo test --test lookup_live -- --ignored --nocapture --test-threads=1   # asks the real providers once each (AniList, Open Library, Apple Books, Deezer, Wikidata, Apple Music for one artist's photo and one extended search; TMDB and IGDB with their keys); serial, since Wikidata rate-limits bursts
LIBRI_LIBRARY=~/.local/share/libri/library.json cargo test --test lookup_live what_the_season_check_would_change -- --ignored --nocapture   # a dry run of the season check on that library file: what the next real check would add, redate, drop or ask about, and the splits it told from the seasons' shape; the file is only read
LIBRI_LIBRARY=~/.local/share/libri/library.json cargo test --test lookup_live the_splits_of_a_library -- --ignored --nocapture   # a report: the split every show and anime of that library file is in, and the splits its sources offer; the file is only read
LIBRI_LIBRARY=~/.local/share/libri/library.json LIBRI_TIMINGS_DIR=~/.cache cargo test --release --lib timings -- --ignored --nocapture   # timings, not checks: an update, the view and its layout for a scroll, a tick and a key, an edit with its files and a sync check, on that library file (only read; the files an edit writes go to a folder of their own under LIBRI_TIMINGS_DIR, removed at the end). With LIBRI_TIMINGS_DISCOVER=~/.cache/libri/discover.json Coming soon has that file's Discover rows (a copy of it is read). Run it before and after a change that is about speed
cargo build --profile dist         # the build to keep: the whole program optimized as one unit, to target/dist/libri (three and a half minutes; a release build is only stripped, to stay quick)
ICED_BACKEND=tiny-skia cargo run   # software renderer
ICED_PRESENT_MODE=fifo cargo run   # iced's FIFO default instead of the app's mailbox; reproduces the 2026-10-24 desktop freeze on KWin 6.8 with NVIDIA (DESIGN.md "Presentation mode")
WGPU_BACKEND=gl cargo run          # OpenGL through EGL instead of Vulkan
qdbus6 org.kde.KWin /Compositor org.kde.kwin.Compositing.reinitialize  # during a freeze, from SSH or a Claude Code session driven from the phone: restarts KWin's render path without ending the session (untried; TODO.md 1g)
```

Before saying a task is done, run all three and tell me if any fail:

```fish
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

To look at a screen, capture it rather than taking a desktop screenshot. This renders every screen in Graphite, Light and Glass at 1600 × 900 (2× scale) to `screenshots/` (git-ignored), and the window sizes of phase 1g to `screenshots/sizes/`. Glass comes out see-through on nothing; to see it over the blur, run `LIBRI_THEME=glass cargo run` and capture the window with `spectacle -b -n -a -o <file>`:

```fish
cargo test --test screenshots -- --ignored
```

Compare each capture with its frame in the FigCraft file. When a screen is built or changed, capture it and check it before saying it is done.

The pre-commit hook in `.githooks/` runs the formatter and clippy; enable it once per clone with `git config core.hooksPath .githooks`.

The tests draw on the software renderer (`ICED_TEST_BACKEND=tiny-skia`, set in `.cargo/config.toml`), since test threads starting Vulkan at once crashed the run now and then; a test that builds a renderer by hand passes `Some("tiny-skia")`. Only the captures use the GPU.

Screen tests use `iced_test::simulator` on the app's `view` (see the tests in `screens/library/entries.rs`); logic tests call `App::update` directly (message in, state out).
