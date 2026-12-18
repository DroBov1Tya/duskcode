//! Files and pictures dragged in from the file manager, taken by where they are let go.
//! The toolkit's own drop (`on_drop`, `drag_over`) asks whether its element is hovered,
//! and two things answer no where a person drops: a part drawn over the element that keeps
//! the pointer from what is under it (the message box does), and a window whose last input
//! was a key (the hover goes away while typing, and a drag from another app moves no mouse
//! here to bring it back). So this follows the drag by its position over the element's
//! bounds instead.

use std::path::PathBuf;

use gpui_kit::*;

/// What the drag carries while it is over the element, and where the element stands.
type Over = Option<(Vec<PathBuf>, Bounds<Pixels>)>;

pub trait TakesFiles: InteractiveElement + ParentElement + Styled + Sized {
    /// Files let go anywhere over this element go to `on_drop`, in the order they came;
    /// while they are over it, `highlight` styles it.
    fn takes_files(
        self,
        id: impl Into<ElementId>,
        highlight: impl FnOnce(Self) -> Self,
        window: &mut Window,
        cx: &mut App,
        on_drop: impl Fn(Vec<PathBuf>, &mut Window, &mut App) + 'static,
    ) -> Self {
        let over = window.use_keyed_state(id.into(), cx, |_, _| Over::None);
        let shown = over.read(cx).is_some();
        let follow = over.clone();
        let element = self.on_drag_move(move |event: &DragMoveEvent<ExternalPaths>, _, cx| {
            let inside = event.bounds.contains(&event.event.position);
            let now = inside.then(|| (event.drag(cx).paths().to_vec(), event.bounds));
            follow.update(cx, |over, cx| {
                if over.is_some() != now.is_some() {
                    cx.notify();
                }
                *over = now;
            });
        });
        let element = if shown { highlight(element) } else { element };
        element.child(
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    let on_drop = std::rc::Rc::new(on_drop);
                    let up = over.clone();
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let Some((paths, bounds)) = up.update(cx, |over, _| over.take()) else {
                            return;
                        };
                        up.update(cx, |_, cx| cx.notify());
                        if bounds.contains(&event.position) && cx.stop_active_drag(window) {
                            on_drop(paths, window, cx);
                            cx.stop_propagation();
                        }
                    });
                    let gone = over.clone();
                    window.on_mouse_event(move |event: &FileDropEvent, _, _, cx| {
                        if matches!(event, FileDropEvent::Exited | FileDropEvent::Ended)
                            && gone.read(cx).is_some()
                        {
                            gone.update(cx, |over, cx| {
                                *over = None;
                                cx.notify();
                            });
                        }
                    });
                },
            )
            .absolute(),
        )
    }
}

impl<E: InteractiveElement + ParentElement + Styled + Sized> TakesFiles for E {}

#[cfg(all(test, feature = "screenshot"))]
mod tests {
    use std::{cell::RefCell, path::PathBuf, rc::Rc};

    use gpui_kit::{
        ExternalPaths, FileDropEvent, InteractiveElement, IntoElement, ParentElement, Point,
        Render, Styled, VisualTestContext, Window, div, point, px,
    };

    use super::TakesFiles;

    type Dropped = Rc<RefCell<Vec<PathBuf>>>;

    /// A page like the chat: the transcript above, and a box below that keeps the pointer
    /// from what is under it.
    struct Page {
        ours: bool,
        dropped: Dropped,
    }

    impl Render for Page {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui_kit::Context<Self>,
        ) -> impl IntoElement {
            let page = div()
                .id("page")
                .w_full()
                .h(px(140.))
                .flex()
                .flex_col()
                .child(div().h(px(100.)))
                .child(div().h(px(40.)).block_mouse_except_scroll());
            let dropped = self.dropped.clone();
            if self.ours {
                page.takes_files(
                    "drop",
                    |page| page,
                    window,
                    cx,
                    move |paths, _, _| dropped.borrow_mut().extend(paths),
                )
            } else {
                page.on_drop(move |paths: &ExternalPaths, _, _| {
                    dropped.borrow_mut().extend(paths.paths().iter().cloned())
                })
            }
        }
    }

    fn drop_at(
        ours: bool,
        typed: bool,
        at: Point<gpui_kit::Pixels>,
        cx: &mut gpui_pre::TestAppContext,
    ) -> Vec<PathBuf> {
        let dropped = Dropped::default();
        let page = {
            let dropped = dropped.clone();
            move |_: &mut Window, _: &mut gpui_kit::Context<Page>| Page { ours, dropped }
        };
        let (_, cx): (_, &mut VisualTestContext) = cx.add_window_view(page);
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
        if typed {
            cx.simulate_keystrokes("a");
        }
        let paths = ExternalPaths(
            [
                PathBuf::from("/Users/me/Pictures/Ein Bild – Sommer.png"),
                PathBuf::from("/Users/me/notes.txt"),
            ]
            .into_iter()
            .collect(),
        );
        for event in [
            FileDropEvent::Entered {
                position: at,
                paths,
            },
            FileDropEvent::Pending { position: at },
            FileDropEvent::Submit { position: at },
            FileDropEvent::Exited,
        ] {
            cx.simulate_event(event);
            cx.update(|window, cx| {
                let _ = window.draw(cx);
            });
        }
        dropped.take()
    }

    #[gpui_pre::test]
    fn files_dropped_over_the_box_or_after_typing_are_taken(cx: &mut gpui_pre::TestAppContext) {
        let over_box = point(px(20.), px(120.));
        let over_text = point(px(20.), px(50.));
        let both = vec![
            PathBuf::from("/Users/me/Pictures/Ein Bild – Sommer.png"),
            PathBuf::from("/Users/me/notes.txt"),
        ];
        for (typed, at) in [(false, over_text), (false, over_box), (true, over_text)] {
            assert_eq!(
                drop_at(true, typed, at, cx),
                both,
                "typed {typed}, at {at:?}"
            );
        }
        // Outside the element nothing is taken.
        assert!(drop_at(true, false, point(px(20.), px(400.)), cx).is_empty());
        // The toolkit's own drop misses both cases: the box covers its element, and a key
        // takes the hover away.
        assert_eq!(drop_at(false, false, over_text, cx), both);
        assert!(drop_at(false, false, over_box, cx).is_empty());
        assert!(drop_at(false, true, over_text, cx).is_empty());
    }
}
