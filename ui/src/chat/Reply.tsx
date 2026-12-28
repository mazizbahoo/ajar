import { createContext, Fragment, memo, use, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { send } from '../bridge';
import { tokens } from '../syntax/highlight';
import { Symbol } from '../Symbol';
import { t } from '../t';
import { parse, type Block, type Item } from './blocks';
import { anchors, type Anchor } from './find';
import { inline, plainOf, type Span } from './inline';
import { draw } from './maths';

/** A reply's source numbers by their address; empty until it is done. */
export const Citations = createContext<Map<string, number>>(new Map());

/** A reply's text. `failed` marks where it broke off. */
export const Reply = memo(function Reply({ text, arriving, failed }: { text: string; arriving: boolean; failed: boolean }) {
  const blocks = useMemo(() => parse(text, arriving), [text, arriving]);
  return (
    <div className="reply">
      {blocks.map((b, i) => (
        <div key={i} className="reply-block" data-failed={(failed && i === blocks.length - 1) || undefined}>
          <Part block={b} plain={failed && i === blocks.length - 1} />
        </div>
      ))}
    </div>
  );
});

const same = (a: { block: Block; plain?: boolean }, b: { block: Block; plain?: boolean }) =>
  a.plain === b.plain && (a.block === b.block || JSON.stringify(a.block) === JSON.stringify(b.block));
/** Drawn anew only when it changed: a long reply that streams changes at its end. */
const Part = memo(function Part({ block: b, plain = false }: { block: Block; plain?: boolean }) {
  switch (b.t) {
    case 'heading':
      return (
        <div role="heading" aria-level={b.level} className="reply-heading" data-level={Math.min(b.level, 3)}>
          <Line text={b.text} />
        </div>
      );
    case 'paragraph':
      return (
        <p>
          <Line text={b.text} />
        </p>
      );
    case 'list':
      return <List start={b.start} items={b.items} />;
    case 'code':
      return <Code language={b.language} text={b.text} plain={plain} />;
    case 'quote':
      return <blockquote>{b.blocks.map((inner, i) => <Part key={i} block={inner} />)}</blockquote>;
    case 'table':
      return (
        <table>
          <thead>
            <tr>{b.header.map((cell, i) => <th key={i} align={b.align[i]}><Line text={cell} /></th>)}</tr>
          </thead>
          <tbody>
            {b.rows.map((row, r) => (
              <tr key={r}>{row.map((cell, i) => <td key={i} align={b.align[i]}><Line text={cell} /></td>)}</tr>
            ))}
          </tbody>
        </table>
      );
    case 'math':
      return <div className="reply-equation"><Formula tex={b.tex} display source={b.source} /></div>;
    case 'pendingMath':
      return <div className="reply-equation" data-pending>…</div>;
    case 'rule':
      return <hr />;
  }
}, same);

function List({ start, items }: { start: number | null; items: Item[] }) {
  // Wide enough for the longest number, so that every item's text starts on one line.
  const digits = start === null ? 1 : String(start + Math.max(items.length - 1, 0)).length + 1;
  return (
    <div role="list" className="reply-list" style={{ '--digits': digits } as React.CSSProperties}>
      {items.map((item, i) => (
        <div role="listitem" key={i}>
          <span className="reply-marker">{item.checked !== null ? (item.checked ? '☑' : '☐') : start !== null ? `${start + i}.` : '•'}</span>
          <div>{item.blocks.map((b, k) => <Part key={k} block={b} />)}</div>
        </div>
      ))}
    </div>
  );
}

function Code({ language, text, plain }: { language: string | null; text: string; plain: boolean }) {
  const all = useMemo(() => {
    const parts: ReactNode[] = [];
    let at = 0;
    for (const token of plain ? [] : tokens(text, language)) {
      if (token.start > at) parts.push(text.slice(at, token.start));
      parts.push(<span key={token.start} style={{ color: `var(--color-syntax-${token.kind})` }}>{text.slice(token.start, token.end)}</span>);
      at = token.end;
    }
    parts.push(text.slice(at));
    return parts;
  }, [text, language, plain]);
  return (
    <div className="reply-code">
      <header data-uncopied>
        <span>{language}</span>
        <CopyButton label={t('Copy Code')} copy={() => send('chat.copyText', { text })} />
      </header>
      <pre data-leaf>{all}</pre>
    </div>
  );
}

/** Says for a moment that it did. */
export function CopyButton({ label, copy }: { label: string; copy: () => void }) {
  const [copied, setCopied] = useState(0);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(0), 1200);
    return () => clearTimeout(timer);
  }, [copied]);
  const title = copied ? t('Copied') : label;
  return (
    <button
      className="chat-action"
      data-done={copied ? true : undefined}
      tabIndex={-1}
      title={title}
      aria-label={title}
      onClick={() => {
        copy();
        setCopied(Date.now());
      }}
    >
      <Symbol name={copied ? 'checkmark' : 'square.on.square'} />
    </button>
  );
}

