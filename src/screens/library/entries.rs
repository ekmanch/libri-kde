//! The list itself: the entries in the chosen view, grouped by type when
//! everything is shown, or an empty state.

use iced::widget::{Column, column, container, row, scrollable, space, stack, text};
use iced::{Background, Border, Element, Fill, Padding, Shadow, Vector};

use super::{Listing, Message, View, menu, rail};
use crate::app::{App, Message as AppMessage};
use crate::browse::{self, Row, Sort};
use crate::model::{Entry, MediaType};
use crate::theme::{self, Tokens, font};
use crate::ui::{self, EntryLook, Icon};

fn msg(message: Message) -> AppMessage {
    AppMessage::Library(message)
}

/// Grid cells: at most this wide, 2:3 covers with the caption under them.
/// Albums get square cells of the same width (`ALBUM_CARD_HEIGHT`).
const CARD_MAX_WIDTH: f32 = 190.0;
const CARD_WIDTH: f32 = 173.0;
const CARD_HEIGHT: f32 = CARD_WIDTH * 1.5 + 28.0;
const ALBUM_CARD_HEIGHT: f32 = CARD_WIDTH + 28.0;
const CARD_SPACING: f32 = 20.0;

pub fn body<'a>(app: &'a App, listing: &Listing<'a>) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    if let Some(empty) = empty_state(app, listing, &tokens) {
        return empty;
    }
    let state = &app.library;
    let view = state.view_mode();
    if state.single() == Some(MediaType::Music) {
        return super::music::body(app, listing, view, &tokens);
    }

    // One type is one block, or in sections with the section rail once
    // the list is long; All or several types get one group per type.
    let (list, right) = match sectioned(app, listing, view, &tokens) {
        Some(sectioned) => sectioned,
        None => grouped(app, listing, view, &tokens),
    };
    if view == View::Text {
        // The table header stays above the scrolling rows, as wide as
        // they are.
        let creator = browse::creator_label(state.single());
        let header = ui::entry_table_header(
            ["Title", creator, "Released", "Status", "Rating", "Tags"],
            &tokens,
        );
        column![
            container(header).padding(Padding::new(0.0).left(SIDE).right(right)),
            list
        ]
        .into()
    } else {
        list
    }
}

/// The list's padding left and right of its rows; the right is wider
/// beside the section rail.
const SIDE: f32 = rail::LEFT;
/// The list's padding above its first row.
pub(super) const TOP: f32 = 4.0;

/// The height of a long list's section header (`section_header`), and of
/// a type group's (`group_header`): the rows under them are found by
/// these, not by laying the list out.
const SECTION_HEADER: f32 = 38.25;
const GROUP_HEADER: f32 = 54.0;

/// A row of the list or the text view: its height and the gap to the
/// next. The grid has cells, not rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct RowSize {
    height: f32,
    gap: f32,
}

impl RowSize {
    /// The list view's rows, of posters and of albums: the cover (56 ×
    /// 84, or an album's 44 × 44) and the row's padding above and below
    /// it. The posters are 100 px apart, 16 between two covers.
    const LIST: [RowSize; 2] = [
        RowSize {
            height: 100.0,
            gap: 0.0,
        },
        RowSize {
            height: 60.0,
            gap: 2.0,
        },
    ];
    /// The text view's: the row and the line under it.
    const TEXT: RowSize = RowSize {
        height: 43.0,
        gap: 0.0,
    };
}

/// What a block of the list is made of: the rows of the list or the text
/// view, or the grid's cells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Shape {
    Rows(RowSize),
    Cells(Cell),
}

impl Shape {
    /// The rows or cells of `view`, of albums with their `square` covers
    /// or not.
    pub fn of(view: View, square: bool) -> Shape {
        match view {
            View::Grid => Shape::Cells(square_or_poster(square)),
            View::List => Shape::Rows(RowSize::LIST[usize::from(square)]),
            View::Text => Shape::Rows(RowSize::TEXT),
        }
    }

    /// Where the rows are, the rows of a grid `width` px wide: a list is
    /// a grid of one column.
    pub(super) fn lines(self, width: f32) -> rail::GridRows {
        match self {
            Shape::Rows(RowSize { height, gap }) => rail::GridRows {
                columns: 1,
                cell: height,
                pitch: height + gap,
            },
            Shape::Cells(cell) => {
                rail::GridRows::new(width, cell.max_width, cell.spacing, cell.ratio)
            }
        }
    }
}

/// The part of the list that rows are built for: what is in view and a
/// screen either side, in px from the top of the scroll area's content.
/// The rest of a list is empty space as tall as its rows, so the list is
/// as tall as ever and the scrollbar and the rails go by the same
/// heights, while a view and its layout cost what the window holds, not
/// what the library does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Span {
    pub from: f32,
    pub to: f32,
}

impl Span {
    /// The span of a list whose content is `content` px tall, scrolled as
    /// the library's state says, or to `still` (a list that slides past
    /// beside the one on show, where it was left). While Music's tabs
    /// slide it is the view and a row either side (`pitch` px), no more:
    /// two lists are built for every frame then, and neither scrolls.
    /// The same while Coming soon's slices slide. A scroll that does
    /// arrive during a slide gives the list on show its screen either
    /// side back for the view after it (`State::slide_scrolled`), so no
    /// empty strip shows at its edge; the copy that slides past stays
    /// where it was left, and narrow.
    pub(super) fn shown(app: &App, content: f32, still: Option<f32>, pitch: f32) -> Span {
        let (offset, viewport) = scrolled(app, content, still);
        let state = &app.library;
        let sliding = state.tab_slide.is_some() || state.slide.is_some();
        let scrolls = still.is_none() && state.slide_scrolled;
        let beside = if sliding && !scrolls { pitch } else { viewport };
        Span {
            from: offset - beside,
            to: offset + viewport + beside,
        }
    }

    /// The span as seen from `top`.
    pub(super) fn seen_from(self, top: f32) -> Span {
        Span {
            from: self.from - top,
            to: self.to - top,
        }
    }
}

/// How far a list whose content is `content` px tall is scrolled, and how
/// tall its view is. The offset the list last reported may be another
/// list's, further down than this one goes: the scroll area stops at its
/// end without a word, so the same is done here. Before a list has said
/// how tall its view is, the last one's does, and the window's before
/// any.
pub(super) fn scrolled(app: &App, content: f32, still: Option<f32>) -> (f32, f32) {
    let state = &app.library;
    let viewport = match state.scroll.viewport.max(state.viewport) {
        viewport if viewport > 0.0 => viewport,
        _ => app.window.height,
    };
    let end = (content - viewport).max(0.0);
    let offset = still.unwrap_or(state.scroll.offset);
    (offset.clamp(0.0, end), viewport)
}

/// The rows or cards a block is given to build, among all of its own:
/// they start at number `first` of `count`, each of `shape` (the
/// block's, which the ones given cannot say when there are none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Built {
    first: usize,
    count: usize,
    shape: Shape,
    /// The ones given are two runs: from this one on, they are the
    /// block's from this number on (`ui::Rows::apart`).
    apart: Option<(usize, usize)>,
}

/// `block` of the `items` whose rows (`lines`, of `shape`) touch `span`,
/// given from the first row's top; as tall as with every row
/// (`ui::Rows`).
///
/// The row that has the keyboard focus (`held`) is built wherever the
/// list is scrolled, with the one before it and the one after: it keeps
/// the focus out of view, and the next Tab goes on from it.
pub(super) fn windowed<'a, T: Clone>(
    items: &[T],
    (shape, lines): (Shape, rail::GridRows),
    span: Span,
    held: Option<usize>,
    block: impl Fn(&[T], Option<Built>) -> Element<'a, AppMessage>,
) -> Element<'a, AppMessage> {
    let built = lines.within(items.len(), span.from, span.to);
    let held = held
        .filter(|&at| at < items.len())
        .map(|at| at.saturating_sub(1)..(at + 2).min(items.len()));
    let place = |first: usize, apart| Built {
        first,
        count: items.len(),
        shape,
        apart,
    };
    match held {
        // Away from the rows near the view: a run of its own.
        Some(held) if held.end < built.start => {
            let rows = [&items[held.clone()], &items[built.clone()]].concat();
            let apart = Some((held.len(), built.start));
            block(&rows, Some(place(held.start, apart)))
        }
        Some(held) if held.start > built.end => {
            let rows = [&items[built.clone()], &items[held.clone()]].concat();
            let apart = Some((built.len(), held.start));
            block(&rows, Some(place(built.start, apart)))
        }
        Some(held) => {
            let all = built.start.min(held.start)..built.end.max(held.end);
            block(&items[all.clone()], Some(place(all.start, None)))
        }
        None => block(&items[built.clone()], Some(place(built.start, None))),
    }
}

