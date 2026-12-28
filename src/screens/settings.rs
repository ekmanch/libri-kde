//! Settings (docs/DESIGN.md 4.5): Appearance, Library source (with the row
//! that opens the Library data page, `library_data`), Plans,
//! Games, Discover (the daily check's switch, Last checked with Check
//! now, and Following with the button that opens its window), Keyboard
//! and mouse (a row that opens the shortcuts' window), and About, with an
//! "On this page" rail. Changes apply right away: the look goes to
//! `preferences.json`; Plans, Games and Discover go to `settings.json`
//! beside the library (`shared`), which the phone reads too.

use iced::alignment::Vertical;
use iced::widget::{
    Column, Row, button, column, container, operation, rich_text, row, scrollable, space, span,
    text,
};
use iced::{Background, Border, Center, Color, Element, Fill, FillPortion, Padding, Task};

use super::library::SidebarTags;
use super::setup;
use super::shell::shell;
use crate::app::{App, Message as AppMessage};
use crate::keymap::{Action, Combo, Keymap};
use crate::model::MediaType;
use crate::settings::{Missing, PLATFORMS, SyncState, ThemeChoice};
use crate::shared::{Edit, ReleaseDates};
use crate::theme::{self, Accent, Theme, Tokens, font};
use crate::ui::{self, ButtonKind, FocusExt, Icon};

/// The settings' scroll area, for the rail's jumps.
pub const SCROLL_ID: &str = "settings-scroll";
pub const SECTIONS: [&str; 9] = [
    "Appearance",
    "Library source",
    "Plans",
    "Movies",
    "Games",
    "Music",
    "Discover",
    "Keyboard and mouse",
    "About",
];

/// Where each section of a page starts, from the top, and how far the page
/// is scrolled, for the rail's current section.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    pub tops: Vec<f32>,
    pub offset: f32,
    pub at_end: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub place: Place,
    /// The Library data page, while it is open in place of the settings.
    pub data: Option<super::library_data::State>,
    /// Disconnect, in two steps: confirm, then keep or delete the library
    /// on this computer.
    pub disconnect: Option<DisconnectStep>,
    /// The open-source licenses dialog.
    pub licenses_open: bool,
    /// The shortcut waiting for its new keys, and why the last keys
    /// pressed for it were refused.
    pub recording: Option<Action>,
    pub key_warning: Option<String>,
    /// The Keyboard and mouse window, which lists every shortcut.
    pub keys_open: bool,
    /// Your covers: the check for online covers and the unused files.
    pub covers: super::your_covers::State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisconnectStep {
    Confirm,
    KeepOrDelete,
}

impl Place {
    /// The section the rail marks: the last one scrolled past, or the
    /// last of all at the end of the page.
    pub fn current_section(&self) -> usize {
        if self.at_end && !self.tops.is_empty() {
            return self.tops.len() - 1;
        }
        self.tops
            .iter()
            .rposition(|&top| top <= self.offset + 1.0)
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// A rail link: scrolls to the section.
    Jump(usize),
    Scrolled {
        offset: f32,
        at_end: bool,
    },
    Measured(Vec<f32>),
    Theme(ThemeChoice),
    Flat(bool),
    SidebarTags(SidebarTags),
    TypeBoxes(bool),
    Accent(Accent),
    SyncNow,
    ReplaceToken,
    /// "Disconnect repository": the first step.
    Disconnect,
    /// The first step's Disconnect: on to keep or delete.
    ConfirmDisconnect,
    /// Keeps the library on this computer, disconnected.
    DisconnectKeep,
    /// Deletes it from this computer and opens the setup.
    DisconnectDelete,
    CloseDisconnect,
    /// "Library not found": the setup at the step for what is gone (the
    /// file, the branch or the repo), with the rest of the connection
    /// kept.
    PickFile,
    /// "Change repository or file…": the setup's Connect step with the
    /// connection and the token kept.
    Change,
    /// Local mode's "Connect to GitHub".
    Connect,
    OpenLicenses,
    CloseLicenses,
    /// A data source's row: its website.
    OpenSource(&'static str),
    /// With no repository: opens the setup's Connect step.
    SetUp,
    Timeline(bool),
    Seasonal(bool),
    Platform(Option<String>),
    /// Movies › Release dates: which of a movie's dates is shown.
    ReleaseDates(ReleaseDates),
    /// Music › Composers tag group: whether music has the Composers tag
    /// category before the library holds a composer tag.
    Composers(bool),
    /// Discover's master switch, "Check for new releases".
    Discover(bool),
    /// Discover › Just released › Show on Home, on this computer.
    JustReleasedOnHome(bool),
    /// "Show shortcuts": the Keyboard and mouse window.
    OpenKeys,
    /// Its Done or a click beside it; a shortcut waiting for keys stops
    /// waiting.
    CloseKeys,
    /// A shortcut's keys clicked: waits for new ones, or stops waiting.
    Record(Action),
    /// The keys pressed while waiting: Esc alone cancels.
    Recorded(Combo),
    ResetKeys,
    /// Library data › Your covers.
    Covers(super::your_covers::Message),
    /// Library source › Library data: opens the page.
    OpenLibraryData,
    Data(super::library_data::Message),
}

fn msg(message: Message) -> AppMessage {
    AppMessage::Settings(message)
}

/// A change to `settings.json`, named for its commit.
fn change(app: &mut App, edit: Edit) {
    let summary = crate::shared::summary(&edit, None, &app.shared.settings);
    app.change_shared(edit, summary);
}

pub fn update(app: &mut App, message: Message) -> Task<AppMessage> {
    if let Message::Covers(message) = message {
        return super::your_covers::update(app, message);
    }
    let page = &mut app.settings_page;
    match message {
        Message::Covers(_) => {}
        Message::OpenLibraryData => super::library_data::open(app),
        Message::Data(message) => return super::library_data::update(app, message),
        Message::Jump(index) => {
            if let Some(&top) = page.place.tops.get(index) {
                let offset = scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(top),
                };
                return operation::scroll_to(SCROLL_ID, offset);
            }
        }
        Message::Scrolled { offset, at_end } => {
            page.place.offset = offset;
            page.place.at_end = at_end;
        }
        Message::Measured(tops) => page.place.tops = tops,
        Message::Theme(choice) => app.settings.theme = choice,
        Message::Flat(flat) => app.settings.flat = flat,
        Message::SidebarTags(mode) => app.library.sidebar_tags = mode,
        Message::TypeBoxes(on) => app.library.type_boxes = on,
        Message::Accent(accent) => app.settings.accent = accent,
        Message::SyncNow => return app.sync_now(),
        Message::ReplaceToken => return setup::update(app, setup::Message::ReplaceToken),
        Message::Disconnect => page.disconnect = Some(DisconnectStep::Confirm),
        Message::ConfirmDisconnect => page.disconnect = Some(DisconnectStep::KeepOrDelete),
        Message::DisconnectKeep => {
            // The token, the queue and the sync base go; the library stays
            // and can be browsed and edited until a repo is connected.
            page.disconnect = None;
            app.source = None;
            app.kept_locally = true;
            app.screen = super::Screen::Library;
            return app.disconnect(true);
        }
        Message::DisconnectDelete => {
            page.disconnect = None;
            let task = app.disconnect(false);
            app.source = None;
            app.kept_locally = false;
            app.setup = if app.mock {
                setup::State::at(setup::Step::Welcome, None)
            } else {
                setup::State::real(setup::Step::Welcome, None)
            };
            app.screen = super::Screen::Setup;
            return task;
        }
        Message::CloseDisconnect => page.disconnect = None,
        Message::PickFile => {
            let step = match app.sync {
                SyncState::NotFound(Missing::Repo) => setup::Step::Connect,
                SyncState::NotFound(Missing::Branch) => setup::Step::Branch,
                _ => setup::Step::File,
            };
            return reconnect(app, step);
        }
        Message::Change => return reconnect(app, setup::Step::Connect),
        Message::Connect | Message::SetUp => {
            app.setup = if app.mock {
                setup::State::at(setup::Step::Connect, None)
            } else {
                setup::State::real(setup::Step::Connect, app.connection.as_ref())
            };
            app.screen = super::Screen::Setup;
        }
        Message::OpenLicenses => page.licenses_open = true,
        Message::CloseLicenses => page.licenses_open = false,
        Message::OpenSource(url) => crate::app::open_url(url),
        // These four live in `settings.json` beside the library, so the
        // phone has them too.
        Message::Timeline(on) => change(app, Edit::Timeline(on)),
        Message::ReleaseDates(dates) => change(app, Edit::ReleaseDates(dates)),
        // The group stays while the library holds composer tags, so the
        // switch is not pressed then; a message that comes all the same
        // changes nothing.
        Message::Composers(on) => {
            if app.repo.library().composers() == 0 {
                change(app, Edit::Composers(on));
            }
        }
        // On this computer alone (`preferences.json`).
        Message::JustReleasedOnHome(on) => app.library.released.on_home = on,
        Message::Seasonal(on) => change(app, Edit::Seasonal(on)),
        Message::Platform(platform) => change(app, Edit::Platform(platform)),
        Message::Discover(on) => {
            if !on {
                app.discover.stop();
            }
            change(app, Edit::Enabled(on));
            if on {
                return app.update(AppMessage::Discover(crate::discover::Message::Check));
            }
        }
        Message::OpenKeys => page.keys_open = true,
        Message::CloseKeys => {
            page.keys_open = false;
            page.recording = None;
            page.key_warning = None;
        }
        Message::Record(action) => {
            page.recording = (page.recording != Some(action)).then_some(action);
            page.key_warning = None;
        }
        Message::Recorded(combo) => {
            let Some(action) = page.recording else {
                return Task::none();
            };
            let cancel = combo.key == "Esc" && !combo.ctrl && !combo.alt && !combo.shift;
            if cancel {
                page.recording = None;
                page.key_warning = None;
                return Task::none();
            }
            match app.keymap.bind(action, combo) {
                Ok(()) => {
                    page.recording = None;
                    page.key_warning = None;
                }
                Err(why) => page.key_warning = Some(why),
            }
        }
        Message::ResetKeys => {
            app.keymap.reset();
            page.recording = None;
            page.key_warning = None;
        }
    }
    Task::none()
}

/// The setup from Settings while a repository is connected, at `step`:
/// the connection, the token and the client in use, so nothing is typed
/// again, and Back on that step (or at Connect) returns here. Where the
/// wizard meets another existing file it asks "Which library?", since
/// this computer's library is one to keep; the queue goes with the
/// answer (`App::connect`). Opened at Branch, the repo's branches load
/// at once.
fn reconnect(app: &mut App, step: setup::Step) -> Task<AppMessage> {
    let mut state = if app.mock {
        setup::State::at(step, app.source.as_ref())
    } else {
        let mut state = setup::State::real(step, app.connection.as_ref());
        if let Some(token) = &app.token {
            state.token = token.clone();
        }
        if let Some(source) = &app.source {
            state.branches = vec![setup::Branch {
                name: source.branch.clone(),
                info: "The connected branch".into(),
                default: true,
            }];
        }
        state.client = app.github.clone().map(setup::ClientHandle);
        state
    };
    state.from = Some((super::Screen::Settings, step));
    state.choice = setup::Choice::Existing;
    app.setup = state;
    app.screen = super::Screen::Setup;
    if step == setup::Step::Branch && !app.mock {
        return setup::load_branches(&mut app.setup);
    }
    Task::none()
}

/// Esc: closes the licenses or the Disconnect dialog, or stops waiting
/// for a shortcut's keys, and closes the Keyboard and mouse window only
/// when no shortcut was waiting. False when none of them was open.
pub fn dismiss_top(app: &mut App) -> bool {
    let page = &mut app.settings_page;
    page.key_warning = None;
    let on_top =
        std::mem::take(&mut page.licenses_open) || super::your_covers::dismiss(&mut page.covers);
    if on_top || (app.screen == super::Screen::Settings && super::library_data::dismiss(app)) {
        return true;
    }
    let page = &mut app.settings_page;
    false
        || page.disconnect.take().is_some()
        || page.recording.take().is_some()
        || std::mem::take(&mut page.keys_open)
}

pub fn view(app: &App) -> Element<'_, AppMessage> {
    if let Some(page) = &app.settings_page.data {
        return super::library_data::view(app, page);
    }
    let tokens = app.tokens();
    let header = container(
        row![
            ui::heading("Settings", &tokens),
            space::horizontal(),
            text("Changes apply right away").size(13).color(tokens.sub),
        ]
        .align_y(Center),
    )
    .height(64)
    .padding(Padding::new(0.0).left(40).right(28));

