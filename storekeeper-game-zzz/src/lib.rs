//! Zenless Zone Zero game implementation for Storekeeper.
//!
//! This crate provides the game client for fetching ZZZ resources
//! from the HoYoLab API.

mod client;
mod resource;

pub use client::NoteResponse;
pub use client::Zzz;
pub use client::ZzzClient;
pub use resource::ZzzResource;
