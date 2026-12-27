// S-ware: xem gì đang chạy trên máy, của ai, và có gì lạ không.
#![cfg_attr(not(test), windows_subsystem = "windows")]

// Bản thiếu cờ này vẫn chạy trên mọi máy có Visual Studio, kể cả máy của GitHub, nên test không thấy lỗi.
#[cfg(not(target_feature = "crt-static"))]
compile_error!("thiếu cờ crt-static, S-ware sẽ cần VCRUNTIME140.dll: xem .cargo/config.toml");

#[macro_use]
mod lang; // đứng đầu để các phần sau dùng được tf!
mod app;
mod codec;
mod demo;
mod engine;
#[cfg(test)]
mod guard;
mod json;
mod model;
mod sha;
mod ui;
mod win;

use lang::tr;
use model::Fail;
use std::cell::Cell;
use std::path::PathBuf;
use std::process::exit;
use std::sync::Arc;
use ui::{Tab, d2d::Gear, tray, window};
use win::{ffi::*, install, paths, sys};

/// Lấy từ Cargo.toml. Lệnh đóng gói thêm đuôi cho bản thử.
pub const VERSION: &str = env!("SWARE_VERSION");

fn main() {
    sys::harden();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a.trim_start_matches('-') == name);
    if let [flag, job, ..] = &args[..]
        && flag == "--thuc-hien"
    {
        exit(win::change::run_job(job));
    }
    // Cho trình quản lý gói như winget. Không hiện cửa sổ nào của S-ware, nhưng Windows vẫn hỏi quyền quản trị.
    let quiet = has("silent");
    if quiet && has("go-bo") {
        exit(code(install::uninstall().map(|()| install::drop_old_cache())));
    }
    if quiet && option_env!("SWARE_SETUP").is_some() {
        let at = args.iter().position(|a| a == "--dir").and_then(|i| args.get(i + 1));
        exit(code(install::install_here(at.map_or("", String::as_str))));
    }
    let dir = Some(paths::data_dir()).filter(|d| !d.is_empty()).map(PathBuf::from);
    lang::set(&app::store::Prefs::open(dir.as_ref().map(|d| d.join(app::store::PREFS))).get("lang"));
    let done = if has("demo") {
        run_demo(!has("sach"))
    } else if has("go-bo") {
        remove(&paths::data_dir());
        Ok(())
    } else if option_env!("SWARE_SETUP").is_some() && !install::installed() {
        ui::setup::run().map_err(|e| why(&e))
    } else {
        run(dir)
    };
    if let Err(text) = done {
        stop(&text);
    }
}

/// Mã thoát mà các trình quản lý gói đều hiểu: người dùng từ chối, hoặc lỗi khác.
fn code(r: Result<(), Fail>) -> i32 {
    match r {
        Ok(()) => 0,
        Err(Fail::Declined) => 1602,
        Err(_) => 1603,
    }
}

/// Báo lỗi rồi thoát hẳn, từ bất cứ luồng nào.
fn stop(text: &str) -> ! {
    window::alert(&format!("{}\n\n{text}", tr("say.stopped")));
    exit(1)
}

fn why(e: &Fail) -> String {
    let text = tr(&format!("errors.{}", e.code()));
    match e {
        Fail::Os(code, place) => format!("{text}\n{place} ({code:#x})"),
        _ => text.into(),
    }
}

fn run(dir: Option<PathBuf>) -> Result<(), String> {
    const EXISTS: u32 = 183;
    // Cố ý không đóng: giữ chỗ cho bản S-ware duy nhất trong phiên đăng nhập này tới khi thoát.
    let mine = unsafe { CreateMutexW(0, 0, sys::wide(r"Local\S-ware").as_ptr()) };
    if mine == 0 || sys::last_error() == EXISTS {
        return if tray::show_other() { Ok(()) } else { Err(tr("say.otherStuck").into()) };
    }
    std::thread::spawn(install::drop_old_cache);
    let app = Arc::new(app::App::new(Box::new(win::Machine::new()), dir, Box::new(window::confirm), Box::new(tray::tell)).map_err(tr)?);
    tray::start(app.clone(), open).map_err(|e| why(&e))?;
    feed(app.clone());
    open(None);
    window::pump();
    app.release(); // không để chương trình nào đứng im mãi sau khi S-ware thoát
    Ok(())
}

/// Lấy mẫu ở luồng riêng cho tới khi thoát.
fn feed(app: Arc<app::App>) {
    std::thread::spawn(move || {
        let turns = Cell::new(0);
        let e = app.run(|| {
            window::new_state();
            tray::update();
            // Quét file hay mở một tab lớn để lại nhiều bộ nhớ trống, nên thỉnh thoảng dọn một lần.
            turns.set(turns.get() + 1);
            if turns.get() % 15 == 0 {
                sys::give_back_memory();
            }
        });
        stop(&why(&e));
    });
}

/// Mở cửa sổ chính, hoặc đưa nó ra trước nếu đang mở.
fn open(tab: Option<&str>) {
    let r = tray::app().map_or(Ok(0), |app| show(app, paths::data_dir(), false));
    if let Err(e) = r {
        window::alert(&why(&e));
    } else if let Some(t) = tab.and_then(Tab::from) {
        window::with(|ui| ui.go(t));
    }
}

fn show(app: Arc<app::App>, dir: String, demo: bool) -> Result<H, Fail> {
    if tray::front() {
        return Ok(window::current());
    }
    let memory = (!dir.is_empty()).then(|| PathBuf::from(dir).join("vi-tri.json"));
    window::open(window::Open { app, gear: Gear::new()?, memory, demo })
}

/// Máy mô phỏng, chỉ để thử giao diện. Không có gì thật để mất nên không cần hỏi, và không ghi gì xuống đĩa.
fn run_demo(odd: bool) -> Result<(), String> {
    let app = app::App::new(Box::new(demo::Demo::new(odd)), None, Box::new(|_, _| true), Box::new(|_, _, _| {})).map_err(tr)?;
    let app = Arc::new(app);
    ui::ON_CLOSE.with(|f| f.set(|| unsafe { PostQuitMessage(0) }));
    show(app.clone(), String::new(), true).map_err(|e| why(&e))?;
    feed(app);
    window::pump();
    Ok(())
}

fn remove(dir: &str) {
    if !window::ask(tr("say.remove"), &tf!("say.removeAsk", dir)) {
        return;
    }
    match install::uninstall() {
        Ok(()) => {
            install::drop_old_cache(); // chỉ là bộ nhớ đệm; nhật ký thay đổi thì giữ lại
            window::notify(tr("say.removeDone"));
        }
        Err(Fail::Declined) => window::notify(tr("say.declined")),
        Err(e) => window::alert(&format!("{}\n\n{}", tr("say.installFailed"), why(&e))),
    }
}
