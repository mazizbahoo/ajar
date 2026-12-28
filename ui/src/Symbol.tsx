import { glyphs, symbols } from './symbols.gen';

/** The window-layout shapes, as the filled part of a 20 × 14 frame: x, y, width, height. */
const frames: Record<string, [number, number, number, number][]> = {
  'rectangle.lefthalf.filled': [[0, 0, 10, 14]],
  'rectangle.lefthalf.inset.filled': [[2, 2, 7, 10]],
  'rectangle.righthalf.filled': [[10, 0, 10, 14]],
  'rectangle.righthalf.inset.filled': [[11, 2, 7, 10]],
  'rectangle.tophalf.filled': [[0, 0, 20, 7]],
  'rectangle.bottomhalf.filled': [[0, 7, 20, 7]],
  'rectangle.center.inset.filled': [[6, 3, 8, 8]],
  'rectangle.inset.filled': [[2, 2, 16, 10]],
  'rectangle.inset.topleading.filled': [[2, 2, 7, 5]],
  'rectangle.inset.toptrailing.filled': [[11, 2, 7, 5]],
  'rectangle.inset.bottomleading.filled': [[2, 7, 7, 5]],
  'rectangle.inset.bottomtrailing.filled': [[11, 7, 7, 5]],
  'rectangle.leadingthird.inset.filled': [[2, 2, 5, 10]],
  'rectangle.trailingthird.inset.filled': [[13, 2, 5, 10]],
  'rectangle.split.3x1': [[6.4, 0, 0.8, 14], [12.8, 0, 0.8, 14]],
  'rectangle.split.3x1.fill': [[2, 2, 4.4, 10], [7.8, 2, 4.4, 10], [13.6, 2, 4.4, 10]],
};

interface Props {
  name: string;
  size?: number | string;
  /** Lighter than 2 for the large ones. */
  weight?: number;
  /** As it is on a tile. */
  filled?: boolean;
}
export function Symbol({ name, size, weight = 2, filled = name.includes('.fill') }: Props) {
  const fills = frames[name];
  if (fills) {
    return (
      <svg className="symbol" viewBox="0 0 24 24" style={{ width: size, height: size }} aria-hidden>
        <rect x="2" y="5" width="20" height="14" rx="3" fill="none" stroke="currentColor" strokeWidth={weight * 0.9} />
        {fills.map(([x, y, w, h], i) => (
          <rect key={i} x={2 + x} y={5 + y} width={w} height={h} rx={1} fill="currentColor" />
        ))}
      </svg>
    );
  }
  const [line, bold, solid] = glyphs[symbols[name] ?? 'rectangle-dashed']!;
  return (
    <svg className="symbol" data-symbol={name} viewBox="0 0 256 256" style={{ width: size, height: size }} fill="currentColor" aria-hidden>
      <path d={filled ? solid : weight < 2 ? line : bold} />
    </svg>
  );
}
