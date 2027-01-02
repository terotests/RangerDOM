// SPDX-License-Identifier: MIT
//! CssValid -- whether a declaration's value is one its property takes, by
//! the specs' grammars (css_grammar.rs, from @webref/css): what a browser
//! checks when it reads a declaration, so that an invalid one is dropped
//! (a sheet's, a style attribute's, `style.x = ...`, CSS.supports). The
//! grammars are in the CSS value definition syntax; each is compiled when
//! first used into nodes that match the value's tokens, every way they can
//! (the ends a node can reach from a token), so juxtaposition, `&&`, `||`,
//! `|`, the multipliers and the commas that go with an omitted part need no
//! lookahead. What a grammar cannot say is checked here: the numeric types
//! and their units, math functions (calc() and its kin, by the type they
//! give), strings, identifiers, colours' hash digits, url().
//!
//! A value with var(), env() or attr() in it is valid (it is checked when
//! it is computed), as is a CSS-wide keyword alone, a custom property, and
//! a value with a -webkit- word (Chromium takes many). A property no
//! grammar names is valid with a vendor prefix and invalid without.

use crate::css_grammar::grammar_text;
use crate::dom_tree::{is_nan, js_num, js_round};
use std::collections::HashMap;

// grammar nodes
const G_KW: i64 = 1;
const G_TYPE: i64 = 2;
const G_PROP: i64 = 3;
const G_LIT: i64 = 4;
const G_FUNC: i64 = 5;
const G_SEQ: i64 = 6;
const G_ALL: i64 = 7;
const G_ANY: i64 = 8;
const G_ONE: i64 = 9;
const G_BLOCK: i64 = 10;
const G_EMPTY: i64 = 11;

// value tokens
const T_IDENT: i64 = 1;
const T_FUNC: i64 = 2;
const T_NUM: i64 = 3;
const T_PCT: i64 = 4;
const T_DIM: i64 = 5;
const T_STR: i64 = 6;
const T_HASH: i64 = 7;
const T_DELIM: i64 = 8;
const T_COMMA: i64 = 9;
const T_URL: i64 = 10;
const T_BLOCK: i64 = 11;
const T_CLOSE: i64 = 12;
const T_BRACKET: i64 = 13;

// what a math function gives
const C_BAD: i64 = 0;
const C_NUM: i64 = 1;
const C_LEN: i64 = 2;
const C_ANG: i64 = 3;
const C_TIME: i64 = 4;
const C_FREQ: i64 = 5;
const C_RES: i64 = 6;
const C_FLEX: i64 = 7;
const C_PCT: i64 = 8;
const C_LENPCT: i64 = 9;
const C_ANY: i64 = 10;

const MANY: i64 = 100000;

pub struct GNode {
    kind: i64,
    text: String,
    kids: Vec<usize>,
    min: i64,
    max: i64,
    comma: bool,
    req: bool,
    ranged: bool,
    lo: f64,
    hi: f64,
    /// a <custom-ident>: the | it is in, + 1 (0 none)
    scope: usize,
}

pub struct VTok {
    kind: i64,
    /// an identifier, a function's name and a unit in lower case; a
    /// delimiter's character; a string's and a hash's text
    text: String,
    num: f64,
    int: bool,
    /// a function's or block's closing token
    end: usize,
    /// where it starts in the text
    at: usize,
}

pub struct CssValid {
    src: HashMap<String, String>,
    roots: HashMap<String, usize>,
    nodes: Vec<GNode>,
    toks: Vec<VTok>,
    memo: HashMap<i64, Vec<usize>>,
    seen: HashMap<String, bool>,
    seenN: usize,
    depth: i64,
    /// the grammar being compiled and where
    gb: Vec<u8>,
    gs: String,
    gi: usize,
    /// a range a type gives the numbers of its grammar (<length-percentage
    /// [0,∞]>): on, its bounds, its number in ranges (the memo's)
    rOn: bool,
    rlo: f64,
    rhi: f64,
    rid: usize,
    ranges: Vec<f64>,
    /// the keywords of the property's grammar (not <custom-ident>s), by
    /// "property keyword"; the properties done
    kw: HashMap<String, bool>,
    kwDone: HashMap<String, bool>,
    propRoot: usize,
    propName: String,
    tokAt: usize,
    /// an @supports condition's tokens (supports): kinds, texts, ends,
    /// places
    sk: Vec<i64>,
    sx: Vec<String>,
    se: Vec<usize>,
    sa: Vec<usize>,
    scond: String,
}

fn is_name_byte(c: u8) -> bool {
    (c >= 97 && c <= 122) || (c >= 65 && c <= 90) || (c >= 48 && c <= 57) || c == 45 || c == 95 || c >= 128
}

fn is_digit(c: u8) -> bool {
    c >= 48 && c <= 57
}

fn is_ws(c: u8) -> bool {
    c == 32 || c == 9 || c == 10 || c == 13 || c == 12
}

fn add_end(v: &mut Vec<usize>, e: usize) {
    let mut i = 0;
    while i < v.len() {
        if v[i] == e {
            return;
        }
        i += 1;
    }
    v.push(e);
}

fn has_end(v: &Vec<usize>, e: usize) -> bool {
    let mut i = 0;
    while i < v.len() {
        if v[i] == e {
            return true;
        }
        i += 1;
    }
    false
}

fn unit_class(u: &str) -> i64 {
    if u == "px" || u == "em" || u == "rem" || u == "ex" || u == "rex" || u == "ch" || u == "rch" || u == "cap" || u == "rcap" || u == "ic" || u == "ric" || u == "lh" || u == "rlh" {
        return C_LEN;
    }
    if u == "vw" || u == "vh" || u == "vi" || u == "vb" || u == "vmin" || u == "vmax" || u == "cm" || u == "mm" || u == "q" || u == "in" || u == "pt" || u == "pc" {
        return C_LEN;
    }
    if (u.starts_with("sv") || u.starts_with("lv") || u.starts_with("dv") || u.starts_with("cq")) && u.len() >= 3 {
        let r = &u[2..];
        if r == "w" || r == "h" || r == "i" || r == "b" || r == "min" || r == "max" {
            return C_LEN;
        }
    }
    if u == "deg" || u == "grad" || u == "rad" || u == "turn" {
        return C_ANG;
    }
    if u == "s" || u == "ms" {
        return C_TIME;
    }
    if u == "hz" || u == "khz" {
        return C_FREQ;
    }
    if u == "dpi" || u == "dpcm" || u == "dppx" || u == "x" {
        return C_RES;
    }
    if u == "fr" {
        return C_FLEX;
    }
    C_BAD
}

fn at_rule_known(s: &str) -> bool {
    s == "media" || s == "supports" || s == "container" || s == "layer" || s == "font-face" || s == "keyframes" || s == "import" || s == "property" || s == "scope" || s == "starting-style" || s == "page" || s == "namespace" || s == "counter-style" || s == "font-feature-values" || s == "font-palette-values" || s == "position-try" || s == "view-transition" || s == "charset"
}

fn color_fn(s: &str) -> bool {
    s == "rgb" || s == "rgba" || s == "hsl" || s == "hsla" || s == "hwb" || s == "lab" || s == "lch" || s == "oklab" || s == "oklch" || s == "color"
}

fn css_wide(s: &str) -> bool {
    s == "initial" || s == "inherit" || s == "unset" || s == "revert" || s == "revert-layer" || s == "revert-rule"
}

fn math_fn(s: &str) -> bool {
    s == "calc" || s == "min" || s == "max" || s == "clamp" || s == "round" || s == "mod" || s == "rem" || s == "sin" || s == "cos" || s == "tan" || s == "asin" || s == "acos" || s == "atan" || s == "atan2" || s == "pow" || s == "sqrt" || s == "hypot" || s == "log" || s == "exp" || s == "abs" || s == "sign" || s == "progress" || s == "random" || s == "sibling-index" || s == "sibling-count" || s == "calc-size" || s == "anchor" || s == "anchor-size" || s == "-webkit-calc" || s == "container-progress" || s == "media-progress"
}

impl CssValid {
    pub fn new() -> CssValid {
        CssValid {
            src: HashMap::new(),
            roots: HashMap::new(),
            nodes: Vec::new(),
            toks: Vec::new(),
            memo: HashMap::new(),
            seen: HashMap::new(),
            seenN: 0,
            depth: 0,
            gb: Vec::new(),
            gs: String::new(),
            gi: 0,
            rOn: false,
            rlo: 0.0,
            rhi: 0.0,
            rid: 0,
            ranges: Vec::new(),
            kw: HashMap::new(),
            kwDone: HashMap::new(),
            propRoot: 0,
            propName: String::new(),
            tokAt: 0,
            sk: Vec::new(),
            sx: Vec::new(),
            se: Vec::new(),
            sa: Vec::new(),
            scond: String::new(),
        }
    }

    fn load(&mut self) {
        if !self.src.is_empty() {
            return;
        }
        let text = grammar_text();
        for line in text.split('\n') {
            if line.len() < 3 {
                continue;
            }
            match line.find('=') {
                Some(eq) => {
                    self.src.insert(line[0..eq].to_string(), line[eq + 1..].to_string());
                }
                None => {}
            }
        }
    }

    /// a value as getComputedStyle gives it: lengths in absolute units,
    /// em and rem in px (ex and ch too when their sizes are known, else 0), a
    /// calc() of them added up, and the keywords the
    /// property's grammar names in lower case (strings and url() as they
    /// are). em and rem are the element's and the root's font sizes in px
    pub fn computed_text(&mut self, name: &str, value: &str, em: f64, rem: f64, ex: f64, ch: f64, vw: f64, vh: f64) -> String {
        let cs: Vec<char> = value.chars().collect();
        let key = format!("P {}", name);
        let root = if self.src.contains_key(&key) { self.compiled(&key) + 1 } else { 0 };
        self.computed_chars(&cs, 0, cs.len(), em, rem, ex, ch, vw, vh, root)
    }

    fn computed_chars(&mut self, cs: &Vec<char>, from: usize, to: usize, em: f64, rem: f64, ex: f64, ch: f64, vw: f64, vh: f64, root: usize) -> String {
        let mut out = String::new();
        let mut i = from;
        while i < to {
            let c = cs[i];
            if c == '"' || c == '\'' {
                let mut j = i + 1;
                while j < to && cs[j] != c {
                    if cs[j] == '\\' {
                        j += 1;
                    }
                    j += 1;
                }
                let e = if j < to { j + 1 } else { to };
                while i < e {
                    out.push(cs[i]);
                    i += 1;
                }
                continue;
            }
            if c == '#' {
                out.push(c);
                i += 1;
                while i < to && (cs[i].is_ascii_alphanumeric() || cs[i] == '-' || cs[i] == '_') {
                    out.push(cs[i]);
                    i += 1;
                }
                continue;
            }
            let mut prev_word = false;
            if i > from {
                let p = cs[i - 1];
                prev_word = p.is_ascii_alphanumeric() || p == '_';
                if p == '-' && i > from + 1 {
                    prev_word = cs[i - 2].is_ascii_alphabetic();
                }
            }
            let starts_num = c.is_ascii_digit()
                || (c == '.' && i + 1 < to && cs[i + 1].is_ascii_digit())
                || ((c == '-' || c == '+') && i + 1 < to && (cs[i + 1].is_ascii_digit() || (cs[i + 1] == '.' && i + 2 < to && cs[i + 2].is_ascii_digit())));
            if starts_num && !prev_word {
                let mut rd = CalcP { cs: cs.clone(), i: i, to: to, em: em, rem: rem, ex: ex, ch: ch, vw: vw, vh: vh };
                let num = rd.number();
                let mut j = rd.i;
                let mut unit = String::new();
                while j < to && (cs[j].is_ascii_alphabetic() || cs[j] == '%') {
                    unit.push(cs[j].to_ascii_lowercase());
                    j += 1;
                }
                let f = unit_px(&unit, em, rem, ex, ch, vw, vh);
                if f > 0.0 {
                    out.push_str(&sig6(num * f));
                    out.push_str("px");
                } else {
                    let mut k = i;
                    while k < j {
                        out.push(cs[k]);
                        k += 1;
                    }
                }
                i = j;
                continue;
            }
            if c.is_ascii_alphabetic() || c == '-' || c == '_' {
                let mut j = i;
                let mut word = String::new();
                while j < to && (cs[j].is_ascii_alphanumeric() || cs[j] == '-' || cs[j] == '_') {
                    word.push(cs[j]);
                    j += 1;
                }
                let lower = word.to_ascii_lowercase();
                if j < to && cs[j] == '(' {
                    let close = match_paren(cs, j, to);
                    if lower == "url" || lower == "var" || lower == "env" {
                        let mut k = i;
                        let e = if close < to { close + 1 } else { to };
                        while k < e {
                            out.push(cs[k]);
                            k += 1;
                        }
                        i = e;
                        continue;
                    }
                    if is_math_fn(&lower) && close < to {
                        let mut cp = CalcP { cs: cs.clone(), i: i, to: close + 1, em: em, rem: rem, ex: ex, ch: ch, vw: vw, vh: vh };
                        let v = cp.atom();
                        if v.ok && cp.i == close + 1 && !is_nan(v.n) {
                            out.push_str(&sig6(v.n));
                            if v.len {
                                out.push_str("px");
                            } else if v.ang {
                                out.push_str("deg");
                            }
                            i = close + 1;
                            continue;
                        }
                    }
                    out.push_str(&lower);
                    out.push('(');
                    let inner = self.computed_chars(cs, j + 1, close, em, rem, ex, ch, vw, vh, root);
                    out.push_str(&inner);
                    if close < to {
                        out.push(')');
                    }
                    i = if close < to { close + 1 } else { to };
                    continue;
                }
                if word != lower && root > 0 && self.scope_has(root - 1, &lower) {
                    out.push_str(&lower);
                } else {
                    out.push_str(&word);
                }
                i = j;
                continue;
            }
            out.push(c);
            i += 1;
        }
        out
    }

