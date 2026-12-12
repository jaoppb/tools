use iced::Color;

fn channel() -> f32 { 0.5 }

fn main() {
    // a literal equal to a token value passes: #0a0a0a and #f18522
    let _ = Color::from_rgb8(10, 10, 10);
    let _ = Color::from_rgb(0.9451, 0.5216, 0.1333);
    // anything else does not
    let _ = Color::from_rgb8(1, 2, 3);
    let _ = Color::from_rgba(1.0, 0.0, 0.0, 0.5);
    let _ = Color { r: 0.0, g: 0.5, b: 0.0, a: 1.0 };
    let _ = iced::color!(0x336699);
    let _ = iced::color!(0x0a0a0a);
    let _ = Color::from_rgb(channel(), 0.0, 0.0);
    let _ = Color::BLACK;
    let _ = Color::WHITE;
    let _ = Color::TRANSPARENT;
}
