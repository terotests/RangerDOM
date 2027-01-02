//! The text a box shows when it is not the page's own as it stands
//! (webapi.js smallCapsText, transformed, pseudoBox's content with its
//! counters and quotes, fmtCounter), and the pictures a box without text
//! is drawn as (maskBackground, borderPicture, insetFill).

use crate::dom_tree::{is_nan, js_num, js_round, parse_float};
use ranger::cell::RefCell;
use rangerdom_json::JsonValue;
use std::rc::Rc;

// ---- names and values of a style, side by side

pub fn st_get(names: &Vec<String>, vals: &Vec<String>, n: &str) -> String {
    let mut i = 0;
    while i < names.len() {
        if names[i] == n {
            return vals[i].clone();
        }
        i += 1;
    }
    String::new()
}

pub fn st_put(names: &mut Vec<String>, vals: &mut Vec<String>, n: &str, v: String) {
    let mut i = 0;
    while i < names.len() {
        if names[i] == n {
            vals[i] = v;
            return;
        }
        i += 1;
    }
    names.push(n.to_string());
    vals.push(v);
}

pub fn st_del(names: &mut Vec<String>, vals: &mut Vec<String>, n: &str) {
    let mut i = 0;
    while i < names.len() {
        if names[i] == n {
            names.remove(i);
            vals.remove(i);
            return;
        }
        i += 1;
    }
}

// ---- text

fn is_mark(c: char) -> bool {
    let n = c as i64;
    n >= 0x300 && n <= 0x36f
}

/// webapi.js transformed: a text as text-transform draws it
pub fn transformed(t: &str, tt: &str) -> String {
    if tt.is_empty() || tt == "none" {
        return t.to_string();
    }
    let mut out = String::new();
    if tt.contains("uppercase") {
        for c in t.chars() {
            out.push_str(c.to_uppercase().to_string().as_str());
        }
    } else if tt.contains("lowercase") {
        for c in t.chars() {
            out.push_str(c.to_lowercase().to_string().as_str());
        }
    } else if tt.contains("capitalize") {
        let mut word = false;
        for c in t.chars() {
            let letter = c.is_alphabetic();
            if letter && !word {
                out.push_str(c.to_uppercase().to_string().as_str());
            } else {
                out.push(c);
            }
            word = letter || c.is_numeric() || is_mark(c) || c == '\'' || c == '\u{2019}' || c == '_';
        }
    } else {
        out = t.to_string();
    }
    if tt.contains("full-width") {
        let mut w = String::new();
        for c in out.chars() {
            let n = c as i64;
            if n == 32 {
                w.push('\u{3000}');
            } else if n >= 0x21 && n <= 0x7e {
                w.push(char::from_u32((n + 0xfee0) as u32).unwrap());
            } else {
                w.push(c);
            }
        }
        out = w;
    }
    out
}

pub fn text_node(id: String, t: String) -> Rc<RefCell<JsonValue>> {
    let o = JsonValue::mkObj();
    o.borrow_mut().put("i", JsonValue::mkStr(id));
    o.borrow_mut().put("x", JsonValue::mkStr(t));
    o
}

pub fn box_node(id: Rc<RefCell<JsonValue>>, tag: &str, display: &str, kids: Vec<Rc<RefCell<JsonValue>>>) -> Rc<RefCell<JsonValue>> {
    let o = JsonValue::mkObj();
    o.borrow_mut().put("i", id);
    o.borrow_mut().put("t", JsonValue::mkStr(tag.to_string()));
    let s = JsonValue::mkObj();
    if !display.is_empty() {
        s.borrow_mut().put("display", JsonValue::mkStr(display.to_string()));
    }
    o.borrow_mut().put("s", s);
    if !kids.is_empty() {
        let arr = JsonValue::mkArr();
        arr.borrow_mut().items = kids;
        o.borrow_mut().put("c", arr);
    }
    o
}

/// webapi.js preLineParts: a text with forced breaks, its spaces around
/// them gone
pub fn pre_line(id: &str, t: &str) -> Vec<Rc<RefCell<JsonValue>>> {
    let mut out: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
    let lines: Vec<&str> = t.split('\n').collect();
    let n = lines.len();
    let mut i = 0;
    while i < n {
        let mut l = lines[i].to_string();
        while i > 0 && (l.starts_with(' ') || l.starts_with('\t')) {
            l = l[1..].to_string();
        }
        while i + 1 < n && (l.ends_with(' ') || l.ends_with('\t')) {
            l = l[0..l.len() - 1].to_string();
        }
        if i > 0 {
            out.push(box_node(JsonValue::mkStr(format!("{}pl{}", id, i)), "br", "", Vec::new()));
        }
        if !l.is_empty() {
            out.push(text_node(format!("{}px{}", id, i), l));
        }
        i += 1;
    }
    out
}

fn is_small(c: char) -> bool {
    c.is_alphabetic() && c.to_uppercase().to_string() != c.to_string()
}

pub fn has_small(t: &str) -> bool {
    for c in t.chars() {
        if is_small(c) {
            return true;
        }
    }
    false
}

