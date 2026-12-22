//! One plan: the seasonal banner, the header (year menu, state, dates,
//! This plan or All, View, Edit plan, the panel button) and the progress
//! row, the same on both tabs so nothing moves between them; under them
//! the list (the checklist or the timeline, or on All everything with the
//! plan's tags) and the details panel, the library's: pinned beside the
//! list ("Add to this plan" or the All tab's glance while nothing is
//! selected) or a drawer over it while a title is open.

use std::time::Instant;

use iced::widget::{Column, Row, Space, button, column, container, row, space, stack, svg, text};
use iced::{Background, Border, Center, Element, Fill, FillPortion, Padding};

use super::overview::{card_style, footer, pill, plan_accent, progress};
use super::{Message, Page, Popup, glance};
use crate::app::{App, Message as AppMessage};
use crate::browse;
use crate::model::{Entry, EntryStatus, MediaType, Plan, PlanItem};
use crate::plans::{self as rules, Season, TimelineState};
use crate::screens::entry;
use crate::screens::library::menu::{self, Target};
use crate::screens::library::{self, Motion, Shown};
use crate::screens::shell::{self, shell};
use crate::theme::{self, Tokens, font};
use crate::ui::{self, Align, ButtonKind, FocusExt, Focusable, Icon, Popover, seasonal::Art};

fn msg(message: Message) -> AppMessage {
    AppMessage::Plans(message)
}

pub fn view<'a>(app: &'a App, plan: &'a Plan) -> Element<'a, AppMessage> {
    // Inside a seasonal plan the season's color is the accent.
    let base = app.tokens();
    let tokens = if super::shown_season(app, plan).is_some() {
        base.with_accent(plan_accent(app, plan, &base))
    } else {
        base
    };
    let on_collection = matches!(app.plans.page, Page::Collection(_));
    let season = super::shown_season(app, plan);

    // The banner and the header span the content's full width and never
    // move; the panel starts under them.
    let mut top = Column::new();
    if let Some(season) = season {
        top = top.push(banner(season, &tokens));
    }
    top = top
        .push(header(app, plan, on_collection, &tokens))
        .push(ui::rule(tokens.line.scale_alpha(0.5)));
    let style = app.plans.style(&plan.id, tokens.light);
    // The two tabs side by side, the list sliding between them as Music's
    // does between its tabs: the open tab is the live list, the other
    // passes as a still copy where it was left.
    let body = |all: bool| -> Element<'a, AppMessage> {
        let body = if all {
            collection(app, plan, style, &tokens)
        } else if plan.timeline {
            timeline(app, plan, style.covers, &tokens)
        } else {
            checklist(app, plan, style, &tokens)
        };
        container(body)
            .padding(Padding::new(28.0).top(20))
            .width(Fill)
            .into()
    };
    let live = ui::scroll(body(on_collection))
        .id(super::LIST_ID)
        .on_scroll(|viewport| msg(Message::Scrolled(viewport.absolute_offset().y)))
        .height(Fill);
    let lists = library::soon::sliding_in(
        super::list_width(app),
        app.scale,
        app.plans.tab_slide.as_ref(),
        usize::from(on_collection),
        2,
        live.into(),
        |tab| ui::scrolled(body(tab == 1), app.plans.tab_scroll[tab]).into(),
    );
    let list = column![lists, footer(app)];
    // Unpinned, the details slide in as a drawer over the list's right
    // side; the layer is there either way, so the list keeps its place in
    // the tree. Pinned, only the list and the footer narrow for the panel.
    let pinned = !app.plans.unpinned;
    let over = if pinned { None } else { drawer(app, plan) };
    let under = stack![list, over.unwrap_or_else(|| space().into())];
    let mut lower = row![container(under).width(Fill)];
    if pinned {
        lower = lower.push(side(app, plan, on_collection, style.covers, &tokens));
    }
    shell(app, column![top, lower])
}

/// The pinned panel, as wide on both tabs: the selected title's details,
/// else "Add to this plan" on This plan and the glance on All.
fn side<'a>(
    app: &'a App,
    plan: &'a Plan,
    on_collection: bool,
    covers: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let selected = app
        .plans
        .selected
        .as_deref()
        .and_then(|id| app.repo.library().entry(id));
    let content = match selected {
        Some(entry) => entry::details::view(app, entry, Some(plan)),
        None if on_collection => glance::view(app, plan, *tokens),
        None => pool(app, plan, covers, tokens),
    };
    container(content)
        .width(entry::details::WIDTH)
        .height(Fill)
        .into()
}

