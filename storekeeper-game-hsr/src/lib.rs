//! Honkai: Star Rail game implementation for Storekeeper.
//!
//! This crate provides the game client for fetching HSR resources
//! from the HoYoLab API.

mod client;
mod resource;

pub use client::Hsr;
pub use client::HsrClient;
pub use client::NoteResponse;
pub use resource::HsrResource;
