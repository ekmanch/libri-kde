//! The display preferences on this computer: `preferences.json` under
//! `storage::config_dir()`, never synced (docs/DESIGN.md section 10,
//! phase 2). What is kept: Settings' choices (theme, background style,
//! accent; the timeline default, the seasonal touches and the default
//! platform moved to `settings.json` beside the library, `shared`), the
//! sidebar's tag mode, pins and type checkboxes, the view and the details
//! panel's pin per type, the sort of each of Music's tabs, the plan page's pin, each plan's look and the
//! changed shortcuts. The file is written whenever one of them changes.
//!
//! The file is plain JSON with readable words, so a hand edit or an
//! older file reads back: a key that is missing or holds a value Libri
//! does not know keeps that preference's default.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::browse::Sort;
use crate::model::MediaType;
use crate::screens::library::{MusicSorts, MusicTab, SidebarTags, View, ViewKey};
use crate::screens::plans::Style;
use crate::settings::{Settings, ThemeChoice};
use crate::storage;
use crate::theme::Accent;

/// The file's version: 2 since the accent became a row and a color
/// (2026-12-10).
const VERSION: u32 = 2;

/// The preferences as the file holds them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub version: u32,
    /// "system", "graphite", "charcoal", "mocha", "glass" or "light".
    pub theme: String,
    pub flat: bool,
    /// The accent's row and color, or Mono: "pastel:mauve", "vivid:peach",
    /// "mono" (`Accent::key`). A file of version 1 holds the old picker's
    /// group and name ("vivid:Peach", "catppuccin:Sky"), which is read
    /// as the Pastel of the same color (`Accent::from_old_key`).
    pub accent: String,
    /// The timeline default, the seasonal touches and the default
    /// platform as a file from before 2026-11-21 held them. They live in
    /// `settings.json` beside the library now (`shared`), so they are
    /// read once, for a library that has no such file yet, and never
    /// written again. The platform's inner `None` is Settings' "None".
    #[serde(skip_serializing)]
    pub timeline: Option<bool>,
    #[serde(skip_serializing)]
    pub seasonal: Option<bool>,
    #[serde(skip_serializing, deserialize_with = "present")]
    pub platform: Option<Option<String>>,
    /// "pinned" or "most_used".
    pub sidebar_tags: String,
    pub pins: Vec<String>,
    pub type_boxes: bool,
    /// Settings › Discover › Just released › Show on Home: whether Home
    /// lists what just came out, on this computer. The list itself is
    /// shared (`settings.json`).
    pub just_released_on_home: bool,
    /// The view ("grid", "list", "text") per list: "all", "several" or a
    /// type ("movies").
    pub views: BTreeMap<String, String>,
    /// Whether the details panel is pinned, per list as `views`; a list
    /// not in it is pinned.
    pub panels: BTreeMap<String, bool>,
    /// The sort of each of Music's tabs ("artists", "albums", "songs"):
    /// "newest", "title", "artist", "year_newest", "year_oldest" or
    /// "rating"; a tab not in it is on Newest added.
    pub music_sorts: BTreeMap<String, String>,
    /// Whether the plan page's details panel is pinned: one choice for
    /// every plan and both of its tabs.
    pub plan_panel: bool,
    /// Each plan's look, by plan id.
    pub plans: BTreeMap<String, PlanLook>,
    /// The shortcuts changed in Settings: "panel": "Ctrl+P".
    pub keys: BTreeMap<String, String>,
}

/// How a plan's sections look on this device (`plans::Style`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanLook {
    pub cards: bool,
    pub covers: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        let settings = Settings::default();
        Preferences {
            version: VERSION,
            theme: theme_key(settings.theme).to_owned(),
            flat: settings.flat,
            accent: accent_key(settings.accent),
            timeline: None,
            seasonal: None,
            platform: None,
            sidebar_tags: sidebar_key(SidebarTags::default()).to_owned(),
            pins: Vec::new(),
            type_boxes: false,
            just_released_on_home: true,
            views: BTreeMap::new(),
            panels: BTreeMap::new(),
            music_sorts: BTreeMap::new(),
            plan_panel: true,
            plans: BTreeMap::new(),
            keys: BTreeMap::new(),
        }
    }
}

