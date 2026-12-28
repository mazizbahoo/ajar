import { lexer, type Token, type Tokens } from 'marked';
import { Fragment, useMemo, useState, type ReactNode } from 'react';
import { Symbol } from '../Symbol';
import { imageOfToken, imageTag, rowsOf, safeLink, unescaped, type MarkdownImage } from './model';
import './markdown.css';

/** What stands around the text: where its pictures come from, and what a press on a link does. */
export interface Around {
  image(image: MarkdownImage, isInline: boolean): ReactNode;
  open(url: string): void;
  copy: string;
}

/** Text in GitHub's Markdown. It is only ever turned into elements of ours: no markup in it reaches the page. */
export function Markdown({ text, around }: { text: string; around: Around }) {
  const blocks = useMemo(() => lexer(text, { gfm: true }), [text]);
  return (
    <div className="markdown">
      <Blocks tokens={blocks} around={around} />
    </div>
  );
}

function Blocks({ tokens, around }: { tokens: Token[]; around: Around }) {
  return tokens.map((t, i) => <Block key={i} token={t as Tokens.Generic} around={around} />);
}

function Block({ token: t, around }: { token: Tokens.Generic; around: Around }) {
  switch (t.type) {
    case 'heading':
      return (
        <div role="heading" aria-level={t.depth} className="markdown-heading" data-level={Math.min(t.depth, 3)}>
          <Rows tokens={t.tokens!} around={around} />
        </div>
      );
    case 'paragraph':
      return <Rows tokens={t.tokens!} around={around} />;
    case 'text':
      return <Rows tokens={t.tokens ?? [t]} around={around} />;
    case 'html':
      return <Rows tokens={[t]} around={around} />;
    case 'list':
      return <List token={t as Tokens.List} around={around} />;
    case 'code':
      return <Code language={t.lang} text={t.text} around={around} />;
    case 'blockquote':
      return (
        <blockquote>
          <Blocks tokens={t.tokens!} around={around} />
        </blockquote>
      );
    case 'table':
      return <Table token={t as Tokens.Table} around={around} />;
    case 'hr':
      return <hr />;
    default:
      return null;
  }
}

/** A paragraph, where a picture larger than its line stands on one of its own. */
function Rows({ tokens, around }: { tokens: Token[]; around: Around }) {
  return rowsOf(tokens).map((r, i) =>
    'image' in r ? (
      <Fragment key={i}>{around.image(r.image, false)}</Fragment>
    ) : (
      <p key={i}>
        <Inline tokens={r.line} around={around} />
      </p>
    ),
  );
}

function Inline({ tokens, around }: { tokens: Token[]; around: Around }) {
  return tokens.map((token, i) => {
    const t = token as Tokens.Generic;
    const inside = () => (t.tokens ? <Inline tokens={t.tokens} around={around} /> : unescaped(t.text));
    switch (t.type) {
      case 'strong':
        return <strong key={i}>{inside()}</strong>;
      case 'em':
        return <em key={i}>{inside()}</em>;
      case 'del':
        return <del key={i}>{inside()}</del>;
      case 'codespan':
        return <code key={i}>{t.text}</code>;
      case 'br':
        return <br key={i} />;
      case 'link':
        return safeLink(t.href) ? (
          <a key={i} role="link" title={t.title || t.href} onClick={() => around.open(t.href)}>
            {inside()}
          </a>
        ) : (
          <Fragment key={i}>{inside()}</Fragment>
        );
      case 'image':
        return <Fragment key={i}>{around.image(imageOfToken(t as Tokens.Image), true)}</Fragment>;
      case 'html': {
        const image = imageTag(t.raw.trim());
        if (image) return <Fragment key={i}>{around.image(image, true)}</Fragment>;
        return /^<br\s*\/?>$/i.test(t.raw.trim()) ? <br key={i} /> : <Fragment key={i}>{t.raw.replace(/<!--[\s\S]*?-->|<\/?[a-z][^>]*>/gi, '')}</Fragment>;
      }
      case 'checkbox':
        return null;
      case 'text':
        return <Fragment key={i}>{inside()}</Fragment>;
      default:
        return <Fragment key={i}>{t.text ?? t.raw}</Fragment>;
    }
  });
}

function List({ token: t, around }: { token: Tokens.List; around: Around }) {
  const first = +(t.start || 1);
  const digits = String(first + t.items.length - 1).length;
  return (
    <div role="list" className="markdown-list">
      {t.items.map((item, i) => (
        <div key={i} role="listitem">
          {item.task ? (
            <span className="markdown-marker" data-checked={item.checked}>
              <Symbol name={item.checked ? 'checkmark.square.fill' : 'square'} />
            </span>
          ) : (
            <span className="markdown-marker" data-ordered={t.ordered || undefined}>
              {t.ordered ? `${String(first + i).padStart(digits, '\u2007')}.` : '•'}
            </span>
          )}
          <div className="markdown">
            <Blocks tokens={item.tokens} around={around} />
          </div>
        </div>
      ))}
    </div>
  );
}

function Code({ language, text, around }: { language?: string; text: string; around: Around }) {
  const [copied, setCopied] = useState(false);
  const copy = () => {
    void navigator.clipboard.writeText(text).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1200);
    });
  };
  return (
    <div className="markdown-code">
      <header>
        <span>{language?.split(/\s/)[0]}</span>
        <button title={around.copy} aria-label={around.copy} tabIndex={-1} onClick={copy}>
          <Symbol name={copied ? 'checkmark' : 'doc.on.doc'} />
        </button>
      </header>
      <pre>{text}</pre>
    </div>
  );
}

function Table({ token: t, around }: { token: Tokens.Table; around: Around }) {
  const cells = (row: Tokens.TableCell[], Cell: 'th' | 'td') =>
    row.map((c, i) => (
      <Cell key={i} style={{ textAlign: t.align[i] ?? 'left' }}>
        <Inline tokens={c.tokens} around={around} />
      </Cell>
    ));
  return (
    <div className="markdown-table">
      <table>
        <thead>
          <tr>{cells(t.header, 'th')}</tr>
        </thead>
        <tbody>
          {t.rows.map((r, i) => (
            <tr key={i}>{cells(r, 'td')}</tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
