// Serves the exported website as Pages does and looks for dead links, script errors and pages wider than their window.
//   PAGES_BASE_PATH=/ajar npm --prefix website run build && node scripts/site/check.mjs [folder for pictures]
import { existsSync, mkdirSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { extname, join } from 'node:path';
const { chromium } = createRequire(import.meta.url)('playwright');

const base = process.env.PAGES_BASE_PATH ?? '/ajar';
const out = 'website/out';
const pictures = process.argv[2];
const TYPES = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.json': 'application/json', '.svg': 'image/svg+xml', '.webp': 'image/webp', '.png': 'image/png', '.woff2': 'font/woff2' };
const find = (path) => {
  if (path !== base && !path.startsWith(`${base}/`)) return;
  const place = join(out, decodeURIComponent(path.slice(base.length)));
  const file = existsSync(place) && statSync(place).isDirectory() ? join(place, 'index.html') : place;
  return existsSync(file) ? file : undefined;
};
const server = createServer((req, res) => {
  const file = find(new URL(req.url, 'http://x').pathname);
  res.writeHead(file ? 200 : 404, { 'content-type': TYPES[extname(file ?? '.html')] ?? 'application/octet-stream' });
  res.end(file ? readFileSync(file) : '');
}).listen(4907);

const problems = [];
const pages = readdirSync(out, { recursive: true }).filter((f) => f.endsWith('index.html') && !f.startsWith('demo'));
const ids = (file) => new Set([...readFileSync(file, 'utf8').matchAll(/ id="([^"]+)"/g)].map((m) => m[1]));
for (const page of pages) {
  const html = readFileSync(join(out, page), 'utf8');
  for (const [, link] of html.replaceAll(/<link rel="preconnect"[^>]*>/g, '').matchAll(/(?:href|src)="([^"]+)"/g)) {
    if (/^(https?|mailto|data):/.test(link)) continue;
    const url = new URL(link.replaceAll('&amp;', '&'), `http://x${base}/${page.replace(/index\.html$/, '')}`);
    const file = find(url.pathname);
    if (!file) problems.push(`${page}: ${link} leads nowhere`);
    else if (url.hash && !ids(file).has(decodeURIComponent(url.hash.slice(1)))) problems.push(`${page}: ${link} has no such section`);
  }
}
const browser = await chromium.launch();
const visit = async (width, dark) => {
  const context = await browser.newContext({ viewport: { width, height: 900 }, colorScheme: dark ? 'dark' : 'light', reducedMotion: 'reduce' });
  const tab = await context.newPage();
  tab.on('pageerror', (e) => problems.push(`${tab.url()}: ${e}`));
  tab.on('response', (r) => r.status() >= 400 && problems.push(`${tab.url()}: ${r.status()} ${r.url()}`));
  for (const page of pages) {
    await tab.goto(`http://127.0.0.1:4907${base}/${page.replace(/index\.html$/, '')}`);
    const extra = await tab.evaluate(() => document.body.scrollWidth - innerWidth);
    if (extra > 0) problems.push(`${page} is ${extra}px too wide at ${width}px`);
    const name = page.replace(/\/?index\.html$/, '').replaceAll('/', '-') || 'home';
    if (pictures && /^(home|changelog|roadmap|docs|docs-features-notes|docs-reference-shortcuts)$/.test(name)) {
      mkdirSync(pictures, { recursive: true });
      // Pictures further down load only once they are near.
      for (let y = 0; y < (await tab.evaluate(() => document.body.scrollHeight)); y += 800) await tab.evaluate((y) => scrollTo(0, y), y), await tab.waitForTimeout(60);
      await tab.evaluate(() => scrollTo(0, 0));
      await tab.waitForTimeout(500);
      await tab.screenshot({ path: join(pictures, `${name}-${width}${dark ? '-dark' : ''}.png`), fullPage: true });
    }
  }
  if (width > 1000) {
    // The keys do nothing before the page's script has run, which a busy machine takes its time over.
    const field = tab.getByRole('combobox');
    for (let i = 0; i < 20 && !(await field.isVisible()); i++) {
      await tab.keyboard.press('Control+k');
      await field.waitFor({ timeout: 500 }).catch(() => {});
    }
    await field.fill('hyper');
    await tab.keyboard.press('Enter');
    await tab.waitForURL(/hotkeys/, { timeout: 5000 }).catch(() => problems.push('The search does not lead to Hotkeys'));
  }
  await context.close();
};
await Promise.all([visit(1280, false), visit(1280, true), visit(390, false)]);
await browser.close();
server.close();
if (problems.length) {
  console.error([...new Set(problems)].join('\n'));
  process.exit(1);
}
console.log(`${pages.length} pages, no dead links`);
