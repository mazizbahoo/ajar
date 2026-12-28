// The original's cases for replies: AIChatTests+Markdown (blocks, maths, citations, find) and ChatMarkdownTests.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { parse, type Align, type Block, type Item } from '../src/chat/blocks.ts';
import { pieces, typeset } from '../src/chat/maths.ts';
import { inline, plainOf, type Span } from '../src/chat/inline.ts';
import { anchors, matches } from '../src/chat/find.ts';

const p = (text: string): Block => ({ t: 'paragraph', text });
const item = (...blocks: Block[]): Item => ({ blocks, checked: null });
const task = (text: string, checked: boolean): Item => ({ blocks: [p(text)], checked });
const bullets = (...items: Item[]): Block => ({ t: 'list', start: null, items });
const numbers = (start: number, ...items: Item[]): Block => ({ t: 'list', start, items });
const code = (text: string, language: string | null = null): Block => ({ t: 'code', language, text });
const table = (header: string[], align: Align[], rows: string[][]): Block => ({ t: 'table', header, align, rows });
const pending: Block = { t: 'pendingMath' };

test('a heading, a list and an open streaming fence become blocks', () => {
  const blocks = parse('# Heading\n\n- first\n- [x] done\n\n```swift\nlet answer = 42');
  assert.equal(blocks.length, 3);
  assert.deepEqual([blocks[0], blocks[2]], [{ t: 'heading', level: 1, text: 'Heading' }, code('let answer = 42', 'swift')]);
});
test('blocks are read as CommonMark reads them', () => {
  const all: [string, Block[]][] = [
    ['| Name | Qty |\n|:-----|----:|\n| a \\| b | 1 |\n| short |', [table(['Name', 'Qty'], ['left', 'right'], [['a \\| b', '1'], ['short', '']])]],
    ['prose\n---', [p('prose'), { t: 'rule' }]],
    ['> quoted\n> - item\nlazy', [{ t: 'quote', blocks: [p('quoted'), bullets(item(p('item\nlazy')))] }]],
    [
      '- parent\n  - child\n- [ ] open\n- [x] closed\n\n3. three\n4. four',
      [bullets(item(p('parent'), bullets(item(p('child')))), task('open', false), task('closed', true)), numbers(3, item(p('three')), item(p('four')))],
    ],
    ['- a\n\n  b\n- c', [bullets(item(p('a'), p('b')), item(p('c')))]],
    ['# C#\n## Title ##\n####### seven', [{ t: 'heading', level: 1, text: 'C#' }, { t: 'heading', level: 2, text: 'Title' }, p('####### seven')]],
    ['text\n2. two', [p('text\n2. two')]],
    ['text\n1. one', [p('text'), numbers(1, item(p('one')))]],
    ['~~~\nlet x = `y`\n~~~\nafter', [code('let x = `y`'), p('after')]],
    ['````\n```\n````', [code('```')]],
    ['one\ntwo\n\nthree', [p('one\ntwo'), p('three')]],
  ];
  for (const [source, blocks] of all) assert.deepEqual(parse(source), blocks, source);
});

// ---- Maths

