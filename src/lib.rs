use std::time::Duration;

use bevy::{
    MinimalPlugins,
    prelude::*,
    state::app::StatesPlugin,
    time::TimeUpdateStrategy,
};
use serde::Serialize;

/// Fixed logical tick rate for deterministic simulation (20 Hz).
pub const SIM_DT: Duration = Duration::from_millis(50);
pub const MAX_FLOORS: u32 = 12;
pub const MAX_TICKS_PER_RUN: u32 = 20_000;

/// Player AI / healing policy under test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Resource)]
pub enum HealPolicy {
    /// Hoards potions until HP drops below 30%; never heals before entering a boss floor.
    ReactiveHoarder,
    /// Tops up before boss floors (4/8/12) when HP < 80%, and heals in combat when HP < 50%.
    PreBossHeal,
}

/// Tunable balance parameters for the 12-floor dungeon.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Resource)]
pub struct BalanceConfig {
    pub boss_heavy_multiplier: f32,
    pub player_base_hp: i32,
    pub player_base_atk: i32,
    pub potion_heal: i32,
    pub starting_potions: u32,
    pub max_potions: u32,
    pub potion_drop_chance: f32,
}

impl Default for BalanceConfig {
    fn default() -> Self {
        Self {
            boss_heavy_multiplier: 2.2,
            player_base_hp: 120,
            player_base_atk: 19,
            potion_heal: 55,
            starting_potions: 4,
            max_potions: 8,
            potion_drop_chance: 0.78,
        }
    }
}

impl BalanceConfig {
    /// Tuned variant: lowers boss telegraphed burst multiplier from 2.2x to 1.65x.
    pub fn tuned_boss() -> Self {
        Self {
            boss_heavy_multiplier: 1.65,
            ..Self::default()
        }
    }
}

/// Zero-dependency deterministic PRNG (SplitMix64) stored as a Bevy Resource.
#[derive(Debug, Clone, Copy, Resource)]
pub struct SimRng {
    state: u64,
}

impl SimRng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_add(0x9E37_79B9_7F4A_7C15),
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    pub fn range_i32(&mut self, low: i32, high_inclusive: i32) -> i32 {
        let span = (high_inclusive - low + 1) as u64;
        low + (self.next_u64() % span) as i32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub enum RunOutcome {
    #[default]
    Running,
    Victory,
    Defeat,
}

#[derive(Debug, Clone, Resource, Default)]
pub struct RunTrace {
    pub enabled: bool,
    pub lines: Vec<String>,
}

impl RunTrace {
    fn log(&mut self, msg: impl Into<String>) {
        if self.enabled {
            self.lines.push(msg.into());
        }
    }
}

#[derive(Debug, Clone, Resource)]
pub struct RunState {
    pub seed: u64,
    pub floor: u32,
    pub ticks: u32,
    pub potions_used: u32,
    pub outcome: RunOutcome,
    pub fatal_hit_damage: i32,
    pub died_to_boss_heavy: bool,
}

impl RunState {
    pub fn fresh(seed: u64) -> Self {
        Self {
            seed,
            floor: 1,
            ticks: 0,
            potions_used: 0,
            outcome: RunOutcome::Running,
            fatal_hit_damage: 0,
            died_to_boss_heavy: false,
        }
    }
}

#[derive(Component, Debug, Clone, Copy)]
pub struct Player;

#[derive(Component, Debug, Clone, Copy)]
pub struct Enemy {
    pub is_boss: bool,
    pub turn_counter: u32,
    pub charging_heavy: bool,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct CombatStats {
    pub hp: i32,
    pub max_hp: i32,
    pub attack: i32,
    pub cooldown_secs: f32,
    pub timer_secs: f32,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct PotionBelt {
    pub count: u32,
    pub heal_amount: i32,
    pub max_count: u32,
}

/// Shared gameplay rules plugin. Identical systems run in headless batch mode and windowed mode.
pub struct CombatRulesPlugin;

impl Plugin for CombatRulesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                tick_counter,
                pre_combat_potion_system,
                combat_step_system,
                floor_transition_system,
            )
                .chain(),
        );
    }
}

