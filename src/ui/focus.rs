//! Keyboard focus for buttons, chips and rows, which iced 0.14 gives to
//! text fields alone. `Focusable` wraps a widget: Tab and Shift+Tab reach
//! it through iced's focus operations, Enter and Space press it, and a
//! ring in the accent shows where focus is once it moved by keyboard.
//! A click moves focus silently, so Tab goes on from the clicked widget
//! without a ring or a second press on Enter.
//!
//! `Barrier` sits under a modal dialog: focus operations and keys do not
//! reach the screen behind the scrim.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{self, Tree, Widget, operation, tree};
use iced::advanced::{Clipboard, Shell, overlay, renderer};
use iced::keyboard::{self, key::Named};
use iced::{Border, Color, Element, Event, Length, Rectangle, Size, Vector, mouse};

use crate::theme::Tokens;

pub struct Focusable<'a, Message, Theme = iced::Theme, Renderer = iced::Renderer> {
    child: Element<'a, Message, Theme, Renderer>,
    ring: Color,
    radius: f32,
    /// The ring drawn just inside the bounds, for a widget clipped by its
    /// parent (a segment of a joined group).
    inside: bool,
    /// A fill behind the child that reaches `BACKING` px past its bounds:
    /// how a card is marked, where a row would turn the selection gray.
    backing: Option<Color>,
    /// The pointing hand over the child, which `Arrow` lets through.
    hand: bool,
}

/// How far past a card its backing reaches.
const BACKING: f32 = 8.0;

impl<'a, Message, Theme, Renderer> Focusable<'a, Message, Theme, Renderer> {
    /// `child` with a focus ring in `ring`, rounded by `radius` (the
    /// child's own radius; the ring sits 2 px outside it).
    pub fn new(
        child: impl Into<Element<'a, Message, Theme, Renderer>>,
        ring: Color,
        radius: f32,
    ) -> Self {
        Focusable {
            child: child.into(),
            ring,
            radius,
            inside: false,
            backing: None,
            hand: false,
        }
    }

    /// Marks the child with a fill of `color` behind and around it.
    pub fn backed(mut self, color: Option<Color>) -> Self {
        self.backing = color;
        self
    }

    /// Shows the pointing hand where the child asks for it, against the
    /// app's rule that the pointer stays an arrow (`ui::arrow`).
    pub fn hand(mut self) -> Self {
        self.hand = true;
        self
    }

    /// Draws the ring inside the bounds instead of around them.
    pub fn inside(mut self) -> Self {
        self.inside = true;
        self
    }
}

/// `.focusable(radius, tokens)` on any widget: wraps it in a `Focusable`
/// with the ring in the accent.
pub trait FocusExt<'a, Message> {
    fn focusable(self, radius: f32, tokens: &Tokens) -> Element<'a, Message>;
    /// The ring just inside the bounds, for a widget its parent clips.
    fn focusable_inside(self, radius: f32, tokens: &Tokens) -> Element<'a, Message>;
}

impl<'a, Message: 'a, T: Into<Element<'a, Message>>> FocusExt<'a, Message> for T {
    fn focusable(self, radius: f32, tokens: &Tokens) -> Element<'a, Message> {
        Focusable::new(self, tokens.accent, radius).into()
    }

    fn focusable_inside(self, radius: f32, tokens: &Tokens) -> Element<'a, Message> {
        Focusable::new(self, tokens.accent, radius).inside().into()
    }
}

#[derive(Debug, Default)]
struct State {
    focused: bool,
    /// Focus came by keyboard, so the ring shows and Enter presses.
    by_keyboard: bool,
}

