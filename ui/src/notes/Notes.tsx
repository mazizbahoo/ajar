import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode } from 'react';
import { bridge, send } from '../bridge';
import { KeyCaps } from '../KeyCaps';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import { counted, t } from '../t';
import type { Look } from '../types';
import type { Action, Formatting } from './editing';
import { Editor } from './editor';
import type { Span } from './markdown';
import './notes.css';

interface Row {
  id: string;
  title: string;
  name: string;
}
interface Switcher {
  query: string;
  rows: Row[];
  searching: boolean;
  selection: string | null;
  renaming: string | null;
  focus: number;
}
interface View {
  title: string;
  note: boolean;
  renders: boolean;
  bar: boolean;
  expanded: boolean;
  fits: boolean;
  switcher: Switcher | null;
}
interface Note {
  id: string | null;
  source: string;
  epoch: number;
  caret: number;
}

const GLYPH = 'var(--size-note-glyph)';
const PLAIN: Formatting = { heading: null, inline: [], link: false, codeBlock: false, quote: false, list: null };

export function Notes({ look }: { look: Look }) {
  const [view, setView] = useState<View | null>(null);
  const [note, setNote] = useState<Note | null>(null);
  useEffect(() => {
    const stop = bridge.listen((event, payload) => {
      if (event === 'notes') setView(payload as View);
      if (event === 'note') setNote(payload as Note);
    });
    void send('notes.ready');
    return stop;
  }, []);
  return view && note ? <Window view={view} note={note} look={look} /> : null;
}

