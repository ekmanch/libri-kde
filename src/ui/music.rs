//! Music's own rows: artists (their photo, or a disc of their initials
//! until it is fetched) and songs, in the text, list and grid views.

use iced::widget::{button, column, container, image, responsive, row, text};
use iced::{Center, Color, Element, Fill};

use super::{FocusExt, Focusable, cover, figure, row_style};
use crate::theme::{self, Tokens, font};

/// "AC" for Alice in Chains, "B" for The Beatles: the first letters of
/// the first and the last word, a leading "The" left out.
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name
        .split_whitespace()
        .filter(|w| !w.eq_ignore_ascii_case("the"))
        .collect();
    let first = |word: &str| {
        word.chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default()
    };
    match words.as_slice() {
        [] => String::new(),
        [only] => first(only),
        [head, .., last] => first(head) + &first(last),
    }
}

/// An artist's round photo, or the placeholder until it is fetched: their
/// initials on a color picked from the name.
pub fn artist_disc<'a, Message: 'a>(
    photo: Option<image::Handle>,
    name: &str,
    size: f32,
) -> Element<'a, Message> {
    cover::cover(
        photo,
        theme::cover_color(name),
        size,
        size,
        size / 2.0,
        Some(cover::Label {
            words: initials(name),
            size: size * 0.34,
            padding: 0.0,
            centered: true,
        }),
    )
}

/// An artist in the text view: the name, then what is saved. `marked`
/// while the right-click menu is open on the artist, as in every view.
pub fn artist_row<'a, Message: Clone + 'a>(
    name: &'a str,
    summary: String,
    marked: bool,
    tokens: &Tokens,
    on_press: Message,
) -> Element<'a, Message> {
    let content = row![
        text(name).size(14).font(font::SEMIBOLD).width(Fill),
        text(summary).size(13).color(tokens.sub),
    ]
    .spacing(16)
    .align_y(Center)
    .height(Fill);
    button(content)
        .width(Fill)
        .height(42)
        .padding([0, 12])
        .on_press(on_press)
        .style(row_style(tokens, marked, 0.0))
        .focusable(0.0, tokens)
}

/// A line of a list row: `words` on one line whatever their length, cut
/// with an ellipsis at the room the row leaves them, and whole in a
/// tooltip when they are cut. Every row of a list is as tall as the next
/// (`ui::Rows`), so a long name cannot take a second line.
pub fn cut_line<'a, Message: 'a>(
    words: &str,
    size: f32,
    font: iced::Font,
    color: Option<Color>,
    tokens: &Tokens,
) -> Element<'a, Message> {
    let tokens = *tokens;
    let words = words.to_owned();
    responsive(move |room| {
        let cut = super::one_line(&words, "", size, font, room.width, false);
        let whole = cut == words;
        let line = text(cut)
            .size(size)
            .font(font)
            .color_maybe(color)
            .wrapping(text::Wrapping::None);
        if whole {
            line.into()
        } else {
            super::tooltip(line, words.clone(), &tokens)
        }
    })
    .width(Fill)
    .height(size * LINE_HEIGHT)
    .into()
}

/// iced's line height, of the text's size.
const LINE_HEIGHT: f32 = 1.3;

/// An artist in the list view: the disc, the name and what is saved.
pub fn artist_list_row<'a, Message: Clone + 'a>(
    photo: Option<image::Handle>,
    name: &'a str,
    summary: String,
    marked: bool,
    tokens: &Tokens,
    on_press: Message,
) -> Element<'a, Message> {
    let content = row![
        artist_disc(photo, name, 44.0),
        column![
            cut_line(name, 15.0, font::SEMIBOLD, None, tokens),
            cut_line(&summary, 13.0, font::REGULAR, Some(tokens.sub), tokens),
        ]
        .spacing(3)
        .width(Fill),
    ]
    .spacing(16)
    .align_y(Center);
    button(content)
        .width(Fill)
        .padding([8, 12])
        .on_press(on_press)
        .style(row_style(tokens, marked, 10.0))
        .focusable(10.0, tokens)
}

/// The largest disc an artist's photo is drawn in (the grid's), which
/// the small copies of the photos are made for (`App::make_discs`).
pub const DISC_LARGEST: f32 = 150.0;

/// An artist in the grid: a large disc, the name and what is saved,
/// centered. Fills its grid cell.
pub fn artist_card<'a, Message: Clone + 'a>(
    photo: Option<image::Handle>,
    name: &'a str,
    summary: String,
    marked: bool,
    tokens: &Tokens,
    on_press: Message,
) -> Element<'a, Message> {
    let content = column![
        artist_disc(photo, name, DISC_LARGEST),
        text(name).size(13.5).font(font::SEMIBOLD).center(),
        text(summary).size(12).color(tokens.sub).center(),
    ]
    .spacing(6)
    .align_x(Center)
    .width(Fill);
    button(content)
        .padding([8, 0])
        .on_press(on_press)
        .style(row_style(tokens, marked, 12.0))
        .focusable(12.0, tokens)
}

