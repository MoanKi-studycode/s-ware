//! Nơi S-ware lấy dữ liệu và ra lệnh: máy Windows thật, hoặc máy mô phỏng để thử giao diện.

use crate::model::*;
use crate::win::clean::Stop;
use crate::win::window::Icon;
use crate::win::{Machine, Sampler, change, clean, detail, hw, linux, procs, space, watch};
use std::sync::Arc;

/// Phần lấy mẫu, chỉ dùng trong một luồng.
pub trait Sampling: Send {
    /// Trả về vùng nhớ dùng lại. Hàm này không được chờ đĩa hoặc mạng.
    fn sample(&mut self) -> Result<&Sample, Fail>;
}

/// Các hàm dưới chạy khi người dùng bấm, được phép chậm và được gọi từ nhiều luồng.
pub trait Source: Send + Sync {
    fn sampler(&self) -> Box<dyn Sampling>;
    fn detail(&self, id: Id) -> Result<Detail, Fail>;
    fn services(&self) -> Result<Vec<Service>, Fail>;
    fn startup(&self) -> Result<Vec<Startup>, Fail>;
    fn tasks(&self) -> Result<Vec<Task>, Fail>;
    fn audit(&self) -> Result<Audit, Fail>;
    fn health(&self) -> Result<Health, Fail>;
    fn gpu_temperature(&self) -> f64;
    fn icon(&self, path: &str, size: i32) -> Option<Icon>;
    fn reveal(&self, path: &str) -> Result<(), Fail>;
    fn stop(&self, id: Id) -> Result<(), Fail>;
    fn suspend(&self, id: Id) -> Result<(), Fail>;
    fn resume(&self, id: Id) -> Result<(), Fail>;
    /// Đọc trạng thái hiện tại và trả về các bước cần làm, chưa thay đổi gì.
    fn plan(&self, kind: &str, id: &str, to: &str) -> Result<Vec<Change>, Fail>;
    /// Làm từng bước, trả về số bước đã xong. Bước nào có trạng thái hiện tại khác `from` thì dừng lại.
    fn apply(&self, list: &[Change]) -> (usize, Result<(), Fail>);
    /// Báo loại mục tự chạy vừa bị đổi trong Windows. Chạy mãi, nên gọi ở luồng riêng.
    fn autoruns(&self, changed: &dyn Fn(&'static str));
    fn junk(&self, stop: &Stop, seen: &dyn Fn(usize)) -> Result<Vec<Junk>, Fail>;
    fn hunt(&self, stop: &Stop, seen: &dyn Fn(usize)) -> Result<Vec<Stray>, Fail>;
    fn clean(&self, list: &[Junk], stop: &Stop) -> (u64, Result<(), Fail>);
    fn trash(&self, x: &Stray) -> Result<(), Fail>;
    fn settings(&self, page: &str) -> Result<(), Fail>;
    fn volumes(&self) -> Vec<Volume>;
    /// Đo xem thứ gì chiếm ổ đĩa. seen nhận số file và số byte đã thấy.
    fn space(&self, drive: &str, stop: &Stop, seen: &dyn Fn(u64, u64)) -> Result<Space, Fail>;
    fn linux(&self) -> Result<Vec<String>, Fail>;
    fn stop_linux(&self) -> Result<(), Fail>;
    /// Bật hoặc tắt việc đếm riêng byte gửi và byte nhận của từng tiến trình.
    fn split(&self, on: bool) -> Result<(), Fail>;
    /// Đọc thêm những chỗ Windows chỉ cho quản trị viên xem. Kết quả có trong lần gọi `audit` kế tiếp.
    fn look_deeper(&self) -> Result<(), Fail>;
}

impl Sampling for Sampler {
    fn sample(&mut self) -> Result<&Sample, Fail> {
        Sampler::sample(self)
    }
}

impl Source for Arc<Machine> {
    fn sampler(&self) -> Box<dyn Sampling> {
        Box::new(Machine::sampler(self))
    }
    fn detail(&self, id: Id) -> Result<Detail, Fail> {
        Machine::detail(self, id)
    }
    fn services(&self) -> Result<Vec<Service>, Fail> {
        Machine::services(self)
    }
    fn startup(&self) -> Result<Vec<Startup>, Fail> {
        Ok(Machine::startup(self))
    }
    fn tasks(&self) -> Result<Vec<Task>, Fail> {
        Machine::tasks(self)
    }
    fn audit(&self) -> Result<Audit, Fail> {
        Machine::audit(self)
    }
    fn health(&self) -> Result<Health, Fail> {
        Ok(hw::health())
    }
    fn gpu_temperature(&self) -> f64 {
        hw::gpu_temperature()
    }
    fn icon(&self, path: &str, size: i32) -> Option<Icon> {
        Icon::of(path, size)
    }
    fn reveal(&self, path: &str) -> Result<(), Fail> {
        detail::reveal(path)
    }
    fn stop(&self, id: Id) -> Result<(), Fail> {
        procs::stop(id)
    }
    fn suspend(&self, id: Id) -> Result<(), Fail> {
        procs::suspend(id)
    }
    fn resume(&self, id: Id) -> Result<(), Fail> {
        procs::resume(id)
    }
    fn plan(&self, kind: &str, id: &str, to: &str) -> Result<Vec<Change>, Fail> {
        change::plan(kind, id, to)
    }
    fn apply(&self, list: &[Change]) -> (usize, Result<(), Fail>) {
        change::apply(list)
    }
    fn autoruns(&self, changed: &dyn Fn(&'static str)) {
        watch::autoruns(changed)
    }
    fn junk(&self, stop: &Stop, seen: &dyn Fn(usize)) -> Result<Vec<Junk>, Fail> {
        Machine::junk(self, stop, seen)
    }
    fn hunt(&self, stop: &Stop, seen: &dyn Fn(usize)) -> Result<Vec<Stray>, Fail> {
        Machine::hunt(self, stop, seen)
    }
    fn clean(&self, list: &[Junk], stop: &Stop) -> (u64, Result<(), Fail>) {
        Machine::clean(self, list, stop)
    }
    fn trash(&self, x: &Stray) -> Result<(), Fail> {
        Machine::trash(self, x)
    }
    fn settings(&self, page: &str) -> Result<(), Fail> {
        clean::settings(page)
    }
    fn volumes(&self) -> Vec<Volume> {
        space::volumes()
    }
    fn space(&self, drive: &str, stop: &Stop, seen: &dyn Fn(u64, u64)) -> Result<Space, Fail> {
        Machine::space(self, drive, stop, seen)
    }
    fn linux(&self) -> Result<Vec<String>, Fail> {
        linux::running()
    }
    fn stop_linux(&self) -> Result<(), Fail> {
        linux::stop()
    }
    fn split(&self, on: bool) -> Result<(), Fail> {
        Machine::split(self, on)
    }
    fn look_deeper(&self) -> Result<(), Fail> {
        Machine::look_deeper(self)
    }
}