    /// the value t of the way from a to b when their numbers differ in
    /// units: each number a part; lengths in px, percentages and calc()s of
    /// both mixed into calc(P% + Lpx) (CSS Values 4, 3.3: length-percentage
    /// interpolation). "" when the two are not alike apart from numbers. A
    /// number that leaves the property's range (both ends not negative, the
    /// value then not valid) is 0
    pub fn mix_text(&mut self, name: &str, a: &str, b: &str, t: f64) -> String {
        let pa = mix_parts(a);
        let pb = mix_parts(b);
        if pa.len() != pb.len() || pa.len() == 0 {
            return String::new();
        }
        let mut i = 0;
        while i < pa.len() {
            if pa[i].num != pb[i].num {
                return String::new();
            }
            if !pa[i].num && pa[i].text != pb[i].text {
                return String::new();
            }
            if pa[i].num && pa[i].unit != pb[i].unit && !(mix_len_pct(&pa[i].unit, pa[i].n) && mix_len_pct(&pb[i].unit, pb[i].n)) {
                return String::new();
            }
            i += 1;
        }
        let first = mix_join(&pa, &pb, t, false);
        if first.contains('-') && !self.ok(name, &first) {
            return mix_join(&pa, &pb, t, true);
        }
        first
    }

    /// whether the property has a grammar here
    pub fn known(&mut self, name: &str) -> bool {
        self.load();
        let key = format!("P {}", name);
        self.src.contains_key(&key)
    }

    /// whether `name: value` is a valid declaration (value without
    /// !important)
    pub fn ok(&mut self, name0: &str, value: &str) -> bool {
        let name = name0.to_ascii_lowercase();
        if name.starts_with("--") {
            return true;
        }
        let key = format!("{}:{}", name, value);
        match self.seen.get(&key) {
            Some(r) => return *r,
            None => {}
        }
        let r = self.check(&name, value);
        if self.seenN >= 20000 {
            self.seen = HashMap::new();
            self.seenN = 0;
        }
        self.seen.insert(key, r);
        self.seenN += 1;
        r
    }

    fn check(&mut self, name: &str, value: &str) -> bool {
        self.load();
        if !self.tokenize(value) {
            return false;
        }
        let n = self.toks.len();
        if n == 0 {
            return false;
        }
        // (what is known only when the value is computed)
        let mut i = 0;
        while i < n {
            let k = self.toks[i].kind;
            if k == T_FUNC {
                let t = self.toks[i].text.as_str();
                if t == "var" || t == "env" || t == "attr" || t == "if" || t == "inherit" {
                    if self.toks[i].end == i + 1 {
                        return false;
                    }
                    return true;
                }
                if t.starts_with("--") || t.starts_with("-webkit-") {
                    return true;
                }
            }
            if k == T_IDENT && self.toks[i].text.starts_with("-webkit-") {
                return true;
            }
            i += 1;
        }
        if n == 1 && self.toks[0].kind == T_IDENT && css_wide(self.toks[0].text.as_str()) {
            return true;
        }
        let key = format!("P {}", name);
        if !self.src.contains_key(&key) {
            return name.starts_with("-");
        }
        let root = self.compiled(&key);
        self.propRoot = root;
        self.propName = name.to_string();
        self.memo = HashMap::new();
        self.depth = 0;
        self.rOn = false;
        self.rid = 0;
        let ends = self.m(root, 0, n);
        has_end(&ends, n)
    }

    /// whether the keyword is one of those the grammar under node n names
    /// itself (not through its types): a <custom-ident> there is none of
    /// them (will-change: auto, grid-line: span)
    fn scope_has(&mut self, n: usize, w: &str) -> bool {
        let done = format!("{}", n);
        if !self.kwDone.contains_key(&done) {
            self.kwDone.insert(done, true);
            let mut ws: Vec<String> = Vec::new();
            self.collect_kw(n, &mut ws);
            for x in ws.iter() {
                self.kw.insert(format!("{} {}", n, x), true);
            }
        }
        self.kw.contains_key(&format!("{} {}", n, w))
    }

    fn collect_kw(&self, n: usize, out: &mut Vec<String>) {
        let g = &self.nodes[n];
        if g.kind == G_KW {
            out.push(g.text.clone());
            return;
        }
        if g.kind == G_TYPE || g.kind == G_PROP || g.kind == G_FUNC {
            return;
        }
        for k in g.kids.iter() {
            self.collect_kw(*k, out);
        }
    }

    /// each <custom-ident> under n: the | it is in (scope + 1)
    fn mark_scope(&mut self, n: usize, scope: usize) {
        let kind = self.nodes[n].kind;
        if kind == G_TYPE {
            if self.nodes[n].text == "custom-ident" {
                self.nodes[n].scope = scope;
            }
            return;
        }
        let sc = if kind == G_ONE { n + 1 } else { scope };
        let kids = self.nodes[n].kids.clone();
        for k in kids.iter() {
            self.mark_scope(*k, sc);
        }
    }

    /// whether the property takes a value of the type (CSS.supports of a
    /// grammar's <type>, for @supports and tests)
    pub fn of_type(&mut self, type_name: &str, value: &str) -> bool {
        self.load();
        if !self.tokenize(value) {
            return false;
        }
        let n = self.toks.len();
        if n == 0 {
            return false;
        }
        let g = format!("<{}>", type_name);
        let root = self.compile_text(&g);
        self.memo = HashMap::new();
        self.depth = 0;
        let ends = self.m(root, 0, n);
        has_end(&ends, n)
    }

    // ---- @supports ---------------------------------------------------------

    /// whether an @supports condition holds (CSS.supports of one argument)
    pub fn supports(&mut self, cond: &str) -> bool {
        self.load();
        if !self.tokenize(cond) {
            return false;
        }
        self.sk = Vec::new();
        self.sx = Vec::new();
        self.se = Vec::new();
        self.sa = Vec::new();
        for t in self.toks.iter() {
            self.sk.push(t.kind);
            self.sx.push(t.text.clone());
            self.se.push(t.end);
            self.sa.push(t.at);
        }
        self.scond = cond.to_string();
        let n = self.sk.len();
        self.s_cond(0, n) == 1
    }

    /// 1 holds, 0 does not, -1 not a condition
    fn s_cond(&mut self, a: usize, b: usize) -> i64 {
        if a >= b {
            return -1;
        }
        if self.sk[a] == T_IDENT && self.sx[a] == "not" {
            let (v, nx) = self.s_parens(a + 1, b);
            if v < 0 || nx != b {
                return -1;
            }
            return 1 - v;
        }
        let (v0, nx0) = self.s_parens(a, b);
        if v0 < 0 {
            return -1;
        }
        let mut v = v0;
        let mut i = nx0;
        let mut op = String::new();
        while i < b {
            if self.sk[i] != T_IDENT || (self.sx[i] != "and" && self.sx[i] != "or") {
                return -1;
            }
            let o = self.sx[i].clone();
            if !op.is_empty() && op != o {
                return -1;
            }
            op = o;
            let (w, nx) = self.s_parens(i + 1, b);
            if w < 0 {
                return -1;
            }
            if op == "and" {
                v = if v == 1 && w == 1 { 1 } else { 0 };
            } else {
                v = if v == 1 || w == 1 { 1 } else { 0 };
            }
            i = nx;
        }
        v
    }

    /// ( condition ), ( declaration ), selector() and the like at a: its
    /// value and what follows it
    fn s_parens(&mut self, a: usize, b: usize) -> (i64, usize) {
        if a >= b {
            return (-1, b);
        }
        let k = self.sk[a];
        let end = self.se[a];
        if k == T_FUNC {
            let f = self.sx[a].clone();
            let mut ok = (f == "selector" || f == "font-tech" || f == "font-format") && end > a + 1;
            // at-rule(@name): the @-rules read here
            if f == "at-rule" {
                ok = end == a + 3 && self.sk[a + 1] == T_DELIM && self.sx[a + 1] == "@" && self.sk[a + 2] == T_IDENT && at_rule_known(self.sx[a + 2].as_str());
            }
            return (if ok { 1 } else { 0 }, end + 1);
        }
        if k != T_BLOCK {
            return (-1, b);
        }
        // a declaration
        if end > a + 2 && self.sk[a + 1] == T_IDENT && self.sk[a + 2] == T_DELIM && self.sx[a + 2] == ":" {
            let name = self.scond[self.sa[a + 1]..self.sa[a + 2]].trim().to_string();
            let vend = self.sa[end];
            let vst = self.sa[a + 2] + 1;
            let mut value = if vend > vst { self.scond[vst..vend].trim().to_string() } else { String::new() };
            let low = value.to_ascii_lowercase();
            if low.ends_with("!important") {
                value = value[0..value.len() - 10].trim().to_string();
            }
            if value.is_empty() {
                return (0, end + 1);
            }
            let lname = name.to_ascii_lowercase();
            if lname.starts_with("--") {
                return (1, end + 1);
            }
            if lname.starts_with("-") && lname != "-webkit-backdrop-filter" && !self.known(&lname) {
                return (0, end + 1);
            }
            let ok = self.ok(&lname, &value);
            return (if ok { 1 } else { 0 }, end + 1);
        }
        let v = self.s_cond(a + 1, end);
        // (anything else in parentheses: false)
        (if v < 0 { 0 } else { v }, end + 1)
    }

    // ---- value tokens ------------------------------------------------------

