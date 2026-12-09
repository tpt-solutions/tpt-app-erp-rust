//! K14: time series (shared-kit.md). Always shown with a table, so the data is there without the
//! picture.
//!
//! AppFront has no SVG element yet, so this module gives the table and the scaled coordinates a
//! drawing would use. The drawing itself waits for that element.

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use tpt_appfront::prelude::UITree;

/// One reading: an x position (a timestamp or a period index) and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Point {
    pub x: i64,
    pub y: Decimal,
}

/// A named series. The points must run left to right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Series {
    pub label: String,
    points: Vec<Point>,
}

impl Series {
    /// Build a series. Refused if the x values do not strictly increase.
    pub fn new(label: impl Into<String>, points: Vec<Point>) -> Result<Self, String> {
        if points.windows(2).any(|w| w[1].x <= w[0].x) {
            return Err("Points must run left to right with no repeats.".into());
        }
        Ok(Self {
            label: label.into(),
            points,
        })
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// The points as (x, y) pairs scaled into a `width` by `height` box, with y growing upward
    /// from the bottom. A flat series sits in the middle.
    pub fn scaled(&self, width: f64, height: f64) -> Vec<(f64, f64)> {
        let xs: Vec<f64> = self.points.iter().map(|p| p.x as f64).collect();
        let ys: Vec<f64> = self
            .points
            .iter()
            .map(|p| p.y.to_f64().unwrap_or(0.0))
            .collect();
        let (x_min, x_max) = bounds(&xs);
        let (y_min, y_max) = bounds(&ys);
        xs.iter()
            .zip(ys.iter())
            .map(|(x, y)| {
                let sx = if x_max > x_min {
                    (x - x_min) / (x_max - x_min) * width
                } else {
                    width / 2.0
                };
                let sy = if y_max > y_min {
                    height - (y - y_min) / (y_max - y_min) * height
                } else {
                    height / 2.0
                };
                (sx, sy)
            })
            .collect()
    }
}

fn bounds(values: &[f64]) -> (f64, f64) {
    values
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(*v), hi.max(*v))
        })
}

/// The series as a table: one row per point. This is the text alternative to the picture.
pub fn table<Msg: Clone + 'static>(series: &Series) -> UITree<Msg> {
    UITree::container(|c| {
        c.heading(2, series.label.clone());
        for point in series.points() {
            c.text(format!("{}: {}", point.x, point.y));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn p(x: i64, y: &str) -> Point {
        Point {
            x,
            y: Decimal::from_str(y).unwrap(),
        }
    }

    #[test]
    fn points_must_run_left_to_right() {
        assert!(Series::new("oee", vec![p(1, "0.5"), p(1, "0.6")]).is_err());
        assert!(Series::new("oee", vec![p(2, "0.5"), p(1, "0.6")]).is_err());
        assert!(Series::new("oee", vec![p(1, "0.5"), p(2, "0.6")]).is_ok());
    }

    #[test]
    fn scaling_puts_the_extremes_on_the_edges() {
        let s = Series::new("x", vec![p(0, "10"), p(10, "20")]).unwrap();
        let out = s.scaled(100.0, 50.0);
        assert_eq!(out[0], (0.0, 50.0), "lowest value at the bottom left");
        assert_eq!(out[1], (100.0, 0.0), "highest value at the top right");
    }

    #[test]
    fn a_flat_series_sits_in_the_middle() {
        let s = Series::new("x", vec![p(0, "5"), p(1, "5")]).unwrap();
        assert!(s.scaled(100.0, 50.0).iter().all(|(_, y)| *y == 25.0));
    }
}
