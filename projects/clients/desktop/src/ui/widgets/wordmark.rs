//! The app's name as it is drawn wherever it stands as a name: "Dusk" in the colours of a
//! sunset, amber through rose into iris, with "code" quiet beside it.
//!
//! The window paints a run of text in one colour, so the sunset is a colour to a letter,
//! taken along the gradient; the browser, which can, paints the same gradient across the
//! word. The size is the caller's: set it on what holds the name.

use gpui_kit::{component::ActiveTheme, *};

const NAME: &str = "Dusk";

pub fn wordmark(cx: &App) -> Div {
    let colors = crate::ui::theme::sunset(NAME.len(), cx);
    let mut name = div().flex().flex_row().font_weight(FontWeight::BOLD);
    for (letter, color) in NAME.chars().zip(colors) {
        name = name.child(div().text_color(color).child(letter.to_string()));
    }
    name.child(
        div()
            .font_weight(FontWeight::NORMAL)
            .text_color(cx.theme().foreground.opacity(0.72))
            .child("code"),
    )
}

/// The same sunset at two scales. The arc ends at the horizon, with two
/// horizontal reflections below it.
pub fn horizon(width: f32, cx: &App) -> Div {
    let gold = cx.theme().primary;
    let iris = crate::ui::theme::identity(cx);
    let rose = gold.blend(iris.opacity(0.52));
    let unit = width / 24.;
    let stripe = |w: f32, color: Hsla| {
        div()
            .w(px(unit * w))
            .h(px(unit * 2.))
            .rounded_full()
            .bg(color)
    };
    div()
        .flex_none()
        .w(px(width))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(unit * 1.5))
        .child(
            div()
                .w(px(22. * unit))
                .h(px(11. * unit))
                // Clip a circle at the equator. GPUI caps a rounded rectangle's
                // radius at half its height, which would flatten the arc.
                .overflow_hidden()
                .child(
                    div()
                        .size(px(22. * unit))
                        .rounded_full()
                        .bg(linear_gradient(
                            180.,
                            linear_color_stop(gold, 0.),
                            linear_color_stop(rose, 0.5),
                        )),
                ),
        )
        .child(stripe(24., rose))
        .child(stripe(15., iris))
}
