//! A popover anchored to a widget: the Filter and Sort menus, the rating
//! picker, the year dropdown. iced 0.14 has no anchored overlay besides
//! tooltips, so this is a small custom widget.
//!
//! The popover opens below its anchor (or above, when there is no room),
//! aligned to the anchor's left or right edge. A click outside it and its
//! anchor sends `on_dismiss`; a click on the anchor is left to the anchor,
//! so a toggle button closes it as usual.
//!
//! `Placement::Pointer` makes it the anchor's right-click menu, opened
//! where the right button went down, and it closes as `context::Layer`
//! does: a left press outside goes no further, a right press goes on to
//! what is under it, and the wheel, Esc and a resized window close it.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{self, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, overlay, renderer};
use iced::keyboard::{self, key::Named};
use iced::widget::space;
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector, mouse, touch, window};

/// Where the popover opens: below the anchor (above when there is no room),
/// to its right with the bottoms lined up, or over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Placement {
    #[default]
    Below,
    Right,
    /// Over the anchor, covering it: `gap` px past its left and right
    /// edges and past the edge named, growing away from it. The details
    /// pane's popovers open this way, over their section.
    Over(Edge),
    /// A right-click menu: where the right button last went down on the
    /// anchor (below the anchor when it never did).
    Pointer,
}

/// The edge of the anchor an `Over` popover lines up with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
}

/// Which edges of the anchor and the popover line up, below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Start,
    End,
}

pub struct Popover<'a, Message, Theme, Renderer> {
    anchor: Element<'a, Message, Theme, Renderer>,
    popup: Element<'a, Message, Theme, Renderer>,
    open: bool,
    placement: Placement,
    align: Align,
    gap: f32,
    on_dismiss: Option<Message>,
}

impl<'a, Message, Theme, Renderer> Popover<'a, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer + 'a,
    Message: 'a,
    Theme: 'a,
{
    /// `popup` shows while it is `Some`.
    pub fn new(
        anchor: impl Into<Element<'a, Message, Theme, Renderer>>,
        popup: Option<Element<'a, Message, Theme, Renderer>>,
    ) -> Self {
        let open = popup.is_some();
        Popover {
            anchor: anchor.into(),
            popup: popup.unwrap_or_else(|| space().into()),
            open,
            placement: Placement::Below,
            align: Align::Start,
            gap: 8.0,
            on_dismiss: None,
        }
    }

    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn on_dismiss(mut self, message: Message) -> Self {
        self.on_dismiss = Some(message);
        self
    }
}

#[derive(Debug, Default)]
struct State {
    /// Where the right button last went down on the anchor, from its
    /// top left corner.
    pressed: Option<Vector>,
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Popover<'_, Message, Theme, Renderer>
where
    Message: Clone,
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.anchor), Tree::new(&self.popup)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[self.anchor.as_widget(), self.popup.as_widget()]);
    }

    fn size(&self) -> Size<Length> {
        self.anchor.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.anchor.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.anchor
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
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
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) = event
            && let Some(point) = cursor.position_in(layout.bounds())
        {
            let state = tree.state.downcast_mut::<State>();
            state.pressed = Some(Vector::new(point.x, point.y));
        }
        self.anchor.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.anchor.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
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
        self.anchor.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.anchor
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let pressed = tree.state.downcast_ref::<State>().pressed;
        let [anchor_tree, popup_tree] = &mut tree.children[..] else {
            return None;
        };
        let anchor = self.anchor.as_widget_mut().overlay(
            anchor_tree,
            layout,
            renderer,
            viewport,
            translation,
        );
        let popup = self.open.then(|| {
            overlay::Element::new(Box::new(Overlay {
                anchor: layout.bounds() + translation,
                pressed,
                popup: &mut self.popup,
                tree: popup_tree,
                placement: self.placement,
                align: self.align,
                gap: self.gap,
                on_dismiss: self.on_dismiss.clone(),
            }))
        });
        match (anchor, popup) {
            (None, None) => None,
            (anchor, popup) => Some(
                overlay::Group::with_children(anchor.into_iter().chain(popup).collect()).overlay(),
            ),
        }
    }
}

impl<'a, Message, Theme, Renderer> From<Popover<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(popover: Popover<'a, Message, Theme, Renderer>) -> Self {
        Element::new(popover)
    }
}

struct Overlay<'a, 'b, Message, Theme, Renderer> {
    anchor: Rectangle,
    pressed: Option<Vector>,
    popup: &'b mut Element<'a, Message, Theme, Renderer>,
    tree: &'b mut Tree,
    placement: Placement,
    align: Align,
    gap: f32,
    on_dismiss: Option<Message>,
}

impl<Message, Theme, Renderer> overlay::Overlay<Message, Theme, Renderer>
    for Overlay<'_, '_, Message, Theme, Renderer>
