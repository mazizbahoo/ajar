let catalog: Record<string, string> = {};
/** The interface's language, keyed by the English text as in the core. */
export function setCatalog(next: Record<string, string>) {
  catalog = next;
}
/** The text in the interface's language, with `%@` filled in order and `%1$@` by number. */
export function t(source: string, ...values: (string | number)[]): string {
  let next = 0;
  return (catalog[source] ?? source).replace(/%(?:(\d+)\$)?@/g, (_, n?: string) => String(values[n ? +n - 1 : next++] ?? ''));
}
