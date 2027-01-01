// What the benchmark runs: published crates with their own tests, fetched at fixed commits, and two
// generated projects for what a published one cannot show.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const REAL = [
  { id: 'semver', url: 'https://github.com/dtolnay/semver', commit: '6ed8561154715b2c34df417a2052597d586f2c43' }, // 1.0.27
  { id: 'bytes', url: 'https://github.com/tokio-rs/bytes', commit: 'a7952fb4478f6dc226f623b217432fbc6f8dad24' }, // 1.11.0
  { id: 'byteorder', url: 'https://github.com/BurntSushi/byteorder', commit: 'ec068eefa042d494475db125c4b034bd8e9e34dd' }, // 1.5.0
  { id: 'regex', url: 'https://github.com/rust-lang/regex', commit: '5ea3eb1e95f0338e283f5f0b4681f0891a1cd836' }, // 1.12.2
];
const fixtures = join(dirname(fileURLToPath(import.meta.url)), 'fixtures');

/** Fetch the published projects below `dir`; returns the directory of each project by name. */
export function fetchProjects(dir) {
  const places = { large: join(fixtures, 'large') };
  for (const { id, url, commit } of REAL) {
    const place = join(dir, id);
    places[id] = place;
    if (existsSync(join(place, 'Cargo.toml'))) continue;
    mkdirSync(place, { recursive: true });
    const git = (...words) => execFileSync('git', ['-C', place, ...words], { stdio: ['ignore', 'ignore', 'inherit'] });
    git('init', '-q');
    git('fetch', '-q', '--depth', '1', url, commit);
    git('checkout', '-q', 'FETCH_HEAD');
  }
  return places;
}

/** Change one test file of a project, as a person would between two runs. */
const edited = { semver: 'tests/test_version.rs', large: 'tests/alpha.rs' };
const originals = new Map();
const edit = (places, project) => (round) => {
  const file = join(places[project], edited[project]);
  if (!originals.has(file)) originals.set(file, readFileSync(file, 'utf8'));
  writeFileSync(file, `${originals.get(file)}\n// round ${round} ${Date.now()}\n`);
};
export const restore = () => originals.forEach((text, file) => writeFileSync(file, text));

/** `places` is what `fetchProjects` returned; `wipe` empties the device. */
export const workloads = (places, wipe) => [
  { id: 'semver', project: 'semver', args: ['test', '--tests'] },
  { id: 'byteorder', project: 'byteorder', args: ['test', '--tests'] },
  { id: 'bytes', project: 'bytes', args: ['test', '--tests'] },
  { id: 'regex', project: 'regex', args: ['test', '--tests'] },
  { id: 'semver-edit', project: 'semver', args: ['test', '--tests'], before: edit(places, 'semver') },
  { id: 'semver-first', project: 'semver', args: ['test', '--tests'], before: wipe },
  { id: 'large', project: 'large', args: ['test'] },
  { id: 'large-edit', project: 'large', args: ['test'], before: edit(places, 'large') },
  { id: 'large-first', project: 'large', args: ['test'], before: wipe },
  { id: 'large-nextest', project: 'large', args: ['nextest', 'run'] },
  // Cargo's own part of every `large` above: the same command, told not to run anything.
  { id: 'large-cargo', project: 'large', args: ['test', '--no-run'] },
];
