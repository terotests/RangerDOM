#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// @webref/css (the CSS specs' property, type and function grammars) ->
// style/src/css_grammar.rs, what CssValid (style/src/css_valid.rs) checks a
// declaration's value with.
//   node tools/gen-grammar.mjs          write it
//   node tools/gen-grammar.mjs --check  fail if it is out of date
//
// One line per grammar: "P name=syntax" (a property), "T name=syntax" (a
// <type>), "F name()=syntax" (a function, <name()> in a grammar); "S" a
// shorthand's longhands, "I" a property's initial value. A later
// line of the same name wins: OVERRIDES below come last. The types CssValid
// knows itself (<length>, <number>, <string>, ...) have no line.
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const require = createRequire(import.meta.url);
const css = require("@webref/css/css.json");
const webrefVersion = require("@webref/css/package.json").version;

// what the specs give as prose only, or as something CssValid would read
// wrongly
const OVERRIDES = [
  "T border-style=none | hidden | dotted | dashed | solid | double | groove | ridge | inset | outset",
  "T border-width=<line-width>",
  "T box=border-box | padding-box | content-box",
  "T family-name=<string> | <custom-ident>+",
  "T generic-family=serif | sans-serif | cursive | fantasy | monospace | system-ui | emoji | math | fangsong | ui-serif | ui-sans-serif | ui-monospace | ui-rounded | generic( <custom-ident> )",
  "T margin-width=<length-percentage> | auto",
  "T padding-width=<length-percentage [0,∞]>",
  "T top=<length> | auto",
  "T right=<length> | auto",
  "T bottom=<length> | auto",
  "T left=<length> | auto",
  "T paint=none | <color> | <url> [ none | <color> ]? | context-fill | context-stroke | <image> | <svg-paint>",
  "P quotes=auto | none | match-parent | [ <string> <string> ]+",
  "P scroll-snap-stop=normal | always | before",
  "T age=child | young | old",
  "T gender=male | female | neutral",
  "T size-keyword=<absolute-size> | <relative-size>",
  "F brightness()=brightness( [ <number [0,∞]> | <percentage [0,∞]> ]? )",
  "F contrast()=contrast( [ <number [0,∞]> | <percentage [0,∞]> ]? )",
  "F grayscale()=grayscale( [ <number [0,∞]> | <percentage [0,∞]> ]? )",
  "F invert()=invert( [ <number [0,∞]> | <percentage [0,∞]> ]? )",
  "F opacity()=opacity( [ <number [0,∞]> | <percentage [0,∞]> ]? )",
  "F saturate()=saturate( [ <number [0,∞]> | <percentage [0,∞]> ]? )",
  "F sepia()=sepia( [ <number [0,∞]> | <percentage [0,∞]> ]? )",
  "F blur()=blur( <length [0,∞]>? )",
  "T animateable-feature=scroll-position | contents | <custom-ident>",
  "F repeat()=repeat( [ <integer [1,∞]> | auto-fill | auto-fit ] , <any-value> )",
  "F -webkit-image-set()=-webkit-image-set( <image-set-option># )",
  "F cross-origin()=cross-origin( <any-value> )",
  "F integrity()=integrity( <any-value> )",
  "F referrer-policy()=referrer-policy( <any-value> )",
];

const lines = [];
const seen = new Map();
function add(kind, name, syntax) {
  if (!syntax) return;
  const key = kind + " " + name;
  // (a function defined twice, by two specs: either form)
  if (seen.has(key) && kind === "F") {
    const at = seen.get(key);
    lines[at] = lines[at] + " | " + syntax;
    return;
  }
  seen.set(key, lines.length);
  lines.push(key + "=" + syntax);
}
for (const t of css.types) add("T", t.name, t.syntax);
for (const f of css.functions) add("F", f.name, f.syntax);
const byName = new Map(css.properties.map((p) => [p.name, p]));
for (const p of css.properties) {
  let syntax = p.syntax;
  if (!syntax && p.legacyAliasOf && byName.has(p.legacyAliasOf)) syntax = byName.get(p.legacyAliasOf).syntax;
  add("P", p.name, syntax);
}
// shorthands' longhands ("S name=a b c") and properties' initial values
// ("I name=value"), for CssValid.expand and serialize
for (const p of css.properties) {
  if (p.longhands && p.longhands.length) { seen.set("S " + p.name, lines.length); lines.push("S " + p.name + "=" + p.longhands.join(" ")); }
  if (typeof p.initial === "string" && p.initial && !/\s(individual|prose|agent|see|depends)\b|^see |^n\/a$|^as |^depends/i.test(p.initial)) { seen.set("I " + p.name, lines.length); lines.push("I " + p.name + "=" + p.initial); }
}
for (const o of OVERRIDES) {
  const sp = o.indexOf(" "), eq = o.indexOf("=");
  const key = o.slice(0, eq);
  if (seen.has(key)) lines[seen.get(key)] = o;
  else { seen.set(key, lines.length); lines.push(o); }
}
const text = lines.join("\n").replace(/\s+/g, (m) => (m.includes("\n") ? "\n" : " "));

// Rust: literals of about 4 KB (what Ranger's targets take in one), ASCII
// with \u{...} for the rest (∞ in ranges)
const lit = (s) => '"' + s.replace(/\\/g, "\\\\").replace(/"/g, '\\"').replace(/\n/g, "\\n").replace(/[^\x20-\x7e\\n]/g, (c) => "\\u{" + c.codePointAt(0).toString(16) + "}") + '"';
let out = "// SPDX-License-Identifier: MIT\n";
out += `// GENERATED from @webref/css ${webrefVersion} by tools/gen-grammar.mjs — do not edit.\n\n`;
out += "//! The specs' grammars of CSS properties, types and functions, one per\n//! line (see tools/gen-grammar.mjs), for CssValid.\n\n";
out += "pub fn grammar_text() -> String {\n    let mut s = String::new();\n";
let chunk = "";
for (const l of text.split("\n")) {
  if (chunk.length + l.length > 3500 && chunk) { out += `    s.push_str(${lit(chunk)});\n`; chunk = ""; }
  chunk += l + "\n";
}
if (chunk) out += `    s.push_str(${lit(chunk)});\n`;
out += "    s\n}\n";

const file = path.join(ROOT, "style/src/css_grammar.rs");
if (process.argv.includes("--check")) {
  if (!fs.existsSync(file) || fs.readFileSync(file, "utf8") !== out) { console.error("style/src/css_grammar.rs is out of date: node tools/gen-grammar.mjs"); process.exit(1); }
} else {
  fs.writeFileSync(file, out);
  console.log(`wrote style/src/css_grammar.rs (${lines.length} grammars, ${text.length} B)`);
}
