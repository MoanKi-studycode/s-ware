//! Phần chạm vào Windows thật.

pub mod blocklist;
pub mod com;
pub mod deep;
pub mod der;
pub mod detail;
pub mod ffi;
pub mod identity;
pub mod machine;
pub mod package;
pub mod paths;
pub mod perf;
pub mod procs;
pub mod reg;
pub mod services;
pub mod sys;
pub mod window;
pub mod change;
pub mod clean;
pub mod hw;
pub mod install;
pub mod linux;
pub mod posture;
pub mod startup;
pub mod tasks;
pub mod watch;
pub mod xml;

pub use machine::{Machine, Sampler};
