//! A season's status pill, which opens the season status menu: Not set
//! (not for a show's only season, which has the show's status), Want, In progress, Done, DNF as radio rows, then "Mark seasons 1–28
//! Done" for catching up. Used by the inspector's Seasons section, the
//! all-seasons and episodes pages, and the form's season editor.

use iced::widget::{Column, button, column, container, row, text};
use iced::{Background, Border, Center, Element, Fill};

use super::{Align, FocusExt, Icon, MENU_ROW_RADIUS, Popover, icon, menu_item_style, panel_style};
use crate::browse;
use crate::model::{EntryStatus, MediaType};
use crate::theme::{Tokens, font};

/// The status a menu row stands for, in menu order; `None` is Not set.
pub const CHOICES: [Option<EntryStatus>; 5] = [
    None,
    Some(EntryStatus::Want),
    Some(EntryStatus::InProgress),
    Some(EntryStatus::Done),
    Some(EntryStatus::Dnf),
];

/// "Done", "Watching", or "Not set".
pub fn status_text(media: MediaType, status: Option<EntryStatus>) -> &'static str {
    match status {
        Some(status) => browse::status_label(Some(media), status),
        None => "Not set",
    }
}

/// The pill with its menu, which has "Not set" with `can_clear`.
/// `catch_up` is the catch-up button's label and message, when there are
/// earlier seasons to mark Done.
#[allow(clippy::too_many_arguments)]
pub fn season_pill<'a, Message: Clone + 'a>(
    media: MediaType,
    status: Option<EntryStatus>,
    can_clear: bool,
    open: bool,
    on_toggle: Message,
    on_pick: impl Fn(Option<EntryStatus>) -> Message + 'a,
    catch_up: Option<(String, Message)>,
    tokens: &Tokens,
) -> Element<'a, Message> {
    let tokens_copy = *tokens;
    let label = status_text(media, status);
    let mut content = row![].spacing(5).align_y(Center).height(Fill);
    if status == Some(EntryStatus::Done) {
        content = content.push(icon(Icon::Check, 12.0, tokens.text));
    }
    content = content
        .push(text(label).size(12.5).font(font::MEDIUM))
        .push(icon(Icon::ChevronDown, 12.0, tokens.sub));
    let anchor = button(content)
        .height(26)
        .padding([0, 9])
        .on_press(on_toggle.clone())
        .style(move |_, hovered| {
            let (background, border) = match status {
                // "Not set" is quieter: no fill, a faint border.
                None => (None, tokens_copy.line.scale_alpha(0.7)),
                Some(EntryStatus::InProgress) => (Some(tokens_copy.raised), tokens_copy.raised),
                Some(_) => (None, tokens_copy.line),
            };
            let background = if matches!(hovered, button::Status::Hovered) {
                Some(tokens_copy.hover)
            } else {
                background
            };
            button::Style {
                background: background.map(Background::Color),
                text_color: if status.is_some() {
                    tokens_copy.text
                } else {
                    tokens_copy.sub
                },
                border: Border::default().rounded(13).width(1).color(border),
                ..button::Style::default()
            }
        })
        .focusable(13.0, tokens);
    let menu = open.then(|| menu(media, status, can_clear, on_pick, catch_up, tokens));
    Popover::new(anchor, menu)
        .align(Align::End)
        .on_dismiss(on_toggle)
        .into()
}

