//! "Split into" in the Add and Edit dialog (canvas: Edit: anime seasons,
//! Split into and TMDB show; Edit: Split into dialog): the button beside
//! the Seasons heading, the dialog that compares the ways the sources
//! split the show with a preview of the seasons each gives, and an anime
//! series' TMDB show field. The rules are the phone's (`lookup::split`);
//! nothing reaches the library until the form is saved.

use iced::widget::{Column, button, column, container, row, space, text};
use iced::{Background, Border, Center, Element, Fill, Padding};

use super::{Form, Message};
use crate::app::{App, Message as AppMessage};
use crate::browse;
use crate::lookup::split::{self, SeasonSplit};
use crate::model::Season;
use crate::theme::{Tokens, font};
use crate::ui::{self, ButtonKind, FocusExt, Icon};

/// Set by hand, the row after the splits.
pub const BY_HAND: &str = "Set by hand";
const BY_HAND_HELP: &str = "Add, name and date seasons yourself. Checks won't change them.";
const MOVED_NOTE: &str = "Your statuses move with the episodes: a split never loses one.";
const BY_HAND_NOTE: &str =
    "Your seasons stay as they are, all marked as yours: no check changes them.";

fn msg(message: Message) -> AppMessage {
    AppMessage::Entry(message)
}

/// "Split into 3 seasons ⌄", beside the Seasons heading.
pub fn open_button<'a>(app: &App, form: &Form, tokens: &Tokens) -> Element<'a, AppMessage> {
    let tokens = *tokens;
    let label = form
        .current_split(app.today)
        .map_or_else(|| BY_HAND.to_owned(), SeasonSplit::label);
    button(
        row![
            text("Split into").size(13).color(tokens.sub),
            text(label).size(13).font(font::SEMIBOLD),
            ui::icon(Icon::ChevronDown, 12.0, tokens.text),
        ]
        .spacing(8)
        .align_y(Center)
        .height(Fill),
    )
    .height(30)
    .padding(Padding::from([0, 12]).right(10))
    .on_press(msg(Message::OpenSplit))
    .style(move |_, status| ui::button_style(ButtonKind::Outline, &tokens, status))
    .focusable(8.0, &tokens)
}

/// An anime series' TMDB show, under the season list.
pub fn tmdb_field<'a>(form: &'a Form, tokens: &Tokens) -> Element<'a, AppMessage> {
    let help = if form.typed_tmdb().is_ok() {
        text("Where the episode titles come from. Empty for none.")
            .size(12)
            .color(tokens.sub)
    } else {
        text("Use tmdb:tv:209867, or the number alone.")
            .size(12)
            .color(tokens.danger)
    };
    row![
        container(
            text("TMDB show")
                .size(12.5)
                .font(font::SEMIBOLD)
                .color(tokens.sub)
        )
        .width(90),
        ui::text_field(
            "None",
            &form.tmdb,
            |typed| msg(Message::TmdbShow(typed)),
            font::MONO,
            tokens,
        )
        .size(13.5)
        .width(260),
        help,
    ]
    .spacing(12)
    .align_y(Center)
    .into()
}

/// The dialog: the splits on the left, the selected one's seasons on the
/// right.
pub fn dialog<'a>(
    app: &'a App,
    form: &'a Form,
    selected: usize,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let today = app.today;
    let rows = form.split_rows();
    let current = form.current_split_row(today);
    let splits = form.splits.as_deref().unwrap_or_default();
    let automatic = SeasonSplit::automatic(splits);

    let episodes = rows.iter().map(|s| s.episodes()).max().unwrap_or(0);
    let mut about = if form.title.trim().is_empty() {
        "Seasons".to_owned()
    } else {
        form.title.trim().to_owned()
    };
    if episodes > 0 {
        let word = if episodes == 1 { "episode" } else { "episodes" };
        about.push_str(&format!(" · {episodes} {word}"));
    }
    let header = row![
        text("Split into").size(20).font(font::EXTRABOLD),
        text(about).size(13.5).color(tokens.sub),
    ]
    .spacing(10)
    .align_y(iced::alignment::Vertical::Bottom);

    let mut list = Column::new().spacing(2).width(340);
    for (i, split) in rows.iter().enumerate() {
        list = list.push(option(
            split.name(),
            split.service.clone(),
            automatic.is_some_and(|a| std::ptr::eq(a, *split)),
            split.detail(),
            split.covers_line(splits),
            i == selected,
            i == current,
            msg(Message::SelectSplit(i)),
            tokens,
        ));
    }
    let by_hand = rows.len();
    list = list
        .push(container(ui::rule(tokens.line)).padding([6, 4]))
        .push(option(
            BY_HAND.to_owned(),
            None,
            false,
            BY_HAND_HELP.to_owned(),
            None,
            selected == by_hand,
            current == by_hand,
            msg(Message::SelectSplit(by_hand)),
            tokens,
        ));

    let (seasons, target) = form.seasons_in_row(selected, today);
    let ranges = target
        .map(|t| split::ranges(&t.seasons))
        .unwrap_or_default();
    let mut preview = Column::new();
    for season in &seasons {
        let range = ranges
            .iter()
            .find(|(n, _)| *n == season.season)
            .map(|r| r.1);
        preview = preview.push(preview_line(form, season, target, range, tokens));
    }
    let note = if target.is_some() {
        MOVED_NOTE
    } else {
        BY_HAND_NOTE
    };
    let right = column![
        ui::kicker("PREVIEW", 11.0, tokens.sub),
        preview,
        container(text(note).size(12.5).line_height(1.45).color(tokens.sub)).padding([8, 0]),
    ]
    .spacing(4)
    .width(Fill);

    let footer = row![
        text("↑ ↓ to compare, Enter to use, Esc to cancel")
            .size(12)
            .color(tokens.sub),
        space::horizontal(),
        ui::labeled_button(
            "Cancel",
            ButtonKind::Outline,
            *tokens,
            Some(msg(Message::CloseSplit))
        ),
        ui::labeled_button(
            "Use this split",
            ButtonKind::Primary,
            *tokens,
            Some(msg(Message::UseSplit))
        ),
    ]
    .spacing(10)
    .align_y(Center);

    let tokens_copy = *tokens;
    container(
        column![
            header,
            // Many seasons scroll inside the dialog, the buttons in reach.
            ui::scroll(row![list, right].spacing(24)).height(iced::Shrink),
            footer
        ]
        .spacing(16),
    )
    .width(880)
    .max_height(720)
    .padding(24)
    .style(move |_| ui::panel_style(&tokens_copy, 14.0))
    .into()
}