impl operation::Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }

    fn focus(&mut self) {
        self.focused = true;
        self.by_keyboard = true;
    }

    fn unfocus(&mut self) {
        self.focused = false;
        self.by_keyboard = false;
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Focusable<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.child));
    }

    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.child.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = self
            .child
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(node.size(), vec![node])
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
        let bounds = layout.bounds();
        let child_layout = layout.children().next().expect("the child's layout");
        let state = tree.state.downcast_mut::<State>();
        match event {
            // A click moves focus here, or away, without a ring.
            Event::Mouse(mouse::Event::ButtonPressed(_)) => {
                state.focused = cursor.is_over(bounds);
                state.by_keyboard = false;
            }
            // Enter or Space presses the child, as a click at its center.
            Event::Keyboard(keyboard::Event::KeyPressed { key, .. })
                if state.focused
                    && state.by_keyboard
                    && !shell.is_event_captured()
                    && matches!(key, keyboard::Key::Named(Named::Enter | Named::Space)) =>
            {
                let center = mouse::Cursor::Available(bounds.center());
                for synthetic in [
                    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                ] {
                    self.child.as_widget_mut().update(
                        &mut tree.children[0],
                        &synthetic,
                        child_layout,
                        center,
                        renderer,
                        clipboard,
                        shell,
                        viewport,
                    );
                }
                shell.capture_event();
                return;
            }
            _ => {}
        }
        self.child.as_widget_mut().update(
            &mut tree.children[0],
            event,
            child_layout,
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
        let shape = self.child.as_widget().mouse_interaction(
            &tree.children[0],
            layout.children().next().expect("the child's layout"),
            cursor,
            viewport,
            renderer,
        );
        if self.hand && shape == mouse::Interaction::Pointer {
            return super::arrow::HAND;
        }
        shape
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
        if let Some(color) = self.backing {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds().expand(BACKING),
                    border: Border::default().rounded(self.radius + BACKING / 2.0),
                    ..renderer::Quad::default()
                },
                color,
            );
        }
        self.child.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout.children().next().expect("the child's layout"),
            cursor,
            viewport,
        );
        let state = tree.state.downcast_ref::<State>();
        if state.focused && state.by_keyboard {
            let (bounds, radius) = if self.inside {
                (layout.bounds(), self.radius)
            } else {
                (layout.bounds().expand(2.0), self.radius + 2.0)
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: Border::default().rounded(radius).width(2).color(self.ring),
                    ..renderer::Quad::default()
                },
                Color::TRANSPARENT,
            );
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        let state = tree.state.downcast_mut::<State>();
        operation.focusable(None, layout.bounds(), state);
        operation.traverse(&mut |operation| {
            self.child.as_widget_mut().operate(
                &mut tree.children[0],
                layout.children().next().expect("the child's layout"),
                renderer,
                operation,
            );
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
        self.child.as_widget_mut().overlay(
            &mut tree.children[0],
            layout.children().next().expect("the child's layout"),
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message, Theme, Renderer> From<Focusable<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(focusable: Focusable<'a, Message, Theme, Renderer>) -> Self {
        Element::new(focusable)
    }
}

/// Tells the app when the keyboard focus within `child` is not what the
/// app takes it to be: `on_change` gets whether a `Focusable` in it has
/// the focus, whenever that differs from `expected`. The focus lives in
/// the widgets, moved by Tab and by a click alike; a list that builds
/// only some of its rows goes by this to keep the focused one built.
pub struct Watched<'a, Message, Theme = iced::Theme, Renderer = iced::Renderer> {
    child: Element<'a, Message, Theme, Renderer>,
    expected: bool,
    on_change: Box<dyn Fn(bool) -> Message + 'a>,
}

impl<'a, Message, Theme, Renderer> Watched<'a, Message, Theme, Renderer> {
    pub fn new(
        child: impl Into<Element<'a, Message, Theme, Renderer>>,
        expected: bool,
        on_change: impl Fn(bool) -> Message + 'a,
    ) -> Self {
        Watched {
            child: child.into(),
            expected,
            on_change: Box::new(on_change),
        }
    }
}

/// Whether the first `Focusable` met has the focus; nothing under it is
/// looked at.
struct IsFocused(Option<bool>);

impl operation::Operation for IsFocused {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn operation::Operation)) {
        if self.0.is_none() {
            operate(self);
        }
    }

    fn focusable(
        &mut self,
        _id: Option<&widget::Id>,
        _bounds: Rectangle,
        state: &mut dyn operation::Focusable,
    ) {
        self.0.get_or_insert(state.is_focused());
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Watched<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.child));
    }

    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.child.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.child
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
        self.child.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        // Once a frame is early enough: the focus moves by an operation
        // or a click, and a frame follows either.
        if matches!(
            event,
            Event::Window(iced::window::Event::RedrawRequested(_))
        ) {
            let mut focused = IsFocused(None);
            self.child.as_widget_mut().operate(
                &mut tree.children[0],
                layout,
                renderer,
                &mut focused,
            );
            let focused = focused.0.unwrap_or(false);
            if focused != self.expected {
                shell.publish((self.on_change)(focused));
            }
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
        self.child.as_widget().mouse_interaction(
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
        self.child.as_widget().draw(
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
        self.child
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
        self.child.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message, Theme, Renderer> From<Watched<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(watched: Watched<'a, Message, Theme, Renderer>) -> Self {
        Element::new(watched)
    }
}

/// The screen under a modal dialog: drawn and laid out as usual, but
/// while `active`, focus operations and keys stop here, so Tab and Enter
/// stay in the dialog; only a change of the modifiers passes, so the
/// widgets under the dialog keep theirs current. Inactive (no dialog
/// open) it passes everything through; it stays in the tree so the tree
/// keeps its shape, see `ui::modal`.
pub struct Barrier<'a, Message, Theme = iced::Theme, Renderer = iced::Renderer> {
    child: Element<'a, Message, Theme, Renderer>,
    active: bool,
}

impl<'a, Message, Theme, Renderer> Barrier<'a, Message, Theme, Renderer> {
    pub fn new(child: impl Into<Element<'a, Message, Theme, Renderer>>) -> Self {
        Barrier {
            child: child.into(),
            active: true,
        }
    }

    /// Whether keys and focus operations stop here.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Barrier<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.child));
    }

    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.child.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = self
            .child
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(node.size(), vec![node])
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
        // A change of the modifiers goes through: iced's widgets keep their
        // own copy (the scrollable swaps the wheel's axes while Shift is
        // held), and one that missed the release of a Shift held when the
        // dialog opened would keep a phantom Shift until the window lost
        // focus (2026-11-07, a Movies list whose wheel went dead).
        if self.active
            && matches!(event, Event::Keyboard(_))
            && !matches!(event, Event::Keyboard(keyboard::Event::ModifiersChanged(_)))
        {
            return;
        }
        self.child.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.children().next().expect("the child's layout"),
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
        self.child.as_widget().mouse_interaction(
            &tree.children[0],
            layout.children().next().expect("the child's layout"),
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
        self.child.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout.children().next().expect("the child's layout"),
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
        if self.active {
            return;
        }
        self.child.as_widget_mut().operate(
            &mut tree.children[0],
            layout.children().next().expect("the child's layout"),
            renderer,
            operation,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.child.as_widget_mut().overlay(
            &mut tree.children[0],
            layout.children().next().expect("the child's layout"),
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message, Theme, Renderer> From<Barrier<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(barrier: Barrier<'a, Message, Theme, Renderer>) -> Self {
        Element::new(barrier)
    }
}