/// How wide the list's scroll area is: as measured, or before any list
/// was, the content pane's width.
pub(super) fn list_width(app: &App) -> f32 {
    match app.library.list_width {
        width if width > 0.0 => width,
        _ => crate::screens::shell::content_width(app, 0.0),
    }
}

/// A long list of one type in sections, which follow the sort
/// (`browse::row_sections`), with the section rail and the room the list
/// leaves for it at its right. The text and list views get a header per
/// section; the grid has the rail alone, its cards in one block.
fn sectioned<'a>(
    app: &'a App,
    listing: &Listing<'a>,
    view: View,
    tokens: &Tokens,
) -> Option<(Element<'a, AppMessage>, f32)> {
    let state = &app.library;
    let media = state.single()?;
    let sort = state.current_sort();
    let list = Sectioned {
        sections: browse::row_sections(sort, &listing.rows, state.rail_fits()),
        alphabet: sort == Sort::TitleAz,
        // The long-list rule and the count lines count entries, not rows.
        entries: listing.shown.len(),
        cell: card_cell(media),
        square: ui::cover::is_square(media),
        still: None,
        held: held_among(state, &listing.rows),
    };
    let entries = |rows: &[Row<'a>]| {
        rows.iter()
            .map(|row| match row {
                Row::Entry(_) => 1,
                Row::Series(group) => group.parts.len(),
            })
            .sum()
    };
    let (children, on_rail, room) = list.view(app, view, tokens, entries, |rows, built| {
        block(app, rows, view, tokens, built)
    });
    Some((scrolling(children, None, Some(on_rail?), room), room))
}

/// The cells of a fluid grid: at most `max_width` wide, `spacing` apart
/// and `ratio` (width over height) in shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Cell {
    pub max_width: f32,
    pub spacing: f32,
    pub ratio: f32,
}

/// The cells of the grid of a type's entries (`block`).
pub(super) fn card_cell(media: MediaType) -> Cell {
    square_or_poster(ui::cover::is_square(media))
}

/// The cells of a grid of albums, with their `square` covers, or of
/// posters.
fn square_or_poster(square: bool) -> Cell {
    let height = if square {
        ALBUM_CARD_HEIGHT
    } else {
        CARD_HEIGHT
    };
    Cell {
        max_width: CARD_MAX_WIDTH,
        spacing: CARD_SPACING,
        ratio: CARD_WIDTH / height,
    }
}

/// A list of one kind of thing (rows, artists, songs) in the sections of
/// its sort, as every list of one type shows them.
pub(super) struct Sectioned<T> {
    pub sections: Vec<browse::ListSection<T>>,
    /// The rail lists "#" and A to Z: the orders by title and by artist.
    pub alphabet: bool,
    /// How many entries the list holds, for the long-list rule in the
    /// text and list views.
    pub entries: usize,
    /// The grid's cells, to find the rows its sections start in.
    pub cell: Cell,
    /// The list and text views' rows are those of albums and songs, with
    /// a square cover. Only the rows or cells in view and a screen either
    /// side are built (`Span`), in every view: they are of one shape
    /// (`Sectioned::shape`), so any of them is found without being laid
    /// out (`span_in`).
    pub square: bool,
    /// The list is a still copy that slides past beside the one on show
    /// (Music's tabs), scrolled to this offset: its rows are built there.
    pub still: Option<f32>,
    /// The item that has the keyboard focus, by its place in the list:
    /// it is built wherever the list is scrolled (`windowed`).
    pub held: Option<usize>,
}

impl<T: Clone> Sectioned<T> {
    /// Whether the list is long (three screens) and has two sections or
    /// more: it gets the rail, and in the text and list views a header
    /// per section.
    fn long(&self, state: &super::State, view: View) -> bool {
        self.sections.len() >= 2
            && if view == View::Grid {
                let room = self.on_rail(state).room();
                let rows = grid_rows(state.list_width, room, self.cell);
                let cards = self.sections.iter().map(|s| s.items.len()).sum();
                state.is_tall(rows.height(cards))
            } else {
                state.is_long(self.entries, view)
            }
    }

    /// What the list is made of in `view`.
    fn shape(&self, view: View) -> Shape {
        match view {
            View::Grid => Shape::Cells(self.cell),
            _ => Shape::of(view, self.square),
        }
    }

    fn on_rail(&self, state: &super::State) -> rail::Sections {
        let names = self.sections.iter().map(|s| s.label.clone()).collect();
        rail::Sections::fitted(names, self.alphabet, state.rail_fits())
    }

    /// The list's blocks of rows or cards, each with the height of the
    /// header over it: a long list's sections in the list and text views,
    /// else all of it.
    /// Where the first item `is` holds for is in the list, built or not,
    /// and where the list is scrolled (`row_span`).
    pub(super) fn span_of(
        self,
        app: &App,
        view: View,
        is: impl Fn(&T) -> bool,
    ) -> Option<((f32, f32), (f32, f32))> {
        let state = &app.library;
        let room = if self.long(state, view) {
            self.on_rail(state).room()
        } else {
            SIDE
        };
        let lines = self.shape(view).lines(list_width(app) - SIDE - room);
        let mut top = TOP;
        let mut found = None;
        for (header, items) in self.blocks(state, view) {
            top += header;
            if found.is_none()
                && let Some(index) = items.iter().position(&is)
            {
                let from = top + lines.top(index);
                found = Some((from, from + lines.cell));
            }
            top += lines.height(items.len());
        }
        Some((found?, scrolled(app, top + SIDE, None)))
    }

    fn blocks(self, state: &super::State, view: View) -> Vec<(f32, Vec<T>)> {
        if view != View::Grid && self.long(state, view) {
            let headed = |section: browse::ListSection<T>| (SECTION_HEADER, section.items);
            self.sections.into_iter().map(headed).collect()
        } else {
            let items = self.sections.into_iter().flat_map(|s| s.items).collect();
            vec![(0.0, items)]
        }
    }

    /// The list's children, its section rail if it has one, and the room
    /// it leaves at its right. Once the list is long (three screens) and
    /// has two sections or more it gets the rail, and in the text and
    /// list views a header per section with the rail's label and
    /// `count`; else it is one `block`.
    pub fn view<'a>(
        self,
        app: &'a App,
        view: View,
        tokens: &Tokens,
        count: impl Fn(&[T]) -> usize,
        block: impl Fn(&[T], Option<Built>) -> Element<'a, AppMessage>,
    ) -> (
        Vec<Element<'a, AppMessage>>,
        Option<Element<'a, AppMessage>>,
        f32,
    ) {
        let state = &app.library;
        let long = self.long(state, view);
        let on_rail = self.on_rail(state);
        let room = on_rail.room();
        let shape = self.shape(view);
        let Sectioned {
            sections,
            cell,
            still,
            held,
            ..
        } = self;
        if !long || view == View::Grid {
            let items: Vec<T> = sections.iter().flat_map(|s| s.items.clone()).collect();
            let on_rail = long.then(|| {
                let counts: Vec<usize> = sections.iter().map(|s| s.items.len()).collect();
                let rows = grid_rows(state.list_width, room, cell);
                on_rail.in_grid(state, &counts, rows).view(state, tokens)
            });
            let room = if long { room } else { SIDE };
            // The rows to build, by where the list is scrolled.
            let lines = shape.lines(list_width(app) - SIDE - room);
            let content = TOP + lines.height(items.len()) + SIDE;
            let span = Span::shown(app, content, still, lines.pitch).seen_from(TOP);
            let list = windowed(&items, (shape, lines), span, held, &block);
            return (vec![list], on_rail, room);
        }
        let lines = shape.lines(0.0);
        let rows = sections.iter().map(|s| lines.height(s.items.len()));
        let headers = sections.len() as f32 * SECTION_HEADER;
        let content = TOP + headers + rows.sum::<f32>() + SIDE;
        let span = Span::shown(app, content, still, lines.pitch);
        let mut top = TOP;
        let mut before = 0;
        let children = sections
            .iter()
            .map(|section| {
                let header = section_header(&section.label, count(&section.items), tokens);
                top += SECTION_HEADER;
                let held = held.and_then(|at| at.checked_sub(before));
                let span = span.seen_from(top);
                let rows = windowed(&section.items, (shape, lines), span, held, &block);
                top += lines.height(section.items.len());
                before += section.items.len();
                column![header, rows].into()
            })
            .collect();
        let on_rail = on_rail.in_list(state).view(state, tokens);
        (children, Some(on_rail), room)
    }
}