where
    Message: Clone,
    Renderer: iced::advanced::Renderer,
{
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let node = self.popup.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, bounds),
        );
        let size = node.size();
        if self.placement == Placement::Pointer
            && let Some(pressed) = self.pressed
        {
            let at = self.anchor.position() + pressed;
            return node.move_to(super::context::place(at, size, None, bounds).0);
        }
        let position = place(
            self.anchor,
            size,
            bounds,
            self.placement,
            self.align,
            self.gap,
        );
        node.move_to(position)
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.popup.as_widget().draw(
            self.tree,
            renderer,
            theme,
            style,
            layout,
            cursor,
            &layout.bounds(),
        );
    }

    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.popup
            .as_widget_mut()
            .operate(self.tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let bounds = layout.bounds();
        self.popup.as_widget_mut().update(
            self.tree, event, layout, cursor, renderer, clipboard, shell, &bounds,
        );

        if self.placement == Placement::Pointer {
            let inside = cursor.is_over(bounds);
            let (closes, passes) = match event {
                Event::Mouse(mouse::Event::ButtonPressed(_))
                | Event::Touch(touch::Event::FingerPressed { .. })
                    if inside =>
                {
                    (false, false)
                }
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => (true, true),
                Event::Mouse(mouse::Event::WheelScrolled { .. }) if !inside => (true, true),
                Event::Window(window::Event::Resized(_)) => (true, true),
                Event::Mouse(mouse::Event::ButtonPressed(_))
                | Event::Touch(touch::Event::FingerPressed { .. })
                | Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(Named::Escape),
                    ..
                }) => (true, false),
                _ => return,
            };
            if shell.is_event_captured() {
                return;
            }
            if closes && let Some(message) = &self.on_dismiss {
                shell.publish(message.clone());
            }
            if !passes {
                shell.capture_event();
            }
            return;
        }

        if let Event::Mouse(mouse::Event::ButtonPressed(_)) = event {
            if cursor.is_over(bounds) {
                // Nothing under the popover reacts to a click on it.
                shell.capture_event();
            } else if !cursor.is_over(self.anchor)
                && let Some(message) = &self.on_dismiss
            {
                shell.publish(message.clone());
            }
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.popup.as_widget().mouse_interaction(
            self.tree,
            layout,
            cursor,
            &layout.bounds(),
            renderer,
        )
    }

    fn overlay<'c>(
        &'c mut self,
        layout: Layout<'c>,
        renderer: &Renderer,
    ) -> Option<overlay::Element<'c, Message, Theme, Renderer>> {
        self.popup.as_widget_mut().overlay(
            self.tree,
            layout,
            renderer,
            &layout.bounds(),
            Vector::ZERO,
        )
    }
}

