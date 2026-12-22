//! The rows of one setting in Settings: one outlined group with a line
//! between the rows and no fill (mockup, Settings notes, "Settings rows",
//! 2026-11-21). A setting with a single row is that row in its own frame.

use iced::widget::{Column, Row, button, column, container, text};
use iced::{Background, Border, Center, Element, Fill};

use super::{FocusExt, Icon, icon};
use crate::theme::{Tokens, font};

/// A row of the group: its name with a line under it, and a button at the
/// right. What else belongs to the row (a progress bar, another line) is
/// pushed under it, 10 px apart, and stays inside the row.
pub fn setting_row<'a, Message: 'a>(
    name: &'a str,
    detail: String,
    action: Option<Element<'a, Message>>,
    tokens: &Tokens,
) -> Column<'a, Message> {
    counted_row(name, 0, detail, action, tokens)
}

/// How many wait behind a row: a small accent pill beside its name.
pub fn count_badge<'a, Message: 'a>(count: usize, tokens: &Tokens) -> Element<'a, Message> {
    let (fill, words) = (tokens.accent, tokens.on_accent);
    container(text(count).size(10.5).font(font::BOLD).color(words))
        .center_y(16)
        .padding([0, 6])
        .style(move |_| container::background(fill).border(Border::default().rounded(9)))
        .into()
}

/// A row of the group with a count beside its name, none for 0.
pub fn counted_row<'a, Message: 'a>(
    name: &'a str,
    count: usize,
    detail: String,
    action: Option<Element<'a, Message>>,
    tokens: &Tokens,
) -> Column<'a, Message> {
    let mut title = Row::new().spacing(6).align_y(Center);
    title = title.push(text(name).size(14).font(font::SEMIBOLD));
    if count > 0 {
        title = title.push(count_badge(count, tokens));
    }
    let mut line = Row::new().spacing(12).align_y(Center).push(
        column![
            title,
            text(detail).size(12.5).line_height(1.45).color(tokens.sub),
        ]
        .spacing(1)
        .width(Fill),
    );
    if let Some(action) = action {
        line = line.push(action);
    }
    Column::new().spacing(10).push(line)
}

/// The group: a 1 px frame with 12 px corners around the rows and a 1 px
/// line between them, on the page's own background.
pub fn setting_rows<'a, Message: 'a>(
    rows: impl IntoIterator<Item = Element<'a, Message>>,
    tokens: &Tokens,
) -> Element<'a, Message> {
    let line = tokens.group_line;
    let mut group = Column::new();
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            group = group.push(
                container("")
                    .width(Fill)
                    .height(1)
                    .style(move |_| container::background(line)),
            );
        }
        group = group.push(container(row).width(Fill).padding([12, 14]));
    }
    // The frame's own pixel is kept clear of the lines, which would show
    // twice as strong where a see-through line crossed it.
    container(group)
        .width(Fill)
        .padding(1)
        .style(move |_| container::Style {
            border: Border::default().rounded(12).width(1).color(line),
            ..container::Style::default()
        })
        .into()
}

/// A row in a frame of its own that opens a page: the whole of it takes the
/// press, with a chevron at the right.
pub fn page_row<'a, Message: Clone + 'a>(
    name: &'a str,
    count: usize,
    detail: String,
    tokens: &Tokens,
    on_press: Message,
) -> Element<'a, Message> {
    let chevron = icon(Icon::ChevronRight, 12.0, tokens.sub);
    let row = counted_row(name, count, detail, Some(chevron), tokens);
    let (line, hover, words) = (tokens.group_line, tokens.hover, tokens.text);
    button(row)
        .width(Fill)
        .padding([13, 15])
        .on_press(on_press)
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(Background::Color(hover)),
            text_color: words,
            border: Border::default().rounded(12).width(1).color(line),
            ..button::Style::default()
        })
        .focusable(12.0, tokens)
}
