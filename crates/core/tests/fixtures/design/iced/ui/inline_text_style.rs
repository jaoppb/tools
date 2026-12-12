use iced::Font;
use iced::widget::text;

mod local {
    pub struct Text;
    impl Text { pub fn size(self, _size: u16) -> Self { self } }
}

fn main() {
    let _ = text("a").size(20);
    let _ = text("a").font(Font { family: 1, weight: 7 });
    let _ = text("a").font(Font::with_name("Inter"));
    let _ = text("a").font(Font::DEFAULT);
    // not iced: a local type with a `size` method is not a text size
    let _ = local::Text.size(20);
}
