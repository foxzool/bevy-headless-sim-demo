use std::{fs, path::Path, time::Instant};

use bevy_headless_sim_demo::{
    BalanceConfig, BatchSummary, HealPolicy, build_headless_app, run_batch_direct_schedule,
    run_batch_parallel, run_one_in_app,
};
use serde::Serialize;

#[derive(Serialize)]
struct PerfComparison {
    new_app_per_run_count: usize,
    new_app_per_run_ms: f64,
    new_app_runs_per_sec: f64,
    reused_app_single_thread_count: usize,
    reused_app_single_thread_ms: f64,
    reused_app_single_thread_runs_per_sec: f64,
    reused_app_parallel_threads: usize,
    reused_app_parallel_count: usize,
    reused_app_parallel_ms: f64,
    reused_app_parallel_runs_per_sec: f64,
    direct_schedule_parallel_ms: f64,
    direct_schedule_parallel_runs_per_sec: f64,
    reuse_speedup_single_thread: f64,
    reuse_speedup_parallel: f64,
    direct_schedule_speedup: f64,
}

#[derive(Serialize)]
struct FullReport {
    bevy_version: &'static str,
    runs_per_scenario: usize,
    cpu_threads: usize,
    scenarios: Vec<BatchSummary>,
    perf: PerfComparison,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if let Some(pos) = args.iter().position(|a| a == "--replay-seed") {
        let seed: u64 = args
            .get(pos + 1)
            .and_then(|s| s.parse().ok())
            .expect("Provide a numeric seed after --replay-seed");
        let policy = if args.iter().any(|a| a == "--pre-boss-heal") {
            HealPolicy::PreBossHeal
        } else {
            HealPolicy::ReactiveHoarder
        };
        let mut app = build_headless_app(policy, BalanceConfig::default());
        let (res, lines) = run_one_in_app(&mut app, seed, policy, BalanceConfig::default(), true);
        println!("=== Replay seed={seed} policy={policy:?} ===");
        for line in lines {
            println!("{line}");
        }
        println!("Result: {res:?}");
        return;
    }

    let runs: usize = 10_000;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    // 1) Three balance scenarios (10,000 deterministic runs each, parallel reusable App)
    let (hoarder, _) = run_batch_parallel(
        "Baseline (ReactiveHoarder)",
        runs,
        HealPolicy::ReactiveHoarder,
        BalanceConfig::default(),
        threads,
    );
    let (pre_boss, _) = run_batch_parallel(
        "Policy Fix (PreBossHeal)",
        runs,
        HealPolicy::PreBossHeal,
        BalanceConfig::default(),
        threads,
    );
    let (tuned_boss, _) = run_batch_parallel(
        "Numeric Fix (Boss Heavy 1.65x + Hoarder)",
        runs,
        HealPolicy::ReactiveHoarder,
        BalanceConfig::tuned_boss(),
        threads,
    );

    // 2) Architecture benchmark: fresh App::new() per run vs reused App (single-thread vs parallel)
    let fresh_count = 500usize;
    let t_fresh = Instant::now();
    for seed in 0..fresh_count {
        let mut app = build_headless_app(HealPolicy::ReactiveHoarder, BalanceConfig::default());
        let _ = run_one_in_app(
            &mut app,
            seed as u64,
            HealPolicy::ReactiveHoarder,
            BalanceConfig::default(),
            false,
        );
    }
    let fresh_ms = t_fresh.elapsed().as_secs_f64() * 1000.0;
    let fresh_rps = fresh_count as f64 / (fresh_ms / 1000.0);

    let (st_summary, _) = run_batch_parallel(
        "Single-Thread Reused App",
        runs,
        HealPolicy::ReactiveHoarder,
        BalanceConfig::default(),
        1,
    );
    let (direct_summary, _) = run_batch_direct_schedule(
        "Direct World+Schedule",
        runs,
        HealPolicy::ReactiveHoarder,
        BalanceConfig::default(),
        threads,
    );
    assert_eq!(
        direct_summary.victories, hoarder.victories,
        "Direct Schedule runner must match App runner bitwise"
    );

