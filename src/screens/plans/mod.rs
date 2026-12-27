//! Plans: the overview ("All plans"), one plan as a checklist or a
//! timeline, its All tab (everything with the plan's tags), the details
//! panel beside them and the New and Edit plan dialog.

mod form;
mod glance;
mod overview;
mod plan;

pub use overview::{plan_accent, plan_progress};

use std::collections::HashMap;
use std::time::Instant;

use iced::mouse::ScrollDelta;
use iced::widget::{operation, scrollable};
use iced::{Element, Task};

use super::library::soon::WheelGesture;
use super::library::{self, Motion, Shown, SliceSlide};
use super::undo::{self, Undo};
use crate::animation::{Easing, Slide, Spring};
use crate::app::{App, KeyPress, Message as AppMessage};
use crate::artwork::Wants;
use crate::history::Direction;
use crate::model::{Date, EntryStatus, MediaType, Plan, PlanItem, PlanWhen, Season, TagCategory};
use crate::plans::{self as rules, PlanState};
use crate::repo::Operation;
use crate::tags::{self, PickerMessage, PickerState};
use crate::ui;

/// What the Plans screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Overview,
    Plan(String),
    /// The plan's All tab: everything with its tags.
    Collection(String),
}

/// How a plan's sections look, remembered per plan on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    /// Sections as cards rather than plain.
    pub cards: bool,
    pub covers: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Popup {
    Year,
    View,
}

/// A "See all" popover over the All tab's panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlancePop {
    /// What's left: every item not done.
    Left,
    /// By type: every type's progress.
    Types,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub page: Page,
    /// The details panel unpinned: one choice for every plan and both
    /// tabs, kept in the preferences. Pinned until changed.
    pub unpinned: bool,
    /// The drawer's slide, as the library's.
    pub motion: Motion,
    /// The All tab's panel: its open popover, and which title Pick
    /// something shows ("Another" moves it on).
    pub glance_pop: Option<GlancePop>,
    pub pick: u64,
    /// The list's slide between This plan and All, as Music's between
    /// its tabs; where the list is scrolled, and where each tab of the
    /// open plan was left (This plan, All).
    pub tab_slide: Option<SliceSlide>,
    pub scroll: f32,
    pub tab_scroll: [f32; 2],
    /// The side-scroll or Shift+wheel gesture towards the other tab, and
    /// the way a gesture or Shift+arrow asked the next switch to slide.
    pub wheel: WheelGesture,
    pub tab_step: Option<isize>,
    pub styles: HashMap<String, Style>,
    pub popup: Option<Popup>,
    pub pool_query: String,
    /// The entry selected in the plan, whose details show.
    pub selected: Option<String>,
    /// The details' When calendar, its month, and the first click of a
    /// period.
    pub when_open: bool,
    pub month: Option<Date>,
    pub anchor: Option<Date>,
    /// The details' plan note as typed, with its plan and entry, until
    /// Enter saves it, the pane moves on (which saves it too) or Esc drops
    /// it.
    pub item_note_draft: Option<(String, String, String)>,
    /// What a tick changed on an entry, by plan and entry, so the untick
    /// can put it back: the status, and a show's seasons. App memory, as
    /// on the phone; never saved.
    pub before_done: HashMap<(String, String), BeforeDone>,
}

/// The details' plan note field, which "Plan note…" gives the cursor.
pub const NOTE_ID: &str = "plan-item-note";

/// A row's place in the plan page's list, by its entry: where the Menu
/// key opens the menu.
pub fn row_id(entry: &str) -> String {
    format!("plan-row-{entry}")
}

/// An entry's status and seasons before a plan tick marked it Done.
pub type BeforeDone = (EntryStatus, Option<Vec<Season>>);

impl State {
    /// The plan open, on its page or its collection.
    pub fn plan_id(&self) -> Option<&str> {
        match &self.page {
            Page::Plan(id) | Page::Collection(id) => Some(id),
            Page::Overview => None,
        }
    }

    /// Cards on Light, plain on the dark themes, until changed.
    pub fn style(&self, id: &str, light: bool) -> Style {
        self.styles.get(id).copied().unwrap_or(Style {
            cards: light,
            covers: false,
        })
    }

    /// Whether a plan is open with the panel unpinned, so a selection
    /// shows in a drawer.
    pub fn drawer_mode(&self) -> bool {
        self.unpinned && self.plan_id().is_some()
    }

    pub(crate) fn close_popovers(&mut self) {
        self.popup = None;
        self.glance_pop = None;
        self.when_open = false;
        self.anchor = None;
    }

    /// Opens `page`. The other tab of the same plan keeps each tab's
    /// place in its list; another plan starts at the top.
    fn turn_to(&mut self, page: Page) {
        match (tab_of(&self.page), tab_of(&page)) {
            (Some((was, from)), Some((id, to))) if was == id => {
                if from != to {
                    self.tab_scroll[from] = self.scroll;
                    self.scroll = self.tab_scroll[to];
                }
            }
            _ => {
                self.scroll = 0.0;
                self.tab_scroll = [0.0; 2];
            }
        }
        self.page = page;
    }

    /// Returns to `page` (Back or Forward): the selection and the
    /// popovers close.
    pub fn go_to(&mut self, page: Page) {
        self.turn_to(page);
        self.selected = None;
        self.close_popovers();
    }
}

/// The plan page's scrolling list, for the scroll back to a tab's place.
pub const LIST_ID: &str = "plan-list";

/// A plan page's plan and its tab's place: This plan 0, All 1.
fn tab_of(page: &Page) -> Option<(&str, usize)> {
    match page {
        Page::Overview => None,
        Page::Plan(id) => Some((id, 0)),
        Page::Collection(id) => Some((id, 1)),
    }
}

/// The switch to the other tab, when This plan | All is on screen with
/// nothing open over it: what a side-scroll, Shift+wheel or Shift+arrow
/// does there, as on Music's tabs.
pub fn other_tab(app: &App) -> Option<Message> {
    let state = &app.plans;
    let free = app.screen == super::Screen::Plans
        && app.dialog.is_none()
        && app.plan_dialog.is_none()
        && !app.token_warning
        && state.popup.is_none()
        && !state.when_open
        && state.glance_pop.is_none()
        && app.library.menu.is_none()
        && app.library.details_pop.is_none()
        && !app.library.details_rating_open;
    let plan = current_plan(app).filter(|plan| free && !plan.tags.is_empty())?;
    Some(match state.page {
        Page::Collection(_) => Message::ShowPlan(plan.id.clone()),
        _ => Message::ShowCollection(plan.id.clone()),
    })
}

/// After a message, with the page before it (None from another screen):
/// a switch between a plan's tabs by a gesture or Shift+arrow slides the
/// list to the other one, as Music's tabs do, the way the gesture pointed
/// (`tab_step`), where a click on a segment swaps at once; any new page
/// is scrolled to where it was left.
pub fn page_turned(app: &mut App, before: Option<Page>, now: Instant) -> Task<AppMessage> {
    let step = app.plans.tab_step.take();
    if app.screen != super::Screen::Plans {
        app.plans.tab_slide = None;
        return Task::none();
    }
    if before.as_ref() == Some(&app.plans.page) {
        return Task::none();
    }
    let tabs = match (before.as_ref().and_then(tab_of), tab_of(&app.plans.page)) {
        (Some((was, from)), Some((id, to))) if was == id => Some((from, to)),
        _ => None,
    };
    app.plans.tab_slide = match (tabs, step, Spring::desktop_switch(app.speed)) {
        (Some((from, _)), Some(step), Some(spring)) => Some(SliceSlide::step(
            app.plans.tab_slide.as_ref(),
            from,
            step,
            spring.slowed(library::soon::SLOWER),
            (list_width(app) + library::soon::GAP) * app.scale,
            now,
        )),
        _ => None,
    };
    let offset = scrollable::AbsoluteOffset {
        x: None,
        y: Some(app.plans.scroll),
    };
    operation::scroll_to(LIST_ID, offset)
}

/// How wide the plan page's list is: the content, less the pinned panel.
pub fn list_width(app: &App) -> f32 {
    let side = if app.plans.unpinned {
        0.0
    } else {
        super::entry::details::WIDTH
    };
    super::shell::content_width(app, side)
}

/// What the Plans screen draws from the lookups now: the details' entry,
/// the five covers on each plan card, the All tab's Pick something, and
/// with covers in its view a plan's rows and "Add to this plan", or every
/// row of its All tab and of What's left.
pub fn wanted(app: &App, wants: &mut Wants) {
    let library = app.repo.library();
    if let Some(id) = &app.plans.selected {
        super::details_wants(app, id, wants);
    }
    match &app.plans.page {
        Page::Overview => {
            for plan in &library.plans {
                if shown_season(app, plan).is_none() {
                    wants
                        .covers
                        .extend(plan.items.iter().take(5).map(|i| i.entry.clone()));
                }
            }
        }
        Page::Plan(id) | Page::Collection(id) => {
            let Some(plan) = library.plan(id) else {
                return;
            };
            let on_collection = matches!(app.plans.page, Page::Collection(_));
            if on_collection && let Some(pick) = glance::pick(app, plan) {
                wants.covers.push(pick.id.clone());
            }
            if !app.plans.style(id, app.tokens().light).covers {
                return;
            }
            if on_collection {
                // Everything with the plan's tags, in the plan or not,
                // and the items left, tagged or not.
                wants
                    .covers
                    .extend(rules::left(plan).map(|item| item.entry.clone()));
                wants.covers.extend(
                    plan::collection_sections(app, plan)
                        .iter()
                        .flat_map(|(_, entries)| entries)
                        .map(|e| e.id.clone()),
                );
            } else {
                wants
                    .covers
                    .extend(plan.items.iter().map(|i| i.entry.clone()));
                wants
                    .covers
                    .extend(plan::pool_entries(app, plan).iter().map(|e| e.id.clone()));
            }
        }
    }
}

/// A plan dialog open over the window.
#[derive(Debug, Clone)]
pub enum Dialog {
    Form(Box<PlanForm>),
    /// D5: delete a plan; its entries stay.
    Delete {
        id: String,
    },
    /// D4: remove an entry from this plan, or delete it everywhere.
    Remove {
        plan: String,
        entry: String,
    },
}

/// The New and Edit plan dialog's fields.
#[derive(Debug, Clone, Default)]
pub struct PlanForm {
    pub editing: Option<String>,
    pub name: String,
    pub year: String,
    pub started: bool,
    /// The plan's own dates, with the field's calendar: whether it is
    /// open, the month the arrows picked and the first click of a period.
    pub when: Option<PlanWhen>,
    pub when_open: bool,
    pub month: Option<Date>,
    pub anchor: Option<Date>,
    pub tags: Vec<String>,
    pub seasonal: bool,
    pub timeline: bool,
    /// "Start with: Copy a plan", and the plan to copy.
    pub copy: bool,
    pub source: Option<String>,
    /// The linked hashtags view, drilled into from the form.
    pub tag_view: Option<PickerState>,
}

impl PlanForm {
    /// A new plan: no tags, the seasonal theme on and the timeline as
    /// Settings → Plans has it.
    pub fn new_plan(timeline: bool) -> PlanForm {
        PlanForm {
            seasonal: true,
            timeline,
            ..PlanForm::default()
        }
    }

    pub fn edit(plan: &Plan) -> PlanForm {
        PlanForm {
            editing: Some(plan.id.clone()),
            name: plan.name.clone(),
            year: plan.year.map(|y| y.to_string()).unwrap_or_default(),
            started: plan.started,
            when: plan.when,
            tags: plan.tags.clone(),
            seasonal: plan.seasonal_theme,
            timeline: plan.timeline,
            ..PlanForm::default()
        }
    }

    /// "New year…": a copy of `plan` for the year after.
    pub fn next_year(plan: &Plan, today: Date) -> PlanForm {
        PlanForm {
            name: plan.name.clone(),
            year: rules::next_year(plan, today).to_string(),
            tags: plan.tags.clone(),
            seasonal: plan.seasonal_theme,
            timeline: plan.timeline,
            copy: true,
            source: Some(plan.id.clone()),
            ..PlanForm::default()
        }
    }