/// The rows of a grid of `cell`s in a list `list_width` wide that leaves
/// `room` at its right.
fn grid_rows(list_width: f32, room: f32, cell: Cell) -> rail::GridRows {
    rail::GridRows::new(
        list_width - SIDE - room,
        cell.max_width,
        cell.spacing,
        cell.ratio,
    )
}

/// One type in one block, or All and several types grouped by type, in
/// type order, each in the current sort; and the room the list leaves at
/// its right, which is the type rail's when there are several groups.
fn grouped<'a>(
    app: &'a App,
    listing: &Listing<'a>,
    view: View,
    tokens: &Tokens,
) -> (Element<'a, AppMessage>, f32) {
    let state = &app.library;
    let groups = type_groups(state, listing);
    // The rows to build, by where the list is scrolled.
    let room = grouped_room(groups.len());
    let width = list_width(app) - SIDE - room;
    let shape_of = |rows: &[Row<'a>]| {
        let shape = Shape::of(view, is_square(rows));
        (shape, shape.lines(width))
    };
    let header_of = |media: &Option<MediaType>| media.map_or(0.0, |_| GROUP_HEADER);
    let heights = groups
        .iter()
        .map(|(media, rows)| header_of(media) + shape_of(rows).1.height(rows.len()));
    let span = Span::shown(app, TOP + heights.sum::<f32>() + SIDE, None, 0.0);
    let mut top = TOP;
    let children: Vec<Element<'a, AppMessage>> = groups
        .iter()
        .map(|(media, rows)| {
            let mut group = Column::new();
            if let Some(media) = media {
                group = group.push(group_header(*media, rows.len(), tokens));
            }
            top += header_of(media);
            let build = |rows: &[Row<'a>], built| block(app, rows, view, tokens, built);
            let shape = shape_of(rows);
            let held = held_among(state, rows);
            let shown = windowed(rows, shape, span.seen_from(top), held, build);
            top += shape.1.height(rows.len());
            group.push(shown).into()
        })
        .collect();
    // The type-colored rail replaces the scrollbar, and the cards stop
    // where it starts.
    if groups.len() < 2 {
        return (scrolling(children, None, None, room), room);
    }
    let counted: Vec<(Option<MediaType>, Vec<&Entry>)> = groups
        .iter()
        .map(|(media, rows)| (*media, rows.iter().map(Row::lead).collect()))
        .collect();
    let pinned = pinned_header(state, &counted, tokens);
    let rail = rail(state, &counted, tokens);
    (scrolling(children, pinned, Some(rail), room), room)
}

/// The room a list of `groups` type groups leaves at its right: the type
/// rail's once there are two.
fn grouped_room(groups: usize) -> f32 {
    if groups < 2 {
        SIDE
    } else {
        ui::type_rail::WIDTH
    }
}

/// Which of `rows` has the keyboard focus, if one has.
fn held_among(state: &super::State, rows: &[Row<'_>]) -> Option<usize> {
    let id = state.focused_row.as_deref()?;
    rows.iter().position(|row| row.lead().id == id)
}

/// A block is one type: albums get square covers.
fn is_square(rows: &[Row<'_>]) -> bool {
    rows.first()
        .is_some_and(|row| ui::cover::is_square(row.lead().media))
}

/// The rows of `grouped`'s groups: one type's in one group with no
/// header, All's and several types' by type, in type order.
fn type_groups<'a>(
    state: &super::State,
    listing: &Listing<'a>,
) -> Vec<(Option<MediaType>, Vec<Row<'a>>)> {
    match state.single() {
        Some(_) => vec![(None, listing.rows.clone())],
        None => MediaType::ALL
            .into_iter()
            .map(|media| {
                let rows = listing
                    .rows
                    .iter()
                    .filter(|row| row.lead().media == media)
                    .cloned()
                    .collect();
                (Some(media), rows)
            })
            .filter(|(_, rows): &(_, Vec<Row<'a>>)| !rows.is_empty())
            .collect(),
    }
}

/// Where the row or card of entry `id` is in the list, built or not: its
/// top and its bottom from the top of the scroll area's content, then
/// how far the list is scrolled and how tall its view is. `None` for an
/// entry the list has no row for, and where every row is built and found
/// in the window (`reveal::Reveal`): an artist's page.
pub(super) fn row_span(app: &App, id: &str) -> Option<((f32, f32), (f32, f32))> {
    let state = &app.library;
    let view = state.view_mode();
    if state.soon {
        return super::soon::row_span(app, id);
    }
    let listing = super::listed(app, state);
    if let Some(media) = state.single() {
        if media == MediaType::Music {
            return super::music::entry_span(app, &listing, id);
        }
        let list = Sectioned {
            sections: browse::row_sections(state.current_sort(), &listing.rows, state.rail_fits()),
            alphabet: state.current_sort() == Sort::TitleAz,
            entries: listing.shown.len(),
            cell: card_cell(media),
            square: ui::cover::is_square(media),
            still: None,
            held: None,
        };
        return list.span_of(app, view, |row| row.lead().id == id);
    }
    let groups = type_groups(state, &listing);
    let width = list_width(app) - SIDE - grouped_room(groups.len());
    let mut top = TOP;
    let mut found = None;
    for (media, rows) in &groups {
        top += media.map_or(0.0, |_| GROUP_HEADER);
        let lines = Shape::of(view, is_square(rows)).lines(width);
        if found.is_none()
            && let Some(index) = rows.iter().position(|row| row.lead().id == id)
        {
            let from = top + lines.top(index);
            found = Some((from, from + lines.cell));
        }
        top += lines.height(rows.len());
    }
    Some((found?, scrolled(app, top + SIDE, None)))
}

/// A scrolling list of `children`, measured by `Groups` for the rails and
/// the pinned header, with the `pinned` header and the `rail` laid over
/// it and `right` px kept free at its right. The scrollbar gives way to a
/// rail when there is one.
///
/// The two layers are there whether or not they hold anything: a pinned
/// header comes and goes as the list scrolls, and the rail must keep its
/// place in the tree through that, or it forgets the button it is being
/// dragged by.
pub(super) fn scrolling<'a>(
    children: impl IntoIterator<Item = Element<'a, AppMessage>>,
    pinned: Option<Element<'a, AppMessage>>,
    rail: Option<Element<'a, AppMessage>>,
    right: f32,
) -> Element<'a, AppMessage> {
    let list = ui::Groups::new(children, |measure| msg(Message::GroupsMeasured(measure)));
    let scrollbar = if rail.is_none() {
        ui::scrollbar()
    } else {
        scrollable::Scrollbar::hidden()
    };
    let scroll = ui::scroll(container(list).padding(Padding::new(SIDE).top(TOP).right(right)))
        .direction(scrollable::Direction::Vertical(scrollbar))
        .id(super::LIST_ID)
        .on_scroll(|viewport| {
            msg(Message::Scrolled(super::Scroll {
                offset: viewport.absolute_offset().y,
                viewport: viewport.bounds().height,
                content: viewport.content_bounds().height,
            }))
        })
        .height(Fill);
    stack![
        scroll,
        pinned.unwrap_or_else(|| space().into()),
        rail.unwrap_or_else(|| space().into())
    ]
    .into()
}

/// A long-list section's heading: the rail's label (a letter, a year, a
/// rating, a month, a count) in the gray of the caps headers, as the rail
/// writes it ("Nov 26", "2010s"), and the count.
pub(super) fn section_header<'a>(
    label: &str,
    count: usize,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    container(
        row![
            text(label.to_owned())
                .size(theme::size::SECTION)
                .font(font::BOLD)
                .color(tokens.sub),
            ui::figure(count.to_string(), 12.0, tokens.sub),
        ]
        .spacing(8)
        .align_y(iced::Center),
    )
    .padding(Padding::new(0.0).top(14).bottom(8))
    .into()
}

/// A type group's heading: a bar in the type's color, the type large (in
/// its color on the dark themes, plain text on Light), and the count.
fn group_header<'a>(media: MediaType, count: usize, tokens: &Tokens) -> Element<'a, AppMessage> {
    let (bar, color) = (tokens.type_color(media), tokens.type_text(media));
    bar_header(media.label(), bar, color, count, tokens)
}

/// A large group heading: a 4 px bar in `bar`, the label at 24 px
/// extrabold in `color`, and the count. The type groups of a grouped
/// list, and the Coming soon page's months (the bar in the accent, the
/// label in the text color).
pub(super) fn bar_header<'a>(
    label: &str,
    bar: iced::Color,
    color: iced::Color,
    count: usize,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    container(
        row![
            container(space())
                .width(4)
                .height(22)
                .style(move |_| container::Style::default()
                    .background(bar)
                    .border(Border::default().rounded(2))),
            text(label.to_owned())
                .size(theme::size::GROUP)
                .font(font::EXTRABOLD)
                .line_height(1.0)
                .color(color),
            ui::figure(count.to_string(), 13.0, tokens.sub),
        ]
        .spacing(10)
        .align_y(iced::Center),
    )
    .padding(Padding::new(0.0).top(18).bottom(12))
    .into()
}