// ---- Within a line

function Line({ text }: { text: string }) {
  const numbers = use(Citations);
  const spans = useMemo(() => inline(text), [text]);
  const cited = useMemo(() => anchors(spans, numbers), [spans, numbers]);
  return <span data-leaf>{drawn(spans, 0, Infinity, cited)}</span>;
}

/** The numbers stand between the words, wherever a sentence ends. */
function drawn(spans: Span[], from: number, end: number, cited: Anchor[]): ReactNode[] {
  const all: ReactNode[] = [];
  let at = from;
  spans.forEach((s, i) => {
    const start = at;
    at += plainOf([s]).length;
    const within = cited.filter((a) => a.offset > start && a.offset < at);
    all.push(<Fragment key={i}>{one(s, start, at, within)}</Fragment>);
    if (at < end) all.push(...cited.filter((a) => a.offset === at).map((a) => <Cite key={`${i} ${a.number}`} anchor={a} />));
  });
  return all;
}
function one(s: Span, start: number, end: number, cited: Anchor[]): ReactNode {
  switch (s.t) {
    case 'text':
      return cut(s.text, start, cited);
    case 'code':
      return <code>{cut(s.text, start, cited)}</code>;
    case 'break':
      return <br />;
    case 'math':
      return <Formula tex={s.tex} display={s.display} source={s.source} />;
    case 'link':
      return (
        <a href={s.url} title={s.url} tabIndex={-1} onClick={(e) => open(e, s.url)}>
          {drawn(s.inside, start, end, cited)}
        </a>
      );
    default: {
      const Tag = s.t;
      return <Tag>{drawn(s.inside, start, end, cited)}</Tag>;
    }
  }
}
function cut(text: string, start: number, cited: Anchor[]): ReactNode {
  if (!cited.length) return text;
  const all: ReactNode[] = [];
  let at = 0;
  for (const a of cited) {
    all.push(text.slice(at, a.offset - start), <Cite key={`${a.offset} ${a.number}`} anchor={a} />);
    at = a.offset - start;
  }
  return [...all, text.slice(at)];
}
export function open(e: React.MouseEvent, url: string) {
  e.preventDefault();
  void send('chat.open', { url });
}
function Cite({ anchor: { url, number } }: { anchor: Anchor }) {
  return (
    <a className="reply-cite" data-unfound href={url} title={url} tabIndex={-1} onClick={(e) => open(e, url)}>
      [{number}]
    </a>
  );
}
/** Drawn as the browser's own maths; what is copied of it is its source. */
function Formula({ tex, display, source }: { tex: string; display: boolean; source: string }) {
  const at = useRef<HTMLSpanElement>(null);
  useEffect(() => draw(tex, display, at.current!), [tex, display]);
  return <span ref={at} className="reply-math" data-unfound data-source={source} aria-label={source} role="math" />;
}
