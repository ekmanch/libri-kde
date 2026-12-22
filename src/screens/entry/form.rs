//! The Add and Edit dialog: the type, the online lookup on the left (Add
//! only), the form on the right, and the footer with "Also add to plan".
//! The tag picker and the new-tag confirmation open over it.

use std::fmt;
use std::rc::Rc;

use iced::widget::{
    Column, Row, button, column, container, mouse_area, opaque, pick_list, row, space, text,
    text_editor,
};
use iced::{Background, Border, Center, Color, Element, Fill, Padding};

use super::{
    CategoriesDialog, Extended, Form, Held, Message, NewTag, Overlap, Replace, ReplaceChoice,
};
use crate::app::{App, Message as AppMessage};
use crate::browse;
use crate::lookup::{self, ArtistHit, GamePlatform, Match, MusicScope, songs};
use crate::model::{BookFormat, EntryKind, EntryStatus, MediaType, TagCategory, text as rules};
use crate::screens::entry::SeasonDraft;
use crate::tags::PickerState;
use crate::theme::{self, Tokens, font};
use crate::ui::{self, ButtonKind, FocusExt, Icon, Picker};

fn msg(message: Message) -> AppMessage {
    AppMessage::Entry(message)
}

pub fn view<'a>(app: &'a App, form: &'a Form) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let adding = form.editing.is_none();
    if form.matching.is_some() {
        return matching_view(app, form, &tokens);
    }

    let mut body = Row::new().height(Fill);
    if adding || form.again {
        body = body.push(lookup(app, form, &tokens));
    }
    body = body.push(
        ui::scroll(fields(app, form, &tokens))
            .height(Fill)
            .width(Fill),
    );

    let panel = column![
        header(form, &tokens),
        ui::rule(tokens.line),
        body,
        ui::rule(tokens.line),
        footer(app, form, &tokens),
    ];
    let panel: Element<'a, AppMessage> = container(panel)
        .width(1080)
        .max_height(800)
        .height(Fill)
        .clip(true)
        // The dialogs' surface (no outline, their shadow) in the opaque
        // dialog color.
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.dialog)),
            ..ui::panel_style(&tokens, 14.0)
        })
        .into();
    // Keep the dialog inside a small window.
    let panel: Element<'_, AppMessage> = container(panel).padding([30, 40]).center(Fill).into();

    // Every layer goes through `ui::modal` whether or not its dialog is
    // open, so the tree keeps its shape and the form keeps its state.
    let with_cover = ui::modal(
        panel,
        form.cover_dialog
            .then(|| super::pick::panel(app, Message::CloseCover, &tokens)),
        msg(Message::CloseCover),
        &tokens,
    );
    let with_split = ui::modal(
        with_cover,
        form.split_dialog
            .map(|selected| super::split::dialog(app, form, selected, &tokens)),
        msg(Message::CloseSplit),
        &tokens,
    );
    let with_picker = ui::modal(
        with_split,
        form.picker.as_ref().map(|picker| {
            let close = msg(Message::ClosePicker);
            tag_picker(app, form, picker, &tokens, close.clone(), close)
        }),
        msg(Message::ClosePicker),
        &tokens,
    );
    let with_categories = tag_layers(app, form, with_picker, &tokens);
    ui::modal(
        with_categories,
        form.replace
            .as_ref()
            .map(|replace| replace_dialog(app, form, replace, &tokens)),
        msg(Message::ReplaceCancel),
        &tokens,
    )
}

/// The lookup alone, to pick an album's online match by hand ("Look for
/// another…", or "Find online match…" without a clear one).
fn matching_view<'a>(app: &'a App, form: &'a Form, tokens: &Tokens) -> Element<'a, AppMessage> {
    let header = container(
        row![
            text("Find online match").size(18).font(font::BOLD),
            space::horizontal(),
            ui::icon_button(Icon::Close, 12.0, tokens, msg(Message::Close)),
        ]
        .align_y(Center),
    )
    .height(52)
    .padding(Padding::ZERO.left(18).right(14))
    .align_y(Center);
    let tokens = *tokens;
    let panel = container(column![header, lookup(app, form, &tokens)])
        .width(MATCHING_WIDTH)
        .max_height(640)
        .height(Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.dialog_chrome)),
            ..ui::panel_style(&tokens, 14.0)
        });
    container(panel).padding([30, 40]).center(Fill).into()
}

/// The details pane's "+ Tag": the tag picker alone over the library,
/// with the new-tag confirmation and the categories dialog over it. X
/// drops the changes; Done and a click outside save them. The click is
/// taken here, not by the scrim's: this view is the window's size, so the
/// modal's opaque wrapper covers the whole scrim.
pub fn tags_view<'a>(app: &'a App, form: &'a Form) -> Element<'a, AppMessage> {
    let tokens = app.tokens();
    let picker: Element<'a, AppMessage> = match &form.picker {
        Some(picker) => tag_picker(
            app,
            form,
            picker,
            &tokens,
            msg(Message::Close),
            msg(Message::SaveTags),
        ),
        None => space().into(),
    };
    // The window's size, so the layers over the picker cover it all. A
    // press on the picker stops at `opaque`; one beside it saves.
    let picker: Element<'_, AppMessage> =
        mouse_area(container(opaque(picker)).padding([30, 40]).center(Fill))
            .on_press(msg(Message::SaveTags))
            .into();
    tag_layers(app, form, picker, &tokens)
}

/// The new-tag confirmation and the categories dialog over `base`, each
/// through `ui::modal` whether or not it is open.
fn tag_layers<'a>(
    app: &'a App,
    form: &'a Form,
    base: Element<'a, AppMessage>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let with_new_tag = ui::modal(
        base,
        form.new_tag
            .as_ref()
            .map(|new_tag| new_tag_dialog(new_tag, form.media, app.composers_active(), tokens)),
        msg(Message::CancelNewTag),
        tokens,
    );
    ui::modal(
        with_new_tag,
        form.categories
            .as_ref()
            .map(|dialog| categories_dialog(app, form, dialog, tokens)),
        msg(Message::CancelCategories),
        tokens,
    )
}

/// The phone's D12 and D13, as the mockup asks them (Library › Add: a
/// song from a saved album, Add: an album with saved songs): the cover
/// and the question, one answer per row with the first picked, and the
/// action button named after the pick. Cancel, Esc and a click outside
/// go back to the form.
fn replace_dialog<'a>(
    app: &'a App,
    form: &'a Form,
    replace: &Replace,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let (handle, tint) = match &replace.overlap {
        Overlap::Album { album_id, .. } => {
            let album = app.repo.library().entry(album_id);
            (
                album.and_then(|entry| app.artwork.cover(entry)),
                theme::cover_color(album_id),
            )
        }
        Overlap::Songs { .. } => {
            let (handle, tint, _) = form_cover(app, form);
            (handle, tint)
        }
    };
    let (title, sub) = match &replace.overlap {
        Overlap::Songs { album, songs } => {
            let n = songs.len();
            (
                format!(
                    "You have {n} {} from {album} saved",
                    if n == 1 { "song" } else { "songs" }
                ),
                songs.join(" · "),
            )
        }
        Overlap::Album {
            album,
            song,
            adding,
            ..
        } => (
            format!("{album} is already in your library"),
            format!(
                "You're {} the song {song} from it.",
                if *adding { "adding" } else { "saving" }
            ),
        ),
    };
    let header = row![
        ui::plain_cover(handle, tint, 56.0, 56.0, 6.0),
        column![
            text(title).size(19).font(font::EXTRABOLD),
            text(sub).size(13.5).color(tokens.sub),
        ]
        .spacing(3),
    ]
    .spacing(14)
    .align_y(Center);

    let options = Column::with_children(replace.overlap.choices().iter().map(|&choice| {
        let words = answer_words(&replace.overlap, choice, form.editing.is_some());
        replace_option(
            words,
            choice == replace.pick,
            replace.overlap.can(choice),
            tokens,
            msg(Message::ReplacePick(choice)),
        )
    }))
    .spacing(6);

    let pick = answer_words(&replace.overlap, replace.pick, form.editing.is_some());
    let go_kind = if pick.danger {
        ButtonKind::Destructive
    } else {
        ButtonKind::Primary
    };
    let footer = row![
        space::horizontal(),
        ui::labeled_button(
            "Cancel",
            ButtonKind::Outline,
            *tokens,
            Some(msg(Message::ReplaceCancel))
        ),
        ui::labeled_button(pick.action, go_kind, *tokens, Some(msg(Message::ReplaceGo))),
    ]
    .spacing(8);

    let tokens_copy = *tokens;
    container(column![header, options, footer].spacing(14))
        .width(560)
        .padding(Padding::new(22.0).bottom(18))
        .style(move |_| ui::panel_style(&tokens_copy, 14.0))
        .into()
}

/// An answer's words: its label, the line under it, the action button's
/// label, and whether it deletes what was saved (red).
struct AnswerWords {
    label: &'static str,
    help: String,
    action: &'static str,
    danger: bool,
}

fn answer_words(overlap: &Overlap, choice: ReplaceChoice, editing: bool) -> AnswerWords {
    let words = |label, help, action, danger| AnswerWords {
        label,
        help,
        action,
        danger,
    };
    match overlap {
        Overlap::Songs { songs, .. } => {
            let one = songs.len() == 1;
            match choice {
                ReplaceChoice::Replace => words(
                    "Replace songs with album",
                    if one {
                        "Removes the song entry. Its rating moves to the album's tracks.".to_owned()
                    } else {
                        format!(
                            "Removes the {} song entries. Their ratings move to the album's tracks.",
                            count_word(songs.len())
                        )
                    },
                    "Replace songs",
                    false,
                ),
                _ => words(
                    "Keep both",
                    format!(
                        "Keeps the song {} and {} the album.",
                        if one { "entry" } else { "entries" },
                        if editing { "saves" } else { "adds" }
                    ),
                    if editing { "Save album" } else { "Add album" },
                    false,
                ),
            }
        }
        Overlap::Album {
            album,
            song,
            rating,
            ..
        } => match choice {
            ReplaceChoice::RateOnAlbum => words(
                "Rate it on the album",
                match rating {
                    Some(rating) => format!(
                        "Saves your {rating}/10 for {song} in {album}'s tracks. No new entry; it shows on the album, not under Songs."
                    ),
                    None => format!(
                        "Give {song} a rating first: only rated tracks are kept on an album."
                    ),
                },
                "Rate on album",
                false,
            ),
            ReplaceChoice::KeepBoth => words(
                "Keep both",
                format!(
                    "{} {song} as its own song entry too, with its own status, note and tags.",
                    if editing { "Keeps" } else { "Adds" }
                ),
                if editing { "Save song" } else { "Add song" },
                false,
            ),
            ReplaceChoice::Replace => words(
                "Replace album with this song",
                format!(
                    "Deletes the {album} entry, with its rating and note, and {} {song}.",
                    if editing { "saves" } else { "adds" }
                ),
                "Replace album",
                true,
            ),
        },
    }
}