/// The radio rows and the catch-up button.
fn menu<'a, Message: Clone + 'a>(
    media: MediaType,
    status: Option<EntryStatus>,
    can_clear: bool,
    on_pick: impl Fn(Option<EntryStatus>) -> Message + 'a,
    catch_up: Option<(String, Message)>,
    tokens: &Tokens,
) -> Element<'a, Message> {
    let choices = CHOICES
        .into_iter()
        .filter(move |c| can_clear || c.is_some());
    let rows = choices.map(|choice| {
        let on = choice == status;
        button(
            row![
                super::menu::radio(on, tokens),
                text(status_text(media, choice)).size(14)
            ]
            .spacing(10)
            .align_y(Center)
            .height(Fill),
        )
        .width(Fill)
        .height(36)
        .padding([0, 10])
        .on_press(on_pick(choice))
        .style(menu_item_style(tokens, false))
        .focusable(MENU_ROW_RADIUS, tokens)
    });
    let mut panel = Column::with_children(rows);
    if let Some((label, message)) = catch_up {
        let tokens_copy = tokens.in_menu();
        let button = button(
            column![
                text(label).size(13.5).font(font::SEMIBOLD),
                text("For catching up when you add a show you're partway through.")
                    .size(12)
                    .color(tokens.sub),
            ]
            .spacing(2),
        )
        .width(Fill)
        .padding([8, 10])
        .on_press(message)
        .style(move |_, hovered| button::Style {
            background: matches!(hovered, button::Status::Hovered)
                .then_some(Background::Color(tokens_copy.hover)),
            text_color: tokens_copy.text,
            border: Border::default()
                .rounded(8)
                .width(1)
                .color(tokens_copy.line),
            ..button::Style::default()
        })
        .focusable(8.0, tokens);
        panel = panel.push(container(button).padding(iced::Padding::new(0.0).top(6)));
    }
    let tokens = *tokens;
    container(panel.width(272))
        .padding(6)
        .style(move |_| panel_style(&tokens, 12.0))
        .into()
}

/// An entry's status in details (2026-11-07): a 32 px pill with the
/// season pill's look, "Watching ▾", filled while in progress, that opens
/// a menu of the type's statuses as radio rows. It sits at the right end
/// of the Status row, so the menu lines up with its right edge.
pub fn status_pill<'a, Message: Clone + 'a>(
    media: MediaType,
    status: EntryStatus,
    open: bool,
    on_toggle: Message,
    on_pick: impl Fn(EntryStatus) -> Message + 'a,
    tokens: &Tokens,
) -> Element<'a, Message> {
    let tokens_copy = *tokens;
    let label = browse::status_label(Some(media), status);
    let mut content = row![].spacing(6).align_y(Center).height(Fill);
    if status == EntryStatus::Done {
        content = content.push(icon(Icon::Check, 13.0, tokens.text));
    }
    content = content
        .push(text(label).size(13.5).font(font::SEMIBOLD))
        .push(icon(Icon::ChevronDown, 12.0, tokens.sub));
    let anchor = button(content)
        .height(32)
        .padding(iced::Padding::new(0.0).left(12).right(9))
        .on_press(on_toggle.clone())
        .style(move |_, hovered| {
            let filled = status == EntryStatus::InProgress;
            let background = if matches!(hovered, button::Status::Hovered) {
                Some(tokens_copy.hover)
            } else if filled {
                Some(tokens_copy.raised)
            } else {
                None
            };
            button::Style {
                background: background.map(Background::Color),
                text_color: tokens_copy.text,
                border: Border::default().rounded(16).width(1).color(if filled {
                    tokens_copy.raised
                } else {
                    tokens_copy.line
                }),
                ..button::Style::default()
            }
        })
        .focusable(16.0, tokens);
    let menu = open.then(|| {
        let rows = EntryStatus::options_for(media).iter().map(|&choice| {
            let on = choice == status;
            button(
                row![
                    super::menu::radio(on, tokens),
                    text(browse::status_label(Some(media), choice)).size(14)
                ]
                .spacing(10)
                .align_y(Center)
                .height(Fill),
            )
            .width(Fill)
            .height(34)
            .padding([0, 10])
            .on_press(on_pick(choice))
            .style(menu_item_style(tokens, false))
            .focusable(MENU_ROW_RADIUS, tokens)
        });
        container(Column::with_children(rows).width(200))
            .padding(6)
            .style(move |_| panel_style(&tokens_copy, 12.0))
            .into()
    });
    Popover::new(anchor, menu)
        .align(Align::End)
        .on_dismiss(on_toggle)
        .into()
}
