//! Music: Artists, Albums and Songs tabs, and one artist's page with
//! their albums and songs.

use iced::widget::{Column, column, container, row, text};
use iced::{Element, Fill, Padding};

use super::entries::{Built, Cell, Sectioned, Shape};
use super::{Listing, Message, MusicTab, View, menu, rail};
use crate::app::{App, Message as AppMessage};
use crate::browse::{self, Sort};
use crate::model::{Entry, MediaType};
use crate::music::{self, Song};
use crate::theme::{self, Tokens, font};
use crate::ui::{self, Icon, music::SongLook};

fn msg(message: Message) -> AppMessage {
    AppMessage::Library(message)
}

/// Grid cells, as for covers: at most this wide.
const CELL_MAX_WIDTH: f32 = 190.0;
const CELL_WIDTH: f32 = 173.0;
const CELL_SPACING: f32 = 20.0;
/// Under a song's cover in the grid: the gap, the title line and the
/// artist line.
const SONG_CAPTION: f32 = 46.0;
/// An artist's card: the photo and two lines under it.
const ARTIST_HEIGHT: f32 = CELL_WIDTH + 70.0;

pub fn body<'a>(
    app: &'a App,
    listing: &Listing<'a>,
    view: View,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let state = &app.library;
    if let Some(name) = &state.artist {
        let page = artist_page(app, listing, name, view, tokens);
        // The same scroll area as the other types' lists, so it reports
        // its size and where it is scrolled: the long-list rule goes by
        // them.
        return super::entries::scrolling([page], None, None, rail::LEFT);
    }
    // The tabs side by side, the list sliding between them as the Coming
    // soon page's does between its slices: the picked tab is the live
    // list, the others pass as still copies where they were left.
    let current = tab_list(app, listing, state.music_tab, view, None, tokens);
    super::soon::sliding(
        app,
        state.tab_slide.as_ref(),
        state.music_tab.index(),
        MusicTab::ALL.len(),
        current,
        |index| {
            let tab = MusicTab::ALL[index];
            let left = state.tab_scroll.get(&tab).copied().unwrap_or(0.0);
            tab_list(app, listing, tab, view, Some(left), tokens)
        },
    )
}

/// One tab's list: the scroll area with its rail, or with `still` the
/// copy that slides past, scrolled to that offset and without the rail.
fn tab_list<'a>(
    app: &'a App,
    listing: &Listing<'a>,
    tab: MusicTab,
    view: View,
    still: Option<f32>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let state = &app.library;
    // Each tab in its own sort, the still copies beside the picked one too.
    let sort = state.music_sorts.get(tab);
    let shown = super::shown_in_tab(app, listing, tab);
    let fits = state.rail_fits();
    // The row or card that has the keyboard focus, by its place.
    let focused = state.focused_row.as_deref();
    // Every tab is in the sections of its sort, with the section rail
    // once the list is long. Only the rows near the view are built: the
    // live list's where it is scrolled, a still copy's where it was left.
    let (children, on_rail, room) = match tab {
        MusicTab::Artists => {
            let artists = music::artists(&shown, sort);
            if artists.is_empty() {
                return empty("No artists here", tokens);
            }
            // The covers the artists without a photo borrow, found for
            // all of them at once, when the first row needs one.
            let lent = Lent::default();
            let held = focused
                .and_then(|key| key.strip_prefix(ARTIST_KEY))
                .and_then(|name| artists.iter().position(|artist| artist.name == name));
            Sectioned {
                entries: artists.len(),
                sections: artist_sections(&artists, sort, fits),
                alphabet: sort == Sort::TitleAz,
                cell: cell(ARTIST_HEIGHT),
                square: true,
                still,
                held,
            }
            .view(app, view, tokens, <[_]>::len, |artists, built| {
                artist_block(app, artists.to_vec(), view, tokens, built, &lent)
            })
        }
        MusicTab::Albums => {
            let Some(mut albums) = albums(&shown, sort, fits) else {
                return empty("No albums here", tokens);
            };
            albums.still = still;
            albums.held = focused.and_then(|id| {
                let all = albums.sections.iter().flat_map(|section| &section.items);
                all.into_iter().position(|album| album.id == id)
            });
            albums.view(app, view, tokens, <[_]>::len, |albums, built| {
                super::entries::block_entries(app, albums, view, tokens, built)
            })
        }
        MusicTab::Songs => {
            let songs = state.songs(&shown, &app.artwork);
            if songs.is_empty() {
                // Under a search the listing still holds every album,
                // for the tracks it may find, so this is the search's
                // own empty state.
                let query = state.query.trim();
                return if query.is_empty() {
                    empty("No songs here", tokens)
                } else {
                    super::entries::no_results(query, tokens)
                };
            }
            let mut list = song_list(&songs, sort, fits);
            list.still = still;
            list.held = focused
                .filter(|key| key.starts_with(SONG_KEY))
                .and_then(|key| songs.iter().position(|song| song_key(song) == key));
            list.view(app, view, tokens, <[_]>::len, |songs, built| {
                song_block(app, songs, view, false, tokens, built)
            })
        }
    };
    match still {
        // Laid out as the scroll area lays out the live list, so it
        // starts to slide from where it was.
        Some(offset) => {
            let padding = Padding::new(rail::LEFT)
                .top(super::entries::TOP)
                .right(room);
            let column = container(Column::with_children(children))
                .padding(padding)
                .width(Fill);
            ui::scrolled(column, offset).into()
        }
        None => super::entries::scrolling(children, None, on_rail, room),
    }
}