/// The group being scrolled through, by its top.
pub(super) fn current_group(state: &super::State) -> Option<usize> {
    let offset = state.scroll.offset;
    state
        .group_tops
        .iter()
        .rposition(|&top| top <= offset + 6.0)
}

/// The current group's header, pinned to the top once its own header has
/// scrolled away, with a soft shadow under it. Its background hides
/// what scrolls under it, on Glass too.
fn pinned_header<'a>(
    state: &super::State,
    groups: &[(Option<MediaType>, Vec<&Entry>)],
    tokens: &Tokens,
) -> Option<Element<'a, AppMessage>> {
    let index = current_group(state)?;
    if state.scroll.offset <= state.group_tops[index] + 0.5 {
        return None;
    }
    let (media, entries) = groups.get(index)?;
    let header = group_header((*media)?, entries.len(), tokens);
    Some(pinned_bar(header, tokens))
}

/// `header` pinned at the top of the list, over what scrolls under it,
/// with a soft shadow; the type groups' and the Coming soon page's months.
pub(super) fn pinned_bar<'a>(
    header: Element<'a, AppMessage>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let (background, shadow) = (tokens.pinned, tokens.shadow);
    let bar = container(header)
        .width(Fill)
        .padding([0, 24])
        .style(move |_| container::Style {
            background: Some(Background::Color(background)),
            shadow: Shadow {
                color: shadow.scale_alpha(0.6),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 8.0,
            },
            ..container::Style::default()
        });
    column![bar, space::vertical()].into()
}

/// The type-colored scrollbar (`ui::TypeRail`): one segment per group,
/// as tall as the group is in the list by the measured tops (by count
/// until the list is measured), and an outlined thumb that is dragged
/// like any scrollbar's.
fn rail<'a>(
    state: &super::State,
    groups: &[(Option<MediaType>, Vec<&Entry>)],
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let colors: Vec<iced::Color> = groups
        .iter()
        .map(|(media, _)| media.map_or(tokens.sub, |m| tokens.type_color(m)))
        .collect();
    let counts: Vec<usize> = groups.iter().map(|(_, entries)| entries.len()).collect();
    let track = rail_track(state, &colors, &counts);
    let rail = ui::TypeRail::new(track, tokens.rail_thumb, |offset| {
        msg(Message::ScrollList(offset))
    });
    container(rail)
        .width(Fill)
        .height(Fill)
        .align_right(Fill)
        .padding(Padding::new(0.0).top(44).bottom(10))
        .into()
}

/// The type rail's track: each group from its measured top to the next,
/// in the scroll area's px, the list's padding above and below its groups
/// going to the first and the last; before the list is measured, by
/// `counts`.
fn rail_track(
    state: &super::State,
    colors: &[iced::Color],
    counts: &[usize],
) -> ui::type_rail::Track {
    let scroll = state.scroll;
    if state.group_tops.len() == colors.len() && state.groups_height > 0.0 {
        let content = if scroll.content > 0.0 {
            scroll.content
        } else {
            state.groups_height + TOP + SIDE
        };
        let starts: Vec<f32> = state.group_tops.iter().map(|top| top + TOP).collect();
        let segments = colors
            .iter()
            .enumerate()
            .map(|(index, &color)| {
                let start = if index == 0 { 0.0 } else { starts[index] };
                let end = starts.get(index + 1).copied().unwrap_or(content);
                (color, start, end)
            })
            .collect();
        ui::type_rail::Track {
            segments,
            content,
            offset: scroll.offset,
            viewport: scroll.viewport.max(state.viewport),
        }
    } else {
        let mut at = 0.0;
        let segments = colors
            .iter()
            .zip(counts)
            .map(|(&color, &count)| {
                let start = at;
                at += count.max(1) as f32;
                (color, start, at)
            })
            .collect();
        ui::type_rail::Track {
            segments,
            content: at,
            ..ui::type_rail::Track::default()
        }
    }
}

/// `block` for plain entries (the music lists).
pub(super) fn block_entries<'a>(
    app: &'a App,
    entries: &[&'a Entry],
    view: View,
    tokens: &Tokens,
    built: Option<Built>,
) -> Element<'a, AppMessage> {
    let rows: Vec<Row<'a>> = entries.iter().map(|&e| Row::Entry(e)).collect();
    block(app, &rows, view, tokens, built)
}

/// The rows or cards of one block of the list. In the list and text
/// views `rows` may be some of the block's only, `built` saying which
/// (`windowed`); with `None` they are all of it.
pub(super) fn block<'a>(
    app: &'a App,
    rows: &[Row<'a>],
    view: View,
    tokens: &Tokens,
    built: Option<Built>,
) -> Element<'a, AppMessage> {
    // Each row is found by its entry's id, so opening or closing the
    // details pane can keep it in view (`reveal`).
    let looks = rows.iter().map(|row| {
        let (look, on_press) = look(app, row, view, tokens);
        let target = match row {
            Row::Entry(entry) => menu::Target::Entry(entry.id.clone()),
            Row::Series(group) => menu::Target::Series {
                media: group.media,
                name: group.name.clone(),
            },
        };
        ((row_id(&row.lead().id), target), look, on_press)
    });
    // A right-click on the row or card opens its menu, and the list is
    // told when the keyboard focus comes to it or leaves it.
    let found = |(id, target): (String, menu::Target), row: Element<'a, AppMessage>| {
        let entry = id.strip_prefix(ROW_ID).unwrap_or(&id).to_owned();
        container(watched(app, entry, menu::area(target, row)))
            .id(id)
            .into()
    };
    // A block is one type: albums get square cells.
    let square = is_square(rows);
    // The rows and cards of a list come and go as it scrolls: each keeps
    // what it holds by its entry (`ui::Rows`).
    let in_rows = |rows| in_rows(rows, built, Shape::of(view, square));
    match view {
        View::Grid => {
            let cards = looks.map(|(id, look, on_press)| {
                let key = row_key(&id.0);
                (key, found(id, ui::entry_card(look, tokens, on_press)))
            });
            in_rows(cards.collect())
        }
        View::List => {
            let rows = looks.map(|(id, look, on_press)| {
                let key = row_key(&id.0);
                (key, found(id, ui::entry_list_row(look, tokens, on_press)))
            });
            in_rows(rows.collect())
        }
        View::Text => {
            let rows = looks.map(|(id, look, on_press)| {
                let row = column![
                    ui::entry_table_row(look, tokens, on_press),
                    ui::rule(tokens.line.scale_alpha(0.5)),
                ];
                (row_key(&id.0), found(id, row.into()))
            });
            in_rows(rows.collect())
        }
    }
}

/// `rows` as the rows or cells of a block, each with its key: the ones
/// `built` says, or with `None` all of the block, which is of `shape`.
pub(super) fn in_rows<'a>(
    rows: Vec<(u64, Element<'a, AppMessage>)>,
    built: Option<Built>,
    shape: Shape,
) -> Element<'a, AppMessage> {
    let Built {
        first,
        count,
        shape,
        apart,
    } = built.unwrap_or(Built {
        first: 0,
        count: rows.len(),
        shape,
        apart: None,
    });
    let rows = match shape {
        Shape::Rows(size) => ui::Rows::new(count, size.height, size.gap, first, rows),
        Shape::Cells(cell) => {
            let cells = (cell.max_width, cell.spacing, cell.ratio);
            ui::Rows::cells(count, cells, first, rows)
        }
    };
    match apart {
        Some((child, row)) => rows.apart(child, row).into(),
        None => rows.into(),
    }
}

/// `row`, telling the list when the keyboard focus comes to it or leaves
/// it: `key` names it (an entry's id, or what Music makes for an artist
/// or a song), and the list keeps the row built while it has the focus.
pub(super) fn watched<'a>(
    app: &App,
    key: String,
    row: impl Into<Element<'a, AppMessage>>,
) -> Element<'a, AppMessage> {
    let expected = app.library.focused_row.as_deref() == Some(key.as_str());
    ui::focus::Watched::new(row, expected, move |on| {
        msg(Message::RowFocus(key.clone(), on))
    })
    .into()
}

