import { StrictMode, Suspense, lazy, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import '@fontsource-variable/inter/opsz.css';
import '../tokens.css';
import './base.css';
import { bridge, connect, isTauri, view } from './bridge';
import { applyLook } from './look';
import { setCatalog } from './t';
import { publishSprings } from './spring';
import type { Look } from './types';

/** One bundle, one view per window: a window downloads only its own. */
const views = {
  palette: lazy(() => import('./palette/Palette').then((m) => ({ default: m.Palette }))),
  dialog: lazy(() => import('./dialog/Dialog').then((m) => ({ default: m.Dialog }))),
  quicklook: lazy(() => import('./quicklook/QuickLook').then((m) => ({ default: m.QuickLook }))),
  settings: lazy(() => import('./settings/Settings').then((m) => ({ default: m.Settings }))),
  intro: lazy(() => import('./onboarding/Intro').then((m) => ({ default: m.Intro }))),
  onboarding: lazy(() => import('./onboarding/Onboarding').then((m) => ({ default: m.Onboarding }))),
  notes: lazy(() => import('./notes/Notes').then((m) => ({ default: m.Notes }))),
  chat: lazy(() => import('./chat/ChatWindow').then((m) => ({ default: m.ChatWindow }))),
  flyout: lazy(() => import('./flyout/Flyout').then((m) => ({ default: m.Flyout }))),
  quickaction: lazy(() => import('./quickaction/QuickAction').then((m) => ({ default: m.QuickAction }))),
  camera: lazy(() => import('./camera/Camera').then((m) => ({ default: m.Camera }))),
  dictation: lazy(() => import('./dictation/Dictation').then((m) => ({ default: m.Dictation }))),
  output: lazy(() => import('./output/Output').then((m) => ({ default: m.Output }))),
  preview: lazy(() => import('./preview/Preview').then((m) => ({ default: m.Preview }))),
  hud: lazy(() => import('./hud/Hud').then((m) => ({ default: m.Hud }))),
} as const;

/** The page's own texts in every language but English; only the one in use is fetched. */
const catalogs = import.meta.glob<Parameters<typeof setCatalog>[0]>('./locale/*.json', { import: 'default' });

function Window() {
  const [look, setLook] = useState<Look | null>(null);
  useEffect(() => {
    const show = (next: Look) => {
      applyLook(next, ['palette', 'hud', 'dialog', 'quicklook', 'notes', 'flyout', 'quickaction', 'camera', 'dictation'].includes(view));
      setLook(next);
    };
    const stop = bridge.listen((event, payload) => event === 'look' && show(payload as Look));
    void bridge.invoke<Look>('look').then(async (first) => {
      // The language is the same until the app starts again.
      const words = catalogs[`./locale/${first.language}.json`];
      if (words) setCatalog(await words());
      show(first);
    });
    return stop;
  }, []);
  const View = views[view as keyof typeof views];
  if (!look || !View) return null;
  return (
    <Suspense>
      <View look={look} />
    </Suspense>
  );
}

publishSprings();
document.documentElement.dataset.host = isTauri ? 'app' : 'browser';
document.documentElement.dataset.view = view;
// The app draws its own menus; the browser's belongs to a browser.
window.addEventListener('contextmenu', (e) => e.preventDefault());
void connect().then(() => createRoot(document.getElementById('root')!).render(<StrictMode><Window /></StrictMode>));