/// One answer of the replace question: the label (red when it deletes)
/// over its line, in a box with the accent outline when picked. One that
/// cannot be picked is dimmed and takes no press.
fn replace_option<'a>(
    words: AnswerWords,
    picked: bool,
    enabled: bool,
    tokens: &Tokens,
    on_press: AppMessage,
) -> Element<'a, AppMessage> {
    ui::pick_option(
        words.label,
        words.help,
        picked,
        enabled,
        words.danger,
        tokens,
        on_press,
    )
}

/// "two", "three": small counts in words, as the phone writes them.
fn count_word(n: usize) -> String {
    const WORDS: [&str; 10] = [
        "", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    WORDS
        .get(n)
        .map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

/// "Add to library", the type, and Close.
fn header<'a>(form: &Form, tokens: &Tokens) -> Element<'a, AppMessage> {
    let title = if form.editing.is_some() {
        "Edit entry"
    } else {
        "Add to library"
    };
    let types = Row::with_children(MediaType::ALL.map(|media| {
        let label = match media {
            MediaType::Movies => "Movie",
            MediaType::Shows => "Show",
            MediaType::Books => "Book",
            MediaType::Games => "Game",
            MediaType::Music => "Music",
            MediaType::Anime => "Anime",
        };
        ui::filter_chip(
            label.to_owned(),
            Some(tokens.type_color(media)),
            None,
            form.media == media,
            tokens,
            msg(Message::Type(media)),
        )
    }))
    .spacing(6);
    container(
        row![
            text(title).size(21).font(font::EXTRABOLD),
            container(types).padding(Padding::new(0.0).left(12)),
            space::horizontal(),
            ui::icon_button(Icon::Close, 18.0, tokens, msg(Message::Close)),
        ]
        .spacing(14)
        .align_y(Center),
    )
    .height(60)
    .padding(Padding::new(0.0).left(24).right(20))
    .align_y(Center)
    .into()
}

/// The lookup: a search, a game's platform filter, its matches (the
/// arrow keys move, Enter picks) in whatever state the lookup is in, and
/// "Fill in the details myself", or Cancel for "Look up again".
fn lookup<'a>(app: &'a App, form: &'a Form, tokens: &Tokens) -> Element<'a, AppMessage> {
    // A state forced for a look (`LIBRI_LOOKUP`) wins over the real one.
    let state = if app.lookup == lookup::LookupState::Results {
        form.lookup_state()
    } else {
        app.lookup
    };
    let again = form.again;
    let matches = form.matches();
    let query = form.query.trim();
    let noun = form.media.label().to_lowercase();
    let platform = form.platform_filter.as_deref();

    let music = form.media == MediaType::Music;
    let scope = form.scope();
    let artist = form.music.artist.as_ref();
    let extended = form.music.extended;
    let on_extended = music && extended == Extended::On;
    // A song's releases, listed in place of the rows.
    let versions = form.music.versions_open().filter(|_| music);
    // An artist's songs have a filter, which may leave no row.
    let filtered = music
        && artist.is_some()
        && scope == MusicScope::Songs
        && versions.is_none()
        && !form.music.hits.is_empty();
    // The line over the rows, and whether it ends in the ring: releases
    // still being checked, an artist's songs still coming.
    let mut waiting = false;
    let head =
        if music && state.shows_rows() && (!matches.is_empty() || filtered) && !query.is_empty() {
            let (head, busy) = music_head(form, scope);
            waiting = busy;
            head
        } else if form.matching.is_some() {
            "Pick the album. You compare it with yours before they are connected.".to_owned()
        } else if again {
            "Pick a match. It replaces the creator, year, description and pages; your title, note, \
         status and tags stay."
                .to_owned()
        } else if query.is_empty() && artist.is_none() {
            "Type a title to look it up online.".to_owned()
        } else if state == lookup::LookupState::Loading {
            format!("Looking up \u{201c}{query}\u{201d}\u{2026}")
        } else if state.shows_rows() && !matches.is_empty() {
            let n = matches.len();
            let found = if n == 1 {
                "1 match".to_owned()
            } else {
                format!("{n} matches")
            };
            match platform {
                Some(platform) => format!("On {platform} · {found} · ↑ ↓ to move, Enter to pick"),
                None => format!("{found} · ↑ ↓ to move, Enter to pick"),
            }
        } else {
            String::new()
        };

    // The rows, a message, or the loading placeholders.
    let mut list = Column::new().spacing(4);
    // Over the rows and always in view, clear of their scrollbar: the way
    // back and an artist's filter.
    let mut top = Column::new().spacing(4);
    // Inside an artist's list, the way back to the search's; inside a
    // song's releases, the way back to the list they were opened from.
    if versions.is_some() && artist.is_some() {
        top = top.push(back_to_results(
            format!("Back to all {}", scope.noun(2)),
            tokens,
        ));
    } else if artist.is_some() || versions.is_some() {
        top = top.push(back_to_results(
            if query.is_empty() {
                "Back to results".to_owned()
            } else {
                format!("Back to results for \u{201c}{query}\u{201d}")
            },
            tokens,
        ));
    }
    // An artist's songs: the filter, right under the way back.
    if music && artist.is_some() && scope == MusicScope::Songs && versions.is_none() {
        top = top.push(
            container(ui::search_field_at(
                32.0,
                "Filter songs",
                &form.music.filter,
                |filter| msg(Message::SongFilter(filter)),
                None,
                None,
                Some(FILTER_ID),
                tokens,
            ))
            .padding(Padding::new(0.0).bottom(4)),
        );
    }
    // An artist's songs still coming: a filter's last word is not in.
    let loading_songs = filtered && form.music.loading_songs();
    let filtering = filtered && !form.music.filter.trim().is_empty();
    let no_match = filtering && matches.is_empty() && !loading_songs;
    let message: Option<(String, bool)> = match state {
        _ if query.is_empty() && artist.is_none() => None,
        lookup::LookupState::Loading => None,
        lookup::LookupState::Offline => Some((
            "Could not reach the lookup. Check your connection and try again.".into(),
            true,
        )),
        lookup::LookupState::Failed => Some((
            "The lookup did not answer. Try again in a moment.".into(),
            true,
        )),
        lookup::LookupState::NotSetUp => Some((
            format!(
                "Lookups for {noun} are not set up on this build (no API key). You can still fill \
                 in the details yourself."
            ),
            false,
        )),
        lookup::LookupState::PartialNone => Some((
            "Some lookups could not be reached, so a match may be missing. Try again in a \
             moment."
                .into(),
            true,
        )),
        _ if no_match => Some(("No songs match.".to_owned(), false)),
        _ if matches.is_empty() && !loading_songs => Some((
            match platform {
                Some(platform) => format!("No games called that on {platform}."),
                None if on_extended => {
                    format!("No {} found in the extended results.", scope.noun(2))
                }
                None if music => format!("No {} found.", scope.noun(2)),
                None => format!("No matches among {noun}."),
            },
            false,
        )),
        _ => None,
    };
    // Extended search is offered under the rows as a link, and under "No
    // albums found." as a button.
    let offered =
        music && state == lookup::LookupState::Results && form.offers_extended() && !no_match;
    if state == lookup::LookupState::Loading && (!query.is_empty() || artist.is_some()) {
        for _ in 0..3 {
            list = list.push(placeholder_row(form.media, tokens));
        }
    } else if let Some((message, retry)) = message {
        let mut block = Column::new()
            .spacing(10)
            .push(text(message).size(13.5).color(tokens.sub));
        if retry {
            block = block.push(ui::labeled_button(
                "Try again",
                ButtonKind::Outline,
                *tokens,
                Some(msg(Message::RetryLookup)),
            ));
        }
        if offered {
            if let Some(failure) = extended_failure(extended) {
                block = block.push(text(failure).size(13).color(tokens.sub));
            }
            block = block.push(extended_button(app, extended, tokens));
        }
        list = list.push(container(block).padding([8, 4]));
    } else {
        // The artists whose names match, above a music search's rows.
        if music && artist.is_none() && versions.is_none() && !form.music.artists.is_empty() {
            for (index, hit) in form.music.artists.iter().enumerate() {
                list = list.push(artist_row(app, hit, index, scope, tokens));
            }
            list = list.push(space().height(4));
        }
        for (index, found) in matches.iter().enumerate() {
            // An artist's songs are in sections, each under its header.
            if let Some(section) = form.music.section_at(index).filter(|_| music) {
                list = list.push(
                    container(ui::section_header(section.label(), tokens)).padding(
                        Padding::new(8.0)
                            .top(if index == 0 { 6.0 } else { 14.0 })
                            .bottom(4),
                    ),
                );
            }
            list = list.push(match versions {
                Some(open) => version_row(app, form, index, found, open.checked, tokens),
                None => match_row(app, form, index, found, platform, tokens),
            });
        }
        if versions.is_some_and(|open| !open.checked) {
            // More releases may come, and none is called the original
            // until they have.
            list = list.push(waiting_row(
                app,
                "Looking for more releases\u{2026}",
                tokens,
            ));
        } else if loading_songs && filtering && !form.music.more_failed {
            list = list.push(waiting_row(
                app,
                "Still loading, more may match\u{2026}",
                tokens,
            ));
        } else if music && !matches.is_empty() {
            if form.music.more_failed {
                list = list.push(
                    container(
                        row![
                            text("Could not load more.").size(12.5).color(tokens.sub),
                            ui::labeled_button(
                                "Try again",
                                ButtonKind::Text,
                                *tokens,
                                Some(msg(Message::LookupScrolled(true))),
                            ),
                        ]
                        .spacing(6)
                        .align_y(Center),
                    )
                    .center_x(Fill)
                    .padding([6, 8]),
                );
            } else if form.music.loading_more || loading_songs {
                list = list.push(loading_more(app, tokens));
            }
        }
        if state == lookup::LookupState::Partial && !matches.is_empty() {
            list = list.push(
                container(
                    text("Some lookups could not be reached.")
                        .size(12.5)
                        .color(tokens.sub),
                )
                .padding([6, 8]),
            );
        }
    }

    let asks = if on_extended {
        "Still not listed?"
    } else {
        "Not listed?"
    };
    let foot = row![
        text(asks).size(12.5).color(tokens.sub),
        if again {
            ui::labeled_button(
                "Cancel",
                ButtonKind::Text,
                *tokens,
                Some(msg(Message::CancelLookAgain)),
            )
        } else {
            ui::labeled_button(
                "Fill in the details myself",
                ButtonKind::Text,
                *tokens,
                Some(msg(Message::Manual)),
            )
        },
    ]
    .spacing(6)
    .align_y(Center);

    let mut pane = Column::new().spacing(12).push(ui::search_field(
        "Search online",
        &form.query,
        |query| msg(Message::Query(query)),
        None,
        None,
        Some(LOOKUP_ID),
        tokens,
    ));
    // A thin accent line under the search while more rows are on their
    // way (books: Apple's rows show before Open Library answers).
    if form.searching && !matches.is_empty() && state.shows_rows() {
        let accent = tokens.accent;
        pane =
            pane.push(container(space()).width(Fill).height(2).style(move |_| {
                container::background(accent).border(Border::default().rounded(1))
            }));
    }
    if form.media == MediaType::Games {
        pane = pane.push(platform_filter(app, form, tokens));
    }
    if music && form.matching.is_none() {
        let scopes = [("Albums", MusicScope::Albums), ("Songs", MusicScope::Songs)]
            .map(|(label, s)| (label, scope == s, msg(Message::Kind(s.kind()))));
        pane = pane.push(container(ui::segmented(scopes, 30.0, tokens)).width(192));
    }
    if music {
        // While the lists are the second catalog's, the banner says so
        // and leads back.
        if on_extended {
            pane = pane.push(extended_banner(tokens));
        }
    }
    let rows = ui::scroll(list)
        .id(LOOKUP_LIST_ID)
        .height(Fill)
        .on_scroll(|viewport| {
            let bounds = viewport.bounds();
            let content = viewport.content_bounds();
            let left = content.height - bounds.height - viewport.absolute_offset().y;
            msg(Message::LookupScrolled(left < NEAR_END))
        });
    let mut head = row![text(head).size(12).color(tokens.sub)]
        .spacing(6)
        .align_y(Center);
    if waiting {
        head = head.push(busy_ring(app, 12.0, tokens));
    }
    pane = pane.push(head).push(top.push(rows).height(Fill));
    // Under the list and always in view: the extended search, until its
    // results are the ones on show.
    if music && state.shows_rows() && !matches.is_empty() && offered {
        pane = pane.push(extended_line(app, extended, tokens));
    }
    pane = pane.push(container(foot).center_x(Fill));
    // Alone in its dialog, the lookup is the dialog's width, under its
    // title, and leaves the surface with its round corners to it.
    let (width, padding, chrome) = if form.matching.is_some() {
        let padding = Padding::new(18.0).top(4);
        (MATCHING_WIDTH, padding, iced::Color::TRANSPARENT)
    } else {
        (380.0, Padding::new(18.0), tokens.dialog_chrome)
    };
    container(pane)
        .width(width)
        .height(Fill)
        .padding(padding)
        .style(move |_| container::background(chrome))
        .into()
}

/// One match: a cover, the title, and the creator, platforms (on a game
/// lookup narrowed to one) and year.
fn match_row<'a>(
    app: &'a App,
    form: &'a Form,
    index: usize,
    found: &'a Match,
    platform: Option<&str>,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let picked = form.picked == Some(index);
    let tint = theme::cover_color(&found.source);
    let handle = found
        .cover_url
        .as_deref()
        .and_then(|url| app.artwork.image(url));
    // An album's thumbnail is square, at the same width.
    let cover = ui::plain_cover(handle, tint, 44.0, match_thumb_height(form.media), 5.0);
    let music = form.media == MediaType::Music;
    let mut parts = if music {
        music_line(form, found)
    } else {
        vec![found.creator.clone().unwrap_or_default()]
    };
    if let Some(platform) = platform.filter(|_| !music) {
        let others = found.platforms.len().saturating_sub(1);
        parts.push(match others {
            0 => platform.to_owned(),
            1 => format!("{platform} and 1 more"),
            n => format!("{platform} and {n} more"),
        });
    }
    if !music {
        parts.push(found.year_text());
    }
    if let Some(edition) = &found.edition {
        parts.push(edition.clone());
    }
    parts.retain(|p| !p.is_empty());
    let words = column![
        text(&found.title).size(14.5).font(font::SEMIBOLD),
        text(parts.join(" · ")).size(12.5).color(tokens.sub),
    ]
    .spacing(2)
    .width(Fill);
    let mut content = row![cover, words].spacing(12).align_y(Center);
    // The details are on their way: a ring at the row's end.
    if form.fetching.as_deref() == Some(found.source.as_str()) {
        content = content.push(ui::spinner(14.0, tokens.sub, app.splash_phase));
    }
    // A song on several releases: the way to them, at the row's end.
    let releases = form.music.versions_of(index);
    if music && releases > 1 {
        content = content.push(row_link(
            format!("{releases} versions"),
            msg(Message::OpenVersions(index)),
            tokens,
        ));
    }
    button(content)
        .width(Fill)
        .padding(8)
        .on_press(msg(Message::Pick(index)))
        .style(ui::row_style(tokens, picked, 10.0))
        .focusable(10.0, tokens)
}

/// A link at the end of a lookup row, in the ink with a small chevron
/// ("2 versions ›"): a press of it is its own, not the row's.
fn row_link<'a>(label: String, on_press: AppMessage, tokens: &Tokens) -> Element<'a, AppMessage> {
    let hover = tokens.hover;
    button(
        row![
            text(label).size(13).font(font::SEMIBOLD).color(tokens.ink),
            ui::icon(Icon::ChevronRight, 12.0, tokens.ink),
        ]
        .spacing(4)
        .align_y(Center),
    )
    .padding([2, 4])
    .on_press(on_press)
    .style(move |_, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(hover)),
        border: Border::default().rounded(6),
        ..button::Style::default()
    })
    .focusable(6.0, tokens)
}

