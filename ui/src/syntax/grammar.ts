/** The languages whose code is coloured, each by the words and marks it is told by. */

export interface StringRule {
  delimiter: string;
  multiline?: boolean;
  /** A backslash is no escape in it. */
  raw?: boolean;
  /** Its mark written twice stands for the mark. */
  doubling?: boolean;
}
export type Option =
  | 'caseInsensitive'
  | 'capitalizedTypes'
  | 'upperConstants'
  | 'decorators'
  | 'directives'
  | 'lifetimes'
  | 'macros'
  | 'dollarVariables'
  | 'keyedStrings'
  | 'stringPrefixes'
  | 'shell'
  /** A word before a parenthesis is not a call; this is data, not code. */
  | 'plainCalls';
export interface Grammar {
  keywords: Set<string>;
  constants: Set<string>;
  types: Set<string>;
  softKeywords: Set<string>;
  functionIntroducers: Set<string>;
  typeIntroducers: Set<string>;
  lineComments: string[];
  blockComment?: [string, string];
  strings: StringRule[];
  lineKeys?: ':' | '=';
  options: Set<Option>;
}

const words = (list: string) => new Set(list.trim() ? list.trim().split(/\s+/) : []);
interface Given extends Partial<Record<'keywords' | 'constants' | 'types' | 'softKeywords' | 'functionIntroducers' | 'typeIntroducers' | 'options', string>> {
  lineComments?: string[];
  blockComment?: [string, string];
  strings?: StringRule[];
  lineKeys?: ':' | '=';
}
const grammar = (g: Given): Grammar => ({
  keywords: words(g.keywords ?? ''),
  constants: words(g.constants ?? ''),
  types: words(g.types ?? ''),
  softKeywords: words(g.softKeywords ?? ''),
  functionIntroducers: words(g.functionIntroducers ?? ''),
  typeIntroducers: words(g.typeIntroducers ?? ''),
  lineComments: g.lineComments ?? [],
  blockComment: g.blockComment,
  strings: g.strings ?? [],
  lineKeys: g.lineKeys,
  options: words(g.options ?? '') as Set<Option>,
});

const C_BLOCK: [string, string] = ['/*', '*/'];
const DOUBLE = { delimiter: '"' };
const SINGLE = { delimiter: "'" };
const TRIPLE = { delimiter: '"""', multiline: true };
const FUNCTIONS = 'func fn def function fun sub';
const TYPES = 'class struct enum protocol extension interface trait impl actor record typealias';
const JS_KEYWORDS = 'as async await break case catch class const continue debugger default delete do else export extends finally for from function if import in instanceof let new of return static super switch this throw try typeof var void while with yield';
const C_KEYWORDS = 'auto break case const continue default do else enum extern for goto if inline register restrict return sizeof static struct switch typedef union volatile while';
const C_TYPES = 'bool char double float int int8_t int16_t int32_t int64_t intptr_t long ptrdiff_t short signed size_t ssize_t uint8_t uint16_t uint32_t uint64_t uintptr_t unsigned void wchar_t';

const swift = grammar({
  keywords: 'actor any as associatedtype async await borrowing break case catch class consuming continue convenience default defer deinit didSet do dynamic else enum extension fallthrough fileprivate final for func guard if import in indirect init inout internal is isolated lazy let macro mutating nonisolated nonmutating open operator optional override package precedencegroup private protocol public repeat required rethrows return self Self sending some static struct subscript super switch throw throws try typealias unowned var weak where while willSet',
  constants: 'true false nil',
  functionIntroducers: FUNCTIONS,
  typeIntroducers: TYPES,
  lineComments: ['//'],
  blockComment: C_BLOCK,
  strings: [TRIPLE, DOUBLE],
  options: 'capitalizedTypes decorators directives',
});

const javascript = grammar({
  keywords: JS_KEYWORDS,
  constants: 'true false null undefined NaN Infinity',
  functionIntroducers: FUNCTIONS,
  typeIntroducers: TYPES,
  lineComments: ['//'],
  blockComment: C_BLOCK,
  strings: [DOUBLE, SINGLE, { delimiter: '`', multiline: true }],
  options: 'capitalizedTypes decorators',
});

const typescript = grammar({
  keywords: `${JS_KEYWORDS} abstract asserts declare enum implements infer interface is keyof module namespace override private protected public readonly satisfies unique`,
  constants: 'true false null undefined NaN Infinity',
  types: 'string number boolean any unknown never object symbol bigint',
  softKeywords: 'type',
  functionIntroducers: FUNCTIONS,
  typeIntroducers: `${TYPES} type`,
  lineComments: ['//'],
  blockComment: C_BLOCK,
  strings: [DOUBLE, SINGLE, { delimiter: '`', multiline: true }],
  options: 'capitalizedTypes decorators',
});

