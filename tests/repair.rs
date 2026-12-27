use midi_flux_bridge::alignment::{check_alignment, check_bpm_compatibility};
use midi_flux_bridge::conductor::{execute_schedule, step};
use midi_flux_bridge::swing::{apply_swing, custom_template, dotted_template, triplet_template};
use midi_flux_bridge::tensor_schedule::TensorSchedule;
use midi_flux_bridge::{AgentTiming, Cadence, ConductorState, FluxOp, ScheduleError};

#[test]
fn a_missing_agent_and_nothing_at_all_are_not_aligned() {
    let one = [("a".to_string(), 1.0)];
    assert!(!check_alignment(&one, &[], 10.0).aligned);
    assert!(!check_alignment(&[], &[], 10.0).aligned);
    let empty = check_bpm_compatibility(&TensorSchedule::new(), 1000.0, 1.0).unwrap();
    assert!(!empty.aligned);
}

#[test]
fn unusable_timing_is_an_error_not_a_hang() {
    for cadence in [
        Cadence::Regular { interval_ms: 0.0 },
        Cadence::Pattern { beats: vec![] },
        Cadence::Pattern { beats: vec![0.0] },
    ] {
        let a = AgentTiming::new("a", 120.0, 0.0, 0.0, cadence);
        assert_eq!(a.beat_timestamps(10.0), Err(ScheduleError::BadValue));
    }
    let tiny = Cadence::Regular { interval_ms: 1e-9 };
    let a = AgentTiming::new("a", 120.0, 0.0, 0.0, tiny);
    assert_eq!(a.beat_timestamps(1e9), Err(ScheduleError::TooLong));
    let mut state = ConductorState::new(120.0);
    assert!(step(&mut state, &FluxOp::Wait(f64::NAN)).is_err());
}

#[test]
fn swing_and_grooves_keep_the_tempo() {
    let regular = Cadence::Regular { interval_ms: 100.0 };
    let a = AgentTiming::new("a", 120.0, 0.3, 0.0, regular);
    let want = [0.0, 130.0, 200.0, 330.0, 400.0];
    for got in [
        a.beat_timestamps(401.0).unwrap(),
        apply_swing(100.0, 0.3, 5, 0.0).unwrap(),
    ] {
        assert!(
            got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-9),
            "{got:?}"
        );
    }
    for g in [triplet_template(), dotted_template(), custom_template(0.4)] {
        assert!((g.average_ratio() - 1.0).abs() < 1e-12, "{}", g.name);
    }
}

#[test]
fn one_agent_cannot_fill_a_barrier_of_two() {
    let mut b = midi_flux_bridge::flux_bytecode::FluxBuilder::new();
    b.signal("a").signal("a").sync_barrier(2);
    let r = execute_schedule(&b.build(), 120.0).unwrap();
    assert_eq!(r.final_state.pending_barriers, 1);
}