/// A song's length as "4:17".
/// One release of a song, in its releases' list: the album's cover and
/// name, "Album · 1977 · 4:17", and a badge: "Original" on the first, in
/// the accent, and what the others are ("Compilation", "Live", "Deluxe",
/// "Single") in the chip's gray; no badge at all until the releases are
/// `checked`, since the first is then only the first found. A press
/// fills the form with that release.
fn version_row<'a>(
    app: &'a App,
    form: &'a Form,
    index: usize,
    found: &'a Match,
    checked: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let picked = form.picked == Some(index);
    let handle = found
        .cover_url
        .as_deref()
        .and_then(|url| app.artwork.image(url));
    let cover = ui::plain_cover(handle, theme::cover_color(&found.source), 44.0, 44.0, 5.0);
    let mut parts = vec![
        found
            .record
            .map_or("Album", lookup::Record::noun)
            .to_owned(),
    ];
    parts.extend(form.music.released(found).map(|r| r.year.to_string()));
    parts.extend(found.duration.map(lookup::text::minutes));
    let words = column![
        text(found.album.as_deref().unwrap_or(&found.title))
            .size(14.5)
            .font(font::SEMIBOLD),
        text(parts.join(" · ")).size(12.5).color(tokens.sub),
    ]
    .spacing(2)
    .width(Fill);
    let mut content = row![cover, words].spacing(12).align_y(Center);
    if form.fetching.as_deref() == Some(found.source.as_str()) {
        content = content.push(ui::spinner(14.0, tokens.sub, app.splash_phase));
    }
    let badge = if !checked {
        None
    } else if index == 0 {
        Some(("Original", tokens.accent, tokens.on_accent))
    } else {
        songs::edition(found)
            .badge()
            .map(|label| (label, tokens.raised, tokens.sub))
    };
    if let Some((label, fill, ink)) = badge {
        content = content.push(
            container(text(label).size(11).font(font::BOLD).color(ink))
                .padding([2, 6])
                .style(move |_| container::background(fill).border(Border::default().rounded(4))),
        );
    }
    button(content)
        .width(Fill)
        .padding(8)
        .on_press(msg(Message::Pick(index)))
        .style(ui::row_style(tokens, picked, 10.0))
        .focusable(10.0, tokens)
}

/// "Extended results" and "Back to standard results" under the Albums |
/// Songs switch, while the lists are the second catalog's. Neither
/// catalog is named anywhere: they may change.
fn extended_banner<'a>(tokens: &Tokens) -> Element<'a, AppMessage> {
    let (fill, hover) = (tokens.nav_selected, tokens.hover);
    let back = button(
        text("Back to standard results")
            .size(13)
            .font(font::SEMIBOLD)
            .color(tokens.ink),
    )
    .padding(0)
    .on_press(msg(Message::StandardResults))
    .style(move |_, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(hover)),
        border: Border::default().rounded(4),
        ..button::Style::default()
    })
    .focusable(4.0, tokens);
    container(
        row![
            text("Extended results")
                .size(13)
                .font(font::BOLD)
                .color(tokens.text),
            space::horizontal(),
            back,
        ]
        .align_y(Center),
    )
    .width(Fill)
    .padding([9, 12])
    .style(move |_| container::background(fill).border(Border::default().rounded(8)))
    .into()
}

