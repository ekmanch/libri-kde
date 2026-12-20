//! The operation behind `reveal`: finds the list and an entry's row in
//! it, and scrolls the list just enough to show the row.

use iced::advanced::widget::Id;
use iced::advanced::widget::operation::{self, Operation, Outcome, Scrollable};
use iced::widget::scrollable::AbsoluteOffset;
use iced::{Point, Rectangle, Vector};

/// Room kept above a revealed row, for the pinned type header.
const TOP: f32 = 64.0;
/// Room kept below it.
const BOTTOM: f32 = 16.0;

pub struct Reveal {
    list: Id,
    row: Id,
    /// The list's viewport height, its content's top and how far it is
    /// scrolled.
    view: Option<(f32, f32, f32)>,
    /// The row's top and bottom, in the window.
    found: Option<(f32, f32)>,
}

impl Reveal {
    pub fn new(list: &'static str, row: &str) -> Reveal {
        Reveal {
            list: Id::new(list),
            row: Id::from(row.to_owned()),
            view: None,
            found: None,
        }
    }
}

impl<T: Send + 'static> Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.list) {
            self.view = Some((bounds.height, content_bounds.y, translation.y));
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.row) {
            self.found = Some((bounds.y, bounds.y + bounds.height));
        }
    }

    fn finish(&self) -> Outcome<T> {
        let (Some((height, content, offset)), Some((top, bottom))) = (self.view, self.found) else {
            return Outcome::None;
        };
        match offset_to_show(top - content, bottom - content, offset, height) {
            Some(y) => Outcome::Chain(Box::new(operation::scrollable::scroll_to(
                self.list.clone(),
                AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            ))),
            None => Outcome::None,
        }
    }
}

/// Scrolls the list just enough to show the widget in it that has the
/// keyboard focus, if one has.
pub struct Focused {
    list: Id,
    /// The list was just met: what is traversed next is its content.
    entering: bool,
    /// Inside the list's content.
    inside: bool,
    view: Option<(f32, f32, f32)>,
    found: Option<(f32, f32)>,
}

impl Focused {
    pub fn new(list: &'static str) -> Focused {
        Focused {
            list: Id::new(list),
            entering: false,
            inside: false,
            view: None,
            found: None,
        }
    }
}

impl<T: Send + 'static> Operation<T> for Focused {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        let outside = self.inside;
        self.inside |= std::mem::take(&mut self.entering);
        operate(self);
        self.inside = outside;
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.entering = id == Some(&self.list);
        if self.entering {
            self.view = Some((bounds.height, content_bounds.y, translation.y));
        }
    }

    fn focusable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        state: &mut dyn operation::Focusable,
    ) {
        self.entering = false;
        if self.inside && state.is_focused() {
            self.found = Some((bounds.y, bounds.y + bounds.height));
        }
    }

    fn container(&mut self, _id: Option<&Id>, _bounds: Rectangle) {
        self.entering = false;
    }

    fn finish(&self) -> Outcome<T> {
        let (Some((height, content, offset)), Some((top, bottom))) = (self.view, self.found) else {
            return Outcome::None;
        };
        match offset_to_show(top - content, bottom - content, offset, height) {
            Some(y) => Outcome::Chain(Box::new(operation::scrollable::scroll_to(
                self.list.clone(),
                AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            ))),
            None => Outcome::None,
        }
    }
}

/// Finds where an entry's row is on screen: its top left corner in the
/// window, or `None` when the list does not show it (scrolled away, or
/// not in the list at all).
pub struct Locate {
    list: Id,
    row: Id,
    /// The list's bounds on screen and how far it is scrolled.
    view: Option<(Rectangle, f32)>,
    found: Option<Rectangle>,
}

impl Locate {
    pub fn new(list: &'static str, row: &str) -> Locate {
        Locate {
            list: Id::new(list),
            row: Id::from(row.to_owned()),
            view: None,
            found: None,
        }
    }
}