/// A row's key among the rows built, from its widget id.
pub(super) fn row_key(id: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}

/// The widget id of an entry's row or card in the list.
pub(super) fn row_id(entry: &str) -> String {
    format!("{ROW_ID}{entry}")
}

/// What a row's widget id starts with, before its entry's id.
const ROW_ID: &str = "library-row:";

/// What the views show of a row, and what a click does: an entry is
/// selected; a series opens in the details pane. A show's creator gets its season
/// count, and its year is the years it ran.
fn look<'a>(app: &'a App, row: &Row<'a>, view: View, tokens: &Tokens) -> (EntryLook, AppMessage) {
    let state = &app.library;
    let selected = state.selected.as_deref();
    let today = app.today;
    match row {
        Row::Entry(entry) => {
            let is_selected = selected == Some(entry.id.as_str());
            let tags: Vec<String> = entry.tags.iter().map(|t| format!("#{t}")).collect();
            let seasons = entry.season_list().len();
            let creator = entry.creator.as_deref().unwrap_or("");
            let creator_note = if seasons > 1 {
                format!(" · {}", entry.season_count_label())
            } else {
                String::new()
            };
            let creator = format!("{creator}{creator_note}");
            let years = entry.years(today).unwrap_or_default();
            let released = if seasons > 0 {
                years.clone()
            } else {
                entry.released.map(|r| r.to_string()).unwrap_or_default()
            };
            let look = EntryLook {
                title: entry.title.clone(),
                creator,
                creator_note,
                year: years,
                released,
                type_color: tokens.type_color(entry.media),
                cover: theme::cover_color(&entry.id),
                image: app.artwork.cover(entry),
                status: entry.status,
                status_label: browse::status_label(Some(entry.media), entry.status).to_owned(),
                rating: entry.rating.map_or("—".into(), |r| format!("{r}/10")),
                tags: tags.join("  "),
                selected: is_selected,
                menu: state.menu_on_entry(&entry.id),
                dimmed: view == View::Grid && state.pane_open() && !is_selected,
                stack: None,
                new_season: entry.has_new_season(today),
                square: ui::cover::is_square(entry.media),
            };
            (look, msg(Message::Select(entry.id.clone())))
        }
        Row::Series(group) => {
            // Its row stays marked while the series is in the pane, or a
            // part picked from it.
            let shows = |media: MediaType, name: &str| {
                media == group.media && crate::model::Series::same(name, &group.name)
            };
            let series_on = state.open_series().is_some_and(|s| shows(s.media, &s.name))
                || state.back_series().is_some_and(|b| shows(b.media, &b.name));
            let look = EntryLook {
                title: group.title(),
                creator: group.subtitle(),
                creator_note: String::new(),
                year: group.year_span().unwrap_or_default(),
                released: group.year_span().unwrap_or_default(),
                type_color: tokens.type_color(group.media),
                cover: theme::cover_color(&group.cover_entry().id),
                image: app.artwork.cover(group.cover_entry()),
                status: if group.all_done() {
                    crate::model::EntryStatus::Done
                } else {
                    crate::model::EntryStatus::Want
                },
                status_label: group.done_label(),
                rating: String::new(),
                tags: String::new(),
                selected: series_on,
                menu: state.menu_on_series(group.media, &group.name),
                dimmed: view == View::Grid && state.pane_open() && !series_on,
                stack: Some(group.parts.len()),
                new_season: false,
                square: ui::cover::is_square(group.media),
            };
            let open = super::OpenSeries {
                media: group.media,
                name: group.name.clone(),
                highlight: None,
            };
            (look, msg(Message::OpenSeries(open)))
        }
    }
}

/// A search with no results.
pub(super) fn no_results<'a>(query: &str, tokens: &Tokens) -> Element<'a, AppMessage> {
    ui::empty_state(
        Icon::Search,
        format!("No results for \"{query}\""),
        "Check the spelling, or add it to your library as a new entry.".into(),
        Some(("Clear search", msg(Message::Search(String::new())))),
        tokens,
    )
}

