//! What the owner must hear of once, in a dialog over everything: the
//! changes a sync could not make on GitHub's copy, and a file on this
//! computer that could not be read. Nothing is dropped without a word.

use iced::widget::{column, row, space, text};
use iced::{Center, Element};

use crate::app::{App, Message};
use crate::storage::Aside;
use crate::sync::{Lost, Why};
use crate::theme::font;
use crate::ui;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub text: String,
    /// What it is about, each with a line under it.
    pub rows: Vec<(String, String)>,
}

/// How many rows are listed; the rest are counted.
const ROWS: usize = 8;

impl Notice {
    /// The queued changes that GitHub's copy left no place for.
    pub fn lost(lost: &[Lost]) -> Option<Notice> {
        if lost.is_empty() {
            return None;
        }
        let why = |why| match why {
            Why::There => "It was on GitHub already, with other details. Those were kept.",
            Why::Gone => "What it changes is no longer in the library.",
        };
        let mut rows: Vec<(String, String)> = lost
            .iter()
            .take(ROWS)
            .map(|lost| (lost.summary.clone(), why(lost.why).to_owned()))
            .collect();
        if lost.len() > ROWS {
            rows.push((format!("And {} more", lost.len() - ROWS), String::new()));
        }
        Some(Notice {
            title: if lost.len() == 1 {
                "A change was not saved".into()
            } else {
                format!("{} changes were not saved", lost.len())
            },
            text: "The library changed on GitHub before Libri could save your changes.".into(),
            rows,
        })
    }

    /// A file here that was put aside; `kept_locally` when there is no
    /// GitHub to read it from again.
    pub fn aside(aside: &Aside, kept_locally: bool) -> Notice {
        let kept = match &aside.kept_as {
            Some(name) => format!("It was kept as {name}."),
            None => "It was left as it is.".to_owned(),
        };
        let next = match kept_locally {
            false => "Libri reads GitHub's copy instead.",
            true if aside.name == "library.json" => {
                "Libri starts with an empty library. Connect to GitHub again to get its copy."
            }
            true => "Libri starts it anew.",
        };
        Notice {
            title: format!("{} here can't be read", aside.name),
            text: format!("{kept} {next}"),
            rows: vec![(aside.reason.clone(), String::new())],
        }
    }
}

/// The first notice waiting, over `base`.
pub fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let tokens = app.tokens();
    let dialog = app.notices.first().map(|notice| {
        let rows = notice.rows.iter().map(|(name, detail)| {
            let mut lines = column![text(name).size(14).font(font::SEMIBOLD)].spacing(1);
            if !detail.is_empty() {
                lines = lines.push(text(detail).size(13).color(tokens.sub));
            }
            lines.into()
        });
        let body = column![text(&notice.text).size(14), column(rows).spacing(10)].spacing(14);
        let footer = row![
            space::horizontal(),
            ui::labeled_button(
                "OK",
                ui::ButtonKind::Primary,
                tokens,
                Some(Message::NoticeRead)
            ),
        ]
        .align_y(Center);
        ui::dialog(
            notice.title.as_str(),
            body,
            footer,
            520,
            &tokens,
            Message::NoticeRead,
        )
    });
    ui::modal(base, dialog, Message::NoticeRead, &tokens)
}

/// Two changes that were not made, for the captures and the tour.
pub fn demo() -> Vec<Lost> {
    let lost = |summary: &str, why| Lost {
        summary: summary.into(),
        why,
    };
    vec![
        lost("Add Weapons", Why::There),
        lost("Rate The Mummy 9 of 10", Why::Gone),
    ]
}

/// A `settings.json` that was put aside, for the captures and the tour.
pub fn demo_aside() -> Aside {
    Aside {
        name: "settings.json".into(),
        reason: "settings.json version 2 is not supported".into(),
        kept_as: Some("settings.json.20261228-101500.unreadable".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::Screen;

    #[test]
    fn a_notice_is_read_once_and_lists_what_was_lost() {
        assert_eq!(Notice::lost(&[]), None);
        let mut app = App::new(Screen::Library);
        app.notices.extend(Notice::lost(&demo()));
        app.notices.push(Notice::aside(&demo_aside(), true));
        assert_eq!(app.notices[0].title, "2 changes were not saved");
        let mut ui = iced_test::simulator(app.view());
        assert!(ui.find("Rate The Mummy 9 of 10").is_ok());
        assert!(ui.click("OK").is_ok());
        for message in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(message);
        }
        assert_eq!(app.notices.len(), 1);
        assert!(app.notices[0].text.contains("Libri starts it anew"));
        let _ = app.update(Message::Key(crate::app::KeyPress::Escape));
        assert!(app.notices.is_empty());
    }
}
