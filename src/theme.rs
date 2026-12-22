//! Design tokens from the desktop design (`libri-desktop.figcraft`): the five
//! themes, the type colors, the accent palette and the fonts. Never
//! hard-code a color or font in a screen; add it here instead.

use iced::font::{Style, Weight};
use iced::{Color, Font, theme::Palette};

use crate::model::MediaType;

const fn hex(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// White at `alpha`: the veils Glass lays on its see-through surfaces.
const fn white(alpha: f32) -> Color {
    Color::from_rgba(1.0, 1.0, 1.0, alpha)
}

/// The five themes. Settings also offers System, which follows Plasma and
/// resolves to Graphite or Light (docs/DESIGN.md 4.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Theme {
    #[default]
    Graphite,
    Charcoal,
    /// Catppuccin Mocha, with the Catppuccin type colors.
    Mocha,
    /// Dark and see-through: flat Graphite's shade at a fixed strength,
    /// with KWin's blur behind the window (docs/DESIGN.md section 8).
    Glass,
    Light,
}

impl Theme {
    pub const ALL: [Theme; 5] = [
        Theme::Graphite,
        Theme::Charcoal,
        Theme::Mocha,
        Theme::Glass,
        Theme::Light,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Theme::Graphite => "Graphite",
            Theme::Charcoal => "Charcoal",
            Theme::Mocha => "Catppuccin Mocha",
            Theme::Glass => "Glass",
            Theme::Light => "Light",
        }
    }

    pub fn is_light(self) -> bool {
        self == Theme::Light
    }

    /// Whether the surfaces are see-through and the window asks KWin for
    /// blur behind it.
    pub fn is_glass(self) -> bool {
        self == Theme::Glass
    }
}

/// How strong an accent is: the picker's three rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Strength {
    Soft,
    Pastel,
    Vivid,
}

impl Strength {
    pub const ALL: [Strength; 3] = [Strength::Soft, Strength::Pastel, Strength::Vivid];

    pub fn label(self) -> &'static str {
        match self {
            Strength::Soft => "Soft",
            Strength::Pastel => "Pastel",
            Strength::Vivid => "Vivid",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Strength::Soft => "soft",
            Strength::Pastel => "pastel",
            Strength::Vivid => "vivid",
        }
    }
}

/// An accent's color: the picker's seven columns, named as the Soft and
/// Pastel rows name them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hue {
    Mauve,
    Magenta,
    Rose,
    Peach,
    Green,
    Cyan,
    Blue,
}

impl Hue {
    pub const ALL: [Hue; 7] = [
        Hue::Mauve,
        Hue::Magenta,
        Hue::Rose,
        Hue::Peach,
        Hue::Green,
        Hue::Cyan,
        Hue::Blue,
    ];

    /// The name in a row: the Vivid row has its own for Mauve, Rose and
    /// Peach.
    pub fn label(self, strength: Strength) -> &'static str {
        match (self, strength == Strength::Vivid) {
            (Hue::Mauve, false) => "Mauve",
            (Hue::Mauve, true) => "Violet",
            (Hue::Magenta, _) => "Magenta",
            (Hue::Rose, false) => "Rose",
            (Hue::Rose, true) => "Pink",
            (Hue::Peach, false) => "Peach",
            (Hue::Peach, true) => "Amber",
            (Hue::Green, _) => "Green",
            (Hue::Cyan, _) => "Cyan",
            (Hue::Blue, _) => "Blue",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Hue::Mauve => "mauve",
            Hue::Magenta => "magenta",
            Hue::Rose => "rose",
            Hue::Peach => "peach",
            Hue::Green => "green",
            Hue::Cyan => "cyan",
            Hue::Blue => "blue",
        }
    }
}

/// The accent picked in Settings: a color at a strength, or Mono. One
/// choice, the same on every theme; `Accent::shade` says what a theme
/// draws for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Accent {
    Color(Strength, Hue),
    Mono,
}

impl Default for Accent {
    fn default() -> Self {
        Accent::DEFAULT
    }
}

/// What a theme draws for an accent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shade {
    /// `accent`: every accent fill and outline (the design's `fill`).
    pub accent: Color,
    /// `accent/on`: text and icons on the accent.
    pub on: Color,
    /// `accent/progress`: the thin progress bars of a plan (the design's
    /// `bar`), stronger than the fill so they read from a distance.
    pub progress: Color,
}

/// Text and icons on an accent, dark on every pick: Light's, Vivid
/// included, and the dark themes'.
const ON_LIGHT: Color = hex(0x1F2328);
const ON_DARK: Color = hex(0x131416);

impl Accent {
    /// Pastel Mauve, for a new install and a saved value Libri cannot
    /// place.
    pub const DEFAULT: Accent = Accent::Color(Strength::Pastel, Hue::Mauve);

    /// The accent table of the design file (`libri-desktop.figcraft`,
    /// "Accent palette (dark)" and "(light)", settled 2026-12-19; the
    /// desktop's own, not the phone's): per color the fills and then the
    /// bars, each as Light's Soft, Pastel and Vivid, then the dark themes'
    /// Pastel and Vivid.
    const fn table(hue: Hue) -> ([u32; 5], [u32; 5]) {
        match hue {
            Hue::Mauve => (
                [0xECE3FC, 0xDBCAF9, 0xB698F8, 0xCBA6F7, 0xAE8DF9],
                [0xC5ACF8, 0xBA9DF8, 0xA27DF8, 0xB895F8, 0xAE8DF9],
            ),
            Hue::Magenta => (
                [0xFCE3F9, 0xF8CAF4, 0xE99EE3, 0xF1A7EB, 0xE47CDB],
                [0xF5A9EF, 0xF498ED, 0xE581DD, 0xED99E6, 0xE47CDB],
            ),
            Hue::Rose => (
                [0xFBE3EC, 0xF7CADB, 0xEF8EAF, 0xF2A7C3, 0xED7FA4],
                [0xF2A6C1, 0xF094B4, 0xEA6D97, 0xF09AB9, 0xED7FA4],
            ),
            Hue::Peach => (
                [0xFCE7DA, 0xF9D1B9, 0xF7B97B, 0xFBC19D, 0xF6AD55],
                [0xF7BE89, 0xF7BE89, 0xF5A13D, 0xF9BA85, 0xF6AD55],
            ),
            Hue::Green => (
                [0xDBF5E2, 0xBCECC8, 0x75D28C, 0xA6E3A1, 0x4CC970],
                [0x95D9A7, 0x95D9A7, 0x50C26E, 0x93D897, 0x4CC970],
            ),
            Hue::Cyan => (
                [0xD8F3F8, 0xB8E8F0, 0x64CFE2, 0x89DCEB, 0x22C7E3],
                [0x89D7E5, 0x89D7E5, 0x39C1D9, 0x66D5E8, 0x22C7E3],
            ),
            Hue::Blue => (
                [0xDDEBFA, 0xC1D9F5, 0x7CB2EF, 0x8CBEF8, 0x3F93F3],
                [0x92BEF0, 0x92BEF0, 0x589DEB, 0x72B0F6, 0x3F93F3],
            ),
        }
    }

    /// Mono's fill and bar on Light, then on the dark themes.
    const MONO: [(u32, u32); 2] = [(0xDCDCDC, 0x8A8A8A), (0xD9D9D9, 0xE6E6E6)];

    /// The one place a pick and a theme become colors: `accent`,
    /// `accent/on` and `accent/progress`. Light draws the row as picked;
    /// the dark themes have no Soft, so Soft and Pastel both draw the
    /// dark Pastel and Vivid the dark Vivid, whose bar is its fill. The
    /// text on the accent is dark on every pick.
    pub fn shade(self, light: bool) -> Shade {
        let (accent, progress) = match self {
            Accent::Mono => Accent::MONO[if light { 0 } else { 1 }],
            Accent::Color(strength, hue) => {
                let (fills, bars) = Accent::table(hue);
                let column = match (light, strength) {
                    (true, Strength::Soft) => 0,
                    (true, Strength::Pastel) => 1,
                    (true, Strength::Vivid) => 2,
                    (false, Strength::Soft | Strength::Pastel) => 3,
                    (false, Strength::Vivid) => 4,
                };
                (fills[column], bars[column])
            }
        };
        Shade {
            accent: hex(accent),
            on: if light { ON_LIGHT } else { ON_DARK },
            progress: hex(progress),
        }
    }

    /// The picker's swatch: the fill the theme draws for the pick. (The
    /// dark themes' Soft row is not drawn from this: it cannot be picked
    /// there, `SWATCH_OFF`.)
    pub fn swatch(self, light: bool) -> Color {
        self.shade(light).accent
    }

    /// The pick as a theme shows it: the dark themes have no Soft, so a
    /// Soft pick is the Pastel of its color there. The picker rings this
    /// one and the preferences keep it, so Soft comes back with Light
    /// only while Libri runs; after a restart Light has what dark had.
    pub fn shown(self, light: bool) -> Accent {
        match self {
            Accent::Color(Strength::Soft, hue) if !light => Accent::Color(Strength::Pastel, hue),
            other => other,
        }
    }