/// One split: its name, the service it follows, "Automatic", the line
/// describing its shape, "Covers 24 of 37 episodes" for a group that
/// has fewer episodes than the show, and a check on the one the seasons
/// are in.
#[allow(clippy::too_many_arguments)]
fn option<'a>(
    name: String,
    service: Option<String>,
    automatic: bool,
    detail: String,
    covers: Option<String>,
    selected: bool,
    current: bool,
    on_press: AppMessage,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let tokens = *tokens;
    let mut title = row![text(name).size(14).font(font::SEMIBOLD)]
        .spacing(8)
        .align_y(Center);
    if let Some(service) = service {
        title = title.push(text(format!("· {service}")).size(14).color(tokens.sub));
    }
    if automatic {
        title = title.push(
            container(
                text("Automatic")
                    .size(11.5)
                    .font(font::SEMIBOLD)
                    .color(tokens.sub),
            )
            .padding([1, 6])
            .style(move |_| container::Style {
                border: Border::default().rounded(6).width(1).color(tokens.line),
                ..container::Style::default()
            }),
        );
    }
    let mut about = column![
        title,
        text(detail).size(12.5).line_height(1.4).color(tokens.sub),
    ]
    .spacing(3)
    .width(Fill);
    if let Some(covers) = covers {
        about = about.push(
            text(covers)
                .size(12.5)
                .font(font::SEMIBOLD)
                .color(tokens.warning),
        );
    }
    let mut line = row![about].spacing(12);
    if current {
        line = line.push(container(ui::icon(Icon::Check, 16.0, tokens.ink)).padding([2, 0]));
    }
    button(line)
        .width(Fill)
        .padding([10, 12])
        .on_press(on_press)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: (selected || hovered).then_some(Background::Color(if selected {
                    tokens.picked
                } else {
                    tokens.hover
                })),
                text_color: tokens.text,
                border: Border::default().rounded(8),
                ..button::Style::default()
            }
        })
        .focusable(8.0, &tokens)
}

/// One season of the preview: its name, its episodes over the whole
/// show, its date and the status it would have.
fn preview_line<'a>(
    form: &Form,
    season: &Season,
    target: Option<&SeasonSplit>,
    range: Option<split::EpisodeRange>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let name = target.map_or_else(|| season.name(), |t| t.season_name(season.season));
    let episodes = match range {
        Some((first, Some(last))) if first == last => format!("Episode {first}"),
        Some((first, Some(last))) => format!("Episodes {first}–{last}"),
        Some((first, None)) => format!("From episode {first}"),
        None => String::new(),
    };
    let date = season.released.map(|r| r.long()).unwrap_or_default();
    let (status, color) = match season.status {
        Some(status) => (browse::status_label(Some(form.media), status), tokens.text),
        None => ("Not set", tokens.sub),
    };
    column![
        row![
            text(name).size(13.5).font(font::SEMIBOLD).width(Fill),
            text(episodes).size(13.5).color(tokens.sub).width(130),
            text(date).size(13.5).color(tokens.sub).width(100),
            text(status)
                .size(13.5)
                .font(font::SEMIBOLD)
                .color(color)
                .width(96)
                .align_x(iced::alignment::Horizontal::Right),
        ]
        .spacing(12)
        .align_y(Center)
        .height(39),
        ui::rule(tokens.line),
    ]
    .into()
}