impl Preferences {
    /// The app's preferences as they are now.
    pub fn of(app: &App) -> Preferences {
        let settings = &app.settings;
        Preferences {
            version: VERSION,
            theme: theme_key(settings.theme).to_owned(),
            flat: settings.flat,
            // The pick as the theme shows it: a Soft pick is kept as its
            // Pastel while a dark theme is on (`Accent::shown`).
            accent: accent_key(settings.accent.shown(app.theme().is_light())),
            timeline: None,
            seasonal: None,
            platform: None,
            sidebar_tags: sidebar_key(app.library.sidebar_tags).to_owned(),
            pins: app.library.pins.clone(),
            type_boxes: app.library.type_boxes,
            just_released_on_home: app.library.released.on_home,
            views: app
                .library
                .views
                .iter()
                .map(|(key, view)| (view_key(*key).to_owned(), view_name(*view).to_owned()))
                .collect(),
            panels: app
                .library
                .panels
                .iter()
                .map(|(key, pinned)| (view_key(*key).to_owned(), *pinned))
                .collect(),
            music_sorts: MusicTab::ALL
                .into_iter()
                .map(|tab| (tab, app.library.music_sorts.get(tab)))
                .filter(|(_, sort)| *sort != Sort::default())
                .map(|(tab, sort)| (tab_key(tab).to_owned(), sort.key().to_owned()))
                .collect(),
            keys: app.keymap.to_prefs(),
            plan_panel: !app.plans.unpinned,
            plans: app
                .plans
                .styles
                .iter()
                .map(|(id, style)| {
                    (
                        id.clone(),
                        PlanLook {
                            cards: style.cards,
                            covers: style.covers,
                        },
                    )
                })
                .collect(),
        }
    }

    /// The accent the file holds: the pick itself since version 2, and
    /// before it the old picker's color, moved to its Pastel. A value
    /// that is neither, or that names a color the picker no longer has
    /// ("soft:teal", "vivid:beige"), becomes Pastel Mauve.
    pub fn accent(&self) -> Accent {
        (self.version >= VERSION)
            .then_some(&self.accent)
            .and_then(|key| Accent::from_key(key))
            .unwrap_or_else(|| Accent::from_old_key(&self.accent))
    }

    /// Puts the preferences on the app. A value Libri does not know
    /// leaves that preference as it is.
    pub fn apply_to(&self, app: &mut App) {
        let settings = &mut app.settings;
        if let Some(theme) = ThemeChoice::from_key(&self.theme) {
            settings.theme = theme;
        }
        settings.flat = self.flat;
        settings.accent = self.accent();
        if let Some(timeline) = self.timeline {
            settings.timeline = timeline;
        }
        if let Some(seasonal) = self.seasonal {
            settings.seasonal = seasonal;
        }
        if let Some(platform) = &self.platform {
            settings.platform = platform.clone();
        }
        if let Some(mode) = sidebar_from_key(&self.sidebar_tags) {
            app.library.sidebar_tags = mode;
        }
        app.library.pins = self.pins.clone();
        app.library.type_boxes = self.type_boxes;
        app.library.released.on_home = self.just_released_on_home;
        app.library.views = self
            .views
            .iter()
            .filter_map(|(key, view)| Some((view_key_from(key)?, view_from_name(view)?)))
            .collect();
        app.library.panels = self
            .panels
            .iter()
            .filter_map(|(key, pinned)| Some((view_key_from(key)?, *pinned)))
            .collect();
        app.library.music_sorts = MusicSorts::default();
        for tab in MusicTab::ALL {
            let sort = self.music_sorts.get(tab_key(tab));
            if let Some(sort) = sort.and_then(|key| Sort::from_key(key)) {
                app.library.music_sorts.set(tab, sort);
            }
        }
        app.keymap = crate::keymap::Keymap::from_prefs(&self.keys);
        app.plans.unpinned = !self.plan_panel;
        app.plans.styles = self
            .plans
            .iter()
            .map(|(id, look)| {
                (
                    id.clone(),
                    Style {
                        cards: look.cards,
                        covers: look.covers,
                    },
                )
            })
            .collect();
    }

    /// Pretty JSON with a trailing newline.
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("preferences encode");
        text.push('\n');
        text
    }

    pub fn from_json(text: &str) -> Result<Preferences, serde_json::Error> {
        serde_json::from_str(text)
    }
}

/// A key that is there, whatever it holds: `null` is a value of its own
/// for the old default platform.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

fn theme_key(theme: ThemeChoice) -> &'static str {
    theme.key()
}

fn accent_key(accent: Accent) -> String {
    accent.key()
}

fn sidebar_key(mode: SidebarTags) -> &'static str {
    match mode {
        SidebarTags::Pinned => "pinned",
        SidebarTags::MostUsed => "most_used",
    }
}