    /// `surface/nav-selected` on the dark themes ("Accent rules
    /// (desktop)", 2026-12-19): a dark tint of the color's Pastel, a
    /// quarter of it over the design's #151515 (`NAV_BASE`).
    const fn nav_tint(hue: Hue) -> u32 {
        match hue {
            Hue::Mauve => 0x423A4C,
            Hue::Magenta => 0x4B3B4A,
            Hue::Rose => 0x4B3B41,
            Hue::Peach => 0x4D4038,
            Hue::Green => 0x3A4839,
            Hue::Cyan => 0x34464A,
            Hue::Blue => 0x35404C,
        }
    }

    /// The fill of the sidebar's selected row. Light: the pick's own
    /// strength, capped at Pastel (a Vivid pick takes its color's
    /// Pastel; Vivid stays on buttons and chips). The dark themes: the
    /// tint of the color's Pastel, a Vivid pick's too, carried from the
    /// design's #151515 to the shade it stands on (`under`: the chrome
    /// for the sidebar, the content for a segmented control), and on
    /// Glass the Pastel as a veil of the same strength. None is the
    /// theme's selection gray: Mono on the dark themes.
    fn nav_fill(self, light: bool, glass: bool, under: Color) -> Option<Color> {
        match self {
            Accent::Mono => light.then(|| self.shade(true).accent),
            Accent::Color(strength, hue) if light => {
                let capped = match strength {
                    Strength::Soft => Strength::Soft,
                    Strength::Pastel | Strength::Vivid => Strength::Pastel,
                };
                Some(Accent::Color(capped, hue).shade(true).accent)
            }
            Accent::Color(_, hue) if glass => {
                let pastel = Accent::Color(Strength::Pastel, hue).shade(false).accent;
                Some(pastel.scale_alpha(NAV_TINT))
            }
            Accent::Color(_, hue) => {
                let tint = hex(Accent::nav_tint(hue));
                let carry = |tint: f32, under: f32, base: f32| {
                    (tint + (1.0 - NAV_TINT) * (under - base)).clamp(0.0, 1.0)
                };
                Some(Color::from_rgb(
                    carry(tint.r, under.r, NAV_BASE.r),
                    carry(tint.g, under.g, NAV_BASE.g),
                    carry(tint.b, under.b, NAV_BASE.b),
                ))
            }
        }
    }

    /// A plain plan's bar on the sidebar's selected row. Light: the
    /// Vivid bar of the pick's color, whatever its strength, which reads
    /// on the row's fill; Mono and the dark themes: the pick's own bar.
    fn nav_bar(self, light: bool) -> Color {
        match self {
            Accent::Color(_, hue) if light => {
                Accent::Color(Strength::Vivid, hue).shade(true).progress
            }
            _ => self.shade(light).progress,
        }
    }

    /// "Pastel Rose", "Vivid Amber", "Mono".
    pub fn name(self) -> String {
        match self {
            Accent::Mono => "Mono".into(),
            Accent::Color(strength, hue) => {
                format!("{} {}", strength.label(), hue.label(strength))
            }
        }
    }

    /// The saved value: "pastel:mauve", "vivid:peach" (the row and the
    /// column, so Vivid Amber is the Vivid row's peach) or "mono".
    pub fn key(self) -> String {
        match self {
            Accent::Mono => "mono".into(),
            Accent::Color(strength, hue) => format!("{}:{}", strength.key(), hue.key()),
        }
    }

    pub fn from_key(key: &str) -> Option<Accent> {
        if key == "mono" {
            return Some(Accent::Mono);
        }
        let (strength, hue) = key.split_once(':')?;
        let strength = Strength::ALL.into_iter().find(|s| s.key() == strength)?;
        let hue = Hue::ALL.into_iter().find(|h| h.key() == hue)?;
        Some(Accent::Color(strength, hue))
    }

    /// The accent for a value saved before 2026-12-10 ("vivid:Peach",
    /// "catppuccin:Sky"): the Pastel of the same color, whichever group
    /// it was in, and Pastel Mauve for a name Libri does not know or a
    /// color the picker no longer has (Beige, Gold and Teal, gone
    /// 2026-12-19, so "soft:teal" too).
    pub fn from_old_key(key: &str) -> Accent {
        let name = key.rsplit(':').next().unwrap_or(key).to_lowercase();
        let hue = match name.as_str() {
            "pink" | "hot pink" | "red" | "rose" | "rosewater" | "flamingo" => Hue::Rose,
            "peach" | "orange" => Hue::Peach,
            "magenta" => Hue::Magenta,
            "green" => Hue::Green,
            "cyan" => Hue::Cyan,
            "blue" | "sky" | "sapphire" | "lavender" => Hue::Blue,
            _ => Hue::Mauve,
        };
        Accent::Color(Strength::Pastel, hue)
    }
}

/// The sidebar's selected row on the dark themes: how much of the Pastel
/// its tint holds, and the background the design's values stand on.
const NAV_TINT: f32 = 0.25;
const NAV_BASE: Color = hex(0x151515);

/// The accent picker's Soft row on the dark themes, where Soft cannot be
/// picked: its swatches and its label.
pub const SWATCH_OFF: Color = hex(0x3A3A3A);
pub const LABEL_OFF: Color = hex(0x5E5E5E);

/// Seasonal accents, used only inside a plan with a seasonal theme.
pub const HALLOWEEN: Color = hex(0xF08A3C);
pub const CHRISTMAS: Color = hex(0x35A56A);

/// Placeholder cover colors, until covers are fetched in phase 4.
const COVERS: [u32; 8] = [
    0x4B5F8A, 0x8A6E3F, 0x3F6B8A, 0x6B4B8A, 0x8A553F, 0x3F8A6E, 0x8A3F5F, 0x5F6B3F,
];

/// An entry's placeholder cover color, picked from its id as the mockup
/// does (`coverOf`), so the same entry always gets the same color.
pub fn cover_color(id: &str) -> Color {
    let sum: usize = id
        .encode_utf16()
        .enumerate()
        .map(|(i, c)| usize::from(c) * (i + 3))
        .sum();
    hex(COVERS[sum % COVERS.len()])
}

/// The status badge on a grid cover: its dark disc and the green mark.
pub const BADGE: Color = hex(0x2A2D31);
pub const BADGE_MARK: Color = hex(0x5EE08A);
/// The DNF badge's mark.
pub const BADGE_DNF: Color = hex(0xA3A8AE);

/// The dark pill on a cover of the owner's own ("Yours") and the chip
/// across a cover's foot ("Not 2:3 · Adjust"), the same on every theme
/// since they sit on an image: near-black, mostly opaque, with the
/// viewer's light text.
pub const COVER_BADGE: Color = Color::from_rgba8(0x13, 0x14, 0x16, 0.88);
/// The dim over the part of a picture that Fit your cover cuts away, and
/// the frame around the part it keeps.
pub const FIT_DIM: Color = Color::from_rgba8(0x08, 0x09, 0x0A, 0.6);
pub const FIT_FRAME: Color = hex(0xEEF0F2);

/// The cover viewer, dark on every theme as in the mockup: its text and
/// the second line.
pub const VIEWER_TEXT: Color = hex(0xEEF0F2);
pub const VIEWER_SUB: Color = hex(0xA3A8AE);
/// Its round buttons (×, ‹ and ›) and their hover: a gray that hides
/// most of what is behind, where the mockup has white veils, which let
/// a colorful cover behind the backdrop through at full strength.
pub const VIEWER_ROUND: Color = Color::from_rgba8(0x3A, 0x3D, 0x42, 0.65);
pub const VIEWER_ROUND_HOVER: Color = Color::from_rgba8(0x56, 0x5A, 0x60, 0.65);
/// Change cover…, opaque where the mockup has white veils, since the
/// library's covers show through the backdrop behind it: its fill (the
/// solid surface Glass gives its dialogs), hover and outline.
pub const VIEWER_BUTTON: Color = hex(0x26292D);
pub const VIEWER_BUTTON_HOVER: Color = hex(0x32353A);
pub const VIEWER_BUTTON_LINE: Color = hex(0x4D5053);

/// A mid gray, about what a blurred wallpaper averages: behind Glass in
/// the Settings theme card, and what the contrast check lays under it.
pub const WALLPAPER: Color = hex(0x808080);

/// How much of the screen the cover viewer's backdrop lets through: a
/// tenth, where the mockup has 18 %, at which a list's text behind the
/// title under the cover ran through it.
const VIEWER_SHOWS: f32 = 0.10;

/// The cover viewer's backdrop over the dialog scrim `under`, so the two
/// together are a near-black that hides all but `VIEWER_SHOWS` of the
/// screen.
pub fn viewer_scrim(under: Color) -> Color {
    let alpha = 1.0 - VIEWER_SHOWS / (1.0 - under.a).max(VIEWER_SHOWS);
    Color::from_rgba8(8, 9, 10, alpha.clamp(0.0, 1.0))
}