/// A grid cell of artists or songs, `height` px tall at its full width.
fn cell(height: f32) -> Cell {
    Cell {
        max_width: CELL_MAX_WIDTH,
        spacing: CELL_SPACING,
        ratio: CELL_WIDTH / height,
    }
}

/// What a block of artists or songs is made of in `view`: the rows of
/// the albums' list and text views (a 44 px disc or square cover), or
/// cells `card` px tall.
fn shape(view: View, card: f32) -> Shape {
    match view {
        View::Grid => Shape::Cells(cell(card)),
        _ => Shape::of(view, true),
    }
}

/// The Albums tab's list of `shown` in `sort`, for a rail with room for
/// `fits` labels; `None` with no album.
fn albums<'a>(shown: &[&'a Entry], sort: Sort, fits: usize) -> Option<Sectioned<&'a Entry>> {
    let albums: Vec<&Entry> = shown
        .iter()
        .copied()
        .filter(|e| !music::is_song(e))
        .collect();
    (!albums.is_empty()).then(|| Sectioned {
        entries: albums.len(),
        sections: browse::entry_sections(sort, &albums, fits),
        alphabet: by_letter(sort),
        cell: super::entries::card_cell(MediaType::Music),
        square: true,
        still: None,
        held: None,
    })
}

/// The Songs tab's list of `songs` in `sort`, for a rail with room for
/// `fits` labels. A track of an album sits where its album sorts, so in
/// its album's section.
fn song_list<'a>(songs: &[Song<'a>], sort: Sort, fits: usize) -> Sectioned<Song<'a>> {
    let sections = browse::sections(songs, sort.steps(), fits, |song, step| {
        browse::section_label(sort, song.entry(), step)
    });
    Sectioned {
        entries: songs.len(),
        sections,
        alphabet: by_letter(sort),
        cell: cell(CELL_WIDTH + SONG_CAPTION),
        square: true,
        still: None,
        held: None,
    }
}

