// The original's cases of its SyntaxHighlighting package: LanguagesTests, StreamingTests and TokenizationTests.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { SIZE_LIMIT, tokens } from '../src/syntax/highlight.ts';

type Span = [string, string];
const spans = (code: string, language: string): Span[] => tokens(code, language).map((t) => [code.slice(t.start, t.end), t.kind]);
const holds = (all: Span[], one: Span) => all.some((s) => s[0] === one[0] && s[1] === one[1]);
const example = (language: string, code: string, expected: Span[], forbidden: Span[] = []) => ({ language, code, expected, forbidden });

test('a fence\'s name selects the grammar', () => {
  const all: [string, string, string, string][] = [
    ['swift|Swift|SWIFT|swift title=main.swift|swift{1,3}', 'let x = 1', 'let', 'keyword'],
    ['js|javascript|jsx|mjs', 'const a = 1', 'const', 'keyword'],
    ['ts|tsx|typescript', 'interface A {}', 'interface', 'keyword'],
    ['sh|bash|zsh|shell|console', 'git status', 'git', 'function'],
    ['c++|cpp|cc|hpp', 'namespace a {}', 'namespace', 'keyword'],
  ];
  for (const [names, code, text, kind] of all) for (const name of names.split('|')) assert(holds(spans(code, name), [text, kind]), name);
});
test('unknown and plain fences have no colours', () => {
  for (const name of [null, '', 'text', 'plaintext', 'markdown', 'klingon', '  ']) assert.deepEqual(tokens('let x = 1 // not code', name), []);
});
test('an unfinished block has tokens that hold something, never overlap and end in time', () => {
  const all: [string, string][] = [
    ['swift', '@MainActor final class A { func f() { let s = """\nx\n""" /* c */ } }'],
    ['python', 'f"a{b}" rb\'x\' """doc""" # c\n@d\nclass X(Y): pass'],
    ['html', '<a href="x" b=c><!-- c --><script>var x = \'1\'</script></a> &amp'],
    ['css', 'a:hover { color: #fff; background: url(x.png) } /* c */ @media (a: b) {}'],
    ['bash', '$ echo "$a ${b}" | grep -rn \'x\' # c\nif [ -f x ]; then :; fi'],
    ['yaml', '- "a": b\n  c: \'d\' # e\nurl: http://x'],
    ['rust', '#![allow(x)] fn f<\'a>(x: &\'a str) { println!("{}", \'c\'); }'],
    ['sql', 'SELECT \'a\'\'b\', "c" FROM t -- x\n/* y'],
    ['diff', '@@ -1 +1 @@\n-a\n+b'],
  ];
  for (const [language, whole] of all) {
    for (let length = 0; length <= whole.length; length += 1) {
      let end = 0;
      for (const t of tokens(whole.slice(0, length), language).sort((a, b) => a.start - b.start)) {
        assert(t.start >= end && t.end > t.start, whole.slice(0, length));
        end = t.end;
      }
      assert(end <= length);
    }
  }
});
test('a block over the limit stays plain', () => {
  const line = 'let value = 42 // a line of code\n';
  const lines = Math.floor(SIZE_LIMIT / line.length);
  assert(tokens(line.repeat(lines - 2), 'swift').length > 0);
  assert.deepEqual(tokens(line.repeat(lines + 2), 'swift'), []);
});