    /// The year as a number, when it is one.
    pub fn year(&self) -> Option<i32> {
        self.year
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|y| (1000..=9999).contains(y))
    }

    /// The month the Dates calendar shows: the one picked with the
    /// arrows, else the plan's first day, else today's.
    pub fn shown_month(&self, today: Date) -> Date {
        self.month
            .unwrap_or_else(|| ui::calendar::month_start(self.when.map_or(today, |when| when.from)))
    }

    /// No year is fine; anything else must be a four-digit year.
    pub fn year_is_valid(&self) -> bool {
        self.year.trim().is_empty() || self.year().is_some()
    }

    pub fn can_save(&self) -> bool {
        !self.name.trim().is_empty()
            && self.year_is_valid()
            && (!self.copy || self.source.is_some())
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    ShowOverview,
    ShowPlan(String),
    ShowCollection(String),
    TogglePopup(Popup),
    ClosePopup,
    /// The View popover's Layout: a timeline or a checklist. Stored on the
    /// plan, so the phone shows it too.
    SetTimeline(bool),
    SetCards(bool),
    SetCovers(bool),
    NewPlan,
    NewYear,
    /// Edit plan: of the plan open, or of one in All plans.
    EditPlan,
    Edit(String),
    /// Finish plan, or Reopen plan with false: at once, with the Undo
    /// toast when it finishes, and leaving the Edit plan dialog open.
    Finish(String, bool),
    ToggleDone(String),
    AddItem(String),
    /// The All tab's ✓, the menu's "Remove from this plan" and Del: the
    /// entry leaves the open plan at once, with the Undo toast.
    DropItem(String),
    PoolQuery(String),
    /// The plan page's list was scrolled to this offset.
    Scrolled(f32),
    /// The wheel anywhere on a plan page; `App::update_at` turns a
    /// side-scroll or Shift+wheel into the other tab.
    Wheel(ScrollDelta),
    Select(String),
    /// The header's panel button, the drawer's pin and Ctrl+I.
    TogglePanel,
    /// The drawer's ✕.
    ClosePanel,
    /// "See all N ›" in the All tab's panel.
    ToggleGlancePop(GlancePop),
    CloseGlancePop,
    /// "Another" in Pick something.
    AnotherPick,
    ToggleWhen,
    Month(i32),
    PickDay(Date),
    ClearWhen,
    /// The details' plan note as typed.
    ItemNote(String),
    /// Enter in the details' plan note.
    SaveItemNote,
    /// Opens D4 for the selected entry.
    RemoveItem(String),
    RemoveFromPlan,
    DeleteEverywhere,
    // The plan dialog.
    Name(String),
    Year(String),
    Started(bool),
    /// The Dates field: its calendar opened or closed, the month arrows, a
    /// day clicked, and the field's ✕ or the calendar's Clear.
    ToggleDates,
    DatesMonth(i32),
    PickDate(Date),
    ClearDates,
    Seasonal(bool),
    Timeline(bool),
    StartWith {
        copy: bool,
    },
    Source(String),
    OpenTags,
    CloseTags,
    /// The linked hashtags picker; a tag is toggled by name, whatever its
    /// categories.
    Picker(PickerMessage),
    TagToggle(String),
    TagClear,
    Save,
    Close,
    DeletePlan,
    /// Delete plan… in a plan's menu: asks first.
    AskDelete(String),
    ConfirmDeletePlan,
}

pub fn update(app: &mut App, message: Message) -> Task<AppMessage> {
    if let Message::Picker(PickerMessage::Jump(offset)) = &message {
        return tags::jump(*offset);
    }
    let today = app.today;
    let state = &mut app.plans;
    match message {
        Message::ShowOverview => {
            state.turn_to(Page::Overview);
            state.selected = None;
            state.close_popovers();
        }
        Message::ShowPlan(id) => {
            state.turn_to(Page::Plan(id));
            state.selected = None;
            state.close_popovers();
        }
        Message::ShowCollection(id) => {
            state.turn_to(Page::Collection(id));
            state.selected = None;
            state.close_popovers();
        }
        Message::Scrolled(offset) => state.scroll = offset,
        Message::Wheel(_) => {}
        Message::TogglePopup(popup) => {
            state.popup = if state.popup == Some(popup) {
                None
            } else {
                Some(popup)
            };
        }
        Message::ClosePopup => state.popup = None,
        Message::SetTimeline(on) => {
            if let Some(mut plan) = current_plan(app).cloned() {
                plan.timeline = on;
                app.apply(Operation::UpdatePlan(plan));
            }
        }
        Message::SetCards(cards) => set_style(app, |style| style.cards = cards),
        Message::SetCovers(covers) => set_style(app, |style| style.covers = covers),
        Message::NewPlan => {
            state.close_popovers();
            app.plan_dialog = Some(Dialog::Form(Box::new(PlanForm::new_plan(
                app.settings.timeline,
            ))));
        }
        Message::NewYear => {
            state.close_popovers();
            if let Some(plan) = current_plan(app) {
                app.plan_dialog = Some(Dialog::Form(Box::new(PlanForm::next_year(plan, today))));
            }
        }
        Message::EditPlan => {
            state.close_popovers();
            if let Some(plan) = current_plan(app) {
                app.plan_dialog = Some(Dialog::Form(Box::new(PlanForm::edit(plan))));
            }
        }
        Message::Edit(id) => {
            state.close_popovers();
            if let Some(plan) = app.repo.library().plan(&id) {
                app.plan_dialog = Some(Dialog::Form(Box::new(PlanForm::edit(plan))));
            }
        }
        Message::Finish(id, on) => set_finished(app, id, on),
        Message::ToggleDone(entry) => {
            // Only an item of the plan has a tick: Ctrl+click on a title
            // the All tab lists from outside it does nothing.
            if let Some(plan) = current_plan(app)
                && let Some(item) = plan.item_for(&entry)
            {
                let done = !item.done;
                let plan = plan.id.clone();
                toggle_done(app, plan, entry, done);
            }
        }
        Message::AddItem(entry) => {
            if let Some(plan) = current_plan(app) {
                let done = app
                    .repo
                    .library()
                    .entry(&entry)
                    .is_some_and(|e| e.status == EntryStatus::Done);
                let item = PlanItem {
                    entry,
                    done: false,
                    repeat: done,
                    note: String::new(),
                    when: None,
                };
                let plan = plan.id.clone();
                app.apply(Operation::SetPlanItem { plan, item });
            }
        }
        Message::DropItem(entry) => {
            if let Some(plan) = app.plans.plan_id().map(str::to_owned) {
                remove_item(app, &plan, &entry);
            }
        }
        Message::PoolQuery(query) => state.pool_query = query,
        Message::Select(id) => {
            state.selected = if state.selected.as_deref() == Some(id.as_str()) {
                None
            } else {
                Some(id)
            };
            state.close_popovers();
            app.library.details_rating_open = false;
        }
        Message::TogglePanel => {
            state.unpinned = !state.unpinned;
            state.glance_pop = None;
        }
        Message::ClosePanel => {
            state.selected = None;
            state.close_popovers();
            app.library.details_rating_open = false;
        }
        Message::ToggleGlancePop(pop) => {
            state.glance_pop = if state.glance_pop == Some(pop) {
                None
            } else {
                Some(pop)
            };
        }
        Message::CloseGlancePop => state.glance_pop = None,
        Message::AnotherPick => state.pick = state.pick.wrapping_add(1),
        Message::ToggleWhen => {
            state.when_open = !state.when_open;
            state.anchor = None;
            state.month = None;
        }
        Message::Month(by) => {
            let shown = shown_month(app);
            app.plans.month = Some(ui::calendar::shift_month(shown, by));
        }
        Message::PickDay(day) => {
            let when = ui::calendar::pick(state.anchor, day);
            // The first click picks a day and waits for a possible end.
            state.anchor = if when.is_single_day() {
                Some(day)
            } else {
                None
            };
            update_selected_item(app, |item| item.when = Some(when));
        }
        Message::ClearWhen => {
            state.anchor = None;
            update_selected_item(app, |item| item.when = None);
        }
        Message::ItemNote(note) => {
            if let (Some(plan), Some(entry)) = (
                app.plans.plan_id().map(str::to_owned),
                app.plans.selected.clone(),
            ) {
                app.plans.item_note_draft = Some((plan, entry, note));
            }
        }
        Message::SaveItemNote => save_item_note(app),
        Message::RemoveItem(entry) => {
            if let Some(plan) = app.plans.plan_id() {
                let plan = plan.to_owned();
                app.plans.close_popovers();
                app.library.close_popovers();
                app.plan_dialog = Some(Dialog::Remove { plan, entry });
            }
        }
        Message::RemoveFromPlan | Message::DeleteEverywhere => {
            if let Some(Dialog::Remove { plan, entry }) = app.plan_dialog.take() {
                app.plans.selected = None;
                match message {
                    Message::RemoveFromPlan => remove_item(app, &plan, &entry),
                    _ => app.apply(Operation::DeleteEntry { id: entry }),
                }
            }
        }
        Message::DeletePlan => {
            if let Some(Dialog::Form(form)) = &app.plan_dialog
                && let Some(id) = form.editing.clone()
            {
                app.plan_dialog = Some(Dialog::Delete { id });
            }
        }
        Message::AskDelete(id) => {
            state.close_popovers();
            app.plan_dialog = Some(Dialog::Delete { id });
        }
        Message::ConfirmDeletePlan => {
            if let Some(Dialog::Delete { id }) = app.plan_dialog.take() {
                if app.plans.plan_id() == Some(id.as_str()) {
                    app.plans.turn_to(Page::Overview);
                    app.plans.selected = None;
                }
                app.apply(Operation::DeletePlan { id });
            }
        }
        Message::Close => app.plan_dialog = None,
        Message::Save => return save(app),
        message => {
            let today = app.today;
            if let Some(Dialog::Form(form)) = &mut app.plan_dialog {
                update_form(form, message, today);
            }
        }
    }
    Task::none()
}

fn update_form(form: &mut PlanForm, message: Message, today: Date) {
    match message {
        Message::ToggleDates => {
            form.when_open = !form.when_open;
            form.anchor = None;
            form.month = None;
        }
        Message::DatesMonth(by) => {
            form.month = Some(ui::calendar::shift_month(form.shown_month(today), by));
        }
        Message::PickDate(day) => {
            let when = ui::calendar::pick(form.anchor, day);
            // The first click picks a day and waits for a possible end.
            form.anchor = when.is_single_day().then_some(day);
            form.when = Some(when);
        }
        Message::ClearDates => {
            form.anchor = None;
            form.when = None;
        }
        Message::Name(name) => form.name = name,
        Message::Year(year) => form.year = year,
        Message::Started(on) => form.started = on,
        Message::Seasonal(on) => form.seasonal = on,
        Message::Timeline(on) => form.timeline = on,
        Message::StartWith { copy } => form.copy = copy,
        Message::Source(id) => form.source = Some(id),
        Message::OpenTags => form.tag_view = Some(PickerState::opening([TagCategory::Season])),
        Message::CloseTags => form.tag_view = None,
        Message::Picker(message) => {
            if let Some(view) = &mut form.tag_view {
                view.update(&message);
            }
            if let PickerMessage::Toggle(tag, _) = message {
                update_form(form, Message::TagToggle(tag), today);
            }
        }
        Message::TagToggle(tag) => {
            if let Some(at) = form.tags.iter().position(|t| *t == tag) {
                form.tags.remove(at);
            } else {
                form.tags.push(tag);
            }
        }
        Message::TagClear => form.tags.clear(),
        _ => {}
    }
}

