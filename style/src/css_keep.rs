// SPDX-License-Identifier: MIT
//! KeptSheet -- a page's large style sheet that stays in the host: its
//! rules are read once by CssParse (CssParse::keep) and webapi.js gets only
//! what its own work at a page's start asks of a whole sheet (summary),
//! not 30 000 rules as JSON to make objects of. A rule's own text,
//! declarations and parsed selector go over when a page's element matches
//! it (ruleJson), and the whole sheet only when a script reads its
//! cssRules. Requests (DomStyle::call), each of its own:
//!
//!   U+0001 S U+0001 L U+0001 text           keep the sheet, its summary
//!   U+0001 S U+0001 g U+0001 key U+0001 1,2 the rules of those numbers
//!   U+0001 S U+0001 f U+0001 key U+0001 c:x the rules that have the
//!                                           feature (webapi.js featuresOf)
//!                                           above their subject
//!
//!   U+0001 S U+0001 x U+0001 key U+0001     the keys its rules are under (a
//!                                           pseudo-element's after its name
//!                                           and U+0001)
//!
//! ("!" when the sheet is not kept any more). A rule here is one selector
//! of one style rule, as webapi.js _collect lists them, numbered in the
//! sheet's order: its `order`.

use crate::css_parse::{bytes, json_str, key_of, split_value, Complex, CssParse, SelItem};
use crate::dom_style::{selAsks, KeyIndex, Sel};
use std::collections::HashMap;
use std::rc::Rc;

pub struct KeptSheet {
    /// per rule: its selector, its style rule (texts, decls), its number in
    /// that one's list, its media query (-1 none), under more than one key
    pub sels: Vec<Rc<Sel>>,
    pub style: Vec<usize>,
    pub nth: Vec<usize>,
    pub media: Vec<i64>,
    pub multi: Vec<bool>,
    /// its pseudo-element ("" none)
    pub pes: Vec<String>,
    /// per style rule
    pub texts: Vec<String>,
    pub decls: Vec<Vec<(String, String, bool)>>,
    /// the media queries' conditions
    pub medias: Vec<String>,
    /// webapi.js indexSheet's index
    pub keys: Rc<KeyIndex>,
    /// has a ::before, ::after, ::first-letter or ::first-line; a ::backdrop
    pub pseudo: bool,
    pub backdrop: bool,
    /// the declarations only webapi.js expands (askIn): their places by
    /// name U+0001 value
    pub asked: HashMap<String, usize>,
    pub askedL: Vec<(String, String)>,
    pub asks: i64,
    feats: KeyIndex,
    attrs: HashMap<String, bool>,
    attrL: Vec<String>,
    hasCls: HashMap<String, bool>,
    hasL: Vec<String>,
    shapes: HashMap<String, bool>,
    reach: Vec<String>,
    sibs: Vec<usize>,
    others: Vec<String>,
    plain: bool,
    mediaAt: HashMap<String, usize>,
    /// where the reading is: the media query around it, and whether rules
    /// there count (not in an @supports that does not hold, a @container)
    cur: String,
    off: i64,
}

impl KeptSheet {
    pub fn new() -> KeptSheet {
        KeptSheet {
            sels: Vec::new(),
            style: Vec::new(),
            nth: Vec::new(),
            media: Vec::new(),
            multi: Vec::new(),
            pes: Vec::new(),
            texts: Vec::new(),
            decls: Vec::new(),
            medias: Vec::new(),
            keys: Rc::new(KeyIndex::new()),
            pseudo: false,
            backdrop: false,
            asked: HashMap::new(),
            askedL: Vec::new(),
            asks: 0,
            feats: KeyIndex::new(),
            attrs: HashMap::new(),
            attrL: Vec::new(),
            hasCls: HashMap::new(),
            hasL: Vec::new(),
            shapes: HashMap::new(),
            reach: Vec::new(),
            sibs: Vec::new(),
            others: Vec::new(),
            plain: true,
            mediaAt: HashMap::new(),
            cur: String::new(),
            off: 0,
        }
    }

    /// into an @media's block; the condition around it, for leave
    pub fn enterMedia(&mut self, cond: &str) -> String {
        let was = self.cur.clone();
        self.cur = if was.is_empty() { cond.to_string() } else { format!("{} and {}", was, cond) };
        was
    }

    pub fn leaveMedia(&mut self, was: &str) {
        self.cur = was.to_string();
    }

