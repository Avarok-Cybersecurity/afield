// Draws one horizontal grouped-bar chart (linear scale from zero, seconds, lower is better) as SVG text.
const THEMES = {
  light: { surface: '#fcfcfb', text: '#16201a', muted: '#4f5d54', grid: '#dfe5e0', colors: ['#2f6b4a', '#a3aca6'] },
  dark: { surface: '#111814', text: '#ecf4ee', muted: '#acbdb1', grid: '#29352d', colors: ['#8ad6a8', '#66736a'] },
};
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** groups: [{ label, values: [milliseconds or null] }], series: [label]. */
export function barChart({ title, subtitle, groups, series, theme }) {
  const t = THEMES[theme];
  const W = 900, left = 240, right = 90, top = 76, barH = 15, gap = 3, groupGap = 16;
  const highest = Math.max(...groups.flatMap((g) => g.values.map((v) => v ?? 0))) / 1000;
  const step = [0.25, 0.5, 1, 2, 5, 10, 20].find((s) => highest / s <= 7) ?? 50;
  const hi = Math.ceil(highest / step) * step;
  const x = (v) => left + (v / hi) * (W - left - right);
  const groupH = series.length * (barH + gap) + groupGap;
  const H = top + groups.length * groupH + 50;
  const out = [
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" role="img" aria-label="${esc(title)}">`,
    `<rect width="${W}" height="${H}" fill="${t.surface}"/>`,
    `<g font-family="ui-sans-serif, -apple-system, 'Segoe UI', Helvetica, Arial, sans-serif">`,
    `<text x="20" y="30" font-size="18" font-weight="600" fill="${t.text}">${esc(title)}</text>`,
    `<text x="20" y="52" font-size="13" fill="${t.muted}">${esc(subtitle)}</text>`,
  ];
  for (let v = 0; v <= hi + 1e-9; v += step) {
    const gx = x(v).toFixed(1);
    out.push(`<line x1="${gx}" y1="${top - 6}" x2="${gx}" y2="${H - 44}" stroke="${t.grid}"/>`);
    out.push(`<text x="${gx}" y="${H - 30}" font-size="11" text-anchor="middle" fill="${t.muted}">${v} s</text>`);
  }
  groups.forEach((g, gi) => {
    const y0 = top + gi * groupH;
    out.push(`<text x="${left - 10}" y="${y0 + barH + 5}" font-size="13" text-anchor="end" fill="${t.text}">${esc(g.label)}</text>`);
    g.values.forEach((value, si) => {
      const y = y0 + si * (barH + gap);
      const w = value === null ? 0 : Math.max(1, x(value / 1000) - left);
      if (w > 0) out.push(`<rect x="${left}" y="${y}" width="${w.toFixed(1)}" height="${barH}" rx="2" fill="${t.colors[si]}"/>`);
      const said = value === null ? 'ends with an error' : `${(value / 1000).toFixed(2)} s`;
      out.push(`<text x="${(left + w + 6).toFixed(1)}" y="${y + barH - 3}" font-size="11" fill="${t.muted}">${said}</text>`);
    });
  });
  series.forEach((label, si) => {
    const lx = 20 + si * 170;
    out.push(`<rect x="${lx}" y="${H - 16}" width="10" height="10" rx="2" fill="${t.colors[si]}"/>`);
    out.push(`<text x="${lx + 14}" y="${H - 7}" font-size="11" fill="${t.text}">${esc(label)}</text>`);
  });
  out.push('</g></svg>');
  return `${out.join('\n')}\n`;
}
