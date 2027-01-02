//! UI-independent inventory service for the local browser application.
mod cli;
mod connector;
pub mod exchange;
pub mod http;
pub mod inventory;
mod master;
mod update;
pub use update::cleanup_backup;
mod planner;
mod recipes;
mod server;
pub use server::{initialize_database, listen, serve, storage_dir, Instance};
