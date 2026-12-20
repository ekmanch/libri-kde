//! How an entry looks in each of the library's three views: a card in the
//! grid, a row with a cover in the list, and a row in the text table.

use iced::widget::svg::{self, Svg};
use iced::widget::{Space, button, column, container, image, responsive, row, stack, text};
use iced::{Background, Border, Center, Color, Element, Fill, FillPortion, Length, Padding};

use super::{FocusExt, Focusable, Icon, cover, figure, icon, row_style};
use crate::model::EntryStatus;
use crate::theme::{self, Tokens, font};

/// What a view shows of an entry, worked out by the screen.
#[derive(Debug, Clone)]
pub struct EntryLook {
    pub title: String,
    pub creator: String,
    /// What ends `creator` and is never cut in the text view: a show's
    /// " · 5 seasons", or nothing.
    pub creator_note: String,
    /// "1999", or empty.
    pub year: String,
    /// The full release text: "2026-12-25".
    pub released: String,
    pub type_color: Color,
    /// The placeholder's color, and the fetched cover once it is on this
    /// computer.
    pub cover: Color,
    pub image: Option<image::Handle>,
    pub status: EntryStatus,
    /// "Watching", "Done"; a series' "2 of 4 done".
    pub status_label: String,
    /// "8/10" or "—".
    pub rating: String,
    /// "#horror  #dark".
    pub tags: String,
    pub selected: bool,
    /// The right-click menu is open on it: marked like a selected row,
    /// and in the grid by a fill around the card.
    pub menu: bool,
    /// Another entry is selected, so the grid dims this one.
    pub dimmed: bool,
    /// A series as one row: how many parts are in the library.
    pub stack: Option<usize>,
    /// A show whose daily check added a season that is out and unset.
    pub new_season: bool,
    /// A music album's square cover, not a 2:3 poster.
    pub square: bool,
}

/// A grid card: the cover with a status badge (and a series' count or a
/// new season), the placeholder's title and creator on it, then the title
/// and year under it. Fills its grid cell, whose shape makes the cover 2:3
/// or square.
pub fn entry_card<'a, Message: Clone + 'a>(
    look: EntryLook,
    tokens: &Tokens,
    on_press: Message,
) -> Element<'a, Message> {
    let white = Color::WHITE;
    let corner: Element<'a, Message> = if look.new_season {
        new_season_badge(tokens)
    } else if let Some(count) = look.stack {
        row![
            icon(Icon::Stack, 13.0, white),
            figure(count.to_string(), 11.0, white)
        ]
        .spacing(4)
        .align_y(Center)
        .into()
    } else {
        Space::new().into()
    };
    let mut top = row![corner].height(24).align_y(Center);
    // A series shows the check only when every part is done.
    let badge = if look.stack.is_some() && look.status != EntryStatus::Done {
        None
    } else {
        status_badge(look.status)
    };
    if let Some(badge) = badge {
        top = top.push(Space::new().width(Fill)).push(badge);
    }
    // On the placeholder the title and creator stand in for the image; on
    // the image only the badges stay.
    let mut on_cover = column![top, Space::new().height(Fill)].spacing(4);
    if look.image.is_none() {
        on_cover = on_cover
            .push(
                text(look.title.clone())
                    .size(19)
                    .font(font::EXTRABOLD)
                    .color(white),
            )
            .push(
                text(look.creator.clone())
                    .size(12)
                    .color(Color { a: 0.78, ..white }),
            );
    }
    let face = cover::cover(look.image.clone(), look.cover, Fill, Fill, 8.0, None);
    let cover = stack![
        face,
        container(on_cover)
            .width(Fill)
            .height(Fill)
            .padding(Padding::new(14.0).top(10).right(10))
    ];
    // A long title is cut off before the year.
    let caption = row![
        container(
            text(look.title)
                .size(13.5)
                .font(font::SEMIBOLD)
                .wrapping(text::Wrapping::None)
        )
        .width(Fill)
        .clip(true),
        figure(look.year, 12.0, tokens.sub),
    ]
    .spacing(8)
    .padding([0, 2])
    .height(20);
    let card = column![cover, caption].spacing(8);

    let content: Element<'a, Message> = if look.dimmed {
        let veil = tokens.content.scale_alpha(0.4);
        stack![
            card,
            container(Space::new())
                .width(Fill)
                .height(Fill)
                .style(move |_| container::background(veil))
        ]
        .into()
    } else {
        card.into()
    };
    let card = button(content).padding(0).on_press(on_press).style({
        let text_color = tokens.text;
        move |_, _| button::Style {
            text_color,
            ..button::Style::default()
        }
    });
    Focusable::new(card, tokens.accent, 8.0)
        .backed(look.menu.then_some(tokens.selection))
        .into()
}

