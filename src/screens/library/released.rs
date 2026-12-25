//! Home's Just released (decided 2026-12-05; the mockup boards "Home:
//! just released …"): the titles of `just_released` in `settings.json`
//! (`shared`, counted by `just_released`), in Home's right panel under
//! the Active plan and above Recently added, in Recently added's rows:
//! the cover, the title ("Severance · Season 3" for a season), the type
//! in its color ("Show · new season") and the release date on the right,
//! the newest release first. A later part of a season, which the phone
//! lists, is a season's row in everything but its text ("Frieren ·
//! Season 3, Part 2", "Anime · new part") and its date, the item's own. The section is not there when the list is
//! empty or Settings › Discover › Show on Home is off.
//!
//! Up to four rows. With more, the header's "See all N ›" drills the
//! panel in: its content slides out to the left as one piece while the
//! whole list slides in from the right, and ‹, Esc or the mouse's Back
//! button slides back. With four or fewer the header has "Dismiss all".
//! The pointer over a row swaps its date for a round × (Dismiss), but
//! not after a slide until the mouse has really moved, so the row that
//! happens to be under the pointer cannot be dismissed by accident.
//! A click on a row opens its details in the panel; closing them shows
//! the list again, scrolled where it was. Dismissing the last title
//! slides back by itself, and leaving Home resets the panel.

use std::time::{Duration, Instant};

use iced::widget::{Column, Row, button, column, container, mouse_area, row, space, stack, text};
use iced::{Border, Center, Element, Fill};

use super::overview::{LIST_GAP, RowStyle, THUMB_WIDTH, short_day};
use super::{Message, menu};
use crate::animation::{Easing, Slide, Speed};
use crate::app::{App, Message as AppMessage};
use crate::just_released::{self, Row as Title};
use crate::theme::{self, Theme, Tokens};
use crate::ui::{self, FocusExt, Icon};

/// The whole list's scroll area, to return to where it was after a
/// title's details.
pub const LIST_ID: &str = "library-just-released";
/// The rows Home shows before "See all".
pub const ROWS: usize = 4;
/// The drill-in's slide: about 200 ms, easing out, at Plasma's speed.
const SLIDE: Duration = Duration::from_millis(200);
const EASING: Easing = Easing::bezier(0.2, 0.8, 0.2, 1.0);
/// The space between the panel and the list while they slide.
const GAP: f32 = 24.0;

fn msg(message: Message) -> AppMessage {
    AppMessage::Library(message)
}

/// The panel and the list changing places.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moving {
    slide: Slide,
    /// Back to the panel, the list leaving to the right.
    back: bool,
}

/// Just released as Home shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    /// Settings › Discover › Just released › Show on Home: per device,
    /// on by default (`preferences.json`).
    pub on_home: bool,
    /// "See all": the panel drilled in to the whole list.
    pub all: bool,
    pub moving: Option<Moving>,
    /// The row the pointer is over, by its item key.
    pub hover: Option<String>,
    /// The mouse has moved since the last slide: until then no row shows
    /// its ×.
    pub moved: bool,
    /// How far the whole list is scrolled, in px.
    pub offset: f32,
}

impl Default for State {
    fn default() -> State {
        State {
            on_home: true,
            all: false,
            moving: None,
            hover: None,
            moved: true,
            offset: 0.0,
        }
    }
}

impl State {
    fn slide(&mut self, back: bool, speed: Speed, now: Instant) {
        self.moved = false;
        self.moving = (!speed.instant()).then(|| Moving {
            slide: Slide::start(now, speed.scale(SLIDE), EASING),
            back,
        });
    }

    /// "See all N ›": the whole list slides in.
    pub fn open(&mut self, speed: Speed, now: Instant) {
        if !self.all {
            self.all = true;
            self.offset = 0.0;
            self.slide(false, speed, now);
        }
    }

    /// ‹, Esc, the mouse's Back button, or the last title dismissed: back
    /// to the panel as it was.
    pub fn close(&mut self, speed: Speed, now: Instant) {
        if self.all {
            self.all = false;
            self.slide(true, speed, now);
        }
    }

