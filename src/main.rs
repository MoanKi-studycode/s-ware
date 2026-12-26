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
mod win;

fn main() {}
