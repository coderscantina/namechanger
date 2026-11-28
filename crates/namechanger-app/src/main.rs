//! The NameChanger window.

use gpui::{
    App, AppContext, Bounds, Context, Window, WindowBounds, WindowOptions, div, prelude::*, px,
    size,
};
use namechanger_core::product;

struct Empty;

impl Render for Empty {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        gpui_component::init(cx);
        let bounds = Bounds::centered(None, size(px(960.), px(640.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some(product::NAME.into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        if let Err(error) = cx.open_window(options, |window, cx| {
            let view = cx.new(|_| Empty);
            cx.new(|cx| gpui_component::Root::new(view, window, cx))
        }) {
            eprintln!("cannot open the window: {error}");
            cx.quit();
        }
        cx.activate(true);
    });
}