/// The line over the music rows, and whether it waits (the ring after
/// it). "214 songs · ↑ ↓ to move, Enter to pick" over a search, where a
/// song counts once however many releases it is on, and "214 songs ·
/// Checking releases…" while a song's releases are still being checked;
/// "Ghost · 98 albums, newest first" in an artist's albums; "Fleetwood
/// Mac · 412 songs" in their songs, "· 2 match", "· 1 match" or "· No
/// matches" after it while the filter holds text, and "Fleetwood Mac ·
/// Loading songs… 180 of 412" while they are still coming (the count
/// alone when the catalog does not say how many there are); "Dreams ·
/// Fleetwood Mac · 2 versions" in a song's releases, "· Checking
/// releases…" until they are all in.
fn music_head(form: &Form, scope: MusicScope) -> (String, bool) {
    let music = &form.music;
    if let Some(open) = music.versions_open() {
        let song = open.original();
        let mut parts = vec![songs::base_title(&song.title).to_owned()];
        parts.extend(song.creator.clone());
        parts.push(if open.checked {
            format!("{} versions", open.versions.len())
        } else {
            "Checking releases\u{2026}".to_owned()
        });
        return (parts.join(" · "), !open.checked);
    }
    let shown = form.matches().len();
    let songs_listed = scope == MusicScope::Songs;
    match (&music.artist, form.music_count()) {
        (Some(artist), _) if songs_listed && music.loading_songs() => {
            let (loaded, total) = match music.held {
                Some(Held::Loading { loaded, total }) => (loaded, Some(total)),
                // The catalog counts releases, so the loaded are counted
                // so too.
                _ if music.total.is_some() => (music.hits.len(), music.total),
                _ => (music.groups.len(), None),
            };
            let mut head = format!(
                "{} · Loading songs\u{2026} {}",
                artist.name,
                grouped(loaded)
            );
            if let Some(total) = total {
                head.push_str(&format!(" of {}", grouped(total)));
            }
            (head, true)
        }
        (Some(artist), Some(total)) if songs_listed => {
            let mut head = format!("{} · {} {}", artist.name, grouped(total), scope.noun(total));
            if !music.filter.trim().is_empty() {
                head.push_str(&match shown {
                    0 => " · No matches".to_owned(),
                    shown => format!(" · {} match", grouped(shown)),
                });
            }
            (head, false)
        }
        (Some(artist), Some(total)) => (
            format!(
                "{} · {} {}, newest first",
                artist.name,
                grouped(total),
                scope.noun(total)
            ),
            false,
        ),
        (Some(artist), None) => (
            format!("{} · {}, newest first", artist.name, scope.noun(2)),
            false,
        ),
        (None, total) => {
            let total = total.unwrap_or(shown).max(shown);
            let count = format!("{} {}", grouped(total), scope.noun(total));
            if songs_listed && music.checking() {
                (format!("{count} · Checking releases\u{2026}"), true)
            } else {
                (format!("{count} · ↑ ↓ to move, Enter to pick"), false)
            }
        }
    }
}

/// 9800 as "9,800".
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A music row's subline: "Album · Ghost · 2025" in a search, "Album ·
/// 2025" in an artist's list; "Song · Ghost · Prequelle · 2018" and "Song
/// · Prequelle · 2018". The year is the album's, once asked.
fn music_line(form: &Form, found: &Match) -> Vec<String> {
    let song = found.kind == Some(EntryKind::Song);
    let mut parts = vec![if song { "Song" } else { "Album" }.to_owned()];
    if form.music.artist.is_none() {
        parts.extend(found.creator.clone());
    }
    if song {
        parts.extend(found.album.clone());
    }
    parts.extend(form.music.released(found).map(|r| r.year.to_string()));
    parts
}

/// A matching artist above a music search's rows: the round photo, the
/// name, "Artist · 30 albums", and "All albums ›" or "All songs ›" by the
/// switch; it opens the artist's list.
fn artist_row<'a>(
    app: &'a App,
    hit: &'a ArtistHit,
    index: usize,
    scope: MusicScope,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let photo = hit
        .picture_url
        .as_deref()
        .and_then(|url| app.artwork.image(url));
    let line = match hit.albums {
        Some(n) => format!("Artist · {n} {}", MusicScope::Albums.noun(n as usize)),
        None => "Artist".to_owned(),
    };
    let all = row![
        text(format!("All {}", scope.noun(2)))
            .size(13)
            .font(font::SEMIBOLD)
            .color(tokens.ink),
        ui::icon(Icon::ChevronRight, 12.0, tokens.ink),
    ]
    .spacing(4)
    .align_y(Center);
    let content = row![
        ui::music::artist_disc(photo, &hit.name, 44.0),
        column![
            text(&hit.name).size(14.5).font(font::SEMIBOLD),
            text(line).size(12.5).color(tokens.sub),
        ]
        .spacing(2)
        .width(Fill),
        all,
    ]
    .spacing(12)
    .align_y(Center);
    button(content)
        .width(Fill)
        .padding(8)
        .on_press(msg(Message::OpenArtist(index)))
        .style(ui::row_style(tokens, false, 10.0))
        .focusable(10.0, tokens)
}

/// "‹ Back to results for “ghost”" at the top of an artist's list or
/// of a song's releases; "‹ Back to all songs" at the top of the
/// releases of a song of an artist's list.
fn back_to_results<'a>(label: String, tokens: &Tokens) -> Element<'a, AppMessage> {
    let content = row![
        ui::icon(Icon::ChevronLeft, 16.0, tokens.sub),
        text(label).size(13.5).color(tokens.sub),
    ]
    .spacing(4)
    .align_y(Center)
    .height(Fill);
    container(
        button(content)
            .height(30)
            .padding(Padding::new(0.0).left(2).right(10))
            .on_press(msg(Message::BackToResults))
            .style(ui::row_style(tokens, false, 8.0))
            .focusable(8.0, tokens),
    )
    .padding(Padding::new(0.0).bottom(2))
    .into()
}

/// A line under the rows while more may come ("Looking for more
/// releases…", "Still loading, more may match…"): the ring, then the
/// words small and gray.
fn waiting_row<'a>(app: &App, words: &'a str, tokens: &Tokens) -> Element<'a, AppMessage> {
    container(
        row![
            busy_ring(app, 12.0, tokens),
            text(words).size(12).color(tokens.sub),
        ]
        .spacing(10)
        .align_y(Center),
    )
    .padding(Padding::new(14.0).left(24).right(8))
    .into()
}

/// The ring of a search in progress: a gray track with a quarter arc in
/// the accent going round.
fn busy_ring<'a>(app: &App, size: f32, tokens: &Tokens) -> Element<'a, AppMessage> {
    ui::ring(size, tokens.line, tokens.accent, app.ring_phase)
}

/// Why the extended search could not be asked, when it could not.
fn extended_failure(extended: Extended) -> Option<&'static str> {
    match extended {
        Extended::Failed(lookup::FailureKind::Offline) => {
            Some("Extended search could not connect. Check your connection.")
        }
        Extended::Failed(lookup::FailureKind::NotConfigured) => {
            Some("Extended search is not set up on this build.")
        }
        Extended::Failed(_) => Some("Extended search did not answer. Try again in a moment."),
        _ => None,
    }
}

/// "Match not shown? Try extended search" under the rows, the link in
/// the accent ink. While it runs the link stays in place, gray and
/// without a press: a small ring going round, then "Searching…". After a
/// failure a line above says why, and the link asks again.
fn extended_line<'a>(app: &App, extended: Extended, tokens: &Tokens) -> Element<'a, AppMessage> {
    let busy = extended == Extended::Searching;
    let mut link = Row::new().spacing(7).align_y(Center);
    if busy {
        link = link.push(busy_ring(app, 12.0, tokens));
    }
    link = link.push(
        text(extended_label(extended))
            .size(13)
            .font(font::SEMIBOLD)
            .color(if busy { tokens.sub } else { tokens.ink }),
    );
    let hover = tokens.hover;
    let link = button(link)
        .padding([2, 4])
        .on_press_maybe((!busy).then(|| msg(Message::ExtendedSearch)))
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(Background::Color(hover)),
            border: Border::default().rounded(6),
            ..button::Style::default()
        })
        .focusable(6.0, tokens);
    let line = row![text("Match not shown?").size(13).color(tokens.sub), link,]
        .spacing(2)
        .align_y(Center);
    match extended_failure(extended) {
        Some(failure) => column![text(failure).size(13).color(tokens.sub), line]
            .spacing(2)
            .into(),
        None => line.into(),
    }
}

/// The link's and the button's words.
fn extended_label(extended: Extended) -> &'static str {
    match extended {
        Extended::Searching => "Searching\u{2026}",
        _ => "Try extended search",
    }
}

/// "Try extended search" as a button under "No albums found."; gray,
/// without a press and with the ring before "Searching…" while it runs.
fn extended_button<'a>(app: &App, extended: Extended, tokens: &Tokens) -> Element<'a, AppMessage> {
    let busy = extended == Extended::Searching;
    let mut words = Row::new().spacing(7).align_y(Center).height(Fill);
    if busy {
        words = words.push(busy_ring(app, 14.0, tokens));
    }
    words = words.push(
        text(extended_label(extended))
            .size(13.5)
            .font(font::SEMIBOLD)
            .color(if busy { tokens.sub } else { tokens.text }),
    );
    let tokens = *tokens;
    button(words)
        .height(34)
        .padding(Padding::from([0, 16]))
        .on_press_maybe((!busy).then(|| msg(Message::ExtendedSearch)))
        .style(move |_, status| {
            // The outline stays whole while it is busy: only the words
            // go gray.
            let status = if status == button::Status::Disabled {
                button::Status::Active
            } else {
                status
            };
            ui::button_style(ButtonKind::Outline, &tokens, status)
        })
        .focusable(8.0, &tokens)
}