/// Saves the plan dialog: a new plan (empty or a copy) opens it; an edit
/// keeps its items.
fn save(app: &mut App) -> Task<AppMessage> {
    let Some(Dialog::Form(form)) = &app.plan_dialog else {
        return Task::none();
    };
    if !form.can_save() {
        return Task::none();
    }
    let library = app.repo.library();
    let name = form.name.trim().to_owned();
    let year = form.year();
    let (operation, id) = match form.editing.as_deref().and_then(|id| library.plan(id)) {
        Some(existing) => {
            let plan = Plan {
                name,
                year,
                tags: form.tags.clone(),
                timeline: form.timeline,
                seasonal_theme: form.seasonal,
                started: form.started,
                when: form.when,
                ..existing.clone()
            };
            (Operation::UpdatePlan(plan), existing.id.clone())
        }
        None => {
            let id = rules::plan_id(&name, year, library.plans.iter().map(|p| p.id.as_str()));
            let source = form
                .copy
                .then(|| form.source.as_deref().and_then(|s| library.plan(s)))
                .flatten();
            let mut plan = match source {
                Some(source) => rules::copy_plan(source, id.clone(), name, year),
                None => Plan {
                    id: id.clone(),
                    name,
                    year,
                    tags: Vec::new(),
                    timeline: false,
                    seasonal_theme: false,
                    started: false,
                    when: None,
                    finished: None,
                    items: Vec::new(),
                },
            };
            plan.tags = form.tags.clone();
            plan.timeline = form.timeline;
            plan.seasonal_theme = form.seasonal;
            plan.when = form.when;
            (Operation::AddPlan(plan), id)
        }
    };
    let edited = matches!(operation, Operation::UpdatePlan(_));
    app.plan_dialog = None;
    app.apply(operation);
    // A plan edited from All plans leaves that page on show.
    if !(edited && app.plans.page == Page::Overview) {
        app.plans.turn_to(Page::Plan(id));
        app.plans.selected = None;
    }
    Task::none()
}

/// Finishes the plan today, at any time and whatever is left of it, with
/// the Undo toast; or reopens it. Its Started switch stays as it is, so a
/// reopened plan is what it was before.
fn set_finished(app: &mut App, id: String, on: bool) {
    let library = app.repo.library();
    let Some(plan) = (library.plan(&id)).filter(|plan| plan.finished.is_some() != on) else {
        return;
    };
    let text = format!("{} finished", plan.title());
    app.apply(Operation::SetPlanFinished {
        plan: id.clone(),
        finished: on.then_some(app.today),
    });
    let undo = Undo::Finished(id);
    if on {
        undo::show(app, text, undo);
    } else if app.toast.as_ref().is_some_and(|toast| toast.undo == undo) {
        app.toast = None;
    }
}

/// The toast's Undo after a removal or a move: the item is put back in
/// `plan` where it stood, and out of the plan it moved to, with what its
/// tick changed.
pub(super) fn put_back(
    app: &mut App,
    plan: String,
    item: PlanItem,
    after: Option<String>,
    moved_to: Option<String>,
) {
    if let Some(to) = moved_to {
        let entry = item.entry.clone();
        app.apply(Operation::RemovePlanItem {
            plan: to.clone(),
            entry: entry.clone(),
        });
        if let Some(before) = app.plans.before_done.remove(&(to, entry.clone())) {
            app.plans.before_done.insert((plan.clone(), entry), before);
        }
    }
    app.apply(Operation::RestorePlanItem { plan, item, after });
}

/// Changes the open plan's look, kept on this device.
fn set_style(app: &mut App, change: impl FnOnce(&mut Style)) {
    let light = app.tokens().light;
    let state = &mut app.plans;
    if let Some(id) = state.plan_id().map(str::to_owned) {
        let mut style = state.style(&id, light);
        change(&mut style);
        state.styles.insert(id, style);
    }
}

fn current_plan(app: &App) -> Option<&Plan> {
    app.plans
        .plan_id()
        .and_then(|id| app.repo.library().plan(id))
}

/// The month the calendar shows: the one picked with the arrows, else the
/// item's date, else today's.
pub fn shown_month(app: &App) -> Date {
    if let Some(month) = app.plans.month {
        return month;
    }
    let item = selected_item(app);
    let day = item
        .and_then(|i| i.when.map(|w| w.from))
        .unwrap_or(app.today);
    ui::calendar::month_start(day)
}

pub fn selected_item(app: &App) -> Option<&PlanItem> {
    let entry = app.plans.selected.as_deref()?;
    current_plan(app)?.item_for(entry)
}

/// Saves the plan note typed in the details pane when it differs from the
/// saved one: on Enter, and before the pane moves on to another entry, a
/// page, a screen or a dialog.
pub fn save_item_note(app: &mut App) {
    let Some((plan, entry, note)) = app.plans.item_note_draft.take() else {
        return;
    };
    let note = note.trim().to_owned();
    let item = app
        .repo
        .library()
        .plan(&plan)
        .and_then(|p| p.item_for(&entry))
        .filter(|item| item.note != note)
        .cloned();
    if let Some(mut item) = item {
        item.note = note;
        app.apply(Operation::SetPlanItem { plan, item });
    }
}

/// Takes `entry` out of `plan` at once and shows the Undo toast, which
/// remembers the item and where it stood. On This plan the row is gone,
/// so its details close; on All it stays, with its +.
pub fn remove_item(app: &mut App, plan: &str, entry: &str) {
    save_item_note(app);
    let library = app.repo.library();
    let Some(found) = library.plan(plan) else {
        return;
    };
    let Some(at) = found.items.iter().position(|item| item.entry == entry) else {
        return;
    };
    let item = found.items[at].clone();
    let after = at.checked_sub(1).map(|at| found.items[at].entry.clone());
    let title = library
        .entry(entry)
        .map_or_else(|| entry.to_owned(), |e| e.title.clone());
    let text = format!("Removed {title} from {}", found.title());
    if app.plans.page == Page::Plan(plan.to_owned()) && app.plans.selected.as_deref() == Some(entry)
    {
        app.plans.selected = None;
        app.plans.close_popovers();
    }
    app.apply(Operation::RemovePlanItem {
        plan: plan.to_owned(),
        entry: entry.to_owned(),
    });
    let undo = Undo::PlanItem {
        plan: plan.to_owned(),
        item,
        after,
        moved_to: None,
    };
    undo::show(app, text, undo);
}

/// Moves the entry's item from one plan to another, with its tick,
/// repeat, note and dates, and shows the toast, whose Undo puts it back
/// where it was; nothing when the other plan has the entry.
pub fn move_item(app: &mut App, from: &str, to: &str, entry: &str) {
    save_item_note(app);
    let library = app.repo.library();
    let Some(source) = library.plan(from) else {
        return;
    };
    let Some(at) = source.items.iter().position(|item| item.entry == entry) else {
        return;
    };
    let Some(target) = library.plan(to).filter(|p| p.item_for(entry).is_none()) else {
        return;
    };
    let item = source.items[at].clone();
    let after = at.checked_sub(1).map(|at| source.items[at].entry.clone());
    let title = library
        .entry(entry)
        .map_or_else(|| entry.to_owned(), |e| e.title.clone());
    let text = format!("Moved {title} to {}", target.title());
    let undo = Undo::PlanItem {
        plan: from.to_owned(),
        item: item.clone(),
        after,
        moved_to: Some(to.to_owned()),
    };
    if app.plans.page == Page::Plan(from.to_owned()) && app.plans.selected.as_deref() == Some(entry)
    {
        app.plans.selected = None;
        app.plans.close_popovers();
    }
    app.apply(Operation::RemovePlanItem {
        plan: from.to_owned(),
        entry: entry.to_owned(),
    });
    app.apply(Operation::SetPlanItem {
        plan: to.to_owned(),
        item,
    });
    // What the tick changed goes with the item, for its untick there.
    if let Some(before) = app
        .plans
        .before_done
        .remove(&(from.to_owned(), entry.to_owned()))
    {
        app.plans
            .before_done
            .insert((to.to_owned(), entry.to_owned()), before);
    }
    undo::show(app, text, undo);
}

/// Rewatch (Reread, Replay, Relisten) on or off for the entry's item.
pub fn toggle_repeat(app: &mut App, plan: &str, entry: &str) {
    let found = app
        .repo
        .library()
        .plan(plan)
        .and_then(|p| p.item_for(entry));
    if let Some(mut item) = found.cloned() {
        item.repeat = !item.repeat;
        app.apply(Operation::SetPlanItem {
            plan: plan.to_owned(),
            item,
        });
    }
}

/// Opens the entry's details on the plan page, unless they are open.
fn show_details(app: &mut App, entry: &str) -> Task<AppMessage> {
    if app.plans.selected.as_deref() == Some(entry) {
        return Task::none();
    }
    app.act(AppMessage::Plans(Message::Select(entry.to_owned())))
}

/// "Plan note…": the entry's details, with the cursor in the plan note.
pub fn edit_note(app: &mut App, entry: &str) -> Task<AppMessage> {
    show_details(app, entry).chain(operation::focus(NOTE_ID))
}

/// "Dates…": the entry's details, with the When calendar open.
pub fn edit_dates(app: &mut App, entry: &str) -> Task<AppMessage> {
    let shown = show_details(app, entry);
    app.plans.when_open = true;
    app.plans.anchor = None;
    app.plans.month = None;
    shown
}

/// Space, Del and Ins on the selected row of a plan page: the tick, out
/// of the plan (with the toast) and, for a title All lists from outside
/// the plan, into it.
pub fn row_key(app: &mut App, key: KeyPress) -> Task<AppMessage> {
    let (Some(plan), Some(entry)) = (current_plan(app), app.plans.selected.clone()) else {
        return Task::none();
    };
    let in_plan = plan.item_for(&entry).is_some();
    let message = match key {
        KeyPress::Space if in_plan => Message::ToggleDone(entry),
        KeyPress::Delete if in_plan => Message::DropItem(entry),
        KeyPress::Insert if !in_plan => Message::AddItem(entry),
        _ => return Task::none(),
    };
    app.act(AppMessage::Plans(message))
}

/// Whether a plan page is on screen with a row selected and nothing open
/// over it, so Space, Del, Ins and the Menu key are the row's.
pub fn row_keys_free(app: &App) -> bool {
    app.screen == super::Screen::Plans
        && app.plans.plan_id().is_some()
        && app.plans.selected.is_some()
        && app.dialog.is_none()
        && app.plan_dialog.is_none()
        && !app.token_warning
        && !app.conflict_open
        && app.library.menu.is_none()
        && app.plans.popup.is_none()
        && !app.plans.when_open
}

fn update_selected_item(app: &mut App, change: impl FnOnce(&mut PlanItem)) {
    let (Some(plan), Some(mut item)) = (
        current_plan(app).map(|p| p.id.clone()),
        selected_item(app).cloned(),
    ) else {
        return;
    };
    change(&mut item);
    app.apply(Operation::SetPlanItem { plan, item });
}

/// Ticks or unticks an entry in a plan, as the phone does: a tick marks
/// the entry Done (a show: every season that is out, or its only season), remembering what it
/// was; an untick puts that back while the entry is still Done.
fn toggle_done(app: &mut App, plan: String, entry: String, done: bool) {
    let today = app.today;
    let Some(mut found) = app.repo.library().entry(&entry).cloned() else {
        return;
    };
    found.settle_only_season();
    app.apply(Operation::SetPlanItemDone {
        plan: plan.clone(),
        entry: entry.clone(),
        done,
    });
    let key = (plan, entry.clone());
    if done {
        if found.status == EntryStatus::Done {
            app.plans.before_done.remove(&key);
            return;
        }
        let seasons = (found.uses_seasons() && !found.season_list().is_empty())
            .then(|| found.season_list().to_vec());
        app.plans
            .before_done
            .insert(key, (found.status, seasons.clone()));
        match seasons {
            Some(seasons) => {
                // An only season is the show, out or not.
                let only = seasons.len() == 1;
                let seasons = seasons
                    .iter()
                    .cloned()
                    .map(|mut season| {
                        if only || !season.is_ahead(&seasons, today) {
                            season.status = Some(EntryStatus::Done);
                            season.fresh = None;
                        }
                        season
                    })
                    .collect();
                app.apply(Operation::SetSeasons {
                    id: entry,
                    seasons,
                    today,
                });
            }
            None => app.apply(Operation::SetStatus {
                id: entry,
                status: EntryStatus::Done,
            }),
        }
    } else if let Some((status, seasons)) = app.plans.before_done.remove(&key)
        && found.status == EntryStatus::Done
    {
        match seasons {
            Some(seasons) => app.apply(Operation::SetSeasons {
                id: entry,
                seasons,
                today,
            }),
            None => app.apply(Operation::SetStatus { id: entry, status }),
        }
    }
}