/// The drawer over the list while a title is open and the panel is
/// unpinned: the library's, with its pin, its ✕ and its slide.
fn drawer<'a>(app: &'a App, plan: &'a Plan) -> Option<Element<'a, AppMessage>> {
    let now = Instant::now();
    let library = app.repo.library();
    let selected = || library.entry(app.plans.selected.as_deref()?);
    let (entry, progress) = match &app.plans.motion {
        Motion::Still => (selected()?, 1.0),
        Motion::Opening(slide) => (selected()?, slide.progress(now)),
        Motion::Closing(slide, Shown::Entry(id)) => (library.entry(id)?, 1.0 - slide.progress(now)),
        Motion::Closing(..) => return None,
    };
    Some(library::drawer_face(
        entry::details::view(app, entry, Some(plan)),
        progress,
        Some(msg(Message::TogglePanel)),
        msg(Message::ClosePanel),
        &app.tokens(),
    ))
}

/// The 120 px strip: its own row, nothing on top of it but Halloween's
/// cobweb in the corner.
fn banner<'a>(season: Season, tokens: &Tokens) -> Element<'a, AppMessage> {
    let art = ui::seasonal::art(season, Art::Banner, Fill, 120, tokens);
    if season != Season::Halloween {
        return art;
    }
    let web = svg::Svg::new(ui::seasonal::handle(season, Art::Web, tokens))
        .width(120)
        .height(110)
        .opacity(0.4_f32);
    stack![art, container(web).width(Fill).align_right(Fill)]
        .height(120)
        .into()
}

fn header<'a>(
    app: &'a App,
    plan: &'a Plan,
    on_collection: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let state = &app.plans;
    let library = app.repo.library();
    let season = super::shown_season(app, plan);
    let ink_sub = tokens.sub;
    let crumb = row![
        button(text("All plans").size(13))
            .padding(0)
            .on_press(msg(Message::ShowOverview))
            .style(move |_, _| button::Style {
                text_color: ink_sub,
                ..button::Style::default()
            })
            .focusable(4.0, tokens),
        text("›").size(13).color(tokens.sub),
        text(plan.title()).size(13).color(tokens.sub),
    ]
    .spacing(6);

    // What the title row needs, to know when the actions get their own
    // row: the same on both tabs, since nothing in it differs.
    let mut needed = 2.0 * 28.0;
    let mut title = Row::new().spacing(12).align_y(Center);
    if let Some(season) = season {
        title = title.push(ui::seasonal::art(season, Art::Icon, 34, 34, tokens));
        needed += 34.0 + 12.0;
    }
    title = title.push(text(&plan.name).size(30).font(font::EXTRABOLD));
    needed += ui::text_width(&plan.name, 30.0, font::EXTRABOLD) + 12.0;
    if let Some(year) = plan.year {
        title = title.push(year_menu(app, plan, year, on_collection, tokens));
        needed += 12.0 + ui::text_width(&year.to_string(), 17.0, font::SEMIBOLD) + 4.0 + 15.0 + 8.0;
        needed += 12.0;
    }
    let state_label = rules::plan_state(plan, app.today).label();
    title = title.push(pill(state_label, tokens));
    needed += ui::text_width(state_label, 12.0, font::SEMIBOLD) + 20.0 + 12.0;
    let dates = rules::date_span(plan)
        .map(|s| rules::format_when(s, plan.year))
        .unwrap_or_default();
    needed += ui::text_width(&dates, 13.0, font::REGULAR) + 12.0;
    title = title.push(ui::figure(dates, 13.0, tokens.sub));
    // The scope tabs, View, Edit plan and the panel button: beside the
    // title, or on a row of their own when the window is narrow.
    let mut actions = Row::new().spacing(12).align_y(Center);
    if !plan.tags.is_empty() {
        let scope = [
            (
                "This plan",
                !on_collection,
                msg(Message::ShowPlan(plan.id.clone())),
            ),
            (
                "All",
                on_collection,
                msg(Message::ShowCollection(plan.id.clone())),
            ),
        ];
        actions = actions.push(container(ui::segmented(scope, 32.0, tokens)).width(200));
        needed += 200.0 + 12.0;
    }
    let view_button = ui::menu_button(
        Some(Icon::Sliders),
        text("View"),
        None,
        state.popup == Some(Popup::View),
        tokens,
        msg(Message::TogglePopup(Popup::View)),
    );
    let view_popover =
        (state.popup == Some(Popup::View)).then(|| view_options(app, plan, on_collection, tokens));
    actions = actions
        .push(
            Popover::new(view_button, view_popover)
                .align(Align::End)
                .on_dismiss(msg(Message::ClosePopup)),
        )
        .push(ui::labeled_button(
            "Edit plan",
            ButtonKind::Outline,
            *tokens,
            Some(msg(Message::EditPlan)),
        ))
        .push(library::toggle_button(
            !state.unpinned,
            tokens,
            msg(Message::TogglePanel),
        ));
    needed += ACTIONS_WIDTH;
    let narrow = shell::content_width(app, 0.0) < needed;
    let mut header = Column::new().spacing(12).push(crumb);
    if narrow {
        header = header.push(title).push(row![space::horizontal(), actions]);
    } else {
        header = header.push(title.push(space::horizontal()).push(actions));
    }
    let linked = if plan.tags.is_empty() {
        "No tag".to_owned()
    } else {
        format!(
            "Linked to {} · {} tagged",
            plan.tags
                .iter()
                .map(|t| format!("#{t}"))
                .collect::<Vec<_>>()
                .join(", "),
            rules::collection(plan, library).len()
        )
    };
    header = header.push(
        row![
            progress_with_marker(app, plan, tokens),
            text(rules::progress_label(plan))
                .size(14)
                .font(font::SEMIBOLD),
            text(linked).size(13).color(tokens.sub),
        ]
        .spacing(14)
        .align_y(Center)
        .padding(Padding::new(0.0).top(4)),
    );
    let top = if season.is_some() { 8.0 } else { 20.0 };
    container(header)
        .padding(Padding::new(28.0).top(top).bottom(16))
        .into()
}

