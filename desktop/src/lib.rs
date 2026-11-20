//! The parts of the desktop shell that decide things, kept free of Tauri so
//! their tests run on machines without WebKitGTK.

pub mod appimage;
pub mod fleet;
pub mod nav;
pub mod single;
pub mod window_state;
