//! The logic behind the calendar views, with no GUI types: week start and clock from the locale, the
//! days and the time range a view shows, the state of the online accounts, packing of bars and overlapping
//! events, and the model that turns EDS replies into what a view draws.

#![cfg_attr(not(test), warn(clippy::print_stderr, clippy::print_stdout))]

pub mod accounts;
pub mod agenda;
pub mod alerts;
pub mod cache;
pub mod colors;
pub mod custom;
pub mod edit;
pub mod feed;
pub mod format;
pub mod google;
pub mod import;
pub mod locale;
pub mod model;
pub mod names;
pub mod pack;
pub mod quick;
pub mod range;
pub mod repeat;
pub mod rows;
pub mod search;
pub mod share;
pub mod show;
pub mod tasks;
pub mod zones;

pub use locale::{WeekStart, week_start};
pub use model::{Entry, EventKey, Model, Suppress, View, make_entry};
pub use range::ViewKind;
