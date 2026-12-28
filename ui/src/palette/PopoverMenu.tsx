import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { send } from '../bridge';
import { disarmHover, hoverMenu } from '../hover';
import { IconView } from '../IconView';
import { t } from '../t';
import { KeyCaps } from '../KeyCaps';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { Menu } from '../types';

/** Holds a closed menu for the length of its exit, so it leaves instead of vanishing. */
export function MenuLayer({ menu, scale, below }: { menu: Menu | null; scale: number; below: boolean }) {
  const [shown, setShown] = useState(menu);
  if (menu && menu !== shown) setShown(menu);
  useEffect(() => {
    if (menu || !shown) return;
    const still = document.documentElement.hasAttribute('data-still');
    const timer = setTimeout(() => setShown(null), still ? 0 : 120);
    return () => clearTimeout(timer);
  }, [menu, shown]);
  if (!shown) return null;
  return (
    <>
      {menu && <div className="menu-catcher" onPointerDown={() => send('palette.menuClose')} onContextMenu={(e) => e.preventDefault()} />}
      <PopoverMenu key={shown.token} menu={shown} closing={!menu} scale={scale} under={below && shown.anchor === 'actions'} />
    </>
  );
}

/** Those that hang from a form's own control. */
const CONTROL_MENUS = new Set(['placeholders', 'icon', 'application', 'attachments']);

/** `under` the whole compact panel, which has no room for it. */
function PopoverMenu({ menu, closing, scale, under }: { menu: Menu; closing: boolean; scale: number; under: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const px = (n: number) => Math.round(n * scale);
  const row = px(36);
  const inset = px(8);
  const header = menu.header === null ? 0 : px(16) + 6 * scale + px(1);

  // A list too tall for its cap folds in the middle of a row, so it always reads as scrollable.
  const capacity = px(204) + header;
  let offset = header;
  let fold = 0;
  const tops = menu.items.map((item, i) => {
    if (i > 0) offset += item.startsSection ? inset * 2 + 1 : px(1);
    if (item.sectionTitle !== null) offset += px(16) + px(2) + (i > 0 ? px(8) : 0);
    const top = offset;
    const middle = Math.floor(offset + row / 2);
    if (middle <= capacity) fold = middle;
    offset += row;
    return top;
  });
  const viewport = offset > capacity ? Math.min(offset, fold) : offset;

  // A form's menu stands under the control that opened it, or over it where there is no room below.
  const [spot, setSpot] = useState<React.CSSProperties>();
  useLayoutEffect(() => {
    const control = document.querySelector<HTMLElement>(`[data-menu="${menu.anchor}"]`);
    const panel = box.current?.offsetParent;
    if (!box.current || !control || !panel) return;
    const [c, p] = [control.getBoundingClientRect(), panel.getBoundingClientRect()];
    // As wide as a wide control, and never narrower than its own least width.
    box.current.style.minWidth = `${c.width}px`;
    const { offsetHeight: height, offsetWidth: width } = box.current;
    const under = c.bottom - p.top + inset;
    const fits = under + height <= p.height - inset;
    const left = control.dataset.trailing ? c.right - p.left - width : c.left - p.left;
    setSpot({ minWidth: c.width, left: Math.max(left, inset), top: fits ? under : Math.max(c.top - p.top - inset - height, inset), transformOrigin: fits ? '0 0' : '0 100%' });
  }, []);
  useEffect(() => {
    disarmHover();
    field.current?.focus();
  }, []);
  useLayoutEffect(() => {
    if (field.current && field.current.value !== menu.query) field.current.value = menu.query;
  }, [menu.depth, menu.query]);
  useLayoutEffect(() => {
    const el = scroller.current;
    const top = tops[menu.selection];
    if (!el || top === undefined || document.documentElement.hasAttribute('data-hover')) return;
    const start = menu.selection === 0 ? 0 : top;
    if (el.scrollTop > start) el.scrollTop = start;
    else if (el.scrollTop < top + row + inset * 2 - el.clientHeight) el.scrollTop = top + row + inset * 2 - el.clientHeight;
  }, [menu.selection, menu.items.length]);

  const onControl = CONTROL_MENUS.has(menu.anchor);
  const below = under || (menu.anchor !== 'actions' && menu.anchor !== 'app');
  const search = (
    <input
      ref={field}
      className="menu-search"
      defaultValue={menu.query}
      placeholder={menu.placeholder}
      aria-label={menu.placeholder}
      spellCheck={false}
      autoComplete="off"
      onInput={(e) => send('palette.menuQuery', { text: e.currentTarget.value })}
    />
  );
  // One without a picture lines up with those that have one.
  const hasIcons = menu.items.some((i) => i.icon);
  const title = menu.header !== null && (
    <div className="menu-header">
      {menu.depth > 0 ? (
        <button onClick={() => send('palette.menuBack')}>
          <Symbol name="chevron.left" />
          {menu.header}
        </button>
      ) : (
        menu.header
      )}
    </div>
  );
  return (
    <div ref={box} className="menu" style={spot} data-wide={menu.anchor === 'argument' || undefined} data-anchor={under ? 'under' : onControl ? 'control' : below ? 'header' : menu.anchor} data-closing={closing || undefined} role="menu">
      {below && search}
      {below && <hr />}
      {menu.items.length ? (
        <div style={{ height: viewport + inset * 2 }}>
          <ScrollArea scroller={scroller} className="bare">
            <div className="menu-list">
              {title}
              {menu.items.map((item, i) => (
                <div key={i}>
                  {i > 0 && item.startsSection && <hr className="menu-separator" />}
                  {item.sectionTitle !== null && (
                    <div className="menu-section" data-first={i === 0 || undefined}>
                      {item.sectionTitle}
                    </div>
                  )}
                  <button
                    className="menu-row"
                    role={item.checked === null ? 'menuitem' : 'menuitemradio'}
                    aria-checked={item.checked ?? undefined}
                    data-selected={(i === menu.selection && item.enabled) || undefined}
                    data-destructive={item.destructive || undefined}
                    disabled={!item.enabled}
                    tabIndex={-1}
                    onPointerDown={(e) => e.preventDefault()}
                    onPointerMove={() => hoverMenu(i, i === menu.selection)}
                    onClick={() => send('palette.menuRun', { i })}
                  >
                    {(item.symbol || hasIcons) && (
                      <span className="menu-icon">
                        {item.icon ? <IconView icon={item.icon} points={16} /> : item.symbol && <Symbol name={item.symbol} />}
                      </span>
                    )}
                    <span className="menu-title">{item.title}</span>
                    {item.detail && <span className="menu-detail">{item.detail}</span>}
                    {item.caps.length > 0 && <KeyCaps caps={item.caps} />}
                    {item.submenu && <Symbol name="chevron.right" />}
                    {item.checked && <Symbol name="checkmark" />}
                  </button>
                </div>
              ))}
            </div>
          </ScrollArea>
        </div>
      ) : (
        <div className="menu-list menu-empty">
          {title}
          <span>{t('No Results')}</span>
        </div>
      )}
      {!below && <hr />}
      {!below && search}
    </div>
  );
}