/// Where the album `id` is on the Albums tab or the song `id` on the
/// Songs tab (the song entry's own row, not a track's of an album),
/// built or not, and where the list is scrolled (`entries::row_span`).
/// `None` on the Artists tab, whose rows are no entry's, and on an
/// artist's page, whose rows are all built.
pub(super) fn entry_span(
    app: &App,
    listing: &Listing<'_>,
    id: &str,
) -> Option<((f32, f32), (f32, f32))> {
    let state = &app.library;
    if state.artist.is_some() {
        return None;
    }
    let tab = state.music_tab;
    let shown = state.shown_in_tab(listing, tab);
    let (sort, fits, view) = (
        state.music_sorts.get(tab),
        state.rail_fits(),
        state.view_mode(),
    );
    match tab {
        MusicTab::Artists => None,
        MusicTab::Albums => albums(&shown, sort, fits)?.span_of(app, view, |album| album.id == id),
        MusicTab::Songs => {
            let songs = state.songs(&shown, &app.artwork);
            let is = |song: &Song<'_>| matches!(song, Song::Entry(entry) if entry.id == id);
            song_list(&songs, sort, fits).span_of(app, view, is)
        }
    }
}

/// What the key of an artist's row starts with, before the name, and a
/// song's (`entries::watched`).
const ARTIST_KEY: &str = "artist:";
const SONG_KEY: &str = "song:";

/// A song's row among the rows: its entry (a track's album) and which of
/// the titles kept in memory it shows, since two tracks of an album may
/// share a title.
fn song_key(song: &Song<'_>) -> String {
    format!("{SONG_KEY}{}:{:p}", song.entry().id, song.title().as_ptr())
}

/// A tab with nothing in it while Music has entries elsewhere.
fn empty<'a>(title: &str, tokens: &Tokens) -> Element<'a, AppMessage> {
    ui::empty_state(
        Icon::Document,
        title.to_owned(),
        "Nothing saved matches this tab and the filters.".into(),
        None,
        tokens,
    )
}

/// Whether the rail lists the alphabet under `sort`: by title, by artist.
fn by_letter(sort: Sort) -> bool {
    matches!(sort, Sort::TitleAz | Sort::ArtistAz)
}

/// What stands for an artist (DESIGN.md "Artist photos").
#[derive(Debug, Clone, PartialEq)]
pub enum ArtistShows<'a> {
    /// The artist's file in the library repo, by its image key.
    Photo(String),
    /// A cover from the library: this entry's.
    Cover(&'a Entry),
    Initials,
}

/// What the artist called `name` shows: their file in the repo, whoever
/// put it there (the initials until it is on this computer, rather than
/// a cover that the photo then replaces); else the first of their
/// entries, in `music::library_covers` order, whose cover is here; else
/// their initials.
pub fn artist_shows<'a>(app: &'a App, name: &str) -> ArtistShows<'a> {
    if let Some(file) = app.covers.artist_file(name) {
        return ArtistShows::Photo(file.url());
    }
    music::library_covers(&app.repo.library().entries, name)
        .into_iter()
        .find(|entry| app.artwork.cover(entry).is_some())
        .map_or(ArtistShows::Initials, ArtistShows::Cover)
}

/// The entries that lend their cover to the artists with no photo, for
/// every artist of the library (`music::covers_by_artist`), made when
/// the first row of a list asks.
type Lent<'a> = std::cell::OnceCell<std::collections::HashMap<String, Vec<&'a Entry>>>;

/// `artist_image` for a row of a list of artists, which looks a
/// borrowed cover up in `lent` and not through the whole library.
fn row_image<'a>(app: &'a App, name: &str, lent: &Lent<'a>) -> Option<iced::widget::image::Handle> {
    if let Some(file) = app.covers.artist_file(name) {
        return app.artwork.disc(&file.url());
    }
    lent.get_or_init(|| music::covers_by_artist(&app.repo.library().entries))
        .get(&name.to_ascii_lowercase())?
        .iter()
        .find_map(|entry| app.artwork.cover(entry))
}

/// The image drawn for the artist, when there is one on this computer.
pub fn artist_image(app: &App, name: &str) -> Option<iced::widget::image::Handle> {
    match artist_shows(app, name) {
        ArtistShows::Photo(url) => app.artwork.disc(&url),
        ArtistShows::Cover(entry) => app.artwork.cover(entry),
        ArtistShows::Initials => None,
    }
}

