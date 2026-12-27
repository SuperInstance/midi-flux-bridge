//! # midi-flux-bridge
//!
//! Bridges tensor-midi timing schedules to FLUX coordination bytecode.
//! Agent dialogue timing computed as tensor contractions becomes executable
//! coordination instructions.
//!
//! ## Modules
//!
//! - [`tensor_schedule`] — Import tensor-midi-style timing schedules
//! - [`flux_bytecode`] — Generate FLUX timing instructions
//! - [`bridge`] — Core bridge: TensorSchedule → Vec<FluxOp>
//! - [`conductor`] — Execute FLUX timing bytecode
//! - [`swing`] — Swing timing computation and groove templates
//! - [`alignment`] — Agent alignment verification and drift detection
//!
//! # Example
//!
//! ```
//! use midi_flux_bridge::alignment::{check_alignment, detect_cumulative_drift};
//! use midi_flux_bridge::bridge::bridge_schedule;
//! use midi_flux_bridge::conductor::execute_schedule;
//! use midi_flux_bridge::flux_bytecode::FluxBuilder;
//! use midi_flux_bridge::swing::{apply_swing, straight_template, triplet_template};
//! use midi_flux_bridge::tensor_schedule::TensorSchedule;
//! use midi_flux_bridge::{AgentTiming, Cadence, ScheduleError};
//!
//! fn main() -> Result<(), ScheduleError> {
//!     let regular = Cadence::Regular { interval_ms: 500.0 };
//!     let schedule = TensorSchedule::from_agents(vec![
//!         AgentTiming::new("voice-1", 120.0, 0.0, 0.0, regular.clone()),
//!         AgentTiming::new("voice-2", 120.0, 0.3, 250.0, regular),
//!     ]);
//!
//!     // Turn it into instructions, then replay them.
//!     let flux = bridge_schedule(&schedule)?;
//!     println!(
//!         "Generated {} ops for {} agents",
//!         flux.ops.len(),
//!         flux.agent_count
//!     );
//!     for event in &execute_schedule(&flux, 120.0)?.events {
//!         println!("{:?} @ {}ms", event.event, event.time_ms);
//!     }
//!
//!     // Or build the instructions by hand.
//!     let mut builder = FluxBuilder::new();
//!     builder
//!         .tempo_change(140.0)
//!         .sync_barrier(1)
//!         .wait(428.57)
//!         .signal("drums")
//!         .halt();
//!     let _manual = builder.build();
//!
//!     // Groove templates keep the average tempo; swing delays every second beat.
//!     assert_eq!(
//!         straight_template().apply(500.0, 4)?,
//!         [0.0, 500.0, 1000.0, 1500.0]
//!     );
//!     let _triplet = triplet_template().apply(500.0, 4)?; // long, short: 2:1
//!     let _swung = apply_swing(500.0, 0.3, 8, 0.0)?; // off-beats 30% late
//!
//!     let expected = vec![("agent-1".into(), 500.0)];
//!     let actual = vec![("agent-1".into(), 505.0)];
//!     assert!(check_alignment(&expected, &actual, 10.0).aligned);
//!     assert!(!check_alignment(&expected, &[], 10.0).aligned);
//!     assert_eq!(detect_cumulative_drift(500.0, 501.0, 3)?, [1.0, 2.0, 3.0]);
//!     Ok(())
//! }
//! ```
//!

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

/// Most beats or events any one call produces.
pub const MAX_BEATS: usize = 1_000_000;

/// Input that cannot be scheduled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleError {
    /// A time, tempo, swing or ratio is NaN, infinite or out of range, or a
    /// pattern is empty.
    BadValue,
    /// The result would have more than [`MAX_BEATS`] entries.
    TooLong,
}

impl std::fmt::Display for ScheduleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::BadValue => "a value is missing or out of range",
            Self::TooLong => "too many beats",
        })
    }
}

impl std::error::Error for ScheduleError {}

pub mod alignment;
pub mod bridge;
pub mod conductor;
pub mod flux_bytecode;
pub mod swing;
pub mod tensor_schedule;

use serde::{Deserialize, Serialize};

/// Timing parameters for a single agent in the coordination schedule.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentTiming {
    pub agent_id: String,
    pub bpm: f64,
    pub swing: f64,
    pub offset_ms: f64,
    pub cadence: Cadence,
}

/// Cadence pattern for an agent's timing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Cadence {
    /// Regular fixed interval in milliseconds.
    Regular { interval_ms: f64 },
    /// Custom beat pattern where each value is a duration in ms.
    Pattern { beats: Vec<f64> },
    /// Reactive timing with a minimum gap between responses.
    Reactive { min_gap_ms: f64 },
}

/// A single FLUX timing instruction.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum FluxOp {
    /// Wait for the specified duration in milliseconds.
    Wait(f64),
    /// Signal a specific agent to act.
    Signal(String),
    /// Synchronization barrier; block until `n` agents have signaled.
    SyncBarrier(usize),
    /// Change the tempo to a new BPM.
    TempoChange(f64),
    /// Set the cadence for a named agent.
    CadenceSet(String, Cadence),
    /// Halt execution.
    Halt,
}

/// A complete FLUX schedule with metadata.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FluxSchedule {
    pub ops: Vec<FluxOp>,
    pub total_duration_ms: f64,
    pub agent_count: usize,
}

/// Mutable state of the FLUX conductor during execution.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConductorState {
    pub time_ms: f64,
    pub active_agents: Vec<String>,
    pub pending_barriers: usize,
    pub current_bpm: f64,
    /// Agents that have signalled since the last barrier that was reached.
    #[serde(default)]
    pub signaled: Vec<String>,
}

impl ConductorState {
    /// Create a new conductor state at time zero with the given BPM.
    pub fn new(bpm: f64) -> Self {
        Self {
            time_ms: 0.0,
            active_agents: Vec::new(),
            pending_barriers: 0,
            current_bpm: bpm,
            signaled: Vec::new(),
        }
    }
}

impl FluxSchedule {
    /// Create an empty schedule.
    pub fn empty() -> Self {
        Self {
            ops: Vec::new(),
            total_duration_ms: 0.0,
            agent_count: 0,
        }
    }
}

impl Default for FluxSchedule {
    fn default() -> Self {
        Self::empty()
    }
}

impl Default for ConductorState {
    fn default() -> Self {
        Self::new(120.0)
    }
}
