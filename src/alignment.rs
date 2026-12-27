//! Agent alignment verification and drift detection.
//!
//! Checks that all agents respect timing constraints and detects drift
//! beyond a configurable tolerance.

use crate::tensor_schedule::TensorSchedule;
use crate::{ScheduleError, MAX_BEATS};

/// Result of an alignment check.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct AlignmentResult {
    pub aligned: bool,
    /// `None` when nothing was compared or some agent's drift is unknown.
    pub max_drift_ms: Option<f64>,
    pub drifts: Vec<AgentDrift>,
}

/// Drift information for a single agent.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct AgentDrift {
    pub agent_id: String,
    pub expected_time_ms: f64,
    /// `None` when the agent is missing from the actual times.
    pub actual_time_ms: Option<f64>,
    pub drift_ms: Option<f64>,
    pub within_tolerance: bool,
}

/// Compare each expected time with the actual one. An agent with no actual
/// time, or a time that is not finite, is out of tolerance. Nothing to compare
/// is not "aligned". Agents only in `actual` are not looked at.
pub fn check_alignment(
    expected: &[(String, f64)],
    actual: &[(String, f64)],
    tolerance_ms: f64,
) -> AlignmentResult {
    let drifts = expected
        .iter()
        .map(|(agent, expected_time)| {
            let actual_time = actual.iter().find(|(a, _)| a == agent).map(|(_, t)| *t);
            let drift = actual_time
                .map(|t| (t - expected_time).abs())
                .filter(|d| d.is_finite());
            AgentDrift {
                agent_id: agent.clone(),
                expected_time_ms: *expected_time,
                actual_time_ms: actual_time,
                drift_ms: drift,
                within_tolerance: drift.is_some_and(|d| d <= tolerance_ms),
            }
        })
        .collect();
    summarise(drifts)
}

fn summarise(drifts: Vec<AgentDrift>) -> AlignmentResult {
    let aligned = !drifts.is_empty() && drifts.iter().all(|d| d.within_tolerance);
    let max_drift_ms = drifts
        .iter()
        .map(|d| d.drift_ms)
        .collect::<Option<Vec<f64>>>()
        .and_then(|d| d.into_iter().reduce(f64::max));
    AlignmentResult {
        aligned,
        max_drift_ms,
        drifts,
    }
}

/// Compare how many whole beats each agent's `bpm` fits into `duration_ms`
/// with the first agent's count.
pub fn check_bpm_compatibility(
    schedule: &TensorSchedule,
    duration_ms: f64,
    tolerance_ms: f64,
) -> Result<AlignmentResult, ScheduleError> {
    if !(duration_ms.is_finite() && duration_ms >= 0.0)
        || schedule
            .agents
            .iter()
            .any(|a| !(a.bpm.is_finite() && a.bpm > 0.0))
    {
        return Err(ScheduleError::BadValue);
    }
    let Some(reference) = schedule.agents.first() else {
        return Ok(summarise(Vec::new()));
    };
    let ref_beat_ms = 60_000.0 / reference.bpm;
    let ref_beats = (duration_ms / ref_beat_ms).floor();

    let drifts = schedule
        .agents
        .iter()
        .map(|agent| {
            let agent_beats = (duration_ms / (60_000.0 / agent.bpm)).floor();
            let drift =
                Some((ref_beats - agent_beats).abs() * ref_beat_ms).filter(|d| d.is_finite());
            AgentDrift {
                agent_id: agent.agent_id.clone(),
                expected_time_ms: duration_ms,
                actual_time_ms: drift.map(|d| duration_ms - d),
                drift_ms: drift,
                within_tolerance: drift.is_some_and(|d| d <= tolerance_ms),
            }
        })
        .collect();
    Ok(summarise(drifts))
}

/// How far two tempos are apart after each of `beat_count` beats.
pub fn detect_cumulative_drift(
    expected_interval_ms: f64,
    actual_interval_ms: f64,
    beat_count: usize,
) -> Result<Vec<f64>, ScheduleError> {
    if !(expected_interval_ms - actual_interval_ms).is_finite() {
        return Err(ScheduleError::BadValue);
    }
    if beat_count > MAX_BEATS {
        return Err(ScheduleError::TooLong);
    }
    Ok((1..=beat_count)
        .map(|i| ((actual_interval_ms - expected_interval_ms) * i as f64).abs())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentTiming;
    use crate::Cadence;

    #[test]
    fn test_alignment_passes_for_on_time_agents() {
        let expected = vec![("a1".into(), 0.0), ("a2".into(), 500.0)];
        let actual = vec![("a1".into(), 0.0), ("a2".into(), 500.0)];
        let result = check_alignment(&expected, &actual, 10.0);
        assert!(result.aligned);
        assert_eq!(result.max_drift_ms.unwrap(), 0.0);
    }

    #[test]
    fn test_alignment_detects_drift() {
        let expected = vec![("a1".into(), 0.0), ("a2".into(), 500.0)];
        let actual = vec![("a1".into(), 0.0), ("a2".into(), 520.0)];
        let result = check_alignment(&expected, &actual, 10.0);
        assert!(!result.aligned);
        assert_eq!(result.max_drift_ms.unwrap(), 20.0);
    }

    #[test]
    fn test_alignment_within_tolerance() {
        let expected = vec![("a1".into(), 0.0), ("a2".into(), 500.0)];
        let actual = vec![("a1".into(), 2.0), ("a2".into(), 498.0)];
        let result = check_alignment(&expected, &actual, 10.0);
        assert!(result.aligned);
        assert!(result.max_drift_ms.unwrap() <= 10.0);
    }

    #[test]
    fn test_bpm_compatibility_same_bpm() {
        let schedule = TensorSchedule::from_agents(vec![
            AgentTiming::new(
                "a1",
                120.0,
                0.0,
                0.0,
                Cadence::Regular { interval_ms: 500.0 },
            ),
            AgentTiming::new(
                "a2",
                120.0,
                0.0,
                0.0,
                Cadence::Regular { interval_ms: 500.0 },
            ),
        ]);
        let result = check_bpm_compatibility(&schedule, 5000.0, 50.0).unwrap();
        assert!(result.aligned);
    }

    #[test]
    fn test_cumulative_drift() {
        let drifts = detect_cumulative_drift(500.0, 510.0, 5).unwrap();
        assert!((drifts[0] - 10.0).abs() < 0.01);
        assert!((drifts[4] - 50.0).abs() < 0.01);
    }

    #[test]
    fn test_alignment_single_agent() {
        let schedule = TensorSchedule::from_agents(vec![AgentTiming::new(
            "solo",
            120.0,
            0.0,
            0.0,
            Cadence::Regular { interval_ms: 500.0 },
        )]);
        let result = check_bpm_compatibility(&schedule, 5000.0, 10.0).unwrap();
        assert!(result.aligned);
    }
}
