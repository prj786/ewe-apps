//! `grid-template-columns: repeat(auto-fill, minmax(min(<min>, 100%), 1fr))` — the start
//! screen's tiles and the music view's albums, artists and playlists.

/// How many columns `width` holds (at least `min` wide each, `gap` between them, at least
/// one) and how wide each is.
pub fn columns(width: f32, min: f32, gap: f32) -> (usize, f32) {
    let min = min.min(width).max(1.0);
    let n = (((width + gap) / (min + gap)).floor() as usize).max(1);
    (n, ((width - gap * (n as f32 - 1.0)) / n as f32).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_fills_its_row_as_css_auto_fill_did() {
        // 1280 wide less 2 × 32: six 189 px tiles (minimum 168, gap 16) — the reference
        let (n, w) = columns(1216.0, 168.0, 16.0);
        assert_eq!(n, 6);
        assert!((w - 189.33).abs() < 0.01);
        // narrower than one tile: one, as wide as the window
        assert_eq!(columns(120.0, 168.0, 16.0), (1, 120.0));
        assert_eq!(columns(0.0, 168.0, 16.0), (1, 0.0));
    }
}