    let sections = ui::Groups::new(
        [
            appearance(app, &tokens),
            source(app, &tokens),
            plans(app, &tokens),
            movies(app, &tokens),
            games(app, &tokens),
            music(app, &tokens),
            discover(app, &tokens),
            keys(app, &tokens),
            about(app, &tokens),
        ],
        |measure| msg(Message::Measured(measure.tops)),
    );
    let scroll = ui::scroll(
        container(container(sections).max_width(860))
            .width(Fill)
            .padding(Padding::new(0.0).left(40).right(40).bottom(48)),
    )
    .id(SCROLL_ID)
    .on_scroll(|viewport| {
        let offset = viewport.absolute_offset().y;
        let at_end = offset + viewport.bounds().height >= viewport.content_bounds().height - 1.0;
        msg(Message::Scrolled { offset, at_end })
    })
    .height(Fill);
    let links = rail(
        SECTIONS,
        app.settings_page.place.current_section(),
        |index| msg(Message::Jump(index)),
        &tokens,
    );
    let body = row![scroll, links];
    let content = column![header, body];

    let page = &app.settings_page;
    let (dialog, close) = match page.disconnect {
        Some(step) => (
            Some(disconnect_dialog(app, step, &tokens)),
            msg(Message::CloseDisconnect),
        ),
        None if page.licenses_open => (Some(licenses_dialog(&tokens)), msg(Message::CloseLicenses)),
        None if page.keys_open => (Some(keys_dialog(app, &tokens)), msg(Message::CloseKeys)),
        None => (None, msg(Message::CloseDisconnect)),
    };
    ui::modal(shell(app, content), dialog, close, &tokens)
}

/// "On this page": one link per section, the current one marked.
pub(super) fn rail<'a, const N: usize>(
    sections: [&'a str; N],
    current: usize,
    jump: impl Fn(usize) -> AppMessage,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let mut links = Column::new().spacing(2).push(
        container(
            text("ON THIS PAGE")
                .size(11)
                .font(font::SEMIBOLD)
                .color(tokens.sub),
        )
        .padding(Padding::new(0.0).left(10).right(10).bottom(8)),
    );
    for (index, name) in sections.into_iter().enumerate() {
        let on = index == current;
        let weight = if on { font::SEMIBOLD } else { font::REGULAR };
        // The links are in the text color, so they stand apart from the
        // gray header; the button centers its text itself, since a
        // button lays its content out at the top.
        let link = text(name).size(13.5).font(weight).color(tokens.text);
        links = links.push(
            button(container(link).align_y(Center).height(Fill))
                .width(Fill)
                .height(30)
                .padding([0, 10])
                .on_press(jump(index))
                .style(ui::row_style(tokens, on, 7.0))
                .focusable(7.0, tokens),
        );
    }
    container(links)
        .width(220)
        .padding(Padding::new(0.0).top(8).right(28))
        .into()
}

/// A section: its title, then its settings `gap` apart, with the 44 px
/// gap to the next section below.
pub(super) fn section<'a>(
    title: &'a str,
    rows: Vec<Element<'a, AppMessage>>,
    gap: f32,
    top: f32,
    bottom: f32,
) -> Element<'a, AppMessage> {
    container(
        column![
            text(title).size(20).font(font::EXTRABOLD),
            Column::with_children(rows).spacing(gap)
        ]
        .spacing(gap),
    )
    .width(Fill)
    .padding(Padding::new(0.0).top(top).bottom(bottom))
    .into()
}

/// A setting: its name and help in a 230 px column, the control beside.
pub(super) fn setting<'a>(
    name: &'a str,
    help: String,
    control: impl Into<Element<'a, AppMessage>>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    setting_notes(name, [help], control, tokens)
}

/// A setting with several paragraphs of help under its name.
fn setting_notes<'a>(
    name: &'a str,
    help: impl IntoIterator<Item = String>,
    control: impl Into<Element<'a, AppMessage>>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let sub = tokens.sub;
    let words = help
        .into_iter()
        .fold(
            column![text(name).size(14.5).font(font::SEMIBOLD)],
            |words, help| words.push(help_text(help, sub)),
        )
        .spacing(4)
        .width(230);
    row![words, control.into()]
        .spacing(28)
        .align_y(Vertical::Top)
        .into()
}

/// A paragraph of help; what stands between backticks (a path) is in mono.
fn help_text<'a>(help: String, color: Color) -> Element<'a, AppMessage> {
    if !help.contains('`') {
        return text(help).size(13).line_height(1.45).color(color).into();
    }
    let spans: Vec<_> = help
        .split('`')
        .enumerate()
        .map(|(index, words)| match index % 2 {
            0 => span(words.to_owned()),
            _ => span(words.to_owned()).font(font::MONO).size(12),
        })
        .collect();
    rich_text::<(), AppMessage, _, _>(spans)
        .size(13)
        .line_height(1.45)
        .color(color)
        .into()
}

fn appearance<'a>(app: &'a App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let settings = &app.settings;
    let flat = settings.flat;
    let style = segment(
        [
            ("Two-tone", !flat, Message::Flat(false)),
            ("Flat", flat, Message::Flat(true)),
        ],
        tokens,
    );
    let mode = app.library.sidebar_tags;
    let tags = segment(
        [
            (
                "Pinned",
                mode == SidebarTags::Pinned,
                Message::SidebarTags(SidebarTags::Pinned),
            ),
            (
                "Most used",
                mode == SidebarTags::MostUsed,
                Message::SidebarTags(SidebarTags::MostUsed),
            ),
        ],
        tokens,
    );
    let boxes = app.library.type_boxes;
    let type_boxes = segment(
        [
            ("Off", !boxes, Message::TypeBoxes(false)),
            ("On", boxes, Message::TypeBoxes(true)),
        ],
        tokens,
    );
    let tag_help = match mode {
        SidebarTags::Pinned => "The sidebar shows the tags you pin, up to 8.",
        SidebarTags::MostUsed => "The sidebar shows your 6 most-used tags and updates on its own.",
    };
    let box_help = if boxes {
        "Each type in the sidebar gets a checkbox in its color: the box adds or removes the type, the name shows only that type. Ctrl+click works too."
    } else {
        "Click a type to show only it; Ctrl+click adds or removes more. Picked types also show as chips, and Filter has a Type section."
    };
    let accents = accent_picker(app, tokens);
    section(
        "Appearance",
        vec![
            setting(
                "Theme",
                settings.theme.help(app.plasma_dark),
                theme_cards(app, tokens),
                tokens,
            ),
            setting(
                "Background style",
                settings.flat_help(tokens.theme).into(),
                style,
                tokens,
            ),
            setting("Sidebar tags", tag_help.into(), tags, tokens),
            setting("Type checkboxes", box_help.into(), type_boxes, tokens),
            setting(
                "Accent color",
                "One color for buttons, progress, selection, checks and toggles. The row sets how strong it is. The dark theme has no Soft and shows Pastel instead.".into(),
                accents,
                tokens,
            ),
        ],
        26.0,
        8.0,
        44.0,
    )
}