const python = grammar({
  keywords: 'and as assert async await break class cls continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return self try while with yield',
  constants: 'True False None',
  types: 'int float str bool list dict set tuple bytes bytearray object complex frozenset',
  softKeywords: 'match case',
  functionIntroducers: FUNCTIONS,
  typeIntroducers: TYPES,
  lineComments: ['#'],
  strings: [TRIPLE, { delimiter: "'''", multiline: true }, DOUBLE, SINGLE],
  options: 'capitalizedTypes upperConstants decorators stringPrefixes',
});

const java = grammar({
  keywords: 'abstract assert break case catch class const continue default do else enum extends final finally for goto if implements import instanceof interface native new package permits private protected public record return sealed static strictfp super switch synchronized this throw throws transient try var volatile while yield',
  constants: 'true false null',
  types: 'boolean byte char double float int long short void',
  typeIntroducers: TYPES,
  lineComments: ['//'],
  blockComment: C_BLOCK,
  strings: [TRIPLE, DOUBLE, SINGLE],
  options: 'capitalizedTypes upperConstants decorators',
});

const kotlin = grammar({
  keywords: 'abstract annotation as break by catch class companion const constructor continue crossinline data do dynamic else enum expect external final finally for fun get if import in infix init inline inner interface internal is lateinit noinline object open operator out override package private protected public reified return sealed set super suspend tailrec this throw try typealias val var vararg when where while',
  constants: 'true false null',
  functionIntroducers: FUNCTIONS,
  typeIntroducers: `${TYPES} object`,
  lineComments: ['//'],
  blockComment: C_BLOCK,
  strings: [TRIPLE, DOUBLE, SINGLE],
  options: 'capitalizedTypes upperConstants decorators',
});

const c = grammar({
  keywords: C_KEYWORDS,
  constants: 'true false NULL',
  types: C_TYPES,
  typeIntroducers: 'struct enum union',
  lineComments: ['//'],
  blockComment: C_BLOCK,
  strings: [DOUBLE, SINGLE],
  options: 'capitalizedTypes upperConstants directives',
});

const cpp = grammar({
  keywords: `${C_KEYWORDS} catch class constexpr const_cast decltype delete dynamic_cast explicit export final friend mutable namespace new noexcept operator override private protected public reinterpret_cast static_cast template this throw try typename using virtual`,
  constants: 'true false NULL nullptr',
  types: C_TYPES,
  typeIntroducers: 'class struct enum union namespace',
  lineComments: ['//'],
  blockComment: C_BLOCK,
  strings: [DOUBLE, SINGLE],
  options: 'capitalizedTypes upperConstants directives',
});

const objectiveC: Grammar = {
  ...cpp,
  keywords: new Set([...cpp.keywords, 'self', 'super', 'nil', 'id']),
  options: new Set([...cpp.options, 'decorators']),
};

const csharp = grammar({
  keywords: 'abstract as async await base bool break byte case catch char checked class const continue decimal default delegate do double else enum event explicit extern finally fixed float for foreach goto if implicit in init int interface internal is lock long namespace new object operator out override params private protected public readonly record ref required return sbyte sealed short sizeof stackalloc static string struct switch this throw try typeof uint ulong unchecked unsafe ushort using var virtual void volatile while yield',
  constants: 'true false null',
  typeIntroducers: `${TYPES} namespace`,
  lineComments: ['//'],
  blockComment: C_BLOCK,
  strings: [DOUBLE],
  options: 'capitalizedTypes upperConstants directives',
});

const go = grammar({
  keywords: 'break case chan const continue default defer else fallthrough for func go goto if import interface map package range return select struct switch type var',
  constants: 'true false nil iota',
  types: 'any bool byte complex64 complex128 error float32 float64 int int8 int16 int32 int64 rune string uint uint8 uint16 uint32 uint64 uintptr',
  functionIntroducers: 'func',
  typeIntroducers: 'type',
  lineComments: ['//'],
  blockComment: C_BLOCK,
  strings: [DOUBLE, { delimiter: '`', multiline: true, raw: true }, SINGLE],
});

const rust = grammar({
  keywords: 'as async await break const continue crate dyn else enum extern fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait type unsafe use where while',
  constants: 'true false',
  types: 'i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64 bool char str',
  functionIntroducers: 'fn',
  typeIntroducers: 'struct enum trait impl type',
  lineComments: ['//'],
  blockComment: C_BLOCK,
  strings: [DOUBLE, SINGLE],
  options: 'capitalizedTypes upperConstants directives lifetimes macros',
});

const ruby = grammar({
  keywords: 'alias and begin break case class def do else elsif end ensure for if in module next not or redo rescue retry return self super then undef unless until when while yield',
  constants: 'true false nil',
  functionIntroducers: 'def',
  typeIntroducers: 'class module',
  lineComments: ['#'],
  strings: [DOUBLE, SINGLE],
  options: 'capitalizedTypes upperConstants decorators',
});

