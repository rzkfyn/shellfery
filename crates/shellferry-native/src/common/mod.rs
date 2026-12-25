//! Shared by every feature folder. See ARCHITECTURE.md.

// Part of this has no caller until the features land; remove this then.
#![allow(dead_code)]

pub mod bus;
pub mod connections;
pub mod events;
pub mod jobs;
pub mod layout;
pub mod settings;
pub mod single_instance;
pub mod state;
pub mod theme;