/// Two joined choices, the picked one in the selection gray.
fn segment<'a>(items: [(&'a str, bool, Message); 2], tokens: &Tokens) -> Element<'a, AppMessage> {
    container(ui::segmented(
        items.map(|(label, on, message)| (label, on, msg(message))),
        36.0,
        tokens,
    ))
    .width(220)
    .into()
}

/// The six theme cards, three to a row, each with a small preview.
fn theme_cards<'a>(app: &App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let mut rows = Column::new().spacing(14);
    for chunk in ThemeChoice::ALL.chunks(3) {
        let mut cards = Row::new().spacing(14);
        for choice in chunk {
            cards = cards.push(theme_card(*choice, app, tokens));
        }
        for _ in chunk.len()..3 {
            cards = cards.push(space().width(Fill));
        }
        rows = rows.push(cards);
    }
    rows.into()
}

fn theme_card<'a>(choice: ThemeChoice, app: &App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let tokens = *tokens;
    let on = app.settings.theme == choice;
    let words = column![
        text(choice.label()).size(14).font(font::SEMIBOLD),
        text(choice.blurb()).size(12.5).color(tokens.sub),
    ]
    .spacing(2)
    .padding([0, 2]);
    button(column![theme_preview(choice), words].spacing(9))
        .width(Fill)
        .padding(8)
        .on_press(msg(Message::Theme(choice)))
        .style(move |_, status| button::Style {
            background: match status {
                _ if on => Some(Background::Color(tokens.selection)),
                button::Status::Hovered => Some(Background::Color(tokens.hover)),
                _ => None,
            },
            text_color: tokens.text,
            border: Border::default().rounded(12),
            ..button::Style::default()
        })
        .focusable(12.0, &tokens)
}

/// Which part of a theme's miniature a preview shows: the whole window,
/// or the left or right half for the System card's split.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Whole,
    Left,
    Right,
}

/// An 86 px miniature of the window in the theme: a sidebar with three
/// bars and a content pane with three covers. System is Graphite on the
/// left and Light on the right.
fn theme_preview<'a>(choice: ThemeChoice) -> Element<'a, AppMessage> {
    let inner: Element<'a, AppMessage> = match choice {
        ThemeChoice::Fixed(theme) => miniature(Tokens::new(theme, Accent::DEFAULT), Part::Whole),
        ThemeChoice::System => row![
            miniature(Tokens::new(Theme::Graphite, Accent::DEFAULT), Part::Left),
            miniature(Tokens::new(Theme::Light, Accent::DEFAULT), Part::Right),
        ]
        .into(),
    };
    // No outline: the miniature fills the preview and draws over it, and
    // Glass's see-through one showed it as a rounded line inside its
    // square corners. Glass sits on a stand-in for the wallpaper instead,
    // so it reads the same on every theme's page.
    let backdrop = matches!(choice, ThemeChoice::Fixed(theme) if theme.is_glass())
        .then_some(Background::Color(theme::WALLPAPER));
    container(inner)
        .width(Fill)
        .height(86)
        .clip(true)
        .style(move |_| container::Style {
            background: backdrop,
            ..container::Style::default()
        })
        .into()
}

fn miniature<'a>(t: Tokens, part: Part) -> Element<'a, AppMessage> {
    const TILES: [u32; 3] = [0x4B5F8A, 0x8A6E3F, 0x3F8A6E];
    let faint = if t.light {
        Color::from_rgba8(0, 0, 0, 0.12)
    } else {
        Color::from_rgba8(255, 255, 255, 0.16)
    };
    let bar = |portion: u16, rest: u16, color: Color| {
        row![
            container(space())
                .width(FillPortion(portion))
                .height(5)
                .style(move |_| container::background(color).border(Border::default().rounded(3))),
            space().width(FillPortion(rest)),
        ]
    };
    let sidebar = container(
        column![
            bar(7, 3, t.type_color(MediaType::Movies)),
            bar(11, 9, faint),
            bar(31, 19, faint),
        ]
        .spacing(6),
    )
    .padding([12, 8]);
    let tiles = match part {
        Part::Whole => &TILES[..],
        Part::Left => &TILES[..1],
        Part::Right => &TILES[1..],
    };
    let tiles = Row::with_children(tiles.iter().map(|&tile| {
        let color = Color::from_rgb8((tile >> 16) as u8, (tile >> 8) as u8, tile as u8);
        container(space())
            .width(Fill)
            .height(Fill)
            .style(move |_| container::background(color).border(Border::default().rounded(4)))
            .into()
    }))
    .spacing(6);
    let content = t.content;
    let radius = if part == Part::Right {
        Border::default()
    } else {
        Border {
            radius: iced::border::Radius::default().top_left(8),
            ..Border::default()
        }
    };
    let pane = container(
        container(tiles)
            .padding(10)
            .height(Fill)
            .width(Fill)
            .style(move |_| container::background(content).border(radius)),
    )
    .padding(Padding::new(0.0).top(10))
    .height(Fill)
    .width(Fill);
    let layout: Element<'a, AppMessage> = match part {
        Part::Whole => row![sidebar.width(FillPortion(3)), pane.width(FillPortion(7))].into(),
        Part::Left => row![sidebar.width(FillPortion(3)), pane.width(FillPortion(2))].into(),
        Part::Right => pane.into(),
    };
    let chrome = t.chrome;
    container(layout)
        .width(Fill)
        .height(Fill)
        .style(move |_| container::background(chrome))
        .into()
}

/// The accent picker: the Soft, Pastel and Vivid rows of seven colors,
/// then a divider and Mono on its own. Swatches are 28 px, 40 px apart,
/// the rows 44 px apart; each sits in a 38 px cell that draws the ring
/// of the picked one, 5 px outside the swatch.
fn accent_picker<'a>(app: &App, tokens: &Tokens) -> Element<'a, AppMessage> {
    const CELL: f32 = 38.0;
    // The dark themes have no Soft: a Soft pick shows as its Pastel, and
    // the Soft row stays where it is but cannot be picked.
    let current = app.settings.accent.shown(tokens.light);
    let rows = Column::with_children(theme::Strength::ALL.map(|strength| {
        let off = strength == theme::Strength::Soft && !tokens.light;
        let label = text(strength.label())
            .size(theme::size::SECTION)
            .font(font::SEMIBOLD)
            .color(if off { theme::LABEL_OFF } else { tokens.text })
            .width(59);
        let swatches = theme::Hue::ALL.map(|hue| {
            if off {
                swatch_off(tokens)
            } else {
                accent_swatch(Accent::Color(strength, hue), current, tokens)
            }
        });
        row![label, Row::with_children(swatches).spacing(2)]
            .align_y(Center)
            .into()
    }))
    .spacing(6);
    let line = tokens.line;
    let divider = container(space())
        .width(1)
        .height(108)
        .style(move |_| container::background(line));
    let mono = column![
        space().height(CELL + 6.0),
        accent_swatch(Accent::Mono, current, tokens),
        space().height(3),
        text("Mono").size(11).color(tokens.sub),
    ]
    .align_x(Center);
    row![rows, space().width(19), divider, space().width(10), mono]
        .align_y(Center)
        .into()
}

/// What a Soft swatch says on a dark theme.
const SOFT_OFF: &str = "Soft colors are only available in light theme";

/// A Soft swatch on a dark theme, in the place it has on Light: gray
/// with the outline, not a button (nothing to press or to focus), the
/// not-allowed pointer over it and `SOFT_OFF` as its tooltip.
fn swatch_off<'a>(tokens: &Tokens) -> Element<'a, AppMessage> {
    let line = tokens.line;
    let disc = container(space()).width(28).height(28).style(move |_| {
        container::background(theme::SWATCH_OFF)
            .border(Border::default().rounded(14).width(1).color(line))
    });
    let cell = iced::widget::mouse_area(container(disc).center_x(38).center_y(38))
        .interaction(iced::mouse::Interaction::NotAllowed);
    ui::tooltip(cell, SOFT_OFF.into(), tokens)
}

/// One swatch of the picker, in the fill its theme draws, with its name
/// as the tooltip ("Pastel Rose"). Soft swatches have an outline, so they
/// show on white; the picked one has a 2 px ring in the text color.
fn accent_swatch<'a>(accent: Accent, current: Accent, tokens: &Tokens) -> Element<'a, AppMessage> {
    let tokens = *tokens;
    let on = accent == current;
    let color = accent.swatch(tokens.light);
    let outlined = matches!(accent, Accent::Color(theme::Strength::Soft, _));
    let disc = container(space()).width(28).height(28).style(move |_| {
        let mut border = Border::default().rounded(14);
        if outlined {
            border = border.width(1).color(tokens.line);
        }
        container::background(color).border(border)
    });
    let swatch = button(container(disc).center(Fill))
        .width(38)
        .height(38)
        .padding(0)
        .on_press(msg(Message::Accent(accent)))
        .style(move |_, _| button::Style {
            border: Border::default()
                .rounded(19)
                .width(if on { 2 } else { 0 })
                .color(tokens.text),
            ..button::Style::default()
        })
        .focusable(19.0, &tokens);
    ui::tooltip(swatch, accent.name(), &tokens)
}

