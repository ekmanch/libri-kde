//! The New and Edit plan dialog with its linked hashtags view, and the
//! phone's D4 (remove from a plan) and D5 (delete a plan).

use std::rc::Rc;

use iced::widget::{Column, Row, button, column, container, row, space, stack, text};
use iced::{Background, Border, Center, Element, Fill, Padding};

use super::{Message, PlanForm};
use crate::app::{App, Message as AppMessage};
use crate::model::Plan;
use crate::plans::{self as rules};
use crate::tags::PickerState;
use crate::theme::{Tokens, font};
use crate::ui::{self, Align, ButtonKind, FocusExt, Icon, Picker, Popover};

fn msg(message: Message) -> AppMessage {
    AppMessage::Plans(message)
}

pub fn view<'a>(app: &'a App, form: &'a PlanForm) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    if let Some(tags) = &form.tag_view {
        return tag_view(app, form, tags, &tokens);
    }
    let title = if form.editing.is_some() {
        "Edit plan"
    } else {
        "New plan"
    };
    let editing = form.editing.as_deref();
    let editing = editing.and_then(|id| app.repo.library().plan(id));
    let mut body = Column::new().spacing(18);

    let name = ui::labeled(
        "Name",
        ui::text_field(
            "e.g. Halloween, Road trip Texas",
            &form.name,
            |n| msg(Message::Name(n)),
            font::REGULAR,
            &tokens,
        ),
        &tokens,
    );
    let mut year = column![
        label("Year", true, &tokens),
        ui::text_field(
            "2027",
            &form.year,
            |y| msg(Message::Year(y)),
            font::REGULAR,
            &tokens
        ),
    ]
    .spacing(6)
    .width(120);
    if !form.year_is_valid() {
        year = year.push(text("A four-digit year.").size(12.5).color(tokens.danger));
    }
    body = body.push(row![container(name).width(Fill), year].spacing(12));
    body = body.push(dates(app, form, &tokens));

    // Started says nothing of a plan that is finished, until it is
    // reopened.
    if editing.is_some_and(|plan| plan.finished.is_none()) {
        let help = if form.started {
            "Active. Stays active until you finish it, also after its end date."
        } else {
            "Not started. Turns on by itself when the plan's first date comes."
        };
        body = body.push(ui::setting_switch(
            "Started",
            help,
            form.started,
            &tokens,
            msg(Message::Started(!form.started)),
        ));
    }

    let mut chips = Row::new().spacing(6).align_y(Center);
    for tag in &form.tags {
        chips = chips.push(ui::removable_chip(
            format!("#{tag}"),
            None,
            None,
            &tokens,
            msg(Message::TagToggle(tag.clone())),
        ));
    }
    let open = if form.tags.is_empty() {
        "Choose from your tags"
    } else {
        "Edit tags"
    };
    chips = chips.push(ui::open_chip(open, &tokens, msg(Message::OpenTags)));
    body = body.push(
        column![
            label("Linked hashtags", true, &tokens),
            chips.wrap().vertical_spacing(6),
            help_text(
                "Adds an \"All\" view with everything in the library that has any of these tags. \
                 Leave empty for a free-form plan.",
                &tokens
            ),
        ]
        .spacing(8),
    );

    if let Some(season) = rules::season_for_tags(&form.tags) {
        let help = if form.seasonal {
            season.help()
        } else {
            "This plan looks like any other plan."
        };
        body = body.push(ui::setting_switch(
            "Seasonal theme",
            help,
            form.seasonal,
            &tokens,
            msg(Message::Seasonal(!form.seasonal)),
        ));
    }

    if form.editing.is_none() {
        body = body.push(start_with(app, form, &tokens));
    }

    let timeline_help = if form.timeline {
        "Entries sit on a timeline, each with a day or a period."
    } else {
        "A plain checklist without dates."
    };
    body = body.push(ui::setting_switch(
        "Timeline",
        timeline_help,
        form.timeline,
        &tokens,
        msg(Message::Timeline(!form.timeline)),
    ));

    let mut footer = Row::new().spacing(10).align_y(Center);
    if form.editing.is_some() {
        footer = footer.push(ui::labeled_button(
            "Delete plan",
            ButtonKind::Destructive,
            tokens,
            Some(msg(Message::DeletePlan)),
        ));
    }
    if let Some(plan) = editing {
        let finish = Message::Finish(plan.id.clone(), plan.finished.is_none());
        footer = footer.push(ui::labeled_button(
            rules::finish_label(plan),
            ButtonKind::Outline,
            tokens,
            Some(msg(finish)),
        ));
    }
    let save = if form.editing.is_some() {
        "Save"
    } else {
        "Create"
    };
    footer = footer
        .push(space::horizontal())
        .push(ui::labeled_button(
            "Cancel",
            ButtonKind::Outline,
            tokens,
            Some(msg(Message::Close)),
        ))
        .push(ui::labeled_button(
            save,
            ButtonKind::Primary,
            tokens,
            form.can_save().then(|| msg(Message::Save)),
        ));
    ui::dialog(
        title,
        ui::scroll(body).height(iced::Shrink),
        footer,
        560,
        &tokens,
        msg(Message::Close),
    )
}