fn is_boss_floor(floor: u32) -> bool {
    floor % 4 == 0
}

fn spawn_enemy_for_floor(
    commands: &mut Commands,
    floor: u32,
    rng: &mut SimRng,
) {
    let boss = is_boss_floor(floor);
    let variance = rng.range_i32(-3, 4);
    let (hp, atk, cd) = if boss {
        let tier = floor / 4; // 1, 2, 3
        (
            110 + (tier as i32) * 76 + variance * 4,
            16 + (tier as i32) * 9,
            1.02,
        )
    } else {
        (
            44 + (floor as i32) * 8 + variance * 2,
            7 + ((floor as i32) * 3) / 2,
            1.02,
        )
    };

    commands.spawn((
        Enemy {
            is_boss: boss,
            turn_counter: 0,
            charging_heavy: false,
        },
        CombatStats {
            hp,
            max_hp: hp,
            attack: atk,
            cooldown_secs: cd,
            timer_secs: cd * 0.6,
        },
    ));
}

fn tick_counter(mut state: ResMut<RunState>) {
    if state.outcome != RunOutcome::Running {
        return;
    }
    state.ticks += 1;
    if state.ticks >= MAX_TICKS_PER_RUN {
        state.outcome = RunOutcome::Defeat;
    }
}

fn pre_combat_potion_system(
    policy: Res<HealPolicy>,
    mut state: ResMut<RunState>,
    mut trace: ResMut<RunTrace>,
    mut player_q: Query<(&mut CombatStats, &mut PotionBelt), With<Player>>,
    enemy_q: Query<&Enemy>,
) {
    if state.outcome != RunOutcome::Running {
        return;
    }
    let Ok((mut stats, mut belt)) = player_q.single_mut() else {
        return;
    };
    let in_boss = enemy_q.iter().next().is_some_and(|e| e.is_boss);
    let hp_ratio = stats.hp as f32 / stats.max_hp as f32;

    let should_drink = match *policy {
        HealPolicy::ReactiveHoarder => hp_ratio < 0.30,
        HealPolicy::PreBossHeal => {
            if in_boss {
                hp_ratio < 0.72
            } else {
                hp_ratio < 0.50
            }
        }
    };

    if should_drink && belt.count > 0 && stats.hp < stats.max_hp {
        let before = stats.hp;
        stats.hp = (stats.hp + belt.heal_amount).min(stats.max_hp);
        belt.count -= 1;
        state.potions_used += 1;
        trace.log(format!(
            "[Floor {:>2} t={:>4}] Player drinks potion ({} -> {} HP, left={})",
            state.floor, state.ticks, before, stats.hp, belt.count
        ));
    }
}

