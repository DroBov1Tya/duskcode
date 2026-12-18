//! Continuous corners for the two large surfaces in the chat. GPUI still
//! owns their layout, hit testing and soft shadows.
use gpui_kit::*;

#[derive(Clone, Copy)]
pub enum Shape {
    Message,
    Composer { joined: bool },
    Panel,
}

impl Shape {
    // Length of the curve along each edge, clockwise from the top left.
    fn corners(self) -> [f32; 4] {
        match self {
            Self::Message => [21., 21., 10., 21.],
            Self::Composer { joined: false } => [28.; 4],
            Self::Composer { joined: true } => [0., 0., 28., 28.],
            Self::Panel => [28., 28., 0., 0.],
        }
    }

    /// The host reserves a transparent 1px border. Draw two filled paths
    /// instead of tessellating a stroke along the whole perimeter.
    pub fn surface(self, fill: impl Into<Background>, edge: Hsla) -> impl IntoElement {
        let fill = fill.into();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
                    return;
                }
                let corners = self.corners();
                let outer = bounds.dilate(px(1.));
                let mut inner = bounds;
                if matches!(self, Self::Panel) {
                    inner.size.height += px(1.);
                }
                window.paint_path(outline(outer, corners), edge);
                window.paint_path(outline(inner, corners.map(|r| (r - 1.).max(0.))), fill);
            },
        )
        .absolute()
        .inset_0()
    }
}

// Two mirrored cubic Beziers per corner. Three collinear points at each
// straight join give zero curvature there. At the diagonal the halves have
// the same tangent and, by reflection, equal signed curvature (G2).
fn outline(bounds: Bounds<Pixels>, corners: [f32; 4]) -> Path {
    let mut path = PathBuilder::fill();
    let limit = bounds.size.width.min(bounds.size.height) / 2.;
    let [tl, tr, br, bl] = corners.map(|r| px(r).min(limit));
    path.move_to(bounds.origin + point(tl, px(0.)));
    for (corner, r, dx, dy) in [
        (bounds.top_right(), tr, 1., 0.),
        (bounds.bottom_right(), br, 0., 1.),
        (bounds.bottom_left(), bl, -1., 0.),
        (bounds.origin, tl, 0., -1.),
    ] {
        let at = |u: f32, v: f32| corner + point(r * (dx * u - dy * v), r * (dy * u + dx * v));
        path.line_to(at(-1., 0.));
        if r > px(0.) {
            path.cubic_bezier_to(at(-0.2, 0.2), at(-0.66, 0.), at(-0.4, 0.));
            path.cubic_bezier_to(at(0., 1.), at(0., 0.4), at(0., 0.66));
        }
    }
    path.close();
    path.build()
        .expect("closed contour of straight and cubic segments")
}