/// Library source: the connection's state, its fields, the token and
/// Disconnect; or Set up when nothing is connected.
fn source<'a>(app: &'a App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let library = app.repo.library();
    let control: Element<'a, AppMessage> = match &app.source {
        Some(source) => {
            let ((fill, frame, title_color), dot, title, detail, action) = match &app.sync {
                SyncState::TokenExpired => (
                    (tokens.danger_fill, None, tokens.text),
                    tokens.danger,
                    "Token expired",
                    "Libri can't sync until you add a new token.".to_owned(),
                    ui::sized_button(
                        "Replace token",
                        ButtonKind::Primary,
                        32.0,
                        *tokens,
                        Some(msg(Message::ReplaceToken)),
                    ),
                ),
                SyncState::Conflict { .. } => (
                    (tokens.danger_fill, None, tokens.text),
                    tokens.danger,
                    "Changed here and on GitHub",
                    "Pick which copy to keep".to_owned(),
                    ui::sized_button(
                        "Choose",
                        ButtonKind::Outline,
                        32.0,
                        *tokens,
                        Some(AppMessage::Sync(crate::app::SyncMessage::OpenConflict)),
                    ),
                ),
                SyncState::Unreadable { reason, .. } => (
                    (tokens.danger_fill, None, tokens.text),
                    tokens.danger,
                    "GitHub's copy can't be read",
                    format!("{reason}. Fix the file on GitHub, or keep this computer's copy."),
                    ui::sized_button(
                        "Choose",
                        ButtonKind::Outline,
                        32.0,
                        *tokens,
                        Some(AppMessage::Sync(crate::app::SyncMessage::OpenConflict)),
                    ),
                ),
                SyncState::BesideUnreadable { file, reason } => (
                    (tokens.danger_fill, None, tokens.text),
                    tokens.danger,
                    SyncState::beside_title(file),
                    SyncState::beside_text(reason),
                    ui::sized_button(
                        "Check again",
                        ButtonKind::Outline,
                        32.0,
                        *tokens,
                        Some(AppMessage::Sync(crate::app::SyncMessage::Retry)),
                    ),
                ),
                SyncState::NotFound(missing) => (
                    (tokens.danger_fill, None, tokens.text),
                    tokens.danger,
                    "Library not found on GitHub",
                    format!(
                        "{} {}",
                        SyncState::missing_text(*missing, Some(source)),
                        match missing {
                            Missing::File => "Pick the file again, or restore it on GitHub.",
                            Missing::Branch => "Pick the branch again, or restore it on GitHub.",
                            Missing::Repo => "Connect again, or restore it on GitHub.",
                        }
                    ),
                    ui::sized_button(
                        match missing {
                            Missing::File => "Pick a file",
                            Missing::Branch => "Pick a branch",
                            Missing::Repo => "Reconnect",
                        },
                        ButtonKind::Outline,
                        32.0,
                        *tokens,
                        Some(msg(Message::PickFile)),
                    ),
                ),
                SyncState::Failed { kept } => (
                    (tokens.danger_fill, None, tokens.text),
                    tokens.danger,
                    "Could not save",
                    format!(
                        "GitHub didn't answer. {kept} {} kept on this computer; Libri tries again by itself.",
                        if *kept == 1 {
                            "change is"
                        } else {
                            "changes are"
                        }
                    ),
                    ui::sized_button(
                        "Retry",
                        ButtonKind::Outline,
                        32.0,
                        *tokens,
                        Some(AppMessage::Sync(crate::app::SyncMessage::Retry)),
                    ),
                ),
                SyncState::Offline { kept } => (
                    (tokens.raised, None, tokens.text),
                    tokens.sub,
                    "Offline",
                    format!(
                        "{kept} {} kept on this computer and saved when you're back online.",
                        if *kept == 1 {
                            "change is"
                        } else {
                            "changes are"
                        }
                    ),
                    ui::sized_button(
                        "Sync now",
                        ButtonKind::Outline,
                        32.0,
                        *tokens,
                        Some(msg(Message::SyncNow)),
                    ),
                ),
                // Connected: Light's pale green fill; on the dark themes no
                // fill, a green frame and the title in that green.
                sync => (
                    match tokens.connected_frame() {
                        Some(frame) => (Color::TRANSPARENT, Some(frame), tokens.success),
                        None => (tokens.success_fill, None, tokens.text),
                    },
                    tokens.success,
                    "Connected",
                    format!(
                        "{} · {} entries · {} plans{}",
                        app.last_synced_label(),
                        thousands(library.entries.len()),
                        library.plans.len(),
                        match sync {
                            SyncState::ExpiresIn(days) =>
                                format!(" · token expires in {days} days"),
                            _ => String::new(),
                        }
                    ),
                    ui::sized_button(
                        "Sync now",
                        ButtonKind::Outline,
                        32.0,
                        *tokens,
                        Some(msg(Message::SyncNow)),
                    ),
                ),
            };
            let card = container(
                row![
                    ui::dot(dot, 9.0, 4.5),
                    column![
                        text(title).size(14).font(font::SEMIBOLD).color(title_color),
                        text(detail).size(12.5).color(tokens.sub)
                    ]
                    .spacing(1)
                    .width(Fill),
                    action,
                ]
                .spacing(12)
                .align_y(Center),
            )
            .padding([12, 14])
            .style(move |_| {
                let border = Border::default().rounded(10);
                container::background(fill).border(match frame {
                    Some(color) => border.width(1.5).color(color),
                    None => border,
                })
            });

            // The connection's values come from `connection.json` and
            // change through the setup (Change repository or file…, Pick
            // a file, Replace token), so the fields only show them.
            let (field_bg, line) = (tokens.field, tokens.line);
            let shown = |value: String, color| {
                container(ui::mono(value, 14.0, color))
                    .width(Fill)
                    .height(38)
                    .padding([0, 12])
                    .align_y(Center)
                    .style(move |_| {
                        container::background(field_bg)
                            .border(Border::default().rounded(8).width(1).color(line))
                    })
            };
            let field = |label, value: &str| {
                ui::labeled(label, shown(value.to_owned(), tokens.text), tokens)
            };
            let token = row![
                shown(source.token_hint.clone(), tokens.sub),
                ui::sized_button(
                    "Replace",
                    ButtonKind::Outline,
                    38.0,
                    *tokens,
                    Some(msg(Message::ReplaceToken)),
                ),
            ]
            .spacing(8);
            let fields = column![
                row![
                    field("Repository", &source.repo),
                    field("Branch", &source.branch),
                ]
                .spacing(14),
                row![
                    field("Library file", &source.file),
                    ui::labeled("Access token", token, tokens),
                ]
                .spacing(14),
            ]
            .spacing(14);
            column![
                card,
                fields,
                text("The token is stored in your KDE Wallet, not in a config file.")
                    .size(12.5)
                    .color(tokens.sub),
                row![
                    ui::sized_button(
                        "Change repository or file…",
                        ButtonKind::Outline,
                        34.0,
                        *tokens,
                        Some(msg(Message::Change)),
                    ),
                    ui::sized_button(
                        "Disconnect repository",
                        ButtonKind::Destructive,
                        34.0,
                        *tokens,
                        Some(msg(Message::Disconnect)),
                    ),
                ]
                .spacing(8),
            ]
            .spacing(14)
            .into()
        }
        None => {
            let raised = tokens.raised;
            // Disconnected with the library kept: local mode, with the way
            // back to GitHub; else nothing connected at all.
            let (detail, action, message) = if app.kept_locally {
                (
                    "Your library is kept on this computer",
                    "Connect to GitHub",
                    Message::Connect,
                )
            } else {
                (
                    "Connect a GitHub repo to sync your library.",
                    "Set up",
                    Message::SetUp,
                )
            };
            let card = container(
                row![
                    ui::dot(tokens.sub, 9.0, 4.5),
                    column![
                        text("Not connected").size(14).font(font::SEMIBOLD),
                        text(detail).size(12.5).color(tokens.sub)
                    ]
                    .spacing(1)
                    .width(Fill),
                    ui::sized_button(
                        action,
                        ButtonKind::Primary,
                        32.0,
                        *tokens,
                        Some(msg(message))
                    ),
                ]
                .spacing(12)
                .align_y(Center),
            )
            .padding([12, 14])
            .style(move |_| container::background(raised).border(Border::default().rounded(10)));
            if app.kept_locally {
                column![
                    card,
                    text("You can keep browsing and editing. Changes stay on this computer until you connect a repo again; connecting then asks which library to keep.")
                        .size(12.5)
                        .line_height(1.45)
                        .color(tokens.sub),
                ]
                .spacing(12)
                .into()
            } else {
                card.into()
            }
        }
    };
    section(
        "Library source",
        vec![
            setting(
                "GitHub repository",
                "Where library.json lives. Libri saves in the background and bundles quick edits into one commit.".into(),
                control,
                tokens,
            ),
            setting(
                "Library data",
                "Covers, artist photos and online links. Shared with your phone through the library repo.".into(),
                super::library_data::settings_row(app, tokens),
                tokens,
            ),
        ],
        22.0,
        0.0,
        44.0,
    )
}

/// Plans: the timeline default and the seasonal touches.
fn plans<'a>(app: &'a App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let settings = &app.settings;
    section(
        "Plans",
        vec![
            switch_row(
                "Timeline by default",
                settings.timeline_help(),
                settings.timeline,
                tokens,
                Some(msg(Message::Timeline(!settings.timeline))),
            ),
            switch_row(
                "Seasonal touches",
                settings.seasonal_help(),
                settings.seasonal,
                tokens,
                Some(msg(Message::Seasonal(!settings.seasonal))),
            ),
        ],
        22.0,
        0.0,
        44.0,
    )
}

/// A setting with a switch and its help beside it; the whole control
/// toggles it. Without `on_toggle` the switch is held where it is (the
/// Composers tag group while the library has composer tags): its track
/// is dimmed and a press does nothing.
fn switch_row<'a>(
    name: &'a str,
    help: impl text::IntoFragment<'a>,
    on: bool,
    tokens: &Tokens,
    on_toggle: Option<AppMessage>,
) -> Element<'a, AppMessage> {
    let text_color = tokens.text;
    let track = match on_toggle {
        Some(_) => ui::switch::track(on, 38.0, tokens),
        None => ui::switch::held_track(on, 38.0, tokens),
    };
    let control = button(
        row![
            track,
            text(help)
                .size(13)
                .line_height(1.45)
                .color(tokens.sub)
                .width(Fill),
        ]
        .spacing(14)
        .align_y(Vertical::Top),
    )
    .width(Fill)
    .padding(0)
    .on_press_maybe(on_toggle)
    .style(move |_, _| button::Style {
        text_color,
        ..button::Style::default()
    })
    .focusable(6.0, tokens);
    row![
        container(text(name).size(14.5).font(font::SEMIBOLD))
            .width(230)
            .padding(Padding::new(0.0).top(2)),
        control
    ]
    .spacing(28)
    .align_y(Vertical::Top)
    .into()
}