/// The sync row's dot: in sync, and failing (the token expired).
pub const SYNC_OK: Color = hex(0xA6E3A1);
pub const SYNC_ERROR: Color = hex(0xF38BA8);

/// Every color a screen draws with, resolved for one theme and accent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    pub theme: Theme,
    pub light: bool,
    /// The window frame and sidebar.
    pub chrome: Color,
    /// The content pane.
    pub content: Color,
    /// Neutral buttons, chips and cards.
    pub raised: Color,
    /// Text fields.
    pub field: Color,
    pub line: Color,
    /// The frame of a group of setting rows and the lines between them
    /// (`ui::setting_rows`): the divider on Light, and on the dark themes a
    /// step closer to the background, since lines read heavier on dark.
    pub group_line: Color,
    pub text: Color,
    /// Secondary text and section headers.
    pub sub: Color,
    /// The gray of a selection: segmented controls, the view switch, a
    /// picked status in the details. Never the accent.
    pub selection: Color,
    /// A hovered row, and a selected row of a list.
    pub hover: Color,
    /// Progress and slider tracks.
    pub track: Color,
    /// Popovers and menus.
    pub popover: Color,
    /// The picked answer of a pick-one dialog (the music overlap
    /// question): a step lighter than the popover, solid on Glass too.
    pub picked: Color,
    /// The Add and Edit dialog's surface, and the lookup pane beside it.
    /// Opaque on every theme: a dialog never shows the screen through it,
    /// so on Glass they are Graphite's content and chrome.
    pub dialog: Color,
    pub dialog_chrome: Color,
    /// Destructive text: Delete, Disconnect.
    pub danger: Color,
    /// Behind a modal dialog.
    pub scrim: Color,
    /// Under popovers and dialogs.
    pub shadow: Color,
    /// The outline that marks the view on the grouped list's type rail.
    pub rail_thumb: Color,
    /// Behind the grouped list's pinned type header: the content pane,
    /// and on Glass nearly solid, so covers never show through it.
    pub pinned: Color,
    /// The unpinned details panel, a drawer over the list: the content
    /// pane, and on Glass its base #151515 fully opaque, with a shadow to
    /// its left.
    pub drawer: Color,
    pub drawer_shadow: Color,
    /// `accent`: the one color of every accent element, at one strength.
    /// Main buttons, picked chips, check marks, switches that are on,
    /// picked dots and focus outlines all draw this.
    pub accent: Color,
    /// `accent/on`: text and icons on the accent.
    pub on_accent: Color,
    /// `accent/progress`: the thin progress bars of a plan alone (the
    /// sidebar, Home's card, the plan's header, All plans), a stronger
    /// shade than the accent (`Accent::shade`). Every other bar and the
    /// busy ring draw `accent`.
    pub progress: Color,
    /// Links and icons that stand out from the text ("See all", "Clear
    /// all", a lone check mark): the accent on the dark themes, a dark gray
    /// on Light, where no text is colored.
    pub ink: Color,
    /// The "#" of a tag in the sidebar: the accent on the dark themes, a
    /// mid gray on Light.
    pub mark: Color,
    /// The fill of what is picked among its like: the Following window's
    /// kind, an active filter chip. The accent on Light, the selection
    /// gray on the dark themes.
    pub selected: Color,
    /// Text and icons on `selected`, and on `nav_selected`.
    pub on_selected: Color,
    /// `surface/nav-selected`: the sidebar's selected row
    /// (`Accent::nav_fill`). Light: the pick at its own strength, at most
    /// Pastel, with the dark text. The dark themes: a dark tint of the
    /// pick's Pastel with the light text, the selection gray for Mono.
    /// Always the pick's, never a season's.
    pub nav_selected: Color,
    /// `surface/segment-selected`: the picked segment of a text segmented
    /// control (`ui::segmented`: the type tabs, This plan / All, the
    /// Settings segments; Coming soon's slices). On the dark themes the
    /// sidebar row's tint of the pick, on the content pane's shade, with
    /// the light text; the selection gray for Mono and on Light. Icon
    /// switches and the Settings gear keep `selection` on every theme.
    pub segment_selected: Color,
    /// On the sidebar's selected row, the open plan's: the track of its
    /// progress bar (white on Light, the chrome on the dark themes) and
    /// a plain plan's bar (`Accent::nav_bar`). A seasonal plan's bar
    /// keeps its season's color there as everywhere.
    pub nav_track: Color,
    pub nav_progress: Color,
    /// `accent/link` on the dark pill across a cover's foot ("Not 2:3 ·
    /// Adjust", `COVER_BADGE`): the dark themes' link color on every
    /// theme, since the pill is dark on Light too.
    pub badge_link: Color,
    /// The green of a connected state, and its faint card fill (Light
    /// alone fills the Connected row; see `connected_frame`).
    pub success: Color,
    pub success_fill: Color,
    /// The amber of a warning (the token expiry dialog), and its disc.
    pub warning: Color,
    pub warning_fill: Color,
    /// The faint red card fill behind an error state.
    pub danger_fill: Color,
}

impl Tokens {
    /// The two-tone tokens: a darker chrome and a lighter content pane.
    pub fn new(theme: Theme, accent: Accent) -> Tokens {
        Tokens::styled(theme, accent, false)
    }

    /// The tokens for a theme and accent; `flat` uses one shade for the
    /// chrome and the content (docs/DESIGN.md section 8).
    pub fn styled(theme: Theme, accent: Accent, flat: bool) -> Tokens {
        let opaque = |colors: [u32; 7]| colors.map(hex);
        let [chrome, content, raised, field, line, text, sub] = match (theme, flat) {
            (Theme::Graphite, false) => opaque([
                0x131416, 0x1D1F22, 0x2A2D31, 0x1D1F22, 0x3A3E44, 0xEEF0F2, 0xA3A8AE,
            ]),
            (Theme::Graphite, true) => opaque([
                0x151515, 0x151515, 0x252525, 0x151515, 0x2A2A2A, 0xEEF0F2, 0xA3A8AE,
            ]),
            (Theme::Charcoal, false) => opaque([
                0x151515, 0x1C1C1C, 0x272727, 0x202020, 0x2E2E2E, 0xEDEDED, 0xA3A3A3,
            ]),
            (Theme::Charcoal, true) => opaque([
                0x151515, 0x151515, 0x242424, 0x202020, 0x2E2E2E, 0xEDEDED, 0xA3A3A3,
            ]),
            (Theme::Mocha, false) => opaque([
                0x181825, 0x1E1E2E, 0x2B2C3E, 0x232334, 0x313244, 0xCDD6F4, 0xA6ADC8,
            ]),
            (Theme::Mocha, true) => opaque([
                0x181825, 0x181825, 0x2A2B3C, 0x232334, 0x313244, 0xCDD6F4, 0xA6ADC8,
            ]),
            // One base, flat Graphite's #151515, at two strengths: the chrome
            // lets 45 % of the blurred desktop through, the content 28 %;
            // flat gives the content the chrome's glass, as flat does in
            // every theme. The grays are white veils, so they read the same
            // over any wallpaper. Fixed, no slider (decided 2026-10-25).
            (Theme::Glass, flat) => {
                let base = |alpha| Color {
                    a: alpha,
                    ..hex(0x151515)
                };
                [
                    base(0.55),
                    base(if flat { 0.55 } else { 0.72 }),
                    white(0.08),
                    white(0.05),
                    white(0.14),
                    hex(0xEEF0F2),
                    hex(0xB8BDC3),
                ]
            }
            (Theme::Light, false) => opaque([
                0xF4F5F7, 0xFFFFFF, 0xEEF0F2, 0xFFFFFF, 0xE1E4E8, 0x17181B, 0x5B616B,
            ]),
            (Theme::Light, true) => opaque([
                0xFFFFFF, 0xFFFFFF, 0xEEF0F2, 0xFFFFFF, 0xE1E4E8, 0x17181B, 0x5B616B,
            ]),
        };
        let light = theme.is_light();
        let shade = accent.shade(light);
        let pick = |on_light: Color, on_dark: Color| if light { on_light } else { on_dark };
        // On Glass a shade mixed from the see-through content would be
        // opaque, so the fills are white veils at the mockup's strengths.
        let glass = theme.is_glass();
        let veil = |alpha: f32, mixed: Color| if glass { white(alpha) } else { mixed };
        let faint = |color: Color| color.scale_alpha(0.08);
        let success = pick(hex(0x40A02B), hex(0xA6E3A1));
        let warning = pick(hex(0xA36706), hex(0xF2B544));
        let danger = pick(hex(0xD7263D), hex(0xF0525F));
        // Popovers and menus stay solid on Glass, so they read over the
        // glass they open on.
        let popover = pick(hex(0xFFFFFF), if glass { hex(0x26292D) } else { raised });
        let selection = pick(hex(0xECEEF0), veil(0.13, mix_white(content, 0.14)));
        Tokens {
            theme,
            light,
            chrome,
            content,
            raised,
            field,
            line,
            group_line: pick(line, veil(0.08, mix_white(content, 0.07))),
            text,
            sub,
            selection,
            hover: pick(hex(0xF4F5F7), veil(0.07, mix_white(content, 0.07))),
            track: pick(hex(0xE3E5E9), veil(0.14, mix_white(content, 0.12))),
            popover,
            picked: pick(hex(0xF4F5F7), mix_white(popover, 0.06)),
            dialog: if glass {
                hex(if flat { 0x151515 } else { 0x1D1F22 })
            } else {
                content
            },
            dialog_chrome: if glass {
                hex(if flat { 0x151515 } else { 0x131416 })
            } else {
                chrome
            },
            danger,
            success,
            success_fill: faint(success),
            warning,
            warning_fill: pick(hex(0xFDEBD9), hex(0xF2B544).scale_alpha(0.16)),
            danger_fill: faint(danger),
            scrim: pick(
                Color::from_rgba8(20, 22, 28, 0.32),
                Color::from_rgba8(8, 9, 10, 0.62),
            ),
            shadow: pick(
                Color::from_rgba8(20, 22, 28, 0.18),
                Color::from_rgba8(0, 0, 0, 0.6),
            ),
            rail_thumb: pick(
                Color::from_rgba8(20, 22, 28, 0.75),
                Color::from_rgba(1.0, 1.0, 1.0, 0.9),
            ),
            pinned: if glass {
                Color {
                    a: 0.94,
                    ..hex(0x151515)
                }
            } else {
                content
            },
            // KWin blurs what is behind the window, never Libri's own
            // list, so a see-through drawer would show the covers under it.
            drawer: if glass { hex(0x151515) } else { content },
            drawer_shadow: pick(
                Color::from_rgba8(20, 22, 28, 0.16),
                Color::from_rgba8(0, 0, 0, 0.55),
            ),
            accent: shade.accent,
            on_accent: shade.on,
            progress: shade.progress,
            ink: shade.accent,
            mark: shade.accent,
            selected: selection,
            on_selected: text,
            nav_selected: accent.nav_fill(light, glass, chrome).unwrap_or(selection),
            segment_selected: pick(
                selection,
                accent.nav_fill(false, glass, content).unwrap_or(selection),
            ),
            nav_track: pick(hex(0xFFFFFF), Color { a: 1.0, ..chrome }),
            nav_progress: accent.nav_bar(light),
            badge_link: accent.shade(false).accent,
        }
        .with_shade(shade)
    }