impl Operation<Option<Point>> for Locate {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Option<Point>>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.list) {
            self.view = Some((bounds, translation.y));
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.row) {
            self.found = Some(bounds);
        }
    }

    fn finish(&self) -> Outcome<Option<Point>> {
        Outcome::Some(match (self.view, self.found) {
            (Some((list, offset)), Some(row)) => on_screen(list, row, offset),
            _ => None,
        })
    }
}

/// The corner of `row` (as laid out in the list's content) in a `list`
/// scrolled by `offset`, when its top is in view.
fn on_screen(list: Rectangle, row: Rectangle, offset: f32) -> Option<Point> {
    let y = row.y - offset;
    (y >= list.y && y < list.y + list.height).then_some(Point::new(row.x, y))
}

/// The offset that shows a row from `top` to `bottom` (in the content) in
/// a viewport `height` tall scrolled to `offset`, or `None` when it shows
/// already. A row taller than the room shows from its top.
pub fn offset_to_show(top: f32, bottom: f32, offset: f32, height: f32) -> Option<f32> {
    let room = height - TOP - BOTTOM;
    if top < offset + TOP || bottom - top > room {
        let y = (top - TOP).max(0.0);
        (y != offset).then_some(y)
    } else if bottom > offset + height - BOTTOM {
        Some(bottom - height + BOTTOM)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tab walks every row of a list longer than the rows built, the list
    /// following the focus, and leaves it after its last row.
    #[test]
    fn tab_walks_the_whole_list_and_leaves_it_after_its_last_row() {
        use crate::app::{App, Message as AppMessage};
        use crate::model::MediaType;
        use crate::screens::Screen;
        use crate::screens::library::{LIST_ID, Message, View};
        use iced::advanced::clipboard::Null;
        use iced::advanced::renderer::Headless;
        use iced::advanced::widget::operation::focusable::{focus_next, focus_previous};
        use iced_test::runtime::user_interface::{Cache, UserInterface};

        let mut renderer = iced_test::futures::futures::executor::block_on(
            <iced::Renderer as Headless>::new(iced::Font::default(), 14.into(), Some("tiny-skia")),
        )
        .expect("a headless renderer");
        let size = iced::Size::new(1280.0, 560.0);
        let mut app = App::new(Screen::Library);
        app.window = size;
        for message in [
            Message::ShowType(Some(MediaType::Movies)),
            Message::ToggleType(MediaType::Games),
            Message::ToggleType(MediaType::Books),
            Message::ToggleType(MediaType::Music),
            Message::SetView(View::Text),
        ] {
            let _ = app.update(AppMessage::Library(message));
        }
        let rows = app
            .library
            .display_order(app.repo.library(), app.today)
            .len();
        // An operation and what it chains to, as the runtime runs them.
        fn run(
            ui: &mut UserInterface<'_, AppMessage, iced::Theme, iced::Renderer>,
            renderer: &iced::Renderer,
            operation: impl Operation<()> + 'static,
        ) {
            let mut operation: Box<dyn Operation<()>> = Box::new(operation);
            loop {
                ui.operate(renderer, operation.as_mut());
                match operation.finish() {
                    Outcome::Chain(next) => operation = next,
                    _ => break,
                }
            }
        }
        let redraw = iced::Event::Window(iced::window::Event::RedrawRequested(
            std::time::Instant::now(),
        ));
        // One Tab: the focus moved, the list brought to it, and what the
        // window then says applied; where the focused row is in the list.
        let mut cache = Some(Cache::default());
        let mut frame = |app: &mut App, back: bool, scroll: Option<f32>| {
            let mut ui =
                UserInterface::build(app.view(), size, cache.take().unwrap(), &mut renderer);
            if let Some(y) = scroll {
                // The wheel, not a Tab: the list moves, the focus stays.
                let offset = AbsoluteOffset {
                    x: None,
                    y: Some(y),
                };
                run(
                    &mut ui,
                    &renderer,
                    operation::scrollable::scroll_to(Id::new(LIST_ID), offset),
                );
            } else {
                if back {
                    run(&mut ui, &renderer, focus_previous());
                } else {
                    run(&mut ui, &renderer, focus_next());
                }
                run(&mut ui, &renderer, Focused::new(LIST_ID));
            }
            let mut messages = Vec::new();
            let cursor = iced::mouse::Cursor::Unavailable;
            let _ = ui.update(
                std::slice::from_ref(&redraw),
                cursor,
                &mut renderer,
                &mut Null,
                &mut messages,
            );
            let mut probe = Focused::new(LIST_ID);
            ui.operate(&renderer, &mut probe as &mut dyn Operation<()>);
            cache = Some(ui.into_cache());
            for message in messages {
                let _ = app.update(message);
            }
            let (height, content, offset) = probe.view.expect("the list");
            probe.found.map(|(top, bottom)| {
                let (top, bottom) = (top - content - offset, bottom - content - offset);
                let shown = top >= 0.0 && bottom <= height;
                assert!(shown || scroll.is_some(), "the focused row is in view");
                (top + offset).round() as i32
            })
        };
        let mut tab = |app: &mut App, back: bool| frame(app, back, None);
        let mut walk = |app: &mut App, back: bool| {
            let mut seen = std::collections::BTreeSet::new();
            for _ in 0..400 {
                match tab(app, back) {
                    Some(top) => {
                        seen.insert(top);
                    }
                    None if seen.is_empty() => {}
                    None => break,
                }
            }
            seen.len()
        };
        assert_eq!(walk(&mut app, false), rows, "forward");
        assert!(
            rows as f32 * 43.0 > 4.0 * app.library.viewport,
            "the list is longer than the rows built"
        );
        assert_eq!(walk(&mut app, true), rows, "and back");
        // The focus on the list's third row, and the list scrolled far
        // from it by the wheel: its row is still built and still has the
        // focus, and Tab goes on to the fourth, which comes into view.
        let mut third = None;
        for _ in 0..400 {
            third = tab(&mut app, false);
            if third.is_some() {
                break;
            }
        }
        for _ in 0..2 {
            third = tab(&mut app, false);
        }
        let third = third.expect("the focus is in the list");
        assert!(app.library.focused_row.is_some(), "and the list knows");
        drop(tab);
        let far = 20.0 * app.library.viewport;
        for _ in 0..2 {
            assert_eq!(frame(&mut app, false, Some(far)), Some(third));
        }
        assert!(app.library.scroll.offset > 3.0 * app.library.viewport);
        let fourth = frame(&mut app, false, None).expect("Tab goes on from it");
        assert!(
            fourth > third && fourth - third < 100,
            "{third} then {fourth}"
        );
    }

    #[test]
    fn a_row_is_located_where_the_scrolled_list_shows_it() {
        let list = Rectangle::new(Point::new(240.0, 120.0), iced::Size::new(900.0, 700.0));
        let row = Rectangle::new(Point::new(264.0, 1124.0), iced::Size::new(850.0, 68.0));
        assert_eq!(on_screen(list, row, 800.0), Some(Point::new(264.0, 324.0)));
        assert_eq!(on_screen(list, row, 0.0), None, "below the view");
        assert_eq!(on_screen(list, row, 1100.0), None, "above the view");
    }

    #[test]
    fn a_row_in_view_stays_where_it_is() {
        assert_eq!(offset_to_show(500.0, 600.0, 300.0, 800.0), None);
    }

    #[test]
    fn a_row_below_the_view_comes_up_to_its_bottom() {
        assert_eq!(
            offset_to_show(1200.0, 1300.0, 300.0, 800.0),
            Some(1300.0 - 800.0 + BOTTOM)
        );
    }

    #[test]
    fn a_row_above_the_view_comes_down_clear_of_the_pinned_header() {
        assert_eq!(
            offset_to_show(100.0, 200.0, 300.0, 800.0),
            Some(100.0 - TOP)
        );
        assert_eq!(offset_to_show(10.0, 100.0, 300.0, 800.0), Some(0.0));
    }
}
