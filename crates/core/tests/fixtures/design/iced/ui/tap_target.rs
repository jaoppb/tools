use iced::Length;
use iced::widget::{column, button, mouse_area};

fn main() {
    let _ = button().width(40.0).height(44.0);
    let _ = button().height(Length::Fixed(30.0));
    let _ = mouse_area().width(20.0);
    // at the minimum, fill, and other widgets pass
    let _ = button().width(44.0);
    let _ = button().width(Length::Fill);
    let _ = column().width(10.0);
}
