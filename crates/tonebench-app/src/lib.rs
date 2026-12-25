//! Tonebench's interface.
//!
//! [`motion::Board`] turns pointer input into movement and [`motion::Intent`]s,
//! [`gear`] says what each effect looks like, and [`render::Renderer`] draws the
//! resulting [`scene::Scene`]. Only the application shell talks to the engine.

pub mod app;
pub mod gear;
pub mod motion;
pub mod render;
pub mod scene;
