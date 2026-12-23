use bevy_headless_sim_demo::{
    BalanceConfig, HealPolicy, build_headless_app, run_batch_parallel, run_one_in_app,
};

#[test]
fn same_seed_is_bitwise_deterministic_across_reused_and_fresh_apps() {
    let config = BalanceConfig::default();
    let policy = HealPolicy::ReactiveHoarder;

    let mut fresh_app = build_headless_app(policy, config);
    let (r_fresh, _) = run_one_in_app(&mut fresh_app, 42, policy, config, false);

    let mut reused_app = build_headless_app(policy, config);
    let _ = run_one_in_app(&mut reused_app, 999, policy, config, false);
    let (r_reused, _) = run_one_in_app(&mut reused_app, 42, policy, config, false);

    assert_eq!(r_fresh.outcome, r_reused.outcome);
    assert_eq!(r_fresh.reached_floor, r_reused.reached_floor);
    assert_eq!(r_fresh.ticks, r_reused.ticks);
    assert_eq!(r_fresh.potions_used, r_reused.potions_used);
    assert_eq!(r_fresh.potions_remaining, r_reused.potions_remaining);
    assert_eq!(r_fresh.fatal_hit_damage, r_reused.fatal_hit_damage);
}

#[test]
fn pre_boss_heal_significantly_improves_clear_rate() {
    let config = BalanceConfig::default();
    let (hoarder, _) = run_batch_parallel("hoarder", 400, HealPolicy::ReactiveHoarder, config, 4);
    let (pre_boss, _) = run_batch_parallel("pre_boss", 400, HealPolicy::PreBossHeal, config, 4);

    assert!(
        pre_boss.clear_rate_pct > hoarder.clear_rate_pct + 10.0,
        "Expected PreBossHeal ({:.2}%) to beat ReactiveHoarder ({:.2}%) by >10 pts",
        pre_boss.clear_rate_pct,
        hoarder.clear_rate_pct
    );
}
