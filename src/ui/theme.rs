//! Màu của giao diện. Mỗi nền một bộ màu riêng đã chỉnh tay, không phải đảo sáng tối tự động.

use super::d2d::{Color, rgb};
use crate::model::{By, Cat, Level};

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color,
    pub surface: Color,
    pub raised: Color,
    pub ink: Color,
    pub muted: Color,
    pub line: Color,
    pub veil: Color,
    pub hover: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub select: Color,
    pub heat: Color,
    pub warn: Color,
    pub warn_bg: Color,
    pub danger: Color,
    pub on: Color,
    pub blue: Color,
    pub slate: Color,
    pub violet: Color,
    pub magenta: Color,
    pub olive: Color,
    pub cpu: Color,
    pub mem: Color,
    pub disk: Color,
    pub net: Color,
}

pub const LIGHT: Palette = Palette {
    dark: false,
    bg: rgb(0xf3f3f3),
    surface: rgb(0xffffff),
    raised: rgb(0xffffff),
    ink: rgb(0x1b1b1b),
    muted: rgb(0x5d5d5d),
    line: rgb(0xe5e5e5),
    veil: [0.0, 0.0, 0.0, 0.05],
    hover: rgb(0xf0f0f0),
    accent: rgb(0x0b6b75),
    on_accent: rgb(0xffffff),
    select: rgb(0xd9eef0),
    heat: rgb(0x63bcc6),
    warn: rgb(0x8a4b00),
    warn_bg: rgb(0xfff4ce),
    danger: rgb(0xb3261e),
    on: rgb(0x0f7030),
    blue: rgb(0x0b5cad),
    slate: rgb(0x475a7d),
    violet: rgb(0x5b3fc4),
    magenta: rgb(0x9c1f68),
    olive: rgb(0x5c6400),
    cpu: rgb(0x257de0),
    mem: rgb(0x6a4ce2),
    disk: rgb(0x008a17),
    net: rgb(0xc2561a),
};

pub const DARK: Palette = Palette {
    dark: true,
    bg: rgb(0x202020),
    surface: rgb(0x272727),
    raised: rgb(0x2f2f2f),
    ink: rgb(0xf5f5f5),
    muted: rgb(0xb4b4b4),
    line: rgb(0x3a3a3a),
    veil: [1.0, 1.0, 1.0, 0.07],
    hover: rgb(0x323232),
    accent: rgb(0x6fd0d9),
    on_accent: rgb(0x05282c),
    select: rgb(0x1f4348),
    heat: rgb(0x1c828e),
    warn: rgb(0xffcf7a),
    warn_bg: rgb(0x433519),
    danger: rgb(0xff9e94),
    on: rgb(0x74d68d),
    blue: rgb(0x8ec5ff),
    slate: rgb(0xb4c4e4),
    violet: rgb(0xc0b1ff),
    magenta: rgb(0xff9fd0),
    olive: rgb(0xd0d870),
    cpu: rgb(0x338ced),
    mem: rgb(0x9887ef),
    disk: rgb(0x0aac23),
    net: rgb(0xe76624),
};

/// Màu của nhãn. Mỗi giá trị một màu cố định để lướt nhanh, còn chữ mới là thứ nói lên trạng thái.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tone {
    #[default]
    Off,
    On,
    Warn,
    Danger,
    Blue,
    Slate,
    Violet,
    Magenta,
    Olive,
    Teal,
}

impl Palette {
    pub fn tone(&self, t: Tone) -> Color {
        match t {
            Tone::Off => self.muted,
            Tone::On => self.on,
            Tone::Warn => self.warn,
            Tone::Danger => self.danger,
            Tone::Blue => self.blue,
            Tone::Slate => self.slate,
            Tone::Violet => self.violet,
            Tone::Magenta => self.magenta,
            Tone::Olive => self.olive,
            Tone::Teal => self.accent,
        }
    }
}

impl From<Cat> for Tone {
    fn from(c: Cat) -> Tone {
        match c {
            Cat::Pending => Tone::Off,
            Cat::Unknown => Tone::Warn,
            Cat::Core => Tone::Slate,
            Cat::Security => Tone::Violet,
            Cat::Remote => Tone::Magenta,
            Cat::Windows => Tone::Blue,
            Cat::Background => Tone::Olive,
            Cat::App => Tone::Teal,
        }
    }
}

impl From<By> for Tone {
    fn from(b: By) -> Tone {
        match b {
            By::You => Tone::Teal,
            By::Logon => Tone::Blue,
            By::Service => Tone::Violet,
            By::Task => Tone::Olive,
            By::Windows => Tone::Slate,
            By::Gone => Tone::Off,
        }
    }
}

impl From<Level> for Tone {
    fn from(l: Level) -> Tone {
        [Tone::Off, Tone::Warn, Tone::Danger][l as usize]
    }
}

/// Màu theo kiểu khởi động của dịch vụ.
pub fn of_start(start: &str) -> Tone {
    match start {
        "auto" => Tone::On,
        "delayed" => Tone::Blue,
        "trigger" => Tone::Violet,
        "manual" => Tone::Olive,
        _ => Tone::Off,
    }
}
