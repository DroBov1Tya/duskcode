//! The caret at the box's edge: Down on the last row goes to the end of the text, Up on the
//! first row to its start, as in a macOS text field.

use gpui_kit::{component::input::TextareaState, *};

/// Whether the caret and the text's far end (`edge`) are drawn on one row. Either being
/// unknown (not laid out yet) leaves the box's own key alone.
fn same_row(caret: Option<Bounds<Pixels>>, edge: Option<Bounds<Pixels>>) -> bool {
    matches!((caret, edge), (Some(c), Some(e)) if c.origin.y == e.origin.y)
}

/// Moves a lone caret on the box's last row (`down`) or first row to the end or start of the
/// text. Returns whether it moved, so the key is spent; otherwise the box takes it as usual.
pub fn to_edge(composer: &Entity<TextareaState>, down: bool, cx: &mut App) -> bool {
    composer.update(cx, |state, cx| {
        let range = state.selected_range();
        let len = state.value().len();
        let target = if down { len } else { 0 };
        if !range.is_empty() || range.start == target {
            return false;
        }
        let at = range.start;
        if !same_row(
            state.range_to_bounds(&(at..at)),
            state.range_to_bounds(&(target..target)),
        ) {
            return false;
        }
        state.set_selected_range(target..target, cx);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::same_row;
    use gpui_kit::{Bounds, point, px, size};

    fn row(y: f32) -> Option<Bounds<gpui_kit::Pixels>> {
        Some(Bounds::new(point(px(4.), px(y)), size(px(0.), px(20.))))
    }

    #[test]
    fn the_caret_goes_to_the_edge_only_from_the_edge_row() {
        // Last row: the caret and the end share a row.
        assert!(same_row(row(40.), row(40.)));
        // A row above: Down keeps its own meaning and moves a row.
        assert!(!same_row(row(20.), row(40.)));
        // Not laid out yet: leave the key to the box.
        assert!(!same_row(None, row(40.)));
        assert!(!same_row(row(40.), None));
    }
}