/// What Settings says under Release dates for the value picked.
pub fn release_dates_help(dates: ReleaseDates) -> &'static str {
    match dates {
        ReleaseDates::Cinema => "Coming soon uses the date a movie opens in cinemas.",
        ReleaseDates::Digital => {
            "Coming soon uses the date a movie can be rented or bought at home. Streaming \
             premieres count as digital."
        }
        ReleaseDates::Both => {
            "Coming soon uses the first date; details show both, “In cinemas Dec 18 · Digital \
             Feb 2027”."
        }
    }
}

/// Movies: which release date Coming soon, Home and Just released go by,
/// as three joined choices. Shared with the phone (`movies.release_dates`
/// in `settings.json`).
fn movies<'a>(app: &'a App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let picked = app.shared.settings.release_dates;
    let choices = ReleaseDates::ALL.map(|dates| {
        let message = msg(Message::ReleaseDates(dates));
        (dates.label(), dates == picked, message)
    });
    let control = container(ui::segmented(choices, 36.0, tokens)).width(330);
    section(
        "Movies",
        vec![setting(
            "Release dates",
            release_dates_help(picked).into(),
            control,
            tokens,
        )],
        22.0,
        0.0,
        44.0,
    )
}

/// What Settings says under Show on Home, on and off.
pub fn show_on_home_help(on: bool) -> &'static str {
    if on {
        "Wanted titles and new seasons that came out since you last opened Libri, here or on \
         your phone, at most a month ago. Each stays a week, or until you dismiss it."
    } else {
        "Hidden on this computer. Your phone still shows them, and they still leave after a week."
    }
}

/// Discover › Just released: the Show on Home switch with its name and
/// help beside it; the whole control toggles it.
fn just_released<'a>(app: &'a App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let on = app.library.released.on_home;
    let text_color = tokens.text;
    let words = column![
        text("Show on Home").size(14).font(font::SEMIBOLD),
        text(show_on_home_help(on))
            .size(13)
            .line_height(1.45)
            .color(tokens.sub),
    ]
    .width(Fill);
    let control = button(
        row![ui::switch::track(on, 38.0, tokens), words]
            .spacing(14)
            .align_y(Vertical::Top),
    )
    .width(Fill)
    .padding(0)
    .on_press(msg(Message::JustReleasedOnHome(!on)))
    .style(move |_, _| button::Style {
        text_color,
        ..button::Style::default()
    })
    .focusable(6.0, tokens);
    setting(
        "Just released",
        "On this computer only.".into(),
        control,
        tokens,
    )
}

/// What Settings says under Composers tag group: what the group is, or,
/// while the library has `count` composer tags, why the switch is held
/// on.
pub fn composers_help(count: usize) -> String {
    match count {
        0 => "A tag group for composers, on music. For libraries with classical music.".into(),
        1 => "1 composer in your library. The group stays while it has tags.".into(),
        _ => format!("{count} composers in your library. The group stays while it has tags."),
    }
}

/// Music: the optional Composers tag group. Shared with the phone
/// (`music.composers` in `settings.json`). While the library has
/// composer tags the group is there whatever the setting says, so the
/// switch shows on and is held.
fn music<'a>(app: &'a App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let count = app.repo.library().composers();
    let on = app.composers_active();
    let toggle = (count == 0).then(|| msg(Message::Composers(!on)));
    section(
        "Music",
        vec![switch_row(
            "Composers tag group",
            composers_help(count),
            on,
            tokens,
            toggle,
        )],
        22.0,
        0.0,
        44.0,
    )
}

/// Games: the default platform as pills.
fn games<'a>(app: &'a App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let current = app.settings.platform.as_deref();
    let pills = PLATFORMS
        .iter()
        .map(|&platform| pill(platform, current == Some(platform), tokens, Some(platform)))
        .chain(std::iter::once(pill(
            "None",
            current.is_none(),
            tokens,
            None,
        )));
    section(
        "Games",
        vec![setting(
            "Default platform",
            "Pre-selected when you add a game.".into(),
            Row::with_children(pills).spacing(8).wrap(),
            tokens,
        )],
        22.0,
        0.0,
        44.0,
    )
}

/// Discover: the daily check's switch, when it last ran with Check now
/// (Stop and a bar while it runs), and what it follows with Manage…. With
/// the switch off the rest is hidden.
fn discover<'a>(app: &'a App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let on = app.shared.settings.enabled;
    let help = if on {
        "Once a day while Libri is open. What it finds shows under Coming soon › Discover, and \
         nothing is added to your library until you add it."
    } else {
        "Nothing is followed and nothing is fetched. Coming soon only shows what you add yourself."
    };
    let mut rows = vec![switch_row(
        "Check for new releases",
        help,
        on,
        tokens,
        Some(msg(Message::Discover(!on))),
    )];
    if on {
        let check = &app.discover;
        let (track, accent) = (tokens.track, tokens.accent);
        let run = if check.running {
            AppMessage::Discover(crate::discover::Message::Stop)
        } else {
            AppMessage::Discover(crate::discover::Message::Now)
        };
        let button = ui::sized_button(
            if check.running { "Stop" } else { "Check now" },
            ButtonKind::Outline,
            32.0,
            *tokens,
            Some(run),
        );
        let mut last = ui::setting_row(
            "Last checked",
            check.last_checked(crate::clock::Timestamp::now()),
            Some(button),
            tokens,
        );
        if check.running {
            last = last.push(
                iced::widget::progress_bar(0.0..=1.0, check.fraction())
                    .girth(6.0)
                    .style(move |_| iced::widget::progress_bar::Style {
                        background: Background::Color(track),
                        bar: Background::Color(accent),
                        border: Border::default().rounded(3),
                    }),
            );
        }
        let manage = ui::sized_button(
            "Manage…",
            ButtonKind::Outline,
            32.0,
            *tokens,
            Some(AppMessage::Following(super::following::Message::Open(None))),
        );
        let following = ui::setting_row(
            "Following",
            format!(
                "{} creators, shows and series, taken from your library",
                thousands(app.follows.total())
            ),
            Some(manage),
            tokens,
        );
        rows.push(setting(
            "What Libri looks for",
            "New seasons, next parts, and new work by the people and studios in your library."
                .into(),
            ui::setting_rows([last.into(), following.into()], tokens),
            tokens,
        ));
    }
    // The list is shared and kept whatever the check's switch says.
    rows.push(just_released(app, tokens));
    section("Discover", rows, 22.0, 0.0, 44.0)
}

/// The mouse's actions, which follow KDE's conventions and stay as they
/// are.
const MOUSE: [(&str, &str); 13] = [
    ("Show only this type", "Click"),
    ("Add or remove a type from the list", "Ctrl+click"),
    ("Open a title’s cover large", "Ctrl+click"),
    ("Open an artist’s photo large", "Ctrl+click"),
    ("Edit a title", "Ctrl+Shift+click"),
    ("Check or uncheck a plan item", "Ctrl+click"),
    ("Close details: click the open title again", "Click"),
    ("Menu for a title, a series or an artist", "Right-click"),
    ("Tag menu (categories, move to group)", "Right-click"),
    ("Back", "Mouse back button"),
    ("Forward", "Mouse forward button"),
    ("Coming soon: switch list", "Side-scroll or Shift+wheel"),
    ("Music: switch tab", "Side-scroll or Shift+wheel"),
];

/// "11 keyboard shortcuts, 1 changed · 13 mouse actions": the row's line,
/// the changed part only when a shortcut is changed.
pub fn keys_summary(keymap: &Keymap) -> String {
    let changed = match keymap.changed_count() {
        0 => String::new(),
        n => format!(", {n} changed"),
    };
    format!(
        "{} keyboard shortcuts{changed} · {} mouse actions",
        Action::ALL.len(),
        MOUSE.len()
    )
}

/// Keyboard and mouse: one row with the count of shortcuts and the button
/// that opens their window.
fn keys<'a>(app: &'a App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let show = ui::sized_button(
        "Show shortcuts",
        ButtonKind::Outline,
        32.0,
        *tokens,
        Some(msg(Message::OpenKeys)),
    );
    section(
        "Keyboard and mouse",
        vec![setting(
            "Shortcuts",
            "Typing in the main window starts a search. Everything else is listed in its own \
             window, where the keyboard shortcuts can be changed."
                .into(),
            ui::setting_rows(
                [ui::setting_row(
                    "Keyboard and mouse shortcuts",
                    keys_summary(&app.keymap),
                    Some(show),
                    tokens,
                )
                .into()],
                tokens,
            ),
            tokens,
        )],
        22.0,
        0.0,
        44.0,
    )
}

/// The dialog's width, and the most its two lists take before they scroll
/// (the mockup's 800 px less the title, Done and the padding).
const KEYS_WIDTH: f32 = 1120.0;
const KEYS_LISTS_MAX_H: f32 = 658.0;