/// "Dates (optional)": the plan's own dates as the plan header writes
/// them, or "Pick dates"; a click opens the range calendar under the
/// field, and the ✕ at its right end clears them.
fn dates<'a>(app: &'a App, form: &'a PlanForm, tokens: &Tokens) -> Element<'a, AppMessage> {
    let t = *tokens;
    let (value, color) = match form.when {
        Some(when) => (
            rules::format_when(when, rules::dates_year(form.year(), app.today)),
            tokens.text,
        ),
        None => ("Pick dates".to_owned(), tokens.sub),
    };
    let field = button(
        row![
            ui::icon(Icon::Calendar, 15.0, tokens.sub),
            text(value).size(15).color(color).width(Fill),
        ]
        .spacing(8)
        .align_y(Center)
        .height(Fill),
    )
    .width(Fill)
    .height(38)
    .padding(Padding::new(0.0).left(12).right(38))
    .on_press(msg(Message::ToggleDates))
    .style(move |_, _| button::Style {
        background: Some(Background::Color(t.field)),
        border: Border::default().rounded(8).width(1).color(t.line),
        ..button::Style::default()
    })
    .focusable(8.0, tokens);
    let calendar = form.when_open.then(|| {
        let picked = ui::calendar::calendar(
            form.shown_month(app.today),
            form.when,
            app.today,
            tokens.accent,
            tokens.on_accent,
            |day| msg(Message::PickDate(day)),
            |by| msg(Message::DatesMonth(by)),
            tokens,
        );
        let hint = if form.anchor.is_some() {
            "Click a later day for a period."
        } else {
            "Click a day, then a later one for a period."
        };
        let footer = row![
            text(hint).size(12).color(t.sub).width(Fill),
            ui::labeled_button(
                "Clear",
                ButtonKind::Text,
                t,
                form.when.is_some().then(|| msg(Message::ClearDates))
            ),
        ]
        .spacing(8)
        .align_y(Center);
        container(column![picked, footer].spacing(6).width(252))
            .padding(12)
            .style(move |_| ui::panel_style(&t, 12.0))
            .into()
    });
    let mut field = stack![field];
    if form.when.is_some() {
        // Over the field's right end, so the ✕ is a button of its own.
        field = field.push(
            container(ui::icon_button(
                Icon::Close,
                14.0,
                tokens,
                msg(Message::ClearDates),
            ))
            .align_right(Fill)
            .center_y(Fill)
            .padding(Padding::new(0.0).right(4)),
        );
    }
    let field = Popover::new(field, calendar)
        .align(Align::Start)
        .on_dismiss(msg(Message::ToggleDates));
    column![
        label("Dates", true, tokens),
        field,
        help_text(
            "When the plan runs. It starts by itself on the first day and stays active until \
             you finish it. Leave empty to use the titles' dates.",
            tokens
        ),
    ]
    .spacing(6)
    .into()
}

/// A field label, with "(optional)" in gray.
fn label<'a>(name: &'a str, optional: bool, tokens: &Tokens) -> Element<'a, AppMessage> {
    let mut label = Row::new()
        .spacing(4)
        .push(text(name).size(13).font(font::SEMIBOLD).color(tokens.text));
    if optional {
        label = label.push(text("(optional)").size(13).color(tokens.sub));
    }
    label.into()
}

fn help_text<'a>(value: &'a str, tokens: &Tokens) -> Element<'a, AppMessage> {
    text(value).size(12.5).color(tokens.sub).into()
}

/// Start with Empty or a copy of a plan, with the plans to pick from.
fn start_with<'a>(app: &'a App, form: &'a PlanForm, tokens: &Tokens) -> Element<'a, AppMessage> {
    let modes = [
        ("Empty", !form.copy, msg(Message::StartWith { copy: false })),
        (
            "Copy a plan",
            form.copy,
            msg(Message::StartWith { copy: true }),
        ),
    ];
    let mut column = Column::new()
        .spacing(8)
        .push(text("Start with").size(13).font(font::SEMIBOLD))
        .push(container(ui::segmented(modes, 32.0, tokens)).width(230));
    if form.copy {
        let sources =
            Column::with_children(app.repo.library().plans.iter().map(|plan| {
                source_row(plan, form.source.as_deref() == Some(&plan.id), app, tokens)
            }));
        let line = tokens.line;
        column = column.push(container(sources).padding(4).style(move |_| {
            container::Style::default().border(Border::default().rounded(10).width(1).color(line))
        }));
    }
    let help = if form.copy {
        "Entries you had not finished in that plan are copied in."
    } else {
        "You add entries yourself afterwards."
    };
    column.push(help_text(help, tokens)).into()
}