/// Nothing to show: an empty type, a search with no results, filters that
/// match nothing, or a status nothing has yet.
fn empty_state<'a>(
    app: &'a App,
    listing: &Listing<'a>,
    tokens: &Tokens,
) -> Option<Element<'a, AppMessage>> {
    if !listing.shown.is_empty() {
        return None;
    }
    let state = &app.library;
    let query = state.query.trim();
    let (which, title, body, action) = if listing.in_type == 0 {
        match state.single() {
            Some(media) => (
                Icon::Document,
                format!("No {} yet", media.label().to_lowercase()),
                format!("{} you add will show up here.", media.label()),
                Some(("Add", msg(Message::Add))),
            ),
            None if !state.types.is_empty() => (
                Icon::Document,
                format!(
                    "No {} yet",
                    state.title().to_lowercase().replace(" + ", " or ")
                ),
                "Entries you add will show up here.".into(),
                Some(("Add", msg(Message::Add))),
            ),
            None => (
                Icon::Document,
                "Your library is empty".into(),
                "Entries you add will show up here.".into(),
                Some(("Add", msg(Message::Add))),
            ),
        }
    } else if !query.is_empty() {
        return Some(no_results(query, tokens));
    } else if state.filter_count() == 0 && listing.base.is_empty() {
        // Only seasonal-only entries in this type.
        (
            Icon::Filter,
            "Nothing to show".into(),
            "Everything here is seasonal-only. Turn on \"Show seasonal-only entries\" in Filter to see it.".into(),
            None,
        )
    } else if state.filter_count() == 0 {
        let status = state
            .status
            .map_or("", |s| browse::status_label(state.single(), s));
        (
            Icon::Filter,
            format!("Nothing marked {} yet", status.to_lowercase()),
            String::new(),
            None,
        )
    } else {
        (
            Icon::Filter,
            "Nothing matches these filters".into(),
            state.filter.no_matches_text(&state.types, state.status),
            Some(("Clear filters", msg(Message::ClearAll))),
        )
    };
    Some(ui::empty_state(which, title, body, action, tokens))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Date;
    use crate::screens::Screen;

    fn grouped_app() -> App {
        let mut app = App::new(Screen::Library);
        app.today = Date::parse("2026-10-19").unwrap();
        for message in [
            Message::ShowType(Some(MediaType::Movies)),
            Message::ToggleType(MediaType::Games),
        ] {
            let _ = app.update(msg(message));
        }
        app
    }

    #[test]
    fn the_grouped_list_reports_where_each_group_starts() {
        let app = grouped_app();
        let messages: Vec<_> = {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            // The list reports on the first event, as on the window's first
            // redraw.
            let redraw = iced::window::Event::RedrawRequested(std::time::Instant::now());
            let _ = ui.simulate([iced::Event::Window(redraw)]);
            ui.into_messages().collect()
        };
        let measure = messages.into_iter().find_map(|m| match m {
            AppMessage::Library(Message::GroupsMeasured(measure)) => Some(measure),
            _ => None,
        });
        let measure = measure.expect("the list measures its groups");
        assert_eq!(measure.tops.len(), 2);
        assert!(measure.tops[0] == 0.0 && measure.tops[1] > 0.0);
        assert!(measure.viewport > 0.0, "and how tall its visible part is");
    }

    #[test]
    fn the_type_rail_is_as_tall_as_each_group_is_in_the_list() {
        // Movies take 4000 px and music 2000, however many there are of
        // each: the line between them is where Music's header is.
        let mut app = grouped_app();
        app.library.group_tops = vec![0.0, 4000.0];
        app.library.groups_height = 6000.0;
        app.library.scroll = super::super::Scroll {
            offset: 4004.0,
            viewport: 800.0,
            content: 6028.0,
        };
        let colors = [iced::Color::WHITE, iced::Color::BLACK];
        let track = rail_track(&app.library, &colors, &[246, 578]);
        assert_eq!(track.segments[0].1..track.segments[0].2, 0.0..4004.0);
        assert_eq!(track.segments[1].1..track.segments[1].2, 4004.0..6028.0);
        assert_eq!(track.offset, 4004.0, "the thumb's top on the line");
        // Not measured yet: by count.
        app.library.group_tops.clear();
        let track = rail_track(&app.library, &colors, &[246, 578]);
        assert_eq!(track.segments[1].1, 246.0);
    }

    /// The pinned header comes and goes while the rail is dragged (at the
    /// list's top, and on the line between two groups): the rail must
    /// still follow the held button after it (reported 2026-11-22, when
    /// the header's layer leaving moved the rail in the tree and it
    /// forgot the button).
    #[test]
    fn the_type_rail_keeps_the_held_button_when_the_pinned_header_goes() {
        use iced::advanced::clipboard::Null;
        use iced::advanced::renderer::Headless;
        use iced::mouse;
        use iced_test::runtime::user_interface::{Cache, UserInterface};

        let mut renderer = iced_test::futures::futures::executor::block_on(
            <iced::Renderer as Headless>::new(iced::Font::default(), 14.into(), Some("tiny-skia")),
        )
        .expect("a headless renderer");
        let size = crate::app::WINDOW_SIZE;
        let mut app = grouped_app();
        app.library.group_tops = vec![0.0, 4000.0];
        app.library.groups_height = 6000.0;
        app.library.scroll = super::super::Scroll {
            offset: 1000.0,
            viewport: 800.0,
            content: 6028.0,
        };
        // One frame: the view built on the cache, the events with the
        // pointer at `position`, the offsets the rail asked for.
        let mut frame = |app: &App, cache: Cache, position: iced::Point, events: &[_]| {
            let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
            let mut messages = Vec::new();
            let cursor = mouse::Cursor::Available(position);
            let events: Vec<iced::Event> = events.iter().copied().map(iced::Event::Mouse).collect();
            let _ = ui.update(&events, cursor, &mut renderer, &mut Null, &mut messages);
            let asked: Vec<f32> = messages
                .into_iter()
                .filter_map(|message| match message {
                    AppMessage::Library(Message::ScrollList(offset)) => Some(offset),
                    _ => None,
                })
                .collect();
            (ui.into_cache(), asked)
        };
        let press = mouse::Event::ButtonPressed(mouse::Button::Left);
        let release = mouse::Event::ButtonReleased(mouse::Button::Left);
        // The rail is at the list's right edge, wherever that is: the
        // first press from the window's right that scrolls the list is
        // on it. Low on the rail, off the thumb, so the press itself asks.
        let y = size.height - 120.0;
        let mut cache = Cache::default();
        let mut held = None;
        let mut x = size.width - 2.0;
        while x > size.width / 2.0 {
            let position = iced::Point::new(x, y);
            let moved = mouse::Event::CursorMoved { position };
            let (next, asked) = frame(&app, cache, position, &[moved, press]);
            cache = next;
            if !asked.is_empty() {
                held = Some(position);
                break;
            }
            let (next, _) = frame(&app, cache, position, &[release]);
            cache = next;
            x -= 6.0;
        }
        let held = held.expect("a press on the rail scrolls the list");
        // The list is back at its top, where no header is pinned, and the
        // pointer has strayed far to the left of the rail.
        app.library.scroll.offset = 0.0;
        let position = iced::Point::new(held.x - 400.0, held.y - 200.0);
        let moved = mouse::Event::CursorMoved { position };
        let (_, asked) = frame(&app, cache, position, &[moved]);
        assert_eq!(asked.len(), 1, "the rail still follows the held button");
    }

    #[test]
    fn the_current_group_is_the_last_one_scrolled_to() {
        let mut app = grouped_app();
        app.library.group_tops = vec![0.0, 600.0, 1200.0];
        app.library.scroll.offset = 0.0;
        assert_eq!(current_group(&app.library), Some(0));
        app.library.scroll.offset = 597.0;
        assert_eq!(
            current_group(&app.library),
            Some(1),
            "a few px early, as the mockup"
        );
        app.library.scroll.offset = 1500.0;
        assert_eq!(current_group(&app.library), Some(2));
    }

    /// The movies in the grid in title order, long enough for the section
    /// rail, the list measured as on the window's first redraw.
    fn long_grid() -> App {
        let mut app = App::new(Screen::Library);
        app.today = Date::parse("2026-10-19").unwrap();
        app.library.force_long = true;
        for message in [
            Message::ShowType(Some(MediaType::Movies)),
            Message::SetView(View::Grid),
            Message::Sort(Sort::TitleAz),
        ] {
            let _ = app.update(msg(message));
        }
        let messages: Vec<_> = {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            let redraw = iced::window::Event::RedrawRequested(std::time::Instant::now());
            let _ = ui.simulate([iced::Event::Window(redraw)]);
            ui.into_messages().collect()
        };
        for message in messages {
            let _ = app.update(message);
        }
        app
    }

    /// What the list says of itself on the window's first redraw.
    fn measure(app: &App) -> ui::Measure {
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let redraw = iced::window::Event::RedrawRequested(std::time::Instant::now());
        let _ = ui.simulate([iced::Event::Window(redraw)]);
        ui.into_messages()
            .find_map(|message| match message {
                AppMessage::Library(Message::GroupsMeasured(measure)) => Some(measure),
                _ => None,
            })
            .expect("the list measures itself")
    }

    /// The app with its list measured, in a view `viewport` px tall.
    fn measured(mut app: App, viewport: f32) -> App {
        let measure = measure(&app);
        app.library.update(Message::GroupsMeasured(ui::Measure {
            viewport,
            ..measure
        }));
        app
    }

    /// The lead of every row of the list, in the list's order.
    fn row_order(app: &App) -> Vec<String> {
        match app.library.single() {
            // Music's Albums tab, in its own sort.
            Some(MediaType::Music) => app.library.display_order(app.repo.library(), app.today),
            Some(_) => {
                let listing = app.library.listing(app.repo.library(), app.today);
                listing.rows.iter().map(|r| r.lead().id.clone()).collect()
            }
            None => app.library.display_order(app.repo.library(), app.today),
        }
    }

    /// The rows the window has built, each as its place in the list's
    /// order with its top and bottom from the top of the list's content,
    /// checked to be where `row_span` says it is.
    fn built_rows(app: &App, what: &str) -> Vec<(usize, f32, f32)> {
        let order = row_order(app);
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let mut built = Vec::new();
        let mut origin = None;
        for (index, id) in order.iter().enumerate() {
            let ((top, bottom), _) = row_span(app, id).expect("a row for every entry");
            let Ok(found) = ui.find(iced::advanced::widget::Id::from(row_id(id))) else {
                continue;
            };
            let bounds = found.bounds();
            // The first row found says where the content starts.
            let origin = *origin.get_or_insert(bounds.y - top);
            assert!(
                (bounds.y - origin - top).abs() < 0.01,
                "{what}: row {index} is at {}, not {top}",
                bounds.y - origin
            );
            assert!(
                (bounds.height - (bottom - top)).abs() < 0.01,
                "{what}: row {index} is {} tall",
                bounds.height
            );
            built.push((index, top, bottom));
        }
        built
    }

    #[test]
    fn a_list_builds_the_rows_near_its_view_where_they_would_all_be() {
        let albums = super::super::MusicTab::Albums;
        let lists: [(&str, Vec<Message>); 7] = [
            (
                "Music's albums",
                vec![
                    Message::ShowType(Some(MediaType::Music)),
                    Message::MusicTab(albums),
                ],
            ),
            (
                "sections of albums",
                vec![
                    Message::ShowType(Some(MediaType::Music)),
                    Message::MusicTab(albums),
                    Message::Sort(Sort::TitleAz),
                ],
            ),
            (
                "sections",
                vec![
                    Message::ShowType(Some(MediaType::Movies)),
                    Message::Sort(Sort::TitleAz),
                ],
            ),
            ("one block", vec![Message::ShowType(Some(MediaType::Games))]),
            (
                "type groups",
                vec![
                    Message::ShowType(Some(MediaType::Movies)),
                    Message::ToggleType(MediaType::Games),
                ],
            ),
            (
                "albums among the groups",
                vec![
                    Message::ShowType(Some(MediaType::Movies)),
                    Message::ToggleType(MediaType::Music),
                    Message::ToggleType(MediaType::Books),
                ],
            ),
            (
                "a search over every type",
                vec![Message::ShowType(None), Message::Search("the".into())],
            ),
        ];
        for (name, show) in lists {
            for view in [View::List, View::Text, View::Grid] {
                let what = format!("{name}, {view:?}");
                let mut app = App::new(Screen::Library);
                app.today = Date::parse("2026-10-19").unwrap();
                // Sections on the short fixture, except where it is one block.
                app.library.force_long = name.starts_with("sections");
                for message in show.iter().cloned().chain([Message::SetView(view)]) {
                    let _ = app.update(msg(message));
                }
                let viewport = 300.0;
                let mut app = measured(app, viewport);
                let whole = app.library.groups_height;
                let count = row_order(&app).len();
                let mut seen = std::collections::BTreeSet::new();
                // Down the list a screen and a bit at a time, as a wheel
                // does, then from its end to its top and back in one go,
                // as a drag of the scrollbar does.
                let end = (whole + TOP + SIDE - viewport).max(0.0);
                let steps = (end / (1.3 * viewport)).ceil() as usize;
                let down = (0..steps).map(|step| step as f32 * 1.3 * viewport);
                for offset in down.chain([end, 0.0, end]) {
                    let content = whole + TOP + SIDE;
                    app.library.update(Message::Scrolled(super::super::Scroll {
                        offset,
                        viewport,
                        content,
                    }));
                    let built = built_rows(&app, &what);
                    // Every row that shows is built: none starts or ends
                    // in the view without being there, and the rows built
                    // follow one another.
                    let shows = |&&(_, top, bottom): &&(usize, f32, f32)| {
                        bottom > offset && top < offset + viewport
                    };
                    let shown: Vec<usize> = built.iter().filter(shows).map(|r| r.0).collect();
                    assert!(!shown.is_empty(), "{what}: nothing at {offset}");
                    assert!(
                        built.windows(2).all(|pair| pair[1].0 == pair[0].0 + 1),
                        "{what}: a row missing among those built at {offset}"
                    );
                    let (first, last) = (built[0], built[built.len() - 1]);
                    assert!(
                        first.0 == 0 || first.1 <= offset - viewport + 100.0,
                        "{what}: a screen above the view is built at {offset}"
                    );
                    assert!(
                        last.0 + 1 == count || last.2 >= offset + 2.0 * viewport - 100.0,
                        "{what}: a screen below the view is built at {offset}"
                    );
                    // And the list is as tall as with every row built.
                    assert_eq!(measure(&app).height, whole, "{what} at {offset}");
                    seen.extend(built.iter().map(|r| r.0));
                }
                assert_eq!(seen.len(), count, "{what}: every row is built somewhere");
            }
        }
    }

    /// Music's albums are rows of the same widget, every one built.
    #[test]
    fn the_albums_rows_are_as_tall_as_their_square_covers_make_them() {
        let mut app = App::new(Screen::Library);
        for message in [
            Message::ShowType(Some(MediaType::Music)),
            Message::MusicTab(super::super::MusicTab::Albums),
            Message::SetView(View::List),
        ] {
            let _ = app.update(msg(message));
        }
        let order = app.library.display_order(app.repo.library(), app.today);
        assert!(order.len() > 2, "the fixture's albums");
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let mut row = |index: usize| {
            ui.find(iced::advanced::widget::Id::from(row_id(&order[index])))
                .expect("every album's row is built")
                .bounds()
        };
        let lines = Shape::of(View::List, true).lines(0.0);
        let first = row(0);
        for index in 0..order.len() {
            let bounds = row(index);
            assert_eq!(bounds.height, lines.cell, "album {index}");
            assert_eq!(bounds.y - first.y, lines.top(index), "album {index}");
        }
    }

    #[test]
    fn a_scroll_while_the_tabs_slide_builds_a_screen_either_side_for_its_view() {
        let mut app = App::new(Screen::Library);
        app.speed = crate::animation::Speed::NORMAL;
        let _ = app.update(msg(Message::ShowType(Some(MediaType::Music))));
        let scroll = |offset| {
            msg(Message::Scrolled(crate::screens::library::Scroll {
                offset,
                viewport: 400.0,
                content: 10_000.0,
            }))
        };
        let _ = app.update(scroll(1000.0));
        let span = |app: &App, still| Span::shown(app, 10_000.0, still, 50.0);
        let at_rest = span(&app, None);
        assert_eq!((at_rest.from, at_rest.to), (600.0, 1800.0));
        app.library.tab_step = true;
        let next = crate::screens::library::MusicTab::ALL[(app.library.music_tab.index() + 1) % 3];
        let _ = app.update(msg(Message::MusicTab(next)));
        assert!(app.library.tab_slide.is_some(), "the tabs slide");
        let offset = app.library.scroll.offset;
        let sliding = span(&app, None);
        assert_eq!(sliding.from, offset - 50.0, "a row either side");
        // The wheel turns: the list on show has its screen either side
        // for the view after it, the copy sliding past stays narrow.
        let offset = offset + 520.0;
        let _ = app.update(scroll(offset));
        let scrolled = span(&app, None);
        assert_eq!(
            (scrolled.from, scrolled.to),
            (offset - 400.0, offset + 800.0)
        );
        let still = span(&app, Some(1000.0));
        assert_eq!((still.from, still.to), (950.0, 1450.0));
        // The slide's next frame is narrow again.
        let _ = app.update(AppMessage::Frame(std::time::Instant::now()));
        assert!(app.library.tab_slide.is_some(), "still sliding");
        let after = span(&app, None);
        assert_eq!((after.from, after.to), (offset - 50.0, offset + 450.0));
    }

    #[test]
    fn a_long_list_builds_no_more_rows_than_its_view_needs() {
        let mut app = App::new(Screen::Library);
        app.library.force_long = true;
        for message in [
            Message::ShowType(Some(MediaType::Movies)),
            Message::SetView(View::Text),
        ] {
            let _ = app.update(msg(message));
        }
        let mut app = measured(app, 40.0);
        app.library.update(Message::Scrolled(super::super::Scroll {
            offset: 200.0,
            viewport: 40.0,
            content: 600.0,
        }));
        let built = built_rows(&app, "movies");
        // 120 px of rows 43 px tall, and the ones cut at either end.
        assert!(built.len() <= 5, "{} rows built", built.len());
        let all = app
            .library
            .listing(app.repo.library(), app.today)
            .rows
            .len();
        assert!(all > 2 * built.len(), "the fixture has {all} movies");
    }

    #[test]
    fn the_arrow_keys_bring_a_row_not_built_into_view() {
        let mut app = App::new(Screen::Library);
        for message in [
            Message::ShowType(Some(MediaType::Movies)),
            Message::SetView(View::Text),
        ] {
            let _ = app.update(msg(message));
        }
        let mut app = measured(app, 200.0);
        let order = app.library.display_order(app.repo.library(), app.today);
        let last = order.last().expect("movies").clone();
        // The last movie is far below the rows built.
        assert!(
            !built_rows(&app, "at the top")
                .iter()
                .any(|r| r.0 + 1 == order.len())
        );
        app.library.selected = Some(order[order.len() - 2].clone());
        let _ = app.update(AppMessage::Key(crate::app::KeyPress::Down));
        assert_eq!(app.library.selected.as_ref(), Some(&last));
        // The list is sent there, and its rows are built there at once.
        let ((top, bottom), (offset, viewport)) = row_span(&app, &last).expect("its row");
        assert!(top >= offset && bottom <= offset + viewport, "in view");
        assert!(offset > 0.0);
        assert!(
            built_rows(&app, "after the key")
                .iter()
                .any(|r| r.0 + 1 == order.len())
        );
    }

    #[test]
    fn the_music_lists_measure_themselves_too() {
        let mut app = App::new(Screen::Library);
        let _ = app.update(msg(Message::ShowType(Some(MediaType::Music))));
        let messages: Vec<_> = {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            let redraw = iced::window::Event::RedrawRequested(std::time::Instant::now());
            let _ = ui.simulate([iced::Event::Window(redraw)]);
            ui.into_messages().collect()
        };
        for message in messages {
            let _ = app.update(message);
        }
        // Music may be the first list shown: without its own measure no
        // artist list would ever count as long.
        assert!(app.library.viewport > 0.0 && app.library.list_width > 0.0);
    }

    #[test]
    fn the_grids_rail_finds_the_rows_the_cards_are_in() {
        let app = long_grid();
        let listing = app.library.listing(app.repo.library(), app.today);
        let names = vec!["A".to_owned(), "Z".to_owned()];
        let room = rail::Sections::new(names, true).room();
        let rows = rail::GridRows::new(
            app.library.list_width - SIDE - room,
            CARD_MAX_WIDTH,
            CARD_SPACING,
            CARD_WIDTH / CARD_HEIGHT,
        );
        assert!(rows.columns > 1 && listing.rows.len() > rows.columns);
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let mut card = |index: usize| {
            let id = row_id(&listing.rows[index].lead().id);
            ui.find(iced::advanced::widget::Id::from(id))
                .expect("the card")
                .bounds()
        };
        let first = card(0);
        assert!((first.height - rows.cell).abs() < 0.01);
        for index in 0..listing.rows.len() {
            let top = card(index).y - first.y;
            assert!((top - rows.top(index)).abs() < 0.01, "card {index}");
        }
    }

    #[test]
    fn a_press_on_the_rail_jumps_and_holds_until_the_release() {
        use iced::mouse::{Button, Event as Mouse};

        let app = long_grid();
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let mut label = |text: &str| ui.find(text).expect("on the rail").bounds().center();
        let (d, p, b) = (label("D"), label("P"), label("B"));
        ui.point_at(d);
        let _ = ui.simulate([iced::Event::Mouse(Mouse::ButtonPressed(Button::Left))]);
        // Held, the pointer wanders off the rail: over B, which no movie
        // starts with, within D, and level with P.
        for position in [b, d, iced::Point::new(p.x - 300.0, p.y)] {
            ui.point_at(position);
            let _ = ui.simulate([iced::Event::Mouse(Mouse::CursorMoved { position })]);
        }
        let _ = ui.simulate([iced::Event::Mouse(Mouse::ButtonReleased(Button::Left))]);
        // Let go, the pointer over a label does nothing.
        ui.point_at(d);
        let _ = ui.simulate([iced::Event::Mouse(Mouse::CursorMoved { position: d })]);
        let sent: Vec<String> = ui
            .into_messages()
            .filter_map(|message| match message {
                AppMessage::Library(Message::JumpToSection {
                    label,
                    offset,
                    held,
                }) => Some(format!("{label} {held} {}", offset > 0.0)),
                AppMessage::Library(Message::RailReleased) => Some("released".into()),
                _ => None,
            })
            .collect();
        // D is in the first row, P in the second.
        assert_eq!(sent, ["D true false", "P true true", "released"]);
    }

    /// The heights of the texts reading `0` in the laid-out window.
    struct Texts(&'static str, Vec<f32>);

    impl iced::advanced::widget::Operation for Texts {
        fn traverse(
            &mut self,
            operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation),
        ) {
            operate(self);
        }

        fn text(
            &mut self,
            _id: Option<&iced::advanced::widget::Id>,
            bounds: iced::Rectangle,
            text: &str,
        ) {
            if text == self.0 {
                self.1.push(bounds.height);
            }
        }
    }

    #[test]
    fn the_bubble_names_the_section_while_the_button_is_held() {
        use iced::advanced::renderer::Headless;
        use iced_test::runtime::user_interface::{Cache, UserInterface};

        let mut renderer = iced_test::futures::futures::executor::block_on(
            <iced::Renderer as Headless>::new(iced::Font::default(), 14.into(), Some("tiny-skia")),
        )
        .expect("a headless renderer");
        let mut app = long_grid();
        let mut texts = |app: &App| {
            let size = crate::app::WINDOW_SIZE;
            let mut ui = UserInterface::build(app.view(), size, Cache::default(), &mut renderer);
            let mut texts = Texts("P", Vec::new());
            ui.operate(&renderer, &mut texts);
            texts.1
        };
        let jump = |held| {
            msg(Message::JumpToSection {
                label: "P".into(),
                offset: 0.0,
                held,
            })
        };
        // Enter on the label: the rail's own P, small.
        let _ = app.update(jump(false));
        let plain = texts(&app);
        assert!(matches!(plain[..], [label] if label < 20.0));
        // Held: the bubble's P as well, large.
        let _ = app.update(jump(true));
        let held = texts(&app);
        assert!(matches!(held[..], [label, bubble] if label < 20.0 && bubble >= 40.0));
        let _ = app.update(msg(Message::RailReleased));
        assert_eq!(texts(&app), plain, "gone at the release");
    }

    /// How far the list is scrolled, read off the laid-out window.
    struct ListOffset(Option<f32>);

    impl iced::advanced::widget::Operation for ListOffset {
        fn traverse(
            &mut self,
            operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation),
        ) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            id: Option<&iced::advanced::widget::Id>,
            _bounds: iced::Rectangle,
            _content_bounds: iced::Rectangle,
            translation: Vector,
            _state: &mut dyn iced::advanced::widget::operation::Scrollable,
        ) {
            if id == Some(&iced::advanced::widget::Id::new(super::super::LIST_ID)) {
                self.0 = Some(translation.y);
            }
        }
    }

    #[test]
    fn opening_and_closing_details_never_moves_the_list() {
        use iced::advanced::renderer::Headless;
        use iced::advanced::widget::operation::scrollable::{AbsoluteOffset, scroll_to};
        use iced_test::runtime::user_interface::{Cache, UserInterface};

        let mut renderer = iced_test::futures::futures::executor::block_on(
            <iced::Renderer as Headless>::new(iced::Font::default(), 14.into(), Some("tiny-skia")),
        )
        .expect("a headless renderer");
        let size = crate::app::WINDOW_SIZE;
        let views = [View::Grid, View::List, View::Text];
        for (view, pinned) in views.into_iter().flat_map(|v| [(v, true), (v, false)]) {
            let mut app = grouped_app();
            let _ = app.update(msg(Message::SetView(view)));
            if !pinned {
                let _ = app.update(msg(Message::TogglePanel));
            }
            let mut ui = UserInterface::build(app.view(), size, Cache::default(), &mut renderer);
            ui.operate(
                &renderer,
                &mut scroll_to(
                    super::super::LIST_ID.into(),
                    AbsoluteOffset {
                        x: None,
                        y: Some(300.0),
                    },
                ),
            );
            let mut cache = ui.into_cache();
            let id = app.library.listing(app.repo.library(), app.today).shown[3]
                .id
                .clone();
            // Open, then close by clicking the same entry again.
            for _ in 0..2 {
                let _ = app.update(msg(Message::Select(id.clone())));
                let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
                let mut offset = ListOffset(None);
                ui.operate(&renderer, &mut offset);
                assert_eq!(offset.0, Some(300.0), "{view:?}, pinned {pinned}");
                cache = ui.into_cache();
            }
        }
    }

    /// A Shift held when a dialog opens (Ctrl+Shift+click opens Edit) and
    /// released inside it: the list under the dialog must still hear the
    /// release, or its scrollable keeps a phantom Shift and the wheel
    /// scrolls sideways, which a vertical list drops (2026-11-07).
    #[test]
    fn a_shift_released_inside_a_dialog_still_lets_the_wheel_scroll() {
        use iced::advanced::clipboard::Null;
        use iced::advanced::renderer::Headless;
        use iced::keyboard::{self, Modifiers};
        use iced::mouse::{self, ScrollDelta};
        use iced_test::runtime::user_interface::{Cache, UserInterface};

        let mut renderer = iced_test::futures::futures::executor::block_on(
            <iced::Renderer as Headless>::new(iced::Font::default(), 14.into(), Some("tiny-skia")),
        )
        .expect("a headless renderer");
        let size = crate::app::WINDOW_SIZE;
        let mut app = long_grid();
        let id = app.library.listing(app.repo.library(), app.today).shown[0]
            .id
            .clone();
        let position = iced::Point::new(size.width / 2.0, size.height / 2.0);
        let cursor = mouse::Cursor::Available(position);
        let wheel = iced::Event::Mouse(mouse::Event::WheelScrolled {
            delta: ScrollDelta::Lines { x: 0.0, y: -1.0 },
        });
        let modifiers = |m| iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m));
        // One frame: the view built on the cache, the events, the list's
        // scroll offsets it reported.
        let mut frame = |app: &App, cache: Cache, events: &[iced::Event]| {
            let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
            let mut messages = Vec::new();
            let _ = ui.update(events, cursor, &mut renderer, &mut Null, &mut messages);
            let offsets: Vec<f32> = messages
                .into_iter()
                .filter_map(|message| match message {
                    AppMessage::Library(Message::Scrolled(scroll)) => Some(scroll.offset),
                    _ => None,
                })
                .collect();
            (ui.into_cache(), offsets)
        };
        let moved = iced::Event::Mouse(mouse::Event::CursorMoved { position });
        let (cache, offsets) = frame(&app, Cache::default(), &[moved, wheel.clone()]);
        let first = offsets[0];
        assert!(first > 0.0, "the wheel scrolls the list: {offsets:?}");
        let (cache, _) = frame(
            &app,
            cache,
            &[modifiers(Modifiers::CTRL | Modifiers::SHIFT)],
        );
        let _ = app.update(AppMessage::Entry(crate::screens::entry::Message::Edit(id)));
        assert!(app.dialog.is_some());
        let (cache, _) = frame(&app, cache, &[modifiers(Modifiers::empty())]);
        let _ = app.update(AppMessage::Entry(crate::screens::entry::Message::Close));
        assert!(app.dialog.is_none());
        let (_, offsets) = frame(&app, cache, &[wheel]);
        assert!(
            offsets.first().is_some_and(|&offset| offset > first),
            "the wheel still scrolls after the dialog: {offsets:?}"
        );
    }
}