/// The Keyboard and mouse window: every shortcut on the left, changed by
/// clicking its keys and pressing new ones; the mouse's actions, read-only,
/// on the right.
fn keys_dialog<'a>(app: &'a App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let page = &app.settings_page;
    let t = *tokens;
    let line = move || ui::rule(t.line);
    // Typing starts a search: listed first, with nothing to change.
    let typing: Element<'a, AppMessage> = column![
        row![
            text("Start a search").size(14).width(Fill),
            container(ui::mono("Just type", 12.5, t.sub))
                .center_y(30)
                .padding([0, 10])
        ]
        .spacing(12)
        .align_y(Center)
        .height(42),
        line()
    ]
    .into();
    let shortcuts = Column::with_children(Action::ALL.into_iter().map(|action| {
        let recording = page.recording == Some(action);
        let shown = if recording {
            "Press keys…".to_owned()
        } else {
            app.keymap.combo(action).to_string()
        };
        let mut words = column![text(action.label()).size(14)]
            .spacing(2)
            .width(Fill);
        if recording && let Some(why) = &page.key_warning {
            words = words.push(text(why.clone()).size(12.5).color(t.danger));
        }
        let keys = button(
            container(ui::mono(shown, 12.5, t.text))
                .center_y(Fill)
                .align_x(Center)
                .width(Fill),
        )
        .width(iced::Shrink)
        .height(30)
        .padding([0, 10])
        .on_press(msg(Message::Record(action)))
        .style(move |_, status| button::Style {
            background: if recording {
                Some(Background::Color(t.accent.scale_alpha(0.12)))
            } else if matches!(status, button::Status::Hovered) {
                Some(Background::Color(t.hover))
            } else {
                None
            },
            border: Border::default().rounded(7).width(1).color(if recording {
                t.accent
            } else {
                t.line
            }),
            text_color: t.text,
            ..button::Style::default()
        })
        .focusable(7.0, tokens);
        column![
            row![words, container(keys).width(iced::Shrink).padding([6, 0])]
                .spacing(12)
                .align_y(Center)
                .height(iced::Length::Shrink),
            line()
        ]
        .into()
    }));
    let mouse = Column::with_children(MOUSE.into_iter().map(|(what, how)| {
        let how = container(ui::mono(how, 12.0, t.sub))
            .padding([3, 8])
            .style(move |_| {
                container::Style::default()
                    .border(Border::default().rounded(6).width(1).color(t.line))
            });
        column![
            row![text(what).size(14).width(Fill), how]
                .spacing(12)
                .align_y(Center)
                .height(42),
            line()
        ]
        .into()
    }));
    let reset: Element<'a, AppMessage> = if app.keymap.is_changed() {
        button(text("Reset to defaults").size(13).font(font::SEMIBOLD))
            .padding(0)
            .on_press(msg(Message::ResetKeys))
            .style(move |_, _| button::Style {
                text_color: t.ink,
                ..button::Style::default()
            })
            .focusable(6.0, tokens)
    } else {
        space().into()
    };
    let title = row![
        text("Keyboard and mouse").size(20).font(font::EXTRABOLD),
        space::horizontal(),
        reset
    ]
    .align_y(Center);
    let head = |name: &'a str, help: &[&'a str]| {
        help.iter()
            .fold(
                column![text(name).size(14.5).font(font::SEMIBOLD)],
                |words, help| words.push(text(*help).size(13).line_height(1.45).color(t.sub)),
            )
            .spacing(4)
            .padding(Padding::new(0.0).bottom(10))
    };
    let keyboard = column![
        head(
            "Keyboard",
            &[
                "Click a shortcut, then press the new keys. Esc cancels.",
                "Typing in the main window starts a search, so a shortcut needs Ctrl or Alt. \
                 Keys that type nothing (arrows, Esc, F-keys) also work alone or with Shift.",
            ],
        ),
        typing,
        shortcuts.width(Fill)
    ]
    .width(Fill);
    let mouse = column![
        head(
            "Mouse",
            &["These follow the usual KDE conventions and can’t be changed."],
        ),
        mouse.width(Fill)
    ]
    .width(Fill);
    // The right padding keeps the scroller off the key caps.
    let lists = container(row![keyboard, mouse].spacing(40).align_y(Vertical::Top))
        .padding(Padding::new(0.0).right(10));
    let max_height = (app.window.height - 220.0).clamp(200.0, KEYS_LISTS_MAX_H);
    let footer = row![
        space::horizontal(),
        ui::labeled_button(
            "Done",
            ButtonKind::Primary,
            *tokens,
            Some(msg(Message::CloseKeys))
        ),
    ];
    container(
        column![
            title,
            container(ui::scroll(lists)).max_height(max_height),
            footer
        ]
        .spacing(16),
    )
    .width(KEYS_WIDTH)
    .padding(24)
    .style(move |_| ui::panel_style(&t, 14.0))
    .into()
}

/// A 32 px pill: the accent when picked, an outline otherwise.
fn pill<'a>(
    label: &'a str,
    on: bool,
    tokens: &Tokens,
    platform: Option<&'a str>,
) -> Element<'a, AppMessage> {
    let tokens = *tokens;
    button(
        container(text(label).size(13).font(font::SEMIBOLD))
            .height(Fill)
            .align_y(Center),
    )
    .height(32)
    .padding([0, 14])
    .on_press(msg(Message::Platform(platform.map(str::to_owned))))
    .style(move |_, status| button::Style {
        background: match status {
            _ if on => Some(Background::Color(tokens.accent)),
            button::Status::Hovered => Some(Background::Color(tokens.hover)),
            _ => None,
        },
        text_color: if on { tokens.on_accent } else { tokens.sub },
        border: Border::default().rounded(16).width(1).color(if on {
            tokens.accent
        } else {
            tokens.line
        }),
        ..button::Style::default()
    })
    .focusable(16.0, &tokens)
}

/// A service Libri asks, credited in About: its name, what it is used
/// for, its website and its logo where the service's terms want one.
struct DataSource {
    name: &'static str,
    text: &'static str,
    url: &'static str,
    logo: Option<Logo>,
}

#[derive(Clone, Copy)]
enum Logo {
    Tmdb,
    Deezer,
}

/// Where the UI names the providers (Library data names one only as the
/// source of a dead or replaced link). TMDB's terms want its
/// logo and the exact sentence; Deezer's want its logo, in the light or
/// dark variant.
const DATA_SOURCES: [DataSource; 8] = [
    DataSource {
        name: "TMDB",
        text: "Movies and shows; also anime seasons and episodes, behind the scenes. This product uses the TMDB API but is not endorsed or certified by TMDB.",
        url: "https://www.themoviedb.org",
        logo: Some(Logo::Tmdb),
    },
    DataSource {
        name: "IGDB",
        text: "Games: details and covers from IGDB.com.",
        url: "https://www.igdb.com",
        logo: None,
    },
    DataSource {
        name: "Apple Books",
        text: "Books: descriptions and covers, and books Open Library lacks.",
        url: "https://books.apple.com",
        logo: None,
    },
    DataSource {
        name: "Open Library",
        text: "Books: details and covers from the Internet Archive.",
        url: "https://openlibrary.org",
        logo: None,
    },
    DataSource {
        name: "Google Books",
        text: "Books it found before Apple Books.",
        url: "https://books.google.com",
        logo: None,
    },
    DataSource {
        name: "Deezer",
        text: "Music: albums, songs and covers.",
        url: "https://www.deezer.com",
        logo: Some(Logo::Deezer),
    },
    DataSource {
        name: "AniList",
        text: "Anime: details, covers, and seasons when TMDB has none.",
        url: "https://anilist.co",
        logo: None,
    },
    DataSource {
        name: "Wikidata",
        text: "Book series and their order.",
        url: "https://www.wikidata.org",
        logo: None,
    },
];

/// The crates and fonts Libri ships, for the licenses dialog. Phase 5
/// generates the full list with their texts at build time.
const LICENSES: [(&str, &str); 12] = [
    ("iced", "MIT"),
    (
        "wgpu, winit and the Rust ecosystem iced builds on",
        "MIT, Apache-2.0, BSD and Zlib",
    ),
    ("serde and serde_json", "MIT or Apache-2.0"),
    ("raw-window-handle", "MIT, Apache-2.0 or Zlib"),
    ("wayland-client and wayland-protocols-plasma", "MIT"),
    ("ureq", "MIT or Apache-2.0"),
    ("rustls and its TLS stack", "Apache-2.0, ISC or MIT"),
    ("sha1 and base64", "MIT or Apache-2.0"),
    ("zbus and tokio", "MIT"),
    ("Figtree", "SIL Open Font License 1.1"),
    ("DejaVu Sans Mono", "Bitstream Vera Fonts license"),
    ("Libri", "All rights reserved"),
];

/// The handle of a logo file, made once a file: `Handle::from_bytes`
/// gives every handle an id of its own, and one made anew in each view
/// had the picture decoded and uploaded again at every rebuild.
fn logo_handle(bytes: &'static [u8]) -> iced::widget::image::Handle {
    use iced::widget::image::Handle;
    static HANDLES: std::sync::Mutex<Vec<(usize, Handle)>> = std::sync::Mutex::new(Vec::new());
    let mut handles = HANDLES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let file = bytes.as_ptr() as usize;
    if let Some((_, handle)) = handles.iter().find(|(known, _)| *known == file) {
        return handle.clone();
    }
    let handle = Handle::from_bytes(bytes);
    handles.push((file, handle.clone()));
    handle
}

/// A service's logo at the height its terms allow: TMDB's 13 px, Deezer's
/// 22 px, the white wordmark on the dark themes.
fn source_logo<'a>(logo: Logo, tokens: &Tokens) -> Element<'a, AppMessage> {
    use iced::widget::image;
    // The 2.0x files, so the logos stay sharp at the usual 2x scale; the
    // size is set outright since iced decodes PNGs on a worker thread and
    // cannot measure them on the first frame.
    let (bytes, width, height): (&'static [u8], f32, f32) = match (logo, tokens.light) {
        (Logo::Tmdb, _) => (
            include_bytes!("../../assets/logos/tmdb/2.0x/tmdb.png"),
            101.0,
            13.0,
        ),
        (Logo::Deezer, true) => (
            include_bytes!("../../assets/logos/deezer/2.0x/deezer.png"),
            80.0,
            22.0,
        ),
        (Logo::Deezer, false) => (
            include_bytes!("../../assets/logos/deezer/2.0x/deezer_on_dark.png"),
            80.0,
            22.0,
        ),
    };
    image(logo_handle(bytes)).width(width).height(height).into()
}

