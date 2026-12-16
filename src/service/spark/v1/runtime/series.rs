//! Shared response shapes for runtime metrics and product analytics.

use serde::{Deserialize, Deserializer};

pub(super) fn integer_timestamp<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Timestamp {
        Number(i64),
        Text(String),
    }
    match Timestamp::deserialize(d)? {
        Timestamp::Number(n) => Ok(n),
        Timestamp::Text(s) => s.parse().map_err(serde::de::Error::custom),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Row<S, P> {
    Series(S),
    Point(P),
}

// Both endpoints accept several layouts. Keep the point types separate so
// a timestamp in seconds cannot be mistaken for a nanosecond timestamp.
#[derive(Deserialize)]
#[serde(bound(deserialize = "S: Deserialize<'de>, P: Deserialize<'de>"))]
pub(super) struct SeriesData<S, P> {
    #[serde(default)]
    series: Vec<Row<S, P>>,
    #[serde(default)]
    items: Vec<Row<S, P>>,
    #[serde(default, alias = "data_points", alias = "dataPoints")]
    points: Vec<P>,
}

impl<S, P> SeriesData<S, P> {
    pub(super) fn into_parts(self) -> (Vec<S>, Vec<P>) {
        let mut series = Vec::new();
        let mut points = self.points;
        for row in self.series.into_iter().chain(self.items) {
            match row {
                Row::Series(s) => series.push(s),
                Row::Point(p) => points.push(p),
            }
        }
        (series, points)
    }
}