    /// These tokens with another accent: a seasonal plan draws in its
    /// season's color, with the dark text on it.
    pub fn with_accent(self, accent: Color) -> Tokens {
        self.with_shade(Shade {
            accent,
            on: if self.light { ON_LIGHT } else { ON_DARK },
            progress: accent,
        })
    }

    /// On Light the colors are fills and the text is neutral
    /// (docs/DESIGN.md section 8): the links and icons are a dark gray,
    /// the "#" marks a mid gray, and what is picked takes the accent. The
    /// dark themes color the links and marks and keep the selection gray.
    fn with_shade(self, shade: Shade) -> Tokens {
        let (ink, mark, selected, on_selected) = if self.light {
            (hex(0x2F343B), hex(0x9AA0A8), shade.accent, shade.on)
        } else {
            (shade.accent, shade.accent, self.selection, self.text)
        };
        Tokens {
            accent: shade.accent,
            on_accent: shade.on,
            progress: shade.progress,
            ink,
            mark,
            selected,
            on_selected,
            ..self
        }
    }

    /// The tokens for what stands on the `selected` fill (a selected
    /// sidebar row's label, count and marks): on Light the text and the
    /// secondary text are `on_selected`, the latter fainter; the dark
    /// themes, whose fill is the selection gray, are unchanged.
    pub fn on_selected(&self) -> Tokens {
        if !self.light {
            return *self;
        }
        let faint = self.on_selected.scale_alpha(0.72);
        Tokens {
            text: self.on_selected,
            sub: faint,
            mark: faint,
            ..*self
        }
    }

    /// The tokens for what stands in a dropdown menu's panel (the chips
    /// and segments of Filter and View): the hover is `surface/selected`,
    /// as a menu's rows have it (`ui::menu_item_style`), since the page's
    /// hover is all but the panel's own gray.
    pub fn in_menu(&self) -> Tokens {
        Tokens {
            hover: self.selection,
            ..*self
        }
    }

    /// `surface/selected` one step darker: the toast's Undo while it is
    /// pressed.
    pub fn selection_pressed(&self) -> Color {
        if self.theme.is_glass() {
            // A fainter white veil.
            return self.selection.scale_alpha(0.7);
        }
        let step = if self.light { 0.94 } else { 0.85 };
        let Color { r, g, b, .. } = self.selection;
        Color::from_rgb(r * step, g * step, b * step)
    }

    /// An accent fill under the pointer: a little of what is behind it
    /// on the dark themes, a shade darker on Light, where a paler one
    /// would fade into the page.
    pub fn accent_hover(&self) -> Color {
        if self.light {
            let dim = |c: f32| c * 0.94;
            Color::from_rgb(dim(self.accent.r), dim(self.accent.g), dim(self.accent.b))
        } else {
            self.accent.scale_alpha(0.85)
        }
    }

    /// The frame of Settings' Connected row on the dark themes, where it
    /// has no fill and its title is in the green: the green at 70 %.
    /// None on Light, which keeps the pale green fill.
    pub fn connected_frame(&self) -> Option<Color> {
        (!self.light).then(|| self.success.scale_alpha(0.7))
    }

    /// A type's color, for dots, bars and marks: the Libri set, the
    /// Catppuccin set with Catppuccin Mocha, and a brighter set with
    /// Light, where it is never the color of text (`type_text`).
    pub fn type_color(&self, media: MediaType) -> Color {
        let (libri, catppuccin, light) = match media {
            MediaType::Movies => (0xF2B544, 0xF9E2AF, 0xFFC400),
            MediaType::Shows => (0x7FB7FF, 0x89B4FA, 0x0A84FF),
            MediaType::Books => (0x8FD694, 0xA6E3A1, 0x34C759),
            MediaType::Games => (0xFF8F7A, 0xFAB387, 0xFF5A4F),
            MediaType::Anime => (0xFF8CC1, 0xF5C2E7, 0xF74F9E),
            MediaType::Music => (0xC4A7FF, 0xCBA6F7, 0xAF52DE),
        };
        hex(match self.theme {
            Theme::Graphite | Theme::Charcoal | Theme::Glass => libri,
            Theme::Mocha => catppuccin,
            Theme::Light => light,
        })
    }

    /// The color of text that names a type: the page heading, "Movie"
    /// above a title, a group's heading. The type's color on the dark
    /// themes, the normal text color on Light.
    pub fn type_text(&self, media: MediaType) -> Color {
        if self.light {
            self.text
        } else {
            self.type_color(media)
        }
    }

    /// The iced theme behind the custom styles: the window background and
    /// the defaults for widgets that are not styled by hand yet. Glass
    /// clears the window to nothing: each screen paints its own surfaces at
    /// their see-through strengths (the shell lays the chrome under the
    /// sidebar alone, not under the content), and KWin blurs the desktop
    /// behind them (`decoration`).
    pub fn iced_theme(&self) -> iced::Theme {
        iced::Theme::custom(
            "Libri",
            Palette {
                background: if self.theme.is_glass() {
                    Color::TRANSPARENT
                } else {
                    self.chrome
                },
                text: self.text,
                primary: self.accent,
                success: hex(0x5EE08A),
                warning: hex(0xF2B544),
                danger: self.danger,
            },
        )
    }
}

/// The hairline just inside a cover's edge on Light, so a white cover
/// does not dissolve into the page; nothing on the dark themes. Asked of
/// the iced theme (`Tokens::iced_theme`), which every widget is handed as
/// it is drawn, so a cover needs no tokens to draw it.
pub fn cover_edge(theme: &iced::Theme) -> Option<Color> {
    (!theme.extended_palette().is_dark).then_some(Color::from_rgba8(20, 22, 28, 0.10))
}

/// The color of the soft shadow under a cover on Light (mockup "Light
/// theme", 2026-11-18); `ui::cover` holds its two sizes.
pub const COVER_SHADOW: Color = Color::from_rgba8(20, 22, 28, 0.13);

/// Whether covers cast that shadow: on Light only. Asked of the iced
/// theme, as `cover_edge` is.
pub fn lifts_covers(theme: &iced::Theme) -> bool {
    !theme.extended_palette().is_dark
}

/// Mixes `color` toward white by `amount` (0 to 1), as the mockup's
/// `mixWhite` does. The alpha is kept, so a see-through surface stays one.
pub fn mix_white(color: Color, amount: f32) -> Color {
    let mix = |c: f32| ((c * 255.0) + (255.0 - c * 255.0) * amount).round() / 255.0;
    Color::from_rgba(mix(color.r), mix(color.g), mix(color.b), color.a)
}

