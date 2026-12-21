use iced::widget::{button, container, row, text_input};
use iced::{Background, Border, Center, Color, Element, Fill};

use super::{FocusExt, Icon, icon, mono};
use crate::theme::{Tokens, size};

/// The search box: a magnifier, the field, and an optional shortcut hint
/// ("Ctrl K") on the right. One outline around all of it. `id` lets a
/// shortcut focus the field. With `on_clear`, a field that holds text
/// shows a ✕ in place of the hint and its outline in the accent.
pub fn search_field<'a, Message: Clone + 'a>(
    placeholder: &str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    shortcut: Option<&'a str>,
    on_clear: Option<Message>,
    id: Option<&'static str>,
    tokens: &Tokens,
) -> Element<'a, Message> {
    search_field_at(
        36.0,
        placeholder,
        value,
        on_input,
        shortcut,
        on_clear,
        id,
        tokens,
    )
}

/// `search_field` at another height: the 32 px filter inside a list.
#[allow(clippy::too_many_arguments)]
pub fn search_field_at<'a, Message: Clone + 'a>(
    height: f32,
    placeholder: &str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    shortcut: Option<&'a str>,
    on_clear: Option<Message>,
    id: Option<&'static str>,
    tokens: &Tokens,
) -> Element<'a, Message> {
    let tokens = *tokens;
    let on_clear = on_clear.filter(|_| !value.is_empty());
    let outline = if on_clear.is_some() {
        tokens.accent
    } else {
        tokens.line
    };
    let mut input = text_input(placeholder, value).on_input(on_input);
    if let Some(id) = id {
        input = input.id(id);
    }
    let input = input
        .size(size::BODY)
        .padding(0)
        .style(move |_, _| text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            icon: tokens.sub,
            placeholder: tokens.sub,
            value: tokens.text,
            selection: tokens.selection,
        });
    let mut content = row![icon(Icon::Search, 16.0, tokens.sub), input]
        .spacing(8)
        .align_y(Center);
    if let Some(on_clear) = on_clear {
        content = content.push(
            button(container(icon(Icon::Close, 13.0, tokens.sub)).center(22))
                .width(22)
                .height(22)
                .padding(0)
                .on_press(on_clear)
                .style(move |_, status| button::Style {
                    background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                        .then_some(Background::Color(tokens.hover)),
                    border: Border::default().rounded(11),
                    ..button::Style::default()
                })
                .focusable(11.0, &tokens),
        );
    } else if let Some(shortcut) = shortcut {
        let line = tokens.line;
        content = content.push(
            container(mono(shortcut, 11.0, tokens.sub))
                .padding([1, 6])
                .style(move |_| {
                    container::Style::default()
                        .border(Border::default().rounded(5).width(1).color(line))
                }),
        );
    }
    container(content)
        .height(height)
        .width(Fill)
        .padding([0, 10])
        .align_y(Center)
        .style(move |_| {
            container::background(tokens.field)
                .border(Border::default().rounded(8).width(1).color(outline))
        })
        .into()
}
