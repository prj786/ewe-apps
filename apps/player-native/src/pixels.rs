//! Pictures cut round in their own pixels: tiny-skia ignores an image's corner radius
//! (libewe ask 8), so the start screen's thumbnails, the queue's link pictures and the
//! music view's covers are rounded on the worker that decodes them.

/// The corners outside a circle of `radius` made transparent, the edge smoothed.
pub fn round_corners(img: &mut image::RgbaImage, radius: f32) {
    let (w, h) = (img.width(), img.height());
    let r = radius.min(w as f32 / 2.0).min(h as f32 / 2.0);
    if r <= 0.0 {
        return;
    }
    let reach = (r.ceil() as u32).min(w).min(h);
    // each corner: its circle's centre and the square of pixels it may cut
    for (left, top) in [(true, true), (false, true), (true, false), (false, false)] {
        let cx = if left { r } else { w as f32 - r };
        let cy = if top { r } else { h as f32 - r };
        let xs = if left { 0..reach } else { w - reach..w };
        let ys = if top { 0..reach } else { h - reach..h };
        for y in ys {
            for x in xs.clone() {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                // only outside the circle's centre towards the corner
                let beyond_x = if left { px < cx } else { px > cx };
                let beyond_y = if top { py < cy } else { py > cy };
                if !(beyond_x && beyond_y) {
                    continue;
                }
                let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                let cover = (r - d + 0.5).clamp(0.0, 1.0);
                if cover < 1.0 {
                    let p = img.get_pixel_mut(x, y);
                    p[3] = (p[3] as f32 * cover).round() as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_are_cut_round_and_smooth() {
        let mut img = image::RgbaImage::from_pixel(40, 40, image::Rgba([200, 100, 50, 255]));
        round_corners(&mut img, 10.0);
        assert_eq!(img.get_pixel(0, 0)[3], 0, "the corner itself is gone");
        assert_eq!(img.get_pixel(39, 39)[3], 0);
        assert_eq!(img.get_pixel(20, 20)[3], 255, "the middle stays");
        assert_eq!(
            img.get_pixel(0, 20)[3],
            255,
            "the edges between corners stay"
        );
        // on the arc: partly there (smoothed)
        let edge = img.get_pixel(1, 5)[3];
        assert!(edge > 0 && edge < 255, "{edge}");
        // a circle (artists)
        let mut c = image::RgbaImage::from_pixel(20, 20, image::Rgba([1, 2, 3, 255]));
        round_corners(&mut c, 10.0);
        for (x, y) in [(1, 1), (18, 1), (1, 18), (18, 18)] {
            assert_eq!(c.get_pixel(x, y)[3], 0, "{x},{y}");
        }
        assert!(c.get_pixel(10, 0)[3] > 200);
        assert_eq!(c.get_pixel(10, 10)[3], 255);
    }
}
