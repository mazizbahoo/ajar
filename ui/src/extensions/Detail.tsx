import { useState } from 'react';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import { Markdown, type Around } from '../markdown/Markdown';
import { inlineSize, safeLink, type MarkdownImage } from '../markdown/model';
import { openLink, useOffset, useScrollKeys, type Words } from './Extension';
import { css, Picture, useDark } from './Picture';
import { Tag } from './List';
import type { DetailData, Fact } from './types';

interface Props {
  data: DetailData;
  words: Words;
  screen: string;
  scale: number;
  /** Beside a list there is no room for a column of facts. */
  narrow?: boolean;
  keys?: boolean;
}
export function Detail({ data, words, screen, scale, narrow = false, keys = false }: Props) {
  const px = (n: number) => Math.round(n * scale);
  const scroller = useOffset(screen);
  useScrollKeys(scroller, keys);
  const [open, setOpen] = useState(true);
  const text = data.markdown?.trim() ? data.markdown : null;
  const facts = data.metadata?.length ? <Facts facts={data.metadata} /> : null;
  const beside = facts && text && !narrow;
  const dissolve = { top: px(78), bottom: px(80) };
  return (
    <div className="extension-detail">
      <ScrollArea scroller={scroller} dissolve={dissolve}>
        <div className="extension-pane">
          {text && <Markdown text={text} around={{ image: (i, inline) => <DrawnImage image={i} isInline={inline} scale={scale} />, open: openLink, copy: words.copy } satisfies Around} />}
          {!text && facts}
          {facts && text && narrow && (
            <div className="extension-information">
              <button aria-expanded={open} onClick={() => setOpen(!open)}>
                <Symbol name="chevron.right" weight={2.8} />
                {words.information}
              </button>
              {open && facts}
            </div>
          )}
        </div>
      </ScrollArea>
      {beside && (
        <aside>
          <ScrollArea dissolve={dissolve}>
            <div className="extension-pane">{facts}</div>
          </ScrollArea>
        </aside>
      )}
    </div>
  );
}

function DrawnImage({ image, isInline, scale }: { image: MarkdownImage; isInline: boolean; scale: number }) {
  // The app looks it up by what the text says, and finds the file behind it.
  const source = /^data:/i.test(image.source) && !/^data:image\//i.test(image.source) ? null : { url: image.source };
  const small = isInline ? inlineSize(image) : null;
  if (!source) return image.alt ? <>{image.alt}</> : null;
  const picture = { ...source, tint: image.tint };
  if (small || isInline) {
    const { width, height } = small ?? { width: 16, height: 16 };
    return (
      <span className="extension-inline" title={image.alt} style={{ width: width * scale, height: height * scale }}>
        <Picture picture={picture} points={height} />
      </span>
    );
  }
  const side = image.height ?? image.width;
  return (
    <span className="extension-picture" title={image.alt} style={{ width: image.width && image.width * scale, height: side && image.height && side * scale }} data-free={!side || undefined}>
      <Picture picture={picture} points={side ?? 512} />
    </span>
  );
}

function Facts({ facts }: { facts: Fact[] }) {
  const dark = useDark();
  return (
    <dl className="extension-facts">
      {facts.map((f, i) =>
        f.kind === 'separator' ? (
          <hr key={i} />
        ) : (
          <div key={i}>
            {f.title && <dt>{f.title}</dt>}
            <dd>
              {f.kind === 'tags' ? (
                <span className="extension-tags">
                  {f.tags.map((t, n) => (
                    <Tag key={n} text={t.text} colour={t.colour} icon={t.icon && <Glyph icon={t.icon} />} />
                  ))}
                </span>
              ) : f.kind === 'link' && safeLink(f.target) ? (
                <a role="link" title={f.target} onClick={() => openLink(f.target)}>
                  {f.text || f.target}
                </a>
              ) : (
                <span style={{ color: f.kind === 'label' ? css(f.colour, dark) : undefined }}>
                  {f.kind === 'label' && f.icon && <Glyph icon={f.icon} />}
                  {f.text}
                </span>
              )}
            </dd>
          </div>
        ),
      )}
    </dl>
  );
}
const Glyph = ({ icon }: { icon: NonNullable<Extract<Fact, { kind: 'label' }>['icon']> }) => (
  <span className="extension-glyph">
    <Picture picture={icon} points={14} />
  </span>
);