/// "Loading more…" under the music rows while the next page comes.
fn loading_more<'a>(app: &App, tokens: &Tokens) -> Element<'a, AppMessage> {
    container(
        row![
            busy_ring(app, 14.0, tokens),
            text("Loading more\u{2026}").size(12.5).color(tokens.sub),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .center_x(Fill)
    .center_y(44)
    .into()
}

/// How close to the end of the music rows the next page is asked for.
const NEAR_END: f32 = 240.0;

/// A match's thumbnail is 44 px wide: 62 tall, or square for an album.
fn match_thumb_height(media: MediaType) -> f32 {
    if ui::cover::is_square(media) {
        44.0
    } else {
        62.0
    }
}

/// A gray row while the lookup is on its way.
fn placeholder_row<'a>(media: MediaType, tokens: &Tokens) -> Element<'a, AppMessage> {
    let raised = tokens.raised;
    let block = |w: f32, h: f32| {
        container(space())
            .width(w)
            .height(h)
            .style(move |_| container::background(raised).border(Border::default().rounded(5)))
    };
    container(
        row![
            block(44.0, match_thumb_height(media)),
            column![block(180.0, 14.0), block(120.0, 12.0)].spacing(8)
        ]
        .spacing(12)
        .align_y(Center),
    )
    .padding(8)
    .into()
}

/// The "Platform · Any" chip under the search, with a cross to clear a
/// picked platform, and the picker it opens: a search, Any, Your
/// platforms and All platforms.
fn platform_filter<'a>(app: &'a App, form: &'a Form, tokens: &Tokens) -> Element<'a, AppMessage> {
    let picked = form.platform_filter.as_deref();
    let chip = ui::filter_chip(
        format!("Platform · {}", picked.unwrap_or("Any")),
        None,
        None,
        picked.is_some(),
        tokens,
        msg(Message::TogglePlatformPicker),
    );
    let panel = form
        .platform_open
        .then(|| platform_picker(app, form, tokens));
    let anchor = ui::Popover::new(chip, panel)
        .align(ui::Align::Start)
        .on_dismiss(msg(Message::TogglePlatformPicker));
    let mut line = row![anchor].spacing(6).align_y(Center);
    if picked.is_some() {
        line = line.push(ui::icon_button(
            Icon::Close,
            12.0,
            tokens,
            msg(Message::PickPlatform(None)),
        ));
    }
    line.into()
}

fn platform_picker<'a>(app: &'a App, form: &'a Form, tokens: &Tokens) -> Element<'a, AppMessage> {
    let library = app.repo.library();
    let query = form.platform_query.trim().to_lowercase();
    let searching = !query.is_empty();
    let picked = form.platform_filter.as_deref();
    let platforms = app.artwork.platforms();
    let all: Vec<&GamePlatform> = platforms
        .and_then(|p| p.as_ref().ok())
        .map(|list| list.iter().collect())
        .unwrap_or_default();
    let found: Vec<&GamePlatform> = all.iter().copied().filter(|p| p.matches(&query)).collect();
    let yours = Form::your_platforms(library, app.settings.platform.as_deref());
    let others_of = |name: &str| {
        all.iter()
            .find(|p| p.name == name)
            .map(|p| p.others())
            .unwrap_or_default()
    };
    let row_of = |name: String, others: String, on: bool, pick: Option<String>| {
        let mut words = Column::new().spacing(1).push(text(name).size(14));
        if !others.is_empty() {
            words = words.push(text(others).size(12).color(tokens.sub));
        }
        let mark: Element<'a, AppMessage> = if on {
            ui::icon(Icon::Check, 14.0, tokens.ink)
        } else {
            space().width(14).into()
        };
        button(row![words.width(Fill), mark].spacing(10).align_y(Center))
            .width(Fill)
            .padding([7, 10])
            .on_press(msg(Message::PickPlatform(pick)))
            .style(ui::menu_item_style(tokens, false))
            .focusable(ui::MENU_ROW_RADIUS, tokens)
    };
    let mut list = Column::new().spacing(2);
    let mut any = false;
    let section = |head: &str| -> Element<'a, AppMessage> {
        container(ui::section_header(head, tokens))
            .padding([8, 10])
            .into()
    };
    if !searching {
        list = list.push(section("Any"));
        list = list.push(row_of(
            "Any platform".into(),
            String::new(),
            picked.is_none(),
            None,
        ));
        any = true;
    }
    let matching = |name: &String| {
        !searching
            || format!("{name} {}", others_of(name))
                .to_lowercase()
                .contains(&query)
    };
    let yours: Vec<&String> = yours.iter().filter(|n| matching(n)).collect();
    // While searching, every hit sits under one "Matches" heading.
    if searching && (!yours.is_empty() || !found.is_empty()) {
        list = list.push(section("Matches"));
    }
    if !yours.is_empty() {
        if !searching {
            list = list.push(section("Your platforms"));
        }
        for name in yours {
            list = list.push(row_of(
                name.clone(),
                others_of(name),
                picked == Some(name.as_str()),
                Some(name.clone()),
            ));
        }
        any = true;
    }
    if !found.is_empty() {
        if !searching {
            list = list.push(section("All platforms"));
        }
        for platform in found {
            list = list.push(row_of(
                platform.name.clone(),
                platform.others(),
                picked == Some(platform.name.as_str()),
                Some(platform.name.clone()),
            ));
        }
        any = true;
    }
    // The list could not be had, or is on its way.
    match platforms {
        None => {
            list = list.push(
                container(text("Loading the platforms…").size(13.5).color(tokens.sub)).padding(10),
            );
        }
        Some(Err(_)) => {
            list = list.push(
                container(
                    column![
                        text("Could not load the platforms. Check your connection and try again.")
                            .size(13.5)
                            .color(tokens.sub),
                        ui::labeled_button(
                            "Try again",
                            ButtonKind::Outline,
                            *tokens,
                            Some(msg(Message::RetryPlatforms)),
                        ),
                    ]
                    .spacing(10),
                )
                .padding(10),
            );
        }
        Some(Ok(_)) if !any => {
            list = list.push(
                container(
                    text("No platform called that.")
                        .size(13.5)
                        .color(tokens.sub),
                )
                .padding(10),
            );
        }
        Some(Ok(_)) => {}
    }
    let search = ui::search_field(
        "Search, e.g. SNES or Genesis",
        &form.platform_query,
        |q| msg(Message::PlatformQuery(q)),
        None,
        None,
        None,
        tokens,
    );
    let tokens_copy = *tokens;
    container(column![search, ui::scroll(list).height(320)].spacing(8))
        .width(340)
        .padding(10)
        .style(move |_| ui::panel_style(&tokens_copy, 12.0))
        .into()
}

/// The form's cover: the image once fetched, the placeholder's tint, and
/// whether there is a cover to fetch. The picked cover or the match's
/// own; for an entry edited without a new pick, the cover the library
/// shows.
fn form_cover(app: &App, form: &Form) -> (Option<iced::widget::image::Handle>, Color, bool) {
    // The cover is the match's, or another match's after Pick a cover.
    let tint = match (&form.cover_from, &form.source) {
        (Some(id), _) => theme::cover_color(id),
        (None, Some(source)) => theme::cover_color(source),
        (None, None) => theme::cover_color(&format!("{}/{}", form.media.key(), form.title)),
    };
    let library = app.repo.library();
    let edited = form.editing.as_deref().and_then(|id| library.entry(id));
    // An anime's TMDB poster, picked in the dialog: the tile's image.
    let poster = form.pick.poster.as_ref().and_then(|(id, url)| {
        url.clone()
            .filter(|_| form.cover_from.as_deref() == Some(id.as_str()))
    });
    let (handle, has_cover) = match poster.or_else(|| form.cover_url()) {
        Some(url) => (app.artwork.image(&url), true),
        None => (
            edited.and_then(|entry| app.artwork.cover(entry)),
            edited.is_some_and(|entry| app.artwork.cover_url(entry).is_some()),
        ),
    };
    (handle, tint, has_cover)
}

/// The lookup field's id, focused when the dialog opens.
pub const LOOKUP_ID: &str = "entry-lookup";
/// The lookup alone in its dialog (`matching_view`).
const MATCHING_WIDTH: f32 = 460.0;
/// The lookup's list of rows.
pub const LOOKUP_LIST_ID: &str = "entry-lookup-list";
/// The filter of an artist's songs, focused when their list opens.
pub const FILTER_ID: &str = "entry-lookup-filter";