/// Asks for what the artist shows: their file, else the covers of their
/// entries, best first, up to the first one that is here.
pub fn want_artist(app: &App, name: &str, wants: &mut crate::artwork::Wants) {
    if let Some(file) = app.covers.artist_file(name) {
        wants.images.push(file.url());
        return;
    }
    for entry in music::library_covers(&app.repo.library().entries, name) {
        wants.covers.push(entry.id.clone());
        if app.artwork.cover(entry).is_some() {
            break;
        }
    }
}

/// The sections of an artist list already in `sort` order, for a rail
/// with room for `fits` labels. By name: the first letter with a leading
/// "The" ignored, and Various Artists on its own at the end. By count:
/// how many albums or songs are saved, exact and then in ranges
/// (`browse::count_label`). Newest added: the section of the entry that
/// places the artist (`Artist::lead`), the month and then the year.
fn artist_sections<'a>(
    artists: &[music::Artist<'a>],
    sort: Sort,
    fits: usize,
) -> Vec<browse::ListSection<music::Artist<'a>>> {
    let counted = |artist: &music::Artist<'_>| match sort {
        Sort::MostAlbums => artist.albums.len(),
        _ => artist.songs.len(),
    };
    let most = artists.iter().map(counted).max().unwrap_or(0);
    browse::sections(artists, sort.steps(), fits, |artist, step| match sort {
        Sort::TitleAz => browse::artist_initial(artist.name),
        Sort::MostAlbums | Sort::MostSongs => browse::count_label(counted(artist), step, most),
        _ => browse::section_label(sort, artist.lead, step),
    })
}

/// Artists in the chosen view: those `built` says of their block, or
/// with `None` all of it.
fn artist_block<'a>(
    app: &'a App,
    artists: Vec<music::Artist<'a>>,
    view: View,
    tokens: &Tokens,
    built: Option<Built>,
    lent: &Lent<'a>,
) -> Element<'a, AppMessage> {
    let rows = artists.into_iter().map(|artist| {
        let open = msg(Message::OpenArtist(artist.name.to_owned()));
        let summary = artist.summary();
        let photo = row_image(app, artist.name, lent);
        let marked = app.library.menu_on_artist(artist.name);
        let name = artist.name;
        let row = match view {
            View::Text => column![
                ui::music::artist_row(name, summary, marked, tokens, open),
                ui::rule(tokens.line.scale_alpha(0.5))
            ]
            .into(),
            View::List => ui::music::artist_list_row(photo, name, summary, marked, tokens, open),
            View::Grid => ui::music::artist_card(photo, name, summary, marked, tokens, open),
        };
        let key = format!("{ARTIST_KEY}{name}");
        let row = menu::area(menu::Target::Artist(name.to_owned()), row);
        (
            super::entries::row_key(&key),
            super::entries::watched(app, key, row),
        )
    });
    super::entries::in_rows(rows.collect(), built, shape(view, ARTIST_HEIGHT))
}

