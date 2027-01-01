#!/usr/bin/env node
// Times whole commands, as a person waits for them, and writes one JSON line per run.
// Usage: node bench/run.mjs --suite android|ssh --device <name> --out <file.jsonl> [--repeat 5]
// Needs cargo-afield, cargo-dinghy and cargo-nextest on PATH; for Android also adb and an NDK.
import { execFileSync, spawnSync } from 'node:child_process';
import { appendFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { cpus, loadavg, tmpdir, totalmem, userInfo } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const { values: options } = parseArgs({
  options: {
    suite: { type: 'string' },
    device: { type: 'string' },
    out: { type: 'string' },
    repeat: { type: 'string', default: '5' },
  },
});
const { suite, device, out } = options;
if (!['android', 'ssh'].includes(suite) || !device || !out) throw new Error('see the head of this file');
const fixtures = join(dirname(fileURLToPath(import.meta.url)), 'fixtures');
const targets = join(tmpdir(), 'afield-bench');
// Both tools read this file; it exists only while the benchmark runs.
const config = join(fixtures, '.dinghy.toml');
const user = userInfo().username;
if (suite === 'ssh') writeFileSync(config, `[ssh_devices]\n${device} = { hostname = "${device}", username = "${user}" }\n`);
const edited = join(fixtures, 'large/tests/alpha.rs');
const original = readFileSync(edited, 'utf8');

const version = (tool) => execFileSync('cargo', [tool, '--version'], { encoding: 'utf8' }).trim().split(' ').pop();
// What a name means to each tool: dinghy knows SSH devices only by their name in its file.
const TOOLS = [
  { id: 'afield', args: ['afield', '-d', device], version: execFileSync('cargo-afield', ['-V'], { encoding: 'utf8' }).trim().split(' ')[1] },
  { id: 'dinghy', args: ['dinghy', '-d', device], version: version('dinghy') },
];

const shell = (script) =>
  suite === 'android'
    ? execFileSync('adb', ['-s', device, 'shell', script], { encoding: 'utf8' })
    : execFileSync('ssh', [`${user}@${device}`, script], { encoding: 'utf8' });
const wipe = () =>
  shell('rm -rf /data/local/tmp/afield /data/local/tmp/dinghy /tmp/dinghy /tmp/afield-$(id -u)');

const edit = (round) => writeFileSync(edited, `${original}\n// round ${round} ${Date.now()}\n`);
const WORKLOADS = [
  { id: 'small-again', dir: 'small', args: ['test'] },
  { id: 'large-again', dir: 'large', args: ['test'] },
  { id: 'large-edit', dir: 'large', args: ['test'], before: edit },
  { id: 'large-first', dir: 'large', args: ['test'], before: wipe },
  { id: 'large-nextest', dir: 'large', args: ['nextest', 'run'] },
  // Cargo's own part of every `test` above: the same command, told not to run anything.
  { id: 'small-cargo', dir: 'small', args: ['test', '--no-run'] },
  { id: 'large-cargo', dir: 'large', args: ['test', '--no-run'] },
];

function run(tool, workload) {
  const env = { ...process.env, CARGO_TARGET_DIR: join(targets, suite, tool.id, workload.dir) };
  const started = process.hrtime.bigint();
  const done = spawnSync('cargo', [...tool.args, ...workload.args], {
    cwd: join(fixtures, workload.dir),
    env,
    encoding: 'utf8',
    maxBuffer: 1 << 28,
  });
  const ms = Number(process.hrtime.bigint() - started) / 1e6;
  return { ms, ok: done.status === 0, said: `${done.stdout}${done.stderr}` };
}

const machine = {
  cpu: cpus()[0].model.trim(),
  cores: cpus().length,
  ramGB: Math.round(totalmem() / 2 ** 30),
  os: `${process.platform} ${process.arch}`,
  rustc: execFileSync('rustc', ['-V'], { encoding: 'utf8' }).trim().split(' ').slice(0, 2).join(' '),
  device: suite === 'android' ? `emulator, Android ${shell('getprop ro.build.version.release').trim()}` : 'SSH to this computer',
};
mkdirSync(dirname(out), { recursive: true });
rmSync(out, { force: true });
try {
  wipe();
  for (const workload of WORKLOADS) {
    for (const tool of TOOLS) {
      const warm = run(tool, workload);
      if (!warm.ok) console.error(`${tool.id} ${workload.id} failed:\n${warm.said.slice(-1500)}`);
    }
    for (let round = 1; round <= Number(options.repeat); round += 1) {
      for (const tool of TOOLS) {
        workload.before?.(`${round}-${tool.id}`);
        const load1 = Number(loadavg()[0].toFixed(2));
        const { ms, ok } = run(tool, workload);
        const line = { suite, workload: workload.id, tool: tool.id, version: tool.version, round, ms: Number(ms.toFixed(1)), ok, load1, ...machine };
        appendFileSync(out, `${JSON.stringify(line)}\n`);
        console.log(`${suite} ${workload.id} ${tool.id} ${ms.toFixed(0)} ms${ok ? '' : ' FAILED'}`);
      }
    }
  }
} finally {
  writeFileSync(edited, original);
  rmSync(config, { force: true });
  rmSync(targets, { recursive: true, force: true });
}
