//! Genshin Impact game implementation for Storekeeper.
//!
//! This crate provides the game client for fetching Genshin Impact resources
//! from the HoYoLab API.

mod client;
mod resource;

pub use client::DailyNoteResponse;
pub use client::Genshin;
pub use client::GenshinClient;
pub use resource::GenshinResource;