function Window({ view, note, look }: { view: View; note: Note; look: Look }) {
  const root = useRef<HTMLDivElement>(null);
  const editor = useRef<Editor>(null);
  const [formatting, setFormatting] = useState(PLAIN);
  /** Where the menu of headings stands, from the left. */
  const [menu, setMenu] = useState<number | null>(null);
  const [finding, setFinding] = useState(0);
  const [source, setSource] = useState(note.source);
  const { switcher } = view;
  const showsBar = view.bar && view.note;

  const fit = useCallback(() => {
    const el = root.current;
    if (!el) return;
    const text = el.querySelector<HTMLElement>('.note-text');
    const scroller = text?.closest<HTMLElement>('.scroller');
    const px = (name: string, of: Element = el) => parseFloat(getComputedStyle(of).getPropertyValue(name));
    const around = scroller ? el.clientHeight - scroller.clientHeight : 0;
    const wanted = text && scroller ? around + (text.lastElementChild?.getBoundingClientRect().bottom ?? 0) - text.getBoundingClientRect().top + px('padding-bottom', text) : 0;
    const room = switcher ? px('--switcher-room') : menu !== null ? px('--menu-room') : 0;
    const next = `${Math.ceil(wanted)}/${room}/${view.fits}`;
    if (next === el.dataset.fit) return;
    el.dataset.fit = next;
    void send('notes.height', { height: Math.ceil(wanted), room });
  }, [switcher, menu, view.fits]);
  useLayoutEffect(fit);
  useEffect(() => {
    // A narrower window wraps the text into more lines.
    const observer = new ResizeObserver(fit);
    observer.observe(root.current!);
    return () => observer.disconnect();
  }, [fit]);
  useEffect(() => {
    if (!showsBar) setMenu(null);
  }, [showsBar]);
  useEffect(() => {
    const close = () => setMenu(null);
    window.addEventListener('blur', close);
    return () => window.removeEventListener('blur', close);
  }, []);
  // A Quick Action works on what is selected here, and gives it back once it is done.
  const lent = useRef<{ turn: number; epoch: number; start: number; end: number; text: string } | null>(null);
  useEffect(
    () =>
      bridge.listen((event, payload) => {
        const e = editor.current;
        if (event === 'selection') {
          const { turn } = payload as { turn: number };
          const { start, end } = e?.selection ?? { start: 0, end: 0 };
          const text = e?.source.slice(start, end) ?? '';
          lent.current = { turn, epoch: note.epoch, start, end, text };
          void send('notes.answer', { turn, text });
        } else if (event === 'replace') {
          const { turn, text } = payload as { turn: number; text: string };
          const at = lent.current;
          // Written to since, it would put the answer in the wrong place.
          const fits = !!e && at?.turn === turn && at.epoch === note.epoch && e.source.slice(at.start, at.end) === at.text;
          if (fits) e.type(text, { start: at.start, end: at.end });
          lent.current = null;
          void send('notes.answer', { turn, replaced: fits });
        }
      }),
    [note.epoch],
  );
  // Whatever stood over the note gives it the keys back.
  useEffect(() => {
    if (!switcher && !finding) editor.current?.focus();
  }, [!switcher, !finding]);

  const act = (action: Action) => {
    editor.current?.focus();
    editor.current?.perform(action);
  };
  const keys = (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing || e.getModifierState('AltGraph')) return;
    const key = e.key.toLowerCase();
    if (e.key === 'Escape' && !e.repeat) {
      if (menu !== null) setMenu(null);
      else if (switcher?.renaming) void send('notes.renamed');
      else if (switcher) void send('notes.dismiss');
      else if (finding) setFinding(0);
      else void send('notes.hide');
      return e.preventDefault();
    }
    if (!e.ctrlKey || e.shiftKey) return;
    if (e.altKey) {
      if (key !== 't' || !view.bar) return;
      e.preventDefault();
      setMenu(null);
      if (!e.repeat) void send('notes.bar');
      return;
    }
    const chords: Record<string, () => void> = {
      n: () => void send('notes.create'),
      p: () => void send(switcher ? 'notes.dismiss' : 'notes.browse'),
      o: () => void send('notes.folder'),
      f: () => view.note && setFinding((n) => n + 1),
      w: () => void send(switcher ? 'notes.dismiss' : 'notes.hide'),
    };
    if (switcher && !switcher.renaming) chords.backspace = () => void send('notes.recycle');
    const chord = chords[key];
    if (!chord) return;
    e.preventDefault();
    if (!e.repeat) chord();
  };

  return (
    <div className="notes" ref={root} onKeyDown={keys} onMouseDownCapture={(e) => menu !== null && !(e.target as Element).closest('.note-headings, .note-heading') && setMenu(null)}>
      <header
        className="note-titlebar"
        onMouseDown={(e) => {
          if (e.button !== 0 || (e.target as Element).closest('button')) return;
          e.preventDefault();
          if (e.detail === 2) void send('notes.corner');
          else bridge.startDrag?.();
        }}
      >
        <h1>{view.title}</h1>
        <div className="glass note-actions">
          {!view.fits && <BarButton symbol="arrow.up.and.down.text.horizontal" title={t('Fit Window to Note')} act={() => void send('notes.fit')} />}
          <BarButton symbol="plus" title={t('Create Note')} keys="Ctrl+N" act={() => void send('notes.create')} />
          <BarButton symbol="rectangle.stack" title={t('Browse Notes')} keys="Ctrl+P" act={() => void send('notes.browse')} />
          <BarButton symbol="folder" title={t('Open Notes Folder')} keys="Ctrl+O" act={() => void send('notes.folder')} />
        </div>
      </header>
      {view.note ? (
        <>
          {finding > 0 && <Find key={note.epoch} source={source} asked={finding} editor={editor} done={() => setFinding(0)} />}
          <Text note={note} renders={view.renders} editor={editor} onSource={setSource} onFormatting={setFormatting} onDrawn={fit} />
          <footer className="note-footer" data-bar={showsBar || undefined}>
            <Counts source={source} />
            {showsBar && (
              <FormattingBar expanded={view.expanded} formatting={formatting} menu={menu !== null} setMenu={setMenu} act={act} still={!look.animations} />
            )}
          </footer>
          {menu !== null && (
            <div className="note-menu note-headings" role="menu" aria-label={t('Heading')} style={{ left: menu }}>
              {HEADINGS.map(([level, title]) => (
                <button
                  key={level}
                  role="menuitemradio"
                  aria-checked={formatting.heading === level}
                  tabIndex={-1}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => {
                    setMenu(null);
                    act({ do: 'heading', level });
                  }}
                >
                  <span className="note-check">{formatting.heading === level && <Symbol name="checkmark" size={14} />}</span>
                  <span className="note-label">{t(title)}</span>
                  <KeyCaps caps={['Ctrl', 'Alt', String(level)]} />
                </button>
              ))}
            </div>
          )}
        </>
      ) : (
        <div className="note-none">
          <Symbol name="text.page" size="var(--size-note-empty-glyph)" weight={1.6} />
          <p>{t('No Notes')}</p>
          <button className="glass" onClick={() => void send('notes.create')} autoFocus>
            {t('Create Note')}
          </button>
        </div>
      )}
      {switcher && (
        <>
          <div className="note-catcher" onMouseDown={() => void send('notes.dismiss')} />
          <SwitcherView switcher={switcher} />
        </>
      )}
    </div>
  );
}

