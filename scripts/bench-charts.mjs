#!/usr/bin/env node
// Renders the benchmark charts (assets/bench-<family>[-dark].svg), the README's benchmark section,
// its headline and its speed badge from bench/results/*.jsonl, as listed in bench/charts.json.
// Every benchmark number in the README comes from here.
// Usage: node scripts/bench-charts.mjs --write | --check   (--check fails on any stale output)
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { fmtCell, fmtRatio, fmtSeconds, loadRecords, pair } from './bench/data.mjs';
import { barChart } from './bench/svg.mjs';

const mode = process.argv[2];
if (mode !== '--write' && mode !== '--check') throw new Error('usage: bench-charts.mjs --write | --check');
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const config = JSON.parse(readFileSync(join(root, 'bench/charts.json'), 'utf8'));
const { records, machine } = loadRecords(config.inputs.map((file) => join(root, file)));
const [ours, theirs] = config.contenders;
const cells = (suite, workload) => pair(records, suite, workload, [ours.id, theirs.id]);

const outputs = new Map();
let rounds = Infinity;
const sections = config.families.map((family) => {
  const rows = family.workloads.map((w) => ({ ...w, cells: cells(family.suite, w.id) }));
  for (const theme of ['light', 'dark']) {
    const groups = rows.map((row) => ({ label: row.label, values: row.cells }));
    const subtitle = `${family.device}; seconds for the whole command, lower is better`;
    const chart = barChart({ title: family.title, subtitle, groups, series: [ours.label, theirs.label], theme });
    outputs.set(`assets/bench-${family.id}${theme === 'dark' ? '-dark' : ''}.svg`, chart);
  }
  return [
    `### ${family.title}`,
    '',
    '<picture>',
    `  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-${family.id}-dark.svg">`,
    `  <img src="assets/bench-${family.id}.svg" alt="${family.title}: seconds for each command, as in the table below" width="100%">`,
    '</picture>',
    '',
    `| command | tests | ${ours.label} | ${theirs.label} | faster |`,
    '|---|---:|---:|---:|---:|',
    ...rows.map(({ label, cells: [a, b] }) => {
      rounds = Math.min(rounds, a.count, b.count);
      return `| ${label} | ${a.tests === 0 ? '–' : a.tests} | ${fmtCell(a)} | ${fmtCell(b)} | ${fmtRatio(a.ms, b.ms)} |`;
    }),
  ].join('\n');
});

const replace = (text, name, body) => {
  const start = text.indexOf(`<!-- ${name}:start`);
  const from = text.indexOf('-->', start) + 3;
  const end = text.indexOf(`<!-- ${name}:end -->`);
  if (start < 0 || end < from) throw new Error(`README.md has no ${name} markers`);
  return text.slice(0, from) + body + text.slice(end);
};
const sentence = ({ suite, workload, text }) => {
  const [a, b] = cells(suite, workload);
  return `${text}: ${fmtSeconds(a.ms)} against ${fmtSeconds(b.ms)}, ${b.ms < a.ms ? `${fmtRatio(b.ms, a.ms)} slower` : `${fmtRatio(a.ms, b.ms)} faster`}`;
};
const loads = records.map((r) => r.load1);
const links = config.inputs.map((file) => `[\`${file}\`](${file})`).join(', ');
const section = `
Machine: ${machine}. One-minute load average before the runs: ${Math.min(...loads)} to ${Math.max(...loads)}. Each time is the median of ${rounds} runs. Raw data: ${links}.

${sections.join('\n\n')}
`;
let readme = readFileSync(join(root, 'README.md'), 'utf8');
readme = replace(readme, 'headline', `${sentence(config.headline)}. The weakest result in the tables: ${sentence(config.weakest)}`);
readme = replace(readme, 'bench', section);
const badge = /\d+\.\d+(?=%C3%97%20faster%20than%20cargo--dinghy)/g;
if ((readme.match(badge) ?? []).length !== 1) throw new Error('README.md has no speed badge');
const [a, b] = cells(config.headline.suite, config.headline.workload);
readme = readme.replace(badge, (b.ms / a.ms).toFixed(1));
outputs.set('README.md', readme);

// The sentence about the smallest gain has to name the smallest one.
const gain = ([x, y]) => (y.ms === null ? Infinity : y.ms / x.ms);
const gains = config.families.flatMap((f) => f.workloads.map((w) => gain(cells(f.suite, w.id))));
if (gain(cells(config.weakest.suite, config.weakest.workload)) > Math.min(...gains)) throw new Error('charts.json names another workload than the weakest');

let stale = 0;
for (const [name, text] of outputs) {
  const path = join(root, name);
  if ((existsSync(path) ? readFileSync(path, 'utf8') : null) === text) continue;
  if (mode === '--write') writeFileSync(path, text);
  else {
    console.error(`stale: ${name}`);
    stale += 1;
  }
}
if (stale > 0) process.exit(1);
console.log(mode === '--write' ? 'charts and README sections written' : 'charts and README sections are current');
