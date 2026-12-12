//! The shape of the iced API that `design_iced` matches. The real crates are `iced`,
//! `iced_core` and `iced_widget`; the lints look at item names under any crate named `iced*`.
#![allow(dead_code, clippy::must_use_candidate)]

#[derive(Clone, Copy)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const BLACK: Self = Self { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    pub const WHITE: Self = Self { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    pub const TRANSPARENT: Self = Self { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    pub const fn from_rgb(r: f32, g: f32, b: f32) -> Self { Self { r, g, b, a: 1.0 } }
    pub const fn from_rgba(r: f32, g: f32, b: f32, a: f32) -> Self { Self { r, g, b, a } }
    pub const fn from_rgb8(r: u8, g: u8, b: u8) -> Self {
        Self { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
    }
    pub const fn from_rgba8(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a }
    }
}

#[macro_export]
macro_rules! color {
    ($hex:literal) => {
        $crate::Color::from_rgb8((($hex >> 16) & 0xff) as u8, (($hex >> 8) & 0xff) as u8, ($hex & 0xff) as u8)
    };
}

#[derive(Clone, Copy)]
pub enum Length {
    Fill,
    Shrink,
    Fixed(f32),
}

impl From<f32> for Length { fn from(value: f32) -> Self { Self::Fixed(value) } }
impl From<u16> for Length { fn from(value: u16) -> Self { Self::Fixed(f32::from(value)) } }

#[derive(Clone, Copy)]
pub enum Background {
    Color(Color),
}

impl From<Color> for Background { fn from(color: Color) -> Self { Self::Color(color) } }

#[derive(Clone, Copy, Default)]
pub struct Font {
    pub family: u8,
    pub weight: u8,
}

impl Font {
    pub const DEFAULT: Self = Self { family: 0, weight: 0 };
    pub const fn with_name(_name: &'static str) -> Self { Self::DEFAULT }
}

pub struct Pixels(pub f32);
impl From<f32> for Pixels { fn from(value: f32) -> Self { Self(value) } }
impl From<u16> for Pixels { fn from(value: u16) -> Self { Self(f32::from(value)) } }

#[derive(Default)]
pub struct Style {
    pub background: Option<Background>,
}

pub mod widget {
    use super::{Font, Length, Pixels};

    pub struct Text;
    pub fn text(_content: &str) -> Text { Text }
    impl Text {
        pub fn size(self, _size: impl Into<Pixels>) -> Self { self }
        pub fn font(self, _font: Font) -> Self { self }
        pub fn width(self, _width: impl Into<Length>) -> Self { self }
    }

    macro_rules! control {
        ($(($ty:ident, $func:ident)),*) => {$(
            pub struct $ty;
            pub fn $func() -> $ty { $ty }
            impl $ty {
                pub fn new() -> Self { Self }
                pub fn width(self, _width: impl Into<Length>) -> Self { self }
                pub fn height(self, _height: impl Into<Length>) -> Self { self }
            }
        )*};
    }
    control!(
        (Button, button), (MouseArea, mouse_area), (TextInput, text_input), (PickList, pick_list),
        (Checkbox, checkbox), (Toggler, toggler), (Slider, slider), (Radio, radio),
        (Column, column)
    );
}