/// About: the icon, the name, the version and build, the licenses row and
/// the data sources, each opening its website.
fn about<'a>(app: &'a App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let _ = app;
    let words = column![
        text("Libri").size(20).font(font::EXTRABOLD),
        text(format!(
            "Version {} (build {}) · Rust + iced · Your data stays in your own GitHub repo",
            env!("CARGO_PKG_VERSION"),
            env!("LIBRI_BUILD")
        ))
        .size(13)
        .color(tokens.sub),
    ]
    .spacing(2);
    let identity = row![ui::logo(64.0), words].spacing(16).align_y(Center);

    let licenses = button(
        row![
            text("Open-source licenses").size(14.5).width(Fill),
            ui::icon(Icon::ChevronRight, 15.0, tokens.sub),
        ]
        .align_y(Center)
        .height(Fill),
    )
    .width(Fill)
    .height(46)
    .padding([0, 4])
    .on_press(msg(Message::OpenLicenses))
    .style(ui::row_style(tokens, false, 8.0))
    .focusable(8.0, tokens);

    let sources_head = column![
        text("Data sources").size(14.5).font(font::SEMIBOLD),
        text("Used when you add something, to fetch details and covers. Each opens the service's website.")
            .size(13)
            .color(tokens.sub),
    ]
    .spacing(4);
    let rows = DATA_SOURCES.iter().map(|source| {
        let mut words = column![text(source.name).size(14.5).font(font::SEMIBOLD)].spacing(3);
        words = words.push(
            text(source.text)
                .size(12.5)
                .line_height(1.4)
                .color(tokens.sub),
        );
        if let Some(logo) = source.logo {
            words = words
                .push(container(source_logo(logo, tokens)).padding(iced::Padding::new(0.0).top(4)));
        }
        button(
            row![
                words.width(Fill),
                ui::icon(Icon::ExternalLink, 15.0, tokens.sub),
            ]
            .spacing(12)
            .align_y(Center),
        )
        .width(Fill)
        .padding([10, 4])
        .on_press(msg(Message::OpenSource(source.url)))
        .style(ui::row_style(tokens, false, 8.0))
        .focusable(8.0, tokens)
    });
    let mut list = Column::new();
    for (index, source_row) in rows.enumerate() {
        if index > 0 {
            list = list.push(ui::rule(tokens.line.scale_alpha(0.6)));
        }
        list = list.push(source_row);
    }
    section(
        "About Libri",
        vec![
            identity.into(),
            column![ui::rule(tokens.line), licenses, ui::rule(tokens.line)].into(),
            column![sources_head, list].spacing(10).into(),
        ],
        18.0,
        0.0,
        0.0,
    )
}

/// The open-source licenses, as a list of the crates and fonts and what
/// they are under.
fn licenses_dialog<'a>(tokens: &Tokens) -> Element<'a, AppMessage> {
    let rows = LICENSES.iter().map(|(name, license)| {
        row![
            text(*name).size(14).width(Fill),
            text(*license).size(13).color(tokens.sub),
        ]
        .spacing(12)
        .into()
    });
    let body = column![
        text("Libri is open source and builds on these.").size(14),
        Column::with_children(rows).spacing(8),
        text("The full license texts come with the package (phase 5).")
            .size(12.5)
            .color(tokens.sub),
    ]
    .spacing(14);
    let footer = row![
        space::horizontal(),
        ui::labeled_button(
            "Done",
            ButtonKind::Primary,
            *tokens,
            Some(msg(Message::CloseLicenses))
        ),
    ];
    ui::dialog(
        "Open-source licenses",
        body,
        footer,
        520,
        tokens,
        msg(Message::CloseLicenses),
    )
}

/// Disconnect in two steps: "Disconnect from GitHub?" (Cancel /
/// Disconnect), then "Keep your library on this computer?" (Cancel /
/// Delete it from this computer / Keep it on this computer).
fn disconnect_dialog<'a>(
    app: &'a App,
    step: DisconnectStep,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let repo = app
        .source
        .as_ref()
        .map_or("the repository", |source| source.repo.as_str());
    match step {
        DisconnectStep::Confirm => {
            let body = column![
                rich_text::<(), AppMessage, _, _>([
                    span("Libri stops syncing with "),
                    match &app.source {
                        Some(_) => span(repo.to_owned()).font(font::MONO).size(13),
                        None => span(repo.to_owned()),
                    },
                    span(". Next you choose what happens to the library on this computer."),
                ])
                .size(14),
                text("The repo on GitHub is never touched.")
                    .size(13)
                    .color(tokens.sub),
            ]
            .spacing(10);
            let footer = row![
                space::horizontal(),
                ui::labeled_button(
                    "Cancel",
                    ButtonKind::Outline,
                    *tokens,
                    Some(msg(Message::CloseDisconnect))
                ),
                ui::labeled_button(
                    "Disconnect",
                    ButtonKind::Destructive,
                    *tokens,
                    Some(msg(Message::ConfirmDisconnect))
                ),
            ]
            .spacing(8);
            ui::dialog(
                "Disconnect from GitHub?",
                body,
                footer,
                480,
                tokens,
                msg(Message::CloseDisconnect),
            )
        }
        DisconnectStep::KeepOrDelete => {
            let warning = row![
                ui::dot(tokens.danger, 9.0, 4.5),
                text("If you delete it, Libri is empty until you connect a GitHub repo again. Your library on GitHub is not affected.")
                    .size(13)
                    .width(Fill),
            ]
            .spacing(10)
            .align_y(Center);
            let body = column![
                text("You can keep browsing and editing it. Changes stay on this computer until you connect a repo again.")
                    .size(14),
                warning,
            ]
            .spacing(12);
            let footer = row![
                ui::labeled_button(
                    "Cancel",
                    ButtonKind::Text,
                    *tokens,
                    Some(msg(Message::CloseDisconnect))
                ),
                space::horizontal(),
                ui::labeled_button(
                    "Delete it from this computer",
                    ButtonKind::Destructive,
                    *tokens,
                    Some(msg(Message::DisconnectDelete))
                ),
                ui::labeled_button(
                    "Keep it on this computer",
                    ButtonKind::Neutral,
                    *tokens,
                    Some(msg(Message::DisconnectKeep))
                ),
            ]
            .spacing(8)
            .align_y(Center);
            ui::dialog(
                "Keep your library on this computer?",
                body,
                footer,
                540,
                tokens,
                msg(Message::CloseDisconnect),
            )
        }
    }
}