    /// into another at-rule's block, whose rules count or not
    pub fn enter(&mut self, counts: bool) {
        self.plain = false;
        if !counts {
            self.off += 1;
        }
    }

    pub fn leave(&mut self, counts: bool) {
        if !counts {
            self.off -= 1;
        }
    }

    /// an item that is no style rule (the JSON of it)
    pub fn other(&mut self, json: &str, rule: bool) {
        if rule {
            self.plain = false;
        }
        self.others.push(json.to_string());
    }

    /// a style rule: its declarations, then each selector of its list (sel)
    pub fn rule(&mut self, text: &str, ds: &Vec<(String, String, bool)>) {
        if self.off > 0 {
            return;
        }
        for d in ds.iter() {
            if expand_kind(&d.0, &d.1) == 3 {
                let k = format!("{}\u{1}{}", d.0, d.1);
                if !self.asked.contains_key(&k) {
                    self.asked.insert(k, self.askedL.len());
                    self.askedL.push((d.0.clone(), d.1.clone()));
                }
            }
        }
        self.texts.push(text.to_string());
        self.decls.push(ds.clone());
    }

    /// selector nth of the style rule last read; the selector flatTop gave
    pub fn sel(&mut self, s: &Complex, sel: Rc<Sel>, nth: usize, keys: &mut KeyIndex) {
        if self.off > 0 {
            return;
        }
        let no = self.sels.len();
        let ks = index_keys(s);
        let ask = selAsks(s, true);
        self.asks |= ask;
        self.sels.push(sel);
        self.style.push(self.texts.len() - 1);
        self.nth.push(nth);
        self.multi.push(ks.len() > 1);
        self.pes.push(s.pseudo.clone());
        for k in ks.iter() {
            if s.pseudo.is_empty() {
                keys.push(k, no);
            } else {
                keys.push(&format!("{}\u{1}{}", s.pseudo, k), no);
            }
        }
        if !s.pseudo.is_empty() {
            keys.pe(&s.pseudo);
            if s.pseudo == "before" || s.pseudo == "after" || s.pseudo == "first-letter" || s.pseudo == "first-line" {
                self.pseudo = true;
            }
            if s.pseudo == "backdrop" {
                self.backdrop = true;
            }
        }
        let mut m: i64 = -1;
        if !self.cur.is_empty() {
            let c = self.cur.clone();
            let have = match self.mediaAt.get(&c) {
                Some(&q) => q as i64,
                None => -1,
            };
            m = have;
            if have < 0 {
                m = self.medias.len() as i64;
                self.mediaAt.insert(c.clone(), m as usize);
                self.medias.push(c);
            }
        }
        self.media.push(m);
        self.names(s);
        if ask & 4 != 0 {
            self.hasNeeds(s);
        }
        let n = s.parts.len();
        let mut k = 0;
        let mut sib = false;
        while k < n {
            if k > 0 {
                self.features(&s.parts[k].c, no);
            }
            if k + 1 < n && (s.parts[k].comb == "+" || s.parts[k].comb == "~") {
                sib = true;
            }
            k += 1;
        }
        if sib {
            self.sibs.push(no);
        }
        self.reached(no, &ks);
    }

    /// webapi.js selAttrsOf: the attributes selectors read, the ids they name
    fn names(&mut self, s: &Complex) {
        for p in s.parts.iter() {
            for x in p.c.iter() {
                if x.t == "attr" {
                    self.name(&x.n);
                } else if x.t == "id" {
                    self.name(&format!("#{}", x.v.to_lowercase()));
                } else {
                    for y in x.list.iter() {
                        self.names(y);
                    }
                }
            }
        }
    }

    fn name(&mut self, n: &str) {
        if !self.attrs.contains_key(n) {
            self.attrs.insert(n.to_string(), true);
            self.attrL.push(n.to_string());
        }
    }

    /// webapi.js rsxHasNeeds: the class each :has() argument's subject needs
    fn hasNeeds(&mut self, s: &Complex) {
        for p in s.parts.iter() {
            for x in p.c.iter() {
                if x.t == "pseudo" && x.n == "has" {
                    for y in x.list.iter() {
                        let c = first_class(y);
                        if !c.is_empty() && !self.hasCls.contains_key(&c) {
                            self.hasCls.insert(c.clone(), true);
                            self.hasL.push(c);
                        }
                    }
                }
                for y in x.list.iter() {
                    self.hasNeeds(y);
                }
                for y in x.of.iter() {
                    self.hasNeeds(y);
                }
            }
        }
    }

