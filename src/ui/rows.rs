//! The rows of a long list, of which only some are built: `count` rows
//! of one height stand under one another, and the ones given are laid out
//! where they would be among all of them, from row `first` on. The
//! widget is as tall as every row together, so a scroll area scrolls it
//! as if they were all there. `Rows::cells` is the same for a grid: the
//! cells of iced's fluid grid, by its own arithmetic (`fluid`).
//!
//! A row keeps what it holds between two views (its texts as shaped, the
//! focus, a press) by its key, not by its place among the rows built:
//! the rows built change as the list scrolls, and iced's keyed column
//! only follows a row put in or taken out, not a run of rows moving on.

use std::collections::HashMap;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{self, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, overlay, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector, mouse};

/// How the rows stand: under one another, or as the cells of a grid.
#[derive(Debug, Clone)]
enum Place {
    Rows {
        height: f32,
        gap: f32,
    },
    Cells {
        max_width: f32,
        spacing: f32,
        ratio: f32,
    },
    /// Rows of several heights: each child's top, and how tall all the
    /// rows are together.
    Uneven {
        tops: Vec<f32>,
        height: f32,
    },
}

/// The columns of a fluid grid `width` px wide whose cells are at most
/// `max_width` wide and `spacing` apart, and how wide a cell is: iced's
/// own arithmetic (`grid(..).fluid(max_width).spacing(spacing)`).
pub fn fluid(width: f32, max_width: f32, spacing: f32) -> (usize, f32) {
    let columns = (((width + spacing) / (max_width + spacing)).ceil() as usize).max(1);
    let cell = (width - spacing * (columns - 1) as f32) / columns as f32;
    (columns, cell)
}

pub struct Rows<'a, Message, Theme, Renderer> {
    count: usize,
    place: Place,
    first: usize,
    /// A second run of rows after the first: from this child on, the
    /// children are the rows from this row on.
    apart: Option<(usize, usize)>,
    keys: Vec<u64>,
    children: Vec<Element<'a, Message, Theme, Renderer>>,
}

