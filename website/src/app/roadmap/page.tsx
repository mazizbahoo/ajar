import type { Metadata } from 'next';
import { DocLink } from '../../components/chrome';
import { brand } from '../../lib/site';

export const metadata: Metadata = { title: 'Roadmap', description: `What comes next in ${brand.name}, what is there already and what we won’t build.` };

const NEXT = [
  ['Tried on more real PCs', 'Blur, microphones, cameras, Bluetooth and several displays can’t be proven on a test server.'],
  ['A Windows certificate', 'So that SmartScreen no longer warns before the first start.'],
  ['winget and Scoop', 'Install and update from the terminal. The package files are drafted.'],
  ['Undo that outlives the window in Notes', 'Today it is forgotten when the window closes.'],
  ['Translations checked by native speakers', 'Texts about Windows are our own translations so far.'],
];
const DONE: [string, string][] = [
  ['launcher', 'Apps, commands, favorites, aliases, fallbacks and ranking that learns'],
  ['launcher/widgets', 'Weather, agenda, clocks, notes, music, AI usage and graphs'],
  ['features/clipboard', 'Text, pictures, files and colors, with search inside pictures and PDFs'],
  ['features/calculator', 'Units, currencies, dates and time zones'],
  ['features/file-search', 'A private index of your files, and Quick Look'],
  ['features/window-management', 'Halves to thirds, custom sizes, fullscreen and presets'],
  ['features/window-layouts', 'Whole arrangements, over all your displays'],
  ['features/rooms', 'One set of windows for each project'],
  ['features/navigation', 'A window switcher, and search in any app’s menus'],
  ['features/notes', 'Markdown files in a floating window'],
  ['features/snippets', 'Templates with placeholders and keywords'],
  ['features/calendar', 'Meetings, their links and your day'],
  ['features/dictation', 'Speech to text on your own PC'],
  ['ai', 'Local models, tools you already use, or your own keys'],
  ['ai/quick-actions', 'Fix, rewrite, translate and summarize in any app'],
  ['ai/mcp', 'Tools for your chats'],
  ['extensions', 'Extensions made for Raycast'],
  ['features/sync', 'All your PCs alike, through a folder you share'],
  ['reference/backup', 'One file with your setup, and a settings file for your dotfiles'],
];
const NOT = [
  ['Linux', 'This port is for Windows 11.'],
  ['Accounts and telemetry', 'There is no server of ours, and none is planned.'],
  ['Flight Tracker', 'Its data comes from a server that runs for the original alone.'],
  ['Apple Shortcuts', 'They exist on Apple’s systems only. A Power Automate flow works as a quicklink.'],
  ['Asking for money', 'The original’s support window is left out.'],
];

export default function Roadmap() {
  return (
    <main id="main" className="prose narrow">
      <h1>Roadmap</h1>
      <p className="lead">
        {brand.name} follows Tinycast feature by feature. <a href={`${brand.repository}/blob/main/PARITY.md`}>PARITY.md</a> has every single one, with the test that proves it.
      </p>
      <h2>Next</h2>
      <dl className="plain">{NEXT.map(([t, d]) => <div key={t}><dt>{t}</dt><dd>{d}</dd></div>)}</dl>
      <h2>There already</h2>
      <dl className="plain">{DONE.map(([p, d]) => <div key={p}><dt><DocLink path={p} /></dt><dd>{d}</dd></div>)}</dl>
      <h2>Not planned</h2>
      <dl className="plain">{NOT.map(([t, d]) => <div key={t}><dt>{t}</dt><dd>{d}</dd></div>)}</dl>
      <p>
        Missing something? <a href={`${brand.repository}/issues`}>Suggest it on GitHub</a>.
      </p>
    </main>
  );
}