const examples = [
        example(
            "swift",
            "@MainActor struct Point: Codable {\n    let x = 42 // origin\n    func scaled(by factor: Double) -> Point { Point(x: \"a\\(x)\") }\n    #if DEBUG\n    #endif\n}",
            [
                ["@MainActor", 'attribute'], ["struct", 'keyword'], ["Point", 'type'], ["Codable", 'type'],
                ["let", 'keyword'], ["42", 'number'], ["// origin", 'comment'], ["func", 'keyword'],
                ["scaled", 'function'], ["Double", 'type'], ["\"a\\(x)\"", 'string'], ["#if", 'attribute']
            ], [["x", 'keyword']]),
        example("swift", "let a = foo.init(); b.self", [["init", 'function']]),
        example("swift", "let value = view.default", [["let", 'keyword']], [["default", 'keyword']]),
        example(
            "python",
            "@dataclass\nclass Point(Base):\n    def __init__(self, x: int = 0):\n        self.label = f\"v={x}\"  # note\n        return None\n\nmatch command:\n    case \"go\": pass\nMAX_SIZE = 10\ndoc = \"\"\"two\nlines\"\"\"",
            [
                ["@dataclass", 'attribute'], ["class", 'keyword'], ["Point", 'type'], ["Base", 'type'],
                ["def", 'keyword'], ["__init__", 'function'], ["self", 'keyword'], ["int", 'type'],
                ["f\"v={x}\"", 'string'], ["# note", 'comment'], ["None", 'constant'], ["match", 'keyword'],
                ["case", 'keyword'], ["MAX_SIZE", 'constant'], ["\"\"\"two\nlines\"\"\"", 'string']
            ]),
        example("python", "match = re.match(p, s)", [["match", 'function']], [["match", 'keyword']]),
        example("python", "x = '#not a comment'", [["'#not a comment'", 'string']]),
        example(
            "js",
            "const total = items.reduce((a, b) => a + b, 0)\nconsole.log(`hello ${name}`)\nexport type Alias = string",
            [["const", 'keyword'], ["reduce", 'function'], ["log", 'function'], ["`hello ${name}`", 'string']],
            [["type", 'keyword']]),
        example(
            "ts", "export type Alias = string",
            [["export", 'keyword'], ["type", 'keyword'], ["Alias", 'type'], ["string", 'type']]),
        example("ts", "type = 5", [["5", 'number']], [["type", 'keyword']]),
        example(
            "ts", "let a = 0xFF + 1_000 + 3.5e-2 + .5",
            [["0xFF", 'number'], ["1_000", 'number'], ["3.5e-2", 'number'], [".5", 'number']]),
        example(
            "json", "{\"name\": \"tiny\", \"n\": -1.5e3, \"ok\": true, \"x\": null, \"list\": [\"a\"]}",
            [
                ["\"name\"", 'property'], ["\"tiny\"", 'string'], ["1.5e3", 'number'], ["true", 'constant'],
                ["null", 'constant'], ["\"a\"", 'string']
            ]),
        example(
            "yaml",
            "name: tinycast  # the app\nlist:\n  - a: 1\n  - \"quoted\": yes\nurl: http://example.com/x",
            [
                ["name", 'property'], ["# the app", 'comment'], ["list", 'property'], ["a", 'property'],
                ["1", 'number'], ["\"quoted\"", 'property'], ["yes", 'constant'], ["url", 'property']
            ], [["http", 'property']]),
        example(
            "toml",
            "[server]\nhost = \"localhost\" # name\nport = 8080",
            [
                ["[server]", 'type'], ["host", 'property'], ["\"localhost\"", 'string'],
                ["# name", 'comment'], ["port", 'property'], ["8080", 'number']
            ]),
        example(
            "bash",
            "$ git commit -m \"msg\" # note\nif [ -f x ]; then echo $HOME ${PATH}; fi\nsudo rm -rf /tmp/x | grep foo",
            [
                ["git", 'function'], ["-m", 'attribute'], ["\"msg\"", 'string'], ["# note", 'comment'],
                ["if", 'keyword'], ["-f", 'attribute'], ["then", 'keyword'], ["echo", 'function'],
                ["$HOME", 'property'], ["${PATH}", 'property'], ["fi", 'keyword'], ["sudo", 'function'],
                ["rm", 'function'], ["-rf", 'attribute'], ["grep", 'function']
            ], [["commit", 'function'], ["foo", 'function']]),
        example("sh", "echo $# and ${#list[@]}", [["$#", 'property']]),
        example(
            "dockerfile", "FROM swift:6 AS build\nRUN swift build", [["FROM", 'keyword'], ["RUN", 'keyword']]),
        example(
            "sql", "select name, Count(*) from users where city = 'it''s' -- why\n/* block */ LIMIT 5",
            [
                ["select", 'keyword'], ["Count", 'function'], ["from", 'keyword'], ["where", 'keyword'],
                ["'it''s'", 'string'], ["-- why", 'comment'], ["/* block */", 'comment'], ["LIMIT", 'keyword'],
                ["5", 'number']
            ]),
        example("sql", "create table t (id int, name varchar(20))", [["int", 'type'], ["table", 'keyword']]),
        example(
            "c", "#include <stdio.h>\nint main(void) { printf(\"hi\"); return NULL; }",
            [
                ["#include", 'attribute'], ["<stdio.h>", 'string'], ["int", 'type'], ["main", 'function'],
                ["printf", 'function'], ["NULL", 'constant']
            ]),
        example(
            "rust",
            "fn main() { let s: &'static str = \"x\"; println!(\"{}\", s); }\n#[derive(Debug)]\nstruct Foo<'a> { x: &'a i32 }",
            [
                ["fn", 'keyword'], ["main", 'function'], ["'static", 'attribute'], ["println", 'function'],
                ["#[derive(Debug)]", 'attribute'], ["Foo", 'type'], ["'a", 'attribute'], ["i32", 'type']
            ]),
        example("rust", "let c = 'x'", [["'x'", 'string']]),
        example(
            "go",
            "package main\nfunc (p Person) Name() string { return fmt.Sprintf(\"%d\", 1) }\ntype Person struct{}",
            [
                ["func", 'keyword'], ["Name", 'function'], ["Sprintf", 'function'], ["Person", 'type'],
                ["string", 'type']
            ]),
        example(
            "java", "@Override\npublic static void main(String[] args) {}",
            [["@Override", 'attribute'], ["public", 'keyword'], ["String", 'type'], ["main", 'function']]),
        example(
            "lua", "local function go() return nil end -- done\n--[[ block ]]",
            [["-- done", 'comment'], ["--[[ block ]]", 'comment']]),
        example(
            "php", "$name = strlen($input); // done",
            [["$name", 'property'], ["strlen", 'function'], ["// done", 'comment']]),
        example(
            "ruby", "def greet(name)\n  puts \"hi\"\nend",
            [["def", 'keyword'], ["greet", 'function'], ["end", 'keyword']]),
        example(
            "html",
            "<div class=\"a\" id=b>text &amp; more<br/></div><!-- note -->\n<script>let x = 1</script><style>a { color: red }</style>",
            [
                ["<div", 'keyword'], ["class", 'property'], ["\"a\"", 'string'], ["b", 'string'],
                ["&amp;", 'constant'], ["<br", 'keyword'], ["/>", 'keyword'], ["</div", 'keyword'],
                ["<!-- note -->", 'comment'], ["let", 'keyword'], ["1", 'number'], ["color", 'property']
            ], [["text", 'keyword']]),
        example(
            "xml", "<?xml version=\"1.0\"?>\n<root xmlns:a=\"u\"/>",
            [["<root", 'keyword'], ["xmlns:a", 'property']]),
        example(
            "css",
            "@media (max-width: 600px) { a:hover, .btn#main { color: #fff; margin: 0 auto 12px; background: url(a.png) } }\n:root { --accent: rgb(10, 20, 30) !important; }",
            [
                ["@media", 'keyword'], ["600px", 'number'], ["a", 'keyword'], [":hover", 'attribute'],
                [".btn", 'type'], ["#main", 'type'], ["color", 'property'], ["#fff", 'number'],
                ["margin", 'property'], ["12px", 'number'], ["url", 'function'], ["--accent", 'property'],
                ["rgb", 'function'], ["!important", 'keyword']
            ], [["max-width", 'keyword'], ["a.png", 'property']]),
        example(
            "diff", "--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n-old\n+new\n same",
            [
                ["--- a/x", 'comment'], ["+++ b/x", 'comment'], ["@@ -1,2 +1,2 @@", 'type'], ["-old", 'deleted'],
                ["+new", 'inserted']
            ])
];
test('each grammar tells tokens apart by where they stand', () => {
  for (const { language, code, expected, forbidden } of examples as ReturnType<typeof example>[]) {
    const all = spans(code, language);
    assert.deepEqual(expected.filter((s) => !holds(all, s)), [], `${language}: ${code}`);
    assert.deepEqual(forbidden.filter((s) => holds(all, s)), [], `${language}: ${code}`);
  }
});
test('a hash inside a word starts no comment', () => {
  assert.deepEqual(spans('echo $# and a#b # note', 'sh').filter((s) => s[1] === 'comment'), [['# note', 'comment']]);
});
test('a comparison opens no tag', () => assert.deepEqual(tokens('if a < b && c > d', 'html'), []));
test('a line of context in a diff is plain', () => {
  assert.deepEqual(spans('--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n-old\n+new\n same', 'diff').map((s) => s[0]), ['--- a/x', '+++ b/x', '@@ -1,2 +1,2 @@', '-old', '+new']);
});
test('places count UTF-16 after an emoji', () => assert(holds(spans('let s = "😀 café" + 42', 'swift'), ['42', 'number'])));