    /// Leaving Home: the panel as it starts, with no slide.
    pub fn reset(&mut self) {
        self.all = false;
        self.moving = None;
        self.hover = None;
        self.moved = true;
        self.offset = 0.0;
    }

    /// The slide is over at `now`.
    pub fn settle(&mut self, now: Instant) {
        if self.moving.is_some_and(|moving| moving.slide.done(now)) {
            self.moving = None;
        }
    }

    pub fn running(&self) -> bool {
        self.moving.is_some()
    }

    /// Whether the row `key` shows its × in place of its date.
    pub fn shows_dismiss(&self, key: &str) -> bool {
        self.moved && self.hover.as_deref() == Some(key)
    }
}

/// The titles Home lists: none while Show on Home is off.
pub fn titles(app: &App) -> Vec<Title<'_>> {
    if !app.library.released.on_home {
        return Vec::new();
    }
    just_released::rows(app.repo.library(), &app.shared.settings, &app.movie_dates)
}

/// The ids of the entries whose covers the panel shows: the first four,
/// or all of them while the whole list is open.
pub fn wanted(app: &App, wants: &mut crate::artwork::Wants) {
    let titles = titles(app);
    let shown = if app.library.released.all || app.library.released.running() {
        titles.len()
    } else {
        ROWS
    };
    wants
        .covers
        .extend(titles.iter().take(shown).map(|t| t.entry.id.clone()));
}

/// The ones it shows when Home is come back to, which resets the panel.
pub fn kept(app: &App, wants: &mut crate::artwork::Wants) {
    let titles = titles(app);
    wants
        .covers
        .extend(titles.iter().take(ROWS).map(|t| t.entry.id.clone()));
}

/// The link at the right of a header: "Dismiss all".
fn dismiss_all<'a>(titles: &[Title<'_>], tokens: &Tokens) -> Element<'a, AppMessage> {
    let keys = titles.iter().map(Title::key).collect();
    ui::header_link(
        "Dismiss all",
        false,
        tokens,
        msg(Message::ReleasedDismiss(keys)),
    )
}

/// "JUST RELEASED 6".
fn heading<'a>(count: usize, tokens: &Tokens) -> Row<'a, AppMessage> {
    row![
        ui::section_header("Just released", tokens),
        ui::figure(count.to_string(), 12.5, tokens.sub),
    ]
    .spacing(8)
    .align_y(Center)
}

/// The section on Home: the header and up to four rows. `None` when
/// there is nothing to list.
pub(super) fn section<'a>(
    app: &'a App,
    style: RowStyle,
    tokens: &Tokens,
) -> Option<Element<'a, AppMessage>> {
    let titles = titles(app);
    if titles.is_empty() {
        return None;
    }
    let link = if titles.len() > ROWS {
        ui::header_link(
            format!("See all {}", titles.len()),
            true,
            tokens,
            msg(Message::ReleasedAll),
        )
    } else {
        dismiss_all(&titles, tokens)
    };
    let header = heading(titles.len(), tokens)
        .push(space::horizontal())
        .push(link)
        .height(24);
    let rows = Column::with_children(
        titles
            .iter()
            .take(ROWS)
            .map(|title| title_row(app, title, style, tokens)),
    );
    Some(column![header, rows].spacing(LIST_GAP).into())
}

/// The whole list, drilled in: ‹, "JUST RELEASED 9" and "Dismiss all",
/// then every title, scrolling inside the panel when they are many.
fn list<'a>(app: &'a App, style: RowStyle, tokens: &Tokens) -> Element<'a, AppMessage> {
    let titles = titles(app);
    let back = button(container(ui::icon(Icon::ChevronLeft, 16.0, tokens.text)).center(Fill))
        .width(28)
        .height(28)
        .padding(0)
        .on_press(msg(Message::ReleasedBack))
        .style(ui::row_style(tokens, false, 7.0))
        .focusable(7.0, tokens);
    let back = ui::tooltip(back, "Back (Esc)".into(), tokens);
    let header = row![back]
        .push(heading(titles.len(), tokens))
        .push(space::horizontal())
        .push(dismiss_all(&titles, tokens))
        .spacing(6)
        .align_y(Center)
        .height(28);
    let rows = Column::with_children(
        titles
            .iter()
            .map(|title| title_row(app, title, style, tokens)),
    );
    let rows = ui::scroll(rows)
        .id(LIST_ID)
        .height(Fill)
        .on_scroll(|viewport| msg(Message::ReleasedScrolled(viewport.absolute_offset().y)));
    column![header, rows].spacing(LIST_GAP).height(Fill).into()
}