/// About what View, Edit plan and the panel button take in the title row,
/// with the gaps between them.
const ACTIONS_WIDTH: f32 = 96.0 + 12.0 + 92.0 + 12.0 + 38.0;

/// The year chip: the other years of the same plan, then "New year…",
/// which copies this plan to the year after.
fn year_menu<'a>(
    app: &'a App,
    plan: &'a Plan,
    year: i32,
    on_collection: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let open = app.plans.popup == Some(Popup::Year);
    let tokens_copy = *tokens;
    let chip = button(
        row![
            text(year.to_string()).size(17).font(font::SEMIBOLD),
            ui::icon(Icon::ChevronDown, 15.0, tokens.text)
        ]
        .spacing(4)
        .align_y(Center)
        .height(Fill),
    )
    .height(34)
    .padding(Padding::new(0.0).left(12).right(8))
    .on_press(msg(Message::TogglePopup(Popup::Year)))
    .style(move |_, _| button::Style {
        background: open.then_some(Background::Color(tokens_copy.selection)),
        text_color: tokens_copy.text,
        border: Border::default()
            .rounded(17)
            .width(1)
            .color(tokens_copy.line),
        ..button::Style::default()
    })
    .focusable(8.0, tokens);
    let menu = open.then(|| {
        let library = app.repo.library();
        let mut items = Column::new();
        for other in rules::plan_years(library, plan) {
            let label = other.year.map(|y| y.to_string()).unwrap_or_default();
            let state = rules::plan_state(other, app.today).label();
            items = items.push(
                button(
                    row![
                        text(label).size(14).font(font::SEMIBOLD).width(Fill),
                        text(state).size(12).color(tokens.sub)
                    ]
                    .align_y(Center)
                    .height(Fill),
                )
                .width(Fill)
                .height(36)
                .padding([0, 10])
                // Another year opens on the tab this one is on.
                .on_press(msg(if on_collection && !other.tags.is_empty() {
                    Message::ShowCollection(other.id.clone())
                } else {
                    Message::ShowPlan(other.id.clone())
                }))
                .style(ui::menu_item_style(tokens, other.id == plan.id))
                .focusable(ui::MENU_ROW_RADIUS, tokens),
            );
        }
        let ink = tokens.ink;
        let style = ui::menu_item_style(tokens, false);
        items = items.push(ui::rule(tokens.line)).push(
            button(
                text("New year…")
                    .size(14)
                    .font(font::SEMIBOLD)
                    .height(Fill)
                    .align_y(Center),
            )
            .width(Fill)
            .height(36)
            .padding([0, 10])
            .on_press(msg(Message::NewYear))
            .style(move |theme, status| button::Style {
                text_color: ink,
                ..style(theme, status)
            })
            .focusable(ui::MENU_ROW_RADIUS, tokens),
        );
        let tokens = *tokens;
        container(items.spacing(2))
            .width(180)
            .padding(6)
            .style(move |_| ui::panel_style(&tokens, 12.0))
            .into()
    });
    Popover::new(chip, menu)
        .align(Align::Start)
        .on_dismiss(msg(Message::ClosePopup))
        .into()
}

