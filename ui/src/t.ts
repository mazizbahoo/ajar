import { isTauri } from './bridge';

type Catalog = Record<string, string | Record<string, string>>;
let catalog: Catalog = {};
/** The interface's language, keyed by the English text as in the core. */
export function setCatalog(next: Catalog) {
  catalog = next;
}
/** The text in the interface's language, with `%@` filled in order and `%1$@` by number. */
export function t(source: string, ...values: (string | number)[]): string {
  const found = catalog[source] ?? source;
  return filled(typeof found === 'string' ? found : (found.other ?? source), values);
}
/** A number with its noun, in the form the language wants beside it. The English for many is the key. */
export function counted(count: number, one: string, many: string): string {
  const found = catalog[many];
  const form = new Intl.PluralRules(document.documentElement.lang || 'en').select(count);
  return filled(found ? (typeof found === 'string' ? found : (found[form] ?? found.other ?? many)) : count === 1 ? one : many, [count.toLocaleString()]);
}
function filled(source: string, values: (string | number)[]): string {
  let next = 0;
  const text = source.replace(/%(?:(\d+)\$)?@/g, (_, n?: string) => String(values[n ? +n - 1 : next++] ?? ''));
  // For the audit in scripts/ui/harness.mjs.
  if (!isTauri) ((window as { uiTexts?: Set<string> }).uiTexts ??= new Set()).add(text);
  return text;
}