/// "1,284".
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::Screen;

    #[test]
    fn the_rail_marks_the_section_scrolled_to() {
        let mut page = Place {
            tops: vec![0.0, 400.0, 900.0, 1100.0, 1300.0],
            ..Place::default()
        };
        assert_eq!(page.current_section(), 0);
        page.offset = 450.0;
        assert_eq!(page.current_section(), 1);
        page.at_end = true;
        assert_eq!(page.current_section(), 4);
    }

    #[test]
    fn settings_change_the_app_at_once() {
        let mut app = App::new(Screen::Settings);
        let _ = update(&mut app, Message::Theme(ThemeChoice::Fixed(Theme::Light)));
        let _ = update(&mut app, Message::Flat(true));
        let _ = update(&mut app, Message::SidebarTags(SidebarTags::MostUsed));
        let _ = update(&mut app, Message::TypeBoxes(true));
        let _ = update(&mut app, Message::Timeline(true));
        let _ = update(&mut app, Message::Seasonal(false));
        let _ = update(&mut app, Message::Platform(None));
        assert_eq!(app.theme(), Theme::Light);
        assert_eq!(app.tokens().chrome, Color::WHITE);
        assert_eq!(app.library.sidebar_tags, SidebarTags::MostUsed);
        assert!(app.library.type_boxes);
        assert!(app.settings.timeline);
        assert!(!app.settings.seasonal);
        assert_eq!(app.settings.platform, None);
    }

    #[test]
    fn disconnecting_takes_two_steps_and_can_keep_the_library_on_this_computer() {
        let mut app = App::new(Screen::Settings);
        let _ = update(&mut app, Message::Disconnect);
        assert_eq!(app.settings_page.disconnect, Some(DisconnectStep::Confirm));
        assert!(dismiss_top(&mut app));
        assert!(app.source.is_some(), "Cancel changes nothing");
        let _ = update(&mut app, Message::Disconnect);
        let _ = update(&mut app, Message::ConfirmDisconnect);
        assert_eq!(
            app.settings_page.disconnect,
            Some(DisconnectStep::KeepOrDelete)
        );
        assert!(app.source.is_some(), "not before the second step");
        let _ = update(&mut app, Message::DisconnectKeep);
        assert!(app.source.is_none() && app.kept_locally);
        assert_eq!(app.screen, Screen::Library);
        assert!(
            !app.repo.library().entries.is_empty(),
            "the library stays and can be browsed"
        );
        let _ = update(&mut app, Message::Connect);
        assert_eq!(app.screen, Screen::Setup);
        assert_eq!(app.setup.step, setup::Step::Connect);
        assert!(app.setup.repo.is_empty());
    }

    #[test]
    fn deleting_the_library_opens_the_first_run_and_the_states_have_their_actions() {
        let mut app = App::new(Screen::Settings);
        let _ = update(&mut app, Message::Disconnect);
        let _ = update(&mut app, Message::ConfirmDisconnect);
        let _ = update(&mut app, Message::DisconnectDelete);
        assert!(app.source.is_none() && !app.kept_locally);
        assert_eq!(app.screen, Screen::Setup);
        assert_eq!(app.setup.step, setup::Step::Welcome);

        let mut app = App::new(Screen::Settings);
        app.sync = SyncState::NotFound(crate::settings::Missing::File);
        let _ = update(&mut app, Message::PickFile);
        assert_eq!(app.screen, Screen::Setup);
        assert_eq!(app.setup.step, setup::Step::File);
        assert_eq!(app.setup.repo, "ekmanch/library", "the repo is kept");

        let mut app = App::new(Screen::Settings);
        let _ = update(&mut app, Message::OpenLicenses);
        assert!(app.settings_page.licenses_open);
        assert!(dismiss_top(&mut app));
        assert!(!app.settings_page.licenses_open);
    }

    #[test]
    fn the_shortcuts_open_in_a_window_and_esc_stops_recording_before_closing_it() {
        use crate::app::KeyPress;
        use iced::keyboard::{Key, Modifiers, key::Named};

        let mut app = App::new(Screen::Settings);
        assert_eq!(
            keys_summary(&app.keymap),
            "11 keyboard shortcuts · 13 mouse actions"
        );
        let messages: Vec<AppMessage> = {
            // Tall enough for the row, which is far down the page.
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                iced::Size::new(1600.0, 3200.0),
                app.view(),
            );
            assert!(ui.find("Mouse back button").is_err(), "not on the page");
            let _ = ui.click("Show shortcuts");
            ui.into_messages().collect()
        };
        for message in messages {
            let _ = app.update(message);
        }
        assert!(app.settings_page.keys_open);
        {
            let mut ui = iced_test::simulator(app.view());
            assert!(ui.find("Mouse back button").is_ok());
            assert!(ui.find("Just type").is_ok());
            assert!(ui.find("Reset to defaults").is_err());
        }

        // A shortcut changes inside the window, warnings included.
        let press = |app: &mut App, key: Key, modifiers| {
            let _ = app.update(AppMessage::KeyPressed(key, modifiers, None));
        };
        let _ = update(&mut app, Message::Record(Action::Panel));
        press(&mut app, Key::Character("k".into()), Modifiers::CTRL);
        assert!(app.settings_page.key_warning.is_some());
        press(&mut app, Key::Character("p".into()), Modifiers::CTRL);
        assert_eq!(app.keymap.combo(Action::Panel).to_string(), "Ctrl+P");
        assert!(app.settings_page.keys_open);
        assert_eq!(
            keys_summary(&app.keymap),
            "11 keyboard shortcuts, 1 changed · 13 mouse actions"
        );
        {
            let mut ui = iced_test::simulator(app.view());
            assert!(ui.find("Reset to defaults").is_ok());
        }

        // Esc stops the recording and leaves the window open; the next
        // Esc closes it.
        let _ = update(&mut app, Message::Record(Action::Edit));
        press(&mut app, Key::Named(Named::Escape), Modifiers::empty());
        assert_eq!(app.settings_page.recording, None);
        assert!(app.settings_page.keys_open);
        press(&mut app, Key::Named(Named::Escape), Modifiers::empty());
        assert!(!app.settings_page.keys_open);

        // Done, or a click beside the window, also ends a recording; and
        // with Esc given to another action, Close still stops it first.
        let _ = update(&mut app, Message::OpenKeys);
        let _ = update(&mut app, Message::Record(Action::Edit));
        let _ = app.update(AppMessage::Key(KeyPress::Escape));
        assert_eq!(app.settings_page.recording, None);
        assert!(app.settings_page.keys_open);
        let _ = update(&mut app, Message::Record(Action::Edit));
        let _ = update(&mut app, Message::CloseKeys);
        assert_eq!(app.settings_page.recording, None);
        assert!(!app.settings_page.keys_open);
    }

    #[test]
    fn counts_get_thousands_separators() {
        assert_eq!(thousands(7), "7");
        assert_eq!(thousands(1284), "1,284");
        assert_eq!(thousands(1_000_000), "1,000,000");
    }

    #[test]
    fn pick_a_file_asks_which_library_for_another_file_but_not_for_the_same() {
        use crate::app::KeyPress;
        use setup::{Choice, Step, Which};

        let mut app = App::new(Screen::Settings);
        app.sync = SyncState::NotFound(Missing::File);
        let _ = update(&mut app, Message::PickFile);
        assert_eq!(app.screen, Screen::Setup);
        assert_eq!(app.setup.step, Step::File);
        assert_eq!(app.setup.choice, Choice::Existing);
        assert_eq!(app.setup.from, Some((Screen::Settings, Step::File)));
        // Back on the step it opened at leaves the wizard.
        let _ = setup::update(&mut app, setup::Message::Back);
        assert_eq!(app.screen, Screen::Settings);

        // The same file, restored on GitHub: no question.
        let _ = update(&mut app, Message::PickFile);
        let _ = setup::update(&mut app, setup::Message::Continue);
        assert_eq!(app.setup.step, Step::Existing);
        let _ = setup::update(&mut app, setup::Message::Continue);
        assert_eq!(app.setup.step, Step::Done);
        assert!(app.setup.which.is_none());

        // Another file: "Which library?", Esc closes it, and GitHub's copy
        // can be taken.
        let _ = update(&mut app, Message::PickFile);
        let _ = setup::update(&mut app, setup::Message::Continue);
        let _ = setup::update(&mut app, setup::Message::PickFile(1));
        let _ = setup::update(&mut app, setup::Message::Continue);
        assert_eq!(app.setup.which, Some(Which::Here));
        assert_eq!(app.setup.step, Step::Existing);
        let _ = app.update(AppMessage::Key(KeyPress::Escape));
        assert!(app.setup.which.is_none());
        let _ = setup::update(&mut app, setup::Message::Continue);
        let _ = setup::update(&mut app, setup::Message::PickWhich(Which::GitHub));
        let _ = setup::update(&mut app, setup::Message::ConfirmWhich);
        assert_eq!(app.setup.step, Step::Done);
        let _ = setup::update(&mut app, setup::Message::Open);
        assert_eq!(app.screen, Screen::Library);
        assert_eq!(app.source.unwrap().file, "backup/library-2025.json");

        // The branch gone opens at Branch, the repo gone at Connect.
        let mut app = App::new(Screen::Settings);
        app.sync = SyncState::NotFound(Missing::Branch);
        let _ = update(&mut app, Message::PickFile);
        assert_eq!(app.setup.step, Step::Branch);
        let _ = setup::update(&mut app, setup::Message::Back);
        assert_eq!(app.screen, Screen::Settings);
        app.sync = SyncState::NotFound(Missing::Repo);
        let _ = update(&mut app, Message::PickFile);
        assert_eq!(app.setup.step, Step::Connect);
        assert_eq!(app.setup.repo, "ekmanch/library");

        // Change repository or file…: Connect with the connection kept,
        // and Back returns to Settings.
        let mut app = App::new(Screen::Settings);
        let _ = update(&mut app, Message::Change);
        assert_eq!(app.screen, Screen::Setup);
        assert_eq!(app.setup.step, Step::Connect);
        assert_eq!(app.setup.repo, "ekmanch/library");
        assert!(!app.setup.token.is_empty(), "the token is kept");
        let _ = setup::update(&mut app, setup::Message::Back);
        assert_eq!(app.screen, Screen::Settings);
        assert!(app.source.is_some(), "still connected");
    }

    /// The library with `tags` filed under Composers on an album.
    fn with_composers(app: &mut App, tags: &[&str]) {
        use crate::model::{MediaType, TagCategory};
        use crate::repo::Operation;
        let album = app
            .repo
            .library()
            .entries_of(MediaType::Music)
            .next()
            .unwrap()
            .clone();
        let mut all = album.tags.clone();
        for tag in tags {
            app.apply(Operation::CreateTag {
                name: (*tag).to_owned(),
                categories: vec![TagCategory::Composers],
            });
            all.push((*tag).to_owned());
        }
        app.apply(Operation::SetTags {
            id: album.id.clone(),
            tags: all,
            tag_categories: album.tag_categories.clone(),
        });
    }

    /// Music › Composers tag group: off by default, a switch that turns
    /// the group on and off while the library has no composer tag, and on
    /// and held, with the count, while it has.
    #[test]
    fn the_composers_switch_turns_the_group_on_and_is_held_while_it_has_tags() {
        let mut app = App::new(Screen::Settings);
        let shows = |app: &App, words: &str| iced_test::simulator(app.view()).find(words).is_ok();
        assert!(SECTIONS.contains(&"Music"));
        assert!(shows(&app, "Composers tag group"));
        assert!(shows(
            &app,
            "A tag group for composers, on music. For libraries with classical music."
        ));
        assert!(!app.shared.settings.composers && !app.composers_active());

        let _ = update(&mut app, Message::Composers(true));
        assert!(app.shared.settings.composers && app.composers_active());
        assert!(
            crate::shared::encode(&app.shared.settings)
                .contains("  \"music\": {\n    \"composers\": true\n  }")
        );
        assert!(shows(&app, &composers_help(0)), "the same help, on");
        let _ = update(&mut app, Message::Composers(false));
        assert!(!app.shared.settings.composers && !app.composers_active());
        assert!(!crate::shared::encode(&app.shared.settings).contains("music"));

        // With composer tags: on whatever the setting says, and held.
        with_composers(&mut app, &["beethoven"]);
        assert_eq!(app.repo.library().composers(), 1);
        assert!(app.composers_active());
        assert_eq!(
            composers_help(1),
            "1 composer in your library. The group stays while it has tags."
        );
        assert!(shows(&app, &composers_help(1)));
        assert!(!shows(&app, &composers_help(0)));
        with_composers(&mut app, &["mozart", "saint-saëns"]);
        assert_eq!(
            composers_help(3),
            "3 composers in your library. The group stays while it has tags."
        );
        assert!(shows(&app, &composers_help(3)));
        // A press that comes all the same changes nothing, either way.
        let _ = update(&mut app, Message::Composers(false));
        assert!(app.composers_active());
        let _ = update(&mut app, Message::Composers(true));
        assert!(!app.shared.settings.composers, "the file is left alone");
        // The switch is no button then: a click on the row does nothing.
        let mut ui = iced_test::simulator(app.view());
        let _ = ui.click(composers_help(3).as_str());
        let sent: Vec<AppMessage> = ui.into_messages().collect();
        assert!(
            !sent
                .iter()
                .any(|m| matches!(m, AppMessage::Settings(Message::Composers(_)))),
            "{sent:?}"
        );
    }
}