/// The surface of plan cards and card-style sections: white on Light, a
/// faint white veil on Glass, a touch lighter than the content otherwise.
pub fn card_background(tokens: &Tokens) -> Color {
    if tokens.light {
        Color::WHITE
    } else if tokens.theme.is_glass() {
        white(0.04)
    } else {
        mix_white(tokens.content, 0.035)
    }
}

/// A card lifted off the page: Home's active plan (mockup 2026-11-29).
pub struct Lifted {
    pub background: Color,
    /// The 1 px hairline around it.
    pub edge: Color,
    pub shadow: iced::Shadow,
}

impl Lifted {
    /// How far the shadow reaches past the card at most; a scroll area
    /// holding the card keeps this much room around it.
    pub const REACH: f32 = 18.0;
}

/// The lifted card of a theme. Light: the content's white, a dark
/// hairline and a soft shadow. The dark themes: the content 3 % toward
/// white, a light hairline and a deeper shadow. Glass: the same edge and
/// shadow over a faint white wash, so the blur still shows through.
pub fn lifted_card(tokens: &Tokens) -> Lifted {
    let shadow = |color, y, blur_radius| iced::Shadow {
        color,
        offset: iced::Vector::new(0.0, y),
        blur_radius,
    };
    if tokens.light {
        Lifted {
            background: tokens.content,
            edge: Color::from_rgba8(20, 22, 28, 0.08),
            shadow: shadow(Color::from_rgba8(20, 22, 28, 0.10), 4.0, 14.0),
        }
    } else {
        Lifted {
            background: if tokens.theme.is_glass() {
                white(0.03)
            } else {
                mix_white(tokens.content, 0.03)
            },
            edge: white(0.08),
            shadow: shadow(Color::from_rgba8(0, 0, 0, 0.45), 6.0, Lifted::REACH),
        }
    }
}

/// The Undo toast (FigCraft "Plans › Christmas 2026, removed"):
/// `surface/card` with a 1 px `line/control` edge and the design's menu
/// shadow. Solid on Glass too, the edge as well: iced draws a border in
/// place of the fill, so a see-through one would show the page.
pub fn toast_card(tokens: &Tokens) -> Lifted {
    let background = if tokens.light {
        tokens.dialog
    } else {
        mix_white(tokens.dialog, 0.03)
    };
    Lifted {
        background,
        edge: if tokens.theme.is_glass() {
            mix_white(background, 0.08)
        } else {
            tokens.line
        },
        shadow: iced::Shadow {
            color: Color::from_rgba8(0, 0, 0, 0.5),
            offset: iced::Vector::new(0.0, 10.0),
            blur_radius: 30.0,
        },
    }
}

/// Figtree for everything, numbers included. Headings are ExtraBold, body
/// Regular, labels and buttons SemiBold. DejaVu Sans Mono only for text
/// that is code or an identifier.
pub mod font {
    use super::*;

    pub const REGULAR: Font = Font::with_name("Figtree");
    pub const ITALIC: Font = Font {
        style: Style::Italic,
        ..REGULAR
    };
    pub const MEDIUM: Font = Font {
        weight: Weight::Medium,
        ..REGULAR
    };
    pub const SEMIBOLD: Font = Font {
        weight: Weight::Semibold,
        ..REGULAR
    };
    pub const BOLD: Font = Font {
        weight: Weight::Bold,
        ..REGULAR
    };
    pub const EXTRABOLD: Font = Font {
        weight: Weight::ExtraBold,
        ..REGULAR
    };
    /// Code and identifiers: the repository, branch, file and token, file
    /// paths and names, the starter JSON and keyboard keys.
    pub const MONO: Font = Font::with_name("DejaVu Sans Mono");

    /// The font files, loaded at startup.
    pub const FILES: [&[u8]; 7] = [
        include_bytes!("../assets/fonts/figtree/Figtree-Regular.ttf"),
        include_bytes!("../assets/fonts/figtree/Figtree-Italic.ttf"),
        include_bytes!("../assets/fonts/figtree/Figtree-Medium.ttf"),
        include_bytes!("../assets/fonts/figtree/Figtree-SemiBold.ttf"),
        include_bytes!("../assets/fonts/figtree/Figtree-Bold.ttf"),
        include_bytes!("../assets/fonts/figtree/Figtree-ExtraBold.ttf"),
        include_bytes!("../assets/fonts/dejavu-sans-mono/DejaVuSansMono.ttf"),
    ];
}

/// Text sizes in logical pixels.
pub mod size {
    /// Screen titles and dialog titles.
    pub const HEADING: f32 = 26.0;
    pub const TITLE: f32 = 18.0;
    pub const BODY: f32 = 14.0;
    pub const SMALL: f32 = 13.0;
    /// Section headers in small gray caps.
    pub const SECTION: f32 = 12.5;
    /// The type headers of a grouped list.
    pub const GROUP: f32 = 24.0;
    pub const MONO: f32 = 12.0;
}

