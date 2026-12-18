//! The page of a chat not started yet: a line in a warm serif, as on a cafe's board, that
//! changes with the time of day, and under it where the first message will go.

use crate::ui::Reported;
use chrono::Timelike;
use gpui_kit::{component::ActiveTheme, *};

use crate::{ui::Type, workspace::Workspace};

/// Warm serif faces, the first one installed is used; the interface font otherwise.
const FACES: &[&str] = &[
    "Fraunces",
    "Playfair Display",
    "Cormorant Garamond",
    "Iowan Old Style",
    "Palatino",
    "Baskerville",
    "Georgia",
    "DejaVu Serif",
    "Liberation Serif",
];

const MORNING: &[&str] = &[
    "Fresh page, fresh coffee.\nWhat are we making?",
    "Good morning.\nWhat matters most today?",
    "The day is still quiet.\nA good time for a hard problem.",
    "Morning. Tell me the idea\nbefore it gets away.",
];
const DAY: &[&str] = &[
    "What shall we build today?",
    "Got an idea worth a second cup?",
    "Pull up a chair. What's on your mind?",
    "Small step or big leap, I'm in.",
    "Let's turn that thought\ninto something that runs.",
];
const EVENING: &[&str] = &[
    "Dusk is a good hour for a new idea.",
    "The light is going soft.\nWhat are we finishing?",
    "One more good thing before the day ends?",
    "Evening. Let's make\ntomorrow's work easier.",
];
const NIGHT: &[&str] = &[
    "Still up? Let's make it count.",
    "The quiet hours.\nNobody will interrupt us now.",
    "Night shift. I'll keep the lamp on.",
];

/// The line for this hour; it holds for the hour and differs from day to day.
fn line(now: chrono::DateTime<chrono::Local>) -> &'static str {
    let lines = match now.hour() {
        5..=10 => MORNING,
        11..=16 => DAY,
        17..=21 => EVENING,
        _ => NIGHT,
    };
    let turn = now.timestamp() / 3600;
    lines[turn.rem_euclid(lines.len() as i64) as usize]
}

pub(super) fn render(ws: &Workspace, cx: &mut Context<Workspace>) -> Div {
    let hint = if ws.temporary_next {
        "A temporary chat: kept in memory only, gone when the app closes.".to_owned()
    } else if ws.projects.is_empty() {
        "A project is a folder the agents work in. Add one to start.".to_owned()
    } else if let Some(project) = ws.selected_project() {
        format!("Write a message to start a chat in {}.", project.name)
    } else {
        "Write a message to start a chat, or pick one on the left.".to_owned()
    };
    let add_project = (ws.projects.is_empty() && !ws.temporary_next).then(|| {
        crate::ui::action("welcome-add-project", "Add a project").on_press(
            "welcome.add_project",
            cx.listener(|ws, _, window, cx| ws.open_form(None, window, cx)),
        )
    });
    let theme = cx.theme();
    let face = FACES
        .iter()
        .find(|face| ws.fonts.iter().any(|family| family == *face));
    let mut greeting = div()
        .max_w(px(620.))
        .text_center()
        .text_size(rems(2.1))
        .line_height(relative(1.25))
        .italic()
        .text_color(theme.foreground.opacity(0.92))
        .child(line(chrono::Local::now()));
    if let Some(face) = face {
        greeting = greeting.font_family(*face);
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_4()
        .px_8()
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .items_center()
                .children(crate::ui::theme::prefs(cx).sky.then(|| dusk(cx)))
                .child(greeting),
        )
        .child(
            div()
                .small()
                .text_center()
                .text_color(theme.muted_foreground)
                .child(hint),
        )
        // With no project yet there is one thing to do, and it is offered here.
        .children(add_project)
}

/// Keep the decoration outside the text flow, so neither the greeting nor
/// its controls move when the sky is switched off.
fn dusk(cx: &App) -> Div {
    let warm = cx.theme().primary;
    let iris = crate::ui::theme::identity(cx);
    let mut sky = div()
        .absolute()
        .bottom_full()
        .mb_6()
        .w(px(232.))
        .h(px(76.))
        .flex()
        .items_end()
        .justify_center();
    for (x, y, radius) in [
        (12., 43., 1.),
        (44., 22., 2.),
        (73., 36., 1.),
        (144., 9., 1.),
        (177., 30., 2.5),
        (204., 44., 1.),
    ] {
        let color = warm.blend(iris.opacity(x / 232.)).opacity(0.8);
        sky = sky.child(
            div()
                .absolute()
                .top(px(y))
                .left(px(x))
                .flex()
                .items_center()
                .justify_center()
                .size(px(radius * 4.))
                .child(div().absolute().w_full().h(px(1.)).bg(color))
                .child(div().w(px(1.)).h_full().bg(color)),
        );
    }
    for (x, angle) in [(0., 90.), (144., 270.)] {
        sky = sky.child(
            div()
                .absolute()
                .bottom(px(15.))
                .left(px(x))
                .w(px(88.))
                .h(px(1.))
                .bg(linear_gradient(
                    angle,
                    linear_color_stop(iris.opacity(0.), 0.),
                    linear_color_stop(warm.opacity(0.52), 1.),
                )),
        );
    }
    sky.child(crate::ui::widgets::wordmark::horizon(56., cx))
}