function BarButton({ symbol, title, keys, act, lit, compact, children }: {
  symbol: string; title: string; keys?: string; act: () => void; lit?: boolean; compact?: boolean; children?: ReactNode;
}) {
  return (
    <button
      className="note-button"
      data-compact={compact || undefined}
      aria-label={title}
      aria-pressed={lit}
      title={keys ? `${title}  ${keys}` : title}
      tabIndex={compact ? -1 : undefined}
      // The caret stays where it is.
      onMouseDown={(e) => e.preventDefault()}
      onClick={act}
    >
      <Symbol name={symbol} size={GLYPH} />
      {children}
    </button>
  );
}

function Text({ note, renders, editor, onSource, onFormatting, onDrawn }: {
  note: Note;
  renders: boolean;
  editor: React.RefObject<Editor | null>;
  onSource: (source: string) => void;
  onFormatting: (f: Formatting) => void;
  onDrawn: () => void;
}) {
  const text = useRef<HTMLDivElement>(null);
  const epoch = useRef(note.epoch);
  const edits = useRef(0);
  const drawn = useRef(onDrawn);
  drawn.current = onDrawn;
  useLayoutEffect(() => {
    let waiting = 0;
    const e = new Editor(text.current!, {
      edited(source) {
        onSource(source);
        void send('notes.edit', { epoch: epoch.current, edit: ++edits.current, source });
        drawn.current();
      },
      moved(f, caret) {
        onFormatting(f ?? PLAIN);
        drawn.current();
        clearTimeout(waiting);
        waiting = window.setTimeout(() => void send('notes.caret', { epoch: epoch.current, at: caret }), 300);
      },
      open: (url) => void send('notes.open', { url }),
    });
    editor.current = e;
    return () => {
      clearTimeout(waiting);
      e.destroy();
      editor.current = null;
    };
  }, []);
  useLayoutEffect(() => {
    const e = editor.current!;
    [epoch.current, edits.current] = [note.epoch, 0];
    e.setRenders(renders);
    e.load(note.source, note.caret);
    onSource(note.source);
    e.focus();
  }, [note.epoch]);
  useLayoutEffect(() => editor.current!.setRenders(renders), [renders]);
  return (
    <ScrollArea className="note-scroll">
      <div
        ref={text}
        className="note-text"
        contentEditable
        suppressContentEditableWarning
        role="textbox"
        aria-multiline
        aria-label={t('Note')}
        spellCheck={false}
        autoCorrect="off"
        data-placeholder={t('Start writing…')}
      />
    </ScrollArea>
  );
}

function Counts({ source }: { source: string }) {
  const [words, setWords] = useState(0);
  useEffect(() => {
    const wait = setTimeout(() => {
      let n = 0;
      for (const s of new Intl.Segmenter(undefined, { granularity: 'word' }).segment(source)) if (s.isWordLike) n++;
      setWords(n);
    }, 60);
    return () => clearTimeout(wait);
  }, [source]);
  return (
    <p className="note-counts">
      {/* Where there is no room beside it, the count wraps out of sight whole. */}
      <i />
      <span>
        <span>{counted(words, '%@ word', '%@ words')}</span>
        <span aria-hidden>·</span>
        <span>{counted(source.length, '%@ character', '%@ characters')}</span>
      </span>
    </p>
  );
}