    /// webapi.js featuresOf, not those in a :has()
    fn features(&mut self, c: &Vec<SelItem>, no: usize) {
        for x in c.iter() {
            let mut f = String::new();
            if x.t == "class" {
                f = format!("c:{}", x.v);
            } else if x.t == "id" {
                f = format!("i:{}", x.v);
            } else if x.t == "attr" {
                f = format!("a:{}", x.n);
            } else if x.t == "pseudo" {
                if x.has_list {
                    if x.n != "has" {
                        for y in x.list.iter() {
                            for p in y.parts.iter() {
                                self.features(&p.c, no);
                            }
                        }
                    }
                } else {
                    f = format!("p:{}", x.n);
                }
            }
            if !f.is_empty() {
                self.feats.pushOnce(&f, no);
            }
        }
    }

    /// what webapi.js sheetReach reads of the rule: the list's text. One
    /// with no :has(), + or ~ says only which pseudo-classes are where, so
    /// each such shape goes once, its names cut to _
    fn reached(&mut self, no: usize, ks: &Vec<String>) {
        let st = self.style[no];
        let first = no == 0 || self.style[no - 1] != st;
        let text = self.texts[st].clone();
        if !text.contains(':') && !text.contains('+') && !text.contains('~') {
            return;
        }
        let sh = shape(&text);
        if sh.is_empty() {
            let has = text.contains(":has(");
            if !first && !has {
                return;
            }
            let mut l = String::new();
            if has {
                for k in ks.iter() {
                    if k != "*" {
                        if !l.is_empty() {
                            l.push(',');
                        }
                        l.push_str(&json_str(k));
                    }
                }
            }
            self.reach.push(format!("[{},{},[{}]]", json_str(&text), no, l));
            return;
        }
        if first && sh.contains(':') && !self.shapes.contains_key(&sh) {
            self.reach.push(format!("[{}]", json_str(&sh)));
            self.shapes.insert(sh, true);
        }
    }

    /// what webapi.js keeps of the sheet
    pub fn summary(&self, key: &str) -> String {
        let mut a: Vec<String> = Vec::new();
        for (n, v) in self.askedL.iter() {
            a.push(json_str(n));
            a.push(json_str(v));
        }
        let mut sb: Vec<String> = Vec::new();
        for n in self.sibs.iter() {
            sb.push(n.to_string());
        }
        format!(
            "{{\"key\":\"{}\",\"n\":{},\"attrs\":{},\"feats\":{},\"has\":{},\"media\":{},\"ask\":[{}],\"reach\":[{}],\"sibs\":[{}],\"others\":[{}],\"plain\":{},\"pseudo\":{},\"backdrop\":{},\"asks\":{}}}",
            key,
            self.sels.len(),
            strs_json(&self.attrL),
            strs_json(&self.feats.names),
            strs_json(&self.hasL),
            strs_json(&self.medias),
            a.join(","),
            self.reach.join(","),
            sb.join(","),
            self.others.join(","),
            self.plain,
            self.pseudo,
            self.backdrop,
            self.asks
        )
    }

    /// g: [number, text, [name, value, important...], selector, media
    /// query, under more than one key] of each rule asked for
    pub fn rulesJson(&self, nos: &str) -> String {
        let mut out: Vec<String> = Vec::new();
        for t in nos.split(',') {
            let i = match t.parse::<usize>() {
                Ok(x) => x,
                Err(_) => self.sels.len(),
            };
            if i >= self.sels.len() {
                continue;
            }
            let st = self.style[i];
            let mut d: Vec<String> = Vec::new();
            for x in self.decls[st].iter() {
                d.push(format!("{},{},{}", json_str(&x.0), json_str(&x.1), if x.2 { 1 } else { 0 }));
            }
            let m = if self.media[i] < 0 { "\"\"".to_string() } else { json_str(&self.medias[self.media[i] as usize]) };
            out.push(format!("[{},{},[{}],{},{},{}]", i, json_str(&self.texts[st]), d.join(","), CssParse::selJson(&self.texts[st], self.nth[i]), m, if self.multi[i] { 1 } else { 0 }));
        }
        format!("[{}]", out.join(","))
    }

    /// f: the rules with the feature above their subject
    pub fn featured(&self, f: &str) -> String {
        let mut out: Vec<String> = Vec::new();
        if let Some(&q) = self.feats.at.get(f) {
            for n in self.feats.lists[q].iter() {
                out.push(n.to_string());
            }
        }
        out.join(",")
    }