/// Below the anchor when it fits, otherwise above, or to its right; kept
/// inside the window.
fn place(
    anchor: Rectangle,
    size: Size,
    window: Size,
    placement: Placement,
    align: Align,
    gap: f32,
) -> Point {
    let within = |x: f32, y: f32| {
        Point::new(
            x.clamp(0.0, (window.width - size.width).max(0.0)),
            y.clamp(0.0, (window.height - size.height).max(0.0)),
        )
    };
    match placement {
        Placement::Right => {
            return within(
                anchor.x + anchor.width + gap,
                anchor.y + anchor.height - size.height,
            );
        }
        Placement::Over(edge) => {
            let y = match edge {
                Edge::Top => anchor.y - gap,
                Edge::Bottom => anchor.y + anchor.height + gap - size.height,
            };
            return within(anchor.x - gap, y);
        }
        Placement::Below | Placement::Pointer => {}
    }
    let x = match align {
        Align::Start => anchor.x,
        Align::End => anchor.x + anchor.width - size.width,
    };
    let below = anchor.y + anchor.height + gap;
    let above = anchor.y - gap - size.height;
    let y = if below + size.height <= window.height || above < 0.0 {
        below
    } else {
        above
    };
    Point::new(
        x.clamp(0.0, (window.width - size.width).max(0.0)),
        y.clamp(0.0, (window.height - size.height).max(0.0)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Size = Size::new(1600.0, 900.0);

    #[test]
    fn opens_below_aligned_to_the_chosen_edge() {
        let anchor = Rectangle::new(Point::new(1000.0, 20.0), Size::new(100.0, 36.0));
        let size = Size::new(240.0, 200.0);
        assert_eq!(
            place(anchor, size, WINDOW, Placement::Below, Align::Start, 8.0),
            Point::new(1000.0, 64.0)
        );
        assert_eq!(
            place(anchor, size, WINDOW, Placement::Below, Align::End, 8.0),
            Point::new(860.0, 64.0)
        );
    }

    #[test]
    fn opens_above_when_there_is_no_room_below_and_stays_in_the_window() {
        let anchor = Rectangle::new(Point::new(1500.0, 840.0), Size::new(100.0, 30.0));
        let size = Size::new(320.0, 560.0);
        assert_eq!(
            place(anchor, size, WINDOW, Placement::Below, Align::Start, 8.0),
            Point::new(1280.0, 272.0)
        );
    }

    #[test]
    fn opens_over_the_anchor_past_its_top_or_bottom_and_stays_in_the_window() {
        let anchor = Rectangle::new(Point::new(1270.0, 500.0), Size::new(308.0, 60.0));
        let size = Size::new(332.0, 200.0);
        assert_eq!(
            place(
                anchor,
                size,
                WINDOW,
                Placement::Over(Edge::Top),
                Align::Start,
                12.0
            ),
            Point::new(1258.0, 488.0)
        );
        assert_eq!(
            place(
                anchor,
                size,
                WINDOW,
                Placement::Over(Edge::Bottom),
                Align::Start,
                12.0
            ),
            Point::new(1258.0, 372.0)
        );
        // Near the bottom edge the popover is pushed up into the window.
        let low = Rectangle::new(Point::new(1270.0, 840.0), Size::new(308.0, 40.0));
        let point = place(
            low,
            size,
            WINDOW,
            Placement::Over(Edge::Top),
            Align::Start,
            12.0,
        );
        assert_eq!(point.y, 700.0);
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Sent {
        Closed,
        Opened,
        Pressed,
        Beside,
    }

    /// A chip with its right-click menu open, and a button beside it.
    fn chip_menu<'a>() -> iced_test::Simulator<'a, Sent> {
        use iced::widget::{button, container, mouse_area, row, text};
        let chip = mouse_area(button(text("chip")).width(200).on_press(Sent::Pressed))
            .on_right_press(Sent::Opened);
        let menu = container(text("menu row")).width(120).height(80);
        let chip = Popover::new(chip, Some(menu.into()))
            .placement(Placement::Pointer)
            .on_dismiss(Sent::Closed);
        let beside =
            mouse_area(button(text("beside")).on_press(Sent::Beside)).on_right_press(Sent::Beside);
        let view = container(row![chip, beside].spacing(200)).padding(100);
        iced_test::Simulator::with_size(crate::app::settings(), WINDOW, view)
    }

    fn press(ui: &mut iced_test::Simulator<'_, Sent>, at: Point, button: mouse::Button) {
        ui.point_at(at);
        let _ = ui.simulate([
            Event::Mouse(mouse::Event::ButtonPressed(button)),
            Event::Mouse(mouse::Event::ButtonReleased(button)),
        ]);
    }

    #[test]
    fn a_pointer_menu_opens_where_the_right_button_went_down_and_moves_with_it() {
        let mut ui = chip_menu();
        for at in [Point::new(120.0, 110.0), Point::new(260.0, 116.0)] {
            press(&mut ui, at, mouse::Button::Right);
            let row = ui.find("menu row").expect("the menu").bounds();
            assert_eq!(row.position(), at);
        }
        let sent: Vec<Sent> = ui.into_messages().collect();
        // It closes before it opens again at the new spot.
        assert_eq!(sent, [Sent::Closed, Sent::Opened].repeat(2));
    }

    #[test]
    fn a_pointer_menu_keeps_a_left_press_to_itself_and_passes_a_right_one_on() {
        let sent = |button| {
            let mut ui = chip_menu();
            let at = ui.find("beside").expect("beside").bounds().center();
            press(&mut ui, at, button);
            ui.into_messages().collect::<Vec<Sent>>()
        };
        assert_eq!(sent(mouse::Button::Left), [Sent::Closed]);
        assert_eq!(sent(mouse::Button::Right), [Sent::Closed, Sent::Beside]);
        let mut ui = chip_menu();
        let status = ui.tap_key(keyboard::Key::Named(Named::Escape));
        assert_eq!(status, iced::event::Status::Captured);
        let size = Size::new(900.0, 700.0);
        let _ = ui.simulate([Event::Window(window::Event::Resized(size))]);
        let sent: Vec<Sent> = ui.into_messages().collect();
        assert_eq!(sent, [Sent::Closed, Sent::Closed]);
    }

    #[test]
    fn opens_to_the_right_with_the_bottoms_lined_up() {
        let anchor = Rectangle::new(Point::new(12.0, 760.0), Size::new(208.0, 32.0));
        let size = Size::new(320.0, 560.0);
        let position = place(anchor, size, WINDOW, Placement::Right, Align::Start, 4.0);
        assert_eq!(position, Point::new(224.0, 232.0));
    }
}
