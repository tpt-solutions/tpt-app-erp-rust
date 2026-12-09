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

/// The chart as an SVG line, drawn as an image. The image's `alt` gives the reading in words.
/// The table from [`table`] is shown with it, so the data does not depend on the picture.
pub fn chart<Msg: Clone + 'static>(series: &Series, width: u32, height: u32) -> UITree<Msg> {
    let src = svg_data_uri(series, width, height);
    let alt = summary(series);
    UITree::container(|c| {
        c.image(src, alt);
        c.with(table::<Msg>(series));
    })
}

/// A plain-words summary for the image's `alt`: the series, its points, and where it starts and
/// ends.
pub fn summary(series: &Series) -> String {
    match (series.points.first(), series.points.last()) {
        (Some(first), Some(last)) => format!(
            "{}: {} readings, from {} at {} to {} at {}.",
            series.label,
            series.points.len(),
            first.y,
            first.x,
            last.y,
            last.x
        ),
        _ => format!("{}: no readings.", series.label),
    }
}

/// The SVG for the series, as a `data:` URI (allowed by the release CSP's `img-src`).
pub fn svg_data_uri(series: &Series, width: u32, height: u32) -> String {
    let (w, h) = (width as f64, height as f64);
    let margin = 24.0;
    let plot = series.scaled(w - 2.0 * margin, h - 2.0 * margin);
    let points: Vec<String> = plot
        .iter()
        .map(|(x, y)| format!("{:.1},{:.1}", x + margin, y + margin))
        .collect();
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
    );
    svg.push_str(&format!(
        "<rect width=\"{width}\" height=\"{height}\" fill=\"#fff\"/>"
    ));
    svg.push_str(&format!(
        "<path d=\"M{margin},{margin} V{} H{}\" stroke=\"#555\" fill=\"none\"/>",
        h - margin,
        w - margin
    ));
    if !points.is_empty() {
        svg.push_str(&format!(
            "<polyline points=\"{}\" stroke=\"#1d4ed8\" stroke-width=\"2\" fill=\"none\"/>",
            points.join(" ")
        ));
    }
    if let (Some(lo), Some(hi)) = (
        series.points.iter().map(|p| p.y).min(),
        series.points.iter().map(|p| p.y).max(),
    ) {
        svg.push_str(&format!(
            "<text x=\"2\" y=\"{}\" font-size=\"10\">{}</text>",
            margin + 4.0,
            xml_escape(&hi.to_string())
        ));
        svg.push_str(&format!(
            "<text x=\"2\" y=\"{}\" font-size=\"10\">{}</text>",
            h - margin,
            xml_escape(&lo.to_string())
        ));
    }
    svg.push_str("</svg>");
    format!("data:image/svg+xml;charset=utf-8,{}", percent_encode(&svg))
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Percent-encode everything but the unreserved characters, so the SVG survives inside a URI.
fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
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
    fn the_chart_is_an_svg_data_uri_with_no_raw_markup_in_the_url() {
        let s = Series::new("oee", vec![p(0, "0.61"), p(1, "0.72"), p(2, "0.58")]).unwrap();
        let uri = svg_data_uri(&s, 320, 160);
        assert!(
            uri.starts_with("data:image/svg+xml;charset=utf-8,"),
            "{uri}"
        );
        let payload = &uri["data:image/svg+xml;charset=utf-8,".len()..];
        assert!(!payload.contains('<') && !payload.contains('"') && !payload.contains(' '));
        assert!(payload.contains("%3Cpolyline"), "the line is drawn");
        assert!(payload.contains("%3Ctext"), "the extremes are labelled");
    }

    #[test]
    fn the_chart_alt_text_says_what_it_shows() {
        let s = Series::new("oee", vec![p(1, "0.5"), p(2, "0.6")]).unwrap();
        assert_eq!(summary(&s), "oee: 2 readings, from 0.5 at 1 to 0.6 at 2.");
        let empty = Series::new("oee", vec![]).unwrap();
        assert_eq!(summary(&empty), "oee: no readings.");
    }

    #[test]
    fn the_chart_view_builds_for_a_series_and_for_an_empty_one() {
        let s = Series::new("oee", vec![p(0, "1"), p(1, "2")]).unwrap();
        let _ = chart::<()>(&s, 320, 160);
        let _ = chart::<()>(&Series::new("oee", vec![]).unwrap(), 320, 160);
    }

    #[test]
    fn a_flat_series_sits_in_the_middle() {
        let s = Series::new("x", vec![p(0, "5"), p(1, "5")]).unwrap();
        assert!(s.scaled(100.0, 50.0).iter().all(|(_, y)| *y == 25.0));
    }
}
