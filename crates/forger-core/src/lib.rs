//! GUI-free core of Discord Game Forger.
//!
//! Everything here is testable without a window: catalog parsing and search,
//! spoof-path resolution, the spoof process supervisor, networking and the
//! update check. The `forger-app` crate is a thin egui layer on top.

pub mod cache;
pub mod catalog;
pub mod config;
pub mod data_root;
pub mod instance;
pub mod logging;
pub mod model;
pub mod net;
pub mod search;
pub mod spoof_path;
pub mod stub;
pub mod supervisor;
pub mod update;