    /// a rule's flags (webapi.js rsxFlagOf): bits says per media query
    /// whether it holds
    pub fn keyNames(&self) -> String {
        strs_json(&self.keys.names)
    }

    pub fn flag(&self, i: usize, bits: &Vec<u8>) -> i64 {
        let m = self.media[i];
        let mut ok = m < 0 || ((m as usize) < bits.len() && bits[m as usize] == 49);
        if !self.pes[i].is_empty() && self.pes[i] != "slotted" {
            let there = if self.pes[i] == "backdrop" { self.backdrop } else { self.pseudo };
            ok = ok && there;
        }
        (if ok { 1 } else { 0 }) + (if self.multi[i] { 2 } else { 0 })
    }
}

fn strs_json(l: &Vec<String>) -> String {
    let mut out: Vec<String> = Vec::new();
    for x in l.iter() {
        out.push(json_str(x));
    }
    format!("[{}]", out.join(","))
}

/// webapi.js relClassNeed
fn first_class(s: &Complex) -> String {
    if s.parts.is_empty() {
        return String::new();
    }
    for x in s.parts[0].c.iter() {
        if x.t == "class" {
            return x.v.clone();
        }
    }
    String::new()
}

/// the keys webapi.js indexRule files a rule under
fn index_keys(s: &Complex) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if s.key != "*" {
        out.push(s.key.clone());
        return out;
    }
    if !s.parts.is_empty() {
        if subject_keys(&s.parts[0].c, 0, &mut out) {
            return out;
        }
        out.clear();
        for x in s.parts[0].c.iter() {
            if x.t == "pseudo" && x.n == "root" {
                out.push(":root".to_string());
                return out;
            }
        }
        for x in s.parts[0].c.iter() {
            if x.t == "attr" && !x.n.contains('|') {
                out.push(format!("[{}", x.n));
                return out;
            }
        }
    }
    out.push("*".to_string());
    out
}

/// webapi.js subjectKeys, added to out; false for its null
fn subject_keys(c: &Vec<SelItem>, depth: i64, out: &mut Vec<String>) -> bool {
    let k = key_of(c);
    if k != "*" {
        if !out.contains(&k) {
            out.push(k);
        }
        return true;
    }
    if depth > 3 {
        return false;
    }
    for p in c.iter() {
        if p.t != "pseudo" || (p.n != "is" && p.n != "where") || p.list.is_empty() {
            continue;
        }
        let n = out.len();
        let mut ok = true;
        for y in p.list.iter() {
            if ok && !subject_keys(&y.parts[0].c, depth + 1, out) {
                ok = false;
            }
        }
        if ok {
            return true;
        }
        out.truncate(n);
    }
    false
}

fn name_byte(b: u8) -> bool {
    (b >= 97 && b <= 122) || (b >= 65 && b <= 90) || (b >= 48 && b <= 57) || b == 45 || b == 95 || b >= 128
}

/// a selector list's text with its escapes and names as _, "" when it has
/// what webapi.js sheetReach reads the names of (:has(), + and ~, ` of `)
fn shape(t: &str) -> String {
    let b = bytes(t);
    let n = b.len();
    let mut out = String::new();
    let mut i = 0;
    // (the last character was a colon, not an escaped one)
    let mut colon = false;
    while i < n {
        let c = b[i];
        if c == 43 || c == 126 {
            return String::new();
        }
        if !name_byte(c) && !(c == 92 && i + 1 < n) {
            out.push_str(&t[i..i + 1]);
            colon = c == 58;
            i += 1;
            continue;
        }
        // (an escape is a name's _; the letters of a pseudo-class are
        // ASCII, 40 at most; only it and a word of two are read)
        let s = i;
        let mut w = String::new();
        let mut c0 = 0;
        while i < n && (name_byte(b[i]) || (b[i] == 92 && i + 1 < n)) {
            let esc = b[i] == 92;
            if colon && c0 < 40 && (esc || b[i] < 128) {
                w.push_str(if esc { "_" } else { &t[i..i + 1] });
            }
            c0 += 1;
            i = if esc { esc_end(&b, i) } else { i + 1 };
        }
        if (i - s == 2 && (b[s] == 111 || b[s] == 79) && (b[s + 1] == 102 || b[s + 1] == 70)) || (colon && w.to_lowercase() == "has") {
            return String::new();
        }
        if colon {
            out.push_str(&w);
        } else {
            out.push('_');
        }
        colon = false;
    }
    out
}

