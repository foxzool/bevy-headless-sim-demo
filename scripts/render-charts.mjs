#!/usr/bin/env node
/**
 * Render real-data charts from results/sim_summary.json using Playwright Chromium.
 * Outputs:
 *   - charts/sim-comparison-zh.png (1600x900, 16:9)
 *   - charts/sim-comparison-en.png (1600x900, 16:9)
 *   - charts/sim-comparison-x-en.png (1500x600, 5:2 for X Articles cover)
 *   - charts/app-reuse-perf-zh.png (1400x760)
 *   - charts/app-reuse-perf-en.png (1400x760)
 */

import fs from 'node:fs';
import path from 'node:path';
import { chromium } from '/Users/zool/.npm-global/lib/node_modules/playwright/index.mjs';

const summaryPath = path.resolve(process.argv[2] || 'results/sim_summary.json');
const outDir = path.resolve(process.argv[3] || 'charts');
fs.mkdirSync(outDir, { recursive: true });

const data = JSON.parse(fs.readFileSync(summaryPath, 'utf8'));
const [sBase, sPolicy, sNumeric] = data.scenarios;
const perf = data.perf;

function fmtPct(v) {
  return `${v.toFixed(1)}%`;
}

function buildComparisonHtml({ lang, width, height, compact5x2 = false }) {
  const isZh = lang === 'zh';
  const title = isZh
    ? 'Bevy 0.20.1 无头万局模拟：囤药策略 vs 战前喝药 vs 削弱 Boss'
    : 'Bevy 0.20.1 Headless 10k-Run Sim: Potion Hoarding vs Pre-Boss Heal vs Boss Nerf';
  const subtitle = isZh
    ? `相同 10,000 个确定性种子（MinimalPlugins + ManualDuration 50ms）· 实跑耗时 ${sBase.elapsed_ms.toFixed(0)} ms（${data.cpu_threads} 核）`
    : `10,000 identical deterministic seeds (MinimalPlugins + 50ms ManualDuration) · ${sBase.elapsed_ms.toFixed(0)} ms on ${data.cpu_threads} threads`;

  const cards = [
    {
      name: isZh ? '基线：残血才喝药 (<30%)' : 'Baseline: Reactive Hoarder (<30% HP)',
      clear: fmtPct(sBase.clear_rate_pct),
      potions: `${sBase.avg_potions_left_on_death.toFixed(2)}`,
      bossShare: fmtPct(sBase.boss_heavy_death_share_pct),
      color: '#d9532f',
      bg: '#fdf2ef',
      border: '#f3c3b6',
    },
    {
      name: isZh ? '策略改：Boss 前喝药 (<72%)' : 'Policy Fix: Pre-Boss Heal (<72% HP)',
      clear: fmtPct(sPolicy.clear_rate_pct),
      potions: `${sPolicy.avg_potions_left_on_death.toFixed(2)}`,
      bossShare: fmtPct(sPolicy.boss_heavy_death_share_pct),
      color: '#1f7a5c',
      bg: '#eef8f4',
      border: '#b5dfd0',
    },
    {
      name: isZh ? '数值改：Boss 重击 2.2x→1.65x' : 'Numeric Fix: Boss Heavy 2.2x → 1.65x',
      clear: fmtPct(sNumeric.clear_rate_pct),
      potions: `${sNumeric.avg_potions_left_on_death.toFixed(2)}`,
      bossShare: fmtPct(sNumeric.boss_heavy_death_share_pct),
      color: '#2b59c3',
      bg: '#eff4fc',
      border: '#bcd0f5',
    },
  ];

  const maxDeath = Math.max(
    ...sBase.deaths_by_floor,
    ...sPolicy.deaths_by_floor,
    ...sNumeric.deaths_by_floor,
    1
  );

  const floorBars = Array.from({ length: 12 }, (_, idx) => {
    const floor = idx + 1;
    const isBoss = floor % 4 === 0;
    const h0 = Math.round((sBase.deaths_by_floor[idx] / maxDeath) * 100);
    const h1 = Math.round((sPolicy.deaths_by_floor[idx] / maxDeath) * 100);
    const h2 = Math.round((sNumeric.deaths_by_floor[idx] / maxDeath) * 100);
    return `
      <div class="floor-col ${isBoss ? 'boss-col' : ''}">
        <div class="bars-wrap">
          <div class="bar b0" style="height:${Math.max(h0, sBase.deaths_by_floor[idx] > 0 ? 2 : 0)}%" title="${sBase.deaths_by_floor[idx]}">
            ${isBoss && sBase.deaths_by_floor[idx] > 150 ? `<span class="val v0">${sBase.deaths_by_floor[idx]}</span>` : ''}
          </div>
          <div class="bar b1" style="height:${Math.max(h1, sPolicy.deaths_by_floor[idx] > 0 ? 2 : 0)}%" title="${sPolicy.deaths_by_floor[idx]}">
            ${isBoss && sPolicy.deaths_by_floor[idx] > 150 ? `<span class="val v1">${sPolicy.deaths_by_floor[idx]}</span>` : ''}
          </div>
          <div class="bar b2" style="height:${Math.max(h2, sNumeric.deaths_by_floor[idx] > 0 ? 2 : 0)}%" title="${sNumeric.deaths_by_floor[idx]}">
            ${isBoss && sNumeric.deaths_by_floor[idx] > 150 ? `<span class="val v2">${sNumeric.deaths_by_floor[idx]}</span>` : ''}
          </div>
        </div>
        <div class="floor-label ${isBoss ? 'boss-label' : ''}">${isBoss ? `F${floor}★` : `F${floor}`}</div>
      </div>
    `;
  }).join('');

  const lblClear = isZh ? '12 层通关率' : '12-Floor Clear Rate';
  const lblPot = isZh ? '阵亡剩余药水' : 'Potions Left on Death';
  const lblBoss = isZh ? '死于 Boss 重击' : 'Boss Heavy Deaths';
  const chartTitle = isZh
    ? '第 1–12 层阵亡分布（★ 为 4/8/12 层 Boss）'
    : 'Deaths by Floor across 10,000 Seeds (★ = Boss Floors 4, 8, 12)';

  return `<!doctype html>
<html lang="${isZh ? 'zh-CN' : 'en'}">
<head>
<meta charset="utf-8" />
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body {
    width: ${width}px;
    height: ${height}px;
    background: #f6f4ef;
    color: #15171c;
    font-family: "PingFang SC", -apple-system, BlinkMacSystemFont, "Inter", sans-serif;
    padding: ${compact5x2 ? '26px 40px' : '40px 52px'};
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }
  .header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    border-bottom: 1.5px solid rgba(21, 23, 28, 0.12);
    padding-bottom: ${compact5x2 ? '12px' : '18px'};
  }
  .title {
    font-size: ${compact5x2 ? '26px' : '32px'};
    font-weight: 700;
    letter-spacing: -0.02em;
    line-height: 1.2;
  }
  .subtitle {
    margin-top: 6px;
    font-size: ${compact5x2 ? '14px' : '16px'};
    color: #555a66;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
  }
  .badge {
    background: #15171c;
    color: #f6f4ef;
    padding: 6px 14px;
    border-radius: 999px;
    font-size: 13px;
    font-weight: 600;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    white-space: nowrap;
  }
  .main {
    display: grid;
    grid-template-columns: ${compact5x2 ? '470px 1fr' : '500px 1fr'};
    gap: ${compact5x2 ? '28px' : '36px'};
    flex: 1;
    margin-top: ${compact5x2 ? '16px' : '26px'};
    align-items: stretch;
  }
  .cards {
    display: flex;
    flex-direction: column;
    gap: ${compact5x2 ? '12px' : '18px'};
    justify-content: space-between;
  }
  .card {
    border-radius: 12px;
    padding: ${compact5x2 ? '13px 16px' : '20px 22px'};
    border: 1.5px solid;
    display: flex;
    flex-direction: column;
    gap: ${compact5x2 ? '8px' : '12px'};
    flex: 1;
    justify-content: center;
  }
  .card-title {
    font-size: ${compact5x2 ? '15px' : '18px'};
    font-weight: 700;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .dot { width: 10px; height: 10px; border-radius: 50%; display: inline-block; }
  .metrics {
    display: grid;
    grid-template-columns: 1.1fr 1fr 1fr;
    gap: 10px;
  }
  .metric-val {
    font-size: ${compact5x2 ? '26px' : '32px'};
    font-weight: 800;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    line-height: 1.1;
  }
  .metric-val.sub {
    font-size: ${compact5x2 ? '21px' : '24px'};
    color: #242830;
  }
  .metric-lbl {
    font-size: ${compact5x2 ? '11.5px' : '13px'};
    color: #5a606d;
    margin-top: 3px;
  }
  .chart-panel {
    background: #ffffff;
    border: 1.5px solid rgba(21, 23, 28, 0.1);
    border-radius: 14px;
    padding: ${compact5x2 ? '16px 20px 14px' : '24px 28px 20px'};
    display: flex;
    flex-direction: column;
  }
  .chart-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: ${compact5x2 ? '12px' : '18px'};
  }
  .chart-title {
    font-size: ${compact5x2 ? '16px' : '19px'};
    font-weight: 700;
  }
  .legend {
    display: flex;
    gap: 14px;
    font-size: 13px;
    color: #4b505c;
  }
  .legend-item { display: flex; align-items: center; gap: 6px; }
  .legend-swatch { width: 11px; height: 11px; border-radius: 3px; }
  .bars-grid {
    flex: 1;
    display: grid;
    grid-template-columns: repeat(12, 1fr);
    gap: ${compact5x2 ? '8px' : '12px'};
    align-items: end;
    border-bottom: 1.5px solid #d7dbe3;
    padding-top: 24px;
  }
  .floor-col {
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: center;
  }
  .boss-col {
    background: rgba(217, 83, 47, 0.055);
    border-radius: 8px 8px 0 0;
    padding: 0 3px;
  }
  .bars-wrap {
    width: 100%;
    flex: 1;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    gap: 3px;
  }
  .bar {
    flex: 1;
    border-radius: 4px 4px 0 0;
    position: relative;
    min-width: 8px;
  }
  .b0 { background: #d9532f; }
  .b1 { background: #1f7a5c; }
  .b2 { background: #2b59c3; }
  .val {
    position: absolute;
    top: -19px;
    left: 50%;
    transform: translateX(-50%);
    font-size: 11px;
    font-weight: 700;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    white-space: nowrap;
  }
  .v0 { color: #b93d1d; }
  .v1 { color: #166148; }
  .v2 { color: #20469e; }
  .floor-label {
    margin-top: 8px;
    margin-bottom: 4px;
    font-size: 12.5px;
    color: #5b616e;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
  }
  .boss-label {
    color: #b93d1d;
    font-weight: 800;
  }
  .footer {
    margin-top: ${compact5x2 ? '10px' : '16px'};
    display: flex;
    justify-content: space-between;
    font-size: 12.5px;
    color: #6a707d;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
  }
</style>
</head>
<body>
  <div class="header">
    <div>
      <div class="title">${title}</div>
      <div class="subtitle">${subtitle}</div>
    </div>
    <div class="badge">BEVY 0.20.1 · HEADLESS</div>
  </div>
  <div class="main">
    <div class="cards">
      ${cards
        .map(
          (c) => `
      <div class="card" style="background:${c.bg};border-color:${c.border}">
        <div class="card-title"><span class="dot" style="background:${c.color}"></span>${c.name}</div>
        <div class="metrics">
          <div>
            <div class="metric-val" style="color:${c.color}">${c.clear}</div>
            <div class="metric-lbl">${lblClear}</div>
          </div>
          <div>
            <div class="metric-val sub">${c.potions}</div>
            <div class="metric-lbl">${lblPot}</div>
          </div>
          <div>
            <div class="metric-val sub">${c.bossShare}</div>
            <div class="metric-lbl">${lblBoss}</div>
          </div>
        </div>
      </div>`
        )
        .join('')}
    </div>
    <div class="chart-panel">
      <div class="chart-head">
        <div class="chart-title">${chartTitle}</div>
        <div class="legend">
          <div class="legend-item"><span class="legend-swatch" style="background:#d9532f"></span>${isZh ? '基线囤药' : 'Baseline'}</div>
          <div class="legend-item"><span class="legend-swatch" style="background:#1f7a5c"></span>${isZh ? '战前喝药' : 'Pre-Boss'}</div>
          <div class="legend-item"><span class="legend-swatch" style="background:#2b59c3"></span>${isZh ? '削弱 Boss' : 'Boss 1.65x'}</div>
        </div>
      </div>
      <div class="bars-grid">
        ${floorBars}
      </div>
    </div>
  </div>
  <div class="footer">
    <span>foxzool/bevy-headless-sim-demo · Real run from results/sim_summary.json</span>
    <span>${isZh ? '全场景共用同一套 CombatRulesPlugin · 确定性 SplitMix64 种子 0..10000' : 'Shared CombatRulesPlugin · Deterministic SplitMix64 seeds 0..10000'}</span>
  </div>
</body>
</html>`;
}