/// The View popover: layout (a plan), sections, entries.
fn view_options<'a>(
    app: &'a App,
    plan: &'a Plan,
    on_collection: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let tokens = &tokens.in_menu();
    let style = app.plans.style(&plan.id, tokens.light);
    let group =
        |label: &str, options: [(&'a str, bool, AppMessage); 2]| -> Element<'a, AppMessage> {
            column![
                ui::section_header(label, tokens),
                ui::segmented(options, 32.0, tokens)
            ]
            .spacing(7)
            .into()
        };
    let mut panel = Column::new().spacing(14);
    if !on_collection {
        panel = panel.push(group(
            "Layout",
            [
                (
                    "Checklist",
                    !plan.timeline,
                    msg(Message::SetTimeline(false)),
                ),
                ("Timeline", plan.timeline, msg(Message::SetTimeline(true))),
            ],
        ));
    }
    panel = panel
        .push(group(
            "Sections",
            [
                ("Plain", !style.cards, msg(Message::SetCards(false))),
                ("Cards", style.cards, msg(Message::SetCards(true))),
            ],
        ))
        .push(group(
            "Entries",
            [
                ("Text", !style.covers, msg(Message::SetCovers(false))),
                ("With covers", style.covers, msg(Message::SetCovers(true))),
            ],
        ))
        .push(
            text("Remembered per plan. Seasonal touches are in Settings.")
                .size(12)
                .color(tokens.sub),
        );
    let tokens = *tokens;
    container(panel)
        .width(300)
        .padding(14)
        .style(move |_| ui::panel_style(&tokens, 12.0))
        .into()
}

/// The progress bar, with the season's marker riding on it.
fn progress_with_marker<'a>(app: &App, plan: &Plan, tokens: &Tokens) -> Element<'a, AppMessage> {
    // The bar and the marker share one height and both center in it.
    const HEIGHT: f32 = 22.0;
    let bar = container(progress(plan, tokens.progress, 8.0, tokens)).center_y(HEIGHT);
    let marker = match super::shown_season(app, plan) {
        Some(Season::Halloween) => Icon::MarkerGhost,
        Some(Season::Christmas) => Icon::MarkerStar,
        None => return bar.width(Fill).into(),
    };
    let total = plan.items.len().max(1);
    let done = rules::done_count(plan);
    // FillPortion splits the bar; the marker sits at the end of the done
    // part, flush with the bar's left end at 0 and its right end at 100.
    let before = u16::try_from(done * 100 / total).unwrap_or(100);
    let mut marker_row = Row::new().height(HEIGHT).align_y(Center);
    if before > 0 {
        marker_row = marker_row.push(Space::new().width(FillPortion(before)));
    }
    marker_row = marker_row.push(ui::marker(marker, 17.0));
    if before < 100 {
        marker_row = marker_row.push(Space::new().width(FillPortion(100 - before)));
    }
    stack![bar, marker_row].width(Fill).into()
}

/// The checklist: one section per type, in two columns.
fn checklist<'a>(
    app: &'a App,
    plan: &'a Plan,
    style: super::Style,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let library = app.repo.library();
    let sections: Vec<Element<'a, AppMessage>> = MediaType::ALL
        .into_iter()
        .filter_map(|media| {
            let items: Vec<(&PlanItem, &Entry)> = plan
                .items
                .iter()
                .filter_map(|item| library.entry(&item.entry).map(|e| (item, e)))
                .filter(|(_, e)| e.media == media)
                .collect();
            if items.is_empty() {
                return None;
            }
            let done = items.iter().filter(|(i, _)| i.done).count();
            let rows = items
                .iter()
                .map(|&(item, entry)| plan_row(app, item, entry, style.covers, tokens));
            Some(section(
                media,
                format!("{done}/{}", items.len()),
                Column::with_children(rows),
                style.cards,
                tokens,
            ))
        })
        .collect();
    if sections.is_empty() {
        return ui::empty_state(
            Icon::Document,
            "Nothing in this plan yet".into(),
            "Add entries from the list on the right.".into(),
            None,
            tokens,
        );
    }
    two_columns(sections)
}

/// Sections into two columns, filled alternately.
fn two_columns(sections: Vec<Element<'_, AppMessage>>) -> Element<'_, AppMessage> {
    let (mut left, mut right) = (
        Column::new().spacing(22).width(Fill),
        Column::new().spacing(22).width(Fill),
    );
    for (index, section) in sections.into_iter().enumerate() {
        if index % 2 == 0 {
            left = left.push(section);
        } else {
            right = right.push(section);
        }
    }
    row![left, right].spacing(28).into()
}

/// A type's section: its name with the count (in the type's color on the
/// dark themes), then the rows.
fn section<'a>(
    media: MediaType,
    count: String,
    rows: Column<'a, AppMessage>,
    cards: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let heading = row![
        text(media.label())
            .size(18)
            .font(font::EXTRABOLD)
            .color(tokens.type_text(media)),
        ui::figure(count, 12.0, tokens.sub),
    ]
    .spacing(8)
    .align_y(iced::alignment::Vertical::Bottom)
    .padding(Padding::new(0.0).left(4).right(4).bottom(6));
    let body = column![heading, rows];
    let tokens = *tokens;
    if cards {
        container(body)
            .width(Fill)
            .padding(Padding::new(18.0).top(16).bottom(8))
            .style(move |_| card_style(&tokens, 14.0))
            .into()
    } else {
        body.width(Fill).into()
    }
}

