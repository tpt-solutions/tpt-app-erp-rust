//! K13: calendar and booking grid (shared-kit.md).
//!
//! Rows are resources and columns are days. The server sends the bookings and the availability;
//! this grid places them and moves the keyboard focus. Conflicts are the server's decision, so the
//! grid never refuses to draw an overlap; it shows what the server returned.

/// One booking, in the server's terms: a resource index, and the day columns it covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Booking {
    pub id: String,
    pub label: String,
    /// Index into the grid's resources.
    pub resource: usize,
    /// First day column covered (inclusive).
    pub start: usize,
    /// Day column after the last one covered (exclusive).
    pub end: usize,
}

/// Which way the keyboard focus moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    Left,
    Right,
}

/// The grid. Holds the focused cell so arrow keys can move it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookingGrid {
    pub resources: Vec<String>,
    pub days: Vec<String>,
    pub bookings: Vec<Booking>,
    focus: (usize, usize),
}

impl BookingGrid {
    /// Build the grid. Refused if a booking points outside the resources or the days.
    pub fn new(
        resources: Vec<String>,
        days: Vec<String>,
        bookings: Vec<Booking>,
    ) -> Result<Self, String> {
        for booking in &bookings {
            if booking.resource >= resources.len() {
                return Err(format!("Booking {} names an unknown resource.", booking.id));
            }
            if booking.start >= booking.end || booking.end > days.len() {
                return Err(format!("Booking {} is outside the calendar.", booking.id));
            }
        }
        Ok(Self {
            resources,
            days,
            bookings,
            focus: (0, 0),
        })
    }

    /// The bookings covering a cell.
    pub fn cell(&self, resource: usize, day: usize) -> Vec<&Booking> {
        self.bookings
            .iter()
            .filter(|b| b.resource == resource && b.start <= day && day < b.end)
            .collect()
    }

    /// The text a screen reader reads for a cell.
    pub fn cell_text(&self, resource: usize, day: usize) -> String {
        let names = self.cell(resource, day);
        let what = if names.is_empty() {
            "free".to_string()
        } else {
            names
                .iter()
                .map(|b| b.label.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!("{}, {}: {}", self.resources[resource], self.days[day], what)
    }

    pub fn focus(&self) -> (usize, usize) {
        self.focus
    }

    /// Move the focus one cell, staying inside the grid.
    pub fn move_focus(&mut self, direction: Move) {
        let (row, col) = self.focus;
        let last_row = self.resources.len().saturating_sub(1);
        let last_col = self.days.len().saturating_sub(1);
        self.focus = match direction {
            Move::Up => (row.saturating_sub(1), col),
            Move::Down => ((row + 1).min(last_row), col),
            Move::Left => (row, col.saturating_sub(1)),
            Move::Right => (row, (col + 1).min(last_col)),
        };
    }
}

/// The grid as a table: one row per resource, one column per day, each cell naming what covers it.
/// A table is the accessible form of the grid, so each cell is read with its row and column.
pub fn view<Msg: Clone + 'static>(grid: &BookingGrid) -> tpt_appfront::prelude::UITree<Msg> {
    use tpt_appfront::prelude::ContainerBuilder;
    let columns: Vec<String> = std::iter::once("Resource".to_string())
        .chain(grid.days.iter().cloned())
        .collect();
    let rows: Vec<Vec<String>> = grid
        .resources
        .iter()
        .enumerate()
        .map(|(r, name)| {
            std::iter::once(name.clone())
                .chain((0..grid.days.len()).map(|d| {
                    let covering = grid.cell(r, d);
                    if covering.is_empty() {
                        "Free".to_string()
                    } else {
                        covering
                            .iter()
                            .map(|b| b.label.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    }
                }))
                .collect()
        })
        .collect();
    tpt_appfront::prelude::UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Bookings".to_string());
        c.data_grid(columns, rows);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> BookingGrid {
        BookingGrid::new(
            vec!["Berth 1".into(), "Berth 2".into()],
            vec!["Mon".into(), "Tue".into(), "Wed".into()],
            vec![Booking {
                id: "b1".into(),
                label: "Ferry".into(),
                resource: 0,
                start: 0,
                end: 2,
            }],
        )
        .unwrap()
    }

    #[test]
    fn a_booking_covers_its_days_and_no_others() {
        let g = grid();
        assert_eq!(g.cell(0, 0).len(), 1);
        assert_eq!(g.cell(0, 1).len(), 1);
        assert!(g.cell(0, 2).is_empty());
        assert!(g.cell(1, 0).is_empty());
    }

    #[test]
    fn a_free_cell_says_free_for_a_screen_reader() {
        assert_eq!(grid().cell_text(1, 2), "Berth 2, Wed: free");
        assert_eq!(grid().cell_text(0, 0), "Berth 1, Mon: Ferry");
    }

    #[test]
    fn focus_stays_inside_the_grid() {
        let mut g = grid();
        g.move_focus(Move::Up);
        g.move_focus(Move::Left);
        assert_eq!(g.focus(), (0, 0));
        for _ in 0..5 {
            g.move_focus(Move::Down);
            g.move_focus(Move::Right);
        }
        assert_eq!(g.focus(), (1, 2));
    }

    #[test]
    fn the_grid_view_builds_from_the_bookings_it_was_given() {
        let _ = view::<()>(&grid());
    }

    #[test]
    fn a_booking_outside_the_calendar_is_refused() {
        let bad = BookingGrid::new(
            vec!["Berth 1".into()],
            vec!["Mon".into()],
            vec![Booking {
                id: "x".into(),
                label: "x".into(),
                resource: 0,
                start: 0,
                end: 2,
            }],
        );
        assert!(bad.is_err());
    }
}
