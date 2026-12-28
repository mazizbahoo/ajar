/** Languages by what the interface's own calls them, in its order. */
export function byName(tags: string[], own = document.documentElement.lang || 'en'): [string, string][] {
  const names = new Intl.DisplayNames([own], { type: 'language' });
  return tags.map((tag): [string, string] => [tag, names.of(tag) ?? tag]).sort((a, b) => a[1].localeCompare(b[1], own));
}
