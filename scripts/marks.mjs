// Draws the marks inside the tray's usage gauge and the calendar's icon as plain masks, from the same shapes the interface uses.
// Run it after one of them changes: node scripts/marks.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { shape } from './glyphs.mjs';

const require = createRequire(new URL('../ui/package.json', import.meta.url));
const { chromium } = require('playwright');

const root = new URL('..', import.meta.url).pathname;
const brand = (name) => readFileSync(`${root}ui/src/brands/${name}.svg`, 'utf8');
const icon = (name) => `<svg viewBox="0 0 256 256"><path d="${shape(name, 'bold')}"/></svg>`;
const shapes = { claude: brand('claude'), openai: brand('openai'), sparkles: icon('sparkle') };
const tray = { calendar: icon('calendar-dots'), video: icon('video-camera'), link: icon('link-simple') };

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 96, height: 96 } });
for (const [folder, name, svg] of [...Object.entries(shapes).map((s) => ['ai', ...s]), ...Object.entries(tray).map((s) => ['calendar', ...s])]) {
  await page.setContent(`<style>*{margin:0;color:#000}svg{display:block;width:96px;height:96px}</style>${svg}`);
  writeFileSync(`${root}crates/app/src/${folder}/marks/${name}.png`, await page.screenshot({ omitBackground: true }));
}
await browser.close();
