//! Domain model, list rules, file recognition, and data readers of taiga-rs.
//! No GUI dependency (ADR-0002).

pub mod anilist;
pub mod changes;
pub mod date;
pub mod export;
pub mod feed;
pub mod folders;
pub mod format;
pub mod list;
pub mod model;
pub mod playing;
pub mod recognition;
pub mod splash;
pub mod state;
pub mod stats;
pub mod v1;

pub use date::FuzzyDate;
pub use model::*;