fn combat_step_system(
    time: Res<Time>,
    config: Res<BalanceConfig>,
    mut rng: ResMut<SimRng>,
    mut state: ResMut<RunState>,
    mut trace: ResMut<RunTrace>,
    mut player_q: Query<&mut CombatStats, (With<Player>, Without<Enemy>)>,
    mut enemy_q: Query<(&mut Enemy, &mut CombatStats), Without<Player>>,
) {
    if state.outcome != RunOutcome::Running {
        return;
    }
    let Ok(mut p_stats) = player_q.single_mut() else {
        return;
    };
    let Ok((mut enemy, mut e_stats)) = enemy_q.single_mut() else {
        return;
    };

    let dt = time.delta_secs();
    p_stats.timer_secs -= dt;
    e_stats.timer_secs -= dt;

    // Player attack
    if p_stats.timer_secs <= 0.0 && e_stats.hp > 0 {
        p_stats.timer_secs += p_stats.cooldown_secs;
        let crit = rng.next_f32() < 0.18;
        let jitter = rng.range_i32(-2, 2);
        let raw = (p_stats.attack + jitter).max(1);
        let dmg = if crit { (raw as f32 * 1.5) as i32 } else { raw };
        e_stats.hp -= dmg;
        trace.log(format!(
            "[Floor {:>2} t={:>4}] Player hits {} for {} dmg{} (enemy HP={})",
            state.floor,
            state.ticks,
            if enemy.is_boss { "BOSS" } else { "enemy" },
            dmg,
            if crit { " CRIT" } else { "" },
            e_stats.hp.max(0)
        ));
    }

    // Enemy attack (only if still alive)
    if e_stats.hp > 0 && e_stats.timer_secs <= 0.0 {
        e_stats.timer_secs += e_stats.cooldown_secs;
        enemy.turn_counter += 1;

        let jitter = rng.range_i32(-3, 5);
        let base = (e_stats.attack + jitter).max(1);
        let enemy_crit = rng.next_f32() < 0.12;
        let (dmg, was_heavy) = if enemy.is_boss && enemy.charging_heavy {
            enemy.charging_heavy = false;
            ((base as f32 * config.boss_heavy_multiplier).round() as i32, true)
        } else if enemy.is_boss && enemy.turn_counter % 3 == 2 {
            // Boss spends this beat telegraphing a heavy slam for next hit.
            enemy.charging_heavy = true;
            trace.log(format!(
                "[Floor {:>2} t={:>4}] BOSS telegraphs HEAVY SLAM!",
                state.floor, state.ticks
            ));
            (0, false)
        } else if enemy_crit {
            ((base as f32 * 1.45).round() as i32, false)
        } else {
            (base, false)
        };

        if dmg > 0 {
            p_stats.hp -= dmg;
            trace.log(format!(
                "[Floor {:>2} t={:>4}] {} hits player for {} dmg{} (player HP={})",
                state.floor,
                state.ticks,
                if enemy.is_boss { "BOSS" } else { "Enemy" },
                dmg,
                if was_heavy { " [HEAVY]" } else { "" },
                p_stats.hp.max(0)
            ));

            if p_stats.hp <= 0 {
                state.outcome = RunOutcome::Defeat;
                state.fatal_hit_damage = dmg;
                state.died_to_boss_heavy = was_heavy;
            }
        }
    }
}

fn floor_transition_system(
    mut commands: Commands,
    config: Res<BalanceConfig>,
    mut rng: ResMut<SimRng>,
    mut state: ResMut<RunState>,
    mut trace: ResMut<RunTrace>,
    mut player_q: Query<(&mut CombatStats, &mut PotionBelt), (With<Player>, Without<Enemy>)>,
    enemy_q: Query<(Entity, &CombatStats), (With<Enemy>, Without<Player>)>,
) {
    if state.outcome != RunOutcome::Running {
        return;
    }
    let Ok((enemy_entity, e_stats)) = enemy_q.single() else {
        return;
    };
    if e_stats.hp > 0 {
        return;
    }

    commands.entity(enemy_entity).despawn();

    if state.floor >= MAX_FLOORS {
        state.outcome = RunOutcome::Victory;
        trace.log(format!(
            "[Floor {:>2} t={:>4}] VICTORY! Cleared all {} floors.",
            state.floor, state.ticks, MAX_FLOORS
        ));
        return;
    }

    // Advance floor & grant modest progression + potion drop
    state.floor += 1;
    if let Ok((mut p_stats, mut belt)) = player_q.single_mut() {
        p_stats.max_hp += 10;
        p_stats.hp = (p_stats.hp + 14).min(p_stats.max_hp);
        p_stats.attack += 3;
        if rng.next_f32() < config.potion_drop_chance && belt.count < belt.max_count {
            belt.count += 1;
        }
        trace.log(format!(
            "[Floor {:>2} t={:>4}] Entered floor {} (HP={}/{}, ATK={}, potions={})",
            state.floor, state.ticks, state.floor, p_stats.hp, p_stats.max_hp, p_stats.attack, belt.count
        ));
    }

    spawn_enemy_for_floor(&mut commands, state.floor, &mut rng);
}

