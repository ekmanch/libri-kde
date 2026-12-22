//! The toast at the foot of a screen: a line of words with an action in the
//! link color, on the surface of the menus (`panel_style`), and for one
//! that stays until it is answered a close button.

use iced::widget::{button, container, row, text};
use iced::{Background, Border, Center, Element, Fill, Padding};

use super::{FocusExt, Icon, clamp, icon, panel_style, text_width};
use crate::theme::{Tokens, font};

/// The least room between the toast and the sides of the content, and the
/// room under it.
const SIDE: f32 = 28.0;
const FOOT: f32 = 36.0;
const PAD: [f32; 2] = [6.0, 10.0];
const RADIUS: f32 = 7.0;
const GAP: f32 = 10.0;
const CLOSE: f32 = 28.0;

/// `words` cut short where the `room` px between `left` and `right` do not
/// hold them, with the action after them.
pub fn toast<'a, Message: Clone + 'a>(
    words: &str,
    (label, on_press): (&'a str, Message),
    on_close: Option<Message>,
    (left, room, right): (f32, f32, f32),
    tokens: &Tokens,
) -> Element<'a, Message> {
    let tokens = *tokens;
    let action = button(text(label).size(14).font(font::SEMIBOLD))
        .padding(PAD)
        .on_press(on_press)
        .style(move |_, status| {
            let mut style = fill(&tokens, status);
            style.text_color = tokens.ink;
            style
        })
        .focusable(RADIUS, &tokens);
    let padding = Padding::new(8.0).left(18);
    let closes = if on_close.is_some() { CLOSE } else { 0.0 };
    let width = text_width(label, 14.0, font::SEMIBOLD) + 2.0 * PAD[1];
    let around = padding.left + padding.right + GAP + width + closes + 2.0 * SIDE;
    let room = (room - around).max(0.0);
    let (words, _) = clamp(words, 14.0, 1.3, font::REGULAR, room, 1);
    let words = text(words)
        .size(14)
        .color(tokens.text)
        .wrapping(text::Wrapping::None);
    let mut line = row![words, action].align_y(Center);
    line = line.spacing(GAP);
    let line: Element<'a, Message> = match on_close {
        Some(on_close) => row![
            line,
            button(container(icon(Icon::Close, 12.0, tokens.sub)).center(Fill))
                .width(CLOSE)
                .height(CLOSE)
                .padding(0)
                .on_press(on_close)
                .style(move |_, status| fill(&tokens, status))
                .focusable(RADIUS, &tokens),
        ]
        .align_y(Center)
        .into(),
        None => line.into(),
    };
    let panel = container(line)
        .padding(padding)
        .style(move |_| panel_style(&tokens, 10.0));
    container(panel)
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .align_bottom(Fill)
        .padding(Padding::new(0.0).left(left).right(right).bottom(FOOT))
        .into()
}

/// No fill at rest, a menu row's under the pointer and a step darker while
/// pressed.
fn fill(tokens: &Tokens, status: button::Status) -> button::Style {
    let fill = match status {
        button::Status::Hovered => Some(tokens.selection),
        button::Status::Pressed => Some(tokens.selection_pressed()),
        _ => None,
    };
    button::Style {
        background: fill.map(Background::Color),
        border: Border::default().rounded(RADIUS),
        ..button::Style::default()
    }
}
