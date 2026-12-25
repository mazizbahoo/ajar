import { useEffect, useRef, useState } from 'react';
import { bridge } from '../bridge';
import { IconView, Swatch } from '../IconView';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { ClipDetail, ClipStage } from '../types';

/** The highlighted clipboard entry, with what is known about it underneath. */
export function ClipPreview({ detail, visible }: { detail: ClipDetail; visible: boolean }) {
  return (
    <section className="clip-preview" data-kind={detail.kind}>
      <div className="clip-stage">
        <Stage key={detail.id} stage={detail.stage} visible={visible} />
      </div>
      <div className="clip-info">
        <h2>{detail.title}</h2>
        <dl>
          {detail.info.map((row) => (
            <div key={row.label}>
              <dt>{row.label}</dt>
              <dd>
                {row.icon && (
                  <span className="clip-source">
                    <IconView icon={row.icon} points={20} />
                  </span>
                )}
                <Middle text={row.value} />
              </dd>
            </div>
          ))}
        </dl>
      </div>
    </section>
  );
}

/** Cut in the middle where it doesn't fit, so a path keeps its file name. */
function Middle({ text }: { text: string }) {
  const tail = Math.min(24, Math.floor(text.length / 2));
  return (
    <span className="middle" title={text}>
      <span>{text.slice(0, text.length - tail)}</span>
      <span>{text.slice(text.length - tail)}</span>
    </span>
  );
}

/** The thing itself, beside a list or in a window of its own. */
export function Stage({ stage, visible }: { stage: ClipStage; visible: boolean }) {
  switch (stage.t) {
    case 'text':
      return (
        <ScrollArea>
          <pre className="clip-text">{stage.text}</pre>
        </ScrollArea>
      );
    case 'color':
      return (
        <div className="clip-color">
          <Swatch css={stage.css} />
          <span>{stage.text}</span>
        </div>
      );
    case 'none':
      return null;
    case 'folder':
      return (
        <div className="clip-folder">
          <Symbol name="folder" size="calc(48px * var(--scale))" />
        </div>
      );
    case 'pdf':
      return <Pages id={stage.key} pages={stage.pages} />;
    case 'missing':
      return (
        <div className="clip-missing">
          <Symbol name="doc.badge.exclamationmark" size="calc(26px * var(--scale))" />
          <span>{stage.text}</span>
        </div>
      );
    case 'picture':
      return <Still id={stage.key} symbol={stage.symbol} />;
    case 'media':
      // Hidden means stopped: a paused player still holds its file open.
      return visible ? <Player id={stage.id} poster={stage.audio ? stage.key : null} /> : null;
  }
}

function Still({ id, symbol }: { id: string; symbol: string }) {
  const [ready, setReady] = useState(false);
  return (
    <>
      <img className="clip-still" data-ready={ready || undefined} src={bridge.iconUrl(id, 1080)} alt="" draggable={false} onLoad={() => setReady(true)} />
      {!ready && (
        <span className="clip-glyph">
          <Symbol name={symbol} size="calc(26px * var(--scale))" />
        </span>
      )}
    </>
  );
}

/** Each page keeps its place from the start and is drawn when it comes near. */
function Pages({ id, pages }: { id: string; pages: [number, number][] }) {
  return (
    <ScrollArea>
      <div className="clip-pages">
        {pages.map(([w, h], i) => (
          <img key={i} loading="lazy" src={bridge.iconUrl(`${id}:${i}`, 1200)} style={{ aspectRatio: `${w} / ${h}` }} alt="" draggable={false} />
        ))}
      </div>
    </ScrollArea>
  );
}

/** Never plays by itself: arrow keys pass over many of these. */
function Player({ id, poster }: { id: string; poster: string | null }) {
  const media = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    const el = media.current;
    return () => {
      el?.pause();
      el?.removeAttribute('src');
      el?.load();
    };
  }, []);
  return (
    <div className="clip-player" data-audio={poster ? true : undefined}>
      {poster && <Still id={poster} symbol="waveform" />}
      {/* The keys belong to the search field, whatever is clicked here. */}
      <video ref={media} src={bridge.mediaUrl(id)} controls controlsList="nofullscreen nodownload noremoteplayback" disablePictureInPicture preload="metadata" tabIndex={-1} />
    </div>
  );
}