type Control = [symbol: string, title: string, keys: string, action: Action, lit: (f: Formatting) => boolean];
const GROUPS: Control[][] = [
  [
    ['bold', 'Bold', 'Ctrl+B', { do: 'inline', style: 'bold' }, (f) => f.inline.includes('bold')],
    ['italic', 'Italic', 'Ctrl+I', { do: 'inline', style: 'italic' }, (f) => f.inline.includes('italic')],
    ['strikethrough', 'Strikethrough', 'Ctrl+Shift+X', { do: 'inline', style: 'strikethrough' }, (f) => f.inline.includes('strikethrough')],
    ['chevron.left.forwardslash.chevron.right', 'Inline Code', 'Ctrl+E', { do: 'inline', style: 'code' }, (f) => f.inline.includes('code')],
    ['link', 'Link', 'Ctrl+K', { do: 'link' }, (f) => f.link],
  ],
  [
    ['curlybraces', 'Code Block', 'Ctrl+Alt+C', { do: 'codeBlock' }, (f) => f.codeBlock],
    ['text.quote', 'Quote', 'Ctrl+Shift+B', { do: 'quote' }, (f) => f.quote],
  ],
  [
    ['list.number', 'Numbered List', 'Ctrl+Shift+7', { do: 'list', style: 'ordered' }, (f) => f.list === 'ordered'],
    ['list.bullet', 'Bullet List', 'Ctrl+Shift+8', { do: 'list', style: 'bullet' }, (f) => f.list === 'bullet'],
    ['checklist', 'Task List', 'Ctrl+Shift+9', { do: 'list', style: 'task' }, (f) => f.list === 'task'],
  ],
];
const HEADINGS: [level: number, title: string][] = [[1, 'Heading 1'], [2, 'Heading 2'], [3, 'Heading 3'], [0, 'Text']];

function FormattingBar({ expanded, formatting, menu, setMenu, act, still }: {
  expanded: boolean; formatting: Formatting; menu: boolean; setMenu: (at: number | null) => void; act: (a: Action) => void; still: boolean;
}) {
  const heading = useRef<HTMLDivElement>(null);
  // It leaves the way it came, so it is there until that is over.
  const [there, setThere] = useState(expanded);
  useEffect(() => {
    if (expanded || still) return setThere(expanded);
    const wait = setTimeout(() => setThere(false), 340);
    return () => clearTimeout(wait);
  }, [expanded, still]);
  return (
    <div className="glass note-bar" role="group" aria-label={t('Formatting')}>
      {(there || expanded) && (
        <div className="note-tools" data-leaving={!expanded || undefined}>
          <div className="note-heading" ref={heading}>
            <BarButton symbol="textformat.size" title={t('Heading')} compact lit={(formatting.heading ?? 0) > 0 || menu} act={() => setMenu(menu ? null : heading.current!.getBoundingClientRect().left)}>
              <span className="note-chevron" data-open={menu || undefined}>
                <Symbol name="chevron.down" size="var(--type-disclosure-size)" weight={3} />
              </span>
            </BarButton>
          </div>
          {GROUPS.map((group, i) => (
            <div key={i} className="note-group">
              {group.map(([symbol, title, keys, action, lit]) => (
                <BarButton key={title} symbol={symbol} title={t(title)} keys={keys} compact lit={lit(formatting)} act={() => act(action)} />
              ))}
            </div>
          ))}
        </div>
      )}
      <BarButton
        symbol="paintbrush"
        title={t('Formatting')}
        keys="Ctrl+Alt+T"
        compact
        lit={expanded}
        act={() => {
          setMenu(null);
          void send('notes.bar');
        }}
      />
    </div>
  );
}

function SwitcherView({ switcher }: { switcher: Switcher }) {
  const search = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState(switcher.query);
  useEffect(() => search.current?.focus(), [switcher.focus]);
  const ask = (text: string) => {
    setQuery(text);
    void send('notes.query', { text });
  };
  const keys = (e: KeyboardEvent) => {
    if (switcher.renaming || e.nativeEvent.isComposing || e.ctrlKey || e.altKey) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') void send('notes.step', { down: e.key === 'ArrowDown' });
    else if (e.key === 'Enter') void send('notes.select', {});
    else return;
    e.preventDefault();
  };
  return (
    <div className="note-menu note-switcher" onKeyDown={keys}>
      <div className="note-search">
        <Symbol name="magnifyingglass" size={14} />
        <input ref={search} value={query} placeholder={t('Search notes…')} aria-label={t('Search Notes')} onChange={(e) => ask(e.target.value)} />
        {query && (
          <button
            aria-label={t('Clear Search')}
            onClick={() => {
              ask('');
              search.current?.focus();
            }}
          >
            <Symbol name="xmark.circle.fill" size={14} />
          </button>
        )}
      </div>
      {switcher.rows.length ? (
        <ScrollArea className="note-rows">
          {switcher.rows.map((r) => (
            <NoteRow key={r.id} row={r} selected={r.id === switcher.selection} editing={r.id === switcher.renaming} />
          ))}
        </ScrollArea>
      ) : (
        <div className="note-nothing">
          <Symbol name={switcher.searching ? 'clock' : 'text.page'} size={GLYPH} />
          {switcher.searching ? t('Searching notes…') : t('No notes found')}
        </div>
      )}
    </div>
  );
}

