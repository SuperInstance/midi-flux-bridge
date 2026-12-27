# midi-flux-bridge

Bridges **tensor-midi timing schedules** to **FLUX coordination bytecode**. Each agent's beat timing becomes a list of coordination instructions.

## Overview

`midi-flux-bridge` converts multi-agent timing schedules (a list of agents, each with BPM, swing, offset and cadence) into an instruction list that a conductor replays. The cadence sets the beat times; BPM sets the tempo op and the compatibility check. No tensor arithmetic happens here, and nothing waits in real time.

## Modules

| Module | Description |
|---|---|
| [`tensor_schedule`] | Per-agent timing. Each agent gets BPM, swing, offset, cadence. |
| [`flux_bytecode`] | Generate FLUX timing instructions: `WAIT(ms)`, `SIGNAL(agent_id)`, `SYNC_BARRIER(n_agents)`, `TEMPO_CHANGE(bpm)`, `CADENCE_SET(pattern)`. |
| [`bridge`] | Core bridge: `TensorSchedule → Vec<FluxOp>`. One cycle of each cadence, merged into one instruction list. |
| [`conductor`] | Execute FLUX timing bytecode: advance time, record signals, report sync barriers (they do not block), tempo changes. |
| [`swing`] | Swing timing computation: off-beat delay ratio, groove templates (straight, triplet, dotted, custom). |
| [`alignment`] | Agent alignment verification: check that all agents respect timing constraints. Detect drift beyond tolerance. |

## Core Types

```text
struct AgentTiming {
    agent_id: String,
    bpm: f64,
    swing: f64,
    offset_ms: f64,
    cadence: Cadence,
}

enum Cadence {
    Regular { interval_ms: f64 },
    Pattern { beats: Vec<f64> },
    Reactive { min_gap_ms: f64 },
}

enum FluxOp {
    Wait(f64),
    Signal(String),
    SyncBarrier(usize),
    TempoChange(f64),
    CadenceSet(String, Cadence),
    Halt,
}

struct FluxSchedule {
    ops: Vec<FluxOp>,
    total_duration_ms: f64,
    agent_count: usize,
}

struct ConductorState {
    time_ms: f64,
    active_agents: Vec<String>,
    pending_barriers: usize,
    current_bpm: f64,
}
```

## Install

```sh
cargo add midi-flux-bridge
```

## Quick Start

```rust
use midi_flux_bridge::alignment::{check_alignment, detect_cumulative_drift};
use midi_flux_bridge::bridge::bridge_schedule;
use midi_flux_bridge::conductor::execute_schedule;
use midi_flux_bridge::flux_bytecode::FluxBuilder;
use midi_flux_bridge::swing::{apply_swing, straight_template, triplet_template};
use midi_flux_bridge::tensor_schedule::TensorSchedule;
use midi_flux_bridge::{AgentTiming, Cadence, ScheduleError};

fn main() -> Result<(), ScheduleError> {
    let regular = Cadence::Regular { interval_ms: 500.0 };
    let schedule = TensorSchedule::from_agents(vec![
        AgentTiming::new("voice-1", 120.0, 0.0, 0.0, regular.clone()),
        AgentTiming::new("voice-2", 120.0, 0.3, 250.0, regular),
    ]);

    // Turn it into instructions, then replay them.
    let flux = bridge_schedule(&schedule)?;
    println!("Generated {} ops for {} agents", flux.ops.len(), flux.agent_count);
    for event in &execute_schedule(&flux, 120.0)?.events {
        println!("{:?} @ {}ms", event.event, event.time_ms);
    }

    // Or build the instructions by hand.
    let mut builder = FluxBuilder::new();
    builder
        .tempo_change(140.0)
        .sync_barrier(1)
        .wait(428.57)
        .signal("drums")
        .halt();
    let _manual = builder.build();

    // Groove templates keep the average tempo; swing delays every second beat.
    assert_eq!(straight_template().apply(500.0, 4)?, [0.0, 500.0, 1000.0, 1500.0]);
    let _triplet = triplet_template().apply(500.0, 4)?; // long, short: 2:1
    let _swung = apply_swing(500.0, 0.3, 8, 0.0)?; // off-beats 30% late

    let expected = vec![("agent-1".into(), 500.0)];
    let actual = vec![("agent-1".into(), 505.0)];
    assert!(check_alignment(&expected, &actual, 10.0).aligned);
    assert!(!check_alignment(&expected, &[], 10.0).aligned);
    assert_eq!(detect_cumulative_drift(500.0, 501.0, 3)?, [1.0, 2.0, 3.0]);
    Ok(())
}
```

## Pipeline

```text
TensorSchedule (agent × time_slot × params)
        │
        ▼
    bridge_schedule()
        │
        ▼
    FluxSchedule (Vec<FluxOp>)
        │
        ▼
    execute_schedule()
        │
        ▼
    ConductedResult (Vec<ConductedEvent> + final state)
```

## Serde Support

The schedule, instruction, event and alignment result types derive `Serialize` and `Deserialize`.

## Testing

```bash
cargo test
```

## Version history

See [CHANGELOG.md](CHANGELOG.md). Current release: see crates.io.

## Installation

```toml
[dependencies]
midi-flux-bridge = "0.2"
```

## Limitations

This is a 0.x research-grade crate: the API may change between minor versions, and it has not been independently audited. Where results are numerical, they are computed in floating point with tolerances, so validate against your own references before relying on them in production.

## Links

- API docs: https://docs.rs/midi-flux-bridge
- crates.io: https://crates.io/crates/midi-flux-bridge

## License

MIT
