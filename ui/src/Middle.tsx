/** Cut in the middle where it doesn't fit, so a path keeps its file name. */
export function Middle({ text, keep = 24 }: { text: string; keep?: number }) {
  const tail = Math.min(keep, Math.floor(text.length / 2));
  return (
    <span className="middle" title={text}>
      <span>{text.slice(0, text.length - tail)}</span>
      <span>{text.slice(text.length - tail)}</span>
    </span>
  );
}
