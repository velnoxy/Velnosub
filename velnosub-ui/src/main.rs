//! velnosub — host bootstrap (masaüstü). Android girişi src/lib.rs'de.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() { velnosub_ui::calistir_env(); }
