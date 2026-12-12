use iced::{Background, Color, Style};

fn main() {
    let _ = Style { background: Some(Background::Color(Color::WHITE)) };
    let _ = Style { background: Some(Color::from_rgb8(0, 0, 0).into()) };
    let _ = Background::from(Color::BLACK);
    // an off-white surface is not pure
    let _ = Style { background: Some(Background::Color(Color::from_rgb8(10, 10, 10))) };
}