/// The cover and the fields, in two columns where they pair up.
fn fields<'a>(app: &'a App, form: &'a Form, tokens: &Tokens) -> Element<'a, AppMessage> {
    let library = app.repo.library();
    // A click on the cover opens Pick a cover once there is a title: the
    // owner's own covers need no match.
    let untitled = form.title.trim().is_empty();
    let blank = untitled || form.source.is_none();
    let own_file = crate::covers::is_repo(form.cover_from.as_deref());
    // The cover is the match's, another match's after Pick a cover, or
    // one of the owner's files.
    let (handle, tint, has_cover) = form_cover(app, form);
    let cover_title = if form.title.is_empty() {
        "No title yet"
    } else {
        form.title.as_str()
    };
    // An album's cover is a 150 px square.
    let cover_height = ui::cover::height_for(150.0, ui::cover::is_square(form.media));
    let cover_face = ui::titled_cover(handle, tint, cover_title, 150.0, cover_height, 18.0);
    // A click on the cover opens Pick a cover, once there is a match.
    let cover_button = button(cover_face)
        .padding(0)
        .on_press_maybe((!untitled).then(|| msg(Message::OpenCover)))
        .style(|_, _| button::Style::default())
        .focusable(8.0, tokens);
    // "No cover yet" only when there is none: an entry saved without a
    // match can still have a cover, found by its title.
    // An anime with a TMDB show has two covers of its own, the show's
    // poster and its match's: neither is another match's, and there is
    // no way back from the default.
    let edited = form.editing.as_deref().and_then(|id| library.entry(id));
    let own_cover = form.cover_from.as_deref().is_some_and(|cover_from| {
        form.keeps_tmdb()
            && edited.is_some_and(|entry| {
                super::pick::anime_poster(entry).is_some_and(|tmdb| {
                    cover_from == tmdb || form.source.as_deref() == Some(cover_from)
                })
            })
    });
    let note = if own_file {
        Some("Your cover")
    } else if own_cover {
        Some("From the match · click to change")
    } else if form.cover_from.is_some() {
        Some("From another match")
    } else if !blank {
        Some("From the match · click to change")
    } else if !has_cover && !untitled {
        Some("No cover yet · click to add")
    } else if !has_cover {
        Some("No cover yet")
    } else {
        None
    };
    let mut cover = column![cover_button].spacing(10);
    if let Some(note) = note {
        cover = cover.push(container(text(note).size(12).color(tokens.sub)).center_x(150));
    }
    if form.cover_from.is_some() && !own_cover {
        cover = cover.push(
            container(ui::labeled_button(
                "Use the match's cover",
                ButtonKind::Text,
                *tokens,
                Some(msg(Message::PickCover(None))),
            ))
            .center_x(150),
        );
    }

    let creator_label = browse::creator_label(Some(form.media));
    let mut released = column![ui::text_field(
        "2026-12-25",
        &form.released,
        |r| msg(Message::Released(r)),
        font::REGULAR,
        tokens
    )]
    .spacing(6);
    if !form.released_is_valid() {
        released = released.push(
            text("Use a year, a month or a day: 2026, 2026-12 or 2026-12-25.")
                .size(12.5)
                .color(tokens.danger),
        );
    } else if form.ebook_note && form.editing.is_none() {
        released = released.push(
            text("Year from the ebook edition. Check if it's a reprint.")
                .size(12.5)
                .color(tokens.sub),
        );
    }

    let creator = ui::labeled(
        creator_label,
        ui::text_field(
            creator_label,
            &form.creator,
            |c| msg(Message::Creator(c)),
            font::REGULAR,
            tokens,
        ),
        tokens,
    );
    let mut grid = Column::new().spacing(16).width(Fill);
    if form.editing.is_some() && form.fetched {
        let tokens_copy = *tokens;
        grid = grid.push(
            container(
                text("Details fetched online. You can change anything.")
                    .size(13)
                    .color(tokens.sub),
            )
            .width(Fill)
            .padding([8, 12])
            .style(move |_| {
                container::background(tokens_copy.raised).border(Border::default().rounded(8))
            }),
        );
    }
    // In Edit the Title label carries "Look up again".
    let mut title_label = row![
        text("Title")
            .size(12.5)
            .font(font::SEMIBOLD)
            .color(tokens.sub)
    ]
    .spacing(8)
    .align_y(Center);
    if form.editing.is_some() && !form.again {
        let ink = tokens.ink;
        title_label = title_label.push(
            button(
                row![
                    ui::icon(Icon::Search, 12.0, ink),
                    text("Look up again").size(12.5).font(font::SEMIBOLD),
                ]
                .spacing(4)
                .align_y(Center),
            )
            .padding(0)
            .on_press(msg(Message::LookAgain))
            .style(move |_, _| button::Style {
                text_color: ink,
                ..button::Style::default()
            })
            .focusable(4.0, tokens),
        );
    }
    grid = grid.push(
        column![
            title_label,
            ui::text_field(
                "Title",
                &form.title,
                |t| msg(Message::Title(t)),
                font::REGULAR,
                tokens,
            )
        ]
        .spacing(6),
    );
    // A show has no Released field: its seasons carry the dates.
    if form.uses_seasons() {
        grid = grid.push(creator);
    } else {
        grid = grid.push(pair(creator, ui::labeled("Released", released, tokens)));
    }
    if form.media == MediaType::Anime {
        grid = grid.push(anime_kind(form, tokens));
    }
    if form.media == MediaType::Books {
        let pages = ui::labeled(
            "Pages",
            ui::text_field(
                "Optional",
                &form.pages,
                |p| msg(Message::Pages(p)),
                font::REGULAR,
                tokens,
            ),
            tokens,
        );
        grid = grid.push(pair(pages, space().into()));
    }
    if form.can_have_series() {
        grid = grid.push(pair(
            ui::labeled(
                "Series",
                ui::text_field(
                    "Optional",
                    &form.series_name,
                    |s| msg(Message::SeriesName(s)),
                    font::REGULAR,
                    tokens,
                ),
                tokens,
            ),
            ui::labeled(
                "Number",
                ui::text_field(
                    "#",
                    &form.series_number,
                    |n| msg(Message::SeriesNumber(n)),
                    font::REGULAR,
                    tokens,
                ),
                tokens,
            ),
        ));
    }
    if let Some(extra) = type_fields(form, library, tokens) {
        grid = grid.push(extra);
    }
    if form.uses_seasons() {
        grid = grid.push(season_editor(app, form, tokens));
    }

    // A show with several seasons has its status set by them.
    let status: Element<'a, AppMessage> = if form.uses_seasons() && form.seasons.len() > 1 {
        let label = browse::status_label(Some(form.media), form.status_from_seasons(app.today));
        container(
            row![
                text(label).size(14).font(font::SEMIBOLD),
                text("· Set by the seasons").size(14).color(tokens.sub),
            ]
            .spacing(5)
            .align_y(Center),
        )
        .height(34)
        .align_y(Center)
        .into()
    } else {
        let options = EntryStatus::options_for(form.media);
        let label_of = |status| browse::status_label(Some(form.media), status);
        let statuses = options.iter().map(|&status| {
            (
                label_of(status),
                form.status == status,
                msg(Message::Status(status)),
            )
        });
        // The segments share the control's width, so it is as wide as its
        // widest label needs each of them to be, with room either side:
        // at half the form "Watching" filled its segment from line to line.
        let widest = options
            .iter()
            .map(|&status| ui::text_width(label_of(status), 13.0, font::SEMIBOLD))
            .fold(0.0, f32::max);
        let count = options.len() as f32;
        let width = count * (widest + 2.0 * STATUS_ROOM) + count + 1.0;
        container(ui::segmented(statuses, 34.0, tokens))
            .width(width.max(STATUS_WIDTH))
            .into()
    };
    let rating = ui::rating(
        form.rating,
        form.rating_open,
        msg(Message::ToggleRating),
        |r| msg(Message::Rate(r)),
        ui::Align::Start,
        tokens,
    );
    grid = grid
        .push(
            // Side by side, the rating under the status where the form is
            // too narrow for both.
            row![
                ui::labeled("Status", status, tokens),
                ui::labeled("Rating", rating, tokens),
            ]
            .spacing(18)
            .wrap()
            .vertical_spacing(14),
        )
        .push(ui::labeled("Tags", tags(form, library, tokens), tokens));

    let editor = text_editor(&form.description)
        .on_action(|action| msg(Message::Description(action)))
        .height(84)
        .padding([9, 12])
        .size(14)
        .style({
            let tokens = *tokens;
            move |_, status| text_editor::Style {
                background: Background::Color(tokens.field),
                border: Border::default().rounded(8).width(1).color(match status {
                    text_editor::Status::Focused { .. } => tokens.accent,
                    _ => tokens.line,
                }),
                placeholder: tokens.sub,
                value: tokens.text,
                selection: tokens.selection,
            }
        });
    grid = grid
        .push(ui::labeled("Description", editor, tokens))
        .push(ui::labeled(
            "Note",
            ui::text_field(
                "Your own note (optional)",
                &form.note,
                |n| msg(Message::Note(n)),
                font::ITALIC,
                tokens,
            ),
            tokens,
        ))
        .push(seasonal_only(form.seasonal_only, tokens));

    container(row![cover, grid].spacing(24))
        .padding([22, 26])
        .into()
}

/// "Seasonal only", the form's last field: the name and help on the
/// left, a 38 px switch on the right; the whole row toggles it.
fn seasonal_only<'a>(on: bool, tokens: &Tokens) -> Element<'a, AppMessage> {
    let text_color = tokens.text;
    let label = column![
        text("Seasonal only").size(14).font(font::SEMIBOLD),
        text("Only wanted in its season; hidden from the main lists.")
            .size(12.5)
            .color(tokens.sub),
    ]
    .spacing(3)
    .width(Fill);
    button(
        row![label, ui::switch::track(on, 38.0, tokens)]
            .spacing(16)
            .align_y(Center),
    )
    .width(Fill)
    .padding(Padding::default().top(4))
    .on_press(msg(Message::ToggleSeasonalOnly))
    .style(move |_, _| button::Style {
        text_color,
        ..button::Style::default()
    })
    .focusable(6.0, tokens)
}

/// An anime's "Series or movie" control, with what each means. Unpicked
/// for an anime from before kinds, until the owner says.
fn anime_kind<'a>(form: &'a Form, tokens: &Tokens) -> Element<'a, AppMessage> {
    let kinds =
        [("Series", EntryKind::Series), ("Movie", EntryKind::Movie)].map(|(label, kind)| {
            (
                label,
                form.anime_kind == Some(kind),
                msg(Message::AnimeKind(kind)),
            )
        });
    let help = match form.anime_kind {
        Some(EntryKind::Series) => "Works like a show: seasons, episodes, status from the seasons.",
        Some(_) => "Works like a movie: one released date, can be part of a series.",
        None => "Not decided yet: pick one.",
    };
    ui::labeled(
        "Series or movie",
        column![
            container(ui::segmented(kinds, 34.0, tokens)).width(200),
            text(help).size(12.5).color(tokens.sub),
        ]
        .spacing(6),
        tokens,
    )
}

/// The season editor: one line per season (the name, the date, the
/// status pill and a remove cross), "+ Add season", and the note that a
/// date changed here is the owner's.
fn season_editor<'a>(app: &'a App, form: &'a Form, tokens: &Tokens) -> Element<'a, AppMessage> {
    let today = app.today;
    let several = form.seasons.len() > 1;
    let mut lines = Column::new().spacing(8);
    for season in &form.seasons {
        lines = lines.push(season_line(form, season, several, today, tokens));
    }
    let add = ui::add_chip("+ Add season", tokens, msg(Message::AddSeason));
    // "Split into", when the sources split the show in more than one way.
    let mut heading = row![
        text("Seasons")
            .size(12.5)
            .font(font::SEMIBOLD)
            .color(tokens.sub),
        space::horizontal(),
    ]
    .align_y(Center);
    if form.offers_split() {
        heading = heading.push(super::split::open_button(app, form, tokens));
    }
    let mut editor = column![
        heading,
        lines,
        add,
        text("A date you change here is yours: the daily check never overwrites it.")
            .size(12.5)
            .color(tokens.sub),
    ]
    .spacing(10);
    if form.has_tmdb_field() {
        editor = editor.push(super::split::tmdb_field(form, tokens));
    }
    editor.into()
}