/// The round tick in the plan's accent.
fn tick<'a>(
    done: bool,
    size: f32,
    tokens: &Tokens,
    on_press: AppMessage,
) -> Element<'a, AppMessage> {
    let tokens = *tokens;
    let mark: Element<'a, AppMessage> = if done {
        ui::icon(Icon::Check, size * 0.55, tokens.on_accent)
    } else {
        Space::new().into()
    };
    button(container(mark).center(Fill))
        .width(size)
        .height(size)
        .padding(0)
        .on_press(on_press)
        .style(move |_, _| button::Style {
            background: done.then_some(Background::Color(tokens.accent)),
            border: Border::default()
                .rounded(size / 2.0)
                .width(2)
                .color(if done { tokens.accent } else { tokens.sub }),
            ..button::Style::default()
        })
        .focusable(size / 2.0, &tokens)
}

/// A row's cover, `width` wide: a poster, or an album's square.
fn cover<'a>(app: &App, entry: &Entry, width: f32) -> Element<'a, AppMessage> {
    let tint = theme::cover_color(&entry.id);
    ui::cover::thumb(app.artwork.cover(entry), tint, width, entry.media, 5.0)
}

/// A checklist row: the tick, an optional cover, the title over the year
/// (and "in progress"), and Rewatch for a repeat. A click opens the
/// details.
fn plan_row<'a>(
    app: &'a App,
    item: &'a PlanItem,
    entry: &'a Entry,
    covers: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let mut sub = entry.year().map(|y| y.to_string()).unwrap_or_default();
    if entry.status == EntryStatus::InProgress && !item.done {
        sub.push_str(" · in progress");
    }
    let mut content = Row::new().spacing(12).align_y(Center).push(tick(
        item.done,
        24.0,
        tokens,
        msg(Message::ToggleDone(entry.id.clone())),
    ));
    if covers {
        content = content.push(cover(app, entry, 38.0));
    }
    content = content.push(
        column![
            text(&entry.title)
                .size(15)
                .font(font::SEMIBOLD)
                .color(if item.done { tokens.sub } else { tokens.text })
                .wrapping(text::Wrapping::None),
            text(sub).size(12.5).font(font::ITALIC).color(tokens.sub),
        ]
        .spacing(1)
        .width(Fill),
    );
    if item.repeat {
        content = content.push(
            text(rules::repeat_label(entry.media))
                .size(12)
                .color(tokens.sub),
        );
    }
    let selected = app.plans.selected.as_deref() == Some(entry.id.as_str());
    let line = button(content)
        .width(Fill)
        .padding([6, 4])
        .on_press(msg(Message::Select(entry.id.clone())))
        .style(row_look(app, entry, selected, tokens))
        .focusable(8.0, tokens);
    row_place(
        entry,
        column![
            with_menu(app, entry, line),
            ui::rule(tokens.line.scale_alpha(0.5)),
        ],
    )
}

/// A row with the right-click menu of its entry on this plan page.
fn with_menu<'a>(
    app: &App,
    entry: &Entry,
    row: Element<'a, AppMessage>,
) -> Element<'a, AppMessage> {
    match app.plans.plan_id() {
        Some(plan) => menu::area(
            Target::PlanRow {
                plan: plan.to_owned(),
                entry: entry.id.clone(),
            },
            row,
        ),
        None => row,
    }
}

/// The row under its id, so the Menu key finds where it is.
fn row_place<'a>(
    entry: &Entry,
    row: impl Into<Element<'a, AppMessage>>,
) -> Element<'a, AppMessage> {
    container(row).id(super::row_id(&entry.id)).into()
}

