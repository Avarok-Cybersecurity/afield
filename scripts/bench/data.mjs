// Loads benchmark JSON lines and reduces them to medians. The single source for the README's table,
// the charts and every number quoted elsewhere.
import { readFileSync } from 'node:fs';

export function loadRecords(files) {
  const records = files.flatMap((file) =>
    readFileSync(file, 'utf8').split('\n').filter((line) => line.trim() !== '').map((line) => JSON.parse(line)),
  );
  const machines = new Set(records.map((r) => `${r.cpu}, ${r.cores} logical cores, ${r.ramGB} GB, ${r.os}, ${r.rustc}`));
  if (machines.size !== 1) throw new Error(`results mix machines: ${[...machines].join(' | ')}`);
  return { records, machine: [...machines][0] };
}

export function median(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

/** One workload with one tool over all rounds; `ms` is null when a run ended with an error. */
export function cell(records, suite, workload, tool) {
  const found = records.filter((r) => r.suite === suite && r.workload === workload && r.tool === tool);
  if (found.length === 0) throw new Error(`no measurement for ${suite} ${workload} ${tool}`);
  const good = found.filter((r) => r.ok);
  const failed = found.length - good.length;
  return { ms: failed > 0 ? null : median(good.map((r) => r.ms)), failed, tests: found[0].tests, digest: found[0].digest, count: found.length };
}

/** Our cell and theirs, which have to report the same result of every test. */
export function pair(records, suite, workload, tools) {
  const [ours, theirs] = tools.map((tool) => cell(records, suite, workload, tool));
  if (ours.ms === null) throw new Error(`${suite} ${workload}: ours fails`);
  if (theirs.ms !== null && ours.digest !== theirs.digest) throw new Error(`${suite} ${workload}: different test results`);
  return [ours, theirs];
}

export const fmtSeconds = (ms) => `${(ms / 1000).toFixed(2)} s`;
/** The time of a cell, or how often it failed. */
export const fmtCell = ({ ms, failed, count }) => {
  if (ms !== null) return fmtSeconds(ms);
  return failed === count ? 'error' : `error in ${failed} of ${count} runs`;
};
export const fmtRatio = (ours, theirs) => (theirs === null ? '–' : `${(theirs / ours).toFixed(1)}×`);
