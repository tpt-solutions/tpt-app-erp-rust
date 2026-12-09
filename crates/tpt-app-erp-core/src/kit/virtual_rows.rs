//! K1 virtual scrolling: which rows of a long table are drawn for the current scroll position.
//!
//! Above [`VIRTUAL_SCROLL_ABOVE`](super::paging::VIRTUAL_SCROLL_ABOVE) rows a table draws only the
//! rows near the viewport, inside a box as tall as all the rows, so the scrollbar stays honest.
//! This module is the arithmetic: it gives the row range to draw, and the offset of the first
//! drawn row. A view draws those rows and pads above and below with spacers of the given heights.

use std::ops::Range;

use super::paging::VIRTUAL_SCROLL_ABOVE;

/// Whether a table of `rows` rows should use virtual scrolling (spec 13).
pub fn uses_virtual_scroll(rows: usize) -> bool {
    rows > VIRTUAL_SCROLL_ABOVE
}

/// The rows to draw for a viewport.
///
/// `row_height` and the viewport height are in the same unit (pixels), `scroll_top` is how far the
/// viewport has scrolled, and `overscan` is how many extra rows to draw above and below so a fast
/// scroll does not show blank space. The range is clamped to `0..rows`. A zero row height draws
/// nothing rather than dividing by zero.
pub fn visible_rows(
    rows: usize,
    row_height: u32,
    viewport_height: u32,
    scroll_top: u32,
    overscan: usize,
) -> Range<usize> {
    if rows == 0 || row_height == 0 {
        return 0..0;
    }
    let row_height = row_height as u64;
    let first = (scroll_top as u64 / row_height) as usize;
    let visible = (viewport_height as u64).div_ceil(row_height) as usize;
    let start = first.saturating_sub(overscan).min(rows);
    let end = first
        .saturating_add(visible)
        .saturating_add(overscan)
        .min(rows);
    start..end
}

/// The height of the spacer above the drawn rows, in the same unit as `row_height`.
pub fn spacer_above(range: &Range<usize>, row_height: u32) -> u64 {
    range.start as u64 * row_height as u64
}

/// The height of the spacer below the drawn rows, so the box is as tall as all `rows` rows.
pub fn spacer_below(rows: usize, range: &Range<usize>, row_height: u32) -> u64 {
    (rows.saturating_sub(range.end)) as u64 * row_height as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_is_above_the_threshold_not_at_it() {
        assert!(!uses_virtual_scroll(VIRTUAL_SCROLL_ABOVE));
        assert!(uses_virtual_scroll(VIRTUAL_SCROLL_ABOVE + 1));
    }

    #[test]
    fn the_top_of_the_list_draws_from_the_first_row() {
        // 40 px rows, 400 px viewport: 10 rows, plus 2 overscan below.
        assert_eq!(visible_rows(1000, 40, 400, 0, 2), 0..12);
    }

    #[test]
    fn the_range_follows_the_scroll_position_with_overscan_on_both_sides() {
        // Scrolled 4000 px is row 100; overscan 2 gives 98..112.
        assert_eq!(visible_rows(1000, 40, 400, 4000, 2), 98..112);
    }

    #[test]
    fn a_partly_visible_row_at_the_bottom_is_drawn() {
        // 410 px viewport over 40 px rows needs 11 rows, not 10.
        assert_eq!(visible_rows(1000, 40, 410, 0, 0), 0..11);
    }

    #[test]
    fn the_range_never_passes_the_last_row() {
        assert_eq!(visible_rows(50, 40, 400, 1960, 2), 47..50);
        assert_eq!(visible_rows(5, 40, 400, 0, 2), 0..5);
    }

    #[test]
    fn an_empty_table_or_a_zero_row_height_draws_nothing() {
        assert_eq!(visible_rows(0, 40, 400, 0, 2), 0..0);
        assert_eq!(visible_rows(100, 0, 400, 0, 2), 0..0);
    }

    #[test]
    fn spacers_make_the_box_as_tall_as_every_row() {
        let rows = 1000;
        let range = visible_rows(rows, 40, 400, 4000, 2);
        let above = spacer_above(&range, 40);
        let drawn = (range.end - range.start) as u64 * 40;
        let below = spacer_below(rows, &range, 40);
        assert_eq!(above + drawn + below, rows as u64 * 40);
    }
}
