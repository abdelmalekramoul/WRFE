//! WRFE's own mark, for the places that show it inside a window.

use std::sync::Arc;

use gpui::RenderImage;

/// The small app mark SVG (used where a compact WRFE badge is needed, e.g. HyperSearch).
pub const SMALL_LOGO: &str = include_str!("../assets/wrfe-small.svg");

fn render_svg_image(svg: &str, height_px: u32) -> Option<Arc<RenderImage>> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let size = tree.size();
    let scale = height_px.max(1) as f32 / size.height();
    let width = (size.width() * scale).ceil() as u32;
    let mut pix = tiny_skia::Pixmap::new(width.max(1), height_px.max(1))?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pix.as_mut());
    let mut data = pix.take();
    for px in data.chunks_exact_mut(4) {
        // premultiplied RGBA -> straight BGRA
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
        px.swap(0, 2);
    }
    let buf = image::RgbaImage::from_raw(width.max(1), height_px.max(1), data)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buf)])))
}

/// The small WRFE mark drawn `height_px` pixels tall (device pixels), ready for GPUI.
pub fn small_logo_image(height_px: u32) -> Option<Arc<RenderImage>> {
    render_svg_image(SMALL_LOGO, height_px)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_mark_draws() {
        let small = super::small_logo_image(40).expect("small logo drawn");
        assert_eq!(small.size(0).height.0, 40);
    }
}