#[derive(Debug, Clone, Serialize)]
pub struct SingleRunResult {
    pub seed: u64,
    pub outcome: RunOutcome,
    pub reached_floor: u32,
    pub ticks: u32,
    pub potions_used: u32,
    pub potions_remaining: u32,
    pub fatal_hit_damage: i32,
    pub died_to_boss_heavy: bool,
}

/// Build a reusable headless Bevy App with MinimalPlugins + deterministic ManualDuration.
pub fn build_headless_app(policy: HealPolicy, config: BalanceConfig) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(SIM_DT))
        .insert_resource(policy)
        .insert_resource(config)
        .insert_resource(SimRng::new(0))
        .insert_resource(RunState::fresh(0))
        .insert_resource(RunTrace::default())
        .add_plugins(CombatRulesPlugin);
    // Finalize plugin initialization and warm up TimePlugin's initial zero-delta tick once.
    app.finish();
    app.cleanup();
    app.world_mut().resource_mut::<RunState>().outcome = RunOutcome::Victory;
    app.update();
    app
}

/// Reset the World and execute one deterministic run inside an existing App.
pub fn run_one_in_app(
    app: &mut App,
    seed: u64,
    policy: HealPolicy,
    config: BalanceConfig,
    record_trace: bool,
) -> (SingleRunResult, Vec<String>) {
    let world = app.world_mut();

    // Despawn all gameplay entities from the previous run.
    let to_despawn: Vec<Entity> = world
        .query_filtered::<Entity, Or<(With<Player>, With<Enemy>)>>()
        .iter(world)
        .collect();
    for entity in to_despawn {
        world.despawn(entity);
    }

    let mut rng = SimRng::new(seed);
    world.insert_resource(policy);
    world.insert_resource(config);
    world.insert_resource(RunState::fresh(seed));
    world.insert_resource(RunTrace {
        enabled: record_trace,
        lines: Vec::new(),
    });

    // Spawn player & floor-1 enemy
    world.spawn((
        Player,
        CombatStats {
            hp: config.player_base_hp,
            max_hp: config.player_base_hp,
            attack: config.player_base_atk,
            cooldown_secs: 0.85,
            timer_secs: 0.4,
        },
        PotionBelt {
            count: config.starting_potions,
            heal_amount: config.potion_heal,
            max_count: config.max_potions,
        },
    ));

    let boss = is_boss_floor(1);
    let variance = rng.range_i32(-3, 4);
    let enemy_hp = 44 + 8 + variance * 2;
    world.spawn((
        Enemy {
            is_boss: boss,
            turn_counter: 0,
            charging_heavy: false,
        },
        CombatStats {
            hp: enemy_hp,
            max_hp: enemy_hp,
            attack: 8,
            cooldown_secs: 1.02,
            timer_secs: 1.02 * 0.6,
        },
    ));
    world.insert_resource(rng);

    // Step fixed ticks until victory or defeat
    loop {
        app.update();
        let outcome = app.world().resource::<RunState>().outcome;
        if outcome != RunOutcome::Running {
            break;
        }
    }

    let world = app.world_mut();
    let state = world.resource::<RunState>().clone();
    let potions_remaining = world
        .query_filtered::<&PotionBelt, With<Player>>()
        .single(world)
        .map(|b| b.count)
        .unwrap_or(0);
    let trace_lines = std::mem::take(&mut world.resource_mut::<RunTrace>().lines);

    (
        SingleRunResult {
            seed,
            outcome: state.outcome,
            reached_floor: state.floor,
            ticks: state.ticks,
            potions_used: state.potions_used,
            potions_remaining,
            fatal_hit_damage: state.fatal_hit_damage,
            died_to_boss_heavy: state.died_to_boss_heavy,
        },
        trace_lines,
    )
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchSummary {
    pub label: String,
    pub runs: usize,
    pub victories: usize,
    pub clear_rate_pct: f64,
    pub avg_floor_reached: f64,
    pub avg_potions_left_on_death: f64,
    pub avg_potions_used_all: f64,
    pub boss_heavy_death_share_pct: f64,
    pub deaths_by_floor: [usize; MAX_FLOORS as usize],
    pub total_ticks: u64,
    pub elapsed_ms: f64,
    pub sample_hoard_death_seed: Option<u64>,
}

pub fn summarize_batch(label: &str, results: &[SingleRunResult], elapsed_ms: f64) -> BatchSummary {
    let runs = results.len();
    let mut victories = 0usize;
    let mut floor_sum = 0u64;
    let mut deaths = 0usize;
    let mut potions_left_on_death_sum = 0u64;
    let mut potions_used_sum = 0u64;
    let mut boss_heavy_deaths = 0usize;
    let mut deaths_by_floor = [0usize; MAX_FLOORS as usize];
    let mut total_ticks = 0u64;
    let mut sample_hoard_death_seed = None;

    for r in results {
        floor_sum += r.reached_floor as u64;
        potions_used_sum += r.potions_used as u64;
        total_ticks += r.ticks as u64;
        match r.outcome {
            RunOutcome::Victory => victories += 1,
            RunOutcome::Defeat => {
                deaths += 1;
                potions_left_on_death_sum += r.potions_remaining as u64;
                if r.died_to_boss_heavy {
                    boss_heavy_deaths += 1;
                }
                let idx = (r.reached_floor.saturating_sub(1) as usize).min(MAX_FLOORS as usize - 1);
                deaths_by_floor[idx] += 1;
                if sample_hoard_death_seed.is_none()
                    && r.reached_floor == MAX_FLOORS
                    && r.died_to_boss_heavy
                    && r.potions_remaining >= 4
                {
                    sample_hoard_death_seed = Some(r.seed);
                }
            }
            RunOutcome::Running => {}
        }
    }

    BatchSummary {
        label: label.to_string(),
        runs,
        victories,
        clear_rate_pct: (victories as f64 / runs as f64) * 100.0,
        avg_floor_reached: floor_sum as f64 / runs as f64,
        avg_potions_left_on_death: if deaths > 0 {
            potions_left_on_death_sum as f64 / deaths as f64
        } else {
            0.0
        },
        avg_potions_used_all: potions_used_sum as f64 / runs as f64,
        boss_heavy_death_share_pct: if deaths > 0 {
            (boss_heavy_deaths as f64 / deaths as f64) * 100.0
        } else {
            0.0
        },
        deaths_by_floor,
        total_ticks,
        elapsed_ms,
        sample_hoard_death_seed,
    }
}

/// Run N deterministic seeds in parallel using std::thread::scope, with one reusable App per worker.
pub fn run_batch_parallel(
    label: &str,
    runs: usize,
    policy: HealPolicy,
    config: BalanceConfig,
    threads: usize,
) -> (BatchSummary, Vec<SingleRunResult>) {
    let start = std::time::Instant::now();
    let workers = threads.max(1).min(runs.max(1));
    let chunk_size = runs.div_ceil(workers);

    let mut per_thread: Vec<Vec<SingleRunResult>> = vec![Vec::new(); workers];
    std::thread::scope(|s| {
        for (worker_idx, slot) in per_thread.iter_mut().enumerate() {
            let begin = worker_idx * chunk_size;
            let end = (begin + chunk_size).min(runs);
            s.spawn(move || {
                if begin >= end {
                    return;
                }
                let mut app = build_headless_app(policy, config);
                let mut local = Vec::with_capacity(end - begin);
                for seed in begin..end {
                    let (res, _) = run_one_in_app(&mut app, seed as u64, policy, config, false);
                    local.push(res);
                }
                *slot = local;
            });
        }
    });

    let all: Vec<SingleRunResult> = per_thread.into_iter().flatten().collect();
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let summary = summarize_batch(label, &all, elapsed_ms);
    (summary, all)
}

/// Fast-path runner: bypasses MinimalPlugins Main schedule overhead by running the exact same
/// CombatRules systems directly on a World + Schedule with manual Time::advance_by(SIM_DT).
pub fn run_batch_direct_schedule(
    label: &str,
    runs: usize,
    policy: HealPolicy,
    config: BalanceConfig,
    threads: usize,
) -> (BatchSummary, Vec<SingleRunResult>) {
    let start = std::time::Instant::now();
    let workers = threads.max(1).min(runs.max(1));
    let chunk_size = runs.div_ceil(workers);

    let mut per_thread: Vec<Vec<SingleRunResult>> = vec![Vec::new(); workers];
    std::thread::scope(|s| {
        for (worker_idx, slot) in per_thread.iter_mut().enumerate() {
            let begin = worker_idx * chunk_size;
            let end = (begin + chunk_size).min(runs);
            s.spawn(move || {
                if begin >= end {
                    return;
                }
                let mut world = World::new();
                let mut time = Time::<()>::default();
                time.advance_by(SIM_DT);
                world.insert_resource(time);
                world.insert_resource(policy);
                world.insert_resource(config);
                world.insert_resource(SimRng::new(0));
                world.insert_resource(RunState::fresh(0));
                world.insert_resource(RunTrace::default());

                let mut schedule = Schedule::default();
                schedule.add_systems(
                    (
                        tick_counter,
                        pre_combat_potion_system,
                        combat_step_system,
                        floor_transition_system,
                    )
                        .chain(),
                );

                let mut local = Vec::with_capacity(end - begin);
                for seed in begin..end {
                    let to_despawn: Vec<Entity> = world
                        .query_filtered::<Entity, Or<(With<Player>, With<Enemy>)>>()
                        .iter(&world)
                        .collect();
                    for entity in to_despawn {
                        world.despawn(entity);
                    }

                    let mut rng = SimRng::new(seed as u64);
                    world.insert_resource(RunState::fresh(seed as u64));
                    world.spawn((
                        Player,
                        CombatStats {
                            hp: config.player_base_hp,
                            max_hp: config.player_base_hp,
                            attack: config.player_base_atk,
                            cooldown_secs: 0.85,
                            timer_secs: 0.4,
                        },
                        PotionBelt {
                            count: config.starting_potions,
                            heal_amount: config.potion_heal,
                            max_count: config.max_potions,
                        },
                    ));
                    let variance = rng.range_i32(-3, 4);
                    let enemy_hp = 44 + 8 + variance * 2;
                    world.spawn((
                        Enemy {
                            is_boss: false,
                            turn_counter: 0,
                            charging_heavy: false,
                        },
                        CombatStats {
                            hp: enemy_hp,
                            max_hp: enemy_hp,
                            attack: 8,
                            cooldown_secs: 1.02,
                            timer_secs: 1.02 * 0.6,
                        },
                    ));
                    world.insert_resource(rng);

                    loop {
                        schedule.run(&mut world);
                        let outcome = world.resource::<RunState>().outcome;
                        if outcome != RunOutcome::Running {
                            break;
                        }
                    }

                    let state = world.resource::<RunState>().clone();
                    let potions_remaining = world
                        .query_filtered::<&PotionBelt, With<Player>>()
                        .single(&world)
                        .map(|b| b.count)
                        .unwrap_or(0);
                    local.push(SingleRunResult {
                        seed: seed as u64,
                        outcome: state.outcome,
                        reached_floor: state.floor,
                        ticks: state.ticks,
                        potions_used: state.potions_used,
                        potions_remaining,
                        fatal_hit_damage: state.fatal_hit_damage,
                        died_to_boss_heavy: state.died_to_boss_heavy,
                    });
                }
                *slot = local;
            });
        }
    });

    let all: Vec<SingleRunResult> = per_thread.into_iter().flatten().collect();
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let summary = summarize_batch(label, &all, elapsed_ms);
    (summary, all)
}
