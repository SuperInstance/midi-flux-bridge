//! Swing timing computation and groove templates.
//!
//! Provides off-beat delay ratio calculation and predefined groove templates:
//! straight, triplet, dotted, and custom swing patterns.

use serde::{Deserialize, Serialize};

use crate::{ScheduleError, MAX_BEATS};

/// A groove template defining swing timing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GrooveTemplate {
    pub name: String,
    /// Ratios for each subdivision. 1.0 = straight, >1.0 = delayed off-beat.
    pub ratios: Vec<f64>,
}

impl GrooveTemplate {
    /// Create a new groove template.
    pub fn new(name: impl Into<String>, ratios: Vec<f64>) -> Self {
        Self {
            name: name.into(),
            ratios,
        }
    }

    /// Start times of `beats` beats. The ratios multiply the base interval and
    /// must be non-empty, finite and not negative.
    pub fn apply(&self, base_interval_ms: f64, beats: usize) -> Result<Vec<f64>, ScheduleError> {
        let ok = |v: f64| v.is_finite() && v >= 0.0;
        if self.ratios.is_empty() || !ok(base_interval_ms) || !self.ratios.iter().all(|&r| ok(r)) {
            return Err(ScheduleError::BadValue);
        }
        if beats > MAX_BEATS {
            return Err(ScheduleError::TooLong);
        }
        let mut result = Vec::with_capacity(beats);
        let mut t = 0.0;
        for i in 0..beats {
            result.push(t);
            t += base_interval_ms * self.ratios[i % self.ratios.len()];
        }
        Ok(result)
    }

    /// The average swing ratio.
    pub fn average_ratio(&self) -> f64 {
        if self.ratios.is_empty() {
            return 1.0;
        }
        self.ratios.iter().sum::<f64>() / self.ratios.len() as f64
    }
}

/// Predefined straight groove: all beats equal.
pub fn straight_template() -> GrooveTemplate {
    GrooveTemplate::new("straight", vec![1.0])
}

/// Triplet groove: 2:1 ratio (long-short).
pub fn triplet_template() -> GrooveTemplate {
    GrooveTemplate::new("triplet", vec![4.0 / 3.0, 2.0 / 3.0])
}

/// Dotted groove: dotted-eighth + sixteenth pattern (3:1).
pub fn dotted_template() -> GrooveTemplate {
    GrooveTemplate::new("dotted", vec![1.5, 0.5])
}

/// Custom groove with specified swing ratio.
pub fn custom_template(swing_ratio: f64) -> GrooveTemplate {
    GrooveTemplate::new("custom", vec![2.0 - swing_ratio, swing_ratio])
}

/// `count` beats from `offset_ms`. Every second beat is late by `swing` times
/// the interval; the others stay on the grid. `swing` must be in `0..1`.
pub fn apply_swing(
    beat_interval_ms: f64,
    swing: f64,
    count: usize,
    offset_ms: f64,
) -> Result<Vec<f64>, ScheduleError> {
    if !(beat_interval_ms.is_finite() && beat_interval_ms > 0.0)
        || !(0.0..1.0).contains(&swing)
        || !offset_ms.is_finite()
    {
        return Err(ScheduleError::BadValue);
    }
    if count > MAX_BEATS {
        return Err(ScheduleError::TooLong);
    }
    Ok((0..count)
        .map(|i| {
            let late = if i % 2 == 1 { swing } else { 0.0 };
            offset_ms + (i as f64 + late) * beat_interval_ms
        })
        .collect())
}

/// Off-beat over on-beat length, or `None` if it cannot be computed.
pub fn swing_ratio(on_beat_ms: f64, off_beat_ms: f64) -> Option<f64> {
    let ratio = off_beat_ms / on_beat_ms;
    ratio.is_finite().then_some(ratio)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_straight_template_equal_beats() {
        let tmpl = straight_template();
        let beats = tmpl.apply(500.0, 4).unwrap();
        assert_eq!(beats, vec![0.0, 500.0, 1000.0, 1500.0]);
    }

    #[test]
    fn test_triplet_template_2_to_1_ratio() {
        let tmpl = triplet_template();
        let beats = tmpl.apply(600.0, 4).unwrap();
        // Beat 0: 0, Beat 1: 800, Beat 2: 1200, Beat 3: 2000
        assert!((beats[0] - 0.0).abs() < 0.01);
        assert!((beats[1] - 800.0).abs() < 0.01);
        assert!((beats[2] - 1200.0).abs() < 0.01);
        assert!((beats[3] - 2000.0).abs() < 0.01);
    }

    #[test]
    fn test_dotted_template_3_to_1() {
        let tmpl = dotted_template();
        let beats = tmpl.apply(400.0, 4).unwrap();
        assert!((beats[0] - 0.0).abs() < 0.01);
        assert!((beats[1] - 600.0).abs() < 0.01);
        assert!((beats[2] - 800.0).abs() < 0.01);
        assert!((beats[3] - 1400.0).abs() < 0.01);
    }

    #[test]
    fn test_custom_template() {
        let tmpl = custom_template(0.5);
        assert_eq!(tmpl.ratios.len(), 2);
        let beats = tmpl.apply(400.0, 4).unwrap();
        assert!((beats[0] - 0.0).abs() < 0.01);
        // ratio 1.5 * 400 = 600
        assert!((beats[1] - 600.0).abs() < 0.01);
    }

    #[test]
    fn test_apply_swing_no_swing() {
        let beats = apply_swing(500.0, 0.0, 4, 0.0).unwrap();
        assert_eq!(beats, vec![0.0, 500.0, 1000.0, 1500.0]);
    }

    #[test]
    fn test_apply_swing_with_swing() {
        let beats = apply_swing(500.0, 0.5, 4, 0.0).unwrap();
        // Off-beat delay = 0.5 * 500 = 250
        // 0, 500+250=750, 1000, 1500+250=1750
        assert!((beats[0] - 0.0).abs() < 0.01);
        assert!((beats[1] - 750.0).abs() < 0.01);
        assert!((beats[2] - 1000.0).abs() < 0.01);
        assert!((beats[3] - 1750.0).abs() < 0.01);
    }

    #[test]
    fn test_apply_swing_with_offset() {
        let beats = apply_swing(500.0, 0.0, 3, 100.0).unwrap();
        assert_eq!(beats, vec![100.0, 600.0, 1100.0]);
    }

    #[test]
    fn test_swing_ratio() {
        assert!((swing_ratio(500.0, 500.0).unwrap() - 1.0).abs() < 0.01);
        assert!((swing_ratio(500.0, 250.0).unwrap() - 0.5).abs() < 0.01);
        assert!((swing_ratio(400.0, 800.0).unwrap() - 2.0).abs() < 0.01);
    }

    #[test]
    fn test_groove_average_ratio() {
        let tmpl = triplet_template();
        let avg = tmpl.average_ratio();
        assert!((avg - 1.0).abs() < 0.01);
    }

    #[test]
    fn test_empty_ratios_average() {
        let tmpl = GrooveTemplate::new("empty", vec![]);
        assert_eq!(tmpl.average_ratio(), 1.0);
    }
}