/// A row's fills: the selection gray when selected, and the hover fill
/// for as long as the right-click menu is open on it.
fn row_look(
    app: &App,
    entry: &Entry,
    selected: bool,
    tokens: &Tokens,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style + use<> {
    let marked = !selected && app.library.menu_on_plan_row(&entry.id);
    let base = ui::row_style(tokens, selected, 8.0);
    let hover = tokens.hover;
    move |theme, status| {
        let mut style = base(theme, status);
        if marked {
            style.background = Some(Background::Color(hover));
        }
        style
    }
}

/// The timeline: one row per bucket, the date on the left, a rail filled
/// up to today, and the items as small cards.
fn timeline<'a>(
    app: &'a App,
    plan: &'a Plan,
    covers: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let library = app.repo.library();
    let groups = rules::timeline(plan, library, app.today);
    if groups.is_empty() {
        return ui::empty_state(
            Icon::Calendar,
            "Nothing on the timeline yet".into(),
            "Add entries, then give each a day or a period in its details.".into(),
            None,
            tokens,
        );
    }
    let rows = groups.into_iter().map(|group| {
        let reached = matches!(group.state, TimelineState::Past | TimelineState::Current);
        let (rail, dot) = if reached {
            (tokens.accent, tokens.accent)
        } else {
            (tokens.line, tokens.raised)
        };
        let date = column![
            text(group.title.clone())
                .size(13)
                .font(font::SEMIBOLD)
                .color(if reached { tokens.text } else { tokens.sub }),
            ui::figure(group.dates.clone(), 12.0, tokens.sub),
        ]
        .spacing(2)
        .align_x(iced::alignment::Horizontal::Right)
        .width(120)
        .padding(Padding::new(0.0).top(12));
        // The rail stops 3 px short of the marker on both sides. A ring in
        // the content color over an unbroken rail did the same on the
        // opaque themes, but Glass's see-through content drew it as a
        // dark ring with the rail showing through.
        let line = |height: iced::Length| {
            container(
                container(Space::new())
                    .width(3)
                    .height(Fill)
                    .style(move |_| container::background(rail)),
            )
            .center_x(22)
            .height(height)
        };
        let marker = container(ui::dot(dot, 7.0, 3.5)).center_x(22).center_y(13);
        let track = column![line(14.into()), marker, line(Fill)]
            .width(22)
            .height(Fill);
        let items = Column::with_children(group.items.iter().filter_map(|item| {
            let entry = library.entry(&item.entry)?;
            Some(timeline_item(app, item, entry, covers, tokens))
        }))
        .spacing(6)
        .padding([6, 0])
        .width(Fill);
        row![date, track, items]
            .spacing(14)
            .height(iced::Shrink)
            .into()
    });
    Column::with_children(rows).into()
}

fn timeline_item<'a>(
    app: &'a App,
    item: &'a PlanItem,
    entry: &'a Entry,
    covers: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let when = item
        .when
        .map(|w| rules::format_when(w, None))
        .unwrap_or_default();
    let mut content = Row::new().spacing(12).align_y(Center);
    if covers {
        content = content.push(cover(app, entry, 30.0));
    }
    content = content
        .push(ui::dot(tokens.type_color(entry.media), 8.0, 3.0))
        .push(
            text(&entry.title)
                .size(15)
                .font(font::SEMIBOLD)
                .color(if item.done { tokens.sub } else { tokens.text })
                .width(Fill),
        )
        .push(text(when).size(12.5).font(font::ITALIC).color(tokens.sub))
        .push(tick(
            item.done,
            22.0,
            tokens,
            msg(Message::ToggleDone(entry.id.clone())),
        ));
    let selected = app.plans.selected.as_deref() == Some(entry.id.as_str());
    let tokens = *tokens;
    let look = row_look(app, entry, selected, &tokens);
    let line = button(content)
        .width(Fill)
        .padding([8, 12])
        .on_press(msg(Message::Select(entry.id.clone())))
        .style(move |theme, status| {
            let mut style = look(theme, status);
            if style.background.is_none() {
                style.background = Some(Background::Color(theme::card_background(&tokens)));
            }
            style
        })
        .focusable(8.0, &tokens);
    row_place(entry, with_menu(app, entry, line))
}

/// All of the plan's tags: by type, every row ending in the same button,
/// a ✓ for a title in the plan and a + for one outside it. A click on a
/// row opens its details; the button only takes out or adds.
fn collection<'a>(
    app: &'a App,
    plan: &'a Plan,
    style: super::Style,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let sections: Vec<Element<'a, AppMessage>> = collection_sections(app, plan)
        .into_iter()
        .map(|(media, entries)| {
            let rows = entries.iter().map(|entry| {
                let in_plan = plan.item_for(&entry.id).is_some();
                let status = browse::status_label(Some(entry.media), entry.status);
                let sub = format!(
                    "{} · {}",
                    browse::kind_label(entry),
                    entry.year().map(|y| y.to_string()).unwrap_or_default()
                );
                let mut content = Row::new().spacing(12).align_y(Center);
                if style.covers {
                    content = content.push(cover(app, entry, 38.0));
                }
                content = content
                    .push(
                        column![
                            text(&entry.title)
                                .size(15)
                                .font(font::SEMIBOLD)
                                .wrapping(text::Wrapping::None),
                            text(sub).size(12.5).font(font::ITALIC).color(tokens.sub),
                        ]
                        .spacing(1)
                        .width(Fill),
                    )
                    .push(text(status).size(12).color(tokens.sub));
                content = content.push(if in_plan {
                    ui::tooltip(
                        in_plan_toggle(tokens, msg(Message::DropItem(entry.id.clone()))),
                        format!("Remove from {}", plan.title()),
                        tokens,
                    )
                } else {
                    ui::tooltip(
                        plus(tokens, 28.0, msg(Message::AddItem(entry.id.clone()))),
                        format!("Add to {}", plan.title()),
                        tokens,
                    )
                });
                let selected = app.plans.selected.as_deref() == Some(entry.id.as_str());
                let line = button(content)
                    .width(Fill)
                    .padding([6, 4])
                    .on_press(msg(Message::Select(entry.id.clone())))
                    .style(row_look(app, entry, selected, tokens))
                    .focusable(8.0, tokens);
                row_place(
                    entry,
                    column![
                        with_menu(app, entry, line),
                        ui::rule(tokens.line.scale_alpha(0.5))
                    ],
                )
            });
            section(
                media,
                entries.len().to_string(),
                Column::with_children(rows),
                style.cards,
                tokens,
            )
        })
        .collect();
    two_columns(sections)
}

