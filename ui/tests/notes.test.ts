// The original's cases for the Markdown of notes: NotesTests+Parsing, +Editing and +Reveal.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { apply, formatting, plan, type Action, type Formatting, type InlineStyle } from '../src/notes/editing.ts';
import { inlines, lineAt, linesIn, parse, span, type Line, type Span } from '../src/notes/markdown.ts';
import { hidesMarker, restingCaret, revealed } from '../src/notes/reveal.ts';

const cases = JSON.parse(readFileSync(new URL('./notes-parsing.json', import.meta.url), 'utf8')) as {
  blocks: [string, string[]][];
  inlines: [string, [string, string][]][];
};
const named = (l: Line) => [l.kind, l.n || l.language].filter(Boolean).join(' ');
const cut = (text: string, s: Span | null) => text.slice(s!.start, s!.end);

test('line ranges tile the source', () => {
  for (const [source, lengths] of [['a\nb\n', [2, 2, 0]], ['a\r\nb', [3, 1]], ['\n\n', [1, 1, 0]], ['x', [1]], ['a\u2029b\rc', [2, 2, 1]]] as [string, number[]][]) {
    assert.deepEqual(parse(source).lines.map((l) => l.range.end - l.range.start), lengths);
  }
});
test('block syntax', () => {
  for (const [source, kinds] of cases.blocks) assert.deepEqual(parse(source).lines.map(named), kinds, source);
});
test('inline syntax', () => {
  for (const [source, expected] of cases.inlines) {
    const m = parse(source);
    assert.deepEqual(inlines(m, m.lines[0]!).map((i) => [[i.kind, i.destination].filter(Boolean).join(' '), cut(source, i.content)]), expected, source);
  }
});
test('markers, contents and checkboxes', () => {
  const heading = parse('# Hi\r\nnext').lines[0]!;
  assert.deepEqual([heading.range, heading.content], [span(0, 6), span(2, 4)]);
  assert.equal(cut('## Title ##', parse('## Title ##').lines[0]!.content), 'Title ##');
  const source = '- [ ] a\n- [x] b\n- [X] c\n-[ ] d\n- [y] e\n  - [ ]';
  const { lines } = parse(source);
  assert.deepEqual(lines.map((l) => l.checkbox && cut(source, l.checkbox)), ['[ ]', '[x]', '[X]', null, null, '[ ]']);
  assert.deepEqual([lines[3]!.kind, lines[4]!.kind, lines[5]!.checkbox], ['paragraph', 'bullet', span(43, 46)]);
  assert.deepEqual([cut(source, lines[0]!.marker), cut(source, lines[0]!.content)], ['- [ ] ', 'a']);
  const link = 'see [**a** b](https://x.com/(y)) now';
  const m = parse(link);
  assert.deepEqual(inlines(m, m.lines[0]!)[0]!.markers.map((s) => cut(link, s)), ['[', '](https://x.com/(y))']);
  const bold = parse('x **a** y');
  assert.deepEqual(inlines(bold, bold.lines[0]!)[0]!.markers, [span(2, 4), span(5, 7)]);
});
test('nesting follows indentation and paragraph breaks', () => {
  for (const [source, levels] of [
    ['- a\n  - b\n    - c\n- d', [0, 1, 2, 0]],
    ['1. a\n    1. b\n\t- c', [0, 1, 1]],
    ['- a\n  - b\n\n  - c', [0, 1, 0, 1]],
    ['- a\n  - b\npara\n  - c', [0, 1, 0, 0]],
  ] as [string, number[]][]) {
    assert.deepEqual(parse(source).lines.map((l) => l.level), levels);
  }
});
test('fences know their bounds', () => {
  const m = parse('```swift\n# not heading\n**x**\n````\nafter\n~~~\ncode');
  assert.deepEqual(m.fences, [[0, 3], [5, 6]]);
  assert.deepEqual([m.lines[0]!.marker, m.lines[0]!.content], [span(0, 8), span(8, 8)]);
  assert.deepEqual(inlines(m, m.lines[2]!), []);
});
test('lines by offset and by selection', () => {
  const m = parse('ab\ncd\n');
  assert.deepEqual([0, 2, 3, 6, 7].map((at) => lineAt(m, at)), [0, 0, 1, 2, null]);
  assert.deepEqual([span(2, 2), span(0, 3), span(1, 4)].map((s) => linesIn(m, s)), [[0, 1], [0, 1], [0, 2]]);
});