/// Songs in the chosen view: those `built` says of their block, or with
/// `None` all of it. On an artist's page a song shows its album ("Album ·
/// Year"); elsewhere its artist ("Artist · Year").
fn song_block<'a>(
    app: &'a App,
    songs: &[Song<'a>],
    view: View,
    on_artist_page: bool,
    tokens: &Tokens,
    built: Option<Built>,
) -> Element<'a, AppMessage> {
    let selected = app.library.selected.as_deref();
    let rows = songs.iter().map(|song| {
        let entry = song.entry();
        let subtitle = if on_artist_page {
            let album = match song {
                Song::Entry(e) => e.album.as_deref(),
                Song::Track { album, .. } => Some(album.title.as_str()),
            };
            match (album, entry.year()) {
                (Some(album), Some(year)) => format!("{album} · {year}"),
                (Some(album), None) => album.to_owned(),
                (None, Some(year)) => year.to_string(),
                (None, None) => String::new(),
            }
        } else {
            song.subtitle()
        };
        let look = SongLook {
            title: song.title(),
            subtitle,
            rating: song.rating().map_or("—".into(), |r| format!("{r}/10")),
            cover: theme::cover_color(&entry.id),
            image: app.artwork.cover(entry),
            type_color: tokens.type_color(MediaType::Music),
            selected: selected == Some(entry.id.as_str()) && matches!(song, Song::Entry(_)),
            menu: app.library.menu_on_entry(&entry.id),
        };
        // A track opens its album, and has its album's menu.
        let open = msg(Message::Select(entry.id.clone()));
        let row = match view {
            View::Text => column![
                ui::music::song_row(look, tokens, open),
                ui::rule(tokens.line.scale_alpha(0.5))
            ]
            .into(),
            View::List => ui::music::song_list_row(look, tokens, open),
            View::Grid => ui::music::song_card(look, tokens, open),
        };
        let key = song_key(song);
        let row = menu::area(menu::Target::Entry(entry.id.clone()), row);
        (
            super::entries::row_key(&key),
            super::entries::watched(app, key, row),
        )
    });
    let card = CELL_WIDTH + SONG_CAPTION;
    super::entries::in_rows(rows.collect(), built, shape(view, card))
}

/// The songs of an artist's page, for the menu's "Show songs".
pub const SONGS_ID: &str = "library-artist-songs";

/// One artist: their albums, then their songs.
fn artist_page<'a>(
    app: &'a App,
    listing: &Listing<'a>,
    name: &str,
    view: View,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let artists = music::artists(&listing.shown, app.library.current_sort());
    let Some(artist) = artists
        .into_iter()
        .find(|a| a.name.eq_ignore_ascii_case(name))
    else {
        return empty("Nothing by this artist here", tokens);
    };
    let mut page = Column::new();
    if !artist.albums.is_empty() {
        page = page
            .push(section("Albums", artist.albums.len(), tokens))
            .push(super::entries::block_entries(
                app,
                &artist.albums,
                view,
                tokens,
                None,
            ));
    }
    if !artist.songs.is_empty() {
        let songs: Vec<Song<'a>> = artist.songs.iter().map(|&e| Song::Entry(e)).collect();
        // Found by its id, for the menu's "Show songs".
        page = page.push(
            container(column![
                section("Songs", songs.len(), tokens),
                song_block(app, &songs, view, true, tokens, None)
            ])
            .id(SONGS_ID),
        );
    }
    page.into()
}