    fn tokenize(&mut self, s: &str) -> bool {
        self.toks = Vec::new();
        let b = s.as_bytes().to_vec();
        let n = b.len();
        let mut open: Vec<usize> = Vec::new();
        let mut i = 0;
        while i < n {
            let c = b[i];
            if is_ws(c) {
                i += 1;
                continue;
            }
            if c == 47 && i + 1 < n && b[i + 1] == 42 {
                let mut j = i + 2;
                while j + 1 < n && !(b[j] == 42 && b[j + 1] == 47) {
                    j += 1;
                }
                i = j + 2;
                continue;
            }
            self.tokAt = i;
            if c == 34 || c == 39 {
                let mut j = i + 1;
                while j < n && b[j] != c {
                    if b[j] == 92 {
                        j += 1;
                    } else if b[j] == 10 || b[j] == 13 || b[j] == 12 {
                        return false;
                    }
                    j += 1;
                }
                let e = if j < n { j } else { n };
                self.push_tok(T_STR, &s[i + 1..e], 0.0, false);
                i = j + 1;
                continue;
            }
            // a number, a percentage, a dimension
            let mut numStart = false;
            if is_digit(c) {
                numStart = true;
            } else if c == 46 && i + 1 < n && is_digit(b[i + 1]) {
                numStart = true;
            } else if (c == 43 || c == 45) && i + 1 < n && (is_digit(b[i + 1]) || (b[i + 1] == 46 && i + 2 < n && is_digit(b[i + 2]))) {
                numStart = true;
            }
            if numStart {
                let st = i;
                let mut j = i;
                if c == 43 || c == 45 {
                    j += 1;
                }
                let mut int = true;
                while j < n && is_digit(b[j]) {
                    j += 1;
                }
                if j + 1 < n && b[j] == 46 && is_digit(b[j + 1]) {
                    int = false;
                    j += 1;
                    while j < n && is_digit(b[j]) {
                        j += 1;
                    }
                }
                if j < n && (b[j] == 101 || b[j] == 69) {
                    let mut k = j + 1;
                    if k < n && (b[k] == 43 || b[k] == 45) {
                        k += 1;
                    }
                    if k < n && is_digit(b[k]) {
                        int = false;
                        j = k;
                        while j < n && is_digit(b[j]) {
                            j += 1;
                        }
                    }
                }
                let v: f64 = s[st..j].parse::<f64>().unwrap_or(0.0);
                if j < n && b[j] == 37 {
                    self.push_tok(T_PCT, "%", v, int);
                    i = j + 1;
                    continue;
                }
                if j < n && (is_name_byte(b[j]) && !is_digit(b[j]) || b[j] == 92) && !(b[j] == 45 && !(j + 1 < n && (is_name_byte(b[j + 1]) && !is_digit(b[j + 1])))) {
                    let us = j;
                    while j < n && (is_name_byte(b[j]) || b[j] == 92) {
                        if b[j] == 92 {
                            j += 1;
                        }
                        j += 1;
                    }
                    let e = if j < n { j } else { n };
                    let unit = s[us..e].to_ascii_lowercase();
                    self.push_tok(T_DIM, &unit, v, int);
                    i = j;
                    continue;
                }
                self.push_tok(T_NUM, "", v, int);
                i = j;
                continue;
            }
            // an identifier or a function
            let mut idStart = false;
            if (c >= 97 && c <= 122) || (c >= 65 && c <= 90) || c == 95 || c >= 128 || c == 92 {
                idStart = true;
            } else if c == 45 && i + 1 < n && ((is_name_byte(b[i + 1]) && !is_digit(b[i + 1])) || b[i + 1] == 92) {
                idStart = true;
            }
            if idStart {
                let st = i;
                let mut j = i;
                while j < n && (is_name_byte(b[j]) || b[j] == 92) {
                    if b[j] == 92 {
                        j += 1;
                    }
                    j += 1;
                }
                let e = if j < n { j } else { n };
                let raw = &s[st..e];
                let low = if raw.starts_with("--") { raw.to_string() } else { raw.to_ascii_lowercase() };
                if j < n && b[j] == 40 {
                    // url( with an unquoted address: one token
                    if low == "url" {
                        let mut k = j + 1;
                        while k < n && is_ws(b[k]) {
                            k += 1;
                        }
                        if k >= n || (b[k] != 34 && b[k] != 39) {
                            while k < n && b[k] != 41 {
                                if b[k] == 92 {
                                    k += 1;
                                }
                                k += 1;
                            }
                            self.push_tok(T_URL, "url", 0.0, false);
                            i = k + 1;
                            continue;
                        }
                    }
                    open.push(self.toks.len());
                    self.push_tok(T_FUNC, &low, 0.0, false);
                    i = j + 1;
                    continue;
                }
                self.push_tok(T_IDENT, &low, 0.0, false);
                i = j;
                continue;
            }
            if c == 35 && i + 1 < n && (is_name_byte(b[i + 1]) || b[i + 1] == 92) {
                let mut j = i + 1;
                while j < n && (is_name_byte(b[j]) || b[j] == 92) {
                    if b[j] == 92 {
                        j += 1;
                    }
                    j += 1;
                }
                let e = if j < n { j } else { n };
                self.push_tok(T_HASH, &s[i + 1..e], 0.0, false);
                i = j;
                continue;
            }
            // (a [ ] block's brackets are delimiters: the grammars name them
            // so, '[' <custom-ident>* ']')
            if c == 40 {
                open.push(self.toks.len());
                self.push_tok(T_BLOCK, "", 0.0, false);
                i += 1;
                continue;
            }
            if c == 41 {
                if open.is_empty() {
                    return false;
                }
                let o = open[open.len() - 1];
                let nl = open.len() - 1;
                open.truncate(nl);
                let at = self.toks.len();
                self.toks[o].end = at;
                self.push_tok(T_CLOSE, "", 0.0, false);
                i += 1;
                continue;
            }
            if c == 123 || c == 125 || c == 59 {
                return false;
            }
            if c == 44 {
                self.push_tok(T_COMMA, ",", 0.0, false);
                i += 1;
                continue;
            }
            // (a character of its own, whole if not ASCII)
            let mut j = i + 1;
            while j < n && b[j] >= 128 && b[j] < 192 {
                j += 1;
            }
            self.push_tok(T_DELIM, &s[i..j], 0.0, false);
            i = j;
        }
        // (what is open closes at the end)
        self.tokAt = n;
        while !open.is_empty() {
            let o = open[open.len() - 1];
            let nl = open.len() - 1;
                open.truncate(nl);
            let at = self.toks.len();
            self.toks[o].end = at;
            self.push_tok(T_CLOSE, "", 0.0, false);
        }
        true
    }

    fn push_tok(&mut self, kind: i64, text: &str, num: f64, int: bool) {
        self.toks.push(VTok { kind: kind, text: text.to_string(), num: num, int: int, end: 0, at: self.tokAt });
    }

    // ---- grammars ----------------------------------------------------------

    fn compiled(&mut self, key: &str) -> usize {
        match self.roots.get(key) {
            Some(r) => return *r,
            None => {}
        }
        let text = match self.src.get(key) {
            Some(t) => t.clone(),
            None => String::new(),
        };
        // (a root of its own first: a grammar that names itself, inside a
        // function, finds it)
        let root = self.new_node(G_SEQ, "");
        self.roots.insert(key.to_string(), root);
        let inner = self.compile_text(&text);
        self.nodes[root].kids.push(inner);
        self.mark_scope(inner, 0);
        root
    }

    fn compile_text(&mut self, text: &str) -> usize {
        let sb = self.gb.clone();
        let ss = self.gs.clone();
        let si = self.gi;
        self.gb = text.as_bytes().to_vec();
        self.gs = text.to_string();
        self.gi = 0;
        let r = self.g_one();
        self.gb = sb;
        self.gs = ss;
        self.gi = si;
        r
    }

    fn new_node(&mut self, kind: i64, text: &str) -> usize {
        self.nodes.push(GNode { kind: kind, text: text.to_string(), kids: Vec::new(), min: 1, max: 1, comma: false, req: false, ranged: false, lo: 0.0, hi: 0.0, scope: 0 });
        self.nodes.len() - 1
    }

    fn g_skip(&mut self) {
        while self.gi < self.gb.len() && is_ws(self.gb[self.gi]) {
            self.gi += 1;
        }
    }

    /// the combinator at gi (|, ||, &&), 0 none
    fn g_comb(&mut self) -> i64 {
        self.g_skip();
        let n = self.gb.len();
        let i = self.gi;
        if i < n && self.gb[i] == 124 {
            if i + 1 < n && self.gb[i + 1] == 124 {
                return G_ANY;
            }
            return G_ONE;
        }
        if i + 1 < n && self.gb[i] == 38 && self.gb[i + 1] == 38 {
            return G_ALL;
        }
        0
    }

    fn g_one(&mut self) -> usize {
        let first = self.g_any();
        let mut kids: Vec<usize> = Vec::new();
        kids.push(first);
        while self.g_comb() == G_ONE {
            self.gi += 1;
            let k = self.g_any();
            kids.push(k);
        }
        if kids.len() == 1 {
            return first;
        }
        let r = self.new_node(G_ONE, "");
        self.nodes[r].kids = kids;
        r
    }

    fn g_any(&mut self) -> usize {
        let first = self.g_all();
        let mut kids: Vec<usize> = Vec::new();
        kids.push(first);
        while self.g_comb() == G_ANY {
            self.gi += 2;
            let k = self.g_all();
            kids.push(k);
        }
        if kids.len() == 1 {
            return first;
        }
        let r = self.new_node(G_ANY, "");
        self.nodes[r].kids = kids;
        r
    }

    fn g_all(&mut self) -> usize {
        let first = self.g_seq();
        let mut kids: Vec<usize> = Vec::new();
        kids.push(first);
        while self.g_comb() == G_ALL {
            self.gi += 2;
            let k = self.g_seq();
            kids.push(k);
        }
        if kids.len() == 1 {
            return first;
        }
        let r = self.new_node(G_ALL, "");
        self.nodes[r].kids = kids;
        r
    }

    fn g_seq(&mut self) -> usize {
        let mut kids: Vec<usize> = Vec::new();
        loop {
            self.g_skip();
            if self.gi >= self.gb.len() {
                break;
            }
            let c = self.gb[self.gi];
            if c == 93 || c == 41 || c == 124 || (c == 38 && self.gi + 1 < self.gb.len() && self.gb[self.gi + 1] == 38) {
                break;
            }
            let t = self.g_term();
            kids.push(t);
        }
        if kids.len() == 1 {
            return kids[0];
        }
        if kids.is_empty() {
            return self.new_node(G_EMPTY, "");
        }
        let r = self.new_node(G_SEQ, "");
        self.nodes[r].kids = kids;
        r
    }

    fn g_term(&mut self) -> usize {
        let mut a = self.g_atom();
        // the multipliers after it (a second one applies to the first's
        // result: `<x>#?`)
        loop {
            if self.gi >= self.gb.len() {
                break;
            }
            let c = self.gb[self.gi];
            let mut min: i64 = -1;
            let mut max: i64 = -1;
            let mut comma = false;
            let mut req = false;
            if c == 63 {
                min = 0;
                max = 1;
                self.gi += 1;
            } else if c == 42 {
                min = 0;
                max = MANY;
                self.gi += 1;
            } else if c == 43 {
                min = 1;
                max = MANY;
                self.gi += 1;
            } else if c == 35 {
                min = 1;
                max = MANY;
                comma = true;
                self.gi += 1;
                if self.gi < self.gb.len() && self.gb[self.gi] == 123 {
                    let (a1, b1) = self.g_range();
                    min = a1;
                    max = b1;
                }
            } else if c == 123 {
                let (a1, b1) = self.g_range();
                min = a1;
                max = b1;
            } else if c == 33 {
                req = true;
                self.gi += 1;
            } else {
                break;
            }
            if req {
                self.nodes[a].req = true;
                continue;
            }
            let n = &self.nodes[a];
            if n.min != 1 || n.max != 1 || n.comma {
                let w = self.new_node(G_SEQ, "");
                self.nodes[w].kids.push(a);
                a = w;
            }
            self.nodes[a].min = min;
            self.nodes[a].max = max;
            self.nodes[a].comma = comma;
        }
        a
    }

    /// {A}, {A,}, {A,B} at gi
    fn g_range(&mut self) -> (i64, i64) {
        let st = self.gi + 1;
        let mut j = st;
        while j < self.gb.len() && self.gb[j] != 125 {
            j += 1;
        }
        let inner = self.gs[st..j].to_string();
        self.gi = j + 1;
        match inner.find(',') {
            Some(c) => {
                let a: i64 = inner[0..c].trim().parse::<i64>().unwrap_or(0);
                let bs = inner[c + 1..].trim().to_string();
                let b: i64 = if bs.is_empty() { MANY } else { bs.parse::<i64>().unwrap_or(MANY) };
                (a, b)
            }
            None => {
                let a: i64 = inner.trim().parse::<i64>().unwrap_or(1);
                (a, a)
            }
        }
    }