// ---- Editing. `|` is the caret, «…» a selection.

function draft(marked: string) {
  const caret = marked.indexOf('|');
  if (caret >= 0) return { m: parse(marked.slice(0, caret) + marked.slice(caret + 1)), at: span(caret, caret) };
  const [open, close] = [marked.indexOf('«'), marked.lastIndexOf('»')];
  return { m: parse(marked.slice(0, open) + marked.slice(open + 1, close) + marked.slice(close + 1)), at: span(open, close - 1) };
}
function after(marked: string, action: Action) {
  const { m, at } = draft(marked);
  const p = plan(m, action, at);
  if (!p) return null;
  const text = apply(m.text, p);
  const { start, end } = p.selection;
  return start === end ? `${text.slice(0, start)}|${text.slice(start)}` : `${text.slice(0, start)}«${text.slice(start, end)}»${text.slice(end)}`;
}
function all(action: Action, cases: [string, string | null][]) {
  for (const [before, expected] of cases) assert.equal(after(before, action), expected, `${JSON.stringify(action)} ${before}`);
}
const inline = (style: InlineStyle): Action => ({ do: 'inline', style });

test('return continues or leaves a list or quote', () =>
  all({ do: 'newline' }, [
    ['- item|', '- item\n- |'], ['1. one|', '1. one\n2. |'], ['3) c|', '3) c\n4) |'], ['* [x] done|', '* [x] done\n* [ ] |'],
    ['- ab|cd', '- ab\n- |cd'], ['- a\n    - b|', '- a\n    - b\n    - |'], ['- a\n- |', '- a\n|'], ['- a\n    - |', '- a\n- |'],
    ['> quote|', '> quote\n> |'], ['> a\n> |', '> a\n|'], ['plain|', null], ['```\n- a|\n```', null], ['- «item»', null], ['-| item', null],
  ]));
test('backspace at the content start outdents or removes the marker', () =>
  all({ do: 'deleteBackward' }, [['- a\n  - |b', '- a\n- |b'], ['- [ ] |b', '|b'], ['> |q', '|q'], ['- b|c', null]]));
