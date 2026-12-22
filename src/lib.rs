//! Libri for the desktop (KDE Plasma): the front end for a personal media
//! library kept as `library.json` in a GitHub repo.

pub mod album_match;
pub mod animation;
pub mod app;
pub mod artwork;
pub mod blur;
pub mod browse;
pub mod clock;
pub mod connection;
pub mod covers;
pub mod decoration;
pub mod discover;
pub mod discs;
pub mod fixtures;
pub mod follows;
pub mod github;
pub mod history;
pub mod just_released;
pub mod keep;
pub mod keymap;
pub mod link_check;
pub mod lookup;
pub mod matches;
pub mod model;
pub mod movie_dates;
pub mod music;
pub mod plans;
pub mod preferences;
pub mod public_rating;
pub mod repo;
pub mod screens;
pub mod season_parts;
pub mod series;
pub mod settings;
pub mod shared;
pub mod storage;
pub mod sync;
pub mod tags;
pub mod theme;
#[cfg(test)]
mod timings;
#[cfg(debug_assertions)]
pub mod tour;
pub mod track_paste;
pub mod ui;
pub mod upcoming;
pub mod wallet;
