//! «Дела» — лёгкий нативный трекер задач для macOS.
//! Стек: Rust 1.101 + AppKit (objc2 / objc2-app-kit / objc2-foundation).
//! Без WebView, HTML, Tauri и Electron: окно, контролы, список и звук — нативные.

mod logic;
mod sound;
mod ui;

fn main() {
    ui::run();
}