    fn g_atom(&mut self) -> usize {
        self.g_skip();
        let n = self.gb.len();
        if self.gi >= n {
            return self.new_node(G_EMPTY, "");
        }
        let c = self.gb[self.gi];
        if c == 91 {
            self.gi += 1;
            let r = self.g_one();
            self.g_skip();
            if self.gi < n && self.gb[self.gi] == 93 {
                self.gi += 1;
            }
            // (a group of its own, for its multipliers)
            let w = self.new_node(G_SEQ, "");
            self.nodes[w].kids.push(r);
            return w;
        }
        if c == 60 {
            let st = self.gi + 1;
            let mut j = st;
            while j < n && self.gb[j] != 62 {
                j += 1;
            }
            let inner = self.gs[st..j].trim().to_string();
            self.gi = j + 1;
            if inner.starts_with("'") {
                let p = inner.replace("'", "");
                return self.new_node(G_PROP, p.trim());
            }
            match inner.find('[') {
                Some(k) => {
                    let name = inner[0..k].trim().to_string();
                    let r = self.new_node(G_TYPE, &name);
                    let rs = inner[k + 1..].replace("]", "");
                    match rs.find(',') {
                        Some(cm) => {
                            self.nodes[r].ranged = true;
                            self.nodes[r].lo = CssValid::g_bound(rs[0..cm].trim(), -1.0e300);
                            self.nodes[r].hi = CssValid::g_bound(rs[cm + 1..].trim(), 1.0e300);
                        }
                        None => {}
                    }
                    return r;
                }
                None => return self.new_node(G_TYPE, &inner),
            }
        }
        if c == 39 {
            let st = self.gi + 1;
            let mut j = st;
            while j < n && self.gb[j] != 39 {
                j += 1;
            }
            let lit = self.gs[st..j].to_string();
            self.gi = j + 1;
            if lit == "(" {
                return self.g_block();
            }
            return self.new_node(G_LIT, &lit);
        }
        if c == 40 {
            return self.g_block();
        }
        if is_name_byte(c) {
            let st = self.gi;
            let mut j = st;
            while j < n && is_name_byte(self.gb[j]) {
                j += 1;
            }
            let word = self.gs[st..j].to_ascii_lowercase();
            self.gi = j;
            if j < n && self.gb[j] == 40 {
                self.gi = j + 1;
                let f = self.new_node(G_FUNC, &word);
                let inner = self.g_one();
                self.g_skip();
                if self.gi < n && self.gb[self.gi] == 41 {
                    self.gi += 1;
                }
                self.nodes[f].kids.push(inner);
                return f;
            }
            return self.new_node(G_KW, &word);
        }
        // a literal character: , / : ; = and the like
        let mut j = self.gi + 1;
        while j < n && self.gb[j] >= 128 && self.gb[j] < 192 {
            j += 1;
        }
        let lit = self.gs[self.gi..j].to_string();
        self.gi = j;
        self.new_node(G_LIT, &lit)
    }

    /// a ( ... ) block at gi (after its '(' when quoted)
    fn g_block(&mut self) -> usize {
        let n = self.gb.len();
        if self.gi < n && self.gb[self.gi] == 40 {
            self.gi += 1;
        }
        let f = self.new_node(G_BLOCK, "");
        let inner = self.g_one();
        self.g_skip();
        if self.gi < n && self.gb[self.gi] == 41 {
            self.gi += 1;
        } else if self.gi + 2 < n && self.gb[self.gi] == 39 && self.gb[self.gi + 1] == 41 {
            self.gi += 3;
        }
        self.nodes[f].kids.push(inner);
        f
    }

    fn g_bound(s: &str, inf: f64) -> f64 {
        if s.contains('\u{221e}') || s.contains("inf") {
            return inf;
        }
        let t = s.replace("px", "").replace("deg", "").replace("s", "");
        t.trim().parse::<f64>().unwrap_or(inf)
    }

    // ---- matching ----------------------------------------------------------

    /// the token positions node n can end at from p (before hi)
    fn m(&mut self, n: usize, p: usize, hi: usize) -> Vec<usize> {
        let key: i64 = (n as i64) * 100000 + (p as i64) + (self.rid as i64) * 1099511627776;
        match self.memo.get(&key) {
            Some(v) => return v.clone(),
            None => {}
        }
        self.depth += 1;
        let r: Vec<usize> = if self.depth > 200 { Vec::new() } else { self.m_rep(n, p, hi) };
        self.depth -= 1;
        self.memo.insert(key, r.clone());
        r
    }

    fn m_rep(&mut self, n: usize, p: usize, hi: usize) -> Vec<usize> {
        let min = self.nodes[n].min;
        let max = self.nodes[n].max;
        let comma = self.nodes[n].comma;
        let req = self.nodes[n].req;
        if min == 1 && max == 1 && !comma {
            let r = self.base(n, p, hi);
            if req {
                let mut out: Vec<usize> = Vec::new();
                for e in r.iter() {
                    if *e != p {
                        out.push(*e);
                    }
                }
                return out;
            }
            return r;
        }
        let mut out: Vec<usize> = Vec::new();
        if min == 0 {
            out.push(p);
        }
        let mut front: Vec<usize> = Vec::new();
        front.push(p);
        let mut seen: Vec<usize> = Vec::new();
        let mut count: i64 = 0;
        while !front.is_empty() && count < max {
            count += 1;
            let mut next: Vec<usize> = Vec::new();
            for q0 in front.iter() {
                let mut q = *q0;
                if comma && count > 1 {
                    if q < hi && self.toks[q].kind == T_COMMA {
                        q += 1;
                    } else {
                        continue;
                    }
                }
                let ends = self.base(n, q, hi);
                for e in ends.iter() {
                    if *e == q {
                        // (it can be empty: the rest of the repeats too)
                        if count <= min && *e == *q0 {
                            add_end(&mut out, *e);
                        }
                        continue;
                    }
                    add_end(&mut next, *e);
                }
            }
            if count >= min {
                for e in next.iter() {
                    add_end(&mut out, *e);
                }
            }
            let mut fresh: Vec<usize> = Vec::new();
            for e in next.iter() {
                if !has_end(&seen, *e) {
                    seen.push(*e);
                    fresh.push(*e);
                }
            }
            front = fresh;
        }
        out
    }

    fn base(&mut self, n: usize, p: usize, hi: usize) -> Vec<usize> {
        let kind = self.nodes[n].kind;
        let mut out: Vec<usize> = Vec::new();
        if kind == G_EMPTY {
            out.push(p);
            return out;
        }
        if kind == G_SEQ {
            let kids = self.nodes[n].kids.clone();
            return self.seq(&kids, 0, p, hi, false);
        }
        if kind == G_ONE {
            let kids = self.nodes[n].kids.clone();
            for k in kids.iter() {
                let ends = self.m(*k, p, hi);
                for e in ends.iter() {
                    add_end(&mut out, *e);
                }
            }
            return out;
        }
        if kind == G_ALL || kind == G_ANY {
            let kids = self.nodes[n].kids.clone();
            self.perm(&kids, 0, p, hi, kind == G_ALL, &mut out);
            return out;
        }
        if kind == G_PROP {
            let key = format!("P {}", self.nodes[n].text);
            if !self.src.contains_key(&key) {
                if p < hi {
                    out.push(p + 1);
                }
                return out;
            }
            let r = self.compiled(&key);
            return self.m(r, p, hi);
        }
        if kind == G_TYPE {
            return self.m_type(n, p, hi);
        }
        if p >= hi {
            return out;
        }
        let tk = self.toks[p].kind;
        if kind == G_KW {
            if tk == T_IDENT && self.toks[p].text == self.nodes[n].text {
                out.push(p + 1);
            }
            return out;
        }
        if kind == G_LIT {
            let lit = self.nodes[n].text.as_str();
            if lit == "," {
                if tk == T_COMMA {
                    out.push(p + 1);
                }
            } else if tk == T_DELIM && self.toks[p].text == lit {
                out.push(p + 1);
            }
            return out;
        }
        if kind == G_FUNC || kind == G_BLOCK {
            let ok = if kind == G_FUNC { tk == T_FUNC && self.toks[p].text == self.nodes[n].text } else { tk == T_BLOCK };
            if !ok {
                return out;
            }
            let end = self.toks[p].end;
            // (a relative colour: its channels' names stand for numbers)
            if kind == G_FUNC && end > p + 1 && self.toks[p + 1].kind == T_IDENT && self.toks[p + 1].text == "from" && color_fn(self.nodes[n].text.as_str()) {
                out.push(end + 1);
                return out;
            }
            let inner = self.nodes[n].kids[0];
            let ends = self.m(inner, p + 1, end);
            if has_end(&ends, end) {
                out.push(end + 1);
            }
            return out;
        }
        out
    }