/// The collection's rows as it lists them: a section for each type that
/// has any.
pub(super) fn collection_sections<'a>(
    app: &'a App,
    plan: &Plan,
) -> Vec<(MediaType, Vec<&'a Entry>)> {
    let all = rules::collection(plan, app.repo.library());
    MediaType::ALL
        .into_iter()
        .map(|media| {
            let entries: Vec<&Entry> = all.iter().copied().filter(|e| e.media == media).collect();
            (media, entries)
        })
        .filter(|(_, entries)| !entries.is_empty())
        .collect()
}

/// The rows of "Add to this plan": the plan's pool, or with a search what
/// it finds in the whole library, the first forty.
pub(super) fn pool_entries<'a>(app: &'a App, plan: &Plan) -> Vec<&'a Entry> {
    let library = app.repo.library();
    let query = app.plans.pool_query.trim().to_lowercase();
    let mut entries: Vec<&Entry> = if query.is_empty() {
        rules::pool(plan, library)
    } else {
        library
            .entries
            .iter()
            .filter(|e| plan.item_for(&e.id).is_none() && browse::matches_search(e, &query))
            .collect()
    };
    entries.truncate(POOL_ROWS);
    entries
}

/// How many rows "Add to this plan" lists.
const POOL_ROWS: usize = 40;

/// An outlined +, `size` px: 30 in "Add to this plan", 28 on All.
fn plus<'a>(tokens: &Tokens, size: f32, on_press: AppMessage) -> Element<'a, AppMessage> {
    let tokens = *tokens;
    let radius = (size / 4.0).round();
    button(container(ui::icon(Icon::Plus, 14.0, tokens.text)).center(Fill))
        .width(size)
        .height(size)
        .padding(0)
        .on_press(on_press)
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered)
                .then_some(Background::Color(tokens.hover)),
            border: Border::default()
                .rounded(radius)
                .width(1)
                .color(tokens.line),
            ..button::Style::default()
        })
        .focusable(radius, &tokens)
}

/// The All tab's ✓ on a title in the plan, where the others have their
/// +: the check on the sidebar's selection tint. A click takes the title
/// out of the plan; the pointer over it only brightens the fill.
fn in_plan_toggle<'a>(tokens: &Tokens, on_press: AppMessage) -> Element<'a, AppMessage> {
    let tokens = *tokens;
    button(container(ui::icon(Icon::Check, 12.0, tokens.text)).center(Fill))
        .width(28)
        .height(28)
        .padding(0)
        .on_press(on_press)
        .style(move |_, status| {
            let fill = match status {
                button::Status::Hovered | button::Status::Pressed => {
                    theme::mix_white(tokens.nav_selected, 0.08)
                }
                _ => tokens.nav_selected,
            };
            button::Style {
                background: Some(Background::Color(fill)),
                border: Border::default().rounded(7),
                ..button::Style::default()
            }
        })
        .focusable(7.0, &tokens)
}

/// Undo's padding and corners in the toast, the same at rest as under the
/// pointer, so nothing moves when its fill shows.
const UNDO_PAD: [f32; 2] = [6.0, 10.0];
const UNDO_RADIUS: f32 = 7.0;
/// The toast's distance from the window's foot, and the least it keeps
/// from the sides of the plan's content.
const TOAST_FOOT: f32 = 36.0;
const TOAST_SIDE: f32 = 28.0;