function buildPerfHtml({ lang }) {
  const isZh = lang === 'zh';
  const rows = [
    {
      label: isZh ? '每局新建 App::new()（单线程）' : 'Fresh App::new() per run (1 thread)',
      rps: perf.new_app_runs_per_sec,
      detail: isZh
        ? `${perf.new_app_per_run_count} 局耗时 ${perf.new_app_per_run_ms.toFixed(1)} ms`
        : `${perf.new_app_per_run_count} runs in ${perf.new_app_per_run_ms.toFixed(1)} ms`,
      speedup: '1.0x',
      color: '#d9532f',
    },
    {
      label: isZh ? '复用单个 App（单线程重置 World）' : 'Reused App (1 thread, World reset)',
      rps: perf.reused_app_single_thread_runs_per_sec,
      detail: isZh
        ? `${perf.reused_app_single_thread_count} 局耗时 ${perf.reused_app_single_thread_ms.toFixed(1)} ms`
        : `${perf.reused_app_single_thread_count} runs in ${perf.reused_app_single_thread_ms.toFixed(1)} ms`,
      speedup: `${perf.reuse_speedup_single_thread.toFixed(1)}x`,
      color: '#2b59c3',
    },
    {
      label: isZh
        ? `每线程 1 个复用 App（${perf.reused_app_parallel_threads} 核并行）`
        : `1 Reused App per thread (${perf.reused_app_parallel_threads} threads)`,
      rps: perf.reused_app_parallel_runs_per_sec,
      detail: isZh
        ? `${perf.reused_app_parallel_count} 局耗时 ${perf.reused_app_parallel_ms.toFixed(1)} ms`
        : `${perf.reused_app_parallel_count} runs in ${perf.reused_app_parallel_ms.toFixed(1)} ms`,
      speedup: `${perf.reuse_speedup_parallel.toFixed(1)}x`,
      color: '#2b59c3',
    },
    {
      label: isZh
        ? `直接 World + Schedule::run（${perf.reused_app_parallel_threads} 核并行，跳过 Main 空阶段）`
        : `Direct World + Schedule::run (${perf.reused_app_parallel_threads} threads, no Main loop)`,
      rps: perf.direct_schedule_parallel_runs_per_sec,
      detail: isZh
        ? `${perf.reused_app_parallel_count} 局耗时 ${perf.direct_schedule_parallel_ms.toFixed(1)} ms`
        : `${perf.reused_app_parallel_count} runs in ${perf.direct_schedule_parallel_ms.toFixed(1)} ms`,
      speedup: `${perf.direct_schedule_speedup.toFixed(1)}x`,
      color: '#1f7a5c',
    },
  ];
  const maxRps = Math.max(...rows.map((r) => r.rps), 1);

  return `<!doctype html>
<html lang="${isZh ? 'zh-CN' : 'en'}">
<head>
<meta charset="utf-8" />
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body {
    width: 1400px;
    height: 760px;
    background: #f6f4ef;
    color: #15171c;
    font-family: "PingFang SC", -apple-system, BlinkMacSystemFont, "Inter", sans-serif;
    padding: 44px 56px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }
  .head {
    border-bottom: 1.5px solid rgba(21, 23, 28, 0.12);
    padding-bottom: 18px;
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .title { font-size: 32px; font-weight: 700; letter-spacing: -0.02em; }
  .sub { margin-top: 6px; font-size: 16px; color: #555a66; font-family: ui-monospace, "SF Mono", Menlo, monospace; }
  .pill { background: #15171c; color: #f6f4ef; padding: 6px 14px; border-radius: 999px; font-size: 13px; font-weight: 600; font-family: ui-monospace, "SF Mono", Menlo, monospace; }
  .panel {
    background: #ffffff;
    border: 1.5px solid rgba(21, 23, 28, 0.1);
    border-radius: 14px;
    padding: 36px 40px;
    display: flex;
    flex-direction: column;
    gap: 34px;
    margin: 24px 0;
    flex: 1;
    justify-content: center;
  }
  .row { display: flex; flex-direction: column; gap: 10px; }
  .row-top { display: flex; justify-content: space-between; align-items: baseline; }
  .row-label { font-size: 20px; font-weight: 700; }
  .row-meta { font-size: 16px; color: #555a66; font-family: ui-monospace, "SF Mono", Menlo, monospace; }
  .track {
    width: 100%;
    height: 44px;
    background: #eff1f5;
    border-radius: 10px;
    overflow: hidden;
    position: relative;
    display: flex;
    align-items: center;
  }
  .fill {
    height: 100%;
    border-radius: 10px;
    display: flex;
    align-items: center;
    padding-left: 16px;
    color: #fff;
    font-weight: 800;
    font-size: 18px;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    min-width: 14px;
  }
  .rps-out {
    margin-left: 14px;
    font-weight: 800;
    font-size: 18px;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    color: #15171c;
    white-space: nowrap;
  }
  .foot {
    display: flex;
    justify-content: space-between;
    font-size: 13px;
    color: #6a707d;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
  }
</style>
</head>
<body>
  <div class="head">
    <div>
      <div class="title">${isZh ? '无头 Bevy 吞吐实测：复用 App vs 每局重建 App' : 'Headless Bevy Throughput: Reused App vs Fresh App::new()'}</div>
      <div class="sub">${isZh ? 'release 构建 · MinimalPlugins + ManualDuration(50ms) · std::thread::scope 零额外依赖并行' : 'Release build · MinimalPlugins + ManualDuration(50ms) · std::thread::scope parallelism'}</div>
    </div>
    <div class="pill">THROUGHPUT · RUNS / SEC</div>
  </div>
  <div class="panel">
    ${rows
      .map((r) => {
        const pct = Math.max(2, (r.rps / maxRps) * 100);
        const inside = pct > 28;
        const rpsText = `${Math.round(r.rps).toLocaleString('en-US')} runs/s (${r.speedup})`;
        return `
      <div class="row">
        <div class="row-top">
          <div class="row-label">${r.label}</div>
          <div class="row-meta">${r.detail}</div>
        </div>
        <div class="track">
          <div class="fill" style="width:${pct.toFixed(2)}%;background:${r.color}">${inside ? rpsText : ''}</div>
          ${inside ? '' : `<div class="rps-out">${rpsText}</div>`}
        </div>
      </div>`;
      })
      .join('')}
  </div>
  <div class="foot">
    <span>${isZh ? '结论：复用 App 只省初始化，直接用 World + Schedule::run 跳过 Main 调度才实现数量级提速' : 'Takeaway: Bypassing Main schedule via World + Schedule::run unlocks an order-of-magnitude speedup'}</span>
    <span>foxzool/bevy-headless-sim-demo</span>
  </div>
</body>
</html>`;
}