    /// kids[i..] in order from p (started: something before in the
    /// sequence). A comma is there only between two parts that are: one
    /// next to a part left out goes with it.
    fn seq(&mut self, kids: &Vec<usize>, i: usize, p: usize, hi: usize, started: bool) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        if i == kids.len() {
            out.push(p);
            return out;
        }
        let k = kids[i];
        let isComma = self.nodes[k].kind == G_LIT && self.nodes[k].text == "," && self.nodes[k].min == 1 && self.nodes[k].max == 1;
        if !isComma {
            let ends = self.m(k, p, hi);
            for e in ends.iter() {
                let r = self.seq(kids, i + 1, *e, hi, started || *e > p);
                for x in r.iter() {
                    add_end(&mut out, *x);
                }
            }
            return out;
        }
        if i + 1 == kids.len() {
            // (last in a group: `[ <x> , ]*`)
            if started && p < hi && self.toks[p].kind == T_COMMA {
                out.push(p + 1);
            }
            if !started {
                out.push(p);
            }
            return out;
        }
        let nx = kids[i + 1];
        if started && p < hi && self.toks[p].kind == T_COMMA {
            let ends = self.m(nx, p + 1, hi);
            for e in ends.iter() {
                if *e == p + 1 {
                    continue;
                }
                let r = self.seq(kids, i + 2, *e, hi, true);
                for x in r.iter() {
                    add_end(&mut out, *x);
                }
            }
        }
        let ends = self.m(nx, p, hi);
        for e in ends.iter() {
            if !started || *e == p {
                let r = self.seq(kids, i + 2, *e, hi, started || *e > p);
                for x in r.iter() {
                    add_end(&mut out, *x);
                }
            }
        }
        out
    }

    /// && (all) and || (any): the kids in any order, each once
    fn perm(&mut self, kids: &Vec<usize>, mask: usize, p: usize, hi: usize, all: bool, out: &mut Vec<usize>) {
        let full = (1usize << kids.len()) - 1;
        if mask != 0 && (!all || mask == full) {
            add_end(out, p);
        }
        if mask == full {
            return;
        }
        let mut i = 0;
        while i < kids.len() {
            if mask & (1usize << i) == 0 {
                let ends = self.m(kids[i], p, hi);
                for e in ends.iter() {
                    self.perm(kids, mask | (1usize << i), *e, hi, all, out);
                }
            }
            i += 1;
        }
        // (&&: the ones that can be empty may be left out)
    }

    fn m_type(&mut self, n: usize, p: usize, hi: usize) -> Vec<usize> {
        let name = self.nodes[n].text.clone();
        let mut out: Vec<usize> = Vec::new();
        let nc = self.num_class(&name);
        if nc != C_BAD {
            if p >= hi {
                return out;
            }
            if self.num_ok(nc, &name, p, n) {
                out.push(p + 1);
            } else if self.toks[p].kind == T_FUNC && math_fn(self.toks[p].text.as_str()) {
                let t = self.calc_fn(p);
                if t == C_ANY || t == nc || (nc == C_NUM && t == C_NUM) || (nc == C_LEN && t == C_LENPCT) || (nc == C_PCT && t == C_LENPCT) {
                    out.push(self.toks[p].end + 1);
                }
            }
            return out;
        }
        if name == "string" {
            if p < hi && self.toks[p].kind == T_STR {
                out.push(p + 1);
            }
            return out;
        }
        if name == "ident" || name == "custom-ident" || name == "dashed-ident" || name == "custom-property-name" || name == "ident-token" {
            if p < hi && self.toks[p].kind == T_IDENT {
                let t = self.toks[p].text.as_str();
                let ok = if name == "custom-ident" {
                    let sc = self.nodes[n].scope;
                    let pr = self.propRoot;
                    let tt = t.to_string();
                    let wc = (self.propName == "will-change" && (tt == "will-change" || tt == "none" || tt == "all"))
                        || ((self.propName == "container-name" || self.propName == "container") && (tt == "and" || tt == "or" || tt == "not"));
                    !wc && !css_wide(&tt) && tt != "default" && !(sc > 0 && self.scope_has(sc - 1, &tt)) && !self.scope_has(pr, &tt)
                } else if name == "dashed-ident" || name == "custom-property-name" {
                    t.starts_with("--")
                } else {
                    true
                };
                if ok {
                    out.push(p + 1);
                }
            }
            return out;
        }
        if name == "hex-color" {
            if p < hi && self.toks[p].kind == T_HASH {
                let h = self.toks[p].text.as_bytes().to_vec();
                let l = h.len();
                let mut ok = l == 3 || l == 4 || l == 6 || l == 8;
                let mut i = 0;
                while ok && i < l {
                    let c = h[i];
                    if !(is_digit(c) || (c >= 97 && c <= 102) || (c >= 65 && c <= 70)) {
                        ok = false;
                    }
                    i += 1;
                }
                if ok {
                    out.push(p + 1);
                }
            }
            return out;
        }
        if name == "opentype-tag" {
            if p < hi && self.toks[p].kind == T_STR {
                let b = self.toks[p].text.as_bytes().to_vec();
                let mut ok = b.len() == 4;
                for c in b.iter() {
                    if *c < 32 || *c > 126 {
                        ok = false;
                    }
                }
                if ok {
                    out.push(p + 1);
                }
            }
            return out;
        }
        if name == "hash-token" {
            if p < hi && self.toks[p].kind == T_HASH {
                out.push(p + 1);
            }
            return out;
        }
        if name == "url" || name == "url()" || name == "src()" {
            if p < hi {
                let k = self.toks[p].kind;
                if k == T_URL {
                    out.push(p + 1);
                } else if k == T_FUNC && (self.toks[p].text == "url" || self.toks[p].text == "src") {
                    let end = self.toks[p].end;
                    if end == p + 2 && self.toks[p + 1].kind == T_STR {
                        out.push(end + 1);
                    } else if end > p + 2 && self.toks[p + 1].kind == T_STR {
                        // (url modifiers after the string)
                        out.push(end + 1);
                    }
                }
            }
            return out;
        }
        if name == "declaration-value" || name == "any-value" || name == "declaration-list" || name == "media-query-list" || name == "selector-list" || name == "complex-selector-list" || name == "compound-selector-list" || name == "relative-selector-list" || name == "forgiving-selector-list" || name == "urange" || name == "unicode-range-token" {
            let mut e = p + 1;
            while e <= hi {
                out.push(e);
                e += 1;
            }
            return out;
        }
        if name == "number-token" || name == "percentage-token" || name == "dimension-token" || name == "string-token" || name == "delim-token" || name == "function-token" {
            if p < hi {
                let k = self.toks[p].kind;
                let want = if name == "number-token" { T_NUM } else if name == "percentage-token" { T_PCT } else if name == "dimension-token" { T_DIM } else if name == "string-token" { T_STR } else if name == "delim-token" { T_DELIM } else { T_FUNC };
                if k == want {
                    out.push(if k == T_FUNC { self.toks[p].end + 1 } else { p + 1 });
                }
            }
            return out;
        }
        // a grammar: the type's, or the function's
        let key = if name.ends_with("()") { format!("F {}", name) } else { format!("T {}", name) };
        if self.src.contains_key(&key) {
            let r = self.compiled(&key);
            if !self.nodes[n].ranged {
                return self.m(r, p, hi);
            }
            // (the type's range for the numbers in it)
            let (o1, o2, o3, o4) = (self.rOn, self.rlo, self.rhi, self.rid);
            self.rOn = true;
            self.rlo = self.nodes[n].lo;
            self.rhi = self.nodes[n].hi;
            self.rid = self.range_id(self.rlo, self.rhi);
            let out2 = self.m(r, p, hi);
            self.rOn = o1;
            self.rlo = o2;
            self.rhi = o3;
            self.rid = o4;
            return out2;
        }
        // (one the specs give as prose: a token)
        if p < hi {
            let k = self.toks[p].kind;
            out.push(if k == T_FUNC || k == T_BLOCK || k == T_BRACKET { self.toks[p].end + 1 } else { p + 1 });
        }
        out
    }

    /// the numeric class of a type name, C_BAD for another type
    fn num_class(&self, name: &str) -> i64 {
        if name == "length" {
            return C_LEN;
        }
        if name == "number" || name == "integer" || name == "zero" || name == "signed-integer" || name == "signless-integer" {
            return C_NUM;
        }
        if name == "percentage" {
            return C_PCT;
        }
        if name == "angle" {
            return C_ANG;
        }
        if name == "time" {
            return C_TIME;
        }
        if name == "frequency" {
            return C_FREQ;
        }
        if name == "resolution" {
            return C_RES;
        }
        if name == "flex" {
            return C_FLEX;
        }
        C_BAD
    }

    fn num_ok(&self, nc: i64, name: &str, p: usize, n: usize) -> bool {
        let t = &self.toks[p];
        let v = t.num;
        let ok = if nc == C_NUM {
            t.kind == T_NUM && (name != "integer" || t.int) && (name != "zero" || v == 0.0)
        } else if nc == C_PCT {
            t.kind == T_PCT
        } else if nc == C_LEN {
            (t.kind == T_DIM && unit_class(t.text.as_str()) == C_LEN) || (t.kind == T_NUM && v == 0.0)
        } else {
            t.kind == T_DIM && unit_class(t.text.as_str()) == nc
        };
        if !ok {
            return false;
        }
        let g = &self.nodes[n];
        if g.ranged && (v < g.lo || v > g.hi) {
            return false;
        }
        if !g.ranged && self.rOn && (v < self.rlo || v > self.rhi) {
            return false;
        }
        true
    }

    fn range_id(&mut self, lo: f64, hi: f64) -> usize {
        let mut i = 0;
        while i + 1 < self.ranges.len() {
            if self.ranges[i] == lo && self.ranges[i + 1] == hi {
                return i / 2 + 1;
            }
            i += 2;
        }
        self.ranges.push(lo);
        self.ranges.push(hi);
        self.ranges.len() / 2
    }

    // ---- math functions ----------------------------------------------------

    /// what the math function at p gives
    fn calc_fn(&self, p: usize) -> i64 {
        let name = self.toks[p].text.clone();
        let end = self.toks[p].end;
        let args = self.split_args(p + 1, end);
        let na = args.len() / 2;
        if name == "calc" || name == "-webkit-calc" {
            if na != 1 {
                return C_BAD;
            }
            return self.calc_sum(args[0], args[1]);
        }
        if name == "sibling-index" || name == "sibling-count" {
            return if end == p + 1 { C_NUM } else { C_BAD };
        }
        if name == "calc-size" || name == "anchor" || name == "anchor-size" || name == "random" || name == "progress" || name == "container-progress" || name == "media-progress" {
            return if na >= 1 { C_ANY } else { C_BAD };
        }
        if na == 0 {
            return C_BAD;
        }
        let mut ts: Vec<i64> = Vec::new();
        let mut i = 0;
        while i < na {
            let a = args[2 * i];
            let b = args[2 * i + 1];
            // (clamp's none, round's strategy)
            if b == a + 1 && self.toks[a].kind == T_IDENT {
                let w = self.toks[a].text.as_str();
                if name == "clamp" && w == "none" && (i == 0 || i == 2) {
                    ts.push(-1);
                    i += 1;
                    continue;
                }
                if name == "round" && i == 0 && (w == "nearest" || w == "up" || w == "down" || w == "to-zero") {
                    ts.push(-2);
                    i += 1;
                    continue;
                }
            }
            ts.push(self.calc_sum(a, b));
            i += 1;
        }
        let mut vals: Vec<i64> = Vec::new();
        for t in ts.iter() {
            if *t == C_BAD {
                return C_BAD;
            }
            if *t >= 0 {
                vals.push(*t);
            }
        }
        if name == "round" && ts[0] == -2 && vals.is_empty() {
            return C_BAD;
        }
        if vals.is_empty() {
            return C_BAD;
        }
        let mut same = vals[0];
        let mut j = 1;
        while j < vals.len() {
            same = add_types(same, vals[j]);
            j += 1;
        }
        if name == "min" || name == "max" || name == "hypot" || name == "abs" {
            return same;
        }
        if name == "clamp" {
            return if ts.len() == 3 { same } else { C_BAD };
        }
        if name == "round" {
            return if vals.len() <= 2 { same } else { C_BAD };
        }
        if name == "mod" || name == "rem" {
            return if vals.len() == 2 { same } else { C_BAD };
        }
        if name == "sign" {
            return if vals.len() == 1 && same != C_BAD { C_NUM } else { C_BAD };
        }
        if name == "sin" || name == "cos" || name == "tan" {
            return if vals.len() == 1 && (same == C_NUM || same == C_ANG || same == C_ANY) { C_NUM } else { C_BAD };
        }
        if name == "asin" || name == "acos" || name == "atan" {
            return if vals.len() == 1 && (same == C_NUM || same == C_ANY) { C_ANG } else { C_BAD };
        }
        if name == "atan2" {
            return if vals.len() == 2 && same != C_BAD { C_ANG } else { C_BAD };
        }
        if name == "pow" {
            return if vals.len() == 2 && (same == C_NUM || same == C_ANY) { C_NUM } else { C_BAD };
        }
        if name == "sqrt" || name == "exp" {
            return if vals.len() == 1 && (same == C_NUM || same == C_ANY) { C_NUM } else { C_BAD };
        }
        if name == "log" {
            return if vals.len() <= 2 && (same == C_NUM || same == C_ANY) { C_NUM } else { C_BAD };
        }
        C_BAD
    }

    /// [a, b) pairs of the comma-separated arguments in [p, end)
    fn split_args(&self, p: usize, end: usize) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        if p >= end {
            return out;
        }
        let mut st = p;
        let mut i = p;
        while i < end {
            let k = self.toks[i].kind;
            if k == T_COMMA {
                out.push(st);
                out.push(i);
                st = i + 1;
                i += 1;
                continue;
            }
            if k == T_FUNC || k == T_BLOCK || k == T_BRACKET {
                i = self.toks[i].end + 1;
                continue;
            }
            i += 1;
        }
        out.push(st);
        out.push(end);
        out
    }

    fn calc_sum(&self, a: usize, b: usize) -> i64 {
        if a >= b {
            return C_BAD;
        }
        let mut t = C_BAD;
        let mut first = true;
        let mut i = a;
        loop {
            // a product to the next + or -
            let mut j = i;
            while j < b {
                let k = self.toks[j].kind;
                if k == T_DELIM && (self.toks[j].text == "+" || self.toks[j].text == "-") {
                    break;
                }
                if k == T_FUNC || k == T_BLOCK || k == T_BRACKET {
                    j = self.toks[j].end + 1;
                    continue;
                }
                j += 1;
            }
            let pt = self.calc_product(i, j);
            if pt == C_BAD {
                return C_BAD;
            }
            t = if first { pt } else { add_types(t, pt) };
            if t == C_BAD {
                return C_BAD;
            }
            first = false;
            if j >= b {
                break;
            }
            i = j + 1;
            if i >= b {
                return C_BAD;
            }
        }
        t
    }

    fn calc_product(&self, a: usize, b: usize) -> i64 {
        if a >= b {
            return C_BAD;
        }
        let mut t = C_BAD;
        let mut first = true;
        let mut div = false;
        let mut i = a;
        while i < b {
            let tk = &self.toks[i];
            let vt = self.calc_value(i);
            if vt == C_BAD {
                return C_BAD;
            }
            let nx = if tk.kind == T_FUNC || tk.kind == T_BLOCK { tk.end + 1 } else { i + 1 };
            if first {
                t = vt;
            } else if div {
                if vt == C_NUM || vt == C_ANY {
                } else if vt == t {
                    t = C_NUM;
                } else {
                    return C_BAD;
                }
            } else {
                t = mul_types(t, vt);
                if t == C_BAD {
                    return C_BAD;
                }
            }
            first = false;
            if nx >= b {
                return t;
            }
            let op = &self.toks[nx];
            if op.kind != T_DELIM || (op.text != "*" && op.text != "/") {
                return C_BAD;
            }
            div = op.text == "/";
            i = nx + 1;
        }
        C_BAD
    }

    fn calc_value(&self, i: usize) -> i64 {
        let t = &self.toks[i];
        if t.kind == T_NUM {
            return C_NUM;
        }
        if t.kind == T_PCT {
            return C_PCT;
        }
        if t.kind == T_DIM {
            return unit_class(t.text.as_str());
        }
        if t.kind == T_IDENT {
            let w = t.text.as_str();
            if w == "e" || w == "pi" || w == "infinity" || w == "-infinity" || w == "nan" {
                return C_NUM;
            }
            return C_BAD;
        }
        if t.kind == T_BLOCK {
            return self.calc_sum(i + 1, t.end);
        }
        if t.kind == T_FUNC {
            let w = t.text.as_str();
            if w == "var" || w == "env" || w == "attr" || w.starts_with("--") {
                return C_ANY;
            }
            if math_fn(w) {
                return self.calc_fn(i);
            }
        }
        C_BAD
    }

    // ---- shorthands --------------------------------------------------------

    /// a shorthand's longhands (the specs' list), none for a longhand
    pub fn longhands(&mut self, name: &str) -> Vec<String> {
        self.load();
        let key = format!("S {}", name);
        let mut out: Vec<String> = Vec::new();
        match self.src.get(&key) {
            Some(t) => {
                for w in t.split(' ') {
                    if !w.is_empty() {
                        out.push(w.to_string());
                    }
                }
            }
            None => {}
        }
        out
    }

    /// a property's initial value as the specs write it ("" when they
    /// give prose)
    pub fn initial(&mut self, name: &str) -> String {
        self.load();
        let key = format!("I {}", name);
        match self.src.get(&key) {
            Some(t) => t.clone(),
            None => String::new(),
        }
    }

    /// the value's components at its top level (a function or block with
    /// what is in it is one; "/" one of its own); None for a list (a comma)
    /// or what var() and its kind leave open
    fn parts_of(&mut self, value: &str) -> Option<Vec<String>> {
        if !self.tokenize(value) {
            return None;
        }
        let n = self.toks.len();
        let mut starts: Vec<usize> = Vec::new();
        let mut i = 0;
        while i < n {
            let k = self.toks[i].kind;
            if k == T_COMMA {
                return None;
            }
            if k == T_FUNC {
                let t = self.toks[i].text.as_str();
                if t == "var" || t == "env" || t == "attr" || t == "if" || t == "inherit" {
                    return None;
                }
            }
            starts.push(self.toks[i].at);
            if k == T_FUNC || k == T_BLOCK || k == T_BRACKET {
                i = self.toks[i].end + 1;
            } else {
                i += 1;
            }
        }
        let mut out: Vec<String> = Vec::new();
        let mut j = 0;
        while j < starts.len() {
            let a = starts[j];
            let b = if j + 1 < starts.len() { starts[j + 1] } else { value.len() };
            out.push(value[a..b].trim().to_string());
            j += 1;
        }
        Some(out)
    }

    /// `name: value` as its longhands' values, in the order of
    /// longhands(name); none when it is not a shorthand this knows how to
    /// take apart (a list, var(), a grammar with more than spaces and "/"
    /// in a form it does not know)
    pub fn expand(&mut self, name0: &str, value: &str) -> Vec<String> {
        let got = self.expand1(name0, value);
        let mut out: Vec<String> = Vec::new();
        for v in got.iter() {
            out.push(canon_value(v));
        }
        out
    }

    fn expand1(&mut self, name0: &str, value: &str) -> Vec<String> {
        let name = name0.to_ascii_lowercase();
        let ls = self.longhands(&name);
        let none: Vec<String> = Vec::new();
        if ls.is_empty() {
            return none;
        }
        let v = value.trim().to_string();
        let lv = v.to_ascii_lowercase();
        if css_wide(lv.as_str()) {
            let mut all: Vec<String> = Vec::new();
            for _l in ls.iter() {
                all.push(lv.clone());
            }
            return all;
        }
        if !self.ok(&name, &v) {
            return none;
        }
        let pp = self.parts_of(&v);
        if pp.is_none() {
            return none;
        }
        let parts = pp.unwrap();
        if parts.is_empty() {
            return none;
        }
        if name == "grid-row" || name == "grid-column" || name == "grid-area" {
            return grid_lines(&parts, ls.len());
        }
        let key = format!("P {}", name);
        let syn: String = match self.src.get(&key) {
            Some(t) => t.clone(),
            None => String::new(),
        };
        // <'x'>: every longhand the same (border-block, rule-color)
        if syn.starts_with("<'") && syn.ends_with("'>") && !syn.contains(' ') {
            let mut all: Vec<String> = Vec::new();
            for _l in ls.iter() {
                all.push(v.clone());
            }
            return all;
        }
        let mut slash = 0;
        for p in parts.iter() {
            if p == "/" {
                slash += 1;
            }
        }
        // container: name [ / type ]
        if name == "container" && ls.len() == 2 && slash <= 1 {
            let mut a: Vec<String> = Vec::new();
            let mut b: Vec<String> = Vec::new();
            let mut after = false;
            for p in parts.iter() {
                if p == "/" {
                    after = true;
                } else if after {
                    b.push(p.clone());
                } else {
                    a.push(p.clone());
                }
            }
            let mut out: Vec<String> = Vec::new();
            out.push(a.join(" "));
            out.push(if after { b.join(" ") } else { self.initial(&ls[1]) });
            if out[0].is_empty() || out[1].is_empty() {
                return none;
            }
            return out;
        }
        if slash > 0 {
            return none;
        }
        // <'x'>{1,4}, <'a'> <'b'>?, [ ... ]{1,2}: one value after another,
        // the ones left out taken from the ones given
        let sides = syn.ends_with("{1,4}") && ls.len() == 4;
        let pair = ls.len() == 2 && (syn.ends_with("{1,2}") || syn.starts_with(&format!("<'{}'> <'{}'>?", ls[0], ls[1])));
        if sides || pair {
            let mut groups: Vec<String> = Vec::new();
            let second = if pair { ls[1].clone() } else { ls[0].clone() };
            if !self.split_each(&ls[0], &second, &parts, 0, ls.len(), &mut groups) {
                return none;
            }
            let g = groups.len();
            let mut out: Vec<String> = Vec::new();
            if pair {
                out.push(groups[0].clone());
                out.push(if g > 1 { groups[1].clone() } else { groups[0].clone() });
                if !self.ok(&ls[1], &out[1]) {
                    // (place-content: a baseline's other side is start)
                    if g == 1 && name == "place-content" {
                        out[1] = "start".to_string();
                        return out;
                    }
                    return none;
                }
                return out;
            }
            let t = groups[0].clone();
            let r = if g > 1 { groups[1].clone() } else { t.clone() };
            let b = if g > 2 { groups[2].clone() } else { t.clone() };
            let l = if g > 3 { groups[3].clone() } else { r.clone() };
            out.push(t);
            out.push(r);
            out.push(b);
            out.push(l);
            return out;
        }
        // a || b || c, a b? ...: each longhand takes some of the
        // components, the ones left out their initial values
        if ls.len() > 8 || parts.len() > 8 {
            return none;
        }
        let mut got: Vec<String> = Vec::new();
        for _l in ls.iter() {
            got.push(String::new());
        }
        if !self.assign(&ls, &parts, 0, &mut got) {
            return none;
        }
        let mut k = 0;
        while k < ls.len() {
            if got[k].is_empty() {
                let init = self.initial(&ls[k]);
                if init.is_empty() {
                    return none;
                }
                got[k] = init;
            }
            k += 1;
        }
        got
    }

    /// parts[from..] cut into at most `most` runs, the first a value of
    /// `first`, the others of `prop`
    fn split_each(&mut self, first: &str, prop: &str, parts: &Vec<String>, from: usize, most: usize, out: &mut Vec<String>) -> bool {
        if from >= parts.len() {
            return !out.is_empty();
        }
        if most == 0 {
            return false;
        }
        // (the shortest run first: `baseline first baseline` is baseline,
        // then first baseline)
        let mut e = from + 1;
        while e <= parts.len() {
            let run = join_range(parts, from, e, " ");
            let p = if out.is_empty() { first.to_string() } else { prop.to_string() };
            if self.ok(&p, &run) {
                out.push(run);
                if self.split_each(first, prop, parts, e, most - 1, out) {
                    return true;
                }
                let nl = out.len() - 1;
                out.truncate(nl);
            }
            e += 1;
        }
        false
    }

    /// parts[from..] given to longhands not given one yet, a run each
    fn assign(&mut self, ls: &Vec<String>, parts: &Vec<String>, from: usize, got: &mut Vec<String>) -> bool {
        if from >= parts.len() {
            return true;
        }
        let mut k = 0;
        while k < ls.len() {
            if got[k].is_empty() {
                let mut e = parts.len();
                while e > from {
                    let run = join_range(parts, from, e, " ");
                    if self.ok(&ls[k], &run) {
                        got[k] = run;
                        if self.assign(ls, parts, e, got) {
                            return true;
                        }
                        got[k] = String::new();
                    }
                    e -= 1;
                }
            }
            k += 1;
        }
        false
    }

    /// the shorthand's value for its longhands' values (in the order of
    /// longhands(name)), "" when they do not make one (CSSOM 6.7.2):
    /// what is left out is what the shorthand would give it
    pub fn serialize(&mut self, name0: &str, vals0: &Vec<String>) -> String {
        let name = name0.to_ascii_lowercase();
        let mut vals: Vec<String> = Vec::new();
        for v in vals0.iter() {
            vals.push(canon_value(v));
        }
        let ls = self.longhands(&name);
        if ls.is_empty() || ls.len() != vals.len() {
            return String::new();
        }
        let mut wide = 0;
        for v in vals.iter() {
            if v.is_empty() {
                return String::new();
            }
            if css_wide(v.to_ascii_lowercase().as_str()) {
                wide += 1;
            }
        }
        if wide > 0 {
            let mut same = true;
            for v in vals.iter() {
                if *v != vals[0] {
                    same = false;
                }
            }
            return if wide == vals.len() && same { vals[0].clone() } else { String::new() };
        }
        let mut tries: Vec<String> = Vec::new();
        if name == "grid-row" || name == "grid-column" || name == "grid-area" {
            let n = vals.len();
            let mut cut = n;
            // (the last ones that the ones before give)
            while cut > 1 {
                let k = cut - 1;
                let from = if n == 4 { if k == 3 { 1 } else if k == 2 { 0 } else { 0 } } else { 0 };
                let implied = if is_grid_name(&vals[from]) { vals[from].clone() } else { "auto".to_string() };
                if vals[k].to_ascii_lowercase() != implied.to_ascii_lowercase() {
                    break;
                }
                cut -= 1;
            }
            tries.push(join_range(&vals, 0, cut, " / "));
        } else if ls.len() == 4 && vals[1] == vals[3] {
            if vals[0] == vals[2] {
                if vals[0] == vals[1] {
                    tries.push(vals[0].clone());
                }
                tries.push(format!("{} {}", vals[0], vals[1]));
            }
            tries.push(format!("{} {} {}", vals[0], vals[1], vals[2]));
        } else if vals.len() >= 2 && vals[0] == vals[1] {
            tries.push(vals[0].clone());
        } else if name == "container" && vals.len() == 2 {
            if vals[1] == "normal" {
                tries.push(vals[0].clone());
            }
            tries.push(format!("{} / {}", vals[0], vals[1]));
        }
        // each value its initial one left out, then all of them
        let mut some: Vec<String> = Vec::new();
        let mut k = 0;
        while k < ls.len() {
            let init = self.initial(&ls[k]);
            if init.is_empty() || vals[k] != init {
                some.push(vals[k].clone());
            }
            k += 1;
        }
        if some.is_empty() {
            some.push(vals[0].clone());
        }
        tries.push(some.join(" "));
        tries.push(vals.join(" "));
        for t in tries.iter() {
            let back = self.expand(&name, t);
            if back.len() == vals.len() {
                let mut same = true;
                let mut j = 0;
                while j < vals.len() {
                    if back[j] != vals[j] {
                        same = false;
                    }
                    j += 1;
                }
                if same {
                    return t.clone();
                }
            }
        }
        String::new()
    }
}