impl<'a, Message, Theme, Renderer> Rows<'a, Message, Theme, Renderer> {
    /// `count` rows `height` px tall with `gap` px between them, of which
    /// `rows` are built: the ones from row `first` on, each with its key.
    pub fn new(
        count: usize,
        height: f32,
        gap: f32,
        first: usize,
        rows: impl IntoIterator<Item = (u64, Element<'a, Message, Theme, Renderer>)>,
    ) -> Self {
        let (keys, children) = rows.into_iter().unzip();
        Rows {
            count,
            place: Place::Rows { height, gap },
            first,
            apart: None,
            keys,
            children,
        }
    }

    /// A fluid grid of `count` cells at most `max_width` wide, `spacing`
    /// apart and `ratio` (width over height) in shape, of which `cells`
    /// are built: the ones from cell `first` on, each with its key.
    pub fn cells(
        count: usize,
        (max_width, spacing, ratio): (f32, f32, f32),
        first: usize,
        cells: impl IntoIterator<Item = (u64, Element<'a, Message, Theme, Renderer>)>,
    ) -> Self {
        let (keys, children) = cells.into_iter().unzip();
        Rows {
            count,
            place: Place::Cells {
                max_width,
                spacing,
                ratio,
            },
            first,
            apart: None,
            keys,
            children,
        }
    }
}

impl<'a, Message, Theme, Renderer> Rows<'a, Message, Theme, Renderer> {
    /// Rows that are not all of one height, `height` px tall together,
    /// of which `rows` are built: each with its key and its top among
    /// them all (Coming soon's cover rows, an album's shorter than a
    /// poster's).
    pub fn uneven(
        height: f32,
        rows: impl IntoIterator<Item = (u64, f32, Element<'a, Message, Theme, Renderer>)>,
    ) -> Self {
        let mut keys = Vec::new();
        let mut tops = Vec::new();
        let mut children = Vec::new();
        for (key, top, row) in rows {
            keys.push(key);
            tops.push(top);
            children.push(row);
        }
        Rows {
            count: children.len(),
            place: Place::Uneven { tops, height },
            first: 0,
            apart: None,
            keys,
            children,
        }
    }
}

impl<Message, Theme, Renderer> Rows<'_, Message, Theme, Renderer> {
    /// The rows built are two runs, not one: the children from number
    /// `child` on are the rows from row `row` on (further down than the
    /// first run ends). For a row kept built away from the view, the one
    /// that has the keyboard focus.
    pub fn apart(mut self, child: usize, row: usize) -> Self {
        self.apart = Some((child, row));
        self
    }

    /// Which row child number `child` is.
    fn row_of(&self, child: usize) -> usize {
        match self.apart {
            Some((from, row)) if child >= from => row + child - from,
            _ => self.first + child,
        }
    }
}

/// The keys of the rows built, in the order of their trees.
#[derive(Default)]
struct State {
    keys: Vec<u64>,
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Rows<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            keys: self.keys.clone(),
        })
    }

    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        if state.keys == self.keys {
            tree.diff_children(&self.children);
            return;
        }
        let mut kept: HashMap<u64, Tree> =
            state.keys.drain(..).zip(tree.children.drain(..)).collect();
        tree.children = self
            .keys
            .iter()
            .zip(&self.children)
            .map(|(key, child)| match kept.remove(key) {
                Some(mut tree) => {
                    tree.diff(child);
                    tree
                }
                None => Tree::new(child),
            })
            .collect();
        state.keys.clone_from(&self.keys);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let width = limits.max().width;
        let rows: Vec<usize> = (0..self.children.len())
            .map(|child| self.row_of(child))
            .collect();
        let (max_width, spacing, ratio) = match &self.place {
            Place::Uneven { tops, height } => {
                let child_limits = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
                let nodes = self
                    .children
                    .iter_mut()
                    .zip(&mut tree.children)
                    .zip(tops)
                    .map(|((child, child_tree), top)| {
                        child
                            .as_widget_mut()
                            .layout(child_tree, renderer, &child_limits)
                            .move_to(Point::new(0.0, *top))
                    })
                    .collect();
                return layout::Node::with_children(Size::new(width, *height), nodes);
            }
            &Place::Rows { height, gap } => {
                let pitch = height + gap;
                let child_limits = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
                let nodes = self
                    .children
                    .iter_mut()
                    .zip(&mut tree.children)
                    .enumerate()
                    .map(|(index, (child, child_tree))| {
                        child
                            .as_widget_mut()
                            .layout(child_tree, renderer, &child_limits)
                            .move_to(Point::new(0.0, rows[index] as f32 * pitch))
                    })
                    .collect();
                let height = (self.count as f32 * pitch - gap).max(0.0);
                return layout::Node::with_children(Size::new(width, height), nodes);
            }
            &Place::Cells {
                max_width,
                spacing,
                ratio,
            } => (max_width, spacing, ratio),
        };
        // As iced's grid does it, sums and all, so a cell is where the
        // grid would put it to the last bit.
        let (columns, cell_width) = fluid(width, max_width, spacing);
        let cell_height = cell_width / ratio;
        let cell = Size::new(cell_width, cell_height);
        let child_limits = layout::Limits::new(cell, cell);
        let top_of = |row: usize| (0..row).fold(0.0, |y, _| y + cell_height + spacing);
        let left_of = |column: usize| (0..column).fold(0.0, |x, _| x + cell_width + spacing);
        let mut row = rows.first().map_or(0, |at| at / columns);
        let mut y = top_of(row);
        let nodes = self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .enumerate()
            .map(|(index, (child, child_tree))| {
                let at = rows[index];
                if at / columns == row + 1 {
                    row += 1;
                    y += cell_height + spacing;
                } else if at / columns != row {
                    row = at / columns;
                    y = top_of(row);
                }
                child
                    .as_widget_mut()
                    .layout(child_tree, renderer, &child_limits)
                    .move_to(Point::new(left_of(at % columns), y))
            })
            .collect();
        let height = match self.count.div_ceil(columns) {
            0 => 0.0,
            rows => top_of(rows) - spacing,
        };
        layout::Node::with_children(Size::new(width, height), nodes)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        for ((child, child_tree), child_layout) in self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            child.as_widget_mut().update(
                child_tree,
                event,
                child_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((child, child_tree), child_layout)| {
                child.as_widget().mouse_interaction(
                    child_tree,
                    child_layout,
                    cursor,
                    viewport,
                    renderer,
                )
            })
            .max()
            .unwrap_or_default()
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        for ((child, child_tree), child_layout) in self
            .children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
        {
            // The rows built beside the view are not drawn.
            if child_layout.bounds().intersects(viewport) {
                child.as_widget().draw(
                    child_tree,
                    renderer,
                    theme,
                    style,
                    child_layout,
                    cursor,
                    viewport,
                );
            }
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((child, child_tree), child_layout) in self
                .children
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                child
                    .as_widget_mut()
                    .operate(child_tree, child_layout, renderer, operation);
            }
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        overlay::from_children(
            &mut self.children,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message, Theme, Renderer> From<Rows<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(rows: Rows<'a, Message, Theme, Renderer>) -> Self {
        Element::new(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::{button, text};

    type Row = Element<'static, usize>;

    /// Rows 30 px tall, 10 px apart, of twenty: the ones in `built`.
    fn rows(built: std::ops::Range<usize>) -> Row {
        let row = |index: usize| -> (u64, Row) {
            let label = text(format!("row {index}")).size(12);
            (
                index as u64,
                button(label).height(30).on_press(index).into(),
            )
        };
        Rows::new(20, 30.0, 10.0, built.start, built.map(row)).into()
    }

    #[test]
    fn the_rows_built_stand_where_they_would_among_all_of_them() {
        let size = Size::new(300.0, 2000.0);
        let mut ui = iced_test::Simulator::with_size(crate::app::settings(), size, rows(5..8));
        assert!(ui.find("row 4").is_err() && ui.find("row 8").is_err());
        let fifth = ui.find("row 5").expect("built").bounds();
        let seventh = ui.find("row 7").expect("built").bounds();
        assert!(fifth.y >= 200.0 && fifth.y < 230.0, "row 5 at {}", fifth.y);
        assert_eq!(seventh.y - fifth.y, 80.0);
    }

    #[test]
    fn the_cells_built_stand_where_iceds_grid_puts_them() {
        use iced::widget::grid;

        let cell = |index: usize| -> Row { button(text(format!("cell {index}"))).into() };
        let size = Size::new(1003.0, 6000.0);
        let whole: Row = grid((0..40).map(cell))
            .fluid(190.0)
            .spacing(20.0)
            .height(grid::aspect_ratio(173.0, 287.5))
            .into();
        let mut whole = iced_test::Simulator::with_size(crate::app::settings(), size, whole);
        let some: Row = Rows::cells(
            40,
            (190.0, 20.0, 173.0 / 287.5),
            13,
            (13..31).map(|index| (index as u64, cell(index))),
        )
        .into();
        let mut some = iced_test::Simulator::with_size(crate::app::settings(), size, some);
        assert!(some.find("cell 12").is_err() && some.find("cell 31").is_err());
        for index in 13..31 {
            let name = format!("cell {index}");
            let built = some.find(name.as_str()).expect("built").bounds();
            let grids = whole.find(name.as_str()).expect("in the grid").bounds();
            assert_eq!(built, grids, "{name}");
        }
    }

    #[test]
    fn uneven_rows_stand_at_their_tops_in_the_height_of_them_all() {
        let row = |index: usize, top: f32, height: f32| -> (u64, f32, Row) {
            let label = text(format!("row {index}")).size(12);
            (index as u64, top, button(label).height(height).into())
        };
        let size = Size::new(300.0, 2000.0);
        let under: Row = text("under").into();
        let rows: Row = Rows::uneven(500.0, [row(3, 120.0, 60.0), row(4, 182.0, 82.0)]).into();
        let all: Row = iced::widget::column![rows, under].into();
        let mut ui = iced_test::Simulator::with_size(crate::app::settings(), size, all);
        let third = ui.find("row 3").expect("built").bounds();
        let fourth = ui.find("row 4").expect("built").bounds();
        assert_eq!(fourth.y - third.y, 62.0);
        let under = ui.find("under").expect("under the rows").bounds();
        // A label is 5 px into its button.
        assert_eq!(under.y - third.y + 5.0, 380.0, "as tall as all of them");
    }

    #[test]
    fn a_second_run_of_rows_stands_where_its_rows_are() {
        let row = |index: usize| -> (u64, Row) {
            let label = text(format!("row {index}")).size(12);
            (index as u64, button(label).height(30).into())
        };
        let size = Size::new(300.0, 2000.0);
        let rows: Row = Rows::new(20, 30.0, 10.0, 2, [2, 3, 11, 12, 13].map(row))
            .apart(2, 11)
            .into();
        let mut ui = iced_test::Simulator::with_size(crate::app::settings(), size, rows);
        let top = |ui: &mut iced_test::Simulator<'_, usize>, name: &str| {
            ui.find(name).expect("built").bounds().y
        };
        let second = top(&mut ui, "row 2");
        assert_eq!(top(&mut ui, "row 3") - second, 40.0);
        assert_eq!(top(&mut ui, "row 11") - second, 360.0);
        assert_eq!(top(&mut ui, "row 13") - second, 440.0);
        // And in a grid, three cells to a row: cell 2 ends the first row,
        // cells 11 to 13 are in the fourth and the fifth.
        let cells: Row = Rows::cells(20, (100.0, 0.0, 1.0), 2, [2, 3, 11, 12, 13].map(row))
            .apart(2, 11)
            .into();
        let mut ui = iced_test::Simulator::with_size(crate::app::settings(), size, cells);
        let at = |ui: &mut iced_test::Simulator<'_, usize>, name: &str| {
            let bounds = ui.find(name).expect("built").bounds();
            (
                (bounds.x / 100.0).floor() as i32,
                (bounds.y / 100.0).round() as i32,
            )
        };
        assert_eq!(at(&mut ui, "row 2"), (2, 0));
        assert_eq!(at(&mut ui, "row 3"), (0, 1));
        assert_eq!(at(&mut ui, "row 11"), (2, 3));
        assert_eq!(at(&mut ui, "row 13"), (1, 4));
    }

    #[test]
    fn a_row_keeps_its_state_while_the_rows_built_move_on() {
        use iced::advanced::clipboard::Null;
        use iced::advanced::renderer::Headless;
        use iced_test::runtime::user_interface::{Cache, UserInterface};

        let mut renderer = iced_test::futures::futures::executor::block_on(
            <iced::Renderer as Headless>::new(iced::Font::default(), 14.into(), Some("tiny-skia")),
        )
        .expect("a headless renderer");
        let size = Size::new(300.0, 2000.0);
        // Row 6 is at 240 px. Pressed there while rows 5 to 7 are built,
        // let go while rows 6 to 8 are: the press is still row 6's.
        let cursor = mouse::Cursor::Available(Point::new(50.0, 255.0));
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let mut messages = Vec::new();
        let mut ui = UserInterface::build(rows(5..8), size, Cache::default(), &mut renderer);
        let _ = ui.update(&[press], cursor, &mut renderer, &mut Null, &mut messages);
        let mut ui = UserInterface::build(rows(6..9), size, ui.into_cache(), &mut renderer);
        let _ = ui.update(&[release], cursor, &mut renderer, &mut Null, &mut messages);
        assert_eq!(messages, [6]);
    }
}
