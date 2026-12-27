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
    println!(
        "Generated {} ops for {} agents",
        flux.ops.len(),
        flux.agent_count
    );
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
    assert_eq!(
        straight_template().apply(500.0, 4)?,
        [0.0, 500.0, 1000.0, 1500.0]
    );
    let _triplet = triplet_template().apply(500.0, 4)?; // long, short: 2:1
    let _swung = apply_swing(500.0, 0.3, 8, 0.0)?; // off-beats 30% late

    let expected = vec![("agent-1".into(), 500.0)];
    let actual = vec![("agent-1".into(), 505.0)];
    assert!(check_alignment(&expected, &actual, 10.0).aligned);
    assert!(!check_alignment(&expected, &[], 10.0).aligned);
    assert_eq!(detect_cumulative_drift(500.0, 501.0, 3)?, [1.0, 2.0, 3.0]);
    Ok(())
}
