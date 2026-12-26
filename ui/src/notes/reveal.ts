import { inlines, lineAt, linesIn, type Line, type Markdown, type Span } from './markdown.ts';

/** The lines that show their raw Markdown: those under the selection, and both fences of a code block it is in. */
export function revealed(m: Markdown, selection: Span, isFocused: boolean): Set<number> {
  const all = new Set<number>();
  if (!isFocused) return all;
  const [first, end] = linesIn(m, selection);
  for (let i = first; i < end; i++) all.add(i);
  if (!all.size) return all;
  for (const [open, close] of m.fences) {
    if (open < end && close >= first) all.add(open).add(close);
  }
  return all;
}
/** A bullet keeps its dot under the caret, so its marker stays hidden there too. */
export const hidesMarker = (l: Line, isRevealed: boolean) => !!l.marker && (!isRevealed || l.kind === 'bullet');

/** Never inside syntax its line hides: every spot there looks the same, and typing would split it. */
export function restingCaret(m: Markdown, proposed: number, previous: number, stepping: boolean, shown: Set<number>): number {
  const at = lineAt(m, proposed);
  if (at === null) return proposed;
  const line = m.lines[at]!;
  if (line.marker && proposed >= line.marker.start && proposed < line.content.start && hidesMarker(line, shown.has(at))) {
    // Only a step back from the content's start crosses the marker; another click there stays.
    return stepping && previous === line.content.start && at > 0 ? m.lines[at - 1]!.content.end : line.content.start;
  }
  if (shown.has(at)) return proposed;
  for (const i of inlines(m, line)) {
    for (const marker of i.markers) {
      if (marker.start < proposed && proposed < marker.end) return marker.start < i.content.start ? marker.end : marker.start;
    }
  }
  return proposed;
}
