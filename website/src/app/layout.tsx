import type { Metadata } from 'next';
import { Footer, Header } from '../components/chrome';
import { base, brand, origin } from '../lib/site';
import '../fonts.gen.css';
import './site.css';

const description = `${brand.name} is a free, open-source launcher for Windows 11: apps, clipboard history, window management, notes, AI and Raycast extensions behind one shortcut.`;
export const metadata: Metadata = {
  metadataBase: new URL(origin),
  title: { default: `${brand.name}: ${brand.tagline}`, template: `%s · ${brand.name}` },
  description,
  icons: { icon: `${base}/brand/favicon.svg`, apple: `${base}/brand/apple-touch-icon-180.png` },
  openGraph: { title: brand.name, description, images: [`${base}/brand/logo-512.png`], type: 'website' },
};

export default function Layout({ children }: { children: React.ReactNode }) {
  const f = brand.websiteFonts;
  const look = `:root{--accent:${brand.accent};--accent-on-dark:${brand.accentOnDark};--heading:'${f.heading} Variable',system-ui,sans-serif;--body:'${f.body} Variable',system-ui,sans-serif;--mono:'${f.mono} Variable',ui-monospace,monospace}`;
  return (
    <html lang="en">
      <head>
        <style dangerouslySetInnerHTML={{ __html: look }} />
      </head>
      <body>
        <a className="skip" href="#main">
          Skip to the content
        </a>
        <Header />
        {children}
        <Footer />
      </body>
    </html>
  );
}