fn section<'a>(title: &str, count: usize, tokens: &Tokens) -> Element<'a, AppMessage> {
    container(
        row![
            text(title.to_uppercase())
                .size(theme::size::SECTION)
                .font(font::BOLD)
                .color(tokens.sub),
            ui::figure(count.to_string(), 12.0, tokens.sub),
        ]
        .spacing(8),
    )
    .padding(Padding::new(0.0).top(14).bottom(10))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use crate::model::codec;
    use crate::screens::Screen;

    fn labels(sections: &[browse::ListSection<music::Artist<'_>>]) -> Vec<String> {
        sections.iter().map(|s| s.label.clone()).collect()
    }

    #[test]
    fn an_artist_shows_their_file_else_a_library_cover_else_initials() {
        let mut app = App::new(crate::screens::Screen::Library);
        let (name, best) = {
            let entries = &app.repo.library().entries;
            let album = entries
                .iter()
                .find(|e| e.media == MediaType::Music && !music::is_song(e))
                .expect("the fixture has an album");
            let name = music::artist_of(album).to_owned();
            let best = music::library_covers(entries, &name)[0].id.clone();
            (name, best)
        };
        // No cover is on this computer in a test: initials, with the
        // artist's best entry asked for.
        assert_eq!(artist_shows(&app, &name), ArtistShows::Initials);
        let mut wants = crate::artwork::Wants::default();
        want_artist(&app, &name, &mut wants);
        assert_eq!(wants.covers.first(), Some(&best));
        assert!(wants.images.is_empty());
        // With a file in the repo, the file alone.
        let file = app
            .set_artist_photo(&name, b"jpeg", crate::covers::PhotoKind::Fetched, None)
            .unwrap();
        assert_eq!(artist_shows(&app, &name), ArtistShows::Photo(file.url()));
        let mut wants = crate::artwork::Wants::default();
        want_artist(&app, &name, &mut wants);
        assert_eq!(wants.images, [file.url()]);
        assert!(wants.covers.is_empty());
    }

    #[test]
    fn artists_by_count_are_in_sections_of_exact_counts_and_then_ranges() {
        let library = codec::decode(fixtures::LIBRARY_JSON).unwrap();
        let entry = &library.entries[0];
        let artist = |name: &'static str, albums: usize, songs: usize| music::Artist {
            name,
            lead: entry,
            albums: vec![entry; albums],
            songs: vec![entry; songs],
        };
        // In the order by songs, as `music::artists` gives them.
        let artists = [
            artist("Daft Punk", 9, 63),
            artist("Hans Zimmer", 14, 57),
            artist("Massive Attack", 4, 27),
            artist("Pink Floyd", 15, 24),
            artist("Adele", 5, 12),
            artist("Nina Simone", 1, 3),
            artist(music::VARIOUS_ARTISTS, 2, 3),
        ];
        // Room for every count: exact, and two artists with three songs
        // share a section.
        assert_eq!(
            labels(&artist_sections(&artists, Sort::MostSongs, 30)),
            ["63", "57", "27", "24", "12", "3"]
        );
        // Room for five: the ranges, the highest one open-ended.
        let ranges = artist_sections(&artists, Sort::MostSongs, 5);
        assert_eq!(labels(&ranges), ["50+", "20–49", "10–19", "3"]);
        assert_eq!(ranges[0].items.len(), 2);
        // By name, whatever the room: letters, Various Artists alone.
        let mut by_name = artists.to_vec();
        by_name.sort_by_key(|a| music::artist_key(a.name));
        assert_eq!(
            labels(&artist_sections(&by_name, Sort::TitleAz, 2)),
            ["A", "D", "H", "M", "N", "P", "VA"]
        );
    }

    /// The list takes every row of a block to be as tall as the next, and
    /// goes by that height for the rows it does not build: each row is
    /// that tall when it is laid out alone, a long name and all.
    #[test]
    fn a_row_of_artists_or_songs_is_as_tall_as_the_list_takes_it_to_be() {
        use iced::advanced::layout::Limits;
        use iced::advanced::renderer::Headless;
        use iced::advanced::widget::Tree;

        let renderer = iced_test::futures::futures::executor::block_on(
            <iced::Renderer as Headless>::new(iced::Font::default(), 14.into(), Some("tiny-skia")),
        )
        .expect("a headless renderer");
        let app = App::new(Screen::Library);
        let tokens = app.tokens();
        let limits = Limits::new(iced::Size::ZERO, iced::Size::new(300.0, f32::INFINITY));
        let height = |mut row: Element<'_, AppMessage>| {
            let mut tree = Tree::new(&row);
            let node = row.as_widget_mut().layout(&mut tree, &renderer, &limits);
            node.size().height
        };
        let name = "An artist whose name is far too long for a row this narrow to hold";
        let open = || msg(Message::CloseArtist);
        let look = || SongLook {
            title: name,
            subtitle: name.to_owned(),
            rating: "9/10".into(),
            cover: theme::cover_color("music/a"),
            image: None,
            type_color: tokens.type_color(MediaType::Music),
            selected: false,
            menu: false,
        };
        let ruled = |row: Element<'static, AppMessage>| -> Element<'static, AppMessage> {
            iced::widget::column![row, ui::rule(tokens.line)].into()
        };
        let list = shape(View::List, ARTIST_HEIGHT).lines(300.0).cell;
        let text = shape(View::Text, ARTIST_HEIGHT).lines(300.0).cell;
        let summary = || String::from("2 albums · 14 songs");
        assert_eq!(
            height(ui::music::artist_list_row(
                None,
                name,
                summary(),
                false,
                &tokens,
                open()
            )),
            list
        );
        assert_eq!(
            height(ui::music::song_list_row(look(), &tokens, open())),
            list
        );
        assert_eq!(
            height(ruled(ui::music::artist_row(
                name,
                summary(),
                false,
                &tokens,
                open()
            ))),
            text
        );
        assert_eq!(
            height(ruled(ui::music::song_row(look(), &tokens, open()))),
            text
        );
    }

    /// The artists near the view are built, and the one with the keyboard
    /// focus wherever the list is scrolled.
    #[test]
    fn the_artists_tab_builds_the_rows_near_its_view() {
        let mut app = App::new(Screen::Library);
        for message in [
            Message::ShowType(Some(MediaType::Music)),
            Message::MusicTab(MusicTab::Artists),
            Message::SetView(View::List),
        ] {
            let _ = app.update(msg(message));
        }
        let names: Vec<String> = {
            let state = &app.library;
            let listing = state.listing(app.repo.library(), app.today);
            let shown = state.shown_in_tab(&listing, MusicTab::Artists);
            let sort = state.music_sorts.get(MusicTab::Artists);
            let artists = music::artists(&shown, sort);
            artists.iter().map(|a| a.name.to_owned()).collect()
        };
        assert!(names.len() > 8, "the fixture's artists: {}", names.len());
        let (first, last) = (names[0].as_str(), names[names.len() - 1].as_str());
        let built = |app: &App, name: &str| {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            ui.find(name).is_ok()
        };
        // Every row while the list has not said how tall its view is.
        app.library.update(Message::GroupsMeasured(ui::Measure {
            tops: Vec::new(),
            height: 0.0,
            viewport: 120.0,
            width: 900.0,
        }));
        let content = names.len() as f32 * 62.0 + 26.0;
        let scroll = |app: &mut App, offset: f32| {
            app.library.update(Message::Scrolled(super::super::Scroll {
                offset,
                viewport: 120.0,
                content,
            }));
        };
        scroll(&mut app, 0.0);
        assert!(built(&app, first) && !built(&app, last), "at the top");
        scroll(&mut app, content - 120.0);
        assert!(!built(&app, first) && built(&app, last), "at the end");
        // With the focus on the first artist, their row stays.
        let key = format!("{ARTIST_KEY}{first}");
        let _ = app.update(msg(Message::RowFocus(key.clone(), true)));
        assert!(built(&app, first) && built(&app, &names[1]) && built(&app, last));
        assert!(
            !built(&app, &names[3]),
            "and the rows between are not built"
        );
        let _ = app.update(msg(Message::RowFocus(key, false)));
        assert!(!built(&app, first));
    }

    /// A song's row is found by the arithmetic, as an album's is: the
    /// arrow keys bring it into view though it was not built.
    #[test]
    fn the_arrow_keys_bring_a_song_not_built_into_view() {
        let mut app = App::new(Screen::Library);
        for message in [
            Message::ShowType(Some(MediaType::Music)),
            Message::MusicTab(MusicTab::Songs),
            Message::SetView(View::List),
        ] {
            let _ = app.update(msg(message));
        }
        app.library.update(Message::GroupsMeasured(ui::Measure {
            tops: Vec::new(),
            height: 0.0,
            viewport: 200.0,
            width: 900.0,
        }));
        let order = app.library.display_order(app.repo.library(), app.today);
        assert!(order.len() >= 2, "the fixture's songs");
        // The list is some screens down, away from the first songs.
        app.library.update(Message::Scrolled(super::super::Scroll {
            offset: 700.0,
            viewport: 200.0,
            content: 4000.0,
        }));
        let far = app.library.scroll.offset;
        let mut scrolled = false;
        for id in &order {
            let _ = app.update(AppMessage::Key(crate::app::KeyPress::Down));
            assert_eq!(app.library.selected.as_deref(), Some(id.as_str()));
            let ((top, bottom), (offset, viewport)) =
                super::super::entries::row_span(&app, id).expect("a song's row");
            assert!(
                top >= offset && bottom <= offset + viewport,
                "{id}: {top} to {bottom} in a view from {offset}"
            );
            scrolled |= offset < far;
        }
        assert!(scrolled, "the list went up to a song");
    }

    /// A row's picture is the artist's, found in the index or not.
    #[test]
    fn a_row_of_artists_shows_what_the_artist_shows() {
        let mut app = App::new(Screen::Library);
        let names: Vec<String> = {
            let entries = &app.repo.library().entries;
            let all: Vec<&Entry> = entries.iter().collect();
            let artists = music::artists(&all, Sort::TitleAz);
            artists.iter().map(|a| a.name.to_owned()).collect()
        };
        assert!(names.len() > 8);
        // One artist has a photo of their own; the others borrow a cover
        // from the same entries, in the same order, either way.
        let _ = app
            .set_artist_photo(&names[0], b"jpeg", crate::covers::PhotoKind::Fetched, None)
            .unwrap();
        let lent = Lent::default();
        let by_library = music::covers_by_artist(&app.repo.library().entries);
        for name in &names {
            assert_eq!(
                row_image(&app, name, &lent),
                artist_image(&app, name),
                "{name}"
            );
            let whole = music::library_covers(&app.repo.library().entries, name);
            assert_eq!(by_library[&name.to_ascii_lowercase()], whole, "{name}");
        }
    }

    /// Music on `tab` in `sort`, long, as the window draws it.
    fn headers(tab: MusicTab, sort: Sort) -> Vec<String> {
        let mut app = App::new(Screen::Library);
        app.library.force_long = true;
        let _ = app.update(msg(Message::ShowType(Some(MediaType::Music))));
        let _ = app.update(msg(Message::MusicTab(tab)));
        let _ = app.update(msg(Message::SetView(View::List)));
        let _ = app.update(msg(Message::Sort(sort)));
        let state = &app.library;
        let listing = state.listing(app.repo.library(), app.today);
        let shown = state.shown_in_tab(&listing, tab);
        let fits = state.rail_fits();
        let found: Vec<String> = match tab {
            MusicTab::Artists => {
                labels(&artist_sections(&music::artists(&shown, sort), sort, fits))
            }
            _ => {
                let listed: Vec<&Entry> = shown
                    .iter()
                    .copied()
                    .filter(|e| music::is_song(e) == (tab == MusicTab::Songs))
                    .collect();
                browse::entry_sections(sort, &listed, fits)
                    .into_iter()
                    .map(|s| s.label)
                    .collect()
            }
        };
        // Each is a header in the list, in the rail's words; one section
        // alone has none.
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        for label in &found {
            assert_eq!(
                ui.find(label.as_str()).is_ok(),
                found.len() >= 2,
                "{tab:?} {sort:?}: {label}"
            );
        }
        found
    }

    #[test]
    fn every_music_tab_is_in_sections_under_every_sort() {
        for sort in Sort::FOR_ARTISTS {
            let found = headers(MusicTab::Artists, sort);
            assert!(found.len() >= 2, "artists, {sort:?}: {found:?}");
        }
        for sort in Sort::WITH_ARTIST {
            let found = headers(MusicTab::Albums, sort);
            assert!(found.len() >= 2, "albums, {sort:?}: {found:?}");
        }
        // The fixture's few songs were all added in one month.
        assert_eq!(headers(MusicTab::Songs, Sort::NewestAdded), ["Oct 25"]);
        assert_eq!(headers(MusicTab::Songs, Sort::YearNewest), ["1981", "1969"]);
    }
}