    let st_rps = runs as f64 / (st_summary.elapsed_ms / 1000.0);
    let mt_rps = runs as f64 / (hoarder.elapsed_ms / 1000.0);
    let direct_rps = runs as f64 / (direct_summary.elapsed_ms / 1000.0);

    let perf = PerfComparison {
        new_app_per_run_count: fresh_count,
        new_app_per_run_ms: fresh_ms,
        new_app_runs_per_sec: fresh_rps,
        reused_app_single_thread_count: runs,
        reused_app_single_thread_ms: st_summary.elapsed_ms,
        reused_app_single_thread_runs_per_sec: st_rps,
        reused_app_parallel_threads: threads,
        reused_app_parallel_count: runs,
        reused_app_parallel_ms: hoarder.elapsed_ms,
        reused_app_parallel_runs_per_sec: mt_rps,
        direct_schedule_parallel_ms: direct_summary.elapsed_ms,
        direct_schedule_parallel_runs_per_sec: direct_rps,
        reuse_speedup_single_thread: st_rps / fresh_rps,
        reuse_speedup_parallel: mt_rps / fresh_rps,
        direct_schedule_speedup: direct_rps / fresh_rps,
    };

    println!("\n=== Bevy 0.20.1 Headless Balance Simulation ({runs} runs x 3 scenarios, {threads} threads) ===");
    for s in [&hoarder, &pre_boss, &tuned_boss] {
        println!(
            "- {:<40} | clear={:>5.2}% | avg_floor={:>5.2} | potions_left_on_death={:>4.2} | boss_heavy_deaths={:>5.1}% | {:>6.1} ms",
            s.label,
            s.clear_rate_pct,
            s.avg_floor_reached,
            s.avg_potions_left_on_death,
            s.boss_heavy_death_share_pct,
            s.elapsed_ms
        );
        println!("  deaths_by_floor (1..12): {:?}", s.deaths_by_floor);
    }

    println!("\n=== App Architecture Throughput Benchmark ===");
    println!(
        "- App::new() per run ({fresh_count} runs): {:>7.1} ms ({:>8.1} runs/s)",
        perf.new_app_per_run_ms, perf.new_app_runs_per_sec
    );
    println!(
        "- Reused App, 1 thread ({runs} runs): {:>7.1} ms ({:>8.1} runs/s, {:.1}x)",
        perf.reused_app_single_thread_ms,
        perf.reused_app_single_thread_runs_per_sec,
        perf.reuse_speedup_single_thread
    );
    println!(
        "- Reused App, {threads} threads ({runs} runs): {:>7.1} ms ({:>8.1} runs/s, {:.1}x)",
        perf.reused_app_parallel_ms,
        perf.reused_app_parallel_runs_per_sec,
        perf.reuse_speedup_parallel
    );
    println!(
        "- Direct World+Schedule, {threads} threads ({runs} runs): {:>7.1} ms ({:>8.1} runs/s, {:.1}x)",
        perf.direct_schedule_parallel_ms,
        perf.direct_schedule_parallel_runs_per_sec,
        perf.direct_schedule_speedup
    );

    let report = FullReport {
        bevy_version: "0.20.1",
        runs_per_scenario: runs,
        cpu_threads: threads,
        scenarios: vec![hoarder, pre_boss, tuned_boss],
        perf,
    };

    let out_dir = Path::new("results");
    fs::create_dir_all(out_dir).expect("create results dir");
    let out_path = out_dir.join("sim_summary.json");
    fs::write(&out_path, serde_json::to_string_pretty(&report).unwrap())
        .expect("write sim_summary.json");
    println!("\nSaved JSON summary to {}", out_path.display());
}
