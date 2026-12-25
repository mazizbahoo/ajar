"""Turns Tinycast's calculator cases into crates/core/tests/calc_cases.json, one list per test function."""
import json, re, sys
ref = (sys.argv[1] if len(sys.argv) > 1 else "/tmp/tinycast") + "/Packages/CalculatorEngine/Tests/CalculatorEngineTests/"
TOKEN = re.compile(r'''\s*(?://[^\n]*\n\s*)*(#"(?:.*?)"#|"(?:\\.|[^"\\])*"|\.?[A-Za-z_][\w.]*|-?\d+|[()\[\],:+])''', re.S)
CONST = {"CalcFixtures.now": "2026-07-24T00:18:00Z", "CalcFixtures.septemberNoon": "2026-09-15T12:00:00Z", "Self.septemberNoon": "2026-09-15T12:00:00Z"}
def text(token):
    if token.startswith('#"'): return token[2:-2]
    body = token[1:-1]
    body = re.sub(r"\\u\{([0-9A-Fa-f]+)\}", lambda m: chr(int(m[1], 16)), body)
    return body.replace('\\"', '"').replace("\\n", "\n").replace("\\t", "\t").replace("\\\\", "\\")
class Reader:
    def __init__(self, source): self.t = TOKEN.findall(source); self.i = 0
    def peek(self): return self.t[self.i] if self.i < len(self.t) else ""
    def next(self): self.i += 1; return self.t[self.i - 1]
    def args(self):
        assert self.next() == "("
        named, plain = {}, []
        while self.peek() != ")":
            if self.t[self.i + 1] == ":" : key = self.next(); self.next(); named[key] = self.value()
            else: plain.append(self.value())
            if self.peek() == ",": self.next()
        self.next()
        return plain, named
    def value(self):
        token = self.next()
        out = text(token) if token[0] in '"#' else CONST.get(token, token.lstrip("."))
        while self.peek() == "+": self.next(); out += text(self.next())
        return out
    def cases(self):
        while self.i < len(self.t):
            kind = self.next().lstrip("."); plain, named = self.args()
            case = {"query": plain[0], "kind": kind}
            if kind == "badges": case["source"], case["target"] = named["source"], named["target"]
            elif len(plain) > 1: case["expected"] = plain[1]
            if "region" in named: case["region"] = named["region"]
            while self.peek().startswith("."):
                parts = [p for p in self.peek().split(".") if p]
                if parts[0] in KINDS: break
                self.next()
                for n, part in enumerate(parts):
                    if part == "offline": case["offline"] = True
                    else: case[{"at": "now", "inZone": "zone", "withLocale": "locale", "localized": "separators"}[part]] = self.args()[0][0]
            if self.peek() == ",": self.next()
            yield case
KINDS = {"display", "copy", "expression", "badges", "error", "noResult"}
out = {}
for name in "Arithmetic Units Currency Dates TimeZones Phrases Wording NumberFormat".split():
    source = open(f"{ref}{name}Tests.swift").read()
    for body, function in re.findall(r"arguments: \[\n((?:(?!@Test).)*?)\n        \] as \[CalcCase\]\)\n    func (\w+)", source, re.S):
        out[f"{name}.{function}"] = list(Reader(body).cases())
json.dump(out, open("crates/core/tests/calc_cases.json", "w"), ensure_ascii=False, indent=0)
print(len(out), "tests,", sum(map(len, out.values())), "cases;", sum(len(re.findall(r"^\s*\.(?:display|copy|expression|badges|error|noResult)\(", open(f"{ref}{n}Tests.swift").read(), re.M)) for n in "Arithmetic Units Currency Dates TimeZones Phrases Wording NumberFormat".split()), "in the source")