fn sidebar_from_key(key: &str) -> Option<SidebarTags> {
    match key {
        "pinned" => Some(SidebarTags::Pinned),
        "most_used" => Some(SidebarTags::MostUsed),
        _ => None,
    }
}

fn view_key(key: ViewKey) -> &'static str {
    match key {
        ViewKey::All => "all",
        ViewKey::Several => "several",
        ViewKey::Soon => "soon",
        ViewKey::Type(media) => media.key(),
    }
}

fn view_key_from(key: &str) -> Option<ViewKey> {
    match key {
        "all" => Some(ViewKey::All),
        "several" => Some(ViewKey::Several),
        "soon" => Some(ViewKey::Soon),
        _ => MediaType::ALL
            .into_iter()
            .find(|media| media.key() == key)
            .map(ViewKey::Type),
    }
}

fn tab_key(tab: MusicTab) -> &'static str {
    match tab {
        MusicTab::Artists => "artists",
        MusicTab::Albums => "albums",
        MusicTab::Songs => "songs",
    }
}

fn view_name(view: View) -> &'static str {
    match view {
        View::Grid => "grid",
        View::List => "list",
        View::Text => "text",
    }
}

fn view_from_name(name: &str) -> Option<View> {
    match name {
        "grid" => Some(View::Grid),
        "list" => Some(View::List),
        "text" => Some(View::Text),
        _ => None,
    }
}

/// The preferences file: where it is, and what it last held, so a change
/// writes it and anything else does not.
#[derive(Debug, Default)]
pub struct PreferencesFile {
    /// `None` keeps nothing: the tests, and a run whose look is faked by
    /// a dev switch.
    path: Option<PathBuf>,
    saved: Option<Preferences>,
}

impl PreferencesFile {
    /// `preferences.json` at `path`.
    pub fn at(path: PathBuf) -> PreferencesFile {
        PreferencesFile {
            path: Some(path),
            saved: None,
        }
    }

    /// Reads the file: `None` when there is none, or it cannot be read.
    pub fn load(&mut self) -> Option<Preferences> {
        let path = self.path.as_ref()?;
        let text = match storage::read_if_exists(path) {
            Ok(text) => text?,
            Err(error) => {
                eprintln!("libri: could not read {}: {error}", path.display());
                return None;
            }
        };
        match Preferences::from_json(&text) {
            Ok(preferences) => {
                self.saved = Some(preferences.clone());
                Some(preferences)
            }
            Err(error) => {
                eprintln!(
                    "libri: {} is not valid, using the defaults: {error}",
                    path.display()
                );
                None
            }
        }
    }

    /// Takes what is on the app as the saved state, so only later changes
    /// are written.
    pub fn mark_saved(&mut self, now: Preferences) {
        self.saved = Some(now);
    }

    /// Stops writing: the look is faked by a dev switch, and that must not
    /// become the preference.
    pub fn detach(&mut self) {
        self.path = None;
    }

    /// Whether changes are written somewhere.
    pub fn is_attached(&self) -> bool {
        self.path.is_some()
    }

