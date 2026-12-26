// S-ware: xem gì đang chạy trên máy, của ai, và có gì lạ không.
#![cfg_attr(not(test), windows_subsystem = "windows")]
#![allow(dead_code)] // tạm thời, cho tới khi mọi phần đã được nối với nhau

mod app;
mod codec;
mod engine;
mod json;
#[macro_use]
mod lang;
mod model;
mod sha;
mod win;

fn main() {}
