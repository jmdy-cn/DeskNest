use gpui_kit::*;
use std::sync::Arc;

pub struct Brand(pub Arc<RenderImage>);
impl Global for Brand {}
pub fn init(cx: &mut App) {
    let data = include_bytes!(concat!(env!("OUT_DIR"), "/brand.bgra"));
    let pixels = image::RgbaImage::from_raw(128, 128, data.to_vec()).unwrap();
    cx.set_global(Brand(Arc::new(RenderImage::new([image::Frame::new(
        pixels,
    )]))));
}
pub fn mark(size: f32, cx: &App) -> impl IntoElement {
    img(cx.global::<Brand>().0.clone())
        .size(px(size))
        .flex_shrink_0()
}

// First two controls lie on the straight edge, making curvature zero at
// the join. Mirroring across the diagonal preserves curvature at the midpoint.
pub fn surface(color: Rgba, extent: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let x = bounds.left();
            let y = bounds.top();
            let width = bounds.size.width;
            let height = bounds.size.height;
            let r = px(extent).min(width * 0.5).min(height * 0.5);
            if r <= px(0.) {
                return;
            }
            let mut path = PathBuilder::fill();
            path.move_to(point(x + r, y));
            for corner in 0..4 {
                let p = |u: f32, v: f32| match corner {
                    0 => point(x + width - r + r * u, y + r * v),
                    1 => point(x + width - r * v, y + height - r + r * u),
                    2 => point(x + r - r * u, y + height - r * v),
                    _ => point(x + r * v, y + r - r * u),
                };
                path.line_to(p(0., 0.));
                path.cubic_bezier_to(p(0.80, 0.20), p(0.33, 0.), p(0.60, 0.));
                path.cubic_bezier_to(p(1., 1.), p(1., 0.40), p(1., 0.67));
            }
            path.close();
            if let Ok(path) = path.build() {
                w.paint_path(path, color)
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}
