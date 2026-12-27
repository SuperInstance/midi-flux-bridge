//! FLUX conductor: executes FLUX timing bytecode.
//!
//! Advances time, fires signals, handles sync barriers, and processes
//! tempo changes in order.

use crate::{ConductorState, FluxOp, FluxSchedule, ScheduleError};

/// A recorded event from conductor execution.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ConductedEvent {
    pub time_ms: f64,
    pub event: ConductedEventType,
}

/// The type of event that occurred during execution.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ConductedEventType {
    Wait(f64),
    SignalFired(String),
    BarrierReached { required: usize, achieved: usize },
    TempoChanged { from: f64, to: f64 },
    CadenceSet { agent_id: String },
    Halted,
}

/// Result of executing a FLUX schedule.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ConductedResult {
    pub events: Vec<ConductedEvent>,
    pub final_state: ConductorState,
}

/// Run every op in order. Nothing is waited for in real time.
pub fn execute_schedule(
    schedule: &FluxSchedule,
    initial_bpm: f64,
) -> Result<ConductedResult, ScheduleError> {
    let mut state = ConductorState::new(initial_bpm);
    let events = schedule
        .ops
        .iter()
        .map(|op| step(&mut state, op))
        .collect::<Result<_, _>>()?;
    Ok(ConductedResult {
        events,
        final_state: state,
    })
}

/// Apply one op. A barrier does not block: it reports how many different agents
/// have signalled, and `pending_barriers` is how many are still missing.
pub fn step(state: &mut ConductorState, op: &FluxOp) -> Result<ConductedEvent, ScheduleError> {
    let event = match op {
        FluxOp::Wait(ms) => {
            let time = state.time_ms + ms;
            if !(*ms >= 0.0 && time.is_finite()) {
                return Err(ScheduleError::BadValue);
            }
            state.time_ms = time;
            ConductedEventType::Wait(*ms)
        }
        FluxOp::Signal(agent_id) => {
            for list in [&mut state.active_agents, &mut state.signaled] {
                if !list.contains(agent_id) {
                    list.push(agent_id.clone());
                }
            }
            ConductedEventType::SignalFired(agent_id.clone())
        }
        FluxOp::SyncBarrier(n) => {
            let achieved = state.signaled.len();
            state.pending_barriers = n.saturating_sub(achieved);
            if achieved >= *n {
                state.signaled.clear();
            }
            ConductedEventType::BarrierReached {
                required: *n,
                achieved,
            }
        }
        FluxOp::TempoChange(bpm) => {
            if !(bpm.is_finite() && *bpm > 0.0) {
                return Err(ScheduleError::BadValue);
            }
            let from = state.current_bpm;
            state.current_bpm = *bpm;
            ConductedEventType::TempoChanged { from, to: *bpm }
        }
        FluxOp::CadenceSet(agent_id, _) => ConductedEventType::CadenceSet {
            agent_id: agent_id.clone(),
        },
        FluxOp::Halt => ConductedEventType::Halted,
    };
    Ok(ConductedEvent {
        time_ms: state.time_ms,
        event,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FluxOp;

    #[test]
    fn test_conductor_wait_advances_time() {
        let schedule = FluxSchedule {
            ops: vec![FluxOp::Wait(250.0)],
            total_duration_ms: 250.0,
            agent_count: 0,
        };
        let result = execute_schedule(&schedule, 120.0).unwrap();
        assert_eq!(result.final_state.time_ms, 250.0);
    }

    #[test]
    fn test_conductor_signal_fires() {
        let schedule = FluxSchedule {
            ops: vec![FluxOp::Signal("agent-a".into())],
            total_duration_ms: 0.0,
            agent_count: 1,
        };
        let result = execute_schedule(&schedule, 120.0).unwrap();
        assert!(result.final_state.active_agents.contains(&"agent-a".into()));
        let fired = result
            .events
            .iter()
            .any(|e| matches!(&e.event, ConductedEventType::SignalFired(id) if id == "agent-a"));
        assert!(fired);
    }

    #[test]
    fn test_conductor_tempo_change() {
        let schedule = FluxSchedule {
            ops: vec![FluxOp::TempoChange(140.0)],
            total_duration_ms: 0.0,
            agent_count: 0,
        };
        let result = execute_schedule(&schedule, 120.0).unwrap();
        assert_eq!(result.final_state.current_bpm, 140.0);
    }

    #[test]
    fn test_conductor_sync_barrier() {
        let schedule = FluxSchedule {
            ops: vec![
                FluxOp::Signal("a1".into()),
                FluxOp::Signal("a2".into()),
                FluxOp::SyncBarrier(2),
            ],
            total_duration_ms: 0.0,
            agent_count: 2,
        };
        let result = execute_schedule(&schedule, 120.0).unwrap();
        let barrier_event = result
            .events
            .iter()
            .find(|e| matches!(&e.event, ConductedEventType::BarrierReached { .. }));
        assert!(barrier_event.is_some());
        if let Some(e) = barrier_event {
            if let ConductedEventType::BarrierReached { required, achieved } = &e.event {
                assert_eq!(*required, 2);
                assert_eq!(*achieved, 2);
            }
        }
    }

    #[test]
    fn test_conductor_halt() {
        let schedule = FluxSchedule {
            ops: vec![FluxOp::Halt],
            total_duration_ms: 0.0,
            agent_count: 0,
        };
        let result = execute_schedule(&schedule, 120.0).unwrap();
        let halted = result.events.last().unwrap();
        assert!(matches!(halted.event, ConductedEventType::Halted));
    }

    #[test]
    fn test_conductor_full_sequence() {
        let schedule = FluxSchedule {
            ops: vec![
                FluxOp::TempoChange(120.0),
                FluxOp::Wait(500.0),
                FluxOp::Signal("a1".into()),
                FluxOp::Wait(500.0),
                FluxOp::Signal("a2".into()),
                FluxOp::SyncBarrier(2),
                FluxOp::Halt,
            ],
            total_duration_ms: 1000.0,
            agent_count: 2,
        };
        let result = execute_schedule(&schedule, 100.0).unwrap();
        assert_eq!(result.final_state.time_ms, 1000.0);
        assert_eq!(result.final_state.current_bpm, 120.0);
        assert_eq!(result.final_state.active_agents.len(), 2);
        assert_eq!(result.events.len(), 7);
    }

    #[test]
    fn test_step_function() {
        let mut state = ConductorState::new(120.0);
        let e = step(&mut state, &FluxOp::Wait(100.0)).unwrap();
        assert_eq!(state.time_ms, 100.0);
        assert!(matches!(e.event, ConductedEventType::Wait(100.0)));
    }
}
