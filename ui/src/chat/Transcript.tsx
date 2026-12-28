import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { bridge, send } from '../bridge';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import { t } from '../t';
import { matches } from './find';
import { timeOf, type Chat, type Message, type Segment, type Source, type Tool } from './model';
import { Citations, CopyButton, open, Reply } from './Reply';
import './transcript.css';

export interface Find {
  query: string;
  current: number;
  found(count: number): void;
}
/** Below this a move back is the wheel settling, not the reader asking for it. */
const DELIBERATE = 2;

export function Transcript({ chat, surface, find, scale }: { chat: Chat; surface: 'palette' | 'window'; find?: Find; scale: number }) {
  const scroller = useRef<HTMLDivElement>(null);
  const column = useRef<HTMLDivElement>(null);
  const follows = useRef(true);
  const [isAway, setAway] = useState(false);
  const px = (n: number) => Math.round(n * scale);
  const follow = useCallback((on: boolean) => {
    follows.current = on;
    setAway(!on);
  }, []);
  const toEnd = useCallback(() => {
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, []);

  useEffect(() => {
    const el = scroller.current!;
    let last = { top: el.scrollTop, height: el.clientHeight };
    const moved = () => {
      const now = { top: el.scrollTop, height: el.clientHeight };
      if (now.top + now.height >= el.scrollHeight - px(44)) follow(true);
      else if (now.height === last.height && now.top < last.top - DELIBERATE) follow(false);
      last = now;
    };
    el.addEventListener('scroll', moved, { passive: true });
    // Pictures, formulas and folds change its height without a word to anyone.
    const grown = new ResizeObserver(() => follows.current && toEnd());
    grown.observe(el);
    grown.observe(column.current!);
    return () => {
      el.removeEventListener('scroll', moved);
      grown.disconnect();
    };
  }, [scale]);
  // What is sent always comes into view; a reply that grows only while its reader is at the end.
  useLayoutEffect(() => {
    follow(true);
    toEnd();
  }, [chat.messages.length]);
  useLayoutEffect(() => {
    if (follows.current) toEnd();
  }, [chat]);

  useFind(column, find, chat, () => follow(false));
  const query = find?.query ?? '';
  const last = chat.messages.at(-1);
  return (
    <div className="transcript" data-surface={surface} onCopy={copySelection}>
      <ScrollArea scroller={scroller} dissolve={surface === 'palette' ? { top: px(78), bottom: px(80) } : undefined}>
        <div className="transcript-column" ref={column} data-selectable>
          {chat.messages.map((m) => (
            <Bubble
              key={m.id}
              message={m}
              status={m === last ? chat.status : null}
              expands={chat.expands}
              regenerates={m === last && chat.regenerates && !chat.streaming}
              chooses={m === last && chat.chooses && !chat.streaming}
              query={query}
            />
          ))}
          {chat.tokens !== null && <div className="transcript-tokens">{t('%@ tokens', chat.tokens.toLocaleString())}</div>}
        </div>
      </ScrollArea>
      <button
        className="transcript-latest"
        data-shown={isAway || undefined}
        tabIndex={-1}
        inert={!isAway}
        title={t('Jump to Latest')}
        aria-label={t('Jump to Latest')}
        onClick={() => {
          follow(true);
          toEnd();
        }}
      >
        <Symbol name="arrow.down" />
      </button>
    </div>
  );
}

// ---- Find

/** Marks every match over the drawn text, which stays as it is. */
function useFind(column: React.RefObject<HTMLElement | null>, find: Find | undefined, chat: Chat, leave: () => void) {
  const shown = useRef('');
  useLayoutEffect(() => {
    const names = ['chat-match', 'chat-current'];
    const clear = () => names.forEach((n) => CSS.highlights.delete(n));
    if (!find?.query) {
      clear();
      shown.current = '';
      return;
    }
    const all = [...column.current!.querySelectorAll<HTMLElement>('[data-leaf]')].flatMap((leaf) => rangesIn(leaf, find.query));
    const current = all.length ? Math.min(find.current, all.length - 1) : -1;
    find.found(all.length);
    CSS.highlights.set('chat-match', new Highlight(...all.filter((_, i) => i !== current)));
    CSS.highlights.set('chat-current', new Highlight(...all.slice(current < 0 ? all.length : current, current + 1)));
    const at = `${find.query} ${current}`;
    if (current >= 0 && shown.current !== at) {
      leave();
      const el = column.current!.closest('.scroller')!;
      const [box, view] = [all[current]!.getBoundingClientRect(), el.getBoundingClientRect()];
      const isStill = document.documentElement.hasAttribute('data-still');
      el.scrollBy({ top: box.top + box.height / 2 - view.top - view.height / 2, behavior: isStill ? 'instant' : 'smooth' });
    }
    shown.current = at;
    return clear;
  }, [find?.query, find?.current, chat]);
}
function rangesIn(leaf: HTMLElement, query: string): Range[] {
  const nodes: { node: Text; start: number }[] = [];
  let text = '';
  const walk = document.createTreeWalker(leaf, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, (n) => {
    if (n instanceof HTMLElement && n.dataset.unfound !== undefined) {
      if (n.dataset.source) text += '\ufffc';
      return NodeFilter.FILTER_REJECT;
    }
    if (n instanceof Text) nodes.push({ node: n, start: text.length }), (text += n.data);
    else if (n.nodeName === 'BR') text += '\n';
    return NodeFilter.FILTER_ACCEPT;
  });
  while (walk.nextNode());
  return matches(text, query).map(([from, to]) => {
    const range = new Range();
    const first = nodes.findLast((n) => n.start <= from)!;
    const last = nodes.findLast((n) => n.start < to)!;
    range.setStart(first.node, from - first.start);
    range.setEnd(last.node, Math.min(to - last.start, last.node.length));
    return range;
  });
}

/** What was picked, with each formula as it was written and without the buttons between. */
function copySelection(e: React.ClipboardEvent) {
  const selection = getSelection();
  if (!selection || selection.isCollapsed || (e.target as Element).closest('input, textarea')) return;
  const copy = document.createElement('div');
  copy.className = 'transcript-copy';
  for (let i = 0; i < selection.rangeCount; i += 1) copy.append(selection.getRangeAt(i).cloneContents());
  copy.querySelectorAll('[data-uncopied], .reply-cite').forEach((el) => el.remove());
  copy.querySelectorAll<HTMLElement>('[data-source]').forEach((el) => el.replaceWith(el.dataset.source!));
  document.body.append(copy);
  e.clipboardData.setData('text/plain', copy.innerText);
  copy.remove();
  e.preventDefault();
}

// ---- One message

interface BubbleProps {
  message: Message;
  status: string | null;
  expands: boolean;
  regenerates: boolean;
  chooses: boolean;
  query: string;
}
const Bubble = memo(function Bubble({ message: m, status, expands, regenerates, chooses, query }: BubbleProps) {
  const isEmpty = !m.mine && m.state === 'streaming' && !m.segments?.length;
  const time = <time>{timeOf(m.at)}</time>;
  return (
    <article className="message" data-mine={m.mine || undefined}>
      {isEmpty ? (
        <div className="message-waits">
          <i className="spinner" />
          {status}
        </div>
      ) : (
        <div className="message-body">
          {m.images > 0 && (
            <div className="message-images">
              {Array.from({ length: m.images }, (_, i) => (
                <img key={i} src={bridge.iconUrl(`chat:${m.id}/${i}`, 256)} alt="" draggable={false} />
              ))}
            </div>
          )}
          {m.documents.length > 0 && (
            <div className="message-documents">
              {m.documents.map((d, i) => (
                <span key={i} aria-label={t('Attached file %@', d.name)}>
                  <Symbol name={d.symbol} />
                  {d.name}
                </span>
              ))}
            </div>
          )}
          {m.mine ? m.text && <div className="message-text" data-leaf>{m.text}</div> : <Answer message={m} expands={expands} chooses={chooses} query={query} />}
        </div>
      )}
      {m.state !== 'streaming' && (
        <footer data-uncopied>
          {m.mine && time}
          <CopyButton label={t('Copy Message')} copy={() => send('chat.copy', { id: m.id })} />
          {regenerates && (
            <button className="chat-action" tabIndex={-1} title={t('Regenerate Response')} aria-label={t('Regenerate Response')} onClick={() => send('chat.regenerate')}>
              <Symbol name="arrow.clockwise" />
            </button>
          )}
          {!m.mine && time}
        </footer>
      )}
    </article>
  );
});

function Answer({ message: m, expands, chooses, query }: { message: Message; expands: boolean; chooses: boolean; query: string }) {
  const { segments = [], sources = [], choices = [] } = m;
  const numbers = useMemo(() => new Map(sources.map((s, i) => [s.key, i + 1])), [m.sources]);
  return (
    <Citations value={numbers}>
      <div className="message-answer">
        {segments.map((s, i) => (
          <Piece key={i} segment={s} failed={m.state === 'failed' && i === segments.length - 1} expands={expands} query={query} />
        ))}
        {chooses && m.state === 'complete' && choices.length > 0 && <Choices all={choices} />}
        {sources.length > 0 && <Sources all={sources} />}
      </div>
    </Citations>
  );
}
function Piece({ segment: s, failed, expands, query }: { segment: Segment; failed: boolean; expands: boolean; query: string }) {
  switch (s.t) {
    case 'text':
      return <Reply text={s.text} arriving={s.arriving} failed={failed} />;
    case 'search':
      return (
        <div className="message-step" data-uncopied>
          {s.done ? <Symbol name="globe" /> : <i className="spinner" />}
          <span>{s.done ? t('Searched web') : t('Searching web')}</span>
          {s.query && <span className="message-faint">· {s.query}</span>}
        </div>
      );
    case 'tools':
      return <Tools {...s} />;
    case 'thought':
      return <Thought {...s} expands={expands} query={query} />;
  }
}
function ToolRow({ use }: { use: Tool }) {
  return (
    <div className="message-step" data-failed={use.state === 'failed' || undefined}>
      {use.state === 'running' ? <i className="spinner" /> : <Symbol name={use.state === 'failed' ? 'exclamationmark.triangle' : 'wrench.and.screwdriver'} />}
      <span>{use.label}</span>
    </div>
  );
}
/** Calls with nothing between them: the one that runs, then a count that opens to each. */
function Tools({ uses, running, title, failed }: { uses: Tool[]; running: number | null; title: string; failed: boolean }) {
  const [isOpen, setOpen] = useState(false);
  const only = uses.length === 1 ? uses[0] : running !== null ? uses[running] : undefined;
  return (
    <div className="message-tools" data-uncopied>
      {only ? (
        <ToolRow use={only} />
      ) : (
        <>
          <button className="message-step" data-failed={failed || undefined} aria-expanded={isOpen} tabIndex={-1} onClick={() => setOpen(!isOpen)}>
            <Symbol name={failed ? 'exclamationmark.triangle' : 'wrench.and.screwdriver'} />
            <span>{title}</span>
            <span className="message-chevron">
              <Symbol name="chevron.down" weight={2.6} />
            </span>
          </button>
          {isOpen && (
            <div className="message-uses">
              {uses.map((u) => (
                <ToolRow key={u.id} use={u} />
              ))}
            </div>
          )}
        </>
      )}
    </div>
  );
}
function Thought({ text, title, thinks, expands, query }: { text: string; title: string; thinks: boolean; expands: boolean; query: string }) {
  // Unset until the reader folds it, so that a changed setting reaches every one they left alone.
  const [chosen, setChosen] = useState<boolean>();
  // A match in a fold would be found and not be seen.
  const isOpen = (chosen ?? expands) || (query !== '' && matches(text, query).length > 0);
  return (
    <div className="message-thought">
      <button className="message-step" data-uncopied aria-expanded={isOpen} aria-label={isOpen ? t('Hide reasoning') : t('Show reasoning')} tabIndex={-1} onClick={() => setChosen(!isOpen)}>
        {thinks ? <i className="spinner" data-mini /> : <Symbol name="brain" />}
        <span>{title}</span>
        <span className="message-chevron" data-side>
          <Symbol name="chevron.right" />
        </span>
      </button>
      {isOpen && <div className="message-reasoning" data-leaf>{text}</div>}
    </div>
  );
}

// ---- Under a reply

/** The answers a reply offers, any of which can be sent with a press. */
export function Choices({ all }: { all: string[] }) {
  return (
    <div className="chat-chips" role="group" aria-label={t('Suggested replies')} data-uncopied>
      {all.map((text, i) => (
        <button key={i} className="chat-chip glass" tabIndex={-1} title={t('Reply “%@”', text)} onClick={() => send('chat.choose', { text })}>
          <Symbol name="arrow.turn.down.right" />
          <span>{text}</span>
        </button>
      ))}
    </div>
  );
}
function Sources({ all }: { all: Source[] }) {
  return (
    <div className="message-sources" data-uncopied>
      <h4>{t('Sources')}</h4>
      <div className="chat-chips">
        {all.map((s, i) => (
          <button key={s.key} className="chat-chip glass" tabIndex={-1} title={s.url} aria-label={t('Source %@: %@, %@', i + 1, s.title, s.host ?? s.title)} onClick={(e) => open(e, s.url)}>
            <b>{i + 1}</b>
            <span>{s.title}</span>
            {s.host && <small>{s.host}</small>}
          </button>
        ))}
      </div>
    </div>
  );
}

/** Nothing said yet: that it can be asked, or why it can't. */
export function EmptyChat({ message }: { message: string | null }) {
  return (
    <div className="chat-empty">
      <Symbol name="sparkles" size="calc(26px * var(--scale))" weight={1.6} />
      <p>{t('Ask anything')}</p>
      {message ? (
        <>
          <small>{message}</small>
          <button className="chat-configure" tabIndex={-1} onClick={() => send('chat.configure')}>
            {t('Configure AI')}
          </button>
        </>
      ) : (
        <small>
          {t('Send a message')} <kbd className="keycap">↵</kbd>
        </small>
      )}
    </div>
  );
}
