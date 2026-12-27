# Changelog

## 0.2.0

- An agent missing from the actual times counted as perfectly aligned; it is now out of tolerance.
- A zero interval looped forever and an empty pattern divided by zero; both are errors.
- Swing pushed every later beat back; only the off-beat moves now.
- The triplet, dotted and custom groove templates played at double tempo.
- A barrier counts different agents, also in `step`.
- Scheduling and checking functions return `Result<_, ScheduleError>`; unknown drifts and ratios are `None`.