/// where the escape at b[i] ends: a backslash and a character, or up to six
/// hex digits and a space
fn esc_end(b: &Vec<u8>, i: usize) -> usize {
    let n = b.len();
    let mut k = i + 1;
    while k < n && k < i + 7 && ((b[k] >= 48 && b[k] <= 57) || (b[k] >= 97 && b[k] <= 102) || (b[k] >= 65 && b[k] <= 70)) {
        k += 1;
    }
    if k == i + 1 {
        return k + 1;
    }
    if k < n && (b[k] == 32 || (b[k] >= 9 && b[k] <= 13)) {
        return k + 1;
    }
    k
}

/// how webapi.js expandShorthand takes a declaration: 0 as it is, 1 one to
/// four values for four sides, 2 one or two for two names, 3 left to it
pub fn expand_kind(n: &str, v: &str) -> i64 {
    let k = shorthand_kind(n);
    if k == 0 || n == "list-style" {
        return k;
    }
    // (its parts are known once var() is substituted)
    if v.contains("var(") {
        return 0;
    }
    k
}

fn shorthand_kind(n: &str) -> i64 {
    if n == "margin" || n == "padding" || n == "inset" || n == "border-width" || n == "border-style" || n == "border-color" {
        return 1;
    }
    if n == "gap" || n == "grid-gap" || n == "overflow" || n == "place-items" || n == "place-content" || n == "place-self" {
        return 2;
    }
    if n == "margin-inline" || n == "margin-block" || n == "padding-inline" || n == "padding-block" || n == "inset-inline" || n == "inset-block" {
        return 2;
    }
    if n == "border" || n == "border-top" || n == "border-right" || n == "border-bottom" || n == "border-left" || n == "border-radius" || n == "flex" || n == "flex-flow" || n == "grid-row-gap" || n == "grid-column-gap" || n == "grid-template" || n == "grid" || n == "outline" || n == "list-style" || n == "font" || n == "background" {
        return 3;
    }
    if n.starts_with("margin-inline-") || n.starts_with("margin-block-") || n.starts_with("padding-inline-") || n.starts_with("padding-block-") || n.starts_with("inset-inline-") || n.starts_with("inset-block-") {
        // (a side's own name is no shorthand; `margin-inline-width` is none
        // in CSS, and webapi.js's to read)
        return if n.ends_with("-start") || n.ends_with("-end") { 0 } else { 3 };
    }
    if n.starts_with("border-inline") || n.starts_with("border-block") {
        return if n.contains("-start-") || n.contains("-end-") { 0 } else { 3 };
    }
    0
}

/// the longhands of a declaration of kind 1 or 2, with their values (a part
/// with no value is left out)
pub fn expand_sides(n: &str, v: &str, kind: i64) -> Vec<(String, String)> {
    let p = split_value(v);
    let mut out: Vec<(String, String)> = Vec::new();
    if kind == 2 {
        let two = if n == "overflow" {
            ["overflow-x".to_string(), "overflow-y".to_string()]
        } else if n == "place-items" {
            ["align-items".to_string(), "justify-items".to_string()]
        } else if n == "place-content" {
            ["align-content".to_string(), "justify-content".to_string()]
        } else if n == "place-self" {
            ["align-self".to_string(), "justify-self".to_string()]
        } else if n == "gap" || n == "grid-gap" {
            ["row-gap".to_string(), "column-gap".to_string()]
        } else {
            [format!("{}-start", n), format!("{}-end", n)]
        };
        if !p.is_empty() {
            out.push((two[0].clone(), p[0].clone()));
            out.push((two[1].clone(), if p.len() > 1 { p[1].clone() } else { p[0].clone() }));
        }
        return out;
    }
    let sides = ["top", "right", "bottom", "left"];
    let mut i = 0;
    while i < 4 {
        let k = if p.len() == 1 {
            0
        } else if p.len() == 2 {
            i % 2
        } else if p.len() == 3 && i == 3 {
            1
        } else {
            i
        };
        if k < p.len() {
            let nm = if n == "inset" {
                sides[i].to_string()
            } else if n == "margin" || n == "padding" {
                format!("{}-{}", n, sides[i])
            } else {
                format!("border-{}-{}", sides[i], &n[7..])
            };
            out.push((nm, p[k].clone()));
        }
        i += 1;
    }
    out
}
