import { DocLink } from '../components/chrome';
import { base, brand, isBeta, notice, releases, version } from '../lib/site';
import sizes from '../shots.json';

function Shot({ name, alt }: { name: keyof typeof sizes; alt: string }) {
  const [w = 0, h = 0] = sizes[name];
  return <img src={`${base}/shots/${name}.webp`} width={w / 2} height={h / 2} alt={alt} loading="lazy" />;
}
const [first = brand.tagline, rest = ''] = brand.tagline.split(/(?<=,) /);

const MORE = [
  'features/calculator', 'features/file-search', 'features/emoji', 'features/snippets', 'launcher/quicklinks', 'launcher/widgets', 'features/calendar', 'features/dictation', 'features/dictionary', 'features/rooms',
  'features/navigation', 'launcher/system-actions', 'launcher/commands', 'launcher/uninstall', 'features/camera', 'ai/mcp', 'features/sync', 'reference/hotkeys', 'reference/deeplinks', 'reference/backup',
];

export default function Home() {
  return (
    <main id="main" className="home">
      <section className="hero">
        <div className="lid">
          <h1>
            {first} <span>{rest}</span>
          </h1>
        </div>
        <div className="rim">
          <p>A launcher for Windows 11. Press the Windows key, type a few letters, and you are there.</p>
          <div className="rim-get">
            <a className="button" href={releases}>
              Download for Windows
            </a>
            <small>
              {version}
              {isBeta && ' beta'}, free and open source
            </small>
          </div>
        </div>
        <div className="jar">
          <iframe src={`${base}/demo/index.html`} title={`The ${brand.name} palette, with sample apps to try`} />
        </div>
        <p className="under-jar">
          This is the real interface with sample apps. Click it and type <kbd>12% of 80</kbd>, <kbd>clip</kbd> or <kbd>emoji</kbd>. <kbd>Tab</kbd> leaves it.
        </p>
      </section>

      <section className="shelf" aria-label="Features">
        <figure className="wide">
          <Shot name="clipboard" alt="The clipboard history with a copied picture and its details" />
          <figcaption>
            <h2>What you copied is still there</h2>
            <p>Text, pictures, files and colors, searchable down to the words inside a screenshot. Secrets from your password manager are never kept.</p>
            <DocLink path="features/clipboard" />
          </figcaption>
        </figure>
        <figure className="tall">
          <Shot name="notes" alt="A note with headings, lists and a ticked task" />
          <figcaption>
            <h2>Notes that are just files</h2>
            <p>Markdown in a small window that floats beside your work.</p>
            <DocLink path="features/notes" />
          </figcaption>
        </figure>
        <figure>
          <Shot name="quick-action" alt="Fix Grammar showing which words it changes" />
          <figcaption>
            <h2>Fix a sentence where it stands</h2>
            <p>Select text in any app and press a shortcut. It is corrected, rewritten, translated or summed up.</p>
            <DocLink path="ai/quick-actions" />
          </figcaption>
        </figure>
        <figure className="wide">
          <Shot name="chat" alt="The AI Chat window with code, a table and formulas" />
          <figcaption>
            <h2>Ask the model you choose</h2>
            <p>One that runs on your PC, a tool you are signed in to, or your own key. Off until you turn it on.</p>
            <DocLink path="ai" />
          </figcaption>
        </figure>
        <figure>
          <Shot name="layout" alt="The editor for a window layout with two windows side by side" />
          <figcaption>
            <h2>Every window in its place</h2>
            <p>Halves and thirds by shortcut, and whole layouts over all your displays.</p>
            <DocLink path="features/window-management" />
          </figcaption>
        </figure>
        <figure className="wide">
          <Shot name="extension" alt="An extension showing a list with details beside it" />
          <figcaption>
            <h2>Runs extensions made for Raycast</h2>
            <p>From their public store, drawn with our own lists and forms. We try 35 of them on Windows, and 32 work.</p>
            <DocLink path="extensions/compatibility" />
          </figcaption>
        </figure>
      </section>

      <section className="more">
        <h2>Also in the jar</h2>
        <ul>
          {MORE.map((p) => (
            <li key={p}>
              <DocLink path={p} />
            </li>
          ))}
        </ul>
      </section>

      <section className="split">
        <div>
          <h2>Coming from Raycast?</h2>
          <p>Bring your clipboard history, snippets, quicklinks, favorites and shortcuts. It needs Raycast 2.0 or later.</p>
          <DocLink path="reference/import-from-raycast">How the import works</DocLink>
        </div>
        <ol>
          <li>In Raycast, run <strong>Export Settings &amp; Data</strong> and choose a password.</li>
          <li>In {brand.name}, open <strong>Settings → Backup</strong> and choose the file.</li>
          <li>Tick what you want. A summary says what came over and what didn’t.</li>
        </ol>
      </section>

      <section className="split">
        <div>
          <h2>It minds its own business</h2>
          <p>A launcher sees your clipboard, your files and what you type. So it matters what it does with them.</p>
          <DocLink path="permissions">Everything it can see</DocLink>
        </div>
        <ul>
          <li><strong>No account, no telemetry.</strong> There is no server of ours to send anything to.</li>
          <li><strong>Off means off.</strong> A feature you don’t use neither scans nor listens.</li>
          <li><strong>Secrets stay with Windows.</strong> Keys and passwords are kept in the Credential Manager.</li>
          <li><strong>You can read all of it.</strong> The <a href={brand.repository}>source</a> is open under the AGPL-3.0.</li>
        </ul>
      </section>

      <section className="get" id="download">
        <h2>Open it up</h2>
        <p>
          For Windows 11 on ordinary and ARM PCs, as an installer that needs no administrator, or as a folder you can carry with you.
        </p>
        <a className="button" href={releases}>
          Download for Windows
        </a>
        <p className="fine">
          {brand.name} isn’t signed with a Windows certificate yet, so SmartScreen warns you once. <DocLink path="install">What to do then</DocLink>. It is an unofficial port of <a href={notice}>Tinycast</a>.
        </p>
      </section>
    </main>
  );
}
