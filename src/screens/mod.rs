//! One module per screen of the mockup. Each draws from the app state and
//! the theme tokens; shared pieces come from `ui`.

pub mod entry;
pub mod following;
pub mod library;
pub mod library_data;
pub mod notice;
pub mod plans;
pub mod settings;
pub mod setup;
pub mod shell;
pub mod splash;
pub mod token;
pub mod undo;
pub mod your_covers;

use iced::Element;
use iced::widget::image::Handle;

use crate::app::{App, Message};
use crate::artwork::Wants;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Screen {
    Splash,
    Setup,
    #[default]
    Library,
    Plans,
    Settings,
}

impl Screen {
    pub const ALL: [Screen; 5] = [
        Screen::Splash,
        Screen::Setup,
        Screen::Library,
        Screen::Plans,
        Screen::Settings,
    ];

    /// The `LIBRI_SCREEN` value, also used in screenshot file names.
    pub fn name(self) -> &'static str {
        match self {
            Screen::Splash => "splash",
            Screen::Setup => "setup",
            Screen::Library => "library",
            Screen::Plans => "plans",
            Screen::Settings => "settings",
        }
    }

    /// The screen for a `LIBRI_SCREEN` value.
    pub fn from_name(name: &str) -> Option<Screen> {
        Screen::ALL.into_iter().find(|screen| screen.name() == name)
    }

    /// Whether Back and Forward can return here: the splash and the setup
    /// are passed through, not visited.
    pub fn in_history(self) -> bool {
        matches!(self, Screen::Library | Screen::Plans | Screen::Settings)
    }
}

/// What the screen on show draws from the lookups right now (covers,
/// photos, episodes, series, track lists, match thumbnails), so the app
/// fetches what is missing. A text view wants no covers.
pub fn wanted(app: &App) -> Wants {
    let mut wants = Wants::default();
    // The dialog on top first (the cover viewer, the form), so its cover
    // is not behind the list's.
    entry::wanted(app, &mut wants);
    match app.screen {
        Screen::Library => library::wanted(app, &mut wants),
        Screen::Plans => plans::wanted(app, &mut wants),
        Screen::Settings => {
            your_covers::wanted(app, &mut wants);
            library_data::wanted(app, &mut wants);
        }
        _ => {}
    }
    wants
}

/// The pictures to keep decoded while this screen is on show (`keep`):
/// the library's list around where it is scrolled, and with `beside` the
/// lists a side-scroll leads to. Without `beside` those are `known`, as
/// last worked out: they do not change while the list only scrolls.
pub fn kept(app: &App, beside: bool, known: &[Handle]) -> (Vec<Handle>, Vec<Handle>) {
    if app.screen != Screen::Library {
        return (Vec::new(), Vec::new());
    }
    let mut on_show = Wants::default();
    library::kept(app, &mut on_show);
    let beside = if beside {
        let mut wants = Wants::default();
        library::kept_beside(app, &mut wants);
        handles(app, &wants)
    } else {
        known.to_vec()
    };
    (handles(app, &on_show), beside)
}

/// Home's pictures as coming back to it shows them, while it is on show
/// (`library::home`).
pub fn home(app: &App) -> Option<Vec<Handle>> {
    if app.screen != Screen::Library {
        return None;
    }
    Some(handles(app, &library::home(app)?))
}

/// The pictures of `wants` that are on this computer.
fn handles(app: &App, wants: &Wants) -> Vec<Handle> {
    let library = app.repo.library();
    let covers = wants
        .covers
        .iter()
        .filter_map(|id| library.entry(id))
        .filter_map(|entry| app.artwork.cover(entry));
    // An artist's photo as its disc draws it (`Artwork::disc`).
    let images = wants.images.iter().filter_map(|url| app.artwork.disc(url));
    covers.chain(images).collect()
}

/// The inspector's wants for the entry it shows: its cover, its series'
/// parts, for an album its track list, and with the pointer over the
/// cover the viewer's sharper copy.
pub fn details_wants(app: &App, id: &str, wants: &mut Wants) {
    let Some(entry) = app.repo.library().entry(id) else {
        return;
    };
    wants.covers.push(entry.id.clone());
    wants.ratings.push(entry.id.clone());
    if app.library.cover_warm.as_deref() == Some(id)
        && let Some(url) = app.artwork.cover_url(entry)
    {
        entry::want_large(app, url, wants);
    }
    if let Some(found) = app.album_matches.suggestion(entry, &app.matches.matches) {
        wants.images.extend(found.candidate.cover_url.clone());
    }
    if entry.series.is_some() && entry.can_have_series() {
        wants.series.push(entry.id.clone());
    }
    if entry.media == crate::model::MediaType::Music && !crate::music::is_song(entry) {
        wants.tracks.push(entry.id.clone());
    }
}

pub fn view(app: &App) -> Element<'_, Message> {
    let screen = match app.screen {
        Screen::Splash => splash::view(app),
        Screen::Setup => setup::view(app),
        Screen::Library => library::view(app),
        Screen::Plans => plans::view(app),
        Screen::Settings => settings::view(app),
    };
    // The conflict dialog and the token warning sit over every dialog.
    let screen = following::overlay(app, screen);
    // The Undo toast is part of the screen, and over the plan dialog too:
    // Finish plan there leaves the dialog open.
    let toast = if app.plan_dialog.is_some() {
        undo::view(app)
    } else {
        iced::widget::space().into()
    };
    let screen = iced::widget::stack![plans::overlay(app, screen), toast].into();
    let screen = entry::overlay(app, screen);
    let screen = notice::overlay(app, screen);
    let screen = token::overlay(app, shell::conflict_overlay(app, screen));
    // No pointing hand over anything pressable (`ui::arrow`).
    crate::ui::arrow::Arrow::new(screen).into()
}

/// The screen's part of the window title, or `None` for plain "Libri".
pub fn title(app: &App) -> Option<String> {
    let name = match app.screen {
        Screen::Splash => return None,
        Screen::Setup => return app.setup.in_wizard().then(|| "Set up Libri".into()),
        Screen::Library => return Some(app.library.title()),
        Screen::Plans => return Some(plans::title(app)),
        Screen::Settings => "Settings",
    };
    Some(name.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_screen_has_a_name() {
        for screen in Screen::ALL {
            assert_eq!(Screen::from_name(screen.name()), Some(screen));
        }
        assert_eq!(Screen::from_name("nope"), None);
    }
}