/// Esc: the innermost layer first. False when nothing was open.
pub fn dismiss_top(app: &mut App) -> bool {
    match &mut app.plan_dialog {
        Some(Dialog::Form(form)) if form.when_open => form.when_open = false,
        Some(Dialog::Form(form)) if form.tag_view.is_some() => {
            if !form
                .tag_view
                .as_mut()
                .is_some_and(PickerState::dismiss_inner)
            {
                form.tag_view = None;
            }
        }
        Some(_) => app.plan_dialog = None,
        None => {
            let state = &mut app.plans;
            if state.when_open {
                state.when_open = false;
            } else if state.popup.is_some() {
                state.popup = None;
            } else if state.glance_pop.is_some() {
                state.glance_pop = None;
            } else if state.item_note_draft.is_some() {
                state.item_note_draft = None;
            } else {
                return false;
            }
        }
    }
    true
}

/// Enter: Done in the linked hashtags, or the delete confirmation.
pub fn confirm(app: &mut App) -> Task<AppMessage> {
    let message = match &app.plan_dialog {
        Some(Dialog::Form(form)) if form.tag_view.is_some() => Message::CloseTags,
        Some(Dialog::Delete { .. }) => Message::ConfirmDeletePlan,
        _ => return Task::none(),
    };
    update(app, message)
}

/// The window title's part: "All plans", or "Halloween 2026" on both of
/// a plan's tabs.
pub fn title(app: &App) -> String {
    match current_plan(app) {
        Some(plan) => plan.title(),
        None => "All plans".into(),
    }
}

/// Before a message: the plan page and the drawer's title while the panel
/// is a drawer, for `slide_drawer` after it. None with the panel pinned,
/// on the overview and on another screen.
pub fn drawer_state(app: &App) -> Option<(Page, Option<String>)> {
    (app.screen == super::Screen::Plans && app.plans.drawer_mode())
        .then(|| (app.plans.page.clone(), app.plans.selected.clone()))
}

/// Whether a message is one of the drawer's closing actions: its ✕, a
/// click on the open title, Esc, or Back (the mouse's button, Alt+Left).
pub fn closes_drawer(message: &AppMessage) -> bool {
    matches!(
        message,
        AppMessage::Plans(Message::ClosePanel | Message::Select(_))
            | AppMessage::Key(KeyPress::Escape)
            | AppMessage::History(Direction::Back)
    )
}

/// After a message moved the plan page from `before`: starts the drawer's
/// slide in when a selection opened it, or out when one of the closing
/// actions (`closes`) closed it, with the library's timing. Another title
/// while it is open changes its content alone; pinning, unpinning and
/// another tab or plan never slide.
pub fn slide_drawer(
    app: &mut App,
    closes: bool,
    before: Option<(Page, Option<String>)>,
    now: Instant,
) {
    if app.speed.instant() {
        app.plans.motion = Motion::Still;
        return;
    }
    let start = |time| Slide::start(now, app.speed.scale(time), Easing::STANDARD);
    let motion = match (before, drawer_state(app)) {
        (Some((was, None)), Some((page, Some(_)))) if was == page => {
            Motion::Opening(start(library::OPEN))
        }
        (Some((was, Some(id))), Some((page, None))) if closes && was == page => {
            Motion::Closing(start(library::CLOSE), Shown::Entry(id))
        }
        (Some((was, _)), Some((page, _))) if was == page => return,
        _ => Motion::Still,
    };
    app.plans.motion = motion;
}

pub fn view(app: &App) -> Element<'_, AppMessage> {
    let page = match &app.plans.page {
        Page::Overview => overview::view(app),
        Page::Plan(_) | Page::Collection(_) => match current_plan(app) {
            Some(plan) => plan::view(app, plan),
            None => overview::view(app),
        },
    };
    // The toast and the right-click menu's layer are over everything of
    // the screen, and there whether or not either shows; under a dialog
    // the toast is over that instead (`screens::view`).
    let toast = if app.plan_dialog.is_some() {
        iced::widget::space().into()
    } else {
        undo::view(app)
    };
    iced::widget::stack![page, toast, library::menu::layer(app)].into()
}

/// The season a plan shows: its own theme, unless Settings → Plans has
/// turned seasonal touches off.
pub fn shown_season(app: &App, plan: &Plan) -> Option<rules::Season> {
    if app.settings.seasonal {
        rules::season_of(plan)
    } else {
        None
    }
}

/// An arrow key on the plan page: moves the selection through the rows
/// in the order shown, the All tab's (by type), the checklist's (by type,
/// then the plan's order) or the timeline's.
pub fn step_selection(app: &mut App, step: isize) {
    let Some(plan) = current_plan(app) else {
        return;
    };
    let library = app.repo.library();
    let order: Vec<String> = if matches!(app.plans.page, Page::Collection(_)) {
        plan::collection_sections(app, plan)
            .iter()
            .flat_map(|(_, entries)| entries)
            .map(|e| e.id.clone())
            .collect()
    } else if plan.timeline {
        rules::timeline(plan, library, app.today)
            .into_iter()
            .flat_map(|group| group.items.into_iter().map(|item| item.entry.clone()))
            .collect()
    } else {
        MediaType::ALL
            .into_iter()
            .flat_map(|media| {
                plan.items
                    .iter()
                    .filter(|item| library.entry(&item.entry).is_some_and(|e| e.media == media))
                    .map(|item| item.entry.clone())
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    app.plans.selected = crate::app::next_in(&order, app.plans.selected.as_deref(), step);
}

/// The open plan dialog over `base`.
pub fn overlay<'a>(app: &'a App, base: Element<'a, AppMessage>) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let dialog = app.plan_dialog.as_ref().map(|dialog| match dialog {
        Dialog::Form(form) => form::view(app, form),
        Dialog::Delete { id } => form::delete(app, id),
        Dialog::Remove { plan, entry } => form::remove(app, plan, entry),
    });
    ui::modal(base, dialog, AppMessage::Plans(Message::Close), &tokens)
}

