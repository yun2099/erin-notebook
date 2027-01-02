//! UI-independent inventory service for the local browser application.
mod cli;
mod connector;
pub mod exchange;
pub mod http;
pub mod inventory;
mod master;
mod merchant;
mod update;
pub use update::cleanup_backup;
mod planner;
mod recipes;
mod server;
pub mod stats;
pub use server::{listen, serve, storage_dir, Instance};