/// The disc in a cover's corner: a check for done, a half-filled ring for
/// in progress, a slashed circle for DNF, nothing for want.
fn status_badge<'a, Message: 'a>(status: EntryStatus) -> Option<Element<'a, Message>> {
    const HALF_RING: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><circle cx="6" cy="6" r="5" fill="none" stroke="#5EE08A" stroke-width="2"/><path d="M6 1a5 5 0 0 0 0 10z" fill="#5EE08A"/></svg>"##;
    let mark: Element<'a, Message> = match status {
        EntryStatus::Done => icon(Icon::Check, 14.0, theme::BADGE_MARK),
        EntryStatus::Dnf => icon(Icon::Dnf, 14.0, theme::BADGE_DNF),
        EntryStatus::InProgress => Svg::new(svg::Handle::from_memory(HALF_RING.as_bytes()))
            .width(10)
            .height(10)
            .into(),
        _ => return None,
    };
    Some(
        container(mark)
            .center(24)
            .style(|_| container::background(theme::BADGE).border(Border::default().rounded(12)))
            .into(),
    )
}

/// A list row: a cover (56 × 84, or 44 × 44 for an album), title and
/// creator 16 px after it, then tags, status, rating and year in fixed
/// columns.
pub fn entry_list_row<'a, Message: Clone + 'a>(
    look: EntryLook,
    tokens: &Tokens,
    on_press: Message,
) -> Element<'a, Message> {
    let width = if look.square {
        cover::LIST_SQUARE
    } else {
        cover::LIST_WIDTH
    };
    let height = cover::height_for(width, look.square);
    let cover = cover::plain_cover(look.image.clone(), look.cover, width, height, 6.0);
    let content = row![
        cover,
        column![
            title_line(&look, 15.0, tokens, Length::Fixed(20.0)),
            cut_cell(
                look.creator,
                String::new(),
                13.0,
                tokens.sub,
                false,
                Fill,
                Length::Fixed(17.0),
            ),
        ]
        .spacing(3)
        .width(Fill),
        cut_cell(
            look.tags,
            String::new(),
            13.0,
            tokens.sub,
            true,
            Length::Fixed(200.0),
            Length::Fixed(17.0),
        ),
        cell(text(look.status_label).size(13).color(tokens.sub), 90.0),
        cell(figure(look.rating, 13.0, tokens.text), 56.0),
        container(figure(look.year, 12.5, tokens.sub).wrapping(text::Wrapping::None))
            .width(72)
            .align_right(72),
    ]
    .spacing(16)
    .align_y(Center);
    button(content)
        .width(Fill)
        .padding([8, 12])
        .on_press(on_press)
        .style(row_style(tokens, look.selected || look.menu, 10.0))
        .focusable(10.0, tokens)
}

fn cell<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    width: f32,
) -> Element<'a, Message> {
    container(content).width(width).clip(true).into()
}

/// The text view's column widths: title, creator, released, status,
/// rating, tags.
const COLUMNS: [u16; 6] = [22, 15, 8, 9, 6, 16];

/// The text view's header row, in small gray caps, with a line under it.
pub fn entry_table_header<'a, Message: 'a>(
    labels: [&str; 6],
    tokens: &Tokens,
) -> Element<'a, Message> {
    let cells = labels.into_iter().zip(COLUMNS).map(|(label, portion)| {
        text(label.to_uppercase())
            .size(11.5)
            .font(font::SEMIBOLD)
            .color(tokens.sub)
            .width(FillPortion(portion))
            .into()
    });
    let header = container(
        iced::widget::Row::with_children(cells)
            .spacing(16)
            .align_y(Center),
    )
    .height(34)
    .padding([0, 12])
    .align_y(Center);
    column![header, rule(tokens.line)].into()
}

/// A text view row, 42 px: a type dot and the title, then the columns.
pub fn entry_table_row<'a, Message: Clone + 'a>(
    look: EntryLook,
    tokens: &Tokens,
    on_press: Message,
) -> Element<'a, Message> {
    let width = |portion| Length::FillPortion(portion);
    let content = row![
        row![
            super::dot(look.type_color, 8.0, 3.0),
            title_line(&look, 14.0, tokens, Fill)
        ]
        .spacing(10)
        .align_y(Center)
        .width(width(COLUMNS[0])),
        cut_cell(
            look.creator
                .strip_suffix(look.creator_note.as_str())
                .unwrap_or(&look.creator)
                .to_owned(),
            look.creator_note,
            14.0,
            tokens.sub,
            false,
            width(COLUMNS[1]),
            Fill,
        ),
        figure(look.released, 12.5, tokens.sub).width(width(COLUMNS[2])),
        text(look.status_label).size(14).width(width(COLUMNS[3])),
        figure(look.rating, 13.0, tokens.text).width(width(COLUMNS[4])),
        cut_cell(
            look.tags,
            String::new(),
            13.0,
            tokens.sub,
            true,
            width(COLUMNS[5]),
            Fill,
        ),
    ]
    .spacing(16)
    .align_y(Center)
    .height(Fill)
    .clip(true);
    button(content)
        .width(Fill)
        .height(42)
        .padding([0, 12])
        .on_press(on_press)
        .style(row_style(tokens, look.selected || look.menu, 0.0))
        .focusable(0.0, tokens)
}