/// A plan to copy: a radio, its title and its state.
fn source_row<'a>(plan: &'a Plan, on: bool, app: &App, tokens: &Tokens) -> Element<'a, AppMessage> {
    let accent = tokens.accent;
    let ring = if on { tokens.accent } else { tokens.sub };
    let radio = container(
        container(space())
            .width(8)
            .height(8)
            .style(move |_| container::Style {
                background: on.then_some(Background::Color(accent)),
                border: Border::default().rounded(4),
                ..container::Style::default()
            }),
    )
    .center(16)
    .style(move |_| {
        container::Style::default().border(Border::default().rounded(8).width(2).color(ring))
    });
    button(
        row![
            radio,
            text(plan.title()).size(14).width(Fill),
            text(rules::state_label(plan, app.today))
                .size(12.5)
                .color(tokens.sub),
        ]
        .spacing(10)
        .align_y(Center)
        .height(Fill),
    )
    .width(Fill)
    .height(40)
    .padding([0, 10])
    .on_press(msg(Message::Source(plan.id.clone())))
    .style(ui::row_style(tokens, on, 7.0))
    .focusable(8.0, tokens)
}

/// The linked hashtags, drilled into from the form: the shared tag picker
/// with every group (Season open first), Clear, a summary and Done. A tag
/// is linked by name, whatever its categories.
fn tag_view<'a>(
    app: &'a App,
    form: &'a PlanForm,
    state: &'a PickerState,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let library = app.repo.library();
    let picker = Picker {
        state,
        groups: library
            .tags
            .iter()
            .map(|(&c, names)| (c, names.clone()))
            .collect(),
        counts: library.tag_counts().into_iter().collect(),
        categories_of: Box::new(|tag| library.categories_of(tag)),
        is_on: Box::new(|tag, _| form.tags.iter().any(|t| t == tag)),
        visible: Box::new(|_| true),
        long_group: crate::screens::library::long_group(app),
        with_menu: false,
        add_to: None,
        with_create: false,
        height: 400.0,
        map: Rc::new(|message| msg(Message::Picker(message))),
    };
    let form_title = if form.editing.is_some() {
        "Edit plan"
    } else {
        "New plan"
    };
    let heading = picker.header(
        "Linked hashtags",
        Some(form_title.to_owned()),
        Some(msg(Message::CloseTags)),
        msg(Message::Close),
        tokens,
    );
    let body = picker.body("Search tags", None, tokens);
    let summary = if form.tags.is_empty() {
        "No tags selected".to_owned()
    } else {
        let names: Vec<String> = form.tags.iter().map(|t| format!("#{t}")).collect();
        format!("{} selected: {}", form.tags.len(), names.join(", "))
    };
    let footer = ui::tag_picker::footer(
        "Clear",
        Some(msg(Message::TagClear)),
        summary,
        "Done".to_owned(),
        msg(Message::CloseTags),
        tokens,
    );
    ui::panel(heading, body, footer, 560, tokens)
}

/// D5: "Delete Halloween 2025?"
pub fn delete<'a>(app: &'a App, id: &str) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let Some(plan) = app.repo.library().plan(id) else {
        return space().into();
    };
    let note = match plan.items.len() {
        0 => "It has no entries yet.".to_owned(),
        1 => "Its entry stays in your library.".to_owned(),
        n => format!("Its {n} entries stay in your library."),
    };
    let body = column![
        text("The plan and its checkmarks are removed.").size(14),
        text(note).size(13).color(tokens.sub),
    ]
    .spacing(10);
    let footer = row![
        space::horizontal(),
        ui::labeled_button(
            "Cancel",
            ButtonKind::Outline,
            tokens,
            Some(msg(Message::Close))
        ),
        ui::labeled_button(
            "Delete plan",
            ButtonKind::Destructive,
            tokens,
            Some(msg(Message::ConfirmDeletePlan))
        ),
    ]
    .spacing(8);
    ui::dialog(
        format!("Delete {}?", plan.title()),
        body,
        footer,
        460,
        &tokens,
        msg(Message::Close),
    )
}

/// D4: "Remove Dracula?" from this plan, or delete it everywhere.
pub fn remove<'a>(app: &'a App, plan: &str, entry: &str) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let library = app.repo.library();
    let (Some(plan), Some(entry)) = (library.plan(plan), library.entry(entry)) else {
        return space().into();
    };
    let body = text(format!(
        "It is in the plan {} and in your library.",
        plan.title()
    ))
    .size(14);
    let wide =
        |label: &'a str, kind, message| ui::wide_button(label, kind, tokens, Some(msg(message)));
    let footer = column![
        wide(
            "Remove from this plan",
            ButtonKind::Neutral,
            Message::RemoveFromPlan
        ),
        wide(
            "Delete everywhere",
            ButtonKind::Destructive,
            Message::DeleteEverywhere
        ),
        wide("Cancel", ButtonKind::Text, Message::Close),
    ]
    .spacing(8)
    .width(Fill)
    .padding(Padding::new(0.0).top(4));
    ui::dialog(
        format!("Remove {}?", entry.title),
        body,
        footer,
        420,
        &tokens,
        msg(Message::Close),
    )
}