/// Home's panel: `home` (the plan, Just released, Recently added), the
/// whole list when it is drilled in, or both on their way past each
/// other while they slide. `fitted` gives each its place in the column.
pub(super) fn panel<'a>(
    app: &'a App,
    style: RowStyle,
    home: impl FnOnce() -> Element<'a, AppMessage>,
    fitted: impl Fn(Element<'a, AppMessage>) -> Element<'a, AppMessage>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let state = &app.library.released;
    let Some(moving) = state.moving else {
        return if state.all {
            fitted(list(app, style, tokens))
        } else {
            fitted(home())
        };
    };
    // How far along: 0 is the panel in place, 1 the list in place.
    let progress = moving.slide.progress(Instant::now());
    let at = if moving.back {
        1.0 - progress
    } else {
        progress
    };
    stack![
        ui::slide_widths(fitted(home()), -at, GAP),
        ui::slide_widths(fitted(list(app, style, tokens)), 1.0 - at, GAP),
    ]
    .into()
}

/// The round × a row shows under the pointer, in place of its date.
fn dismiss_button<'a>(key: String, tokens: &Tokens) -> Element<'a, AppMessage> {
    // Opaque on Glass, where a faint fill over the pane is hard to see.
    let fill = if tokens.theme == Theme::Glass {
        tokens.popover
    } else {
        tokens.raised
    };
    let button = button(container(ui::icon(Icon::Close, 12.0, tokens.text)).center(Fill))
        .width(26)
        .height(26)
        .padding(0)
        .on_press(msg(Message::ReleasedDismiss(vec![key])))
        .style(move |_, _| button::Style {
            background: Some(fill.into()),
            border: Border::default().rounded(13),
            ..button::Style::default()
        })
        .focusable(13.0, tokens);
    ui::tooltip(button, "Dismiss".into(), tokens)
}

