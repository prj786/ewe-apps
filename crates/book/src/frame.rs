//! Where the pages go on the stage: foliate's paginator (`paginator.js`) as
//! 0.8.1 set it up (`gap` 6 %, `margin` 48 px, `max-inline-size` 760 px,
//! `max-column-count` 2): a grid of a half gap, the columns and a half gap,
//! centred; the gap between columns grown so the outer padding and the inner
//! gap look even; one column when the stage is taller than wide. Scrolled:
//! one column of at most 760 px, centred, 48 px above and below.

/// `gap`: a share of the stage's width.
pub const GAP: f32 = 0.06;
/// `margin`: above and below the pages.
pub const MARGIN: f32 = 48.0;
/// `max-inline-size`: the widest a column gets.
pub const MAX_INLINE: f32 = 760.0;
/// `--_max-block-size`: the tallest the pages get.
pub const MAX_BLOCK: f32 = 1440.0;
/// `max-column-count`.
pub const MAX_COLUMNS: usize = 2;

/// The paged layout of a stage.
#[derive(Debug, Clone, PartialEq)]
pub struct Paged {
    /// Each column's left edge (one screen shows them all).
    pub columns: Vec<f32>,
    pub column_width: f32,
    /// The columns' top and height.
    pub top: f32,
    pub height: f32,
    /// The tallest a picture may be (`setImageSize`: the height less the margins).
    pub image_max: f32,
}

pub fn paged(w: f32, h: f32) -> Paged {
    let w = w.max(1.0);
    let h = h.max(1.0);
    let count = if h > w { 1 } else { MAX_COLUMNS };
    let half = GAP / 2.0 * w;
    let max_w = MAX_INLINE * count as f32;
    let middle = (max_w - GAP * w).min(w - 4.0 * half).max(0.0);
    let left = ((w - 2.0 * half - middle) / 2.0).max(half);
    let container = middle + 2.0 * half;
    let gap = GAP / (1.0 - GAP) * container;
    let divisor = ((container / MAX_INLINE).ceil() as usize).clamp(1, count);
    let column_width = (container / divisor as f32 - gap).max(1.0);
    let columns = (0..divisor)
        .map(|i| left + gap / 2.0 + i as f32 * (column_width + gap))
        .collect();
    let height = (h - 2.0 * MARGIN).clamp(1.0, MAX_BLOCK);
    let top = ((h - height) / 2.0).max(0.0);
    Paged {
        columns,
        column_width,
        top,
        height,
        image_max: (height - 2.0 * MARGIN).max(MARGIN),
    }
}

/// The scrolled layout: the column's left edge and width.
pub fn scrolled(w: f32) -> (f32, f32) {
    let w = w.max(1.0);
    let gap = GAP / (1.0 - GAP) * w;
    let width = MAX_INLINE.min(w - 2.0 * gap).max(1.0);
    (((w - width) / 2.0).max(0.0), width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_sit_where_foliate_put_them() {
        // the reference shots: a 1280 × 637 stage, and 920 wide beside the contents
        let p = paged(1280.0, 637.0);
        assert_eq!(p.columns.len(), 2);
        assert!((p.columns[0] - 76.8).abs() < 0.1, "{:?}", p.columns);
        assert!((p.columns[1] - 678.4).abs() < 0.1, "{:?}", p.columns);
        assert!((p.column_width - 524.8).abs() < 0.1);
        assert_eq!(p.top, MARGIN);
        assert!((p.height - 541.0).abs() < 0.1);
        let t = paged(920.0, 637.0);
        assert!(
            (t.columns[0] - 55.2).abs() < 0.1 && (t.columns[1] - 487.6).abs() < 0.1,
            "{t:?}"
        );
        // taller than wide: one column
        assert_eq!(paged(500.0, 800.0).columns.len(), 1);
        // a narrow stage: one column
        assert_eq!(paged(700.0, 600.0).columns.len(), 1);
        let (x, w) = scrolled(1280.0);
        assert_eq!((x, w), (260.0, 760.0));
    }
}