/// A table cell of one line of text, cut with an ellipsis at the width the
/// column turns out to have, so it never runs over the next one: `words`
/// are cut (with `whole_words`, the tags, never in a word) and `tail`
/// after them is kept whole. `height` is the row's (`Fill`) or the line's.
fn cut_cell<'a, Message: 'a>(
    words: String,
    tail: String,
    size: f32,
    color: Color,
    whole_words: bool,
    width: Length,
    height: Length,
) -> Element<'a, Message> {
    responsive(move |cell| {
        let line = super::one_line(&words, &tail, size, font::REGULAR, cell.width, whole_words);
        container(
            text(line)
                .size(size)
                .color(color)
                .wrapping(text::Wrapping::None),
        )
        .center_y(Fill)
        .clip(true)
        .into()
    })
    .width(width)
    .height(height)
    .into()
}

/// The title of a list or table row, with a series' stack icon in front
/// and a "New season" badge after it. The title is cut with an ellipsis at
/// the room the row leaves it, so it never runs over the next column;
/// `height` is the row's (`Fill`) or the line's.
fn title_line<'a, Message: 'a>(
    look: &EntryLook,
    size: f32,
    tokens: &Tokens,
    height: Length,
) -> Element<'a, Message> {
    const GAP: f32 = 8.0;
    const STACK: f32 = 13.0;
    let tokens = *tokens;
    let title = look.title.clone();
    let stack = look.stack.is_some();
    let new_season = look.new_season;
    responsive(move |cell| {
        let mut room = cell.width;
        if stack {
            room -= STACK + GAP;
        }
        if new_season {
            // The badge: its label and 8 px either side.
            room -= super::text_width("New season", 11.0, font::SEMIBOLD) + 16.0 + GAP;
        }
        let mut line = row![].spacing(GAP).align_y(Center);
        if stack {
            line = line.push(icon(Icon::Stack, STACK, tokens.sub));
        }
        line = line.push(
            text(super::one_line(
                &title,
                "",
                size,
                font::SEMIBOLD,
                room.max(0.0),
                false,
            ))
            .size(size)
            .font(font::SEMIBOLD)
            .wrapping(text::Wrapping::None),
        );
        if new_season {
            line = line.push(new_season_badge(&tokens));
        }
        container(line).center_y(Fill).clip(true).into()
    })
    .width(Fill)
    .height(height)
    .into()
}

/// "New season", a small pill in the ink.
pub fn new_season_badge<'a, Message: 'a>(tokens: &Tokens) -> Element<'a, Message> {
    let tokens = *tokens;
    container(
        text("New season")
            .size(11)
            .font(font::SEMIBOLD)
            .color(tokens.ink),
    )
    .height(20)
    .padding([0, 8])
    .align_y(Center)
    .style(move |_| container::background(tokens.selection).border(Border::default().rounded(10)))
    .into()
}

/// A one-pixel horizontal line.
pub fn rule<'a, Message: 'a>(color: Color) -> Element<'a, Message> {
    container(Space::new())
        .width(Fill)
        .height(1)
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            ..container::Style::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;

    const BORAT: &str =
        "Borat: Cultural Learnings of America for Make Benefit Glorious Nation of Kazakhstan";

    fn look(title: &str) -> EntryLook {
        EntryLook {
            title: title.into(),
            creator: "Larry Charles".into(),
            creator_note: String::new(),
            year: "2006".into(),
            released: "2006-11-01".into(),
            type_color: theme::BADGE,
            cover: theme::BADGE,
            image: None,
            status: EntryStatus::Done,
            status_label: "Done".into(),
            rating: "9/10".into(),
            tags: "#comedy  #sacha-baron-cohen".into(),
            selected: false,
            menu: false,
            dimmed: false,
            stack: None,
            new_season: false,
            square: false,
        }
    }

    /// Whether a row in a window 900 px wide draws `title` whole.
    fn drawn(row: fn(EntryLook, &Tokens, ()) -> Element<'static, ()>, title: &str) -> bool {
        let tokens = Tokens::new(Theme::Graphite, theme::Accent::DEFAULT);
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            iced::Size::new(900.0, 120.0),
            row(look(title), &tokens, ()),
        );
        ui.find(title).is_ok()
    }

    #[test]
    fn a_long_title_is_cut_in_a_list_row_and_a_table_row_and_a_short_one_kept() {
        for row in [entry_list_row, entry_table_row] {
            assert!(drawn(row, "Ray Gunn"));
            assert!(!drawn(row, BORAT), "the title ran over the next column");
        }
    }
}
