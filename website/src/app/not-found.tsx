import Link from 'next/link';

export default function Missing() {
  return (
    <main id="main" className="prose narrow">
      <h1>This page isn’t here</h1>
      <p>
        It may have moved. Look for it in the <Link href="/docs/">docs</Link>, or go <Link href="/">home</Link>.
      </p>
    </main>
  );
}
