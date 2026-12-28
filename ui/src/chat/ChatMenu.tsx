import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { send } from '../bridge';
import { IconView } from '../IconView';
import { KeyCaps } from '../KeyCaps';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import { t } from '../t';
import type { MenuItem } from '../types';
import type { ChatMenuView } from './ChatWindow';

const EDGE = 8;

/** The window's menus: each at the control that opened it, or where a row was pressed. */
export function ChatMenu({ menu }: { menu: ChatMenuView }) {
  const { items } = menu;
  const box = useRef<HTMLDivElement>(null);
  const [lit, setLit] = useState(() => items.findIndex((i) => i.checked && i.enabled));
  const typed = useRef({ text: '', at: 0 });
  const place = () => {
    const el = box.current!;
    const row = menu.row && document.querySelector<HTMLElement>(`[data-row="${menu.row}"]`)?.dataset.at?.split(' ').map(Number);
    const c = document.querySelector(`[data-menu="${menu.anchor}"]`)?.getBoundingClientRect();
    const from = row ? { left: row[0]!, right: row[0]!, top: row[1]!, bottom: row[1]! - 4 } : c;
    if (!from) return;
    const { offsetWidth: width, offsetHeight: height } = el;
    const under = from.bottom + 4;
    const fits = under + height <= innerHeight - EDGE;
    el.style.top = `${fits ? under : Math.max(EDGE, from.top - 4 - height)}px`;
    // From the controls at the right end it opens to the left.
    const left = from.left > innerWidth * 0.6 && !row ? from.right - width : from.left;
    el.style.left = `${Math.min(Math.max(EDGE, left), innerWidth - EDGE - width)}px`;
  };
  useLayoutEffect(() => {
    place();
    box.current!.focus();
  }, [items]);
  useLayoutEffect(() => setLit((was) => (menu.depth ? 0 : Math.min(was, items.length - 1))), [menu.depth]);
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    const close = () => void send('chat.menuClose');
    window.addEventListener('blur', close);
    window.addEventListener('resize', place);
    return () => {
      window.removeEventListener('blur', close);
      window.removeEventListener('resize', place);
      const now = document.activeElement;
      if (!now || now === document.body) (before?.isConnected && before !== document.body ? before : document.querySelector<HTMLElement>('.composer textarea'))?.focus();
    };
  }, []);
  useLayoutEffect(() => {
    void box.current?.querySelector('[data-lit]')?.scrollIntoView({ block: 'nearest' });
  }, [lit]);
  const run = (item: MenuItem | undefined, i: number) => item?.enabled && send('chat.menuRun', { i, title: item.title });
  const move = (by: number) => {
    for (let i = 1; i <= items.length; i += 1) {
      const at = (lit + by * i + (lit < 0 && by < 0 ? 1 : 0) + items.length * 2) % items.length;
      if (items[at]!.enabled) return setLit(at);
    }
  };
  const keys = (e: React.KeyboardEvent) => {
    e.stopPropagation();
    e.preventDefault();
    if (e.key === 'ArrowDown') move(1);
    else if (e.key === 'ArrowUp') move(-1);
    else if (e.key === 'Escape' || e.key === 'Tab') void send('chat.menuClose');
    else if (e.key === 'ArrowLeft' && menu.depth) void send('chat.menuBack');
    else if (e.key === 'Enter' || e.key === ' ' || (e.key === 'ArrowRight' && items[lit]?.submenu)) run(items[lit], lit);
    else if (e.key.length === 1 && !e.ctrlKey && !e.altKey) {
      const now = performance.now();
      const text = (now - typed.current.at < 800 ? typed.current.text : '') + e.key.toLocaleLowerCase();
      typed.current = { text, at: now };
      const at = items.findIndex((i) => i.enabled && i.title.toLocaleLowerCase().startsWith(text));
      if (at >= 0) setLit(at);
    }
  };
  const ticks = items.some((i) => i.checked !== null);
  return (
    <>
      <div className="chat-catcher" onPointerDown={() => send('chat.menuClose')} />
      <div ref={box} className="chat-menu" role="menu" tabIndex={-1} onKeyDown={keys}>
        <ScrollArea>
          {menu.depth > 0 && (
            <button className="chat-back" tabIndex={-1} onClick={() => send('chat.menuBack')}>
              <Symbol name="chevron.left" size={11} />
              {t('Back')}
            </button>
          )}
          {items.map((item, i) => (
            <div key={i}>
              {i > 0 && item.startsSection && <hr />}
              {item.sectionTitle !== null && <h3>{item.sectionTitle}</h3>}
              <button
                role={item.checked === null ? 'menuitem' : 'menuitemradio'}
                aria-checked={item.checked ?? undefined}
                data-lit={i === lit || undefined}
                data-danger={item.destructive || undefined}
                disabled={!item.enabled}
                tabIndex={-1}
                onPointerMove={() => item.enabled && setLit(i)}
                onClick={() => run(item, i)}
              >
                {ticks && <i>{item.checked && <Symbol name="checkmark" size={12} weight={2.8} />}</i>}
                {(item.icon || item.symbol) && <i>{item.icon ? <IconView icon={item.icon} points={16} /> : <Symbol name={item.symbol} size={14} />}</i>}
                <span>{item.title}</span>
                {item.caps.length > 0 && <KeyCaps caps={item.caps} />}
                {item.submenu && <Symbol name="chevron.right" size={11} />}
              </button>
            </div>
          ))}
        </ScrollArea>
      </div>
    </>
  );
}
