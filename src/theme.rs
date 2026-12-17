use crate::hover::Fade;
use std::time::{Duration, Instant};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const KEY: &str = r"Software\barrox\Appearance";
const TRANSITION: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

impl Mode {
    pub fn load() -> Self {
        match RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(KEY)
            .and_then(|k| k.get_value::<u32, _>("LightTheme"))
        {
            Ok(1) => Self::Light,
            _ => Self::Dark,
        }
    }

    pub fn save(self) -> std::io::Result<()> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(KEY)?;
        key.set_value("LightTheme", &u32::from(self == Self::Light))
    }

    pub fn position(self) -> f32 {
        if self == Self::Dark {
            1.
        } else {
            0.
        }
    }
}

pub struct Theme {
    pub mode: Mode,
    fade: Fade,
}

impl Theme {
    pub fn new(mode: Mode) -> Self {
        let t = mode.position();
        Self {
            mode,
            fade: Fade::new(t, t, Instant::now(), Duration::ZERO),
        }
    }

    pub fn select(&mut self, mode: Mode, now: Instant) {
        if mode == self.mode {
            return;
        }
        let from = self.fade.value(now);
        let to = mode.position();
        self.mode = mode;
        self.fade = Fade::new(
            from,
            to,
            now,
            TRANSITION.mul_f64(f64::from((to - from).abs())),
        );
    }

    pub fn running(&self, now: Instant) -> bool {
        self.fade.running(now)
    }

    pub fn position(&self, now: Instant) -> f32 {
        self.fade.value(now)
    }
}

// One progress sample drives the thumb and all colors in the same frame.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    if t <= 0. {
        return a;
    }
    if t >= 1. {
        return b;
    }
    let channel = |shift: u32| {
        let x = ((a >> shift) & 255) as f32;
        let y = ((b >> shift) & 255) as f32;
        ((x + (y - x) * t).round() as u32) << shift
    };
    channel(24) | channel(16) | channel(8) | channel(0)
}

pub struct Palette {
    pub bg: u32,
    pub card: u32,
    pub text: u32,
    pub muted: u32,
    pub body: u32,
    pub accent: [u32; 2],
    pub tint: [u32; 2],
    pub primary: [u32; 2],
    pub ink: u32,
    pub button: u32,
    pub inactive: u32,
    pub disabled: u32,
    pub track: u32,
    pub thumb: u32,
    pub warning: u32,
    pub warning_bg: u32,
    pub cancel: u32,
    pub danger: u32,
    pub secondary: u32,
    pub hover_rgb: u32,
}

impl Palette {
    pub fn at(t: f32) -> Self {
        let color = |light, dark| mix(light, dark, t);
        Self {
            bg: color(0xffeff2f6, 0xff111315),
            card: color(0xffffffff, 0xff1c1f23),
            text: color(0xff182333, 0xfff3f5f7),
            muted: color(0xff526176, 0xffa4acb5),
            body: color(0xff38485c, 0xffc4cbd3),
            accent: [color(0xff075eab, 0xff6db7ff), color(0xff096941, 0xff60dc94)],
            tint: [color(0xffdeeeff, 0xff1f3852), color(0xffd9f5e6, 0xff1c3c2c)],
            primary: [color(0xff80bfff, 0xff6db7ff), color(0xff72dfa5, 0xff60dc94)],
            ink: 0xff0e1c2a,
            button: color(0xffeaf0f6, 0xff2b2e34),
            inactive: color(0xffedf0f4, 0xff292c31),
            disabled: color(0xff667489, 0xff747c85),
            track: color(0xffaab5c3, 0xff535961),
            thumb: color(0xffffffff, 0xfff3f5f7),
            warning: color(0xffac2d32, 0xffffaaa4),
            warning_bg: color(0xffffe8e7, 0xff432b30),
            cancel: color(0xffffc3bb, 0xffffb4ab),
            danger: color(0xffffb2ab, 0xffffaaa4),
            secondary: color(0xffe8edf4, 0xff31353b),
            hover_rgb: color(0x00183252, 0x00ffffff),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_immediately_and_reverses_without_jumping() {
        for (first, other) in [(Mode::Dark, Mode::Light), (Mode::Light, Mode::Dark)] {
            let mut theme = Theme::new(first);
            let start = Instant::now();
            assert_eq!(theme.position(start), first.position());
            assert!(!theme.running(start));
            theme.select(other, start);
            let mid = start + TRANSITION / 2;
            assert_eq!(theme.position(mid), 0.5);
            theme.select(first, mid);
            assert_eq!(theme.position(mid), 0.5);
            theme.select(first, mid + TRANSITION / 4);
            assert_eq!(theme.position(start + TRANSITION), first.position());
            assert!(!theme.running(start + TRANSITION));
        }
    }

    #[test]
    fn palette_interpolates_channels_without_changing_alpha() {
        assert_eq!(Palette::at(1.).bg, 0xff111315);
        assert_eq!(Palette::at(0.).card, 0xffffffff);
        assert_eq!(mix(0xff002040, 0xff604020, 0.5), 0xff303030);
        for step in 0..=100 {
            let colors = Palette::at(step as f32 / 100.);
            assert_eq!(colors.hover_rgb >> 24, 0);
            assert_eq!(colors.bg >> 24, 255);
        }
    }
}