/// webapi.js smallCapsText: lower-case letters as capitals at 0.7 of the
/// size
pub fn small_caps(id: &str, t: &str, px: f64) -> Vec<Rc<RefCell<JsonValue>>> {
    let mut out: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
    let mut run = String::new();
    let mut small = false;
    let mut k = 0;
    for c in t.chars() {
        let s = is_small(c);
        if s != small && !run.is_empty() {
            out.push(caps_part(id, k, &run, small, px));
            k += 1;
            run = String::new();
        }
        small = s;
        run.push(c);
    }
    if !run.is_empty() {
        out.push(caps_part(id, k, &run, small, px));
    }
    out
}

fn caps_part(id: &str, k: i64, t: &str, small: bool, px: f64) -> Rc<RefCell<JsonValue>> {
    let pid = format!("{}sc{}", id, k);
    if !small {
        return text_node(pid, t.to_string());
    }
    let kid = text_node(format!("{}t", pid), transformed(t, "uppercase"));
    let o = box_node(JsonValue::mkStr(pid), "span", "inline", vec![kid]);
    let s = o.borrow().get("s");
    s.borrow_mut().put("font-size", JsonValue::mkStr(format!("{}px", js_num(js_round(px * 0.7)))));
    o
}

fn is_punct(c: char) -> bool {
    let n = c as i64;
    if n < 128 {
        return (n >= 33 && n <= 47 && n != 36 && n != 43) || n == 58 || n == 59 || n == 63 || n == 64 || (n >= 91 && n <= 93) || n == 95 || n == 123 || n == 125;
    }
    n == 0xa1 || n == 0xa7 || n == 0xab || n == 0xb6 || n == 0xb7 || n == 0xbb || n == 0xbf || (n >= 0x2010 && n <= 0x2027) || (n >= 0x2030 && n <= 0x205e && n != 0x2044 && n != 0x2052) || (n >= 0x3001 && n <= 0x3003) || (n >= 0x3008 && n <= 0x3011) || (n >= 0x3014 && n <= 0x301f)
}

fn is_ws(c: char) -> bool {
    let n = c as i64;
    n == 32 || (n >= 9 && n <= 13) || n == 0xa0 || n == 0xfeff || n == 0x1680 || (n >= 0x2000 && n <= 0x200a) || n == 0x2028 || n == 0x2029 || n == 0x202f || n == 0x205f || n == 0x3000
}

pub fn no_text(t: &str) -> bool {
    for c in t.chars() {
        if !is_ws(c) {
            return false;
        }
    }
    true
}

/// the first letter of a text with the punctuation around it, or its first
/// word (a line that does not wrap: to its end), as webapi.js firstLetter
/// takes them; "" none
pub fn first_part(t: &str, line: bool, ws: &str) -> String {
    let cs: Vec<char> = t.chars().collect();
    let n = cs.len();
    let mut i = 0;
    if line {
        if ws == "nowrap" {
            return t.to_string();
        }
        if ws == "pre" {
            while i < n && cs[i] != '\n' {
                i += 1;
            }
        } else {
            while i < n && is_ws(cs[i]) {
                i += 1;
            }
            while i < n && !is_ws(cs[i]) {
                i += 1;
            }
        }
    } else {
        while i < n && is_ws(cs[i]) {
            i += 1;
        }
        while i < n && is_punct(cs[i]) {
            i += 1;
        }
        while i < n && is_ws(cs[i]) {
            i += 1;
        }
        if i >= n || is_punct(cs[i]) {
            return String::new();
        }
        i += 1;
        while i < n && is_punct(cs[i]) {
            i += 1;
        }
    }
    let mut out = String::new();
    let mut j = 0;
    while j < i {
        out.push(cs[j]);
        j += 1;
    }
    out
}

// ---- counters

/// the counters in scope, from the outermost in: name, value, the element
/// they end with
pub struct Counters {
    names: Vec<String>,
    vals: Vec<i64>,
    owners: Vec<i64>,
    pub quotes: i64,
}

