// Generates assets/mark.svg and assets/mark-ondark.svg from the palette: a home with one line that
// reaches three places far from it. Usage: node scripts/brand-mark.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const HOME = { x: 5, y: 37, size: 22 };
const PLACES = [
  { x: 17, y: 11 },
  { x: 41, y: 23 },
  { x: 53, y: 47 },
];

export const loadPalette = () => JSON.parse(readFileSync(new URL('../assets/palette.json', import.meta.url), 'utf8'));

export function markBody({ home, field }) {
  const from = { x: HOME.x + HOME.size / 2, y: HOME.y + HOME.size / 2 };
  const lines = PLACES.map(({ x, y }) => `<path d="M${from.x} ${from.y} L${x} ${y}" stroke="${home}" stroke-width="4"/>`);
  const places = PLACES.map(({ x, y }) => `<circle cx="${x}" cy="${y}" r="7" fill="${field}"/>`);
  return [...lines, `<rect x="${HOME.x}" y="${HOME.y}" width="${HOME.size}" height="${HOME.size}" rx="4" fill="${home}"/>`, ...places].join('\n  ');
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const p = loadPalette();
  for (const [file, colours] of [['mark.svg', p.mark.light], ['mark-ondark.svg', p.mark.dark]]) {
    writeFileSync(
      new URL(`../assets/${file}`, import.meta.url),
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64" role="img" aria-label="${p.name}">\n  <title>${p.name}</title>\n  ${markBody(colours)}\n</svg>\n`,
    );
  }
  console.log('wrote assets/mark.svg and assets/mark-ondark.svg');
}