test('tab nests under an item, shift+tab takes one step back', () => {
  all({ do: 'indent' }, [
    ['- a\n- b|', '- a\n    - b|'], ['- a\n- «b\n- c»', '- a\n    - «b\n    - c»'], ['- a\n    - b\n    - c|', '- a\n    - b\n        - c|'],
    ['- a|', null], ['- a\n- b\n    - c\n- d\n        - e|', null], ['- a\npara|', null],
  ]);
  all({ do: 'outdent' }, [['- a\n    - b|', '- a\n- b|'], ['- a\n\t- b|', '- a\n- b|'], ['- a|', null]]);
});
test('only the numbers of the touched list change', () => {
  all({ do: 'newline' }, [
    ['1. a|\n2. b\n3. c', '1. a\n2. |\n3. b\n4. c'], ['5. a|\n6. b', '5. a\n6. |\n7. b'],
    ['1. a|\n    1. x\n    2. y\n2. b\n    5. z\n    9. w', '1. a\n2. |\n    1. x\n    2. y\n3. b\n    5. z\n    6. w'],
    ['1. a|\npara\n7. b', '1. a\n2. |\npara\n7. b'], ['1. a|\n\n2. b', '1. a\n2. |\n\n3. b'], ['007. a|', '007. a\n8. |'], ['1. a|\n007. b', '1. a\n2. |\n3. b'],
  ]);
  all({ do: 'indent' }, [['1. a\n2. b\n3. c|\n4. d', '1. a\n2. b\n    3. c|\n3. d']]);
  all({ do: 'deleteBackward' }, [['1. a\n2) |b\n3) c', '1. a\n|b\n3) c']]);
});
test('inline styles keep the selection and the other styles', () => {
  all(inline('bold'), [
    ['a «bold» b', 'a **«bold»** b'], ['a« bold »b', 'a **«bold»** b'], ['a **«bold»** b', 'a «bold» b'], ['a «**bold**» b', 'a «bold» b'],
    ['**bo|ld**', 'bo|ld'], ['***«both»***', '*«both»*'], ['«a\nb»', null], ['|', '**|**'], ['# T\n|', '# T\n**|**'], ['```\nco|de\n```', null],
  ]);
  all(inline('italic'), [['say wo|rd now', 'say _wo|rd_ now'], ['***«both»***', '**«both»**']]);
  all(inline('code'), [['a | b', 'a `|` b'], ['«a`b»', '`` «a`b» ``']]);
  all(inline('strikethrough'), [['«gone»', '~~«gone»~~']]);
  assert.equal(plan(parse('a | b\n--- | ---\nc | d'), inline('bold'), span(17, 17)), null);
});
test('links, headings and lists', () => {
  all({ do: 'link' }, [['see «docs»', 'see [docs](«url»)'], ['«https://a.com»', '[|](https://a.com)'], ['[do|cs](https://a.com)', 'do|cs'], ['a |', 'a [|](url)']]);
  const headings: [number, string, string | null][] = [
    [1, 'Tit|le', '# Tit|le'], [2, '# Tit|le', '## Tit|le'], [2, '## Tit|le', 'Tit|le'], [0, '### «Title»', '«Title»'], [1, '«a\n- b\nc»', '# «a\n- b\n# c»'], [1, '- a|', null],
  ];
  for (const [level, before, expected] of headings) all({ do: 'heading', level }, [[before, expected]]);
  all({ do: 'list', style: 'bullet' }, [['item|', '- item|'], ['  - item|', '  item|'], ['a\n|', 'a\n- |'], ['> q|', null]]);
  all({ do: 'list', style: 'task' }, [['* item|', '* [ ] item|']]);
  all({ do: 'list', style: 'ordered' }, [['«a\n\n- b\n> c»', '1. «a\n\n2. b\n> c»']]);
});
test('tasks are ticked in place and made by [] and a space', () => {
  all({ do: 'task', line: 1 }, [['- [ ] a|\n- [x] b', '- [ ] a|\n- [ ] b']]);
  all({ do: 'task', line: 0 }, [['- [ ] a\n- [x|] b', '- [x] a\n- [x|] b'], ['|- a', null]]);
  all({ do: 'typedSpace' }, [['[]|', '- [ ] |'], ['  [ ]|', '  - [ ] |'], ['a []|', null], ['- []|', null], ['[x]|', null]]);
});
test('an address is pasted over text as a link', () => {
  const url = ' https://a.com/x \n';
  all({ do: 'pasteUrl', url }, [
    ['see «docs» now', 'see [docs](https://a.com/x)| now'], ['«a\nb»', null], ['docs|', null], ['`«code»`', null], ['[«label»](https://b.com)', null],
  ]);
  all({ do: 'pasteUrl', url: 'not a url' }, [['«docs»', null]]);
});
test('code blocks and quotes wrap whole lines', () => {
  all({ do: 'codeBlock' }, [
    ['a|b', '```\na|b\n```'], ['x «one\ntw»o', '```\n«x one\ntwo»\n```'], ['|', '```\n|\n```'], ['a\n|', 'a\n```\n|\n```'], ['```\nco|de\n```', 'co|de'],
    ['```swift\nx|\n```\nafter', 'x|\nafter'], ['```\nco|de', 'co|de'], ['a\n```|\n```', 'a\n|'], ['«a\n```\nb»\n```', null],
  ]);
  all({ do: 'quote' }, [
    ['a|', '> a|'], ['«a\nb»', '> «a\n> b»'], ['«a\n\nb»', '> «a\n\n> b»'], ['|', '> |'], ['> > a|', '> a|'], ['> a|', 'a|'], ['«> a\nb»', '«> a\n> b»'],
    ['  a|', '  > a|'], ['```\nx|\n```', null],
  ]);
});

