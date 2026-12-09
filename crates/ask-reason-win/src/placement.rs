//! Where a new window or toast goes: in a corner of the work area, under the ones already there, in the first gap that
//! is tall enough; when its column is full, in the next column (to the left of the windows at the top right, to the right
//! of the toasts at the top left), so that windows of agents that run at the same time do not cover each other. Only
//! when no column has room do they cascade. Plain arithmetic on pixels, tested everywhere; the Windows side finds the
//! windows that are there and holds a lock while it places one.

/// A rectangle in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// The corner a column of windows starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    /// The approval windows.
    TopRight,
    /// The toasts.
    TopLeft,
}

/// How far a window moves from the one before when there is no room left in the column (each step).
pub const CASCADE: i32 = 28;

/// The top of the first gap of the column at `x` (`w` wide) that holds a window `h` high, `margin` from the work area's
/// edges and `gap` from the windows `others`; `None` when the column has no room. Also the number of windows in it.
fn column_gap(
    work: Rect,
    x: i32,
    (w, h): (i32, i32),
    others: &[Rect],
    margin: i32,
    gap: i32,
) -> (Option<i32>, usize) {
    let mut column: Vec<Rect> = others
        .iter()
        .copied()
        .filter(|r| r.right > x && r.left < x + w && r.bottom > work.top && r.top < work.bottom)
        .collect();
    column.sort_by_key(|r| r.top);
    let mut y = work.top + margin;
    for r in &column {
        if y + h + gap <= r.top {
            break;
        }
        y = y.max(r.bottom + gap);
    }
    let fits = y + h <= work.bottom - margin || column.is_empty();
    (fits.then_some(y), column.len())
}

/// The top left corner of a window `size` (width, height) in `work`, `margin` from its edges and `gap` from the
/// windows `others` (their rectangles).
pub fn spot(
    work: Rect,
    size: (i32, i32),
    others: &[Rect],
    corner: Corner,
    margin: i32,
    gap: i32,
) -> (i32, i32) {
    let (w, _) = size;
    let first = match corner {
        Corner::TopRight => work.right - margin - w,
        Corner::TopLeft => work.left + margin,
    };
    let mut in_first = 0;
    for c in 0..8 {
        let x = match corner {
            Corner::TopRight => first - c * (w + gap),
            Corner::TopLeft => first + c * (w + gap),
        };
        // a further column may reach the work area's edge (no margin there), but not beyond it
        if c > 0 && (x < work.left || x + w > work.right) {
            break;
        }
        let (y, count) = column_gap(work, x, size, others, margin, gap);
        if c == 0 {
            in_first = count;
        }
        if let Some(y) = y {
            return (x, y);
        }
    }
    // no room in any column: a cascade from the top of the first, so that each new window still shows its own top
    let k = (in_first.saturating_sub(1) % 6) as i32 + 1;
    let dx = match corner {
        Corner::TopRight => -CASCADE * k,
        Corner::TopLeft => CASCADE * k,
    };
    (first + dx, work.top + margin + CASCADE * k)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };

    fn r(left: i32, top: i32, w: i32, h: i32) -> Rect {
        Rect {
            left,
            top,
            right: left + w,
            bottom: top + h,
        }
    }

    #[test]
    fn the_first_window_goes_to_the_corner() {
        assert_eq!(
            spot(WORK, (500, 400), &[], Corner::TopRight, 16, 8),
            (1404, 16)
        );
        assert_eq!(spot(WORK, (320, 80), &[], Corner::TopLeft, 12, 8), (12, 12));
    }

    #[test]
    fn the_next_goes_under_the_ones_there() {
        let first = r(1404, 16, 500, 400);
        assert_eq!(
            spot(WORK, (500, 300), &[first], Corner::TopRight, 16, 8),
            (1404, 424)
        );
        let second = r(1404, 424, 500, 300);
        assert_eq!(
            spot(WORK, (500, 200), &[second, first], Corner::TopRight, 16, 8),
            (1404, 732)
        );
    }

    #[test]
    fn a_gap_that_is_tall_enough_is_taken() {
        // the first window closed: its room at the top is free again, for a window that fits in it
        let lower = r(1404, 300, 500, 200);
        assert_eq!(
            spot(WORK, (500, 270), &[lower], Corner::TopRight, 16, 8),
            (1404, 16)
        );
        assert_eq!(
            spot(WORK, (500, 290), &[lower], Corner::TopRight, 16, 8),
            (1404, 508)
        );
    }

    #[test]
    fn windows_of_other_columns_and_screens_do_not_count() {
        let elsewhere = r(100, 16, 500, 400);
        let other_screen = r(1404, 1100, 500, 400);
        assert_eq!(
            spot(
                WORK,
                (500, 400),
                &[elsewhere, other_screen],
                Corner::TopRight,
                16,
                8
            ),
            (1404, 16)
        );
    }

    #[test]
    fn a_full_column_sends_the_window_to_the_next() {
        let full = [r(1404, 16, 500, 1000)];
        assert_eq!(
            spot(WORK, (500, 400), &full, Corner::TopRight, 16, 8),
            (1404 - 508, 16)
        );
        assert_eq!(
            spot(
                WORK,
                (320, 80),
                &[r(12, 12, 320, 1010)],
                Corner::TopLeft,
                12,
                8
            ),
            (12 + 328, 12)
        );
        // a short screen (1024 x 728): two windows side by side
        let small = Rect {
            left: 0,
            top: 0,
            right: 1024,
            bottom: 728,
        };
        let first = r(508, 16, 500, 411);
        assert_eq!(
            spot(small, (500, 400), &[first], Corner::TopRight, 16, 8),
            (0, 16)
        );
    }

    #[test]
    fn without_room_anywhere_they_cascade() {
        let small = Rect {
            left: 0,
            top: 0,
            right: 1024,
            bottom: 728,
        };
        let both = [r(508, 16, 500, 700), r(0, 16, 500, 700)];
        assert_eq!(
            spot(small, (500, 400), &both, Corner::TopRight, 16, 8),
            (508 - CASCADE, 16 + CASCADE)
        );
    }
}