/// WCAG 2 contrast between two colors, 1 to 21.
pub fn contrast(a: Color, b: Color) -> f32 {
    fn luminance(color: Color) -> f32 {
        let channel = |c: f32| {
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
    }
    let (light, dark) = {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b), a.min(b))
    };
    (light + 0.05) / (dark + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `color` laid over `backdrop`: what a see-through surface shows.
    fn over(color: Color, backdrop: Color) -> Color {
        let lay = |c: f32, b: f32| c * color.a + b * (1.0 - color.a);
        Color::from_rgb(
            lay(color.r, backdrop.r),
            lay(color.g, backdrop.g),
            lay(color.b, backdrop.b),
        )
    }

    /// The viewer's backdrop and the dialog scrim under it together let
    /// a tenth of the screen through, on every theme.
    #[test]
    fn the_cover_viewers_backdrop_hides_nine_tenths() {
        for theme in Theme::ALL {
            let under = Tokens::styled(theme, Accent::DEFAULT, false).scrim;
            let shows = (1.0 - under.a) * (1.0 - viewer_scrim(under).a);
            assert!((shows - VIEWER_SHOWS).abs() < 1e-4, "{theme:?}: {shows}");
        }
    }

    /// The viewer's round buttons stand out from the backdrop over a
    /// black screen and over a white one, and the screen's own contrast
    /// behind them drops to a third or less.
    #[test]
    fn the_cover_viewers_round_buttons_read_over_any_screen() {
        let backdrop = |screen: Color| {
            let under = Tokens::styled(Theme::Graphite, Accent::DEFAULT, false).scrim;
            over(viewer_scrim(under), over(under, screen))
        };
        let (dark, bright) = (backdrop(Color::BLACK), backdrop(Color::WHITE));
        for fill in [VIEWER_ROUND, VIEWER_ROUND_HOVER] {
            assert!(fill.a < 1.0 && fill.a >= 0.6);
            for behind in [dark, bright] {
                let disc = over(fill, behind);
                assert!(disc.r - behind.r > 0.05, "{disc:?} on {behind:?}");
                assert!(contrast(VIEWER_TEXT, disc) >= 4.5);
            }
        }
        let spread = over(VIEWER_ROUND, bright).r - over(VIEWER_ROUND, dark).r;
        assert!(spread <= (bright.r - dark.r) * 0.4);
    }

    /// Change cover… sits on a see-through backdrop with the library's
    /// covers behind it, so nothing of it lets them through, and its
    /// label reads on it.
    #[test]
    fn the_cover_viewers_button_is_opaque() {
        for color in [VIEWER_BUTTON, VIEWER_BUTTON_HOVER, VIEWER_BUTTON_LINE] {
            assert_eq!(color.a, 1.0);
        }
        assert!(contrast(VIEWER_TEXT, VIEWER_BUTTON) >= 4.5);
        assert!(contrast(VIEWER_TEXT, VIEWER_BUTTON_HOVER) >= 4.5);
    }

    /// The contrast check of phase 1g (docs/DESIGN.md section 10): body
    /// and secondary text reach AA (4.5), the inks and the text that names
    /// a type, used for labels and headings in SemiBold or larger, reach
    /// 3, on the content and the chrome of every theme, two-tone and flat,
    /// and the text on a main button, on a picked chip and on a selected
    /// sidebar row, and the check in a ticked box, reach 4.5, Light's
    /// Vivid included since its text is dark too (2026-12-19).
    /// Light's own type colors and accents are fills, never text, so they
    /// are not checked. Glass is see-through, so its surfaces are checked
    /// over a mid gray, about what a blurred wallpaper averages; over white
    /// the body text would fall to 3.5 on the chrome, the price of glass.
    #[test]
    fn inks_and_type_colors_read_on_every_theme() {
        contrast_table();
    }

    /// Every pick and theme draws what the design file says ("Accent
    /// palette (dark)" and "(light)"), fill and bar: Light the row as
    /// picked, the dark themes Pastel for Soft and Pastel and Vivid for
    /// Vivid, whose bar is its fill; Mono one pair each. Dark text on
    /// every fill, Light's Vivid too.
    #[test]
    fn a_pick_and_a_theme_resolve_through_the_table() {
        // Per color the fills, then the bars: Light's Soft, Pastel and
        // Vivid, the dark themes' Pastel and Vivid.
        let table = [
            (
                Hue::Mauve,
                [0xECE3FC, 0xDBCAF9, 0xB698F8, 0xCBA6F7, 0xAE8DF9],
                [0xC5ACF8, 0xBA9DF8, 0xA27DF8, 0xB895F8, 0xAE8DF9],
            ),
            (
                Hue::Magenta,
                [0xFCE3F9, 0xF8CAF4, 0xE99EE3, 0xF1A7EB, 0xE47CDB],
                [0xF5A9EF, 0xF498ED, 0xE581DD, 0xED99E6, 0xE47CDB],
            ),
            (
                Hue::Rose,
                [0xFBE3EC, 0xF7CADB, 0xEF8EAF, 0xF2A7C3, 0xED7FA4],
                [0xF2A6C1, 0xF094B4, 0xEA6D97, 0xF09AB9, 0xED7FA4],
            ),
            (
                Hue::Peach,
                [0xFCE7DA, 0xF9D1B9, 0xF7B97B, 0xFBC19D, 0xF6AD55],
                [0xF7BE89, 0xF7BE89, 0xF5A13D, 0xF9BA85, 0xF6AD55],
            ),
            (
                Hue::Green,
                [0xDBF5E2, 0xBCECC8, 0x75D28C, 0xA6E3A1, 0x4CC970],
                [0x95D9A7, 0x95D9A7, 0x50C26E, 0x93D897, 0x4CC970],
            ),
            (
                Hue::Cyan,
                [0xD8F3F8, 0xB8E8F0, 0x64CFE2, 0x89DCEB, 0x22C7E3],
                [0x89D7E5, 0x89D7E5, 0x39C1D9, 0x66D5E8, 0x22C7E3],
            ),
            (
                Hue::Blue,
                [0xDDEBFA, 0xC1D9F5, 0x7CB2EF, 0x8CBEF8, 0x3F93F3],
                [0x92BEF0, 0x92BEF0, 0x589DEB, 0x72B0F6, 0x3F93F3],
            ),
        ];
        assert_eq!(table.map(|(hue, ..)| hue), Hue::ALL);
        let (on_light, on_dark) = (hex(0x1F2328), hex(0x131416));
        for (hue, fills, bars) in table {
            for (strength, light, dark) in [
                (Strength::Soft, 0, 3),
                (Strength::Pastel, 1, 3),
                (Strength::Vivid, 2, 4),
            ] {
                let accent = Accent::Color(strength, hue);
                assert_eq!(
                    accent.shade(true),
                    Shade {
                        accent: hex(fills[light]),
                        on: on_light,
                        progress: hex(bars[light]),
                    },
                    "{}",
                    accent.name()
                );
                assert_eq!(
                    accent.shade(false),
                    Shade {
                        accent: hex(fills[dark]),
                        on: on_dark,
                        progress: hex(bars[dark]),
                    },
                    "{}",
                    accent.name()
                );
                // The swatch is the theme's fill.
                assert_eq!(accent.swatch(true), hex(fills[light]));
                assert_eq!(accent.swatch(false), hex(fills[dark]));
            }
            // The dark Vivid's bar is its fill.
            assert_eq!(fills[4], bars[4], "{hue:?}");
        }
        assert_eq!(
            Accent::Mono.shade(true),
            Shade {
                accent: hex(0xDCDCDC),
                on: on_light,
                progress: hex(0x8A8A8A),
            }
        );
        assert_eq!(
            Accent::Mono.shade(false),
            Shade {
                accent: hex(0xD9D9D9),
                on: on_dark,
                progress: hex(0xE6E6E6),
            }
        );
        assert_eq!(
            Accent::default(),
            Accent::Color(Strength::Pastel, Hue::Mauve)
        );
    }

    /// One color at one strength on every accent element: the tokens of
    /// a theme all hold the pick's shade, and a plan's thin progress bars
    /// have a token of their own, the pick's bar color.
    #[test]
    fn every_accent_token_is_the_one_color() {
        for accent in every_accent() {
            for theme in Theme::ALL {
                let t = Tokens::new(theme, accent);
                let shade = accent.shade(theme.is_light());
                assert_eq!((t.accent, t.on_accent), (shade.accent, shade.on));
                assert_eq!(t.progress, shade.progress);
                assert_eq!((t.accent.a, t.progress.a), (1.0, 1.0));
                // A bar never stands on its own fill but in a dark Vivid.
                let vivid = matches!(accent, Accent::Color(Strength::Vivid, _));
                assert_eq!(
                    t.progress == t.accent,
                    vivid && !t.light,
                    "{}",
                    accent.name()
                );
                assert_ne!(t.accent_hover(), t.accent);
            }
        }
    }

    /// The names the picker shows, and the saved value both ways.
    #[test]
    fn an_accent_has_a_name_and_a_key() {
        let name = |strength, hue| Accent::Color(strength, hue).name();
        assert_eq!(name(Strength::Pastel, Hue::Rose), "Pastel Rose");
        assert_eq!(name(Strength::Soft, Hue::Magenta), "Soft Magenta");
        assert_eq!(
            Hue::ALL.map(|hue| hue.label(Strength::Pastel)),
            ["Mauve", "Magenta", "Rose", "Peach", "Green", "Cyan", "Blue"]
        );
        assert_eq!(
            Hue::ALL.map(|hue| hue.label(Strength::Vivid)),
            [
                "Violet", "Magenta", "Pink", "Amber", "Green", "Cyan", "Blue"
            ]
        );
        assert_eq!(name(Strength::Vivid, Hue::Peach), "Vivid Amber");
        assert_eq!(Accent::Mono.name(), "Mono");
        assert_eq!(Accent::DEFAULT.key(), "pastel:mauve");
        assert_eq!(Accent::Mono.key(), "mono");
        let all = every_accent();
        assert_eq!(all.len(), 22);
        for accent in all {
            assert_eq!(Accent::from_key(&accent.key()), Some(accent));
        }
        assert_eq!(Accent::from_key("vivid:Peach"), None);
        assert_eq!(Accent::from_key("neon"), None);
        // The colors the picker had until 2026-12-19.
        for gone in ["soft:beige", "pastel:teal", "vivid:beige", "vivid:teal"] {
            assert_eq!(Accent::from_key(gone), None, "{gone}");
            assert_eq!(Accent::from_old_key(gone), Accent::DEFAULT, "{gone}");
        }
    }

    /// A value the old picker saved becomes the Pastel of its color, and
    /// Pastel Mauve when the picker no longer has the color.
    #[test]
    fn an_old_accent_moves_to_the_pastel_of_its_color() {
        for (old, hue) in [
            ("vivid:Peach", Hue::Peach),
            ("vivid:Violet", Hue::Mauve),
            ("vivid:Hot pink", Hue::Rose),
            ("vivid:Amber", Hue::Mauve),
            ("vivid:Green", Hue::Green),
            ("vivid:Blue", Hue::Blue),
            ("catppuccin:Beige", Hue::Mauve),
            ("catppuccin:Rosewater", Hue::Rose),
            ("catppuccin:Flamingo", Hue::Rose),
            ("catppuccin:Pink", Hue::Rose),
            ("catppuccin:Red", Hue::Rose),
            ("catppuccin:Mauve", Hue::Mauve),
            ("catppuccin:Lavender", Hue::Blue),
            ("catppuccin:Blue", Hue::Blue),
            ("catppuccin:Sky", Hue::Blue),
            ("catppuccin:Green", Hue::Green),
            // The phone's names, and what nobody knows.
            ("Orange", Hue::Peach),
            ("Yellow", Hue::Mauve),
            ("Teal", Hue::Mauve),
            ("Sapphire", Hue::Blue),
            ("vivid:Chartreuse", Hue::Mauve),
            ("", Hue::Mauve),
        ] {
            let pastel = Accent::Color(Strength::Pastel, hue);
            assert_eq!(Accent::from_old_key(old), pastel, "{old}");
        }
    }

    /// The lifted card: white on Light, the content a touch lighter on
    /// the dark themes, a see-through wash on Glass; a hairline and a
    /// shadow on all of them, the shadow never past `Lifted::REACH`.
    #[test]
    fn a_lifted_card_stands_off_the_page_on_every_theme() {
        let card = |theme| lifted_card(&Tokens::new(theme, Accent::DEFAULT));
        let light = card(Theme::Light);
        assert_eq!(light.background, Color::WHITE);
        assert_eq!(light.edge, Color::from_rgba8(20, 22, 28, 0.08));
        assert_eq!(card(Theme::Graphite).background, hex(0x242629));
        assert_eq!(card(Theme::Glass).background, white(0.03));
        for theme in [
            Theme::Light,
            Theme::Graphite,
            Theme::Charcoal,
            Theme::Mocha,
            Theme::Glass,
        ] {
            let lifted = card(theme);
            assert!(lifted.edge.a > 0.0 && lifted.shadow.color.a > 0.0);
            assert!(lifted.shadow.blur_radius <= Lifted::REACH, "{theme:?}");
            if theme != Theme::Light {
                assert_eq!(lifted.edge, white(0.08));
                assert_eq!(lifted.shadow.offset.y, 6.0);
            }
        }
    }

    fn every_accent() -> Vec<Accent> {
        let colors = Strength::ALL
            .into_iter()
            .flat_map(|strength| Hue::ALL.map(|hue| Accent::Color(strength, hue)));
        colors.chain([Accent::Mono]).collect()
    }

    fn contrast_table() {
        let mut table = String::new();
        let mut failures = Vec::new();
        let mut check = |what: String, fg: Color, bg: Color, least: f32| {
            let ratio = contrast(fg, bg);
            table.push_str(&format!("{what}: {ratio:.2}\n"));
            if ratio < least {
                failures.push(format!("{what} is {ratio:.2}, under {least}"));
            }
        };
        for theme in Theme::ALL {
            for flat in [false, true] {
                let tokens = Tokens::styled(theme, Accent::DEFAULT, flat);
                let name = format!("{}{}", theme.label(), if flat { " flat" } else { "" });
                for (surface, bg) in [("content", tokens.content), ("chrome", tokens.chrome)] {
                    let bg = over(bg, WALLPAPER);
                    check(format!("{name} text on {surface}"), tokens.text, bg, 4.5);
                    check(format!("{name} sub on {surface}"), tokens.sub, bg, 4.5);
                    for media in MediaType::ALL {
                        let what = format!("{name} {} on {surface}", media.label());
                        check(what, tokens.type_text(media), bg, 3.0);
                    }
                    for accent in every_accent() {
                        let ink = Tokens::styled(theme, accent, flat).ink;
                        check(
                            format!("{name} {} ink on {surface}", accent.name()),
                            ink,
                            bg,
                            3.0,
                        );
                    }
                }
                for accent in every_accent() {
                    let t = Tokens::styled(theme, accent, flat);
                    let least = 4.5;
                    check(
                        format!("{name} text on {} accent", accent.name()),
                        t.on_accent,
                        t.accent,
                        least,
                    );
                    check(
                        format!("{name} text on {} sidebar row", accent.name()),
                        t.on_selected,
                        over(t.selected, over(t.chrome, WALLPAPER)),
                        least,
                    );
                }
            }
        }
        println!("{table}");
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// Every dialog surface is opaque, the popovers too: a see-through
    /// dialog would show the screen it stands on, and a picker over the
    /// form would show the form.
    #[test]
    fn dialogs_and_popovers_are_opaque_on_every_theme() {
        for theme in Theme::ALL {
            for flat in [false, true] {
                let tokens = Tokens::styled(theme, Accent::DEFAULT, flat);
                for (name, color) in [
                    ("dialog", tokens.dialog),
                    ("dialog chrome", tokens.dialog_chrome),
                    ("popover", tokens.popover),
                ] {
                    assert_eq!(color.a, 1.0, "{} {name} (flat: {flat})", theme.label());
                }
            }
        }
    }

    #[test]
    fn selection_gray_matches_the_mockup() {
        // mixWhite("#1D1F22", 0.14) in the mockup.
        let graphite = Tokens::new(Theme::Graphite, Accent::DEFAULT);
        assert_eq!(graphite.selection.into_rgba8(), [0x3D, 0x3E, 0x41, 0xFF]);
        assert_eq!(
            Tokens::new(Theme::Light, Accent::DEFAULT).selection,
            hex(0xECEEF0)
        );
    }

    #[test]
    fn flat_uses_one_shade_for_chrome_and_content() {
        let flat = Tokens::styled(Theme::Graphite, Accent::DEFAULT, true);
        assert_eq!(flat.chrome, flat.content);
        assert_eq!(flat.chrome, hex(0x151515));
        assert_eq!(flat.raised, hex(0x252525));
        // mixWhite("#151515", 0.14).
        assert_eq!(flat.selection.into_rgba8(), [0x36, 0x36, 0x36, 0xFF]);
        let light = Tokens::styled(Theme::Light, Accent::DEFAULT, true);
        assert_eq!(light.chrome, Color::WHITE);
        assert_ne!(
            Tokens::new(Theme::Light, Accent::DEFAULT).chrome,
            Color::WHITE
        );
    }

    #[test]
    fn glass_is_one_shade_at_two_strengths_with_white_veils() {
        let glass = Tokens::new(Theme::Glass, Accent::DEFAULT);
        let base = |alpha| Color {
            a: alpha,
            ..hex(0x151515)
        };
        assert_eq!(glass.chrome, base(0.55));
        assert_eq!(glass.content, base(0.72));
        assert_eq!(
            Tokens::styled(Theme::Glass, Accent::DEFAULT, true).content,
            base(0.55)
        );
        assert_eq!(glass.raised, white(0.08));
        assert_eq!(glass.selection, white(0.13));
        assert_eq!(glass.hover, white(0.07));
        assert_eq!(glass.group_line, white(0.08));
        assert_eq!(card_background(&glass), white(0.04));
        assert_eq!(glass.popover, hex(0x26292D));
        assert_eq!(glass.pinned, base(0.94));
        assert_eq!(glass.drawer, hex(0x151515), "opaque over the list");
        assert_eq!(
            Tokens::new(Theme::Mocha, Accent::DEFAULT).pinned,
            hex(0x1E1E2E)
        );
        assert_eq!(glass.type_color(MediaType::Movies), hex(0xF2B544));
        assert!(!glass.light);
        // The window clears to nothing; the shell paints the surfaces.
        assert_eq!(glass.iced_theme().palette().background, Color::TRANSPARENT);
        assert_eq!(
            Tokens::new(Theme::Graphite, Accent::DEFAULT)
                .iced_theme()
                .palette()
                .background,
            hex(0x131416)
        );
        // A mix keeps the surface see-through.
        assert_eq!(mix_white(glass.content, 0.1).a, 0.72);
    }

    /// The dark themes color the links and the "#" marks with the accent
    /// and keep the selection gray for what is picked among its like.
    #[test]
    fn the_dark_themes_color_links_and_keep_the_selection_gray() {
        let mauve = hex(0xCBA6F7);
        for theme in [Theme::Graphite, Theme::Charcoal, Theme::Mocha, Theme::Glass] {
            let t = Tokens::new(theme, Accent::DEFAULT);
            assert_eq!([t.accent, t.ink, t.mark], [mauve; 3]);
            assert_eq!(t.progress, hex(0xB895F8));
            assert_eq!((t.selected, t.on_selected), (t.selection, t.text));
            assert_eq!(t.on_selected(), t);
            assert_eq!(t.on_accent, hex(0x131416));
            assert_eq!(cover_edge(&t.iced_theme()), None);
        }
        let t = Tokens::new(Theme::Graphite, Accent::DEFAULT);
        // Connected: a green frame at 70 %, no fill.
        assert_eq!(
            t.connected_frame(),
            Some(Color::from_rgba8(0xA6, 0xE3, 0xA1, 0.7))
        );
        assert_eq!(t.type_text(MediaType::Books), hex(0x8FD694));
    }

    /// Light: colors are fills and text is neutral. Links and icons are a
    /// dark gray, the "#" marks a mid gray, and what is picked takes the
    /// accent itself, with `accent/on` on it; no paler tint anywhere.
    #[test]
    fn light_draws_colors_as_fills_and_text_neutral() {
        let light = Tokens::new(Theme::Light, Accent::DEFAULT);
        assert_eq!(light.accent, hex(0xDBCAF9));
        assert_eq!(light.progress, hex(0xBA9DF8));
        assert_eq!(light.ink, hex(0x2F343B));
        assert_eq!(light.mark, hex(0x9AA0A8));
        assert_eq!(
            (light.selected, light.on_selected),
            (light.accent, hex(0x1F2328))
        );
        let vivid = Tokens::new(Theme::Light, Accent::Color(Strength::Vivid, Hue::Peach));
        assert_eq!(
            (vivid.accent, vivid.on_accent, vivid.progress),
            (hex(0xF7B97B), hex(0x1F2328), hex(0xF5A13D))
        );
        assert_eq!(vivid.ink, hex(0x2F343B));
        // A selected row's label and count are dark on it, the count fainter.
        let row = vivid.on_selected();
        assert_eq!(row.text, hex(0x1F2328));
        assert_eq!(row.sub, hex(0x1F2328).scale_alpha(0.72));
        assert_eq!(light.connected_frame(), None);
        assert_eq!(
            [light.line, light.raised, light.selection, light.hover],
            [hex(0xE1E4E8), hex(0xEEF0F2), hex(0xECEEF0), hex(0xF4F5F7)]
        );
        assert_eq!(
            cover_edge(&light.iced_theme()),
            Some(Color::from_rgba8(20, 22, 28, 0.10))
        );
        for media in MediaType::ALL {
            assert_eq!(light.type_text(media), light.text);
        }
        assert_eq!(light.type_color(MediaType::Games), hex(0xFF5A4F));
    }

    /// The sidebar's selected row ("Accent rules (desktop)", 2026-12-19),
    /// for every pick. Light: the pick's own strength, at most Pastel,
    /// with the dark text, while chips keep the pick itself. The dark
    /// themes: the design's tint of the color's Pastel with the light
    /// text, the selection gray for Mono. The open plan's row: a white
    /// track and the Vivid bar on Light, the chrome as the track on dark.
    #[test]
    fn the_sidebars_selected_row_follows_the_pick() {
        let tints = [
            0x423A4C, 0x4B3B4A, 0x4B3B41, 0x4D4038, 0x3A4839, 0x34464A, 0x35404C,
        ];
        let light = |accent| Tokens::new(Theme::Light, accent);
        // The design's dark theme: flat Charcoal, #151515.
        let charcoal = |accent| Tokens::styled(Theme::Charcoal, accent, true);
        let near = |a: Color, b: Color| {
            [a.r - b.r, a.g - b.g, a.b - b.b]
                .iter()
                .all(|d| d.abs() <= 3.0 / 255.0)
        };
        for (hue, tint) in Hue::ALL.into_iter().zip(tints) {
            let [soft, pastel, vivid] = Strength::ALL.map(|s| Accent::Color(s, hue));
            assert_eq!(light(soft).nav_selected, soft.shade(true).accent);
            assert_eq!(light(pastel).nav_selected, pastel.shade(true).accent);
            assert_eq!(light(vivid).nav_selected, pastel.shade(true).accent);
            // Vivid stays on buttons and chips.
            assert_eq!(light(vivid).selected, vivid.shade(true).accent);
            assert_eq!(light(vivid).accent, vivid.shade(true).accent);
            for accent in [soft, pastel, vivid] {
                let name = accent.name();
                let t = light(accent);
                assert_eq!(t.on_selected, ON_LIGHT, "{name}");
                assert!(contrast(ON_LIGHT, t.nav_selected) >= 4.5, "{name}");
                assert_eq!(t.nav_track, hex(0xFFFFFF), "{name}");
                assert_eq!(t.nav_progress, vivid.shade(true).progress, "{name}");

                let d = charcoal(accent);
                assert_eq!(d.nav_selected, hex(tint), "{name}");
                // A text segmented control's picked segment: the same
                // tint on dark, the gray on Light; the icon switches and
                // the gear keep the gray on both.
                assert_eq!(d.segment_selected, hex(tint), "{name}");
                assert_eq!(t.segment_selected, t.selection, "{name}");
                assert_eq!(t.selection, hex(0xECEEF0), "{name}");
                assert_eq!(d.selection, hex(0x363636), "{name}");
                assert_eq!(d.on_selected, d.text, "{name}");
                assert!(contrast(d.text, d.nav_selected) >= 4.5, "{name}");
                // The count, secondary text, is a little under AA on the
                // tint (3.8 to 4.3), as the design draws it.
                assert!(contrast(d.sub, d.nav_selected) >= 3.8, "{name}");
                assert_eq!(d.nav_track, hex(0x151515), "{name}");
                assert_eq!(d.nav_progress, d.progress, "{name}");
                // The rest of what is picked keeps the gray.
                assert_eq!(d.selected, d.selection, "{name}");
                // "Adjust" on a cover's dark pill: the dark link color.
                assert_eq!(t.badge_link, accent.shade(false).accent, "{name}");
                assert_eq!(d.badge_link, d.ink, "{name}");

                // Another chrome: the same quarter of the Pastel over it.
                let fill = pastel.shade(false).accent;
                for (theme, flat) in [
                    (Theme::Graphite, false),
                    (Theme::Graphite, true),
                    (Theme::Charcoal, false),
                    (Theme::Mocha, false),
                    (Theme::Mocha, true),
                ] {
                    let t = Tokens::styled(theme, accent, flat);
                    let mix = |c: f32, f: f32| 0.75 * c + 0.25 * f;
                    let mixed = Color::from_rgb(
                        mix(t.chrome.r, fill.r),
                        mix(t.chrome.g, fill.g),
                        mix(t.chrome.b, fill.b),
                    );
                    assert!(near(t.nav_selected, mixed), "{name} on {theme:?}");
                    let over = Color::from_rgb(
                        mix(t.content.r, fill.r),
                        mix(t.content.g, fill.g),
                        mix(t.content.b, fill.b),
                    );
                    assert!(near(t.segment_selected, over), "{name} on {theme:?}");
                    assert!(contrast(t.text, t.segment_selected) >= 4.5);
                    assert_eq!(t.nav_track, t.chrome);
                    assert!(contrast(t.text, t.nav_selected) >= 4.5);
                }
                // Glass: the Pastel as a veil, the track solid.
                let glass = Tokens::new(Theme::Glass, accent);
                assert_eq!(glass.nav_selected, fill.scale_alpha(0.25), "{name}");
                assert_eq!(glass.segment_selected, glass.nav_selected, "{name}");
                assert_eq!(glass.nav_track, hex(0x151515));
            }
        }
        let mono = light(Accent::Mono);
        assert_eq!(
            [mono.nav_selected, mono.nav_progress],
            [hex(0xDCDCDC), hex(0x8A8A8A)]
        );
        assert_eq!(charcoal(Accent::Mono).nav_selected, hex(0x363636));
        for theme in [Theme::Graphite, Theme::Charcoal, Theme::Mocha, Theme::Glass] {
            let t = Tokens::new(theme, Accent::Mono);
            assert_eq!(t.nav_selected, t.selection);
            assert_eq!(t.segment_selected, t.selection);
            assert_eq!(t.nav_progress, hex(0xE6E6E6));
        }
    }

    /// The toast's values are the FigCraft file's, whose dark page is flat
    /// Charcoal, and it is solid on every theme.
    #[test]
    fn the_toast_is_the_designs_card() {
        let charcoal = toast_card(&Tokens::styled(Theme::Charcoal, Accent::DEFAULT, true));
        assert_eq!(charcoal.background, hex(0x1C1C1C));
        assert_eq!(charcoal.edge, hex(0x2E2E2E));
        let light = toast_card(&Tokens::new(Theme::Light, Accent::DEFAULT));
        assert_eq!(light.background, hex(0xFFFFFF));
        assert_eq!(light.edge, hex(0xE1E4E8));
        let glass = toast_card(&Tokens::styled(Theme::Glass, Accent::DEFAULT, true));
        assert_eq!(glass.background, hex(0x1C1C1C));
        assert_eq!(glass.edge, hex(0x2E2E2E));
        for theme in Theme::ALL {
            for flat in [false, true] {
                let tokens = Tokens::styled(theme, Accent::DEFAULT, flat);
                let card = toast_card(&tokens);
                assert_eq!((card.background.a, card.edge.a), (1.0, 1.0), "{theme:?}");
                // Undo's three states are three fills.
                let hovered = over(tokens.selection, card.background);
                let pressed = over(tokens.selection_pressed(), card.background);
                assert!(pressed.r < hovered.r, "{theme:?} pressed is darker");
                assert_ne!(pressed, card.background, "{theme:?}");
            }
        }
    }

    /// A seasonal plan's color replaces the accent, bars and all, with
    /// the dark text on it even after a Vivid pick on Light.
    #[test]
    fn a_seasons_color_takes_the_accents_place() {
        let dark = Tokens::new(Theme::Graphite, Accent::DEFAULT).with_accent(HALLOWEEN);
        assert_eq!([dark.accent, dark.ink, dark.progress], [HALLOWEEN; 3]);
        assert_eq!(dark.selected, dark.selection);
        let vivid = Accent::Color(Strength::Vivid, Hue::Blue);
        let light = Tokens::new(Theme::Light, vivid).with_accent(HALLOWEEN);
        assert_eq!(
            [light.accent, light.progress, light.selected],
            [HALLOWEEN; 3]
        );
        assert_eq!(light.ink, hex(0x2F343B));
        assert_eq!((light.on_accent, light.on_selected), (ON_LIGHT, ON_LIGHT));
        for season in [HALLOWEEN, CHRISTMAS] {
            assert!(contrast(ON_LIGHT, season) >= 4.5);
            assert!(contrast(ON_DARK, season) >= 4.5);
        }
    }

    #[test]
    fn catppuccin_mocha_brings_its_own_type_colors() {
        let movies = |theme| Tokens::new(theme, Accent::DEFAULT).type_color(MediaType::Movies);
        assert_eq!(movies(Theme::Graphite), hex(0xF2B544));
        assert_eq!(movies(Theme::Charcoal), hex(0xF2B544));
        assert_eq!(movies(Theme::Glass), hex(0xF2B544));
        assert_eq!(movies(Theme::Mocha), hex(0xF9E2AF));
        assert_eq!(movies(Theme::Light), hex(0xFFC400));
    }

    #[test]
    fn cover_colors_match_the_mockups_cover_of() {
        // coverOf("m1") in the mockup: (109*3 + 49*4) % 8 = 3.
        assert_eq!(cover_color("m1"), hex(0x6B4B8A));
    }
}