/// Plans in the overview's groups, by state, in file order.
pub fn by_state(app: &App, state: PlanState) -> Vec<&Plan> {
    app.repo
        .library()
        .plans
        .iter()
        .filter(|p| rules::plan_state(p, app.today) == state)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use iced::keyboard::Modifiers;

    use super::*;
    use crate::screens::Screen;

    fn app() -> App {
        let mut app = App::new(Screen::Plans);
        app.today = Date::parse("2026-10-19").unwrap();
        app
    }

    fn send(app: &mut App, message: Message) {
        let _ = update(app, message);
    }

    #[test]
    fn the_collection_with_covers_wants_every_row_not_only_the_plan() {
        let mut app = app();
        send(&mut app, Message::ShowCollection("halloween-2026".into()));
        send(&mut app, Message::SetCovers(true));
        let library = app.repo.library();
        let plan = library.plan("halloween-2026").unwrap();
        let all = rules::collection(plan, library);
        assert!(all.len() > plan.items.len(), "the fixture tags more");
        let mut wants = Wants::default();
        wanted(&app, &mut wants);
        for entry in all {
            assert!(wants.covers.contains(&entry.id), "{}", entry.id);
        }
    }

    #[test]
    fn a_pool_search_wants_the_covers_it_finds() {
        let mut app = app();
        send(&mut app, Message::ShowPlan("halloween-2026".into()));
        send(&mut app, Message::SetCovers(true));
        let library = app.repo.library();
        let plan = library.plan("halloween-2026").unwrap();
        let outside = library
            .entries
            .iter()
            .find(|e| !e.tags.iter().any(|t| plan.tags.contains(t)))
            .unwrap();
        let (id, title) = (outside.id.clone(), outside.title.clone());
        app.plans.pool_query = title;
        let mut wants = Wants::default();
        wanted(&app, &mut wants);
        assert!(wants.covers.contains(&id));
    }

    #[test]
    fn new_year_copies_the_plan_and_opens_the_copy() {
        let mut app = app();
        send(&mut app, Message::ShowPlan("halloween-2026".into()));
        send(&mut app, Message::NewYear);
        let Some(Dialog::Form(form)) = &app.plan_dialog else {
            panic!("no form")
        };
        assert_eq!((form.year.as_str(), form.copy), ("2027", true));
        send(&mut app, Message::Save);
        let library = app.repo.library();
        let copy = library.plan("halloween-2027").expect("saved");
        assert_eq!(copy.items.len(), 6, "the six not done");
        assert_eq!(app.plans.page, Page::Plan("halloween-2027".into()));
    }

    #[test]
    fn a_new_plan_needs_a_name_and_a_good_year() {
        let mut app = app();
        send(&mut app, Message::NewPlan);
        send(&mut app, Message::Year("26".into()));
        let can = |app: &App| matches!(&app.plan_dialog, Some(Dialog::Form(f)) if f.can_save());
        assert!(!can(&app));
        send(&mut app, Message::Name("Road trip".into()));
        assert!(!can(&app));
        send(&mut app, Message::Year(String::new()));
        assert!(can(&app));
        send(&mut app, Message::Save);
        assert!(app.repo.library().plan("road-trip").is_some());
    }

    #[test]
    fn ticking_adding_and_removing_items() {
        let mut app = app();
        send(&mut app, Message::ShowPlan("christmas-2026".into()));
        send(&mut app, Message::ToggleDone("movies/die-hard-1988".into()));
        let plan = app.repo.library().plan("christmas-2026").unwrap();
        assert!(plan.item_for("movies/die-hard-1988").unwrap().done && plan.started);

        send(&mut app, Message::AddItem("movies/the-thing-1982".into()));
        let item = app
            .repo
            .library()
            .plan("christmas-2026")
            .unwrap()
            .item_for("movies/the-thing-1982")
            .cloned();
        assert!(item.is_some_and(|i| i.repeat));

        send(
            &mut app,
            Message::RemoveItem("movies/the-thing-1982".into()),
        );
        send(&mut app, Message::RemoveFromPlan);
        let library = app.repo.library();
        assert!(
            library
                .plan("christmas-2026")
                .unwrap()
                .item_for("movies/the-thing-1982")
                .is_none()
        );
        assert!(
            library.entry("movies/the-thing-1982").is_some(),
            "still in the library"
        );
    }

    #[test]
    fn the_calendar_picks_a_day_then_a_period() {
        let mut app = app();
        send(&mut app, Message::ShowPlan("christmas-2026".into()));
        send(&mut app, Message::Select("movies/die-hard-1988".into()));
        send(&mut app, Message::ToggleWhen);
        let day = |t| Date::parse(t).unwrap();
        send(&mut app, Message::PickDay(day("2026-12-20")));
        send(&mut app, Message::PickDay(day("2026-12-24")));
        let when = selected_item(&app).unwrap().when.unwrap();
        assert_eq!((when.from, when.to), (day("2026-12-20"), day("2026-12-24")));
        send(&mut app, Message::ClearWhen);
        assert_eq!(selected_item(&app).unwrap().when, None);
    }

    /// The dialog's Dates field: a day, then a later one for a period;
    /// Save writes them on the plan, and the ✕ takes them off again.
    #[test]
    fn the_plan_dialog_sets_and_clears_the_plans_dates() {
        let mut app = app();
        let day = |t| Date::parse(t).unwrap();
        let saved = |app: &App| app.repo.library().plan("christmas-2026").unwrap().when;
        let form = |app: &App| match &app.plan_dialog {
            Some(Dialog::Form(form)) => form.clone(),
            _ => panic!("the plan dialog is open"),
        };
        send(&mut app, Message::ShowPlan("christmas-2026".into()));
        send(&mut app, Message::EditPlan);
        assert_eq!(form(&app).when, None);
        send(&mut app, Message::ToggleDates);
        // With no dates the calendar opens on today's month.
        assert_eq!(form(&app).shown_month(app.today), day("2026-10-01"));
        send(&mut app, Message::DatesMonth(2));
        send(&mut app, Message::PickDate(day("2026-12-05")));
        assert_eq!(form(&app).when.map(|w| w.to), Some(day("2026-12-05")));
        send(&mut app, Message::PickDate(day("2026-12-26")));
        // Esc closes the calendar first, and the dialog stays.
        assert!(dismiss_top(&mut app));
        assert!(!form(&app).when_open);
        assert_eq!(saved(&app), None, "nothing is written before Save");
        send(&mut app, Message::Save);
        let when = saved(&app).unwrap();
        assert_eq!((when.from, when.to), (day("2026-12-05"), day("2026-12-26")));
        let text = crate::model::codec::encode(app.repo.library());
        assert!(
            text.contains(
                "\"started\": false,\n      \"when\": {\n        \"from\": \"2026-12-05\""
            )
        );

        // Opened again the field has them, on their month; ✕ clears them.
        send(&mut app, Message::EditPlan);
        assert_eq!(form(&app).when, Some(when));
        assert_eq!(form(&app).shown_month(app.today), day("2026-12-01"));
        send(&mut app, Message::ClearDates);
        send(&mut app, Message::Save);
        assert_eq!(saved(&app), None);
        let text = crate::model::codec::encode(app.repo.library());
        assert_eq!(text, crate::fixtures::LIBRARY_JSON, "the key is gone");

        // A new plan takes its dates too.
        send(&mut app, Message::NewPlan);
        send(&mut app, Message::Name("Summer reading".into()));
        send(&mut app, Message::Year("2027".into()));
        send(&mut app, Message::PickDate(day("2027-06-21")));
        send(&mut app, Message::PickDate(day("2027-08-31")));
        send(&mut app, Message::Save);
        let plan = app.repo.library().plan("summer-reading-2027").unwrap();
        assert_eq!(
            rules::format_when(plan.when.unwrap(), plan.year),
            "Jun 21 – Aug 31"
        );
    }

    /// The plan note is typed in the details pane: Enter saves it as one
    /// change, Esc puts the saved note back, moving on saves it.
    #[test]
    fn the_plan_note_saves_on_enter_and_esc_restores_it() {
        let mut app = app();
        send(&mut app, Message::ShowPlan("christmas-2026".into()));
        send(&mut app, Message::Select("movies/die-hard-1988".into()));
        let saved = selected_item(&app).unwrap().note.clone();
        send(&mut app, Message::ItemNote("With the ".into()));
        assert_eq!(selected_item(&app).unwrap().note, saved, "not before Enter");
        send(&mut app, Message::ItemNote("With the family. ".into()));
        send(&mut app, Message::SaveItemNote);
        assert_eq!(selected_item(&app).unwrap().note, "With the family.");
        assert!(app.plans.item_note_draft.is_none());

        send(&mut app, Message::ItemNote("Something else".into()));
        assert!(dismiss_top(&mut app));
        assert!(app.plans.item_note_draft.is_none());
        assert_eq!(selected_item(&app).unwrap().note, "With the family.");

        // Selecting another entry saves what was typed.
        send(&mut app, Message::ItemNote("Alone".into()));
        let _ = app.update(AppMessage::Plans(Message::Select(
            "movies/the-mummy-1999".into(),
        )));
        assert_eq!(
            app.repo
                .library()
                .plan("christmas-2026")
                .unwrap()
                .item_for("movies/die-hard-1988")
                .unwrap()
                .note,
            "Alone"
        );
    }

    #[test]
    fn the_plan_page_shows_progress_and_opens_edit_plan() {
        let mut app = app();
        send(&mut app, Message::ShowPlan("halloween-2026".into()));
        let messages: Vec<_> = {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            assert!(ui.find("2 of 8 done").is_ok());
            assert!(ui.find("Linked to #halloween · 16 tagged").is_ok());
            let _ = ui.click("Edit plan");
            ui.into_messages().collect()
        };
        for message in messages {
            let _ = app.update(message);
        }
        assert!(
            matches!(&app.plan_dialog, Some(Dialog::Form(f)) if f.editing.as_deref() == Some("halloween-2026"))
        );
    }

    fn see(app: &App, there: &[&str], gone: &[&str]) {
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        for text in there {
            assert!(ui.find(*text).is_ok(), "{text} is missing");
        }
        for text in gone {
            assert!(ui.find(*text).is_err(), "{text} shows");
        }
    }

    /// 2026-11-14: nothing in the header differs between the tabs, so
    /// nothing moves; the panel under it changes its contents.
    #[test]
    fn the_header_is_the_same_on_this_plan_and_on_all() {
        let mut app = app();
        let tagged = {
            let library = app.repo.library();
            rules::collection(library.plan("halloween-2026").unwrap(), library).len()
        };
        let linked = format!("Linked to #halloween · {tagged} tagged");
        let header = ["Halloween", "2 of 8 done", linked.as_str(), "Edit plan"];
        send(&mut app, Message::ShowPlan("halloween-2026".into()));
        see(&app, &header, &["WHAT'S LEFT"]);
        see(&app, &["Add to this plan"], &[]);
        send(&mut app, Message::ShowCollection("halloween-2026".into()));
        see(&app, &header, &["All Halloween", "Add to this plan"]);
        see(&app, &["WHAT'S LEFT", "BY TYPE", "See all 6"], &[]);
        assert_eq!(title(&app), "Halloween 2026");
    }

    /// The pin is one choice for the plan screen: every plan, both tabs,
    /// kept in the preferences. Unpinned, the panel is only the drawer of
    /// an open title.
    #[test]
    fn the_panel_pin_is_one_setting_for_the_plan_screen() {
        use iced::keyboard::{Key, Modifiers};

        let mut app = app();
        send(&mut app, Message::ShowPlan("halloween-2026".into()));
        let _ = app.update(AppMessage::KeyPressed(
            Key::Character("i".into()),
            Modifiers::CTRL,
            None,
        ));
        assert!(app.plans.unpinned, "Ctrl+I unpins");
        see(&app, &["2 of 8 done"], &["Add to this plan"]);
        send(&mut app, Message::ShowCollection("halloween-2026".into()));
        assert!(app.plans.unpinned);
        see(&app, &["2 of 8 done"], &["WHAT'S LEFT"]);
        send(&mut app, Message::ShowPlan("christmas-2026".into()));
        assert!(app.plans.unpinned);

        let saved = crate::preferences::Preferences::of(&app);
        assert!(!saved.plan_panel);
        let mut again = App::new(Screen::Plans);
        assert!(!again.plans.unpinned, "pinned until changed");
        saved.apply_to(&mut again);
        assert!(again.plans.unpinned);
    }

    /// A row of the All tab opens its details, in the plan or not; the
    /// same row again, Esc, Back and the drawer's ✕ close them. The +
    /// only adds.
    #[test]
    fn a_row_on_all_opens_its_details_and_the_closing_actions_close_them() {
        let mut app = app();
        send(&mut app, Message::ShowCollection("halloween-2026".into()));
        let outside = {
            let library = app.repo.library();
            let plan = library.plan("halloween-2026").unwrap();
            rules::collection(plan, library)
                .into_iter()
                .find(|e| plan.item_for(&e.id).is_none())
                .unwrap()
                .id
                .clone()
        };
        let select = |app: &mut App| {
            let _ = app.update(AppMessage::Plans(Message::Select(outside.clone())));
        };
        select(&mut app);
        assert_eq!(app.plans.selected.as_deref(), Some(outside.as_str()));
        see(&app, &["Not in this plan"], &["WHAT'S LEFT"]);
        select(&mut app);
        assert_eq!(app.plans.selected, None, "the open row closes it");

        select(&mut app);
        let _ = app.update(AppMessage::Key(KeyPress::Escape));
        assert_eq!(app.plans.selected, None, "Esc");
        select(&mut app);
        let _ = app.update(AppMessage::History(Direction::Back));
        assert_eq!(app.plans.selected, None, "Back");
        assert_eq!(app.plans.page, Page::Collection("halloween-2026".into()));
        select(&mut app);
        send(&mut app, Message::ClosePanel);
        assert_eq!(app.plans.selected, None, "the ✕");

        // Adding from the row leaves the details closed, and Ctrl+click
        // on a title outside the plan ticks nothing.
        let _ = app.update(AppMessage::Modifiers(Modifiers::CTRL));
        select(&mut app);
        let _ = app.update(AppMessage::Modifiers(Modifiers::empty()));
        let item = |app: &App| {
            app.repo
                .library()
                .plan("halloween-2026")
                .unwrap()
                .item_for(&outside)
                .cloned()
        };
        assert!(item(&app).is_none() && app.plans.selected.is_none());
        send(&mut app, Message::AddItem(outside.clone()));
        assert!(item(&app).is_some() && app.plans.selected.is_none());
    }

    #[test]
    fn the_drawer_slides_as_the_librarys_and_only_while_unpinned() {
        use std::time::Duration;

        let mut app = app();
        app.speed = crate::animation::Speed::factor(1.0);
        let start = Instant::now();
        let at = |app: &mut App, message: Message, ms: u64| {
            let _ = app.update_at(
                AppMessage::Plans(message),
                start + Duration::from_millis(ms),
            );
        };
        let id = "movies/the-thing-1982";
        at(&mut app, Message::ShowPlan("halloween-2026".into()), 0);
        at(&mut app, Message::Select(id.into()), 0);
        assert_eq!(app.plans.motion, Motion::Still, "pinned");
        at(&mut app, Message::TogglePanel, 0);
        assert_eq!(app.plans.motion, Motion::Still, "unpinning never slides");
        at(&mut app, Message::ClosePanel, 10);
        assert!(
            matches!(&app.plans.motion, Motion::Closing(_, Shown::Entry(was)) if was == id),
            "{:?}",
            app.plans.motion
        );
        at(&mut app, Message::Select(id.into()), 2000);
        assert!(matches!(app.plans.motion, Motion::Opening(_)));
        // Another tab closes it at once.
        at(
            &mut app,
            Message::ShowCollection("halloween-2026".into()),
            2010,
        );
        assert_eq!(app.plans.motion, Motion::Still);
        assert_eq!(app.plans.selected, None);
    }

    /// "See all N ›" opens the whole list over the panel; Esc or a row
    /// closes it, and the row opens its details.
    #[test]
    fn see_all_opens_a_popover_whose_rows_open_details() {
        let mut app = app();
        send(&mut app, Message::ShowCollection("halloween-2026".into()));
        let messages: Vec<_> = {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            let _ = ui.click("See all 6");
            ui.into_messages().collect()
        };
        for message in messages {
            let _ = app.update(message);
        }
        assert_eq!(app.plans.glance_pop, Some(GlancePop::Left));
        let _ = app.update(AppMessage::Key(KeyPress::Escape));
        assert_eq!(app.plans.glance_pop, None);
        assert_eq!(app.plans.page, Page::Collection("halloween-2026".into()));

        send(&mut app, Message::ToggleGlancePop(GlancePop::Left));
        let left = {
            let plan = app.repo.library().plan("halloween-2026").unwrap();
            rules::left(plan).last().unwrap().entry.clone()
        };
        send(&mut app, Message::Select(left.clone()));
        assert_eq!(app.plans.glance_pop, None);
        assert_eq!(app.plans.selected, Some(left));
    }

    /// Pick something offers a tagged Want title that is not in the
    /// plan; a finished plan has nothing left to list.
    #[test]
    fn pick_something_is_a_tagged_want_title_outside_the_plan() {
        let mut app = app();
        send(&mut app, Message::ShowCollection("halloween-2026".into()));
        for _ in 0..4 {
            let library = app.repo.library();
            let plan = library.plan("halloween-2026").unwrap();
            if let Some(pick) = glance::pick(&app, plan) {
                assert_eq!(pick.status, EntryStatus::Want);
                assert!(plan.item_for(&pick.id).is_none());
                assert!(pick.tags.iter().any(|t| plan.tags.contains(t)));
            }
            send(&mut app, Message::AnotherPick);
        }
        let left: Vec<String> = {
            let plan = app.repo.library().plan("halloween-2026").unwrap();
            rules::left(plan).map(|i| i.entry.clone()).collect()
        };
        for entry in left {
            send(&mut app, Message::ToggleDone(entry));
        }
        see(&app, &["8 of 8 done", "BY TYPE"], &["WHAT'S LEFT"]);
    }

    /// This plan | All switch as Music's tabs do: a side-scroll,
    /// Shift+wheel or Shift+arrows, the list sliding to the other tab and
    /// each tab keeping its place.
    #[test]
    fn the_tabs_switch_by_side_scroll_and_shift_arrows_and_slide() {
        use std::time::Duration;

        use iced::keyboard::{Key, key::Named};

        let mut app = app();
        let plan = || Page::Plan("halloween-2026".into());
        let all = || Page::Collection("halloween-2026".into());
        let start = Instant::now();
        let wheel = |app: &mut App, x: f32, y: f32, ms: u64| {
            let delta = ScrollDelta::Lines { x, y };
            let _ = app.update_at(
                AppMessage::Plans(Message::Wheel(delta)),
                start + Duration::from_millis(ms),
            );
        };
        let arrow = |app: &mut App, named: Named, ms: u64| {
            let _ = app.update_at(
                AppMessage::KeyPressed(Key::Named(named), Modifiers::SHIFT, None),
                start + Duration::from_millis(ms),
            );
        };
        send(&mut app, Message::ShowPlan("halloween-2026".into()));
        wheel(&mut app, 0.0, -1.0, 0);
        assert_eq!(app.plans.page, plan(), "plain scrolling");
        wheel(&mut app, -1.0, 0.0, 1000);
        assert_eq!(app.plans.page, all(), "a side-scroll");
        wheel(&mut app, -1.0, 0.0, 1050);
        assert_eq!(app.plans.page, all(), "one gesture");
        let _ = app.update(AppMessage::Modifiers(Modifiers::SHIFT));
        wheel(&mut app, 0.0, 1.0, 2000);
        assert_eq!(app.plans.page, plan(), "Shift+wheel");
        let _ = app.update(AppMessage::Modifiers(Modifiers::empty()));
        arrow(&mut app, Named::ArrowRight, 3000);
        assert_eq!(app.plans.page, all(), "Shift+Right");
        assert_eq!(app.plans.tab_slide, None, "instant in the tests");

        // Each tab keeps its place in its list.
        send(&mut app, Message::Scrolled(240.0));
        arrow(&mut app, Named::ArrowLeft, 4000);
        assert_eq!((app.plans.page.clone(), app.plans.scroll), (plan(), 0.0));
        send(&mut app, Message::Scrolled(80.0));
        send(&mut app, Message::ShowCollection("halloween-2026".into()));
        assert_eq!(app.plans.scroll, 240.0);
        assert_eq!(app.plans.tab_scroll, [80.0, 240.0]);

        // With animations the list slides the way a gesture points; a
        // click on a segment swaps at once, also in the middle of a slide.
        app.speed = crate::animation::Speed::factor(1.0);
        let at = |app: &mut App, message: Message, ms: u64| {
            let _ = app.update_at(
                AppMessage::Plans(message),
                start + Duration::from_millis(ms),
            );
        };
        at(&mut app, Message::ShowPlan("halloween-2026".into()), 10_000);
        assert_eq!(app.plans.tab_slide, None, "a click");
        wheel(&mut app, -1.0, 0.0, 20_000);
        assert_eq!(app.plans.page, all());
        assert!(app.plans.tab_slide.as_ref().expect("a slide").forward());
        at(&mut app, Message::ShowPlan("halloween-2026".into()), 20_100);
        assert_eq!(app.plans.tab_slide, None, "a click on the way");
        wheel(&mut app, -1.0, 0.0, 25_000);
        at(&mut app, Message::Scrolled(80.0), 30_000);
        assert_eq!(app.plans.tab_slide, None, "settled");
        wheel(&mut app, 1.0, 0.0, 60_000);
        assert_eq!(app.plans.page, plan());
        assert!(!app.plans.tab_slide.as_ref().unwrap().forward());
        wheel(&mut app, 1.0, 0.0, 90_000);
        assert_eq!(app.plans.page, all(), "round again, the same way");
        assert!(!app.plans.tab_slide.as_ref().unwrap().forward());

        // Another plan starts at the top without a slide; a plan without
        // tags has one tab, and a dialog takes the keys.
        at(
            &mut app,
            Message::ShowPlan("christmas-2026".into()),
            120_000,
        );
        assert_eq!(app.plans.tab_slide, None);
        assert_eq!((app.plans.scroll, app.plans.tab_scroll), (0.0, [0.0; 2]));
        send(&mut app, Message::EditPlan);
        assert!(other_tab(&app).is_none());
        send(&mut app, Message::Close);
        assert!(other_tab(&app).is_some());
        send(&mut app, Message::TogglePopup(Popup::View));
        assert!(other_tab(&app).is_none());
    }

    #[test]
    fn deleting_a_plan_asks_and_goes_back_to_the_overview() {
        let mut app = app();
        send(&mut app, Message::ShowPlan("halloween-2025".into()));
        send(&mut app, Message::EditPlan);
        send(&mut app, Message::DeletePlan);
        assert!(matches!(app.plan_dialog, Some(Dialog::Delete { .. })));
        send(&mut app, Message::ConfirmDeletePlan);
        assert!(app.repo.library().plan("halloween-2025").is_none());
        assert_eq!(app.plans.page, Page::Overview);
    }

    #[test]
    fn ticking_a_show_marks_its_seasons_out_done_and_unticking_puts_them_back() {
        let mut app = App::new(crate::screens::Screen::Plans);
        app.today = Date::parse("2026-10-19").unwrap();
        let id = "anime/frieren-beyond-journeys-end-2023";
        let plan = "halloween-2026";
        app.apply(Operation::SetPlanItem {
            plan: plan.into(),
            item: PlanItem {
                entry: id.into(),
                done: false,
                repeat: false,
                note: String::new(),
                when: None,
            },
        });
        let _ = update(&mut app, Message::ShowPlan(plan.into()));
        let before = app.repo.library().entry(id).unwrap().season_list().to_vec();
        assert_eq!(before[1].status, Some(EntryStatus::InProgress));

        let _ = update(&mut app, Message::ToggleDone(id.into()));
        let show = app.repo.library().entry(id).unwrap();
        assert_eq!(show.status, EntryStatus::Done);
        assert!(
            show.season_list()
                .iter()
                .all(|s| s.status == Some(EntryStatus::Done))
        );

        let _ = update(&mut app, Message::ToggleDone(id.into()));
        let show = app.repo.library().entry(id).unwrap();
        assert_eq!(show.season_list(), before.as_slice());
        assert_eq!(show.status, EntryStatus::InProgress);
    }

    /// A show with one season is the same thing as its season: a tick marks
    /// both Done, out or not, and an untick puts both back, also when the
    /// season was saved without a status.
    #[test]
    fn ticking_a_one_season_show_marks_both_done_before_it_is_out() {
        let mut app = app();
        let id = "shows/the-bear-2022";
        let mut library = app.repo.library().clone();
        let show = library.entries.iter_mut().find(|e| e.id == id).unwrap();
        let only = &mut show.seasons.as_mut().unwrap()[0];
        only.status = None;
        only.released = crate::model::Released::parse("2027-01-07");
        app.repo.replace(library);
        app.apply(Operation::SetPlanItem {
            plan: "halloween-2026".into(),
            item: PlanItem {
                entry: id.into(),
                done: false,
                repeat: false,
                note: String::new(),
                when: None,
            },
        });
        send(&mut app, Message::ShowPlan("halloween-2026".into()));
        for status in [EntryStatus::Done, EntryStatus::Want] {
            send(&mut app, Message::ToggleDone(id.into()));
            let show = app.repo.library().entry(id).unwrap();
            assert_eq!(show.status, status);
            assert_eq!(show.season_list()[0].status, Some(status));
        }
    }

    const CHRISTMAS: &str = "christmas-2026";
    const KLAUS: &str = "movies/klaus-2019";
    const POGUES: &str = "music/fairytale-of-new-york-the-pogues";

    fn items_of(app: &App, plan: &str) -> Vec<PlanItem> {
        app.repo.library().plan(plan).unwrap().items.clone()
    }

    fn menu_message(message: library::Message) -> AppMessage {
        AppMessage::Library(message)
    }

    fn row(entry: &str) -> library::menu::Target {
        library::menu::Target::PlanRow {
            plan: CHRISTMAS.into(),
            entry: entry.into(),
        }
    }

    /// The labels of the menu's rows, a "-" for each separator.
    fn labels(app: &App, target: &library::menu::Target) -> (String, Vec<String>) {
        let (head, items) = library::menu::items(app, target).expect("a menu");
        let labels = items
            .into_iter()
            .map(|item| match item {
                library::menu::Item::Separator => "-".to_owned(),
                library::menu::Item::Row { look, .. } => look.label,
            })
            .collect();
        (head, labels)
    }

    #[test]
    fn removing_an_item_shows_the_toast_and_undo_puts_it_back_where_it_was() {
        let mut app = app();
        send(&mut app, Message::ShowPlan(CHRISTMAS.into()));
        // An item with every field set, in the middle of the plan.
        let day = Date::parse("2026-12-24").unwrap();
        let item = PlanItem {
            entry: POGUES.into(),
            done: true,
            repeat: true,
            note: "Christmas Eve, as always.".into(),
            when: Some(PlanWhen { from: day, to: day }),
        };
        app.apply(Operation::SetPlanItem {
            plan: CHRISTMAS.into(),
            item: item.clone(),
        });
        let before = items_of(&app, CHRISTMAS);
        assert_eq!(before[4], item);
        send(&mut app, Message::Select(POGUES.into()));

        send(&mut app, Message::DropItem(POGUES.into()));
        let after = items_of(&app, CHRISTMAS);
        assert_eq!(after.len(), before.len() - 1);
        assert!(after.iter().all(|i| i.entry != POGUES));
        assert!(app.repo.library().entry(POGUES).is_some(), "in the library");
        assert_eq!(app.plan_dialog.as_ref().map(|_| ()), None, "no dialog");
        assert_eq!(app.plans.selected, None, "its row is gone");
        let toast = app.toast.clone().expect("the toast");
        let title = &app.repo.library().entry(POGUES).unwrap().title;
        assert_eq!(toast.text, format!("Removed {title} from Christmas 2026"));

        let _ = app.update(AppMessage::Undo);
        assert_eq!(items_of(&app, CHRISTMAS), before);
        assert_eq!(app.toast, None);

        // The first item goes back first, and Ctrl+Z is the toast's Undo.
        let first = before[0].entry.clone();
        send(&mut app, Message::DropItem(first.clone()));
        assert_eq!(items_of(&app, CHRISTMAS)[0], before[1]);
        let _ = app.update(AppMessage::KeyPressed(
            iced::keyboard::Key::Character("z".into()),
            Modifiers::CTRL,
            None,
        ));
        assert_eq!(items_of(&app, CHRISTMAS), before);
        // With no toast Ctrl+Z does nothing.
        let _ = app.update(AppMessage::KeyPressed(
            iced::keyboard::Key::Character("z".into()),
            Modifiers::CTRL,
            None,
        ));
        assert_eq!(items_of(&app, CHRISTMAS), before);
    }

    fn finished(app: &App, plan: &str) -> Option<Date> {
        app.repo.library().plan(plan).unwrap().finished
    }

    #[test]
    fn a_plan_is_finished_and_reopened_from_its_menu_at_once() {
        let mut app = app();
        let target = library::menu::Target::Plan(CHRISTMAS.into());
        let run = |app: &mut App, action| {
            let open = library::Message::OpenMenu(target.clone());
            let _ = app.update(menu_message(open));
            assert!(app.library.menu.is_some());
            let _ = app.update(menu_message(library::Message::Menu(action)));
        };
        let (head, rows) = labels(&app, &target);
        assert_eq!(head, "Christmas 2026");
        let order = ["Open", "Edit plan…", "Finish plan", "-", "Delete plan…"];
        assert_eq!(rows, order);
        // With items left, and before it has started.
        run(&mut app, library::menu::Action::FinishPlan(true));
        assert_eq!(finished(&app, CHRISTMAS), Some(app.today));
        assert!(app.plan_dialog.is_none(), "nothing asks first");
        assert_eq!(app.plans.page, Page::Overview);
        assert_eq!(app.toast.as_ref().unwrap().text, "Christmas 2026 finished");
        assert_eq!(by_state(&app, PlanState::Finished).len(), 2);
        assert!(labels(&app, &target).1.contains(&"Reopen plan".to_owned()));
        let _ = app.update(AppMessage::Undo);
        assert_eq!(finished(&app, CHRISTMAS), None);
        // Reopen has no toast of its own, and takes the finish's away.
        run(&mut app, library::menu::Action::FinishPlan(true));
        run(&mut app, library::menu::Action::FinishPlan(false));
        assert_eq!(finished(&app, CHRISTMAS), None);
        assert_eq!(app.toast, None);
        // Edit opens the dialog, and saving stays on All plans.
        run(&mut app, library::menu::Action::Edit);
        assert!(matches!(&app.plan_dialog, Some(Dialog::Form(form))
            if form.editing.as_deref() == Some(CHRISTMAS)));
        send(&mut app, Message::Save);
        assert_eq!(app.plans.page, Page::Overview);
        // Delete still asks.
        run(&mut app, library::menu::Action::Delete);
        assert!(app.repo.library().plan(CHRISTMAS).is_some());
        send(&mut app, Message::ConfirmDeletePlan);
        assert!(app.repo.library().plan(CHRISTMAS).is_none());
    }

    #[test]
    fn finish_in_the_edit_dialog_acts_at_once_and_a_save_keeps_it() {
        let mut app = app();
        send(&mut app, Message::ShowPlan(CHRISTMAS.into()));
        let has = |app: &App, words: &str| {
            let size = iced::Size::new(1600.0, 900.0);
            let mut ui = iced_test::Simulator::with_size(crate::app::settings(), size, app.view());
            ui.find(words).is_ok()
        };
        assert!(has(&app, "Finish plan"), "in the header");
        send(&mut app, Message::EditPlan);
        send(&mut app, Message::Name("Xmas".into()));
        assert!(has(&app, "Started"));
        send(&mut app, Message::Finish(CHRISTMAS.into(), true));
        assert!(
            matches!(app.plan_dialog, Some(Dialog::Form(_))),
            "still open"
        );
        assert!(has(&app, "Christmas 2026 finished"), "over the dialog");
        assert!(!has(&app, "Started"));
        send(&mut app, Message::Save);
        let plan = app.repo.library().plan(CHRISTMAS).unwrap();
        assert_eq!(
            (plan.name.as_str(), plan.finished),
            ("Xmas", Some(app.today))
        );
        assert!(has(&app, "Finished Oct 19"), "the header's pill");
        assert!(has(&app, "Reopen plan"));
        // A tick changes nothing about it.
        let first = plan.items[0].entry.clone();
        send(&mut app, Message::ToggleDone(first));
        assert_eq!(finished(&app, CHRISTMAS), Some(app.today));
        send(&mut app, Message::ShowOverview);
        assert!(has(&app, "Finished Oct 19 · Linked to #christmas"));
    }

    #[test]
    fn an_item_whose_neighbor_is_gone_goes_back_last_and_never_twice() {
        let app = app();
        let mut library = app.repo.library().clone();
        let before = items_of(&app, CHRISTMAS);
        let (first, second) = (before[0].clone(), before[1].clone());
        let restore = |library: &mut crate::model::Library, item: &PlanItem, after: &PlanItem| {
            Operation::RestorePlanItem {
                plan: CHRISTMAS.into(),
                item: item.clone(),
                after: Some(after.entry.clone()),
            }
            .apply_to(library)
            .unwrap();
        };
        for item in [&first, &second] {
            Operation::RemovePlanItem {
                plan: CHRISTMAS.into(),
                entry: item.entry.clone(),
            }
            .apply_to(&mut library)
            .unwrap();
        }
        // The second stood after the first, which is gone too.
        restore(&mut library, &second, &first);
        let items = library.plan(CHRISTMAS).unwrap().items.clone();
        assert_eq!(items.last(), Some(&second));
        assert_eq!(items.len(), before.len() - 1);
        // Applied again, it replaces itself where it is.
        restore(&mut library, &second, &first);
        assert_eq!(library.plan(CHRISTMAS).unwrap().items, items);
    }

    #[test]
    fn the_toast_leaves_after_six_seconds_and_a_new_removal_replaces_it() {
        let mut app = app();
        send(&mut app, Message::ShowPlan(CHRISTMAS.into()));
        let start = Instant::now();
        let _ = app.update_at(AppMessage::Plans(Message::DropItem(KLAUS.into())), start);
        let _ = app.update_at(AppMessage::Tick, start + Duration::from_secs(5));
        assert!(app.toast.is_some());
        let _ = app.update_at(
            AppMessage::Plans(Message::DropItem(POGUES.into())),
            start + Duration::from_secs(5),
        );
        let toast = app.toast.clone().unwrap();
        assert!(matches!(toast.undo, Undo::PlanItem { item, .. } if item.entry == POGUES));
        let _ = app.update_at(AppMessage::Tick, start + Duration::from_secs(10));
        assert!(app.toast.is_some(), "six seconds from the second");
        let _ = app.update_at(AppMessage::Tick, start + Duration::from_secs(12));
        assert_eq!(app.toast, None);
        // The plan-only choice of Delete… removes with the toast too.
        send(&mut app, Message::RemoveItem("movies/die-hard-1988".into()));
        assert!(matches!(app.plan_dialog, Some(Dialog::Remove { .. })));
        send(&mut app, Message::RemoveFromPlan);
        assert!(app.toast.is_some());
    }

    #[test]
    fn the_all_tabs_button_takes_a_title_out_of_the_plan_and_puts_it_in() {
        let mut app = app();
        send(&mut app, Message::ShowCollection(CHRISTMAS.into()));
        let in_plan = |app: &App, id: &str| {
            let plan = app.repo.library().plan(CHRISTMAS).unwrap();
            plan.item_for(id).is_some()
        };
        let library = app.repo.library();
        let plan = library.plan(CHRISTMAS).unwrap();
        let listed = rules::collection(plan, library);
        let outside = listed
            .iter()
            .find(|e| plan.item_for(&e.id).is_none())
            .expect("the fixture tags a title outside the plan")
            .id
            .clone();
        let inside = listed
            .iter()
            .find(|e| plan.item_for(&e.id).is_some())
            .expect("and one in it")
            .id
            .clone();

        // The ✓: out at once, with the toast; the row and its details stay.
        send(&mut app, Message::Select(inside.clone()));
        send(&mut app, Message::DropItem(inside.clone()));
        assert!(!in_plan(&app, &inside));
        assert!(app.toast.is_some());
        assert_eq!(app.plans.selected.as_deref(), Some(inside.as_str()));
        assert_eq!(app.plan_dialog.as_ref().map(|_| ()), None);
        // The + puts it back in, and another one in.
        send(&mut app, Message::AddItem(inside.clone()));
        send(&mut app, Message::AddItem(outside.clone()));
        assert!(in_plan(&app, &inside) && in_plan(&app, &outside));
        // Both buttons draw, each with its tooltip's plan.
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        assert!(ui.find("In plan").is_err(), "the chip is gone");
    }

    #[test]
    fn a_plan_rows_menu_has_the_plans_section_over_the_titles_own() {
        let mut app = app();
        send(&mut app, Message::ShowPlan(CHRISTMAS.into()));
        let (head, rows) = labels(&app, &row(KLAUS));
        assert_eq!(head, "Klaus · Christmas 2026");
        assert_eq!(
            rows[..8],
            [
                "Mark as done",
                "Rewatch",
                "Plan note…",
                "Dates…",
                "Move to plan",
                "Remove from this plan",
                "-",
                "Open details"
            ]
        );
        assert_eq!(rows.last().map(String::as_str), Some("Delete…"));
        // A book rereads, and a done item is marked as not done.
        send(
            &mut app,
            Message::ToggleDone("books/a-christmas-carol-1843".into()),
        );
        let (_, rows) = labels(&app, &row("books/a-christmas-carol-1843"));
        assert_eq!(rows[..2], ["Mark as not done", "Reread"]);

        // On All, a title outside the plan has "Add to <plan>" alone.
        send(&mut app, Message::ShowCollection(CHRISTMAS.into()));
        let library = app.repo.library();
        let plan = library.plan(CHRISTMAS).unwrap();
        let outside = rules::collection(plan, library)
            .into_iter()
            .find(|e| plan.item_for(&e.id).is_none())
            .unwrap()
            .clone();
        let (head, rows) = labels(&app, &row(&outside.id));
        assert_eq!(head, outside.title);
        assert_eq!(rows[..3], ["Add to Christmas 2026", "-", "Open details"]);
        let _ = app.update(menu_message(library::Message::OpenMenu(row(&outside.id))));
        assert!(app.library.menu_on_plan_row(&outside.id));
        let _ = app.update(menu_message(library::Message::Menu(
            library::menu::Action::PlanAdd,
        )));
        assert_eq!(app.library.menu, None);
        let (_, rows) = labels(&app, &row(&outside.id));
        assert_eq!(rows[0], "Mark as done", "in the plan now");
    }

    #[test]
    fn the_menus_items_tick_repeat_remove_and_open_the_details() {
        use library::menu::Action;
        let mut app = app();
        send(&mut app, Message::ShowPlan(CHRISTMAS.into()));
        let run = |app: &mut App, action: Action| {
            let _ = app.update(menu_message(library::Message::OpenMenu(row(KLAUS))));
            assert!(app.library.menu.is_some(), "the menu opens on a plan page");
            let _ = app.update(menu_message(library::Message::Menu(action)));
            assert_eq!(app.library.menu, None, "an item closes it");
        };
        let klaus = |app: &App| {
            let plan = app.repo.library().plan(CHRISTMAS).unwrap();
            plan.item_for(KLAUS).cloned()
        };
        run(&mut app, Action::PlanDone);
        assert!(klaus(&app).unwrap().done);
        run(&mut app, Action::PlanDone);
        assert!(!klaus(&app).unwrap().done);
        run(&mut app, Action::PlanRepeat);
        assert!(klaus(&app).unwrap().repeat);
        // Dates… and Plan note… open the details, the calendar with the
        // first; Open details leaves them open.
        run(&mut app, Action::PlanDates);
        assert_eq!(app.plans.selected.as_deref(), Some(KLAUS));
        assert!(app.plans.when_open);
        run(&mut app, Action::PlanNote);
        run(&mut app, Action::Open);
        assert_eq!(app.plans.selected.as_deref(), Some(KLAUS));
        assert!(!app.plans.when_open);
        // Delete… asks "this plan or everywhere"; Remove does not ask.
        run(&mut app, Action::Delete);
        assert!(matches!(app.plan_dialog, Some(Dialog::Remove { .. })));
        send(&mut app, Message::Close);
        run(&mut app, Action::PlanRemove);
        assert_eq!(klaus(&app), None);
        assert!(app.toast.is_some());
        assert_eq!(app.plan_dialog.as_ref().map(|_| ()), None);
        // The library's own menu does not open here, nor a plan row's there.
        let _ = app.update(menu_message(library::Message::OpenMenu(
            library::menu::Target::Entry(KLAUS.into()),
        )));
        assert_eq!(app.library.menu, None);
    }

    #[test]
    fn move_to_plan_takes_the_item_with_its_fields_to_another_plan() {
        use library::menu::{Action, Sub, SubItem};
        let mut app = app();
        send(&mut app, Message::ShowPlan(CHRISTMAS.into()));
        let day = Date::parse("2026-12-20").unwrap();
        let item = PlanItem {
            entry: KLAUS.into(),
            done: true,
            repeat: true,
            note: "With the family.".into(),
            when: Some(PlanWhen { from: day, to: day }),
        };
        app.apply(Operation::SetPlanItem {
            plan: CHRISTMAS.into(),
            item: item.clone(),
        });
        // The submenu lists the other plans, less those that have it.
        app.apply(Operation::SetPlanItem {
            plan: "halloween-2025".into(),
            item: PlanItem {
                done: false,
                ..item.clone()
            },
        });
        let others: Vec<String> = library::menu::sub_items(&app, &row(KLAUS), Sub::Move)
            .into_iter()
            .filter_map(|item| match item {
                SubItem::Row { action, .. } => Some(action),
                SubItem::Separator => None,
            })
            .filter_map(|action| match action {
                Action::MoveToPlan(id) => Some(id),
                _ => None,
            })
            .collect();
        assert!(others.contains(&"halloween-2026".to_owned()));
        assert!(!others.contains(&CHRISTMAS.to_owned()));
        assert!(!others.contains(&"halloween-2025".to_owned()));

        send(&mut app, Message::Select(KLAUS.into()));
        let halloween = items_of(&app, "halloween-2026");
        let _ = app.update(menu_message(library::Message::OpenMenu(row(KLAUS))));
        let _ = app.update(menu_message(library::Message::MenuSub(Sub::Move)));
        let _ = app.update(menu_message(library::Message::Menu(Action::MoveToPlan(
            "halloween-2026".into(),
        ))));
        assert!(items_of(&app, CHRISTMAS).iter().all(|i| i.entry != KLAUS));
        let moved = items_of(&app, "halloween-2026");
        assert_eq!(moved.len(), halloween.len() + 1);
        assert_eq!(moved.last(), Some(&item));
        assert_eq!(app.plans.selected, None);
        let toast = app.toast.clone().expect("the toast");
        assert_eq!(toast.text, "Moved Klaus to Halloween 2026");
    }

    #[test]
    fn undoing_a_move_puts_the_item_back_where_it_was_and_out_of_the_other_plan() {
        let mut app = app();
        send(&mut app, Message::ShowPlan(CHRISTMAS.into()));
        let day = Date::parse("2026-12-20").unwrap();
        let item = PlanItem {
            entry: KLAUS.into(),
            done: true,
            repeat: true,
            note: "With the family.".into(),
            when: Some(PlanWhen { from: day, to: day }),
        };
        app.apply(Operation::SetPlanItem {
            plan: CHRISTMAS.into(),
            item: item.clone(),
        });
        let christmas = items_of(&app, CHRISTMAS);
        let halloween = items_of(&app, "halloween-2026");
        assert_eq!(christmas[1], item, "in the middle of the plan");
        let start = Instant::now();
        let move_it = |app: &mut App, at: Instant| {
            let _ = app.update_at(menu_message(library::Message::OpenMenu(row(KLAUS))), at);
            let _ = app.update_at(
                menu_message(library::Message::Menu(library::menu::Action::MoveToPlan(
                    "halloween-2026".into(),
                ))),
                at,
            );
        };

        move_it(&mut app, start);
        assert_eq!(items_of(&app, "halloween-2026").last(), Some(&item));
        let _ = app.update(AppMessage::Undo);
        assert_eq!(items_of(&app, CHRISTMAS), christmas);
        assert_eq!(items_of(&app, "halloween-2026"), halloween);
        assert_eq!(app.toast, None);

        // Ctrl+Z is the toast's Undo, for its six seconds.
        move_it(&mut app, start);
        let ctrl_z = || {
            AppMessage::KeyPressed(
                iced::keyboard::Key::Character("z".into()),
                Modifiers::CTRL,
                None,
            )
        };
        let _ = app.update_at(ctrl_z(), start + Duration::from_secs(5));
        assert_eq!(items_of(&app, CHRISTMAS), christmas);
        assert_eq!(items_of(&app, "halloween-2026"), halloween);
        move_it(&mut app, start);
        let _ = app.update_at(ctrl_z(), start + Duration::from_secs(7));
        assert_eq!(app.toast, None);
        assert_eq!(items_of(&app, "halloween-2026").last(), Some(&item));
        assert!(items_of(&app, CHRISTMAS).iter().all(|i| i.entry != KLAUS));
    }

    #[test]
    fn space_ticks_del_removes_and_ins_adds_the_selected_row() {
        use iced::keyboard::{Key, key::Named};
        let mut app = app();
        send(&mut app, Message::ShowPlan(CHRISTMAS.into()));
        let key = |app: &mut App, named: Named| {
            let _ = app.update(AppMessage::KeyPressed(
                Key::Named(named),
                Modifiers::empty(),
                None,
            ));
        };
        let klaus = |app: &App| {
            let plan = app.repo.library().plan(CHRISTMAS).unwrap();
            plan.item_for(KLAUS).cloned()
        };
        // Nothing selected: the keys are nobody's.
        key(&mut app, Named::Space);
        key(&mut app, Named::Delete);
        assert_eq!(klaus(&app).map(|i| i.done), Some(false));
        send(&mut app, Message::Select(KLAUS.into()));
        key(&mut app, Named::Space);
        assert_eq!(klaus(&app).map(|i| i.done), Some(true));
        key(&mut app, Named::Space);
        assert_eq!(klaus(&app).map(|i| i.done), Some(false));
        key(&mut app, Named::Delete);
        assert_eq!(klaus(&app), None);
        assert!(app.toast.is_some());
        // On All the row is still there: Ins puts it back, Del takes it out.
        send(&mut app, Message::ShowCollection(CHRISTMAS.into()));
        send(&mut app, Message::Select(KLAUS.into()));
        key(&mut app, Named::Insert);
        assert!(klaus(&app).is_some());
        key(&mut app, Named::Insert);
        key(&mut app, Named::Delete);
        assert_eq!(klaus(&app), None);
        // The Menu key opens the row's menu.
        let _ = app.update(AppMessage::Library(library::Message::OpenMenuAt(
            row(KLAUS),
            None,
        )));
        assert!(app.library.menu_on_plan_row(KLAUS));
        // Under the open menu the keys do nothing.
        key(&mut app, Named::Insert);
        assert_eq!(klaus(&app), None);
    }

    #[test]
    fn a_right_click_on_a_plans_row_opens_its_menu_and_marks_the_row() {
        use iced::mouse::Event::{ButtonPressed, ButtonReleased};
        let mut app = app();
        send(&mut app, Message::ShowPlan(CHRISTMAS.into()));
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let at = ui
            .find("Klaus")
            .expect("the row")
            .visible_bounds()
            .expect("on screen")
            .center();
        ui.point_at(at);
        let _ = ui.simulate([
            iced::Event::Mouse(ButtonPressed(iced::mouse::Button::Right)),
            iced::Event::Mouse(ButtonReleased(iced::mouse::Button::Right)),
        ]);
        let messages: Vec<AppMessage> = ui.into_messages().collect();
        assert!(
            matches!(
                messages.as_slice(),
                [
                    AppMessage::Library(library::Message::Pointer(point)),
                    AppMessage::Library(library::Message::OpenMenu(
                        library::menu::Target::PlanRow { plan, entry }
                    ))
                ] if *point == at && plan == CHRISTMAS && entry == KLAUS
            ),
            "{messages:?}"
        );
        for message in messages {
            let _ = app.update(message);
        }
        assert_eq!(app.library.menu.as_ref().map(|menu| menu.at), Some(at));
        assert_eq!(app.plans.selected, None, "nothing is selected");
        {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            for words in [
                "Klaus · Christmas 2026",
                "Remove from this plan",
                "Del",
                "Space",
            ] {
                assert!(ui.find(words).is_ok(), "{words}");
            }
        }
        // Anything the page does closes the menu, but saying how far its
        // list is scrolled (the wheel closes it in the layer).
        let _ = app.update(AppMessage::Plans(Message::Scrolled(10.0)));
        assert!(app.library.menu.is_some());
        let _ = app.update(AppMessage::Plans(Message::Select(KLAUS.into())));
        assert_eq!(app.library.menu, None);
    }

    /// `press_at` on the middle of `words`.
    fn press_on(app: &mut App, words: &str, button: iced::mouse::Button) -> iced::Point {
        press_at(app, words, 0.5, button)
    }

    /// A press of `button` on `words`, `along` of the way through them,
    /// with what came of it done; where it was.
    fn press_at(
        app: &mut App,
        words: &str,
        along: f32,
        button: iced::mouse::Button,
    ) -> iced::Point {
        use iced::mouse::Event::{ButtonPressed, ButtonReleased};
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let found = ui.find(words).unwrap_or_else(|_| panic!("no {words}"));
        let bounds = found.visible_bounds().expect("on screen");
        let at = iced::Point::new(bounds.x + along * bounds.width, bounds.center_y());
        ui.point_at(at);
        let _ = ui.simulate([
            iced::Event::Mouse(ButtonPressed(button)),
            iced::Event::Mouse(ButtonReleased(button)),
        ]);
        let messages: Vec<AppMessage> = ui.into_messages().collect();
        for message in messages {
            let _ = app.update(message);
        }
        at
    }

    #[test]
    fn on_a_plan_the_menu_moves_to_the_next_row_and_a_left_click_only_closes_it() {
        use iced::mouse::Button::{Left, Right};
        for all in [false, true] {
            let mut app = app();
            send(
                &mut app,
                if all {
                    Message::ShowCollection(CHRISTMAS.into())
                } else {
                    Message::ShowPlan(CHRISTMAS.into())
                },
            );
            // The menu opens to the right of the end of the first row's
            // title, so it leaves the start of the other's.
            let library = app.repo.library();
            let rows: Vec<(String, String)> = [KLAUS, "movies/die-hard-1988"]
                .map(|id| (id.to_owned(), library.entry(id).unwrap().title.clone()))
                .into();
            let height = |app: &App, title: &str| {
                let mut ui = iced_test::Simulator::with_size(
                    crate::app::settings(),
                    crate::app::WINDOW_SIZE,
                    app.view(),
                );
                let found = ui.find(title).expect("the row");
                found.visible_bounds().expect("on screen").y
            };
            let mut rows = rows;
            rows.sort_by(|a, b| height(&app, &b.1).total_cmp(&height(&app, &a.1)));
            let [lower, upper] = [&rows[0], &rows[1]];

            press_at(&mut app, &lower.1, 0.9, Right);
            assert!(app.library.menu_on_plan_row(&lower.0));
            let at = press_at(&mut app, &upper.1, 0.05, Right);
            assert!(app.library.menu_on_plan_row(&upper.0), "all: {all}");
            assert!(!app.library.menu_on_plan_row(&lower.0));
            assert_eq!(app.library.menu.as_ref().map(|menu| menu.at), Some(at));

            let before = items_of(&app, CHRISTMAS);
            press_on(&mut app, "All plans", Left);
            assert_eq!(app.library.menu, None);
            assert!(app.plans.plan_id().is_some(), "still on the plan");
            assert_eq!(app.plans.selected, None);
            assert_eq!(items_of(&app, CHRISTMAS), before);
        }
    }

    /// The toast stands in the middle of the plan's content, 36 px above
    /// the window's foot, beside the pinned panel and across the whole
    /// width without it; a title too long for it is cut, never Undo.
    #[test]
    fn the_toast_is_centered_over_the_plans_content() {
        let mut app = app();
        send(&mut app, Message::ShowPlan(CHRISTMAS.into()));
        send(&mut app, Message::DropItem(KLAUS.into()));
        let words = app.toast.as_ref().unwrap().text.clone();
        let places = |app: &App, words: &str| {
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            let mut place = |words: &str| ui.find(words).expect("shown").bounds();
            (place(words), place("Undo"))
        };
        for unpinned in [false, true] {
            app.plans.unpinned = unpinned;
            let (message, undo) = places(&app, &words);
            // The edges: 18 px before the message, Undo's 10 and 8 after it.
            let (left, right) = (message.x - 18.0, undo.x + undo.width + 18.0);
            let middle = crate::screens::shell::SIDEBAR_WIDTH + list_width(&app) / 2.0;
            assert!(((left + right) / 2.0 - middle).abs() < 1.0, "{unpinned}");
            let foot = undo.y + undo.height + 6.0 + 8.0;
            let window = crate::app::WINDOW_SIZE.height;
            assert!((window - foot - 36.0).abs() < 1.0, "{foot}");
            assert!((undo.x - 10.0 - (message.x + message.width) - 10.0).abs() < 1.0);
        }
        app.plans.unpinned = false;
        app.toast.as_mut().unwrap().text = "Removed a very long title ".repeat(12);
        let mut ui = iced_test::Simulator::with_size(
            crate::app::settings(),
            crate::app::WINDOW_SIZE,
            app.view(),
        );
        let undo = ui.find("Undo").expect("Undo").bounds();
        let end = crate::screens::shell::SIDEBAR_WIDTH + list_width(&app);
        assert!(undo.width > 30.0 && undo.x + undo.width < end, "{undo:?}");
    }
}
