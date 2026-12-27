// The original's cases for Markdown outside notes: MarkdownInlineTests. Colours, maths and flows are with their own code.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { lexer, type Token, type Tokens } from 'marked';
import { imageOf, imageTag, plain, rowsOf, safeLink } from '../src/markdown/model.ts';

const inline = (text: string) => (lexer(text, { gfm: true })[0] as Tokens.Paragraph).tokens;
const kinds = (text: string) => lexer(text, { gfm: true }).filter((t) => t.type !== 'space' && t.type !== 'def');

test('images keep their own words and inline code is left alone', () => {
  const parts = inline('**Report** ![First *chart*](assets/chart.png)![Second chart](assets/chart.png)![](assets/chart.png) `![code](assets/chart.png)`');
  const rows = rowsOf(parts);
  assert.deepEqual(rows.slice(1, 4), [
    { image: { source: 'assets/chart.png', alt: 'First chart' } },
    { image: { source: 'assets/chart.png', alt: 'Second chart' } },
    { image: { source: 'assets/chart.png', alt: '' } },
  ]);
  assert.equal(rows.length, 5);
  assert.equal(plain((rows[0] as { line: Token[] }).line), 'Report ');
  assert.equal(parts[0]!.type, 'strong');
  assert.equal(plain((rows[4] as { line: Token[] }).line), ' ![code](assets/chart.png)');
});

test('a badge stays with the text but an illustration gets its own row', () => {
  const parts = inline('Build ![Open](status.png?raycast-width=16&raycast-height=16) is ready.');
  assert.deepEqual(rowsOf(parts), [{ line: parts }]);
  const image = imageTag('<img alt="Open" src="status.gif" height="200" />')!;
  assert.equal(image.height, 200);
  assert.equal(image.alt, 'Open');
  const tag = { type: 'html', raw: '<img alt="Open" src="status.gif" height="200" />' } as Token;
  assert.deepEqual(rowsOf([...parts, tag]), [{ line: parts }, { image }]);
});

test('image tags are limited to pictures', () => {
  assert.equal(imageTag('<img src="picture" onload="open()"/>'), null);
  assert.equal(imageTag('<img src="a"><img src="b">'), null);
  assert.equal(imageTag('<img src="a" width="0" height="50000">')?.width, undefined);
  assert.equal(imageTag('<img src="a" height="50000">')?.height, 512);
});

test('an address carries a size and a tint', () => {
  assert.deepEqual(imageOf('a.png?raycast-height=20&raycast-tint-color=%23ff0000'), { source: 'a.png?raycast-height=20&raycast-tint-color=%23ff0000', alt: '', height: 20, tint: '#ff0000' });
});

test('documents know underlines, indented code and references outside fences', () => {
  const source = `Title
=====

Read [the docs][guide] or \`[a][guide]\`

    let count = 42

\`\`\`
[guide]: https://example.org/wrong
\`\`\`

[Guide]: https://example.org/right`;
  const blocks = kinds(source) as Tokens.Generic[];
  assert.deepEqual(blocks.map((b) => b.type), ['heading', 'paragraph', 'code', 'code']);
  assert.equal(blocks[0]!.depth, 1);
  assert.equal(plain(blocks[1]!.tokens!), 'Read the docs or [a][guide]');
  assert.deepEqual(blocks[1]!.tokens!.flatMap((t) => (t.type === 'link' ? [(t as Tokens.Link).href] : [])), ['https://example.org/right']);
  assert.deepEqual(blocks.slice(2).map((b) => b.text), ['let count = 42', '[guide]: https://example.org/wrong']);
  assert.deepEqual((kinds('Intro\n---') as Tokens.Generic[]).map((b) => [b.type, b.depth, b.text]), [['heading', 2, 'Intro']]);
});

test('only web and mail addresses are links', () => {
  assert.deepEqual(['https://a.b', 'mailto:a@b.c', 'javascript:alert(1)', 'file:///c:/x', 'data:text/html,x'].map(safeLink), [true, true, false, false, false]);
});
