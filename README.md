# bevy-headless-sim-demo

Minimal, deterministic **Bevy 0.20.1** headless simulation harness that runs **10,000 combat runs** in a fraction of a second using `MinimalPlugins`, `TimeUpdateStrategy::ManualDuration`, reusable `App` instances, and `std::thread::scope`.

## Quick Start

```bash
# Run determinism & balance invariant tests
cargo test

# Run 10,000-seed x 3-scenario benchmark + App reuse comparison (release mode)
cargo run --release

# Replay a specific seed tick-by-tick
cargo run --release -- --replay-seed 42
cargo run --release -- --replay-seed 42 --pre-boss-heal
```

## What It Demonstrates

1. **Zero-render ECS rules (`default-features = false`)**: `CombatRulesPlugin` runs directly on `MinimalPlugins` without windowing, GPU, or audio dependencies.
2. **Deterministic stepping**: `TimeUpdateStrategy::ManualDuration(50ms)` + seeded `SplitMix64` resource ensures identical outcomes across platforms and thread counts.
3. **App reuse vs `App::new()` per run**: Benchmarks rebuilding `App`/schedules every run against resetting entities/resources inside one `App` per worker thread.
4. **Balance diagnostics**: Compares a potion-hoarding policy (`ReactiveHoarder`), a pre-boss healing policy (`PreBossHeal`), and a numeric boss burst nerf (`1.65x` vs `2.2x`) across 10,000 seeds.
