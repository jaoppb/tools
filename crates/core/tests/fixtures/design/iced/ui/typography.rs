// The typography layer defines the fonts and sizes: literals pass here.
use iced::Font;
use iced::widget::text;

fn main() {
    let _ = Font::with_name("Inter");
    let _ = text("a").size(30);
}