/// One title: Recently added's row, with the release date at the right,
/// or the × while the pointer is over it.
fn title_row<'a>(
    app: &'a App,
    title: &Title<'a>,
    style: RowStyle,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let entry = title.entry;
    let key = title.key();
    let name = text(title.title()).size(14).wrapping(text::Wrapping::None);
    let mut content = Row::new().spacing(12).align_y(Center);
    content = match style {
        RowStyle::Dot => content
            .push(ui::dot(tokens.type_color(entry.media), 8.0, 3.0))
            .push(container(name).width(Fill).clip(true)),
        RowStyle::Cover => content
            .push(ui::cover::thumb(
                app.artwork.cover(entry),
                theme::cover_color(&entry.id),
                THUMB_WIDTH,
                entry.media,
                4.0,
            ))
            .push(
                column![
                    name,
                    text(title.type_line())
                        .size(12)
                        .color(tokens.type_text(entry.media))
                ]
                .spacing(2)
                .width(Fill)
                .clip(true),
            ),
    };
    content = if app.library.released.shows_dismiss(&key) {
        content.push(dismiss_button(key.clone(), tokens))
    } else {
        let day = short_day(title.day(), app.today);
        content.push(ui::figure(day, 12.0, tokens.sub))
    };
    let selected = app.library.selected.as_deref() == Some(entry.id.as_str());
    let line = tokens.line;
    let row_button = button(content.height(Fill))
        .width(Fill)
        .height(style.height())
        .padding([4, 8])
        .on_press(msg(Message::Select(entry.id.clone())))
        .style(ui::row_style(
            tokens,
            selected || app.library.menu_on_released(&key),
            0.0,
        ))
        .focusable(0.0, tokens);
    let row_button = mouse_area(row_button)
        .on_enter(msg(Message::ReleasedHover(key.clone())))
        .on_exit(msg(Message::ReleasedLeave(key.clone())))
        .on_right_press(msg(Message::OpenMenu(menu::Target::Released(key))));
    column![
        row_button,
        container(space())
            .width(Fill)
            .height(1)
            .style(move |_| container::background(line))
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::KeyPress;
    use crate::model::{Date, EntryStatus};
    use crate::repo::Operation;
    use crate::screens::Screen;
    use crate::shared::ReleaseDates;

    const GAME: &str = "games/grand-theft-auto-vi-2026";

    fn lib(message: Message) -> AppMessage {
        AppMessage::Library(message)
    }

    /// Home on Dec 5, 2026, last opened on Nov 10: the fixture's Grand
    /// Theft Auto VI came out on Nov 19.
    fn opened() -> App {
        let mut app = App::new(Screen::Library);
        app.today = Date::parse("2026-12-05").unwrap();
        app.shared.settings.last_opened = Date::parse("2026-11-10");
        app.open_libri();
        app
    }

    fn keys(app: &App) -> Vec<String> {
        titles(app).iter().map(Title::key).collect()
    }

    #[test]
    fn opening_libri_lists_what_came_out_and_moves_last_opened() {
        let mut app = opened();
        assert_eq!(keys(&app), [GAME]);
        assert_eq!(app.shared.settings.last_opened, Some(app.today));
        let shown = app.shared.settings.just_released()[0].shown;
        assert_eq!(shown, app.today);
        // The same day again changes nothing; a week later it has left.
        let before = app.shared.settings.clone();
        app.open_libri();
        assert_eq!(app.shared.settings, before);
        app.today = Date::parse("2026-12-12").unwrap();
        app.open_libri();
        assert!(keys(&app).is_empty());
        // The first open ever only records the day.
        let mut first = App::new(Screen::Library);
        first.today = Date::parse("2026-12-05").unwrap();
        first.open_libri();
        assert!(keys(&first).is_empty());
        assert_eq!(first.shared.settings.last_opened, Some(first.today));
    }

    #[test]
    fn a_title_leaves_when_dismissed_started_or_planned() {
        let mut app = opened();
        let _ = app.update(lib(Message::ReleasedDismiss(vec![GAME.into()])));
        assert!(keys(&app).is_empty());

        let mut app = opened();
        app.apply(Operation::SetStatus {
            id: GAME.into(),
            status: EntryStatus::InProgress,
        });
        assert!(keys(&app).is_empty());

        let mut app = opened();
        let plan = app.repo.library().plans[0].id.clone();
        let _ = app.update(lib(Message::OpenMenu(menu::Target::Released(GAME.into()))));
        assert!(app.library.menu_on_released(GAME));
        let items = menu::items(&app, &menu::Target::Released(GAME.into())).unwrap();
        assert_eq!(items.0, "Grand Theft Auto VI");
        let _ = menu::run(&mut app, menu::Action::TogglePlan(plan));
        assert!(keys(&app).is_empty(), "added to a plan");
    }

    /// A later part of a season, as the phone lists it: a season's row
    /// with its own text and its own date.
    #[test]
    fn a_part_is_a_row_like_a_season() {
        const ANIME: &str = "anime/frieren-beyond-journeys-end-2023";
        let mut app = App::new(Screen::Library);
        app.today = Date::parse("2026-12-05").unwrap();
        let (out, shown) = (Date::parse("2026-12-03"), Date::parse("2026-12-04"));
        let part = crate::shared::Item::part(ANIME, 2, 2, out.unwrap(), shown.unwrap());
        app.shared.settings.list_just_released(vec![part]);
        let key = format!("{ANIME}#2.2");
        assert_eq!(keys(&app), [key.as_str()]);
        let title = "Frieren: Beyond Journey's End · Season 2, Part 2";
        {
            let mut ui = iced_test::simulator(app.view());
            assert!(ui.find(title).is_ok());
            assert!(ui.find("Anime · new part").is_ok());
            assert!(
                ui.find("Dec 3").is_ok(),
                "the item's date, not the season's"
            );
        }
        // The menu is the anime's, named after the part; a click opens
        // the anime's details.
        let target = menu::Target::Released(key.clone());
        assert_eq!(menu::items(&app, &target).unwrap().0, title);
        let _ = app.update(lib(Message::Select(ANIME.into())));
        assert_eq!(app.library.selected.as_deref(), Some(ANIME));
        // Changing something else in the library leaves it waiting, its
        // season being under way; Dismiss takes out the part.
        app.apply(Operation::SetStatus {
            id: GAME.into(),
            status: EntryStatus::InProgress,
        });
        assert_eq!(keys(&app), [key.as_str()]);
        let _ = app.update(lib(Message::OpenMenu(target)));
        let _ = menu::run(&mut app, menu::Action::Dismiss);
        assert!(app.shared.settings.just_released().is_empty());
    }

    #[test]
    fn show_on_home_hides_the_section_on_this_computer_only() {
        let mut app = opened();
        let off = crate::screens::settings::Message::JustReleasedOnHome(false);
        let _ = app.update(AppMessage::Settings(off));
        assert!(keys(&app).is_empty());
        assert_eq!(app.shared.settings.just_released().len(), 1);
    }

    #[test]
    fn see_all_drills_in_and_esc_goes_back() {
        let mut app = App::new(Screen::Library);
        app.speed = Speed::NORMAL;
        app.look_just_released(6);
        let count = keys(&app).len();
        assert!(count > ROWS);
        {
            let mut ui = iced_test::simulator(app.view());
            assert!(ui.find(format!("See all {count}")).is_ok());
            assert!(ui.find("Dismiss all").is_err());
        }
        let _ = app.update(lib(Message::ReleasedAll));
        let state = &app.library.released;
        assert!(state.all && state.running() && !state.moved);
        // The row under the pointer shows no × until the mouse moves.
        let key = keys(&app)[0].clone();
        let _ = app.update(lib(Message::ReleasedHover(key.clone())));
        assert!(!app.library.released.shows_dismiss(&key));
        let _ = app.update(lib(Message::ReleasedMoved));
        assert!(app.library.released.shows_dismiss(&key));
        // Another row's leave does not clear this one's hover.
        let _ = app.update(lib(Message::ReleasedLeave("other".into())));
        assert!(app.library.released.shows_dismiss(&key));
        {
            let mut ui = iced_test::simulator(app.view());
            assert!(ui.find("Dismiss all").is_ok());
        }
        // A title's details open over the list; Esc closes them first,
        // then the list.
        let id = titles(&app)[0].entry.id.clone();
        let _ = app.update(lib(Message::Select(id)));
        let _ = app.update(AppMessage::Key(KeyPress::Escape));
        assert!(app.library.released.all && !app.library.pane_open());
        let _ = app.update(AppMessage::Key(KeyPress::Escape));
        assert!(!app.library.released.all);

        // Dismissing the last title goes back by itself.
        let _ = app.update(lib(Message::ReleasedAll));
        let _ = app.update(lib(Message::ReleasedDismiss(keys(&app))));
        assert!(!app.library.released.all);

        // Leaving Home resets the panel.
        app.look_just_released(6);
        let _ = app.update(lib(Message::ReleasedAll));
        let _ = app.update(AppMessage::Show(Screen::Settings));
        assert!(!app.library.released.all && !app.library.released.running());
    }

    #[test]
    fn four_or_fewer_have_dismiss_all_and_none_hides_the_section() {
        let mut app = App::new(Screen::Library);
        app.look_just_released(3);
        {
            let mut ui = iced_test::simulator(app.view());
            assert!(ui.find("JUST RELEASED").is_ok());
            assert!(ui.find("Dismiss all").is_ok());
        }
        app.look_just_released(0);
        let mut ui = iced_test::simulator(app.view());
        assert!(ui.find("JUST RELEASED").is_err());
    }

    #[test]
    fn release_dates_is_a_shared_setting() {
        let mut app = App::new(Screen::Settings);
        assert_eq!(app.shared.settings.release_dates, ReleaseDates::Both);
        for dates in ReleaseDates::ALL {
            let pick = crate::screens::settings::Message::ReleaseDates(dates);
            let _ = app.update(AppMessage::Settings(pick));
            assert_eq!(app.shared.settings.release_dates, dates);
            let mut ui = iced_test::simulator(app.view());
            let help = crate::screens::settings::release_dates_help(dates);
            assert!(ui.find(help).is_ok(), "{help}");
        }
    }
}
