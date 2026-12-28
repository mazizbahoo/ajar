// Generates ui/tokens.css from the original's Theme.swift (dark is the baseline).
// Usage: node scripts/tokens.mjs [path to Theme.swift]
import { readFileSync, writeFileSync } from 'node:fs';
const src = readFileSync(process.argv[2] ?? '/tmp/tinycast/Tinycast/DesignSystem/Theme.swift', 'utf8');
const kebab = (s) => s.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase();
/** The body of `enum <name> {…}` with nested enums removed, or kept when `deep`. */
function body(name, text = src) {
  const at = text.search(new RegExp(`enum ${name} \\{`));
  let depth = 0;
  for (let i = text.indexOf('{', at); i < text.length; i++) {
    if (text[i] === '{') depth++;
    if (text[i] === '}' && --depth === 0) return text.slice(text.indexOf('{', at) + 1, i);
  }
  throw new Error(`no enum ${name}`);
}
const strip = (t) => t.replace(/^\s*\/\/\/.*$/gm, '');
const values = {};
function evaluate(expr, scope) {
  const js = expr.replace(/\n/g, ' ').replace(/\b(Spacing\.)?([a-z]\w*)\b(?!\()/g, (m, ns, id) => {
    const v = ns ? values.Spacing[id] : values[scope][id];
    if (v === undefined) throw new Error(`unknown token ${m}`);
    return `(${v})`;
  });
  if (!/^[\d\s().+\-*/]+$/.test(js)) throw new Error(`unsafe expression ${js}`);
  return Function(`return ${js}`)();
}
const len = (n) => Number.isInteger(n) ? `round(calc(${n}px * var(--scale)), 1px)` : `calc(${+n.toFixed(3)}px * var(--scale))`;
const root = [], dark = [], light = [];
for (const [scope, prefix] of [['Spacing', 'space'], ['Radius', 'radius'], ['Size', 'size']]) {
  values[scope] = {};
  const t = strip(body(scope));
  // Tokens may refer to ones declared later, so plain numbers are read first.
  for (const m of t.matchAll(/static let (\w+): CGFloat = ([\d.]+)\s*$/gm)) values[scope][m[1]] = Number(m[2]);
  for (let pass = 0; pass < 2; pass++)
    for (const m of t.matchAll(/static let (\w+): CGFloat = ([^\n]*[a-zA-Z(][^\n]*)$/gm)) {
      try { values[scope][m[1]] = evaluate(m[2], scope); } catch { /* resolved on the next pass */ }
    }
  for (const m of t.matchAll(/static let (\w+)(?:: CGFloat)? = ((?:CGSize\([\s\S]*?\)(?=\n\s*(?:static|\/\/|$)))|.+(?:\n\s+[+*].+)*)/g)) {
    const [, id, raw] = m;
    if (raw.startsWith('CGSize')) {
      const [, w, h] = /width: ([\s\S]*?),\s*height: ([\s\S]*)\)$/.exec(raw.trim());
      root.push([`${prefix}-${kebab(id)}-w`, len(evaluate(w, scope))], [`${prefix}-${kebab(id)}-h`, len(evaluate(h, scope))]);
      continue;
    }
    const v = evaluate(raw.trim(), scope);
    values[scope][id] = v;
    root.push([`${prefix}-${kebab(id)}`, /Fraction|AspectRatio|Lines|VisibleRows/.test(id) ? String(+v.toFixed(4)) : len(v)]);
  }
}
root.push(['size-menu-rows-max-height', len(Math.round(values.Size.menuVisibleRows * (values.Size.menuRowHeight + values.Size.menuRowSpacing)))]);
// Quicker than the original's. `enter` and `exit` are also ENTER and LEAVE in src-tauri/src/windows_.rs, which moves the glass.
const QUICK = { enter: 0.11, exit: 0.08, dialogEnter: 0.11, dialogExit: 0.08, contextCard: 0.11, dropGuide: 0.16, hover: 0.09, menuChevron: 0.18, chatFooter: 0.09, settingsReveal: 0.18, settingsFlashOut: 0.3, roomGlide: 0.22, roomCardEnter: 0.12, roomCardExit: 0.1, roomSettle: 0.16 };
for (const m of strip(body('Duration')).matchAll(/static let (\w+): TimeInterval = ([\d.]+)/g)) root.push([`duration-${kebab(m[1])}`, `${QUICK[m[1]] ?? m[2]}s`]);

// macOS text styles at the default content size, which SwiftUI names and Theme.Typography uses.
const STYLES = { body: [13, 400], callout: [12, 400], subheadline: [11, 400], headline: [13, 700], title: [22, 400], title2: [17, 400], title3: [15, 400], caption: [10, 400], caption2: [10, 500] };
const WEIGHT = { regular: 400, medium: 500, semibold: 600, bold: 700 };
for (const [k, [size, weight]] of Object.entries(STYLES)) root.push([`font-${k}-size`, `calc(${size}px * var(--scale))`], [`font-${k}-weight`, weight]);
for (const m of strip(body('Typography')).matchAll(/static let (\w+) = Font\.(?:system\(size: (\w+), weight: \.(\w+)\)|(\w+)(?:\.weight\(\.(\w+)\))?)/g)) {
  const [, id, size, w, style, w2] = m;
  const px = size ? (Number(size) || Number(/headerIconSize: CGFloat = (\d+)/.exec(src)[1])) : STYLES[style]?.[0];
  if (!px) continue;
  root.push([`type-${kebab(id)}-size`, `calc(${px}px * var(--scale))`], [`type-${kebab(id)}-weight`, WEIGHT[w ?? w2] ?? STYLES[style][1]]);
}
root.push(['type-search-field-size', `calc(${/searchFieldSize: CGFloat = (\d+)/.exec(src)[1]}px * var(--scale))`], ['type-menu-symbol-size', `calc(${/menuSymbolSize: CGFloat = (\d+)/.exec(src)[1]}px * var(--scale))`]);

// System colours as macOS 26 resolves them, [dark, light].
// The jar's own purple stands wherever the original has the system's accent or its blue.
const ACCENT = Array(2).fill(JSON.parse(readFileSync(new URL('../brand.json', import.meta.url), 'utf8')).accent.toLowerCase());
const SYSTEM = { yellow: ['#ffd600', '#ffcc00'], blue: ACCENT, accentColor: ACCENT, red: ['#ff4245', '#ff383c'], green: ['#30d158', '#34c759'], orange: ['#ff9230', '#ff8d28'], windowBackgroundColor: ['#1e1e1e', '#ffffff'] };
const hexA = (hex, a) => `rgb(${[1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(' ')} / ${a})`;
const channel = (n) => Math.round(Number(n) * 255);
function color(expr, side) {
  let m;
  expr = expr.trim();
  if ((m = /^\.srgbInk\(([\d.]+), alpha: ([\d.]+)\)$/.exec(expr))) { const c = channel(m[1]); return `rgb(${c} ${c} ${c} / ${Number(m[2])})`; }
  if ((m = /^NSColor\.system(\w+)\.withAlphaComponent\(([\d.]+)\)$/.exec(expr))) return hexA(SYSTEM[m[1].toLowerCase()][side], m[2]);
  if ((m = /^NSColor\(srgbRed: ([\d.]+), green: ([\d.]+), blue: ([\d.]+), alpha: ([\d.]+)\)$/.exec(expr))) return `rgb(${channel(m[1])} ${channel(m[2])} ${channel(m[3])} / ${m[4]})`;
  if ((m = /^\.(windowBackgroundColor)$/.exec(expr))) return SYSTEM[m[1]][side];
  throw new Error(`colour ${expr}`);
}
const colors = strip(body('Colors'));
const both = (id, d, l) => (dark.push([`color-${kebab(id)}`, d]), light.push([`color-${kebab(id)}`, l]));
for (const m of colors.slice(0, colors.indexOf('enum Syntax')).matchAll(/static let (\w+) = ([\s\S]*?)(?=\n\s*static |\n\s*$)/g)) {
  const id = m[1], e = m[2].trim().replace(/\s+/g, ' ');
  let r;
  if ((r = /^ramp\(dark: ([\d.]+), light: ([\d.]+)\)$/.exec(e))) both(id, `rgb(255 255 255 / ${Number(r[1])})`, `rgb(0 0 0 / ${Number(r[2])})`);
  else if ((r = /^adaptive\( ?dark: (.+), light: (.+?)\)$/.exec(e))) both(id, color(r[1], 0), color(r[2], 1));
  else if ((r = /^Color\.(\w+)(?:\.opacity\(([\d.]+)\))?$/.exec(e))) both(id, ...[0, 1].map((s) => (r[2] ? hexA(SYSTEM[r[1]][s], r[2]) : SYSTEM[r[1]][s])));
  else if ((r = /^Color\(red: ([\d.]+), green: ([\d.]+), blue: ([\d.]+)\)$/.exec(e))) both(id, ...Array(2).fill(`rgb(${channel(r[1])} ${channel(r[2])} ${channel(r[3])})`));
  else if ((r = /^Color\(nsColor: (.+)\)$/.exec(e))) both(id, color(r[1], 0), color(r[1], 1));
  else throw new Error(`unparsed colour ${id}: ${e}`);
}
for (const m of body('Syntax').matchAll(/static let (\w+) = pair\(dark: 0x(\w+), light: 0x(\w+)\)/g)) both(`syntax-${m[1]}`, `#${m[2].toLowerCase()}`, `#${m[3].toLowerCase()}`);
const tile = body('IconTile');
for (const m of tile.slice(tile.indexOf('func fill')).matchAll(/case \.(\w+): ramp\(0x(\w+), 0x(\w+)\)/g)) root.push([`tile-${m[1]}-top`, `#${m[2].toLowerCase()}`], [`tile-${m[1]}-bottom`, `#${m[3].toLowerCase()}`]);
for (const m of tile.matchAll(/static let (\w+) = ramp\(0x(\w+), 0x(\w+)\)/g)) root.push([`tile-${kebab(m[1])}-top`, `#${m[2].toLowerCase()}`], [`tile-${kebab(m[1])}-bottom`, `#${m[3].toLowerCase()}`]);
const css = (rows) => rows.map(([k, v]) => `  --${k}: ${v};`).join('\n');
writeFileSync(new URL('../ui/tokens.css', import.meta.url), `/* Generated by scripts/tokens.mjs from the original's Theme.swift. Do not edit. */
:root {\n  --scale: 1;\n${css(root)}\n}\n:root,\n[data-theme='dark'] {\n  color-scheme: dark;\n${css(dark)}\n}\n[data-theme='light'] {\n  color-scheme: light;\n${css(light)}\n}\n`);
console.log(`${root.length} tokens, ${dark.length} colours`);