impl Counters {
    pub fn new() -> Counters {
        Counters { names: Vec::new(), vals: Vec::new(), owners: Vec::new(), quotes: 0 }
    }
    fn last(&self, name: &str) -> i64 {
        let mut i = self.names.len();
        while i > 0 {
            i -= 1;
            if self.names[i] == name {
                return i as i64;
            }
        }
        -1
    }
    fn open(&mut self, name: &str, v: i64, owner: i64) {
        self.names.push(name.to_string());
        self.vals.push(v);
        self.owners.push(owner);
    }
    /// (one used with none in scope is reset to 0 there)
    fn at(&mut self, name: &str, owner: i64) -> usize {
        let i = self.last(name);
        if i >= 0 {
            return i as usize;
        }
        self.open(name, 0, owner);
        self.names.len() - 1
    }
    /// webapi.js ctrApply's reset and increment
    pub fn apply(&mut self, reset: &str, inc: &str, owner: i64) {
        for p in ctr_pairs(reset, 0).iter() {
            let i = self.last(&p.0);
            if i >= 0 && self.owners[i as usize] == owner {
                self.vals[i as usize] = p.1;
            } else {
                self.open(&p.0, p.1, owner);
            }
        }
        for p in ctr_pairs(inc, 1).iter() {
            let i = self.at(&p.0, owner);
            self.vals[i] = self.vals[i] + p.1;
        }
    }
    pub fn leave(&mut self, owner: i64) {
        let mut i = self.names.len();
        while i > 0 {
            i -= 1;
            if self.owners[i] == owner {
                self.names.remove(i);
                self.vals.remove(i);
                self.owners.remove(i);
            }
        }
    }
    pub fn one(&mut self, name: &str, style: &str, owner: i64) -> String {
        let i = self.at(name, owner);
        fmt_counter(self.vals[i], style)
    }
    pub fn all(&mut self, name: &str, sep: &str, style: &str, owner: i64) -> String {
        self.at(name, owner);
        let mut out = String::new();
        let mut any = false;
        let mut i = 0;
        while i < self.names.len() {
            if self.names[i] == name {
                if any {
                    out.push_str(sep);
                }
                any = true;
                out.push_str(&fmt_counter(self.vals[i], style));
            }
            i += 1;
        }
        out
    }
}

fn is_ctr_name(t: &str) -> bool {
    let cs: Vec<char> = t.chars().collect();
    let mut i = 0;
    if i < cs.len() && cs[i] == '-' {
        i += 1;
    }
    if i >= cs.len() || !(cs[i] == '_' || is_az(cs[i])) {
        return false;
    }
    while i < cs.len() {
        let c = cs[i];
        if !(c == '_' || c == '-' || is_az(c) || (c >= '0' && c <= '9')) {
            return false;
        }
        i += 1;
    }
    true
}