const php = grammar({
  keywords: 'abstract and array as break callable case catch class clone const continue declare default do echo else elseif empty enddeclare endfor endforeach endif endswitch endwhile extends final finally fn for foreach function global goto if implements include include_once instanceof insteadof interface isset list match namespace new or print private protected public readonly require require_once return static switch throw trait try unset use var while xor yield',
  constants: 'true false null TRUE FALSE NULL',
  functionIntroducers: 'function fn',
  typeIntroducers: 'class interface trait',
  lineComments: ['//', '#'],
  blockComment: C_BLOCK,
  strings: [DOUBLE, SINGLE],
  options: 'capitalizedTypes upperConstants dollarVariables',
});

const lua = grammar({
  keywords: 'and break do else elseif end for function goto if in local not or repeat return then until while',
  constants: 'true false nil',
  functionIntroducers: 'function',
  lineComments: ['--'],
  blockComment: ['--[[', ']]'],
  strings: [DOUBLE, SINGLE],
});

const sql = grammar({
  keywords: 'add all alter and as asc begin between by case check column commit constraint create cross database default delete desc distinct drop else end exists foreign from full group having if ilike in index inner insert into is join key left like limit not offset on or order outer over partition primary recursive references returning right rollback schema select set table then transaction truncate union unique update values view when where with',
  constants: 'null true false',
  types: 'bigint bigserial blob bool boolean bytea char date datetime decimal double float int integer json jsonb numeric real serial smallint text time timestamp timestamptz tinyint uuid varchar',
  lineComments: ['--'],
  blockComment: C_BLOCK,
  strings: [{ delimiter: "'", raw: true, doubling: true }, { delimiter: '"', raw: true }],
  options: 'caseInsensitive',
});

const shell = grammar({
  keywords: 'case do done elif else esac fi for function if in select then time until while',
  lineComments: ['#'],
  strings: [DOUBLE, { delimiter: "'", raw: true }],
  options: 'shell dollarVariables plainCalls',
});

const dockerfile = grammar({
  keywords: 'ADD ARG AS CMD COPY ENTRYPOINT ENV EXPOSE FROM HEALTHCHECK LABEL MAINTAINER ONBUILD RUN SHELL STOPSIGNAL USER VOLUME WORKDIR',
  lineComments: ['#'],
  strings: [DOUBLE, { delimiter: "'", raw: true }],
  options: 'dollarVariables plainCalls',
});

const json = grammar({
  constants: 'true false null',
  lineComments: ['//'],
  blockComment: C_BLOCK,
  strings: [DOUBLE],
  options: 'keyedStrings plainCalls',
});

const yaml = grammar({
  constants: 'true false null yes no on off True False Null Yes No On Off',
  lineComments: ['#'],
  strings: [DOUBLE, { delimiter: "'", raw: true, doubling: true }],
  lineKeys: ':',
  options: 'plainCalls',
});

const toml = grammar({
  constants: 'true false',
  lineComments: ['#'],
  strings: [TRIPLE, { delimiter: "'''", multiline: true, raw: true }, DOUBLE, { delimiter: "'", raw: true }],
  lineKeys: '=',
  options: 'plainCalls',
});

const ini = grammar({
  constants: 'true false yes no on off',
  lineComments: [';', '#'],
  strings: [DOUBLE, { delimiter: "'", raw: true }],
  lineKeys: '=',
  options: 'plainCalls',
});

const NAMES: [string, Grammar | 'markup' | 'stylesheet' | 'diff'][] = [
  ['swift', swift],
  ['javascript js jsx mjs cjs node', javascript],
  ['typescript ts tsx mts', typescript],
  ['python py python3 py3', python],
  ['java', java],
  ['kotlin kt kts', kotlin],
  ['c h', c],
  ['cpp c++ cc cxx hpp hh hxx', cpp],
  ['objc objective-c objectivec objective-cpp m mm', objectiveC],
  ['csharp cs c# dotnet', csharp],
  ['go golang', go],
  ['rust rs', rust],
  ['ruby rb', ruby],
  ['php', php],
  ['lua', lua],
  ['sql mysql postgres postgresql sqlite pgsql plsql tsql psql', sql],
  ['bash sh shell zsh ksh console shell-session shellscript terminal', shell],
  ['dockerfile docker', dockerfile],
  ['json jsonc json5 jsonl', json],
  ['yaml yml', yaml],
  ['toml', toml],
  ['ini conf cfg properties', ini],
  ['html htm xhtml xml svg plist xsl xaml', 'markup'],
  ['css scss less', 'stylesheet'],
  ['diff patch udiff', 'diff'],
];
const BY_NAME = new Map(NAMES.flatMap(([names, language]) => names.split(' ').map((n) => [n, language] as const)));
/** What the word after a fence stands for. */
export function languageNamed(info: string | null | undefined) {
  const word = (info ?? '').toLowerCase().split(/[ \t{,:]/).find(Boolean);
  return word ? BY_NAME.get(word) : undefined;
}
export const embedded = { script: javascript };