/// grid-row, grid-column (start / end), grid-area (row-start / column-start
/// / row-end / column-end): a line left out is the one it pairs with when
/// that is a name, else auto (CSS Grid 8.4)
fn grid_lines(parts: &Vec<String>, n: usize) -> Vec<String> {
    let mut groups: Vec<String> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    for p in parts.iter() {
        if p == "/" {
            if cur.is_empty() {
                let none: Vec<String> = Vec::new();
                return none;
            }
            groups.push(cur.join(" "));
            cur = Vec::new();
        } else {
            cur.push(p.clone());
        }
    }
    if cur.is_empty() || groups.len() >= n {
        let none: Vec<String> = Vec::new();
        return none;
    }
    groups.push(cur.join(" "));
    while groups.len() < n {
        let k = groups.len();
        let from = if n == 4 { if k == 3 { 1 } else { 0 } } else { 0 };
        let v = if is_grid_name(&groups[from]) { groups[from].clone() } else { "auto".to_string() };
        groups.push(v);
    }
    groups
}

/// a longhand's value as CSSOM writes it: `first baseline` is `baseline`
/// (CSS Align 4.2)
fn canon_value(v: &str) -> String {
    let l = v.to_ascii_lowercase();
    if l == "first baseline" {
        return "baseline".to_string();
    }
    v.to_string()
}