/// What a song row shows: a song entry or an album track.
pub struct SongLook<'a> {
    pub title: &'a str,
    /// "Artist · Year".
    pub subtitle: String,
    /// "9/10" or "—".
    pub rating: String,
    /// The color of the song's (or its album's) placeholder cover, and the
    /// fetched cover once it is on this computer.
    pub cover: Color,
    pub image: Option<image::Handle>,
    pub type_color: Color,
    pub selected: bool,
    /// The right-click menu is open on it.
    pub menu: bool,
}

/// A song in the text view: a type dot, the title, "Artist · Year" and
/// the rating.
pub fn song_row<'a, Message: Clone + 'a>(
    look: SongLook<'a>,
    tokens: &Tokens,
    on_press: Message,
) -> Element<'a, Message> {
    let content = row![
        super::dot(look.type_color, 8.0, 3.0),
        text(look.title).size(14).font(font::SEMIBOLD).width(Fill),
        text(look.subtitle).size(13).color(tokens.sub),
        container(figure(look.rating, 13.0, tokens.text)).width(56),
    ]
    .spacing(12)
    .align_y(Center)
    .height(Fill);
    button(content)
        .width(Fill)
        .height(42)
        .padding([0, 12])
        .on_press(on_press)
        .style(row_style(tokens, look.selected || look.menu, 0.0))
        .focusable(0.0, tokens)
}

/// A song in the list view: a square cover, the title over "Artist ·
/// Year", and the rating.
pub fn song_list_row<'a, Message: Clone + 'a>(
    look: SongLook<'a>,
    tokens: &Tokens,
    on_press: Message,
) -> Element<'a, Message> {
    let content = row![
        cover::plain_cover(
            look.image.clone(),
            look.cover,
            cover::LIST_SQUARE,
            cover::LIST_SQUARE,
            6.0,
        ),
        column![
            cut_line(look.title, 15.0, font::SEMIBOLD, None, tokens),
            cut_line(
                &look.subtitle,
                13.0,
                font::REGULAR,
                Some(tokens.sub),
                tokens
            ),
        ]
        .spacing(3)
        .width(Fill),
        container(figure(look.rating, 13.0, tokens.text)).width(56),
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

/// A song in the grid: a square cover (the title on its placeholder),
/// then the title with the rating and "Artist · Year" under it. Fills
/// its grid cell.
pub fn song_card<'a, Message: Clone + 'a>(
    look: SongLook<'a>,
    tokens: &Tokens,
    on_press: Message,
) -> Element<'a, Message> {
    let cover = cover::cover(
        look.image.clone(),
        look.cover,
        Fill,
        Fill,
        8.0,
        Some(cover::Label {
            words: look.title.to_owned(),
            size: 17.0,
            padding: 14.0,
            centered: false,
        }),
    );
    // A long title is cut off before the rating.
    let title = row![
        container(
            text(look.title)
                .size(13.5)
                .font(font::SEMIBOLD)
                .wrapping(text::Wrapping::None)
        )
        .width(Fill)
        .clip(true),
        figure(look.rating, 12.0, tokens.sub),
    ]
    .spacing(8)
    .height(20);
    let artist = container(
        text(look.subtitle)
            .size(12.5)
            .color(tokens.sub)
            .wrapping(text::Wrapping::None),
    )
    .width(Fill)
    .height(18)
    .clip(true);
    let caption = column![title, artist].padding([0, 2]);
    let text_color = tokens.text;
    let card = button(column![cover, caption].spacing(8))
        .padding(0)
        .on_press(on_press)
        .style(move |_, _| button::Style {
            text_color,
            ..button::Style::default()
        });
    Focusable::new(card, tokens.accent, 8.0)
        .backed(look.menu.then_some(tokens.selection))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_leave_out_a_leading_the() {
        assert_eq!(initials("Alice in Chains"), "AC");
        assert_eq!(initials("The Beatles"), "B");
        assert_eq!(initials("2Pac"), "2");
        assert_eq!(initials("Creedence Clearwater Revival"), "CR");
    }

    /// A name too long for its row is cut with an ellipsis, one line
    /// still, and a name that fits is whole.
    #[test]
    fn a_long_name_in_a_list_row_is_cut_with_an_ellipsis() {
        let tokens = crate::app::App::new(crate::screens::Screen::Library).tokens();
        let long = "An artist whose name is far too long for a row this narrow to hold";
        let rows: Element<'_, ()> = iced::widget::column![
            artist_list_row(None, long, "2 albums".into(), false, &tokens, ()),
            artist_list_row(None, "Adele", "1 album".into(), false, &tokens, ()),
        ]
        .into();
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            iced::Size::new(300.0, 200.0),
            rows,
        );
        // The row's padding, the disc and the gap leave the name this.
        let room = 300.0 - 24.0 - 44.0 - 16.0;
        let cut = crate::ui::one_line(long, "", 15.0, font::SEMIBOLD, room, false);
        assert!(cut.ends_with('…') && cut.len() < long.len(), "{cut}");
        let line = ui.find(cut.as_str()).expect("the name, cut").bounds();
        assert!(line.height < 20.0 && line.width <= room, "{line:?}");
        assert!(ui.find(long).is_err(), "not whole");
        assert!(ui.find("Adele").is_ok());
    }
}
