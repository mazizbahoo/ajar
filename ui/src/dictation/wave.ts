export const BARS = 21;
/** The first and last bars stay lower and fainter. */
const fromEdge = (i: number, reach: number) => Math.min(1, Math.min(i, BARS - 1 - i) / reach);
export const tapered = (level: number, i: number) => {
  const edge = fromEdge(i, 4);
  return level * (0.2 + 0.8 * edge * edge * (3 - 2 * edge));
};
/** Height in points and opacity of each bar. While it transcribes, a hump of light runs along them. */
export function bars(levels: number[], progress: number | null): { height: number; opacity: number }[] {
  return Array.from({ length: BARS }, (_, i) => {
    const level = progress === null ? tapered(levels[i] ?? 0, i) : Math.max(0, 1 - Math.abs(i - (progress * 28 - 4)) / 4);
    return { height: 3 + (progress === null ? 25 : 9) * level, opacity: 0.4 + 0.6 * fromEdge(i, 3) };
  });
}