test('inline maths is found while prices, an escaped dollar and code stay text', () => {
  assert.deepEqual(pieces('Roots \\(x^2\\) and $y$, at $5 or $10, \\$3, `$z$`.'), [
    { t: 'text', text: 'Roots ' },
    { t: 'math', tex: 'x^2', display: false, source: '\\(x^2\\)' },
    { t: 'text', text: ' and ' },
    { t: 'math', tex: 'y', display: false, source: '$y$' },
    { t: 'text', text: ', at $5 or $10, \\$3, `$z$`.' },
  ]);
  for (const text of ['US$5 and US$6', '$x$5']) assert.deepEqual(pieces(text), [{ t: 'text', text }]);
  assert.deepEqual(pieces('so \\(x + \\frac{1}{'), [{ t: 'text', text: 'so ' }, { t: 'unclosed', source: '\\(x + \\frac{1}{' }]);
});
test('a formula is one thing in bold or in a link, and keeps the link', () => {
  const spans = inline('**Bold \\(x\\)** and $\\foo$ and [$y$](https://example.com)');
  assert.equal(plainOf(spans), 'Bold \ufffc and $\\foo$ and \ufffc');
  const last = spans.at(-1)!;
  assert.deepEqual(last, { t: 'link', url: 'https://example.com', inside: [{ t: 'math', tex: 'y', display: false, source: '$y$' }] });
});
test('display maths takes its lines, and the prose around it stays prose', () => {
  assert.deepEqual(parse('The formula:\n$$\nx = \\frac{a}{b}\n$$\nwhere $b \\ne 0$.'), [
    p('The formula:'),
    { t: 'math', tex: 'x = \\frac{a}{b}', source: '$$\nx = \\frac{a}{b}\n$$' },
    p('where $b \\ne 0$.'),
  ]);
  const all: [string, Block[]][] = [
    ['\\[ \\unknown{x} \\]', [code('\\unknown{x}', 'latex')]],
    ['$$\n\\frac{a}{b', [p('$$\n\\frac{a}{b')]],
    ['$$x$$ is small', [p('$$x$$ is small')]],
    ['```\n$$x$$\n```', [code('$$x$$')]],
  ];
  for (const [source, blocks] of all) assert.deepEqual(parse(source), blocks, source);
});
test('what the original typesets is typeset, and the rest shows as its source', () => {
  const good = [
    '\\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}', '\\sum_{i=1}^{n} i', '\\int_0^\\infty e^{-x^2}\\,dx', '\\lim_{x \\to 0} \\frac{\\sin x}{x}',
    '\\left( \\frac{a}{b} \\right)^2', '\\binom{n}{k}', '\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}', '\\sqrt[3]{8}', "f''(x)",
    '\\begin{cases} x & \\text{if } x > 0 \\\\ -x & \\text{else} \\end{cases}', '\\begin{aligned} a &= b \\\\ &= c \\end{aligned}',
    '\\mathbb{R}^n \\vec{v} \\hat{x}', '\\boxed{x = 5} \\overline{AB} \\not= \\operatorname{rank}(A)', 'a & b', 'a \\\\ b',
  ];
  const bad = ['\\foo{x}', 'x^2^3', '\\frac{1}{', '\\left( x', '\\begin{tikzcd}\\end{tikzcd}', '{'.repeat(60) + '}'.repeat(60), 'x'.repeat(4001), '\\href{https://a.b}{x}', '\\includegraphics{x}'];
  assert.deepEqual(good.filter((t) => typeset(t) === null), []);
  assert.deepEqual(bad.filter((t) => typeset(t) !== null), []);
});
test('maths still arriving is held back only at the end', () => {
  const all: [string, boolean, Block[]][] = [
    ['The formula:\n$$\n\\frac{a}{b', true, [p('The formula:'), pending]],
    ['The formula:\n$$\n\\frac{a}{b', false, [p('The formula:'), p('$$\n\\frac{a}{b')]],
    ['Roots \\(x + \\frac{1}{', true, [p('Roots ')]],
    ['\\(x', true, []],
    ['Roots \\(x + \\frac{1}{', false, [p('Roots \\(x + \\frac{1}{')]],
    ['It costs $5 and $x', true, [p('It costs $5 and $x')]],
    ['A stray \\( here\n\nMore \\(y', true, [p('A stray \\( here'), p('More ')]],
    ['$$\nx\n\nafter', true, [p('$$\nx'), p('after')]],
    ['Text\n$$\nx = \\frac{a}{b}.\n', true, [p('Text'), pending]],
    ['$$\nx\n\n', true, [pending]],
    ['Roots \\(x +\n', true, [p('Roots ')]],
    ['Text\n$$\nx = \\frac{a}{b}.\n', false, [p('Text'), p('$$\nx = \\frac{a}{b}.')]],
    ['- item\n  $$\n  x', true, [bullets(item(p('item'), pending))]],
    ['- a\n  $$\n  x\n- b', true, [bullets(item(p('a'), p('$$\nx')), item(p('b')))]],
    ['## Area \\(\\pi r', true, [{ t: 'heading', level: 2, text: 'Area ' }]],
    ['| A | B |\n| - | - |\n| 1 | \\(x', true, [table(['A', 'B'], ['left', 'left'], [['1', '']])]],
  ];
  for (const [source, midStream, blocks] of all) assert.deepEqual(parse(source, midStream), blocks, JSON.stringify(source));
  assert.equal(parse('$$x$$', true)[0]!.t, 'math');
});

// ---- Within a line

test('only web and mail addresses can be pressed', () => {
  const spans = inline('[web](https://example.com) [mail](mailto:a@example.com) [file](file:///C:/Windows/notepad.exe) [app](ms-settings:display)');
  const links = spans.filter((s): s is Extract<Span, { t: 'link' }> => s.t === 'link').map((s) => s.url);
  assert.deepEqual(links, ['https://example.com', 'mailto:a@example.com']);
  assert.equal(plainOf(spans), 'web mail file app');
});
test('markup in a reply is only its text', () => {
  assert.equal(plainOf(inline('a <img src=x onerror=1> <b>b</b> &lt;')), 'a <img src=x onerror=1> <b>b</b> <');
});
test('a citation lands after the full stop of the sentence that cited it', () => {
  const spans = inline('Read [the guide](https://example.com/guide) first. Then see https://example.org/faq.');
  const numbers = new Map([['https://example.com/guide', 1], ['https://example.org/faq', 2]]);
  const plain = plainOf(spans);
  assert.deepEqual(anchors(spans, numbers).map((a) => [a.offset, a.number]), [[plain.indexOf('first.') + 6, 1], [plain.length, 2]]);
  assert.deepEqual(anchors(spans, new Map()), []);
});
test('find looks past capitals and accents and never overlaps', () => {
  assert.deepEqual(matches('Apple ÁPPLE applé', 'apple'), [[0, 5], [6, 11], [12, 17]]);
  // A letter that is written as two is still one place.
  assert.deepEqual(matches('cafe\u0301 café', 'café'), [[0, 5], [6, 10]]);
  assert.deepEqual(matches('aaa', 'aa'), [[0, 2]]);
  assert.deepEqual(matches('abc', ''), []);
});