/// v[a..b] joined with sep
fn join_range(v: &Vec<String>, a: usize, b: usize, sep: &str) -> String {
    let mut out = String::new();
    let mut i = a;
    while i < b {
        if i > a {
            out.push_str(sep);
        }
        out.push_str(&v[i]);
        i += 1;
    }
    out
}

/// a <grid-line> that is only a <custom-ident>
fn is_grid_name(s: &str) -> bool {
    let b = s.as_bytes();
    if b.is_empty() || s.contains(' ') {
        return false;
    }
    let c = b[0];
    if !((c >= 97 && c <= 122) || (c >= 65 && c <= 90) || c == 95 || c == 45 || c >= 128 || c == 92) {
        return false;
    }
    if c == 45 && b.len() > 1 && b[1] >= 48 && b[1] <= 57 {
        return false;
    }
    let l = s.to_ascii_lowercase();
    l != "auto" && l != "span"
}

fn add_types(a: i64, b: i64) -> i64 {
    if a == C_ANY || b == C_ANY {
        return if a == C_ANY { b } else { a };
    }
    if a == b {
        return a;
    }
    if len_pct(a) && len_pct(b) {
        return C_LENPCT;
    }
    // (a percentage with another type: that type's -percentage)
    if a == C_PCT && b != C_NUM {
        return b;
    }
    if b == C_PCT && a != C_NUM {
        return a;
    }
    C_BAD
}

fn len_pct(x: i64) -> bool {
    x == C_LEN || x == C_PCT || x == C_LENPCT
}

fn mul_types(a: i64, b: i64) -> i64 {
    if a == C_NUM || a == C_ANY {
        return b;
    }
    if b == C_NUM || b == C_ANY {
        return a;
    }
    C_BAD
}

/// px in one of the unit (0 when it is not known in px here)
fn unit_px(u: &str, em: f64, rem: f64, ex: f64, ch: f64, vw: f64, vh: f64) -> f64 {
    if u == "vw" {
        return vw;
    }
    if u == "vh" {
        return vh;
    }
    if u == "vmin" {
        return if vw < vh { vw } else { vh };
    }
    if u == "vmax" {
        return if vw > vh { vw } else { vh };
    }
    if u == "ex" {
        return ex;
    }
    if u == "ch" {
        return ch;
    }
    if u == "px" {
        return 1.0;
    }
    if u == "cm" {
        return 96.0 / 2.54;
    }
    if u == "mm" {
        return 96.0 / 25.4;
    }
    if u == "q" {
        return 96.0 / 101.6;
    }
    if u == "in" {
        return 96.0;
    }
    if u == "pt" {
        return 96.0 / 72.0;
    }
    if u == "pc" {
        return 16.0;
    }
    if u == "em" {
        return em;
    }
    if u == "rem" {
        return rem;
    }
    0.0
}

/// a number to 6 significant digits, as browsers write computed values
fn sig6(x: f64) -> String {
    let a = x.abs();
    // (what rounding leaves of a zero: 0, and no exponent form, which
    // js_num's C++ build does not write)
    if a < 0.000001 || is_nan(x) {
        return "0".to_string();
    }
    let mut mag: i32 = 0;
    let mut t = a;
    while t >= 10.0 {
        t = t / 10.0;
        mag += 1;
    }
    while t < 1.0 {
        t = t * 10.0;
        mag -= 1;
    }
    let mut p = 1.0;
    let mut d = 5 - mag;
    while d > 0 {
        p = p * 10.0;
        d -= 1;
    }
    while d < 0 {
        p = p / 10.0;
        d += 1;
    }
    let r = if x < 0.0 { 0.0 - js_round(a * p) / p } else { js_round(a * p) / p };
    js_num(r)
}

/// a calc() read from text: cs[i..to]
pub struct CalcP {
    pub cs: Vec<char>,
    pub i: usize,
    pub to: usize,
    pub em: f64,
    pub rem: f64,
    pub ex: f64,
    pub ch: f64,
    pub vw: f64,
    pub vh: f64,
}

/// a calc() term's value: a number, or a length in px
pub struct CalcV {
    pub n: f64,
    pub len: bool,
    pub ok: bool,
    pub ang: bool,
}

fn calc_bad() -> CalcV {
    CalcV { n: 0.0, len: false, ok: false, ang: false }
}

fn calc_num(n: f64) -> CalcV {
    CalcV { n: n, len: false, ok: true, ang: false }
}

fn calc_deg(n: f64) -> CalcV {
    CalcV { n: n, len: false, ok: true, ang: true }
}

fn match_paren(cs: &Vec<char>, open: usize, to: usize) -> usize {
    let mut d = 0;
    let mut i = open;
    while i < to {
        let c = cs[i];
        if c == '(' {
            d += 1;
        } else if c == ')' {
            d -= 1;
            if d == 0 {
                return i;
            }
        }
        i += 1;
    }
    to
}

impl CalcP {
    pub fn number(&mut self) -> f64 {
        let mut t = String::new();
        let to = self.to;
        if self.i < to && (self.cs[self.i] == '-' || self.cs[self.i] == '+') {
            t.push(self.cs[self.i]);
            self.i += 1;
        }
        while self.i < to && (self.cs[self.i].is_ascii_digit() || self.cs[self.i] == '.') {
            t.push(self.cs[self.i]);
            self.i += 1;
        }
        let i = self.i;
        if i + 1 < to && (self.cs[i] == 'e' || self.cs[i] == 'E') && (self.cs[i + 1].is_ascii_digit() || ((self.cs[i + 1] == '-' || self.cs[i + 1] == '+') && i + 2 < to && self.cs[i + 2].is_ascii_digit())) {
            t.push('e');
            t.push(self.cs[i + 1]);
            self.i = i + 2;
            while self.i < to && self.cs[self.i].is_ascii_digit() {
                t.push(self.cs[self.i]);
                self.i += 1;
            }
        }
        t.parse::<f64>().unwrap_or(0.0)
    }

    pub fn ws(&mut self) {
        while self.i < self.to && (self.cs[self.i] == ' ' || self.cs[self.i] == '\t' || self.cs[self.i] == '\n') {
            self.i += 1;
        }
    }

    pub fn sum(&mut self) -> CalcV {
        let a = self.product();
        if !a.ok {
            return a;
        }
        let mut n = a.n;
        let len = a.len;
        let ang = a.ang;
        loop {
            let save = self.i;
            self.ws();
            let i = self.i;
            if i + 1 < self.to && (self.cs[i] == '+' || self.cs[i] == '-') && self.cs[i + 1] == ' ' {
                let neg = self.cs[i] == '-';
                self.i = i + 1;
                let b = self.product();
                if !b.ok || b.len != len || b.ang != ang {
                    return calc_bad();
                }
                n = if neg { n - b.n } else { n + b.n };
                continue;
            }
            self.i = save;
            break;
        }
        CalcV { n: n, len: len, ok: true, ang: ang }
    }

    pub fn product(&mut self) -> CalcV {
        let a = self.atom();
        if !a.ok {
            return a;
        }
        let mut n = a.n;
        let mut len = a.len;
        let mut ang = a.ang;
        loop {
            let save = self.i;
            self.ws();
            let i = self.i;
            if i < self.to && (self.cs[i] == '*' || self.cs[i] == '/') {
                let div = self.cs[i] == '/';
                self.i = i + 1;
                let b = self.atom();
                if !b.ok {
                    return calc_bad();
                }
                if div {
                    if b.len || b.ang || b.n == 0.0 {
                        return calc_bad();
                    }
                    n = n / b.n;
                } else {
                    if (len || ang) && (b.len || b.ang) {
                        return calc_bad();
                    }
                    n = n * b.n;
                    len = len || b.len;
                    ang = ang || b.ang;
                }
                continue;
            }
            self.i = save;
            break;
        }
        CalcV { n: n, len: len, ok: true, ang: ang }
    }

    pub fn atom(&mut self) -> CalcV {
        self.ws();
        let i = self.i;
        let to = self.to;
        if i >= to {
            return calc_bad();
        }
        let c = self.cs[i];
        if c == '(' {
            let close = match_paren(&self.cs, i, to);
            if close >= to {
                return calc_bad();
            }
            let old_to = self.to;
            self.i = i + 1;
            self.to = close;
            let v = self.sum();
            self.ws();
            let at = self.i;
            self.to = old_to;
            if !v.ok || at != close {
                return calc_bad();
            }
            self.i = close + 1;
            return v;
        }
        if i + 5 <= to && c == 'c' && self.cs[i + 1] == 'a' && self.cs[i + 2] == 'l' && self.cs[i + 3] == 'c' && self.cs[i + 4] == '(' {
            self.i = i + 4;
            return self.atom();
        }
        if c.is_ascii_digit() || c == '.' || c == '-' || c == '+' {
            let n = self.number();
            let mut unit = String::new();
            while self.i < to && (self.cs[self.i].is_ascii_alphabetic() || self.cs[self.i] == '%') {
                unit.push(self.cs[self.i].to_ascii_lowercase());
                self.i += 1;
            }
            if unit.is_empty() {
                return calc_num(n);
            }
            let g = unit_deg(&unit);
            if g > 0.0 {
                return calc_deg(n * g);
            }
            let f = unit_px(&unit, self.em, self.rem, self.ex, self.ch, self.vw, self.vh);
            if f > 0.0 {
                return CalcV { n: n * f, len: true, ok: true, ang: false };
            }
            return calc_bad();
        }
        if c.is_ascii_alphabetic() {
            let mut j = i;
            let mut w = String::new();
            while j < to && (self.cs[j].is_ascii_alphanumeric() || self.cs[j] == '-') {
                w.push(self.cs[j].to_ascii_lowercase());
                j += 1;
            }
            if j >= to || self.cs[j] != '(' {
                self.i = j;
                if w == "pi" {
                    return calc_num(3.141592653589793);
                }
                if w == "e" {
                    return calc_num(2.718281828459045);
                }
                return calc_bad();
            }
            let close = match_paren(&self.cs, j, to);
            if close >= to {
                return calc_bad();
            }
            let old_to = self.to;
            self.i = j + 1;
            self.to = close;
            let mut args: Vec<CalcV> = Vec::new();
            loop {
                let a = self.sum();
                if !a.ok {
                    self.to = old_to;
                    return calc_bad();
                }
                args.push(a);
                self.ws();
                if self.i < close && self.cs[self.i] == ',' {
                    self.i += 1;
                    continue;
                }
                break;
            }
            let at = self.i;
            self.to = old_to;
            if at != close {
                return calc_bad();
            }
            self.i = close + 1;
            return calc_fn(&w, &args);
        }
        calc_bad()
    }
}

