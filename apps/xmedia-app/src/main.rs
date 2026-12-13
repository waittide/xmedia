// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() -> anyhow::Result<()> {
    xmedia_app_lib::run()
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}
