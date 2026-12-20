//! The rows of a long list, of which only some are built: `count` rows
//! of one height stand under one another, and the ones given are laid out
//! where they would be among all of them, from row `first` on. The
//! widget is as tall as every row together, so a scroll area scrolls it
//! as if they were all there.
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

pub struct Rows<'a, Message, Theme, Renderer> {
    count: usize,
    height: f32,
    gap: f32,
    first: usize,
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
            height,
            gap,
            first,
            keys,
            children,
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
        let pitch = self.height + self.gap;
        let child_limits = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
        let first = self.first;
        let nodes = self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .enumerate()
            .map(|(index, (child, child_tree))| {
                child
                    .as_widget_mut()
                    .layout(child_tree, renderer, &child_limits)
                    .move_to(Point::new(0.0, (first + index) as f32 * pitch))
            })
            .collect();
        let height = (self.count as f32 * pitch - self.gap).max(0.0);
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