fn season_line<'a>(
    form: &'a Form,
    season: &'a SeasonDraft,
    several: bool,
    today: crate::model::Date,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let number = season.number;
    let date = ui::text_field(
        "Not set",
        &season.released,
        move |d| msg(Message::SeasonDate(number, d)),
        font::REGULAR,
        tokens,
    )
    .width(170);
    let mut line = row![
        container(
            text(format!("Season {number}"))
                .size(14)
                .font(font::SEMIBOLD)
        )
        .width(90),
        date,
    ]
    .spacing(12)
    .align_y(Center);
    if !season.is_valid() {
        line = line.push(
            text("Use 2026, 2026-12 or 2026-12-25.")
                .size(12.5)
                .color(tokens.danger),
        );
    }
    if several {
        let earlier = form.seasons.iter().any(|s| {
            s.number < number
                && s.released().is_none_or(|r| r.is_released_on(today))
                && s.status != Some(EntryStatus::Done)
        });
        let catch_up = earlier.then(|| {
            let done = browse::status_label(Some(form.media), EntryStatus::Done);
            let label = if number == 2 {
                format!("Mark season 1 {done}")
            } else {
                format!("Mark seasons 1–{} {done}", number - 1)
            };
            (label, msg(Message::SeasonCatchUp(number)))
        });
        let open = form.season_menu == Some(number);
        line = line.push(ui::season_pill(
            form.media,
            season.status,
            open,
            msg(Message::FormSeasonMenu((!open).then_some(number))),
            move |status| msg(Message::SeasonStatus(number, status)),
            catch_up,
            tokens,
        ));
    }
    line = line.push(space::horizontal()).push(ui::icon_button(
        Icon::Close,
        12.0,
        tokens,
        msg(Message::RemoveSeasonDraft(number)),
    ));
    line.into()
}

/// The room a status has either side of its label in its segment.
const STATUS_ROOM: f32 = 12.0;
/// The Status control is never narrower than this, with few statuses
/// (Music's two).
const STATUS_WIDTH: f32 = 228.0;

/// Two fields side by side, sharing the width.
fn pair<'a>(
    left: Element<'a, AppMessage>,
    right: Element<'a, AppMessage>,
) -> Element<'a, AppMessage> {
    row![container(left).width(Fill), container(right).width(Fill)]
        .spacing(18)
        .into()
}

/// The fields only some types have: platforms for games, formats for
/// books, album or song (and the album) for music.
fn type_fields<'a>(
    form: &'a Form,
    library: &crate::model::Library,
    tokens: &Tokens,
) -> Option<Element<'a, AppMessage>> {
    match form.media {
        MediaType::Games => {
            let mut chips =
                Row::with_children(form.platform_options(library).into_iter().map(|platform| {
                    let on = form.platforms_on.contains(&platform);
                    ui::filter_chip(
                        platform.clone(),
                        None,
                        None,
                        on,
                        tokens,
                        msg(Message::TogglePlatform(platform)),
                    )
                }))
                .spacing(6);
            chips = match &form.other_platform {
                Some(name) => chips.push(
                    container(
                        ui::text_field(
                            "Platform",
                            name,
                            |n| msg(Message::OtherPlatform(n)),
                            font::REGULAR,
                            tokens,
                        )
                        .on_submit(msg(Message::AddOtherPlatform))
                        .size(13)
                        .padding([5, 10]),
                    )
                    .width(160),
                ),
                None => chips.push(ui::add_chip(
                    "+ Other",
                    tokens,
                    msg(Message::OpenOtherPlatform),
                )),
            };
            Some(ui::labeled(
                "Platform",
                chips.wrap().vertical_spacing(6),
                tokens,
            ))
        }
        MediaType::Books => {
            let chips = row![
                ui::filter_chip(
                    "Audiobook".into(),
                    None,
                    None,
                    form.formats.contains(&BookFormat::Audiobook),
                    tokens,
                    msg(Message::ToggleFormat(BookFormat::Audiobook))
                ),
                ui::filter_chip(
                    "Physical".into(),
                    None,
                    None,
                    form.formats.contains(&BookFormat::Physical),
                    tokens,
                    msg(Message::ToggleFormat(BookFormat::Physical))
                ),
            ]
            .spacing(6);
            Some(ui::labeled("Formats", chips, tokens))
        }
        MediaType::Music => {
            let kinds = [("Album", EntryKind::Album), ("Song", EntryKind::Song)]
                .map(|(label, kind)| (label, form.kind == kind, msg(Message::Kind(kind))));
            let kind = ui::labeled(
                "Album or song",
                container(ui::segmented(kinds, 34.0, tokens)).width(200),
                tokens,
            );
            let album = (form.kind == EntryKind::Song).then(|| {
                ui::labeled(
                    "Album (optional)",
                    ui::text_field(
                        "Album",
                        &form.album,
                        |a| msg(Message::Album(a)),
                        font::REGULAR,
                        tokens,
                    ),
                    tokens,
                )
            });
            Some(match album {
                Some(album) => pair(kind, album),
                None => kind,
            })
        }
        _ => None,
    }
}

/// The picked tags, the button that opens the picker, and the lookup's
/// suggestions not taken yet ("new" when the library has no such tag).
fn tags<'a>(
    form: &'a Form,
    library: &crate::model::Library,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    // A tag in several categories is one chip per role it has here.
    let mut chosen = Row::new().spacing(6).align_y(Center);
    for tag in &form.tags {
        let roles = form.roles_on(tag, library);
        if roles.is_empty() {
            chosen = chosen.push(ui::removable_chip(
                format!("#{tag}"),
                None,
                None,
                tokens,
                msg(Message::RemoveTag(tag.clone(), None)),
            ));
        }
        for role in roles {
            chosen = chosen.push(ui::removable_chip(
                format!("#{tag}"),
                Some(role.role_label().to_owned()),
                None,
                tokens,
                msg(Message::RemoveTag(tag.clone(), Some(role))),
            ));
        }
    }
    let more = if form.tags.is_empty() {
        "Add tags ›"
    } else {
        "Add more tags ›"
    };
    chosen = chosen.push(ui::add_chip(more, tokens, msg(Message::OpenPicker)));
    let mut column = Column::new()
        .spacing(8)
        .push(chosen.wrap().vertical_spacing(6));
    if !form.suggested.is_empty() {
        let mut suggested = Row::new()
            .spacing(6)
            .align_y(Center)
            .push(text("Suggested").size(12).color(tokens.sub));
        for suggestion in &form.suggested {
            let tag = &suggestion.tag;
            let new = !library.all_tags().any(|t| t == tag);
            // "new", "new · Actor", or "· Actor" for a tag the library
            // has under another category only ("· Music genre").
            let mut notes = Vec::new();
            if new {
                notes.push("new".to_owned());
            }
            if let Some(category) = suggestion.category {
                notes.push(category.role_label().to_owned());
            }
            let label = if notes.is_empty() {
                format!("+ #{tag}")
            } else {
                format!("+ #{tag}  {}", notes.join(" · "))
            };
            suggested = suggested.push(ui::add_chip(
                label,
                tokens,
                msg(Message::AddSuggested(tag.clone())),
            ));
        }
        column = column.push(suggested.wrap().vertical_spacing(6));
    }
    column.into()
}

/// A plan in "Also add to plan".
#[derive(Debug, Clone, PartialEq)]
struct PlanChoice {
    id: Option<String>,
    title: String,
}

impl fmt::Display for PlanChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.title)
    }
}

/// What the form does, "Also add to plan", Cancel and the main action.
fn footer<'a>(app: &'a App, form: &'a Form, tokens: &Tokens) -> Element<'a, AppMessage> {
    let hint = match (&form.editing, &form.source) {
        (Some(_), _) => "Every field can be edited.",
        (None, Some(_)) => "Fetched online. Every field can be edited.",
        (None, None) => "Fill in what you know; only the title is needed.",
    };
    let library = app.repo.library();
    let none = PlanChoice {
        id: None,
        title: "None".into(),
    };
    let choices: Vec<PlanChoice> = std::iter::once(none.clone())
        .chain(library.plans.iter().map(|plan| PlanChoice {
            id: Some(plan.id.clone()),
            title: plan.title(),
        }))
        .collect();
    let selected = choices
        .iter()
        .find(|c| c.id == form.also_plan)
        .cloned()
        .unwrap_or(none);
    let plans = pick_list(choices, Some(selected), |choice: PlanChoice| {
        msg(Message::AlsoPlan(choice.id))
    })
    .text_size(13.5)
    .padding([7, 10])
    .style({
        let tokens = *tokens;
        move |_, _| pick_list::Style {
            text_color: tokens.text,
            placeholder_color: tokens.sub,
            handle_color: tokens.sub,
            background: Background::Color(tokens.field),
            border: Border::default().rounded(8).width(1).color(tokens.line),
        }
    })
    .menu_style({
        let tokens = *tokens;
        move |_| iced::overlay::menu::Style {
            // A popover: its fill and shadow, no outline.
            background: Background::Color(tokens.popover),
            border: Border::default().rounded(8),
            text_color: tokens.text,
            selected_text_color: tokens.text,
            selected_background: Background::Color(tokens.selection),
            shadow: ui::panel_style(&tokens, 8.0).shadow,
        }
    });
    let save = if form.editing.is_some() {
        "Save"
    } else {
        "Add to library"
    };
    container(
        row![
            text(hint).size(12.5).color(tokens.sub),
            space::horizontal(),
            text("Also add to plan").size(13).color(tokens.sub),
            plans,
            hinted_button(
                "Cancel",
                "Esc",
                ButtonKind::Outline,
                tokens,
                Some(msg(Message::Close))
            ),
            hinted_button(
                save,
                "Ctrl ↵",
                ButtonKind::Primary,
                tokens,
                form.can_save().then(|| msg(Message::Save))
            ),
        ]
        .spacing(10)
        .align_y(Center),
    )
    .height(62)
    .padding(Padding::new(0.0).left(24).right(20))
    .align_y(Center)
    .into()
}

/// A button with its keyboard shortcut after the label, in mono.
fn hinted_button<'a>(
    label: &'a str,
    shortcut: &'a str,
    kind: ButtonKind,
    tokens: &Tokens,
    on_press: Option<AppMessage>,
) -> Element<'a, AppMessage> {
    let tokens = *tokens;
    let (fill, fg, border) = match kind {
        ButtonKind::Primary => (Some(tokens.accent), tokens.on_accent, None),
        _ => (None, tokens.text, Some(tokens.line)),
    };
    let disabled = on_press.is_none();
    button(
        row![
            text(label).size(14).font(font::SEMIBOLD),
            ui::mono(shortcut, 11.0, fg.scale_alpha(0.7))
        ]
        .spacing(8)
        .align_y(Center)
        .height(Fill),
    )
    .height(36)
    .padding([0, 16])
    .on_press_maybe(on_press)
    .style(move |_, _| button::Style {
        background: fill.map(|c| Background::Color(if disabled { c.scale_alpha(0.5) } else { c })),
        text_color: if disabled { fg.scale_alpha(0.5) } else { fg },
        border: Border::default()
            .rounded(8)
            .width(if border.is_some() { 1.0 } else { 0.0 })
            .color(border.unwrap_or(Color::TRANSPARENT)),
        ..button::Style::default()
    })
    .focusable(8.0, &tokens)
}