function buildXCover5x2Html() {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body {
    width: 1500px;
    height: 600px;
    background: #111318;
    color: #f6f4ef;
    font-family: -apple-system, BlinkMacSystemFont, "Inter", sans-serif;
    padding: 44px 56px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }
  .top {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .tag {
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 22px;
    font-weight: 700;
    letter-spacing: 0.06em;
    color: #f6f4ef;
    background: #232732;
    border: 1.5px solid #3a4050;
    padding: 8px 20px;
    border-radius: 999px;
  }
  .sub {
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 22px;
    color: #a6adbb;
  }
  .grid {
    display: grid;
    grid-template-columns: 1.15fr 1fr;
    gap: 36px;
    flex: 1;
    margin: 26px 0 22px;
  }
  .panel {
    background: #1a1e27;
    border: 2px solid #2d3342;
    border-radius: 18px;
    padding: 32px 38px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }
  .kicker {
    font-size: 22px;
    font-weight: 700;
    color: #a6adbb;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .compare {
    display: flex;
    align-items: baseline;
    gap: 22px;
    margin: 10px 0;
  }
  .num-bad {
    font-size: 86px;
    font-weight: 900;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    color: #ff6b4a;
    line-height: 1;
  }
  .arrow {
    font-size: 56px;
    font-weight: 800;
    color: #6b7280;
  }
  .num-good {
    font-size: 92px;
    font-weight: 900;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    color: #34d399;
    line-height: 1;
  }
  .num-fast {
    font-size: 92px;
    font-weight: 900;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    color: #60a5fa;
    line-height: 1;
  }
  .note {
    font-size: 24px;
    color: #e2e6ee;
    line-height: 1.35;
  }
  .note strong { color: #ffffff; }
  .pill-fast {
    display: inline-block;
    margin-left: 14px;
    background: rgba(52, 211, 153, 0.16);
    color: #34d399;
    border: 1.5px solid #34d399;
    border-radius: 10px;
    padding: 4px 14px;
    font-size: 28px;
    font-weight: 800;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    vertical-align: 10px;
  }
  .foot {
    display: flex;
    justify-content: space-between;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 20px;
    color: #8b93a3;
  }
</style>
</head>
<body>
  <div class="top">
    <div class="tag">BEVY 0.20.1 · 10,000 HEADLESS RUNS</div>
    <div class="sub">World + Schedule::run · 14 threads</div>
  </div>
  <div class="grid">
    <div class="panel">
      <div class="kicker">Floor 12 Clear Rate (Same Enemy Stats)</div>
      <div class="compare">
        <span class="num-bad">${sBase.clear_rate_pct.toFixed(1)}%</span>
        <span class="arrow">→</span>
        <span class="num-good">${sPolicy.clear_rate_pct.toFixed(1)}%</span>
      </div>
      <div class="note"><strong>4.96 unused potions</strong> left on death → <strong>0.00</strong> with pre-boss healing</div>
    </div>
    <div class="panel">
      <div class="kicker">10,000 Deterministic Runs Wall Time</div>
      <div class="compare">
        <span class="num-fast">${perf.direct_schedule_parallel_ms.toFixed(1)}ms</span>
        <span class="pill-fast">${perf.direct_schedule_speedup.toFixed(0)}x</span>
      </div>
      <div class="note"><strong>${Math.round(perf.direct_schedule_parallel_runs_per_sec).toLocaleString('en-US')} runs/s</strong> bypassing Main schedule overhead</div>
    </div>
  </div>
  <div class="foot">
    <span>foxzool/bevy-headless-sim-demo</span>
    <span>Deterministic SplitMix64 seeds 0..10000</span>
  </div>
</body>
</html>`;
}

async function main() {
  const browser = await chromium.launch();
  try {
    const jobs = [
      { file: 'sim-comparison-zh.png', width: 1600, height: 900, html: buildComparisonHtml({ lang: 'zh', width: 1600, height: 900 }) },
      { file: 'sim-comparison-en.png', width: 1600, height: 900, html: buildComparisonHtml({ lang: 'en', width: 1600, height: 900 }) },
      { file: 'sim-comparison-x-en.png', width: 1500, height: 600, html: buildXCover5x2Html() },
      { file: 'app-reuse-perf-zh.png', width: 1400, height: 760, html: buildPerfHtml({ lang: 'zh' }) },
      { file: 'app-reuse-perf-en.png', width: 1400, height: 760, html: buildPerfHtml({ lang: 'en' }) },
    ];
    for (const j of jobs) {
      const page = await browser.newPage({ viewport: { width: j.width, height: j.height }, deviceScaleFactor: 1 });
      await page.setContent(j.html, { waitUntil: 'load' });
      const outPath = path.join(outDir, j.file);
      await page.screenshot({ path: outPath });
      await page.close();
      console.log('Rendered:', outPath);
    }
  } finally {
    await browser.close();
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