function NoteRow({ row, selected, editing }: { row: Row; selected: boolean; editing: boolean }) {
  const el = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (selected) el.current?.scrollIntoView({ block: 'nearest' });
  }, [selected]);
  const action = (symbol: string, title: string, act: () => void) => (
    <button
      title={title}
      aria-label={title}
      tabIndex={-1}
      data-symbol={symbol}
      onClick={(e) => {
        e.stopPropagation();
        act();
      }}
    >
      <Symbol name={symbol} size={GLYPH} />
    </button>
  );
  return (
    <div ref={el} className="note-row" data-selected={selected || undefined} onClick={() => !editing && void send('notes.select', { id: row.id })}>
      <span className="note-row-icon">
        <Symbol name="text.page" size={GLYPH} />
      </span>
      {editing ? (
        <input
          autoFocus
          aria-label={t('Note title')}
          placeholder={t('Note title')}
          defaultValue={row.name}
          onFocus={(e) => e.target.select()}
          onKeyDown={(e) => {
            if (e.key !== 'Enter' || e.nativeEvent.isComposing) return;
            e.preventDefault();
            void send('notes.renamed', { title: e.currentTarget.value });
          }}
        />
      ) : (
        <span className="note-label">{row.title}</span>
      )}
      {!editing && (
        <span className="note-row-actions">
          {action('pencil', t('Rename %@', row.title), () => void send('notes.rename', { id: row.id }))}
          {action('link', t('Copy Deeplink'), () => void send('notes.copyLink', { id: row.id }))}
          {action('trash', t('Move %@ to Recycle Bin', row.title), () => void send('notes.recycle', { id: row.id }))}
        </span>
      )}
    </div>
  );
}

/** Finds text in the note, the way it is written there. */
function Find({ source, asked, editor, done }: { source: string; asked: number; editor: React.RefObject<Editor | null>; done: () => void }) {
  const field = useRef<HTMLInputElement>(null);
  const [text, setText] = useState('');
  const [at, setAt] = useState(0);
  useEffect(() => field.current?.select(), [asked]);
  const found: Span[] = [];
  if (text) {
    const pattern = new RegExp(text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'giu');
    for (const m of source.matchAll(pattern)) found.push({ start: m.index, end: m.index + m[0].length });
  }
  const current = found.length ? ((at % found.length) + found.length) % found.length : 0;
  useEffect(() => {
    const e = editor.current;
    if (!e) return;
    const range = found[current];
    if (range) e.select(range);
    // Marked after the lines are drawn, which the choice of one may have changed.
    CSS.highlights.set('note-found', new Highlight(...found.slice(0, 500).map((f) => e.domRange(f))));
    CSS.highlights.set('note-current', new Highlight(...(range ? [e.domRange(range)] : [])));
    field.current?.focus();
  }, [text, current, source]);
  useEffect(
    () => () => {
      CSS.highlights.delete('note-found');
      CSS.highlights.delete('note-current');
    },
    [],
  );
  const step = (by: number) => setAt(current + by);
  return (
    <div className="note-find" style={{ '--count': found.length } as CSSProperties}>
      <Symbol name="magnifyingglass" size={13} />
      <input
        ref={field}
        autoFocus
        value={text}
        placeholder={t('Find')}
        aria-label={t('Find')}
        onChange={(e) => {
          setText(e.target.value);
          setAt(0);
        }}
        onKeyDown={(e) => {
          if (e.key !== 'Enter' || e.nativeEvent.isComposing) return;
          e.preventDefault();
          step(e.shiftKey ? -1 : 1);
        }}
      />
      {text && <span className="note-found-count">{found.length ? `${current + 1}/${found.length}` : t('Not found')}</span>}
      <BarButton symbol="chevron.up" title={t('Previous')} keys="Shift+Enter" compact act={() => step(-1)} />
      <BarButton symbol="chevron.down" title={t('Next')} keys="Enter" compact act={() => step(1)} />
      <button className="note-done" onClick={done}>
        {t('Done')}
      </button>
    </div>
  );
}
