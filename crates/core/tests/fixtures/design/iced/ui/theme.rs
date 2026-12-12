// The theme layer defines the colors: raw colors, pure surfaces and computed colors pass here.
use iced::{Background, Color, Style};

fn main() {
    let _ = Color::from_rgb8(1, 2, 3);
    let _ = iced::color!(0x123456);
    let _ = Style { background: Some(Background::Color(Color::BLACK)) };
}
