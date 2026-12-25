import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { bridge, send } from '../bridge';
import { Middle } from '../Middle';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { Look } from '../types';
import { Terminal } from './ansi';
import './output.css';

interface Run {
  run: number;
  name: string;
  text: string;
  symbol: string;
  log: string;
  /** Seconds it had been running when this was sent. */
  elapsed: number;
  ended: { summary: string; hint: string | null; succeeded: boolean; at: number; took: number } | null;
  words: { running: string; copy: string; stop: string; again: string; settings: string };
}
/** This close to the end counts as following along. */
const SLACK = 44;

/** Everything a command prints, on one flat page. */
export function Output(_: { look: Look }) {
  const [run, setRun] = useState<Run | null>(null);
  const page = useRef<HTMLPreElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const terminal = useRef<Terminal | null>(null);
  const shown = useRef({ run: 0, log: '' });
  const waiting = useRef<string[]>([]);

  const write = (change: () => void) => {
    const el = scroller.current!;
    const follows = el.scrollTop + el.clientHeight >= el.scrollHeight - SLACK;
    change();
    if (follows) el.scrollTop = el.scrollHeight;
  };
  useEffect(() => {
    let frame = 0;
    // As often as the screen can show it, however fast it comes.
    const flush = () => {
      frame = 0;
      const text = waiting.current.join('');
      waiting.current = [];
      if (text && terminal.current) write(() => terminal.current!.write(text));
    };
    const stop = bridge.listen((event, payload) => {
      if (event === 'run') {
        setRun(payload as Run);
      } else if (event === 'printed') {
        const { run, text } = payload as { run: number; text: string };
        if (run !== shown.current.run) return;
        shown.current.log += text;
        waiting.current.push(text);
        frame ||= requestAnimationFrame(flush);
      }
    });
    void send('output.ready');
    const keys = (e: KeyboardEvent) => e.key === 'Escape' && void send('output.close');
    window.addEventListener('keydown', keys);
    return () => {
      stop();
      cancelAnimationFrame(frame);
      window.removeEventListener('keydown', keys);
    };
  }, []);
  // Drawn whole only when it is another run, or lost its beginning.
  useLayoutEffect(() => {
    if (!run || !page.current) return;
    terminal.current ??= new Terminal(page.current);
    if (shown.current.run === run.run && shown.current.log === run.log) return;
    const isNew = shown.current.run !== run.run;
    shown.current = { run: run.run, log: run.log };
    waiting.current = [];
    write(() => {
      terminal.current!.clear();
      terminal.current!.write(run.log);
    });
    if (isNew) scroller.current!.scrollTop = scroller.current!.scrollHeight;
  }, [run]);

  if (!run) return null;
  const { ended, words } = run;
  return (
    <main className="output">
      <header>
        <Symbol name={run.symbol} size={15} />
        <div>
          <h1>{run.name}</h1>
          <p>
            <Middle text={run.text.replace(/\s*\n\s*/g, ' ')} />
          </p>
        </div>
        <Copy key={run.run} title={words.copy} />
        {ended ? (
          <Button symbol="arrow.clockwise" title={words.again} act="again" />
        ) : (
          <Button symbol="stop.fill" title={words.stop} act="stop" />
        )}
      </header>
      <ScrollArea scroller={scroller} className="output-scroll">
        <pre ref={page} />
      </ScrollArea>
      <footer>
        {ended?.hint && (
          <p>
            {ended.hint} <button onClick={() => send('output.settings')}>{words.settings}</button>
          </p>
        )}
        <div className="output-status" role="status">
          <i data-state={ended ? (ended.succeeded ? 'success' : 'failure') : 'running'} />
          <span>{ended ? ended.summary : words.running}</span>
          <span className="output-faint">·</span>
          {ended ? <span>{duration(ended.took)}</span> : <Elapsed key={run.run} from={run.elapsed} />}
          <span className="spacer" />
          {ended && <time className="output-faint">{new Date(ended.at * 1000).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', second: '2-digit' })}</time>}
        </div>
      </footer>
    </main>
  );
}

function Button({ symbol, title, act }: { symbol: string; title: string; act: string }) {
  return (
    <button className="output-button" title={title} aria-label={title} onClick={() => send(`output.${act}`)}>
      <Symbol name={symbol} />
    </button>
  );
}
function Copy({ title }: { title: string }) {
  const [copied, setCopied] = useState(0);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(0), 1200);
    return () => clearTimeout(timer);
  }, [copied]);
  const copy = () => {
    void send('output.copy');
    setCopied(Date.now());
  };
  return (
    <button className="output-button" data-copied={copied ? true : undefined} title={title} aria-label={title} onClick={copy}>
      <Symbol name={copied ? 'checkmark' : 'square.on.square'} />
    </button>
  );
}

function Elapsed({ from }: { from: number }) {
  const [start] = useState(() => performance.now() - from * 1000);
  const [now, setNow] = useState(() => performance.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(performance.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return <span>{duration((now - start) / 1000)}</span>;
}
function duration(seconds: number) {
  const s = Math.max(0, seconds);
  if (s < 10) return `${s.toFixed(1)}s`;
  return s < 60 ? `${Math.floor(s)}s` : `${Math.floor(s / 60)}m ${Math.floor(s % 60)}s`;
}
