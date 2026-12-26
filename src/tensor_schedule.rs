//! Tensor-midi-style timing schedule import.
//!
//! Models agent × time_slot × params as a timing schedule where each agent
//! receives BPM, swing, offset, and cadence parameters derived from tensor
//! contraction results.

use crate::{AgentTiming, Cadence, ScheduleError, MAX_BEATS};

/// A complete timing schedule for multiple agents, derived from tensor contractions.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct TensorSchedule {
    pub agents: Vec<AgentTiming>,
}

impl TensorSchedule {
    /// Create an empty schedule.
    pub fn new() -> Self {
        Self {
            agents: Vec::new(),
        }
    }

    /// Create a schedule from a list of agent timings.
    pub fn from_agents(agents: Vec<AgentTiming>) -> Self {
        Self { agents }
    }

    /// Add an agent timing entry.
    pub fn add_agent(&mut self, timing: AgentTiming) {
        self.agents.push(timing);
    }

    /// Get the number of agents in the schedule.
    pub fn agent_count(&self) -> usize {
        self.agents.len()
    }

    /// Look up an agent by ID.
    pub fn get_agent(&self, agent_id: &str) -> Option<&AgentTiming> {
        self.agents.iter().find(|a| a.agent_id == agent_id)
    }

    /// Get the maximum BPM across all agents.
    pub fn max_bpm(&self) -> Option<f64> {
        self.agents.iter().map(|a| a.bpm).reduce(f64::max)
    }

    /// Get the minimum BPM across all agents.
    pub fn min_bpm(&self) -> Option<f64> {
        self.agents.iter().map(|a| a.bpm).reduce(f64::min)
    }

    /// Total duration spanned by all agent cadences (max end time).
    pub fn total_duration_ms(&self) -> f64 {
        self.agents
            .iter()
            .map(|a| a.offset_ms + a.cadence_duration_ms())
            .fold(0.0, f64::max)
    }
}

impl Default for TensorSchedule {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentTiming {
    /// Create a new agent timing with the given parameters.
    pub fn new(
        agent_id: impl Into<String>,
        bpm: f64,
        swing: f64,
        offset_ms: f64,
        cadence: Cadence,
    ) -> Self {
        Self {
            agent_id: agent_id.into(),
            bpm,
            swing,
            offset_ms,
            cadence,
        }
    }

    /// Compute the total duration of this agent's cadence pattern.
    pub fn cadence_duration_ms(&self) -> f64 {
        match &self.cadence {
            Cadence::Regular { interval_ms } => *interval_ms,
            Cadence::Pattern { beats } => beats.iter().sum(),
            Cadence::Reactive { min_gap_ms } => *min_gap_ms,
        }
    }

    /// Compute the beat interval in ms for this agent at its BPM.
    pub fn beat_interval_ms(&self) -> f64 {
        60_000.0 / self.bpm
    }

    /// Check that every number can be scheduled: `bpm` above 0, `swing` in
    /// `0..1`, `offset_ms` at least 0, intervals above 0.
    pub fn check(&self) -> Result<(), ScheduleError> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let cadence_ok = match &self.cadence {
            Cadence::Regular { interval_ms } => positive(*interval_ms),
            Cadence::Pattern { beats } => !beats.is_empty() && beats.iter().all(|&b| positive(b)),
            Cadence::Reactive { min_gap_ms } => min_gap_ms.is_finite() && *min_gap_ms >= 0.0,
        };
        let ok = cadence_ok
            && positive(self.bpm)
            && (0.0..1.0).contains(&self.swing)
            && self.offset_ms.is_finite()
            && self.offset_ms >= 0.0;
        ok.then_some(()).ok_or(ScheduleError::BadValue)
    }

    /// Beat times before `duration_ms`. Every second beat is late by `swing`
    /// times the interval before it; the others stay on the grid. The cadence
    /// sets the times; `bpm` does not. A reactive agent gets one beat.
    pub fn beat_timestamps(&self, duration_ms: f64) -> Result<Vec<f64>, ScheduleError> {
        self.check()?;
        if !duration_ms.is_finite() {
            return Err(ScheduleError::BadValue);
        }
        let pattern = match &self.cadence {
            Cadence::Regular { interval_ms } => std::slice::from_ref(interval_ms),
            Cadence::Pattern { beats } => beats.as_slice(),
            Cadence::Reactive { .. } => {
                return Ok((self.offset_ms < duration_ms)
                    .then_some(self.offset_ms)
                    .into_iter()
                    .collect())
            }
        };
        let mut out = Vec::new();
        let mut grid = self.offset_ms;
        let mut late = 0.0;
        for i in 0.. {
            let t = grid + if i % 2 == 1 { late } else { 0.0 };
            if t >= duration_ms {
                break;
            }
            if out.len() == MAX_BEATS {
                return Err(ScheduleError::TooLong);
            }
            out.push(t);
            let interval = pattern[i % pattern.len()];
            grid += interval;
            late = self.swing * interval;
        }
        Ok(out)
    }
}