/// The Undo toast at the foot of the plan screen, in the middle of the
/// plan's content (beside the pinned panel, not under it): what was
/// removed, cut short where there is no room for it, and Undo in the
/// link color, with a menu row's fill and the hand under the pointer.
pub(super) fn toast<'a>(app: &'a App) -> Element<'a, AppMessage> {
    let Some(toast) = &app.plans.toast else {
        return space().into();
    };
    let tokens = app.tokens();
    let undo = button(text("Undo").size(14).font(font::SEMIBOLD))
        .padding(UNDO_PAD)
        .on_press(msg(Message::Undo))
        .style(move |_, status| undo_style(&tokens, status));
    let undo = Focusable::new(undo, tokens.accent, UNDO_RADIUS).hand();
    let card = theme::toast_card(&tokens);
    // The design's padding, inside the 1 px edge.
    let edge = 1.0;
    let padding = Padding::new(8.0 + edge).left(18.0 + edge);
    let gap = 10.0;
    let content = match app.plans.page {
        Page::Overview => shell::content_width(app, 0.0),
        Page::Plan(_) | Page::Collection(_) => super::list_width(app),
    };
    let undo_width = ui::text_width("Undo", 14.0, font::SEMIBOLD) + 2.0 * UNDO_PAD[1];
    let around = padding.left + padding.right + gap + undo_width + 2.0 * TOAST_SIDE;
    let (words, _) = ui::clamp(
        &toast.text,
        14.0,
        1.3,
        font::REGULAR,
        (content - around).max(0.0),
        1,
    );
    let panel = container(
        row![
            text(words)
                .size(14)
                .color(tokens.text)
                .wrapping(text::Wrapping::None),
            undo
        ]
        .spacing(gap)
        .align_y(Center),
    )
    .padding(padding)
    .style(move |_| container::Style {
        background: Some(Background::Color(card.background)),
        border: Border::default().rounded(10).width(edge).color(card.edge),
        shadow: card.shadow,
        ..container::Style::default()
    });
    let beside = shell::content_width(app, 0.0) - content;
    container(panel)
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .align_bottom(Fill)
        .padding(
            Padding::new(0.0)
                .left(shell::SIDEBAR_WIDTH)
                .right(beside)
                .bottom(TOAST_FOOT),
        )
        .into()
}

/// The toast's Undo: no fill at rest, a menu row's under the pointer and
/// a step darker while pressed.
fn undo_style(tokens: &Tokens, status: button::Status) -> button::Style {
    let fill = match status {
        button::Status::Hovered => Some(tokens.selection),
        button::Status::Pressed => Some(tokens.selection_pressed()),
        _ => None,
    };
    button::Style {
        background: fill.map(Background::Color),
        text_color: tokens.ink,
        border: Border::default().rounded(UNDO_RADIUS),
        ..button::Style::default()
    }
}

/// "Add to this plan": entries with the plan's tags not in it yet (wanted
/// titles for a plan without tags); a search looks at the whole library.
fn pool<'a>(
    app: &'a App,
    plan: &'a Plan,
    covers: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let entries = pool_entries(app, plan);
    let help = if plan.tags.is_empty() {
        "This plan has no tag, so here are titles you marked Want.".to_owned()
    } else {
        let tags: Vec<String> = plan.tags.iter().map(|t| format!("#{t}")).collect();
        format!(
            "Tagged {}, not in the plan yet. Use + to add one.",
            tags.join(" or ")
        )
    };
    let rows = Column::with_children(entries.into_iter().map(|entry| {
        let mut content = Row::new().spacing(10).align_y(Center);
        if covers {
            content = content.push(cover(app, entry, 28.0));
        }
        let sub = format!(
            "{} · {}",
            browse::kind_label(entry),
            entry.year().map(|y| y.to_string()).unwrap_or_default()
        );
        content = content
            .push(ui::dot(tokens.type_color(entry.media), 8.0, 3.0))
            .push(
                column![
                    text(&entry.title)
                        .size(14)
                        .font(font::SEMIBOLD)
                        .wrapping(text::Wrapping::None),
                    text(sub).size(12).color(tokens.sub),
                ]
                .width(Fill)
                .clip(true),
            )
            .push(plus(tokens, 30.0, msg(Message::AddItem(entry.id.clone()))));
        column![
            container(content).padding([6, 0]),
            ui::rule(tokens.line.scale_alpha(0.5))
        ]
        .into()
    }));
    container(
        column![
            column![
                text("Add to this plan").size(19).font(font::EXTRABOLD),
                text(help).size(13).color(tokens.sub),
            ]
            .spacing(4),
            ui::search_field(
                "Filter or search whole library",
                &app.plans.pool_query,
                |q| msg(Message::PoolQuery(q)),
                None,
                None,
                None,
                tokens
            ),
            ui::scroll(rows).height(Fill),
        ]
        .spacing(14),
    )
    .height(Fill)
    .padding([22, 20])
    .into()
}
