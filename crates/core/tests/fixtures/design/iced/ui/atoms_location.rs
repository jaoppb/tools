use iced::widget::{button, checkbox, column, text_input, Button};

fn button_like() {}

fn main() {
    let _ = button();
    let _ = text_input();
    let _ = checkbox();
    let _ = Button::new();
    // layout is not interactive; a local function named like a widget is not iced's
    let _ = column();
    button_like();
}