fn is_az(c: char) -> bool {
    (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z')
}

/// webapi.js ctrPairs
fn ctr_pairs(v: &str, dflt: i64) -> Vec<(String, i64)> {
    let mut out: Vec<(String, i64)> = Vec::new();
    let t: Vec<&str> = v.split_whitespace().collect();
    if t.is_empty() || t[0] == "none" {
        return out;
    }
    let mut i = 0;
    while i < t.len() {
        if !is_ctr_name(t[i]) {
            return Vec::new();
        }
        let mut n = dflt;
        let name = t[i].to_string();
        if i + 1 < t.len() && is_whole(t[i + 1]) {
            n = parse_float(t[i + 1]) as i64;
            i += 1;
        }
        out.push((name, n));
        i += 1;
    }
    out
}

fn is_whole(t: &str) -> bool {
    let mut n = 0;
    let mut i = 0;
    for b in t.bytes() {
        if b >= 48 && b <= 57 {
            n += 1;
        } else if i > 0 || (b != 43 && b != 45) {
            return false;
        }
        i += 1;
    }
    n > 0
}

/// whether a list has a word
pub fn has_word(v: &str, w: &str) -> bool {
    for t in v.split_whitespace() {
        if t == w {
            return true;
        }
    }
    false
}

fn roman(v0: i64) -> String {
    let mut v = v0;
    let mut out = String::new();
    let n: [i64; 13] = [1000, 900, 500, 400, 100, 90, 50, 40, 10, 9, 5, 4, 1];
    let t = ["m", "cm", "d", "cd", "c", "xc", "l", "xl", "x", "ix", "v", "iv", "i"];
    let mut i = 0;
    while i < 13 {
        while v >= n[i] {
            out.push_str(t[i]);
            v -= n[i];
        }
        i += 1;
    }
    out
}

fn alpha(v0: i64, base: i64, n: i64) -> String {
    let mut v = v0;
    let mut out = String::new();
    while v > 0 {
        v -= 1;
        // (the small Greek letters without the final sigma)
        let mut c = v % n;
        if n == 24 && c >= 17 {
            c += 1;
        }
        let ch = char::from_u32((base + c) as u32).unwrap();
        out = format!("{}{}", ch, out);
        v = v / n;
    }
    out
}

/// an additive system: its letters from 1, 10, 100 … up (nine of each)
fn additive(v0: i64, letters: &str) -> String {
    let cs: Vec<char> = letters.chars().collect();
    let mut v = v0;
    let mut out = String::new();
    let mut i = cs.len();
    while i > 0 {
        i -= 1;
        let mut n: i64 = (i % 9) as i64 + 1;
        let mut p = i / 9;
        while p > 0 {
            n *= 10;
            p -= 1;
        }
        if v >= n {
            out.push(cs[i]);
            v -= n;
        }
    }
    out
}

/// webapi.js fmtCounter
pub fn fmt_counter(v: i64, style0: &str) -> String {
    let style = if style0.is_empty() { "decimal".to_string() } else { style0.to_lowercase() };
    let s = style.as_str();
    match s {
        "none" => return String::new(),
        "disc" => return "\u{2022}".to_string(),
        "circle" => return "\u{25e6}".to_string(),
        "square" => return "\u{25aa}".to_string(),
        "decimal-leading-zero" => {
            let a = if v < 0 { 0 - v } else { v };
            return format!("{}{}{}", if v < 0 { "-" } else { "" }, if a < 10 { "0" } else { "" }, a);
        }
        _ => {}
    }
    if v > 0 {
        if v < 4000 && s == "lower-roman" {
            return roman(v);
        }
        if v < 4000 && s == "upper-roman" {
            return roman(v).to_uppercase();
        }
        if s == "lower-alpha" || s == "lower-latin" {
            return alpha(v, 97, 26);
        }
        if s == "upper-alpha" || s == "upper-latin" {
            return alpha(v, 65, 26);
        }
        if s == "lower-greek" {
            return alpha(v, 0x3b1, 24);
        }
        if s == "georgian" && v <= 19999 {
            let ten = v >= 10000;
            let r = additive(if ten { v - 10000 } else { v }, "აბგდევზჱთიკლმნჲოპჟრსტჳფქღყშჩცძწჭხჴჯჰ");
            return if ten { format!("ჵ{}", r) } else { r };
        }
        if (s == "armenian" || s == "upper-armenian") && v <= 9999 {
            return additive(v, "ԱԲԳԴԵԶԷԸԹԺԻԼԽԾԿՀՁՂՃՄՅՆՇՈՉՊՋՌՍՎՏՐՑՒՓՔ");
        }
        if s == "lower-armenian" && v <= 9999 {
            return additive(v, "աբգդեզէըթժիլխծկհձղճմյնշոչպջռսվտրցւփք");
        }
    }
    v.to_string()
}

/// a quotes value as its marks, open and close by turns (auto: the curly
/// ones)
fn quote_marks(v0: &str) -> Vec<String> {
    let v = v0.trim();
    let mut out: Vec<String> = Vec::new();
    if v == "none" {
        return out;
    }
    if v.is_empty() || v == "auto" || v == "initial" {
        return vec!["\u{201c}".to_string(), "\u{201d}".to_string(), "\u{2018}".to_string(), "\u{2019}".to_string()];
    }
    let cs: Vec<char> = v.chars().collect();
    let mut i: i64 = 0;
    while i < cs.len() as i64 {
        let q = cs[i as usize];
        if q == '"' || q == '\'' {
            let mut t = String::new();
            i = read_string(&cs, i, &mut t);
            if i < 0 {
                break;
            }
            out.push(t);
        } else {
            i += 1;
        }
    }
    if out.len() % 2 == 1 {
        out.pop();
    }
    out
}

fn hex_of(c: char) -> i64 {
    let n = c as i64;
    if n >= 48 && n <= 57 {
        return n - 48;
    }
    if n >= 97 && n <= 102 {
        return n - 87;
    }
    if n >= 65 && n <= 70 {
        return n - 55;
    }
    -1
}

/// the string at i into out (its escapes read), what is after it; -1 when
/// it does not end
fn read_string(cs: &Vec<char>, i0: i64, out: &mut String) -> i64 {
    let n = cs.len();
    let mut i = i0 as usize;
    let q = cs[i];
    i += 1;
    while i < n && cs[i] != q {
        if cs[i] != '\\' {
            out.push(cs[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i >= n {
            return -1;
        }
        let mut v: i64 = 0;
        let mut k = 0;
        while k < 6 && i < n && hex_of(cs[i]) >= 0 {
            v = v * 16 + hex_of(cs[i]);
            i += 1;
            k += 1;
        }
        if k == 0 {
            out.push(cs[i]);
            i += 1;
            continue;
        }
        if i < n && is_ws(cs[i]) {
            i += 1;
        }
        if v > 0 && v <= 0x10ffff && !(v >= 0xd800 && v < 0xe000) {
            out.push(char::from_u32(v as u32).unwrap());
        }
    }
    if i >= n {
        return -1;
    }
    (i + 1) as i64
}

/// a piece of a content value: kind 0 a string, 1 attr(), 2 counter(),
/// 3 counters(), 4 open-quote, 5 close-quote, 6 and 7 the no- ones
pub struct Piece {
    pub kind: i64,
    pub text: String,
    pub sep: String,
    pub style: String,
}

/// the pieces of a content value, in its order; what is none of them is
/// left out (pseudoBox)
pub fn content_pieces(v: &str) -> Vec<Piece> {
    let cs: Vec<char> = v.chars().collect();
    let n = cs.len();
    let mut out: Vec<Piece> = Vec::new();
    let mut i = 0;
    while i < n {
        let c = cs[i];
        if c == '"' || c == '\'' {
            let mut t = String::new();
            let e = read_string(&cs, i as i64, &mut t);
            if e < 0 {
                i += 1;
                continue;
            }
            out.push(Piece { kind: 0, text: t, sep: String::new(), style: String::new() });
            i = e as usize;
            continue;
        }
        if !is_az(c) && c != '-' && c != '_' {
            i += 1;
            continue;
        }
        let mut w = String::new();
        while i < n && (is_az(cs[i]) || cs[i] == '-' || cs[i] == '_' || hex_of(cs[i]) >= 0) {
            w.push(cs[i]);
            i += 1;
        }
        let q = match w.as_str() {
            "open-quote" => 4,
            "close-quote" => 5,
            "no-open-quote" => 6,
            "no-close-quote" => 7,
            _ => 0,
        };
        if q != 0 {
            out.push(Piece { kind: q, text: String::new(), sep: String::new(), style: String::new() });
            continue;
        }
        if i >= n || cs[i] != '(' {
            continue;
        }
        // its arguments (a string's commas and brackets are its own)
        i += 1;
        let mut args: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut sep = String::new();
        let mut depth = 0;
        while i < n && (cs[i] != ')' || depth > 0) {
            if cs[i] == '"' || cs[i] == '\'' {
                let mut t = String::new();
                let e = read_string(&cs, i as i64, &mut t);
                if e < 0 {
                    i = n;
                    break;
                }
                sep = t;
                i = e as usize;
                continue;
            }
            if cs[i] == '(' {
                depth += 1;
            }
            if cs[i] == ')' {
                depth -= 1;
            }
            if cs[i] == ',' && depth == 0 {
                args.push(cur.clone());
                cur = String::new();
            } else {
                cur.push(cs[i]);
            }
            i += 1;
        }
        i += 1;
        args.push(cur);
        let name = args[0].trim().to_string();
        let na = args.len();
        if w == "attr" && na == 1 {
            out.push(Piece { kind: 1, text: name, sep: String::new(), style: String::new() });
        } else if w == "counter" && na < 3 {
            out.push(Piece { kind: 2, text: name, sep: String::new(), style: if na > 1 { args[1].trim().to_string() } else { "decimal".to_string() } });
        } else if w == "counters" && na > 1 && na < 4 {
            out.push(Piece { kind: 3, text: name, sep, style: if na > 2 { args[2].trim().to_string() } else { "decimal".to_string() } });
        }
    }
    out
}

/// whether the pieces depend on what came before them in the page
pub fn counts(ps: &Vec<Piece>) -> bool {
    for p in ps.iter() {
        if p.kind > 1 {
            return true;
        }
    }
    false
}

/// the mark of an open or a close quote, by the quotes around it
pub fn quote_mark(c: &mut Counters, kind: i64, quotes: &str) -> String {
    let open = kind == 4 || kind == 6;
    if !open {
        if c.quotes <= 0 {
            return String::new();
        }
        c.quotes -= 1;
    }
    let d = c.quotes;
    if open {
        c.quotes += 1;
    }
    if kind > 5 {
        return String::new();
    }
    let m = quote_marks(quotes);
    let pairs = (m.len() / 2) as i64;
    if pairs == 0 {
        return String::new();
    }
    let k = if d < pairs { d } else { pairs - 1 };
    m[(k * 2 + (if open { 0 } else { 1 })) as usize].clone()
}

// ---- pictures

fn is_unreserved(b: u8) -> bool {
    (b >= 48 && b <= 57) || (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || b == 45 || b == 95 || b == 46 || b == 33 || b == 126 || b == 42 || b == 39 || b == 40 || b == 41
}

fn hex2(n: i64, up: bool) -> String {
    let d = if up { "0123456789ABCDEF" } else { "0123456789abcdef" };
    let a = (n / 16) as usize;
    let b = (n % 16) as usize;
    format!("{}{}", &d[a..a + 1], &d[b..b + 1])
}

/// encodeURIComponent
pub fn encode_uri(t: &str) -> String {
    let mut out = String::new();
    for b in t.bytes() {
        if is_unreserved(b) {
            out.push(b as char);
        } else {
            out.push('%');
            out.push_str(&hex2(b as i64, true));
        }
    }
    out
}

/// decodeURIComponent ("" for one that is not well formed)
fn decode_uri(t: &str) -> String {
    let cs: Vec<char> = t.chars().collect();
    let n = cs.len();
    let mut out = String::new();
    let mut i = 0;
    while i < n {
        if cs[i] != '%' {
            out.push(cs[i]);
            i += 1;
            continue;
        }
        let b = hex_at(&cs, i);
        if b < 0 {
            return String::new();
        }
        i += 3;
        if b < 128 {
            out.push(char::from_u32(b as u32).unwrap());
            continue;
        }
        let more = if b >= 0xf0 { 3 } else if b >= 0xe0 { 2 } else if b >= 0xc0 { 1 } else { 0 };
        if more == 0 {
            return String::new();
        }
        let mut cp = if more == 3 { b - 0xf0 } else if more == 2 { b - 0xe0 } else { b - 0xc0 };
        let mut k = 0;
        while k < more {
            let c = hex_at(&cs, i);
            if c < 128 || c > 191 {
                return String::new();
            }
            cp = cp * 64 + (c - 128);
            i += 3;
            k += 1;
        }
        if cp > 0x10ffff || (cp >= 0xd800 && cp < 0xe000) {
            return String::new();
        }
        out.push(char::from_u32(cp as u32).unwrap());
    }
    out
}

fn hex_at(cs: &Vec<char>, i: usize) -> i64 {
    if i + 2 >= cs.len() || cs[i] != '%' {
        return -1;
    }
    let a = hex_of(cs[i + 1]);
    let b = hex_of(cs[i + 2]);
    if a < 0 || b < 0 {
        return -1;
    }
    a * 16 + b
}

/// atob: each byte as a character of that number
fn from_base64(t: &str) -> String {
    let mut out = String::new();
    let mut acc: i64 = 0;
    let mut bits = 0;
    for b in t.bytes() {
        let v: i64 = if b >= 65 && b <= 90 {
            b as i64 - 65
        } else if b >= 97 && b <= 122 {
            b as i64 - 71
        } else if b >= 48 && b <= 57 {
            b as i64 + 4
        } else if b == 43 {
            62
        } else if b == 47 {
            63
        } else if b == 61 {
            break;
        } else if b == 32 || (b >= 9 && b <= 13) {
            continue;
        } else {
            return String::new();
        };
        acc = acc * 64 + v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            let p: i64 = if bits == 0 { 1 } else if bits == 2 { 4 } else { 16 };
            out.push(char::from_u32((acc / p) as u32).unwrap());
            acc = acc % p;
        }
    }
    out
}

fn is_word_char(c: char) -> bool {
    is_az(c) || c == '_' || (c >= '0' && c <= '9')
}

fn word_at(cs: &Vec<char>, i: usize, w: &str) -> bool {
    let ws: Vec<char> = w.chars().collect();
    if i + ws.len() > cs.len() {
        return false;
    }
    let mut k = 0;
    while k < ws.len() {
        let mut n = cs[i + k] as i64;
        if n >= 65 && n <= 90 {
            n += 32;
        }
        if n != ws[k] as i64 {
            return false;
        }
        k += 1;
    }
    true
}

fn paint_word(cs: &Vec<char>, i: usize) -> usize {
    if i > 0 && is_word_char(cs[i - 1]) {
        return 0;
    }
    if word_at(cs, i, "fill") {
        return 4;
    }
    if word_at(cs, i, "stroke") {
        return 6;
    }
    if word_at(cs, i, "stop-color") {
        return 10;
    }
    0
}

/// every colour an SVG paints (attributes, then declarations) as col: a
/// mask takes only its alpha
fn recolor(svg: &str, col: &str, decl: bool) -> String {
    let cs: Vec<char> = svg.chars().collect();
    let n = cs.len();
    let mut out = String::new();
    let mut i = 0;
    while i < n {
        let w = paint_word(&cs, i);
        if w == 0 {
            out.push(cs[i]);
            i += 1;
            continue;
        }
        let mut j = i + w;
        while j < n && is_ws(cs[j]) {
            j += 1;
        }
        let mut end = 0;
        if j < n && cs[j] == (if decl { ':' } else { '=' }) {
            j += 1;
            let v0 = j;
            while j < n && is_ws(cs[j]) {
                j += 1;
            }
            if decl {
                let none = word_at(&cs, j, "none");
                // (none after a space is taken all the same)
                if !none || j > v0 {
                    let mut e = j;
                    while e < n && cs[e] != ';' && cs[e] != '"' && cs[e] != '\'' && cs[e] != '}' {
                        e += 1;
                    }
                    if e > v0 {
                        end = e;
                    }
                }
            } else if j < n && (cs[j] == '"' || cs[j] == '\'') {
                let q = cs[j];
                let mut e = j + 1;
                while e < n && cs[e] != '"' && cs[e] != '\'' {
                    e += 1;
                }
                let none = word_at(&cs, j + 1, "none") && e == j + 5;
                if e < n && cs[e] == q && !none {
                    end = e + 1;
                }
            }
        }
        if end == 0 {
            out.push(cs[i]);
            i += 1;
            continue;
        }
        let mut k = 0;
        while k < w {
            out.push(cs[i + k]);
            k += 1;
        }
        if decl {
            out.push(':');
            out.push_str(col);
        } else {
            out.push_str("=\"");
            out.push_str(col);
            out.push('"');
        }
        i = end;
    }
    out
}

/// the URL of url(…), "" when v is not one alone
fn url_of(v0: &str) -> String {
    let v = v0.trim();
    if v.len() < 6 || v[0..4].to_lowercase() != "url(" || !v.ends_with(')') {
        return String::new();
    }
    let b = v[4..v.len() - 1].trim();
    if b.len() > 1 && (b.starts_with('"') || b.starts_with('\'')) {
        let q = if b.starts_with('"') { '"' } else { '\'' };
        if !b.ends_with(q) {
            return String::new();
        }
        let u = b[1..b.len() - 1].to_string();
        if u.contains(q) {
            return String::new();
        }
        return u;
    }
    if b.contains(')') || b.contains('"') || b.contains('\'') || b.contains('(') {
        return String::new();
    }
    b.to_string()
}

/// a URL that stands as it is when it is resolved
fn is_plain_url(u: &str) -> bool {
    let rest = if u.starts_with("https://") {
        u[8..].to_string()
    } else if u.starts_with("http://") {
        u[7..].to_string()
    } else {
        return false;
    };
    let slash = match rest.find('/') {
        Some(x) => x,
        None => return false,
    };
    for b in rest[0..slash].bytes() {
        if !((b >= 97 && b <= 122) || (b >= 48 && b <= 57) || b == 45 || b == 46) {
            return false;
        }
    }
    for b in rest.bytes() {
        if !(is_unreserved(b) || b == 47 || b == 37 || b == 63 || b == 61 || b == 38 || b == 43 || b == 44 || b == 64 || b == 58 || b == 59 || b == 35) {
            return false;
        }
    }
    !rest.contains("/.")
}

fn is_data_svg(u: &str) -> bool {
    u.len() > 18 && u[0..18].to_lowercase() == "data:image/svg+xml"
}

/// whether mask_background can tell what becomes of a mask of this value
pub fn mask_known(v: &str) -> bool {
    if v.is_empty() || v == "none" {
        return true;
    }
    let u = url_of(v);
    if u.is_empty() {
        // (no picture: a gradient, which draws no mask)
        return !v.trim().to_lowercase().starts_with("url(");
    }
    u.to_lowercase().starts_with("data:") || is_plain_url(&u)
}

/// webapi.js maskBackground: a box with a mask-image over its background
/// colour (rgb: the colour as numbers) is that picture in the colour
pub fn mask_background(names: &mut Vec<String>, vals: &mut Vec<String>, rgb: &Vec<f64>) -> bool {
    let mut mi = st_get(names, vals, "mask-image");
    if mi.is_empty() {
        mi = st_get(names, vals, "-webkit-mask-image");
    }
    let bg = st_get(names, vals, "background-color");
    if mi.is_empty() || mi == "none" || bg.is_empty() || bg == "transparent" || bg == "rgba(0, 0, 0, 0)" {
        return false;
    }
    let u = url_of(&mi);
    let pic = if is_data_svg(&u) {
        let comma = match u.find(',') {
            Some(x) => x,
            None => return false,
        };
        let body = u[comma + 1..].to_string();
        let mut svg = if u[0..comma].to_lowercase().ends_with(";base64") { from_base64(&body) } else { decode_uri(&body) };
        if svg.is_empty() {
            return false;
        }
        svg = recolor(&recolor(&svg, &bg, false), &bg, true);
        svg = fill_root(&svg, &bg);
        format!("data:image/svg+xml,{}", encode_uri(&svg))
    } else {
        if u.is_empty() || u.to_lowercase().starts_with("data:") || rgb.len() != 4 || !(rgb[3] > 0.0) {
            return false;
        }
        let mut h = String::new();
        let mut i = 0;
        while i < 4 {
            let x = js_round(if i == 3 { rgb[i] * 255.0 } else { rgb[i] });
            h.push_str(&hex2(if x < 0.0 { 0 } else if x > 255.0 { 255 } else { x as i64 }, false));
            i += 1;
        }
        let bare = match u.find('#') {
            Some(x) => u[0..x].to_string(),
            None => u.clone(),
        };
        format!("{}#evg-mask={}", bare, h)
    };
    st_del(names, vals, "background-color");
    st_put(names, vals, "background-image", format!("url(\"{}\")", pic));
    for k in ["position", "size", "repeat"].iter() {
        let mut v = st_get(names, vals, &format!("mask-{}", k));
        if v.is_empty() {
            v = st_get(names, vals, &format!("-webkit-mask-{}", k));
        }
        if !v.is_empty() {
            st_put(names, vals, &format!("background-{}", k), v);
        }
    }
    if st_get(names, vals, "background-repeat").is_empty() {
        st_put(names, vals, "background-repeat", "repeat".to_string());
    }
    true
}

/// the <svg> of a picture that gives no fill of its own filled with col
fn fill_root(svg: &str, col: &str) -> String {
    let cs: Vec<char> = svg.chars().collect();
    let n = cs.len();
    let mut i = 0;
    while i < n {
        if word_at(&cs, i, "<svg") && (i + 4 >= n || !is_word_char(cs[i + 4])) {
            let mut e = i + 4;
            let mut own = false;
            while e < n && cs[e] != '>' {
                if is_ws(cs[e]) && word_at(&cs, e + 1, "fill") {
                    let mut j = e + 5;
                    while j < n && is_ws(cs[j]) {
                        j += 1;
                    }
                    if j < n && cs[j] == '=' {
                        own = true;
                    }
                }
                e += 1;
            }
            if e >= n || own {
                return svg.to_string();
            }
            let mut out = String::new();
            let mut k = 0;
            while k < i {
                out.push(cs[k]);
                k += 1;
            }
            out.push_str(&format!("<svg fill=\"{}\"", col));
            k = i + 4;
            while k < n {
                out.push(cs[k]);
                k += 1;
            }
            return out;
        }
        i += 1;
    }
    svg.to_string()
}

fn is_clear(c: &str) -> bool {
    c == "transparent" || (c.starts_with("rgba(") && c.ends_with(')') && last_zero(c))
}

fn last_zero(c: &str) -> bool {
    let p: Vec<&str> = c.split(',').collect();
    p[p.len() - 1].trim() == "0)"
}

fn f3(x: f64) -> String {
    js_num(js_round(x * 1000.0) / 1000.0)
}

fn px_len(v: &str) -> f64 {
    if v.is_empty() || v == "auto" {
        return 0.0;
    }
    let n = parse_float(v);
    if is_nan(n) { 0.0 } else { n }
}

/// webapi.js borderPicture: an empty box drawn by its borders alone, some
/// sides transparent, as an SVG picture of the four sides ("" when it is
/// not such a box); its borders go, its size is theirs
pub fn border_picture(names: &mut Vec<String>, vals: &mut Vec<String>, color: &str) -> String {
    let sides = ["top", "right", "bottom", "left"];
    let mut w: Vec<f64> = Vec::new();
    let mut col: Vec<String> = Vec::new();
    let mut clear = 0;
    let mut shown = 0;
    let own = st_get(names, vals, "color");
    for k in sides.iter() {
        let st = st_get(names, vals, &format!("border-{}-style", k));
        let bw = px_len(&st_get(names, vals, &format!("border-{}-width", k)));
        let on = !st.is_empty() && st != "none" && st != "hidden" && bw != 0.0;
        w.push(if on { bw } else { 0.0 });
        let mut c = st_get(names, vals, &format!("border-{}-color", k));
        if c.is_empty() {
            c = if !own.is_empty() { own.clone() } else if !color.is_empty() { color.to_string() } else { "rgb(0, 0, 0)".to_string() };
        }
        if on {
            if st != "solid" {
                return String::new();
            }
            if is_clear(&c) {
                clear += 1;
            } else {
                shown += 1;
            }
        }
        col.push(c);
    }
    if clear == 0 || shown == 0 {
        return String::new();
    }
    let bg = st_get(names, vals, "background-color");
    if px_len(&st_get(names, vals, "width")) != 0.0 || px_len(&st_get(names, vals, "height")) != 0.0 || (!bg.is_empty() && bg != "transparent" && bg != "rgba(0, 0, 0, 0)") {
        return String::new();
    }
    let (t, r, b, l) = (w[0], w[1], w[2], w[3]);
    let ww = l + r;
    let hh = t + b;
    if ww <= 0.0 || hh <= 0.0 {
        return String::new();
    }
    let pts: Vec<Vec<f64>> = vec![
        vec![0.0, 0.0, ww, 0.0, ww - r, t, l, t],
        vec![ww, 0.0, ww, hh, ww - r, hh - b, ww - r, t],
        vec![0.0, hh, ww, hh, ww - r, hh - b, l, hh - b],
        vec![0.0, 0.0, 0.0, hh, l, hh - b, l, t],
    ];
    let mut svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">", f3(ww), f3(hh), f3(ww), f3(hh));
    let mut i = 0;
    while i < 4 {
        if w[i] != 0.0 && !is_clear(&col[i]) {
            let p = &pts[i];
            svg.push_str(&format!("<polygon fill=\"{}\" points=\"{},{} {},{} {},{} {},{}\"/>", col[i], f3(p[0]), f3(p[1]), f3(p[2]), f3(p[3]), f3(p[4]), f3(p[5]), f3(p[6]), f3(p[7])));
        }
        i += 1;
    }
    svg.push_str("</svg>");
    for k in sides.iter() {
        st_del(names, vals, &format!("border-{}-width", k));
        st_del(names, vals, &format!("border-{}-style", k));
        st_del(names, vals, &format!("border-{}-color", k));
    }
    st_put(names, vals, "width", format!("{}px", f3(ww)));
    st_put(names, vals, "height", format!("{}px", f3(hh)));
    format!("data:image/svg+xml,{}", encode_uri(&svg))
}

/// webapi.js insetFill: whether an inset shadow's lengths are those of one
/// that fills the box (no offset, no blur, a spread past any box)
pub fn fills_box(lens: &Vec<String>) -> bool {
    if lens.len() != 4 {
        return false;
    }
    let mut i = 0;
    while i < 3 {
        let v = parse_float(&lens[i]);
        if !is_nan(v) && v != 0.0 {
            return false;
        }
        i += 1;
    }
    let s = parse_float(&lens[3]);
    !is_nan(s) && s >= 1000.0
}

/// a colour over another ([r, g, b, a], [] none)
pub fn color_over(c: &Vec<f64>, b0: &Vec<f64>) -> String {
    let b = if b0.len() == 4 { b0.clone() } else { vec![0.0, 0.0, 0.0, 0.0] };
    let a = c[3] + b[3] * (1.0 - c[3]);
    let mut m: Vec<String> = Vec::new();
    let mut k = 0;
    while k < 3 {
        m.push(js_num(js_round((c[k] * c[3] + b[k] * b[3] * (1.0 - c[3])) / a)));
        k += 1;
    }
    if a >= 1.0 {
        return format!("rgb({}, {}, {})", m[0], m[1], m[2]);
    }
    format!("rgba({}, {}, {}, {})", m[0], m[1], m[2], js_num(js_round(a * 1000.0) / 1000.0))
}