/// The form's tag picker: the shared picker with a search that can also
/// create a tag (with a "Did you mean" for near misses), the right-click
/// menu, "+ Add to Directors" and "+ Add to another category", then Clear
/// and Done. `on_close` is the
/// X, `on_done` the Done button: the same in the form, where neither
/// saves; Close and Save in the details' picker.
fn tag_picker<'a>(
    app: &'a App,
    form: &'a Form,
    state: &'a PickerState,
    tokens: &Tokens,
    on_close: AppMessage,
    on_done: AppMessage,
) -> Element<'a, AppMessage> {
    let library = app.repo.library();
    // The search in view, the long group's inside one: either can create.
    let query = rules::normalize_tag(state.typed());
    let searching = !query.is_empty();
    let groups = form.picker_groups(library);
    let holds_a_tag: Vec<TagCategory> = groups
        .iter()
        .filter(|(_, names)| names.iter().any(|n| form.tags.contains(n)))
        .map(|(c, _)| *c)
        .collect();
    let media = form.media;
    let composers = app.composers_active();

    let picker = Picker {
        state,
        groups,
        counts: library.tag_counts().into_iter().collect(),
        categories_of: Box::new(move |tag| form.categories_of(tag, library)),
        is_on: Box::new(move |tag, category| form.has_tag_as(tag, category, library)),
        // Other types' genres, Actors, Streaming and Composers stay out of
        // the way unless a group holds a tag on this entry, or you search.
        visible: Box::new(move |category| {
            category.offered_for(media) || holds_a_tag.contains(&category)
        }),
        long_group: crate::screens::library::long_group(app),
        with_menu: true,
        // The categories the Categories dialog offers for this type.
        add_to: Some(Box::new(move |category| {
            category.available(media, composers)
        })),
        with_create: true,
        height: 340.0,
        map: Rc::new(|message| msg(Message::Picker(message))),
    };

    let exists =
        library.all_tags().any(|t| t == query) || form.new_tags.iter().any(|(t, _)| *t == query);
    let create = (searching && !exists).then(|| create_box(app, form, &query, tokens));
    let header = picker.header("Tags", None, None, on_close, tokens);
    let body = picker.body("Search or create a tag", create, tokens);

    let summary = if form.tags.is_empty() {
        "No tags selected".to_owned()
    } else {
        let names: Vec<String> = form
            .tags
            .iter()
            .map(|t| crate::model::tag_label(t, &form.roles_on(t, library)))
            .collect();
        format!("{} selected: {}", form.tags.len(), names.join(", "))
    };
    let footer = ui::tag_picker::footer(
        "Clear",
        Some(msg(Message::PickerClear)),
        summary,
        "Done".to_owned(),
        on_done,
        tokens,
    );
    ui::panel(header, body, footer, 560, tokens)
}

/// Shown while the search names a tag the library does not have: a
/// "Did you mean" for a near miss, and the button that creates it.
fn create_box<'a>(
    app: &'a App,
    form: &Form,
    query: &str,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let library = app.repo.library();
    let known = library
        .all_tags()
        .chain(form.new_tags.iter().map(|(t, _)| t.as_str()));
    let similar = rules::find_similar_tag(query, known).map(str::to_owned);
    let mut content = Column::new().spacing(8);
    let hint = match &similar {
        Some(existing) => {
            content = content.push(
                row![
                    text("Did you mean").size(13),
                    ui::filter_chip(
                        format!("#{existing}"),
                        None,
                        None,
                        false,
                        tokens,
                        msg(Message::Picker(crate::tags::PickerMessage::Toggle(
                            existing.clone(),
                            None
                        )))
                    ),
                    text("?").size(13),
                ]
                .spacing(6)
                .align_y(Center),
            );
            "Or create a new tag anyway.".to_owned()
        }
        None => format!("No tag called #{query} yet."),
    };
    content = content.push(
        row![
            text(hint).size(13).color(tokens.sub).width(Fill),
            ui::labeled_button(
                format!("Create #{query}"),
                ButtonKind::Outline,
                *tokens,
                Some(msg(Message::CreateTag))
            ),
        ]
        .spacing(10)
        .align_y(Center),
    );
    let line = tokens.line;
    container(content)
        .padding([10, 12])
        .width(Fill)
        .style(move |_| {
            container::Style::default().border(Border::default().rounded(10).width(1).color(line))
        })
        .into()
}

/// Creating a tag: confirm it and pick its categories, one or several
/// (Season alone). Streaming is left out for every type but movies and
/// shows, Composers for every type but music and while the group is not
/// active (`composers`).
fn new_tag_dialog<'a>(
    new_tag: &'a NewTag,
    media: MediaType,
    composers: bool,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let categories = Row::with_children(
        TagCategory::ALL
            .into_iter()
            .filter(|c| c.available(media, composers) || new_tag.categories.contains(c))
            .map(|category| {
                ui::filter_chip(
                    category.name().to_owned(),
                    None,
                    None,
                    new_tag.categories.contains(&category),
                    tokens,
                    msg(Message::NewTagCategory(category)),
                )
            }),
    )
    .spacing(6)
    .wrap()
    .vertical_spacing(6);
    let sentence = if new_tag.categories.is_empty() {
        "Pick at least one category.".to_owned()
    } else {
        let names: Vec<&str> = new_tag.categories.iter().map(|c| c.name()).collect();
        format!(
            "It will be added to your tag list under {}.",
            join_names(&names)
        )
    };
    let body = column![
        row![
            text(format!("#{}", new_tag.name)).size(14).font(font::BOLD),
            text(" is not in your tag list yet.")
                .size(14)
                .color(tokens.sub),
        ],
        column![ui::section_header("Categories", tokens), categories].spacing(8),
        text(sentence).size(13).color(tokens.sub),
        text(
            "A tag can be in more than one category (#spanish as a language and as a music \
             genre), ticked per category on each entry. Season stands alone: picking it \
             starts over with it."
        )
        .size(12.5)
        .color(tokens.sub),
    ]
    .spacing(14);
    let footer = row![
        space::horizontal(),
        ui::labeled_button(
            "Cancel",
            ButtonKind::Outline,
            *tokens,
            Some(msg(Message::CancelNewTag))
        ),
        ui::labeled_button(
            "Create tag",
            ButtonKind::Primary,
            *tokens,
            (!new_tag.categories.is_empty()).then(|| msg(Message::ConfirmNewTag))
        ),
    ]
    .spacing(8);
    ui::dialog(
        "Create a new tag?",
        body,
        footer,
        500,
        tokens,
        msg(Message::CancelNewTag),
    )
}

/// "Genres", "Genres and Music genres", "Authors, Directors and Actors".
fn join_names(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [only] => (*only).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A tag's categories (right-click › Categories…): every category the
/// entry's type uses as a chip (Composers only while that group is
/// active), with those the tag is in, at least one picked and Season
/// alone, with where the tag is used.
fn categories_dialog<'a>(
    app: &'a App,
    form: &'a Form,
    dialog: &'a CategoriesDialog,
    tokens: &Tokens,
) -> Element<'a, AppMessage> {
    let library = app.repo.library();
    let current = form.categories_of(&dialog.tag, library);
    let composers = app.composers_active();
    let offered = TagCategory::ALL.into_iter().filter(|c| {
        c.available(form.media, composers) || current.contains(c) || dialog.draft.contains(c)
    });
    let chips = Row::with_children(offered.map(|category| {
        ui::filter_chip(
            category.name().to_owned(),
            None,
            None,
            dialog.draft.contains(&category),
            tokens,
            msg(Message::CategoryDraft(category)),
        )
    }))
    .spacing(6)
    .wrap()
    .vertical_spacing(6);
    let (head, hint, save) = (
        "Categories",
        "A tag can be in more than one category, ticked per category on each entry. At least \
         one stays; unticking one takes that role off every entry. Season stands alone.",
        "Save",
    );
    let body = column![
        text(form.usage(&dialog.tag, library))
            .size(13)
            .color(tokens.sub),
        column![ui::section_header(head, tokens), chips].spacing(8),
        text(hint).size(12.5).color(tokens.sub),
    ]
    .spacing(14);
    let footer = row![
        space::horizontal(),
        ui::labeled_button(
            "Cancel",
            ButtonKind::Outline,
            *tokens,
            Some(msg(Message::CancelCategories))
        ),
        ui::labeled_button(
            save,
            ButtonKind::Primary,
            *tokens,
            Some(msg(Message::SaveCategories))
        ),
    ]
    .spacing(8);
    ui::dialog(
        format!("#{}", dialog.tag),
        body,
        footer,
        500,
        tokens,
        msg(Message::CancelCategories),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::Screen;

    /// Reported 2026-12-20: "Watching" ran from one line of its segment
    /// to the other, and over them. Every status has room either side.
    #[test]
    fn a_status_has_room_either_side_in_its_segment() {
        for media in MediaType::ALL {
            let mut app = App::new(Screen::Library);
            let _ = app.update(msg(Message::Add));
            let _ = app.update(msg(Message::Type(media)));
            let _ = app.update(msg(Message::Manual));
            let mut ui = iced_test::Simulator::with_size(
                crate::app::settings(),
                crate::app::WINDOW_SIZE,
                app.view(),
            );
            let labels: Vec<&str> = EntryStatus::options_for(media)
                .iter()
                .map(|&status| browse::status_label(Some(media), status))
                .collect();
            let bounds: Vec<iced::Rectangle> = labels
                .iter()
                .map(|label| ui.find(*label).expect("a status").bounds())
                .collect();
            for (pair, labels) in bounds.windows(2).zip(labels.windows(2)) {
                let between = pair[1].x - (pair[0].x + pair[0].width);
                assert!(
                    between >= 2.0 * STATUS_ROOM,
                    "{media:?}: {between} px between {} and {}",
                    labels[0],
                    labels[1]
                );
            }
        }
    }
}