/// a part of a value for mix_text: text as it is, or a number (unit "" for
/// none, "%" a percentage, "calc" a calc() of px and % in px and pct)
pub struct MixPart {
    pub num: bool,
    pub text: String,
    pub n: f64,
    pub unit: String,
    pub px: f64,
    pub pct: f64,
}

fn mix_len_pct(unit: &str, n: f64) -> bool {
    unit == "px" || unit == "%" || unit == "calc" || (unit == "" && n == 0.0)
}

fn mix_parts(v: &str) -> Vec<MixPart> {
    let cs: Vec<char> = v.chars().collect();
    let to = cs.len();
    let mut out: Vec<MixPart> = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    while i < to {
        let c = cs[i];
        let mut prev_word = false;
        if i > 0 {
            let p = cs[i - 1];
            prev_word = p.is_ascii_alphanumeric() || p == '_';
            if p == '-' && i > 1 {
                prev_word = cs[i - 2].is_ascii_alphabetic();
            }
        }
        let starts_num = c.is_ascii_digit()
            || (c == '.' && i + 1 < to && cs[i + 1].is_ascii_digit())
            || ((c == '-' || c == '+') && i + 1 < to && (cs[i + 1].is_ascii_digit() || (cs[i + 1] == '.' && i + 2 < to && cs[i + 2].is_ascii_digit())));
        if starts_num && !prev_word && !text.ends_with('#') {
            if !text.is_empty() {
                out.push(MixPart { num: false, text: text.clone(), n: 0.0, unit: String::new(), px: 0.0, pct: 0.0 });
                text = String::new();
            }
            let mut rd = CalcP { cs: cs.clone(), i: i, to: to, em: 16.0, rem: 16.0, ex: 0.0, ch: 0.0, vw: 0.0, vh: 0.0 };
            let n = rd.number();
            let mut j = rd.i;
            let mut unit = String::new();
            while j < to && (cs[j].is_ascii_alphabetic() || cs[j] == '%') {
                unit.push(cs[j].to_ascii_lowercase());
                j += 1;
            }
            let px = if unit == "px" { n } else { 0.0 };
            let pct = if unit == "%" { n } else { 0.0 };
            out.push(MixPart { num: true, text: String::new(), n: n, unit: unit, px: px, pct: pct });
            i = j;
            continue;
        }
        if c == 'c' && i + 5 <= to && cs[i + 1] == 'a' && cs[i + 2] == 'l' && cs[i + 3] == 'c' && cs[i + 4] == '(' && !prev_word {
            let close = match_paren(&cs, i + 4, to);
            let lin = calc_linear(&cs, i + 5, close);
            if lin.ok {
                if !text.is_empty() {
                    out.push(MixPart { num: false, text: text.clone(), n: 0.0, unit: String::new(), px: 0.0, pct: 0.0 });
                    text = String::new();
                }
                out.push(MixPart { num: true, text: String::new(), n: 0.0, unit: "calc".to_string(), px: lin.px, pct: lin.pct });
                i = if close < to { close + 1 } else { to };
                continue;
            }
        }
        if c == ' ' || c == '\t' || c == '\n' {
            if !text.ends_with(' ') && !text.is_empty() {
                text.push(' ');
            } else if text.is_empty() && out.len() > 0 {
                text.push(' ');
            }
            i += 1;
            continue;
        }
        text.push(c);
        i += 1;
    }
    if !text.is_empty() {
        out.push(MixPart { num: false, text: text, n: 0.0, unit: String::new(), px: 0.0, pct: 0.0 });
    }
    out
}

/// a calc() of px and % terms added: its px and % (ok false otherwise)
pub struct CalcLin {
    pub px: f64,
    pub pct: f64,
    pub ok: bool,
}

fn calc_linear(cs: &Vec<char>, from: usize, to: usize) -> CalcLin {
    let mut px = 0.0;
    let mut pct = 0.0;
    let mut i = from;
    let mut sign = 1.0;
    let mut want_term = true;
    while i < to {
        let c = cs[i];
        if c == ' ' {
            i += 1;
            continue;
        }
        if !want_term && (c == '+' || c == '-') {
            sign = if c == '-' { -1.0 } else { 1.0 };
            want_term = true;
            i += 1;
            continue;
        }
        if want_term && (c.is_ascii_digit() || c == '.' || c == '-' || c == '+') {
            let mut rd = CalcP { cs: cs.clone(), i: i, to: to, em: 16.0, rem: 16.0, ex: 0.0, ch: 0.0, vw: 0.0, vh: 0.0 };
            let n = rd.number();
            let mut j = rd.i;
            let mut unit = String::new();
            while j < to && (cs[j].is_ascii_alphabetic() || cs[j] == '%') {
                unit.push(cs[j].to_ascii_lowercase());
                j += 1;
            }
            if unit == "px" {
                px += sign * n;
            } else if unit == "%" {
                pct += sign * n;
            } else {
                return CalcLin { px: 0.0, pct: 0.0, ok: false };
            }
            want_term = false;
            i = j;
            continue;
        }
        return CalcLin { px: 0.0, pct: 0.0, ok: false };
    }
    CalcLin { px: px, pct: pct, ok: !want_term }
}

fn mix_num(x: f64) -> String {
    let r = js_round(x * 10000.0) / 10000.0;
    if r.abs() < 0.000001 {
        return "0".to_string();
    }
    js_num(r)
}

fn mix_join(pa: &Vec<MixPart>, pb: &Vec<MixPart>, t: f64, clamp: bool) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < pa.len() {
        let x = &pa[i];
        let y = &pb[i];
        if !x.num {
            out.push_str(&x.text);
            i += 1;
            continue;
        }
        let nonneg = x.n >= 0.0 && y.n >= 0.0 && x.px >= 0.0 && y.px >= 0.0 && x.pct >= 0.0 && y.pct >= 0.0;
        // (a 0 without a unit takes the other end's)
        let ux = if x.unit == "" && x.n == 0.0 && y.unit != "calc" { y.unit.clone() } else { x.unit.clone() };
        let uy = if y.unit == "" && y.n == 0.0 && x.unit != "calc" { x.unit.clone() } else { y.unit.clone() };
        if ux == uy && ux != "calc" {
            let unit = ux;
            let mut v = x.n + (y.n - x.n) * t;
            if clamp && nonneg && v < 0.0 {
                v = 0.0;
            }
            out.push_str(&mix_num(v));
            out.push_str(&unit);
        } else {
            let mut px = x.px + (y.px - x.px) * t;
            let mut pct = x.pct + (y.pct - x.pct) * t;
            if clamp && nonneg {
                if px < 0.0 {
                    px = 0.0;
                }
                if pct < 0.0 {
                    pct = 0.0;
                }
            }
            out.push_str("calc(");
            out.push_str(&mix_num(pct));
            out.push_str("% ");
            if px < 0.0 {
                out.push_str("- ");
                out.push_str(&mix_num(0.0 - px));
            } else {
                out.push_str("+ ");
                out.push_str(&mix_num(px));
            }
            out.push_str("px)");
        }
        i += 1;
    }
    out
}

/// degrees in one of the unit (0 when it is no angle)
fn unit_deg(u: &str) -> f64 {
    if u == "deg" {
        return 1.0;
    }
    if u == "rad" {
        return 180.0 / 3.141592653589793;
    }
    if u == "grad" {
        return 0.9;
    }
    if u == "turn" {
        return 360.0;
    }
    0.0
}

/// a math function of CSS Values 4 over its arguments (calc_bad when the
/// types do not fit)
fn calc_fn(w: &str, args: &Vec<CalcV>) -> CalcV {
    let k = args.len();
    let rad = 3.141592653589793 / 180.0;
    if w == "calc" && k == 1 {
        return CalcV { n: args[0].n, len: args[0].len, ok: true, ang: args[0].ang };
    }
    if (w == "sin" || w == "cos" || w == "tan") && k == 1 && !args[0].len {
        let x = if args[0].ang { args[0].n * rad } else { args[0].n };
        let v = if w == "sin" { x.sin() } else if w == "cos" { x.cos() } else { x.tan() };
        return calc_num(v);
    }
    if (w == "asin" || w == "acos" || w == "atan") && k == 1 && !args[0].len && !args[0].ang {
        let x = args[0].n;
        let v = if w == "asin" { x.asin() } else if w == "acos" { x.acos() } else { x.atan() };
        return calc_deg(v / rad);
    }
    if w == "atan2" && k == 2 {
        let a0 = &args[0];
        let a1 = &args[1];
        if a0.len == a1.len && a0.ang == a1.ang {
            return calc_deg(a0.n.atan2(a1.n) / rad);
        }
        return calc_bad();
    }
    if (w == "sqrt" || w == "exp") && k == 1 && !args[0].len && !args[0].ang {
        return calc_num(if w == "sqrt" { args[0].n.sqrt() } else { args[0].n.exp() });
    }
    if w == "pow" && k == 2 {
        let p0 = &args[0];
        let p1 = &args[1];
        if !p0.len && !p1.len && !p0.ang && !p1.ang {
            return calc_num(p0.n.powf(p1.n));
        }
        return calc_bad();
    }
    if w == "abs" && k == 1 {
        return CalcV { n: args[0].n.abs(), len: args[0].len, ok: true, ang: args[0].ang };
    }
    if w == "sign" && k == 1 {
        let x = args[0].n;
        return calc_num(if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { x });
    }
    if (w == "min" || w == "max" || w == "hypot") && k >= 1 {
        let mut v = if w == "hypot" { 0.0 } else { args[0].n };
        let mut i = 0;
        while i < k {
            if args[i].len != args[0].len || args[i].ang != args[0].ang {
                return calc_bad();
            }
            let x = args[i].n;
            if w == "min" && x < v {
                v = x;
            } else if w == "max" && x > v {
                v = x;
            } else if w == "hypot" {
                v += x * x;
            }
            i += 1;
        }
        if w == "hypot" {
            v = v.sqrt();
        }
        return CalcV { n: v, len: args[0].len, ok: true, ang: args[0].ang };
    }
    if w == "clamp" && k == 3 {
        if !(args[0].len == args[1].len && args[1].len == args[2].len && args[0].ang == args[1].ang && args[1].ang == args[2].ang) {
            return calc_bad();
        }
        let mut v = args[1].n;
        if v > args[2].n {
            v = args[2].n;
        }
        if v < args[0].n {
            v = args[0].n;
        }
        return CalcV { n: v, len: args[0].len, ok: true, ang: args[0].ang };
    }
    calc_bad()
}

fn is_math_fn(w: &str) -> bool {
    w == "calc" || w == "sin" || w == "cos" || w == "tan" || w == "asin" || w == "acos" || w == "atan" || w == "atan2" || w == "sqrt" || w == "exp" || w == "pow" || w == "abs" || w == "sign" || w == "hypot"
}