const format = (marked: string) => {
  const { m, at } = draft(marked);
  return formatting(m, at);
};
const PLAIN: Formatting = { heading: null, inline: [], link: false, codeBlock: false, quote: false, list: null };
test('formatting is told only where all of the selection has it', () => {
  assert.deepEqual(format('|'), PLAIN);
  assert.deepEqual(format('pl|ain'), { ...PLAIN, heading: 0 });
  assert.deepEqual(['## Ti|tle', '«# a\nb»', '- item|'].map((s) => format(s).heading), [2, null, null]);
  const styles: [string, InlineStyle[]][] = [
    ['**bo|ld**', ['bold']], ['***b|i***', ['bold', 'italic']], ['a «**bold**» b', ['bold']], ['a **«bold»** b', ['bold']], ['a **b«ol»d** b', []],
    ['~~st|rike~~', ['strikethrough']], ['`co|de`', ['code']], ['```\nc|\n```', []],
  ];
  for (const [source, expected] of styles) assert.deepEqual(format(source).inline, expected, source);
  assert.deepEqual(['- item|', '«- a\n\n- b»', '«- a\n1. b»', '- [ ] t|'].map((s) => format(s).list), ['bullet', 'bullet', null, 'task']);
  assert.deepEqual([format('[la|bel](https://example.com)').link, format('> q|').quote, format('«> a\nb»').quote, format('```\nc|\n```').codeBlock], [true, true, false, true]);
});
const lit = (f: Formatting): Action[] => [
  ...f.inline.map(inline),
  ...(f.link ? [{ do: 'link' } as const] : []),
  ...(f.list ? [{ do: 'list', style: f.list } as const] : []),
  ...(f.quote ? [{ do: 'quote' } as const] : []),
  ...(f.codeBlock ? [{ do: 'codeBlock' } as const] : []),
  ...(f.heading ? [{ do: 'heading', level: f.heading } as const] : []),
];
test('a lit button takes syntax away and an unlit one adds it', () => {
  const lights: [string, Action][] = [
    ['**bo|ld**', inline('bold')], ['_it|al_', inline('italic')], ['~~st|rike~~', inline('strikethrough')], ['`co|de`', inline('code')],
    ['[la|bel](https://example.com)', { do: 'link' }], ['- it|em', { do: 'list', style: 'bullet' }], ['1. it|em', { do: 'list', style: 'ordered' }],
    ['- [ ] ta|sk', { do: 'list', style: 'task' }], ['> quo|te', { do: 'quote' }], ['```\nco|de\n```', { do: 'codeBlock' }], ['## hea|ding', { do: 'heading', level: 2 }],
  ];
  for (const [source, action] of lights) {
    const { m, at } = draft(source);
    assert.deepEqual(lit(formatting(m, at)), [action], source);
    const p = plan(m, action, at)!;
    assert.ok(p.text.length < p.range.end - p.range.start, source);
  }
  const { m, at } = draft('plain wo|rd');
  assert.deepEqual(lit(formatting(m, at)), []);
  for (const action of [...lights.map((l) => l[1]), { do: 'heading', level: 1 } as const]) {
    const p = plan(m, action, at)!;
    assert.ok(p.text.length > p.range.end - p.range.start, JSON.stringify(action));
  }
});

// ---- What shows its syntax

test('the lines touched are revealed, and whole code blocks', () => {
  const source = '# a\nb **c**\n```\ncode\n```\nd\n';
  const m = parse(source);
  for (const [at, length, focused, lines] of [[5, 0, true, [1]], [3, 0, true, [0]], [1, 5, true, [0, 1]], [17, 0, true, [2, 3, 4]], [source.length, 0, true, [6]], [5, 0, false, []]] as [number, number, boolean, number[]][]) {
    assert.deepEqual([...revealed(m, span(at, at + length), focused)].sort(), lines);
  }
  assert.deepEqual([...revealed(parse('a\nb'), span(3, 3), true)], [1]);
});
test('the caret never rests in hidden syntax', () => {
  const m = parse('a\n- b\n1. c\n# d\n');
  for (const [proposed, previous, stepping, shown, expected] of [
    [2, 0, false, [], 4], [3, 0, false, [], 4], [2, 5, false, [1], 4], [3, 4, true, [1], 1], [3, 4, false, [1], 4], [2, 1, true, [], 4],
    [6, 9, false, [2], 6], [7, 0, false, [], 9], [11, 0, false, [], 13], [5, 0, false, [], 5],
  ] as [number, number, boolean, number[], number][]) {
    assert.equal(restingCaret(m, proposed, previous, stepping, new Set(shown)), expected, `${proposed} from ${previous}`);
  }
  assert.equal(restingCaret(parse('a\r\n- b'), 4, 5, true, new Set([1])), 1);
  assert.equal(restingCaret(parse('- x'), 1, 2, true, new Set([0])), 2);
  const bold = parse('a\nTry **bold** text\n');
  for (const [proposed, shown, expected] of [[7, [], 8], [13, [], 12], [6, [], 6], [7, [1], 7]] as [number, number[], number][]) {
    assert.equal(restingCaret(bold, proposed, 0, false, new Set(shown)), expected);
  }
  assert.deepEqual([[1, true], [2, true], [0, false]].map(([l, r]) => hidesMarker(m.lines[l as number]!, r as boolean)), [true, false, false]);
});
