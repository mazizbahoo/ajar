import { ScrollArea } from '../ScrollArea';
import type { DictionaryBlock, DictionaryEntry, DictionaryRun } from '../types';
import './definition.css';

const Runs = ({ runs }: { runs: DictionaryRun[] }) => runs.map((r, i) => <span key={i} data-style={r.style}>{r.text}</span>);

function Block({ block }: { block: DictionaryBlock }) {
  switch (block.kind) {
    case 'headword':
      return (
        <h1>
          <span>
            {block.word}
            {block.homograph && <sup>{block.homograph}</sup>}
          </span>
          {block.pronunciation && <small>| {block.pronunciation} |</small>}
        </h1>
      );
    case 'section':
      return <h2>{block.title}</h2>;
    case 'sense':
      return (
        <p data-kind="sense">
          <b>{block.number}</b>
          <span>
            <Runs runs={block.runs} />
          </span>
        </p>
      );
    case 'subsense':
      return (
        <p data-kind="subsense">
          <i>•</i>
          <span>
            <Runs runs={block.runs} />
          </span>
        </p>
      );
    default:
      return (
        <p data-kind={block.kind}>
          <Runs runs={block.runs} />
        </p>
      );
  }
}

/** A word's page. A new one starts at its headword, not where the last was scrolled to. */
export function Definition({ entry, scale }: { entry: DictionaryEntry; scale: number }) {
  const px = (value: number) => Math.round(value * scale);
  return (
    <ScrollArea dissolve={{ top: px(78), bottom: px(80) }}>
      <article className="definition">
        {entry.blocks.map((b, i) => (
          <Block key={i} block={b} />
        ))}
      </article>
    </ScrollArea>
  );
}
