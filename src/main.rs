// S-ware: xem gì đang chạy trên máy, của ai, và có gì lạ không.
#![cfg_attr(not(test), windows_subsystem = "windows")]
#![allow(dead_code)] // tạm thời, cho tới khi mọi phần đã được nối với nhau

#[macro_use]
mod lang; // đứng đầu để các phần sau dùng được tf!
mod app;
mod codec;
mod demo;
mod engine;
mod json;
mod model;
mod sha;
mod ui;
mod win;

use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use ui::window;

static FRAME: AtomicIsize = AtomicIsize::new(0);

fn main() {
    win::sys::harden();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |k: &str| args.iter().any(|a| a.trim_start_matches('-') == k);
    if has("demo") {
        run_demo(!has("sach"));
    }
}

/// Máy mô phỏng, chỉ để thử giao diện. Hộp xác nhận được bỏ qua vì không có gì thật để mất.
fn run_demo(odd: bool) {
    let app = Arc::new(app::App::new(Box::new(demo::Demo::new(odd)), None, Box::new(|_, _| true), Box::new(|_, _, _| {})).unwrap());
    let gear = ui::d2d::Gear::new().unwrap();
    ui::ON_CLOSE.with(|f| f.set(|| unsafe { win::ffi::PostQuitMessage(0) }));
    let h = window::open(window::Open { app: app.clone(), gear, memory: None, demo: true }).unwrap();
    FRAME.store(h, Relaxed);
    std::thread::spawn(move || app.run(|| window::new_state(FRAME.load(Relaxed))));
    window::pump();
}