    /// Writes `now` when it differs from what was last written.
    pub fn save_if_changed(&mut self, now: Preferences) {
        let Some(path) = &self.path else {
            return;
        };
        if self.saved.as_ref() == Some(&now) {
            return;
        }
        match storage::write_atomically(path, &now.to_json()) {
            Ok(()) => self.saved = Some(now),
            Err(error) => {
                let message = format!("could not write {}: {error}", path.display());
                eprintln!("libri: {message}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::Screen;
    use crate::storage::TempDir;
    use crate::theme::{Hue, Strength, Theme};

    #[test]
    fn the_preferences_round_trip_through_json() {
        let mut app = App::new(Screen::Library);
        app.settings.theme = ThemeChoice::Fixed(Theme::Mocha);
        app.settings.flat = true;
        app.settings.accent = Accent::Color(Strength::Vivid, Hue::Cyan);
        app.library.sidebar_tags = SidebarTags::MostUsed;
        app.library.pins = vec!["horror".into(), "classic".into()];
        app.library.type_boxes = true;
        app.library.released.on_home = false;
        app.library
            .views
            .insert(ViewKey::Type(MediaType::Books), View::Text);
        app.library.views.insert(ViewKey::All, View::List);
        app.library
            .panels
            .insert(ViewKey::Type(MediaType::Movies), false);
        app.library.music_sorts = MusicSorts {
            artists: Sort::MostSongs,
            albums: Sort::NewestAdded,
            songs: Sort::ArtistAz,
        };
        app.keymap
            .bind(
                crate::keymap::Action::Panel,
                crate::keymap::Combo::parse("Ctrl+P").unwrap(),
            )
            .unwrap();
        app.plans.styles.insert(
            "halloween-2026".into(),
            Style {
                cards: true,
                covers: true,
            },
        );
        let preferences = Preferences::of(&app);
        assert_eq!(preferences.accent, "vivid:cyan");
        assert_eq!(preferences.version, 2);
        assert_eq!(preferences.theme, "mocha");
        let text = preferences.to_json();
        assert!(text.ends_with("}\n"));
        assert!(text.contains("\"sidebarTags\": \"most_used\""));
        let read = Preferences::from_json(&text).unwrap();
        assert_eq!(read, preferences);

        let mut again = App::new(Screen::Library);
        read.apply_to(&mut again);
        assert_eq!(again.settings, app.settings);
        assert_eq!(again.library.pins, app.library.pins);
        assert_eq!(again.library.views, app.library.views);
        assert_eq!(again.library.panels, app.library.panels);
        assert_eq!(again.library.music_sorts, app.library.music_sorts);
        assert!(text.contains("\"songs\": \"artist\""));
        assert!(!text.contains("\"albums\""), "the default is left out");
        assert_eq!(again.keymap, app.keymap);
        assert!(text.contains("\"panel\": \"Ctrl+P\""));
        assert_eq!(again.library.sidebar_tags, SidebarTags::MostUsed);
        assert!(again.library.type_boxes);
        assert!(text.contains("\"justReleasedOnHome\": false"));
        assert!(!again.library.released.on_home);
        // A file from before the switch has it on.
        let old = Preferences::from_json("{\"version\": 1}").unwrap();
        assert!(old.just_released_on_home);
        assert_eq!(again.plans.styles, app.plans.styles);
    }

    /// A Soft pick made in Light is the Pastel of its color on a dark
    /// theme, and that is what is saved there. Back in Light the Soft
    /// returns while Libri runs; a Libri started since has the Pastel.
    #[test]
    fn a_soft_pick_is_kept_as_its_pastel_on_a_dark_theme() {
        let soft = Accent::Color(Strength::Soft, Hue::Cyan);
        let pastel = Accent::Color(Strength::Pastel, Hue::Cyan);
        let mut app = App::new(Screen::Library);
        app.settings.theme = ThemeChoice::Fixed(Theme::Light);
        app.settings.accent = soft;
        assert_eq!(Preferences::of(&app).accent, "soft:cyan");
        assert_eq!(app.tokens().accent, soft.shade(true).accent);

        app.settings.theme = ThemeChoice::Fixed(Theme::Graphite);
        let dark = Preferences::of(&app);
        assert_eq!(dark.accent, "pastel:cyan");
        assert_eq!(app.tokens().accent, pastel.shade(false).accent);

        // The same session, back in Light: Soft again.
        app.settings.theme = ThemeChoice::Fixed(Theme::Light);
        assert_eq!(Preferences::of(&app).accent, "soft:cyan");
        assert_eq!(app.tokens().accent, soft.shade(true).accent);

        // A restart on the dark theme, then Light: what dark had.
        let mut restarted = App::new(Screen::Library);
        Preferences::from_json(&dark.to_json())
            .unwrap()
            .apply_to(&mut restarted);
        assert_eq!(restarted.settings.accent, pastel);
        restarted.settings.theme = ThemeChoice::Fixed(Theme::Light);
        assert_eq!(Preferences::of(&restarted).accent, "pastel:cyan");

        // Pastel, Vivid and Mono are the same pick on every theme.
        for accent in [
            pastel,
            Accent::Color(Strength::Vivid, Hue::Cyan),
            Accent::Mono,
        ] {
            assert_eq!((accent.shown(true), accent.shown(false)), (accent, accent));
        }
    }

    /// The accent of a file from before the picker's rows (version 1):
    /// the old color's Pastel, never the Vivid row its group name looks
    /// like; a file of this version holds the pick itself.
    #[test]
    fn an_old_files_accent_becomes_the_pastel_of_its_color() {
        let accent = |text: &str| Preferences::from_json(text).unwrap().accent();
        let pastel = |hue| Accent::Color(Strength::Pastel, hue);
        for (old, hue) in [
            ("vivid:Green", Hue::Green),
            ("vivid:Peach", Hue::Peach),
            ("vivid:Hot pink", Hue::Rose),
            ("catppuccin:Sky", Hue::Blue),
            ("catppuccin:Mauve", Hue::Mauve),
            ("catppuccin:Nope", Hue::Mauve),
        ] {
            let text = format!(r#"{{"version": 1, "accent": "{old}"}}"#);
            assert_eq!(accent(&text), pastel(hue), "{old}");
        }
        assert_eq!(accent(r#"{"version": 1}"#), Accent::DEFAULT);
        assert_eq!(accent("{}"), Accent::DEFAULT);
        assert_eq!(
            accent(r#"{"version": 2, "accent": "vivid:green"}"#),
            Accent::Color(Strength::Vivid, Hue::Green)
        );
        assert_eq!(accent(r#"{"version": 2, "accent": "mono"}"#), Accent::Mono);
        assert_eq!(accent(r#"{"version": 2, "accent": "x"}"#), Accent::DEFAULT);
        // A color the picker no longer has (Beige, Gold, Teal): Pastel Mauve.
        for gone in [
            "soft:beige",
            "pastel:beige",
            "vivid:beige",
            "soft:teal",
            "vivid:teal",
        ] {
            let text = format!(r#"{{"version": 2, "accent": "{gone}"}}"#);
            assert_eq!(accent(&text), Accent::DEFAULT, "{gone}");
        }
        // Read and written again, the file holds the new value.
        let mut app = App::new(Screen::Library);
        Preferences::from_json(r#"{"version": 1, "accent": "catppuccin:Red"}"#)
            .unwrap()
            .apply_to(&mut app);
        let written = Preferences::of(&app);
        assert_eq!(
            (written.version, written.accent.as_str()),
            (2, "pastel:rose")
        );
    }

    #[test]
    fn a_partial_or_odd_file_falls_back_to_the_defaults() {
        let text = r#"{ "theme": "neon", "accent": "vivid:Blue", "views": { "movies": "text", "comics": "grid", "all": "cube" }, "pins": ["x"] }"#;
        let read = Preferences::from_json(text).unwrap();
        let mut app = App::new(Screen::Library);
        read.apply_to(&mut app);
        assert_eq!(app.settings.theme, ThemeChoice::System, "unknown theme");
        // No version, and the old picker's value: its Pastel.
        assert_eq!(
            app.settings.accent,
            Accent::Color(Strength::Pastel, Hue::Blue)
        );
        assert_eq!(app.library.pins, vec!["x".to_owned()]);
        assert_eq!(
            app.library.views.get(&ViewKey::Type(MediaType::Movies)),
            Some(&View::Text)
        );
        assert_eq!(
            app.library.views.len(),
            1,
            "unknown keys and views are dropped"
        );
        assert!(app.settings.seasonal, "a missing key keeps the default");
    }

    #[test]
    fn the_three_settings_that_moved_are_read_from_an_old_file_and_never_written() {
        let old = r#"{"version": 1, "timeline": true, "seasonal": false, "platform": null}"#;
        let preferences = Preferences::from_json(old).unwrap();
        let mut app = App::new(Screen::Library);
        preferences.apply_to(&mut app);
        assert!(app.settings.timeline && !app.settings.seasonal);
        assert_eq!(app.settings.platform, None, "null was Settings' None");
        let written = Preferences::of(&app).to_json();
        for key in ["timeline", "seasonal", "platform"] {
            assert!(!written.contains(&format!("\"{key}\"")), "{written}");
        }
        // A file without them leaves the three as they are.
        let mut app = App::new(Screen::Library);
        Preferences::from_json("{}").unwrap().apply_to(&mut app);
        assert!(!app.settings.timeline && app.settings.seasonal);
        assert_eq!(app.settings.platform.as_deref(), Some("PC"));
    }

    #[test]
    fn the_file_is_written_only_when_something_changed() {
        let dir = TempDir::new("preferences");
        let path = dir.path("preferences.json");
        let mut file = PreferencesFile::at(path.clone());
        assert_eq!(file.load(), None);
        let app = App::new(Screen::Library);
        let first = Preferences::of(&app);
        file.mark_saved(first.clone());
        file.save_if_changed(first.clone());
        assert!(!path.exists(), "nothing changed since the start");

        let changed = Preferences {
            flat: true,
            ..first.clone()
        };
        file.save_if_changed(changed.clone());
        let written = std::fs::metadata(&path).unwrap().modified().unwrap();
        file.save_if_changed(changed.clone());
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            written
        );

        let mut again = PreferencesFile::at(path);
        assert_eq!(again.load(), Some(changed));
        let mut detached = PreferencesFile::default();
        detached.save_if_changed(first);
        assert!(!dir.path("other.json").exists());
        assert!(!detached.is_attached());
    }
}
