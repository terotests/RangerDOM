// SPDX-License-Identifier: MIT
//! CssParse -- a page's style sheet read as webapi.js reads it
//! (parseSheetText, parseDeclarations, parseSelectorList), for webapi.js
//! through the host (`__hostSync`, a request `U+0001 S U+0001 C U+0001 text`,
//! DomStyle::call). The answer is the sheet as JSON, which webapi.js turns
//! into its CSSOM rules (rcssBuild) without reading the text itself:
//!
//!   [1, selectorText, [name, value, important, ...], selectors | 0]
//!                          a style rule: its declarations as
//!                          parseDeclarations gives them, and its selector
//!                          list as parseSelectorList and flatTop give it
//!                          (0: a selector of the list is invalid, the rule
//!                          matches nothing)
//!   [4, condition, [rules...], nested]
//!                          @media (nested 1: an @-rule inside a style
//!                          rule, which has no parentStyleSheet)
//!   [12, condition, ok, [rules...]]
//!                          @supports, ok: supportsCondition
//!   [2, type, layer, [rules...]]
//!                          @layer (18), @container, @scope, @document (0)
//!   [3, text, name, syntax, inherits, initial | null, register, init | null]
//!                          @property; register: webapi.js registers it
//!   [5, type, text, name]  any other @-rule with a block (font-face 5,
//!                          keyframes 7, 0)
//!   [6, url]               an @import's address
//!   [7, key, asks]         last, when DomStyle keeps the selectors (read)
//!
//! Each step is webapi.js's own, in the same order, so both give the same
//! rules (`__webdom.rcssCheck`). Strings are JavaScript's there and UTF-8
//! here: white space is JavaScript's (`\s`, trim), and a length compared
//! is of ASCII characters only.

use crate::css_keep::KeptSheet;
use crate::css_valid::CssValid;
use crate::dom_style::{selAsks, selFrom, KeyIndex, Sel};
use ranger::cell::RefCell;
use std::rc::Rc;

/// JavaScript's white space (`\s`, String.prototype.trim)
pub fn js_ws(c: char) -> bool {
    let u = c as u32;
    if u < 128 {
        return u == 32 || (u >= 9 && u <= 13);
    }
    u == 0xa0 || u == 0x1680 || (u >= 0x2000 && u <= 0x200a) || u == 0x2028 || u == 0x2029 || u == 0x202f || u == 0x205f || u == 0x3000 || u == 0xfeff
}

/// a line terminator (what `.` in a regular expression does not match)
fn line_term(c: char) -> bool {
    let u = c as u32;
    u == 10 || u == 13 || u == 0x2028 || u == 0x2029
}

/// a string's UTF-8 bytes, once: the scanners index them (a `&str`
/// indexed by Ranger's targets is converted at each call)
pub fn bytes(s: &str) -> Vec<u8> {
    s.as_bytes().to_vec()
}

/// the byte length of the character whose first byte is b[i]
fn clen(b: &Vec<u8>, i: usize) -> usize {
    let x = b[i];
    if x < 0x80 {
        1
    } else if x < 0xe0 {
        2
    } else if x < 0xf0 {
        3
    } else {
        4
    }
}

/// the code point whose UTF-8 starts at b[i]
fn cp_at(b: &Vec<u8>, i: usize) -> u32 {
    let x = b[i] as u32;
    let n = b.len();
    if x < 0x80 {
        return x;
    }
    if x < 0xe0 {
        if i + 1 >= n {
            return 0xfffd;
        }
        return ((x & 0x1f) << 6) | ((b[i + 1] as u32) & 0x3f);
    }
    if x < 0xf0 {
        if i + 2 >= n {
            return 0xfffd;
        }
        return ((x & 0x0f) << 12) | (((b[i + 1] as u32) & 0x3f) << 6) | ((b[i + 2] as u32) & 0x3f);
    }
    if i + 3 >= n {
        return 0xfffd;
    }
    ((x & 0x07) << 18) | (((b[i + 1] as u32) & 0x3f) << 12) | (((b[i + 2] as u32) & 0x3f) << 6) | ((b[i + 3] as u32) & 0x3f)
}

fn ws_u(u: u32) -> bool {
    if u < 128 {
        return u == 32 || (u >= 9 && u <= 13);
    }
    u == 0xa0 || u == 0x1680 || (u >= 0x2000 && u <= 0x200a) || u == 0x2028 || u == 0x2029 || u == 0x202f || u == 0x205f || u == 0x3000 || u == 0xfeff
}

fn lt_u(u: u32) -> bool {
    u == 10 || u == 13 || u == 0x2028 || u == 0x2029
}

/// the byte length of the JavaScript white space character at b[i], 0 if none
fn ws_len(b: &Vec<u8>, i: usize) -> usize {
    if i >= b.len() {
        return 0;
    }
    let x = b[i];
    if x < 128 {
        return if x == 32 || (x >= 9 && x <= 13) { 1 } else { 0 };
    }
    if ws_u(cp_at(b, i)) {
        clen(b, i)
    } else {
        0
    }
}

/// past the white space from i
fn skip_ws(b: &Vec<u8>, i: usize) -> usize {
    let mut k = i;
    loop {
        let w = ws_len(b, k);
        if w == 0 {
            return k;
        }
        k += w;
    }
}

/// where the character that ends at e (> 0) starts
fn prev_at(b: &Vec<u8>, e: usize) -> usize {
    let mut k = e - 1;
    while k > 0 && (b[k] & 0xc0) == 0x80 {
        k -= 1;
    }
    k
}

/// String.prototype.trim
pub fn js_trim(s: &str) -> String {
    let b = bytes(s);
    let n = b.len();
    let a = skip_ws(&b, 0);
    let mut e = n;
    while e > a {
        let k = prev_at(&b, e);
        if ws_len(&b, k) == 0 {
            break;
        }
        e = k;
    }
    if a == 0 && e == n {
        return s.to_string();
    }
    s[a..e].to_string()
}

/// ASCII letters lower case (JavaScript's toLowerCase for the words compared here)
fn lower(s: &str) -> String {
    s.to_lowercase()
}

fn is_digit(b: u8) -> bool {
    b >= 48 && b <= 57
}

fn is_alpha(b: u8) -> bool {
    (b >= 65 && b <= 90) || (b >= 97 && b <= 122)
}

/// [\w]: ASCII letters, digits, _
fn is_word(b: u8) -> bool {
    is_alpha(b) || is_digit(b) || b == 95
}

fn is_hex(b: u8) -> bool {
    is_digit(b) || (b >= 97 && b <= 102) || (b >= 65 && b <= 70)
}

/// b has p at byte i
fn starts_at(b: &Vec<u8>, i: usize, p: &str) -> bool {
    let pb = p.as_bytes();
    if i + pb.len() > b.len() {
        return false;
    }
    let mut k = 0;
    while k < pb.len() {
        if b[i + k] != pb[k] {
            return false;
        }
        k += 1;
    }
    true
}

/// b has p (lower case) at i, ASCII case ignored
fn at_ci(b: &Vec<u8>, i: usize, p: &str) -> bool {
    at_ci_b(b, i, &bytes(p))
}

fn at_ci_b(b: &Vec<u8>, i: usize, pb: &Vec<u8>) -> bool {
    if i + pb.len() > b.len() {
        return false;
    }
    let mut k = 0;
    while k < pb.len() {
        let mut x = b[i + k];
        if x >= 65 && x <= 90 {
            x += 32;
        }
        if x != pb[k] {
            return false;
        }
        k += 1;
    }
    true
}

/// `url(` at i, any case
fn url_at(b: &Vec<u8>, i: usize) -> bool {
    i + 4 <= b.len() && (b[i] | 32) == 117 && (b[i + 1] | 32) == 114 && (b[i + 2] | 32) == 108 && b[i + 3] == 40
}

/// /url\(/i.test(s)
fn has_url(s: &str) -> bool {
    let b = bytes(s);
    let mut i = 0;
    while i + 4 <= b.len() {
        if url_at(&b, i) {
            return true;
        }
        i += 1;
    }
    false
}

/// s has p (lower case) anywhere, ASCII case ignored
fn has_ci(s: &str, p: &str) -> bool {
    let b = bytes(s);
    let pb = bytes(p);
    let mut i = 0;
    while i + pb.len() <= b.len() {
        if at_ci_b(&b, i, &pb) {
            return true;
        }
        i += 1;
    }
    false
}

/// s starts with p (lower case), ASCII case ignored
fn starts_ci(s: &str, p: &str) -> bool {
    at_ci(&bytes(s), 0, p)
}

/// s is one of the words (lower case), ASCII case ignored
fn one_of(s: &str, words: &[&str]) -> bool {
    let l = s.to_ascii_lowercase();
    for w in words.iter() {
        if *w == l {
            return true;
        }
    }
    false
}

/// s starts with one of the words (lower case), ASCII case ignored
fn starts_one_of(s: &str, words: &[&str]) -> bool {
    for w in words.iter() {
        if starts_ci(s, w) {
            return true;
        }
    }
    false
}

/// the end of a string of JavaScript's pattern
/// `"(?:[^"\\]|\\.)*"` (or with ') at i, -1 when none starts there
fn js_string_end(b: &Vec<u8>, i: usize) -> i64 {
        let n = b.len();
    if i >= n {
        return -1;
    }
    let q = b[i];
    if q != 34 && q != 39 {
        return -1;
    }
    let mut k = i + 1;
    while k < n {
        let c = b[k];
        if c == q {
            return (k + 1) as i64;
        }
        if c == 92 {
            if k + 1 >= n || lt_u(cp_at(b, k + 1)) {
                return -1;
            }
            k += 1 + clen(b, k + 1);
            continue;
        }
        k += 1;
    }
    -1
}

/// s split at its quoted strings: the parts outside at even places, the
/// strings at odd ones (`s.split(/("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')/)`)
fn split_strings(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let bs = bytes(&s);
    let n = bs.len();
    let mut from = 0;
    let mut i = 0;
    while i < n {
        let b = bs[i];
        if b == 34 || b == 39 {
            let e = js_string_end(&bs, i);
            if e >= 0 {
                out.push(s[from..i].to_string());
                out.push(s[i..e as usize].to_string());
                i = e as usize;
                from = i;
                continue;
            }
        }
        i += 1;
    }
    out.push(s[from..].to_string());
    out
}

/// webapi.js unescapeIdent: CSS escapes as their characters
pub fn unescape_ident(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let bs = bytes(&s);
    let n = bs.len();
    let mut out = String::new();
    let mut from = 0;
    let mut i = 0;
    while i < n {
        if bs[i] != 92 {
            i += 1;
            continue;
        }
        if i + 1 >= n {
            break;
        }
        let b = bs[i + 1];
        if is_hex(b) {
            let mut k = i + 1;
            while k < n && k < i + 7 && is_hex(bs[k]) {
                k += 1;
            }
            let hex = &s[i + 1..k];
            let mut cp: u32 = 0;
            for ch in hex.chars() {
                let d = ch as u32;
                let v = if d >= 97 { d - 87 } else if d >= 65 { d - 55 } else { d - 48 };
                cp = cp * 16 + v;
            }
            // (\r\n or one white space after it is part of it)
            let mut e = k;
            if e + 1 < n && bs[e] == 13 && bs[e + 1] == 10 {
                e += 2;
            } else {
                e += ws_len(&bs, e);
            }
            out.push_str(&s[from..i]);
            let c = if cp == 0 || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff) { '\u{fffd}' } else { char::from_u32(cp).unwrap_or('\u{fffd}') };
            out.push(c);
            i = e;
            from = i;
            continue;
        }
        if b == 13 && i + 2 < n && bs[i + 2] == 10 {
            out.push_str(&s[from..i]);
            i += 3;
            from = i;
            continue;
        }
        if b == 10 || b == 13 || b == 12 {
            out.push_str(&s[from..i]);
            i += 2;
            from = i;
            continue;
        }
        let u = cp_at(&bs, i + 1);
        if lt_u(u) {
            // (U+2028, U+2029: the backslash stays)
            i += 1;
            continue;
        }
        out.push_str(&s[from..i]);
        let w = clen(&bs, i + 1);
        out.push_str(&s[i + 1..i + 1 + w]);
        i += 1 + w;
        from = i;
    }
    out.push_str(&s[from..]);
    out
}

/// JavaScript's parseFloat of s
pub fn js_float(s0: &str) -> f64 {
    let s = js_trim(s0);
    let bs = bytes(&s);
    let n = bs.len();
    let mut i = 0;
    if i < n && (bs[i] == 43 || bs[i] == 45) {
        i += 1;
    }
    if s[i..].starts_with("Infinity") {
        let z: f64 = 0.0;
        return if bs[0] == 45 { -1.0 / z } else { 1.0 / z };
    }
    let ds = i;
    while i < n && is_digit(bs[i]) {
        i += 1;
    }
    let mut digits = i > ds;
    if i < n && bs[i] == 46 {
        i += 1;
        let fs = i;
        while i < n && is_digit(bs[i]) {
            i += 1;
        }
        if i > fs {
            digits = true;
        }
    }
    if !digits {
        let z: f64 = 0.0;
        return z / z;
    }
    let mut end = i;
    if i < n && (bs[i] == 101 || bs[i] == 69) {
        let mut j = i + 1;
        if j < n && (bs[j] == 43 || bs[j] == 45) {
            j += 1;
        }
        let es = j;
        while j < n && is_digit(bs[j]) {
            j += 1;
        }
        if j > es {
            end = j;
        }
    }
    let t = &s[0..end];
    let t2 = if t.ends_with('.') { format!("{}0", t) } else { t.to_string() };
    let t3 = if t2.starts_with('.') {
        format!("0{}", t2)
    } else if t2.starts_with("-.") || t2.starts_with("+.") {
        format!("{}0{}", &t2[0..1], &t2[1..])
    } else {
        t2
    };
    let v: Option<f64> = t3.parse::<f64>().ok();
    if v.is_some() {
        v.unwrap()
    } else {
        let z: f64 = 0.0;
        z / z
    }
}

/// a number as JavaScript writes it (the integers parseNth gives)
fn js_num(v: f64) -> String {
    if v == 0.0 {
        return "0".to_string();
    }
    let t = v as i64;
    if (t as f64) == v && v < 1e18 && v > -1e18 {
        return format!("{}", t);
    }
    format!("{}", v)
}

/// the end of a number `[+-]?(\d+\.?\d*|\.\d+)` at i (i if none)
fn num_end(b: &Vec<u8>, i: usize, sign: bool) -> usize {
        let n = b.len();
    let mut k = i;
    if sign && k < n && (b[k] == 43 || b[k] == 45) {
        k += 1;
    }
    if k < n && is_digit(b[k]) {
        while k < n && is_digit(b[k]) {
            k += 1;
        }
        if k < n && b[k] == 46 {
            k += 1;
            while k < n && is_digit(b[k]) {
                k += 1;
            }
        }
        return k;
    }
    if k + 1 < n && b[k] == 46 && is_digit(b[k + 1]) {
        k += 1;
        while k < n && is_digit(b[k]) {
            k += 1;
        }
        return k;
    }
    i
}

/// from i to the end only ASCII letters (at least one)
fn letters_to_end(b: &Vec<u8>, i: usize) -> bool {
        if i >= b.len() {
        return false;
    }
    let mut k = i;
    while k < b.len() {
        if !is_alpha(b[k]) {
            return false;
        }
        k += 1;
    }
    true
}

/// /^[+-]?(\d+\.?\d*|\.\d+)([a-z]+|%)?$/i
fn is_dim(s: &str) -> bool {
    let bs = bytes(s);
    let e = num_end(&bs, 0, true);
    if e == 0 {
        return false;
    }
    if (e == 1) && (bs[0] == 43 || bs[0] == 45) {
        return false;
    }
    e == bs.len() || (e + 1 == bs.len() && bs[e] == 37) || letters_to_end(&bs, e)
}

/// webapi.js splitComma: at commas outside parentheses, each trimmed
pub fn split_comma(v: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if !v.contains(',') {
        out.push(js_trim(v));
        return out;
    }
    let bs = bytes(&v);
    let n = bs.len();
    let mut depth: i64 = 0;
    let mut start = 0;
    let mut i = 0;
    while i < n {
        let c = bs[i];
        if c == 40 {
            depth += 1;
        } else if c == 41 {
            depth -= 1;
        } else if c == 44 && depth == 0 {
            out.push(js_trim(&v[start..i]));
            start = i + 1;
        }
        i += 1;
    }
    out.push(js_trim(&v[start..]));
    out
}

/// webapi.js splitValue: at white space outside parentheses
pub fn split_value(v: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut depth: i64 = 0;
    let mut cur = String::new();
    for c in v.chars() {
        if c == '(' {
            depth += 1;
        }
        if c == ')' {
            depth -= 1;
        }
        if depth == 0 && js_ws(c) {
            if !cur.is_empty() {
                out.push(cur);
            }
            cur = String::new();
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// `s.trim().split(/\s+/)`
fn split_ws(v: &str) -> Vec<String> {
    let t = js_trim(v);
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut sp = false;
    for c in t.chars() {
        if js_ws(c) {
            sp = true;
            continue;
        }
        if sp {
            out.push(cur);
            cur = String::new();
            sp = false;
        }
        cur.push(c);
    }
    out.push(cur);
    out
}

/// webapi.js valueTokens: a value's top-level tokens (functions and
/// strings whole, `/` and `,` apart)
fn value_tokens(v: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let cs: Vec<char> = v.chars().collect();
    let mut cur = String::new();
    let mut depth: i64 = 0;
    let mut q: char = '\0';
    let mut inq = false;
    let mut i = 0;
    while i < cs.len() {
        let ch = cs[i];
        if inq {
            cur.push(ch);
            if ch == '\\' {
                i += 1;
                if i < cs.len() {
                    cur.push(cs[i]);
                }
            } else if ch == q {
                inq = false;
            }
            i += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            q = ch;
            inq = true;
            cur.push(ch);
            i += 1;
            continue;
        }
        if ch == '(' {
            depth += 1;
        }
        if ch == ')' {
            depth -= 1;
        }
        if depth == 0 && (js_ws(ch) || ch == '/' || ch == ',') {
            if !cur.is_empty() {
                out.push(cur);
            }
            cur = String::new();
            if ch == '/' || ch == ',' {
                out.push(ch.to_string());
            }
            i += 1;
            continue;
        }
        cur.push(ch);
        i += 1;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

// ---------------------------------------------------------------- values

const WIDE: [&str; 5] = ["inherit", "initial", "unset", "revert", "revert-layer"];

const NAMED: [&str; 149] = ["aliceblue", "antiquewhite", "aqua", "aquamarine", "azure", "beige", "bisque", "black", "blanchedalmond", "blue", "blueviolet", "brown", "burlywood", "cadetblue", "chartreuse", "chocolate", "coral", "cornflowerblue", "cornsilk", "crimson", "cyan", "darkblue", "darkcyan", "darkgoldenrod", "darkgray", "darkgreen", "darkgrey", "darkkhaki", "darkmagenta", "darkolivegreen", "darkorange", "darkorchid", "darkred", "darksalmon", "darkseagreen", "darkslateblue", "darkslategray", "darkslategrey", "darkturquoise", "darkviolet", "deeppink", "deepskyblue", "dimgray", "dimgrey", "dodgerblue", "firebrick", "floralwhite", "forestgreen", "fuchsia", "gainsboro", "ghostwhite", "gold", "goldenrod", "gray", "green", "greenyellow", "grey", "honeydew", "hotpink", "indianred", "indigo", "ivory", "khaki", "lavender", "lavenderblush", "lawngreen", "lemonchiffon", "lightblue", "lightcoral", "lightcyan", "lightgoldenrodyellow", "lightgray", "lightgreen", "lightgrey", "lightpink", "lightsalmon", "lightseagreen", "lightskyblue", "lightslategray", "lightslategrey", "lightsteelblue", "lightyellow", "lime", "limegreen", "linen", "magenta", "maroon", "mediumaquamarine", "mediumblue", "mediumorchid", "mediumpurple", "mediumseagreen", "mediumslateblue", "mediumspringgreen", "mediumturquoise", "mediumvioletred", "midnightblue", "mintcream", "mistyrose", "moccasin", "navajowhite", "navy", "oldlace", "olive", "olivedrab", "orange", "orangered", "orchid", "palegoldenrod", "palegreen", "paleturquoise", "palevioletred", "papayawhip", "peachpuff", "peru", "pink", "plum", "powderblue", "purple", "rebeccapurple", "red", "rosybrown", "royalblue", "saddlebrown", "salmon", "sandybrown", "seagreen", "seashell", "sienna", "silver", "skyblue", "slateblue", "slategray", "slategrey", "snow", "springgreen", "steelblue", "tan", "teal", "thistle", "tomato", "turquoise", "violet", "wheat", "white", "whitesmoke", "yellow", "yellowgreen", "transparent"];

const SYS_COLORS: [&str; 42] = ["activeborder", "activecaption", "appworkspace", "background", "buttonborder", "buttonface", "buttonhighlight", "buttonshadow", "buttontext", "canvas", "canvastext", "captiontext", "field", "fieldtext", "graytext", "highlight", "highlighttext", "inactiveborder", "inactivecaption", "inactivecaptiontext", "infobackground", "infotext", "linktext", "mark", "marktext", "menu", "menutext", "scrollbar", "selecteditem", "selecteditemtext", "threeddarkshadow", "threedface", "threedhighlight", "threedlightshadow", "threedshadow", "visitedtext", "window", "windowframe", "windowtext", "accentcolor", "accentcolortext", "activetext"];

/// webapi.js colorTokOk
fn color_tok_ok(t: &str) -> bool {
    if t.starts_with('#') {
        let h = &t[1..];
        let n = h.len();
        if !(n == 3 || n == 4 || n == 6 || n == 8) {
            return false;
        }
        let bs = bytes(&h);
        let mut i = 0;
        while i < n {
            if !is_hex(bs[i]) {
                return false;
            }
            i += 1;
        }
        return true;
    }
    if starts_one_of(t, &["rgb(", "rgba(", "hsl(", "hsla(", "hwb(", "lab(", "lch(", "oklab(", "oklch(", "color(", "color-mix(", "light-dark(", "var(", "env(", "attr("]) {
        return true;
    }
    let low = lower(t);
    // (NAMED_COLORS is an object: its lower case members are found too)
    if low == "constructor" || low == "__proto__" {
        return true;
    }
    for w in NAMED.iter() {
        if *w == low {
            return true;
        }
    }
    low == "currentcolor" || one_of(&low, &SYS_COLORS)
}

/// /var\(|env\(/i
fn has_var_env(v: &str) -> bool {
    has_ci(v, "var(") || has_ci(v, "env(")
}

fn color_ok(v: &str) -> bool {
    let t = value_tokens(&js_trim(v));
    if t.len() != 1 {
        return has_var_env(v);
    }
    one_of(&t[0], &WIDE) || color_tok_ok(&t[0])
}

const BG_WORDS: [&str; 22] = ["none", "repeat", "repeat-x", "repeat-y", "no-repeat", "space", "round", "scroll", "fixed", "local", "left", "right", "top", "bottom", "center", "auto", "cover", "contain", "border-box", "padding-box", "content-box", "text"];

/// /^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?([a-z]+|%)?$/i; `plain`: with no unit
fn bg_number(k: &str) -> (bool, bool) {
    let bs = bytes(&k);
    let e = num_end(&bs, 0, true);
    let n = bs.len();
    if e == 0 || (e == 1 && (bs[0] == 43 || bs[0] == 45)) {
        return (false, false);
    }
    // the exponent, when the rest fits after it
    if e < n && (bs[e] == 101 || bs[e] == 69) {
        let mut j = e + 1;
        if j < n && (bs[j] == 43 || bs[j] == 45) {
            j += 1;
        }
        let ds = j;
        while j < n && is_digit(bs[j]) {
            j += 1;
        }
        if j > ds {
            if j == n {
                return (true, true);
            }
            if (j + 1 == n && bs[j] == 37) || letters_to_end(&bs, j) {
                return (true, false);
            }
        }
    }
    if e == n {
        return (true, true);
    }
    if (e + 1 == n && bs[e] == 37) || letters_to_end(&bs, e) {
        return (true, false);
    }
    (false, false)
}

fn background_ok(v: &str) -> bool {
    if has_var_env(v) {
        return true;
    }
    let t = value_tokens(&js_trim(v));
    if t.len() == 1 && one_of(&t[0], &WIDE) {
        return true;
    }
    for k in t.iter() {
        if k == "/" || k == "," {
            continue;
        }
        if k.starts_with('"') || k.starts_with('\'') || one_of(k, &WIDE) {
            return false;
        }
        if one_of(k, &BG_WORDS) || color_tok_ok(k) {
            continue;
        }
        if starts_one_of(k, &["url(", "image(", "image-set(", "cross-fade(", "element(", "paint(", "linear-gradient(", "radial-gradient(", "conic-gradient(", "repeating-linear-gradient(", "repeating-radial-gradient(", "repeating-conic-gradient("]) {
            continue;
        }
        if starts_ci(k, "-webkit-") {
            // -webkit-[a-z-]+\(
            let bs = bytes(k);
            let mut j = 8;
            while j < bs.len() && (is_alpha(bs[j]) || bs[j] == 45) {
                j += 1;
            }
            if j > 8 && j < bs.len() && bs[j] == 40 {
                continue;
            }
        }
        let (isn, plain) = bg_number(k);
        if isn {
            if plain && js_float(k) != 0.0 {
                return false;
            }
            continue;
        }
        if starts_one_of(k, &["calc(", "min(", "max(", "clamp("]) {
            continue;
        }
        return false;
    }
    true
}

/// LEN_PROPS
fn len_prop(name: &str) -> bool {
    let sides = ["top", "right", "bottom", "left"];
    if name == "padding" || name == "margin" || name == "width" || name == "height" || name == "min-width" || name == "max-width" || name == "min-height" || name == "max-height" || name == "top" || name == "right" || name == "bottom" || name == "left" || name == "border-width" || name == "outline-width" || name == "letter-spacing" || name == "word-spacing" || name == "text-indent" || name == "font-size" || name == "flex-basis" {
        return true;
    }
    for s in sides.iter() {
        if name == format!("padding-{}", s) || name == format!("margin-{}", s) || name == format!("border-{}-width", s) {
            return true;
        }
    }
    false
}

const LEN_UNITS: [&str; 50] = ["%", "px", "em", "ex", "ch", "rem", "rex", "rch", "ic", "ric", "cap", "rcap", "lh", "rlh", "vw", "vh", "vi", "vb", "vmin", "vmax", "svw", "svh", "svi", "svb", "svmin", "svmax", "lvw", "lvh", "lvi", "lvb", "lvmin", "lvmax", "dvw", "dvh", "dvi", "dvb", "dvmin", "dvmax", "cqw", "cqh", "cqi", "cqb", "cqmin", "cqmax", "cm", "mm", "q", "in", "pt", "pc"];

fn nonneg_prop(name: &str) -> bool {
    name.starts_with("padding") || name.starts_with("border") || name.starts_with("outline") || name == "font-size" || name == "line-height" || name == "width" || name == "height" || name == "min-width" || name == "min-height" || name == "max-width" || name == "max-height" || name == "flex-basis"
}

fn lengths_ok(name: &str, value: &str) -> bool {
    if name == "line-height" {
        // /^\s*-(\d|\.\d)/ and parseFloat < 0
        let t = js_trim(value);
        let bs = bytes(value);
        let lead = skip_ws(&bs, 0);
        if lead < bs.len() && bs[lead] == 45 && ((lead + 1 < bs.len() && is_digit(bs[lead + 1])) || (lead + 2 < bs.len() && bs[lead + 1] == 46 && is_digit(bs[lead + 2]))) && js_float(&t) < 0.0 {
            return false;
        }
    }
    if !len_prop(name) || value.contains('(') {
        return true;
    }
    let ws = split_ws(value);
    for w in ws.iter() {
        if w.starts_with('"') || w.starts_with('\'') || w == "+" || w == "-" {
            return false;
        }
        // /^([+-]?(?:\d+\.?\d*|\.\d+))([a-z%]*)$/i
        let bs = bytes(&w);
        let e = num_end(&bs, 0, true);
        let mut ok = e > 0 && !(e == 1 && (bs[0] == 43 || bs[0] == 45));
        if ok {
            let mut j = e;
            while j < bs.len() {
                if !(is_alpha(bs[j]) || bs[j] == 37) {
                    ok = false;
                    break;
                }
                j += 1;
            }
        }
        if !ok {
            if name.ends_with("-width") && (name.starts_with("border") || name.starts_with("outline")) && !one_of(w, &["thin", "medium", "thick", "inherit", "initial", "unset", "revert", "revert-layer"]) {
                return false;
            }
            continue;
        }
        let num = js_float(&w[0..e]);
        let unit = &w[e..];
        if unit.is_empty() && num != 0.0 {
            return false;
        }
        if !unit.is_empty() {
            let ul = unit.to_ascii_lowercase();
            let mut known = false;
            for u in LEN_UNITS.iter() {
                if !u.is_empty() && *u == ul {
                    known = true;
                }
            }
            if !known {
                return false;
            }
        }
        if num < 0.0 && nonneg_prop(name) {
            return false;
        }
    }
    true
}

const BORDER_STYLE: [&str; 10] = ["none", "hidden", "dotted", "dashed", "solid", "double", "groove", "ridge", "inset", "outset"];

fn border_ok(value: &str) -> bool {
    if value.contains("var(") {
        return true;
    }
    let ws = split_value(value);
    if ws.len() == 1 && one_of(&ws[0], &WIDE) {
        return true;
    }
    let mut w = 0;
    let mut st = 0;
    let mut c = 0;
    for x in ws.iter() {
        if one_of(x, &BORDER_STYLE) {
            st += 1;
        } else if one_of(x, &["thin", "medium", "thick"]) || border_width_token(x) || starts_ci(x, "calc(") {
            w += 1;
        } else {
            c += 1;
        }
    }
    w <= 1 && st <= 1 && c <= 1
}

/// /^[+-]?[\d.]+[a-z%]*$/i
fn border_width_token(x: &str) -> bool {
    let bs = bytes(&x);
    let n = bs.len();
    let mut i = 0;
    if i < n && (bs[i] == 43 || bs[i] == 45) {
        i += 1;
    }
    let ds = i;
    while i < n && (is_digit(bs[i]) || bs[i] == 46) {
        i += 1;
    }
    if i == ds {
        return false;
    }
    while i < n {
        if !(is_alpha(bs[i]) || bs[i] == 37) {
            return false;
        }
        i += 1;
    }
    true
}

fn images_ok(value: &str) -> bool {
    if value.contains("var(") {
        return true;
    }
    let ws = split_value(&value.replace(",", " , "));
    for w in ws.iter() {
        if w == "," || one_of(w, &["none", "inherit", "initial", "unset", "revert"]) {
            continue;
        }
        // /^[a-z-]+\(/i
        let bs = bytes(&w);
        let mut j = 0;
        while j < bs.len() && (is_alpha(bs[j]) || bs[j] == 45) {
            j += 1;
        }
        if j > 0 && j < bs.len() && bs[j] == 40 {
            continue;
        }
        return false;
    }
    true
}

/// a family name start: [_a-z\u00a0-\uffff] (and past U+FFFF, which is
/// two UTF-16 units there, both in that range)
fn fam_start(c: char) -> bool {
    let u = c as u32;
    c == '_' || (u < 128 && is_alpha(u as u8)) || u >= 0xa0
}

fn fam_char(c: char) -> bool {
    let u = c as u32;
    fam_start(c) || c == '-' || (u >= 48 && u <= 57)
}

fn families_ok(value: &str) -> bool {
    if value.contains("var(") {
        return true;
    }
    for p in value.split(',') {
        let f = js_trim(p);
        let cs: Vec<char> = f.chars().collect();
        let n = cs.len();
        // /^(["']).*\1$/
        if n >= 2 && (cs[0] == '"' || cs[0] == '\'') && cs[n - 1] == cs[0] {
            let mut lt = false;
            let mut k = 1;
            while k + 1 < n {
                if line_term(cs[k]) {
                    lt = true;
                }
                k += 1;
            }
            if !lt {
                continue;
            }
        }
        // identifiers apart at white space (a non-ASCII space is a name's
        // character too)
        let mut i = 0;
        if n == 0 {
            return false;
        }
        loop {
            // one identifier
            if i < n && cs[i] == '-' {
                i += 1;
            }
            if i >= n {
                return false;
            }
            if cs[i] == '\\' {
                if i + 1 >= n || line_term(cs[i + 1]) {
                    return false;
                }
                i += 2;
            } else if fam_start(cs[i]) {
                i += 1;
            } else {
                return false;
            }
            while i < n {
                if cs[i] == '\\' {
                    if i + 1 >= n || line_term(cs[i + 1]) {
                        return false;
                    }
                    i += 2;
                    continue;
                }
                if fam_char(cs[i]) {
                    i += 1;
                    continue;
                }
                break;
            }
            if i >= n {
                break;
            }
            // white space, then another
            if !js_ws(cs[i]) {
                return false;
            }
            while i < n && js_ws(cs[i]) {
                i += 1;
            }
            if i >= n {
                return false;
            }
        }
    }
    true
}

const FONT_PRE: [&str; 15] = ["normal", "italic", "oblique", "small-caps", "bold", "bolder", "lighter", "ultra-condensed", "extra-condensed", "condensed", "semi-condensed", "semi-expanded", "expanded", "extra-expanded", "ultra-expanded"];

fn font_pre(w: &str) -> bool {
    let bs = bytes(&w);
    if bs.len() == 3 && bs[0] >= 49 && bs[0] <= 57 && bs[1] == 48 && bs[2] == 48 {
        return true;
    }
    !w.is_empty() && one_of(w, &FONT_PRE)
}

/// FONT_SIZE: a size, with /line-height after it
fn font_size(w: &str) -> bool {
    let low = w.to_ascii_lowercase();
    let main: String = match low.find('/') {
        Some(k) => {
            // (\/.+)$: something after the slash
            if k + 1 >= low.len() {
                return false;
            }
            let rest = &low[k + 1..];
            for c in rest.chars() {
                if line_term(c) {
                    return false;
                }
            }
            low[0..k].to_string()
        }
        None => low.clone(),
    };
    if one_of(&main, &["x-small", "xx-small", "xxx-small", "small", "x-large", "xx-large", "xxx-large", "large", "medium", "smaller", "larger", "0"]) {
        return true;
    }
    // [+]?(\d+\.?\d*|\.\d+)([a-z]+|%)
    let bs = bytes(&main);
    let mut s = 0;
    if !bs.is_empty() && bs[0] == 43 {
        s = 1;
    }
    let e = num_end(&bs, s, false);
    if e == s {
        return false;
    }
    (e + 1 == bs.len() && bs[e] == 37) || letters_to_end(&bs, e)
}

fn font_ok(value: &str) -> bool {
    if has_var_env(value) {
        return true;
    }
    let v = js_trim(value);
    if one_of(&v, &["caption", "icon", "menu", "message-box", "small-caption", "status-bar", "inherit", "initial", "unset", "revert", "revert-layer"]) {
        return true;
    }
    if starts_ci(&v, "-webkit-") && v.len() > 8 {
        let bs = bytes(&v);
        let mut all = true;
        let mut j = 8;
        while j < bs.len() {
            if !(is_alpha(bs[j]) || bs[j] == 45) {
                all = false;
            }
            j += 1;
        }
        if all {
            return true;
        }
    }
    let ws = split_ws(&v);
    let mut i = 0;
    while i < ws.len() {
        let w = &ws[i];
        if font_size(w) || starts_one_of(w, &["calc(", "clamp(", "min(", "max("]) {
            return i < ws.len() - 1;
        }
        if w == "/" {
            return false;
        }
        if !font_pre(w) {
            return false;
        }
        i += 1;
    }
    false
}

const DECO_WORDS: [&str; 19] = ["none", "underline", "overline", "line-through", "blink", "solid", "double", "dotted", "dashed", "wavy", "auto", "from-font", "spelling-error", "grammar-error", "inherit", "initial", "unset", "revert", "revert-layer"];

fn decoration_ok(value: &str) -> bool {
    if has_var_env(value) {
        return true;
    }
    let t = value_tokens(&js_trim(value));
    for k in t.iter() {
        if (!k.is_empty() && one_of(k, &DECO_WORDS)) || color_tok_ok(k) || is_dim(k) || starts_one_of(k, &["calc(", "min(", "max(", "clamp("]) {
            continue;
        }
        return false;
    }
    true
}

const SIZE_KW: [&str; 19] = ["auto", "none", "min-content", "max-content", "fit-content", "stretch", "-webkit-fill-available", "-moz-available", "-webkit-min-content", "-webkit-max-content", "-webkit-fit-content", "-moz-min-content", "-moz-max-content", "-moz-fit-content", "inherit", "initial", "unset", "revert", "revert-layer"];

fn size_value_ok(name: &str, value: &str) -> bool {
    let mut base = name;
    if base.starts_with("min-") || base.starts_with("max-") {
        base = &base[4..];
    }
    if !(base == "width" || base == "height" || base == "inline-size" || base == "block-size") {
        return true;
    }
    // /^-?[a-z][a-z-]*$/i
    let bs = bytes(&value);
    let mut i = 0;
    if i < bs.len() && bs[i] == 45 {
        i += 1;
    }
    if i >= bs.len() || !is_alpha(bs[i]) {
        return true;
    }
    while i < bs.len() {
        if !(is_alpha(bs[i]) || bs[i] == 45) {
            return true;
        }
        i += 1;
    }
    if !one_of(value, &SIZE_KW) {
        return false;
    }
    value.to_ascii_lowercase() != "none" || name.starts_with("max-")
}

const DISPLAY_KW: [&str; 38] = ["none", "contents", "block", "inline", "inline-block", "flow-root", "list-item", "flex", "inline-flex", "grid", "inline-grid", "grid-lanes", "inline-grid-lanes", "table", "inline-table", "table-row-group", "table-header-group", "table-footer-group", "table-row", "table-cell", "table-column-group", "table-column", "table-caption", "ruby", "ruby-base", "ruby-text", "ruby-base-container", "ruby-text-container", "run-in", "math", "inline-math", "-webkit-box", "-webkit-inline-box", "inherit", "initial", "unset", "revert", "revert-layer"];

fn display_ok(value: &str) -> bool {
    if value.contains("var(") {
        return true;
    }
    let ws = split_ws(value);
    if ws.len() == 1 {
        return one_of(&ws[0], &DISPLAY_KW);
    }
    for w in ws.iter() {
        if !one_of(w, &["block", "inline", "run-in", "flow", "flow-root", "flex", "grid", "grid-lanes", "table", "ruby", "math", "list-item"]) {
            return false;
        }
    }
    true
}

/// /\s*!\s*important\s*$/i: where it starts in v, -1 if v does not end so
fn important_at(v: &str) -> i64 {
    let bs = bytes(&v);
    let mut e = bs.len();
    // (white space at the end)
    loop {
        if e == 0 {
            break;
        }
        let mut k = e - 1;
        while k > 0 && (bs[k] & 0xc0) == 0x80 {
            k -= 1;
        }
        if ws_len(&bs, k) == 0 {
            break;
        }
        e = k;
    }
    if e < 9 || !at_ci(&bs, e - 9, "important") {
        return -1;
    }
    let mut k = e - 9;
    loop {
        if k == 0 {
            break;
        }
        let mut j = k - 1;
        while j > 0 && (bs[j] & 0xc0) == 0x80 {
            j -= 1;
        }
        if ws_len(&bs, j) == 0 {
            break;
        }
        k = j;
    }
    if k == 0 || bs[k - 1] != 33 {
        return -1;
    }
    let mut s = k - 1;
    loop {
        if s == 0 {
            break;
        }
        let mut j = s - 1;
        while j > 0 && (bs[j] & 0xc0) == 0x80 {
            j -= 1;
        }
        if ws_len(&bs, j) == 0 {
            break;
        }
        s = j;
    }
    s as i64
}

/// webapi.js urlsQuoted: each unquoted url(...) with escapes as its
/// address in quotes; None when one has a quote, a bracket or white
/// space inside (a bad url)
fn urls_quoted(v: &str) -> Option<String> {
    let bs = bytes(&v);
    let n = bs.len();
    let mut out = String::new();
    let mut i = 0;
    let mut p = 0;
    while p < n {
        // (^|[^\w-]) then url( \s* and a character neither white nor a quote
        let mut g = 0;
        let mut found = false;
        if p == 0 && url_open_at(&bs, 0) >= 0 {
            found = true;
        } else if !(is_word(bs[p]) || bs[p] == 45) {
            g = clen(&bs, p);
            if url_open_at(&bs, p + g) >= 0 {
                found = true;
            }
        }
        if !found {
            p += clen(&bs, p);
            continue;
        }
        let a = url_open_at(&bs, p + g) as usize;
        let mut k = a;
        while k < n && bs[k] != 41 {
            if bs[k] == 92 {
                k += 1;
            }
            k += 1;
        }
        if k > n {
            k = n;
        }
        // (the address without the white space at its end)
        let mut re = k;
        loop {
            if re <= a {
                break;
            }
            let mut j = re - 1;
            while j > a && (bs[j] & 0xc0) == 0x80 {
                j -= 1;
            }
            if ws_len(&bs, j) == 0 {
                break;
            }
            re = j;
        }
        let raw = &v[a..re];
        if bad_url(raw) {
            return None;
        }
        out.push_str(&v[i..p + g]);
        out.push_str("url(");
        if raw.contains('\\') {
            out.push('"');
            let u = unescape_ident(raw);
            for c in u.chars() {
                if c == '"' || c == '\\' {
                    out.push('\\');
                }
                out.push(c);
            }
            out.push('"');
        } else {
            out.push_str(raw);
        }
        out.push(')');
        i = k + 1;
        p = i;
    }
    if i < n {
        out.push_str(&v[i..]);
    }
    Some(out)
}

/// `url(` and white space at i, with a character after that is neither
/// white space nor a quote: where that character is, -1 if not so
fn url_open_at(b: &Vec<u8>, i: usize) -> i64 {
    if !url_at(b, i) {
        return -1;
    }
    let mut k = i + 4;
    loop {
        let w = ws_len(b, k);
        if w == 0 {
            break;
        }
        k += w;
    }
        if k >= b.len() || b[k] == 34 || b[k] == 39 {
        return -1;
    }
    k as i64
}

/// /[\s"'(]/ outside escapes, or a control character
fn bad_url(raw: &str) -> bool {
    let cs: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        let u = c as u32;
        if (u <= 8) || u == 11 || (u >= 14 && u <= 31) || u == 127 {
            return true;
        }
        if c == '\\' {
            // (the escaped character: a control one still counts)
            if i + 1 < cs.len() {
                let d = cs[i + 1] as u32;
                if (d <= 8) || d == 11 || (d >= 14 && d <= 31) || d == 127 {
                    return true;
                }
            }
            i += 2;
            continue;
        }
        if js_ws(c) || c == '"' || c == '\'' || c == '(' {
            return true;
        }
        i += 1;
    }
    false
}

/// value.replace(/(^|[^\w-])url\(/ig, '$1url(')
fn url_lower(v: &str) -> String {
    let bs = bytes(&v);
    let n = bs.len();
    let mut out = String::new();
    let mut from = 0;
    let mut p = 0;
    while p < n {
        if p == 0 && url_at(&bs, 0) {
            out.push_str("url(");
            p = 4;
            from = 4;
            continue;
        }
        if !(is_word(bs[p]) || bs[p] == 45) {
            let g = clen(&bs, p);
            if url_at(&bs, p + g) {
                out.push_str(&v[from..p + g]);
                out.push_str("url(");
                p = p + g + 4;
                from = p;
                continue;
            }
            p += g;
            continue;
        }
        p += 1;
    }
    out.push_str(&v[from..]);
    out
}

/// a control character (but tab, newline, form feed, carriage return) as U+FFFD
fn controls_out(v: &str) -> String {
    let mut out = String::new();
    for c in v.chars() {
        let u = c as u32;
        if u <= 8 || u == 11 || (u >= 14 && u <= 31) || u == 127 {
            out.push('\u{fffd}');
        } else {
            out.push(c);
        }
    }
    out
}

/// /\\(0{0,4}(20|9|a|c|d)(?![0-9a-f])|[ \t])/i: an escaped space
fn escaped_space(s: &str) -> bool {
    let bs = bytes(&s);
    let n = bs.len();
    let mut i = 0;
    while i + 1 < n {
        if bs[i] != 92 {
            i += 1;
            continue;
        }
        let b = bs[i + 1];
        if b == 32 || b == 9 {
            return true;
        }
        // (up to four zeros, then 20, 9, a, c or d and no hex digit)
        let mut st = i + 1;
        while st < n && st < i + 5 && bs[st] == 48 {
            st += 1;
        }
        let mut e = 0;
        if st + 1 < n && bs[st] == 50 && bs[st + 1] == 48 {
            e = st + 2;
        } else if st < n && (bs[st] == 57 || bs[st] == 97 || bs[st] == 65 || bs[st] == 99 || bs[st] == 67 || bs[st] == 100 || bs[st] == 68) {
            e = st + 1;
        }
        if e > 0 && (e >= n || !is_hex(bs[e])) {
            return true;
        }
        i += 1;
    }
    false
}

/// webapi.js parseDecl1: one declaration, (name, value, important);
/// None when it is invalid
pub fn parse_decl(p: &str) -> Option<(String, String, bool)> {
    let c0 = p.find(':');
    if c0.is_none() {
        return None;
    }
    let c = c0.unwrap();
    let mut name = js_trim(&p[0..c]);
    let mut value = js_trim(&p[c + 1..]);
    if name.is_empty() {
        return None;
    }
    if name.starts_with("--") && !name.contains('\\') {
        if value.contains('!') {
            let at = important_at(&value);
            if at >= 0 {
                let v = js_trim(&value[0..at as usize]);
                return Some((name, v, true));
            }
        }
        return Some((name, value, false));
    }
    if name.contains('\\') {
        name = unescape_ident(&name);
    }
    let custom = name.starts_with("--");
    if has_url(&value) && !custom {
        match urls_quoted(&value) {
            Some(u) => {
                value = u;
            }
            None => {
                return None;
            }
        }
    }
    if value.contains('\\') && !custom {
        let vs = split_strings(&value);
        let mut bare = String::new();
        let mut raw_bare = String::new();
        let mut joined = String::new();
        let mut k = 0;
        while k < vs.len() {
            if k % 2 == 0 {
                let u = unescape_ident(&vs[k]);
                bare.push_str(&u);
                raw_bare.push_str(&vs[k]);
                joined.push_str(&u);
            } else {
                joined.push_str(&vs[k]);
            }
            k += 1;
        }
        if bare.contains(';') || bare.contains('{') || bare.contains('}') {
            return None;
        }
        if escaped_space(&raw_bare) && !has_url(&raw_bare) {
            return None;
        }
        value = controls_out(&joined);
    }
    if !custom {
        name = lower(&name);
    }
    if has_url(&value) && !custom {
        value = url_lower(&value);
    }
    let mut important = false;
    let im = important_at(&value);
    if im >= 0 {
        important = true;
        value = js_trim(&value[0..im as usize]);
    }
    if value.contains('!') && !custom {
        // (outside strings)
        let vs = split_strings(&value);
        let mut k = 0;
        while k < vs.len() {
            if vs[k].contains('!') && k % 2 == 0 {
                return None;
            }
            k += 2;
        }
    }
    if value.is_empty() && !custom {
        return None;
    }
    let n = name.as_str();
    let v = value.as_str();
    let border = n == "border" || n == "border-top" || n == "border-right" || n == "border-bottom" || n == "border-left";
    if !size_value_ok(n, v) || (n == "display" && !display_ok(v)) || !lengths_ok(n, v) || (n == "font-family" && !families_ok(v)) || (n == "background-image" && !images_ok(v)) || (border && !border_ok(v)) || ((n == "color" || n == "background-color") && !color_ok(v)) || (n == "background" && !background_ok(v)) || (n == "font" && !font_ok(v)) || ((n == "text-decoration" || n == "text-decoration-line") && !decoration_ok(v)) {
        return None;
    }
    Some((name, value, important))
}

// ---------------------------------------------------------------- selectors

/// an item of a compound, as webapi.js's object
#[derive(Clone)]
pub struct SelItem {
    /// tag, id, class, attr, pseudo, pseudoel
    pub t: String,
    pub n: String,
    pub v: String,
    pub has_v: bool,
    pub raw: String,
    pub op: String,
    pub ci: bool,
    pub arg: String,
    pub has_arg: bool,
    pub list: Vec<Complex>,
    pub has_list: bool,
    pub a: f64,
    pub b: f64,
    pub of: Vec<Complex>,
    pub has_of: bool,
}

impl SelItem {
    fn new(t: &str) -> SelItem {
        SelItem { t: t.to_string(), n: String::new(), v: String::new(), has_v: false, raw: String::new(), op: String::new(), ci: false, arg: String::new(), has_arg: false, list: Vec::new(), has_list: false, a: 0.0, b: 0.0, of: Vec::new(), has_of: false }
    }
}

#[derive(Clone)]
pub struct Part {
    pub c: Vec<SelItem>,
    pub comb: String,
}

/// a complex selector: its compounds right to left
#[derive(Clone)]
pub struct Complex {
    pub parts: Vec<Part>,
    pub spec: Vec<i64>,
    pub pseudo: String,
    pub key: String,
    /// parseRelative's combinator ("" when none)
    pub rel: String,
}

/// the end of IDENT at i (i when none):
/// /^-?(?:[a-zA-Z_\u00a0-\uffff]|\\.)(?:[a-zA-Z0-9_\-\u00a0-\uffff]|\\[0-9a-fA-F]{1,6}\s?|\\.){0,}/
/// (no star before the slash: it would end the JS target's comment)
fn ident_end(b: &Vec<u8>, i: usize) -> usize {
        let n = b.len();
    let mut k = i;
    if k < n && b[k] == 45 {
        k += 1;
    }
    if k >= n {
        return i;
    }
    let c0 = b[k];
    if c0 == 92 {
        if k + 1 >= n || lt_u(cp_at(b, k + 1)) {
            return i;
        }
        k += 1 + clen(b, k + 1);
    } else if is_alpha(c0) || c0 == 95 || (c0 >= 128 && cp_at(b, k) >= 0xa0) {
        k += clen(b, k);
    } else {
        return i;
    }
    while k < n {
        let c = b[k];
        if is_alpha(c) || is_digit(c) || c == 95 || c == 45 {
            k += 1;
            continue;
        }
        if c >= 128 {
            if cp_at(b, k) >= 0xa0 {
                k += clen(b, k);
                continue;
            }
            break;
        }
        if c == 92 {
            if k + 1 < n && is_hex(b[k + 1]) {
                let mut e = k + 1;
                while e < n && e < k + 7 && is_hex(b[e]) {
                    e += 1;
                }
                e += ws_len(b, e);
                k = e;
                continue;
            }
            if k + 1 >= n || lt_u(cp_at(b, k + 1)) {
                break;
            }
            k += 1 + clen(b, k + 1);
            continue;
        }
        break;
    }
    k
}

/// webapi.js findClose
fn find_close(b: &Vec<u8>, i: usize, o: u8, c: u8) -> i64 {
        let n = b.len();
    let mut depth: i64 = 0;
    let mut q: u8 = 0;
    let mut k = i;
    while k < n {
        let ch = b[k];
        if q != 0 {
            if ch == 92 {
                k += 2;
                continue;
            }
            if ch == q {
                q = 0;
            }
            k += 1;
            continue;
        }
        if ch == 34 || ch == 39 {
            q = ch;
            k += 1;
            continue;
        }
        if ch == 92 {
            k += 2;
            continue;
        }
        if ch == o {
            depth += 1;
        } else if ch == c {
            depth -= 1;
            if depth == 0 {
                return k as i64;
            }
        }
        k += 1;
    }
    -1
}

const KNOWN_PE: [&str; 25] = ["before", "after", "first-line", "first-letter", "placeholder", "selection", "marker", "backdrop", "file-selector-button", "cue", "cue-region", "part", "slotted", "highlight", "spelling-error", "grammar-error", "target-text", "search-text", "details-content", "scroll-marker", "scroll-marker-group", "scroll-button", "column", "checkmark", "picker-icon"];

fn known_pe(name: &str) -> bool {
    if name == "picker" || name.starts_with("-webkit-") || name.starts_with("-moz-") || name.starts_with("-ms-") || name == "view-transition" {
        return true;
    }
    if name.starts_with("view-transition-") {
        // view-transition(-[a-z-]+)?
        let bs = bytes(&name);
        let mut j = 16;
        if j >= bs.len() {
            return false;
        }
        while j < bs.len() {
            if !((bs[j] >= 97 && bs[j] <= 122) || bs[j] == 45) {
                return false;
            }
            j += 1;
        }
        return true;
    }
    for w in KNOWN_PE.iter() {
        if *w == name {
            return true;
        }
    }
    false
}


/// webapi.js pseudoArgOk: ::view-transition takes no argument, the named
/// ones (group, image-pair, old, new) `*` or a name, then classes `.a.b`
fn pseudo_arg_ok(name: &str, has_arg: bool, arg: &str) -> bool {
    if name == "view-transition" {
        return !has_arg;
    }
    if !(name == "view-transition-group" || name == "view-transition-image-pair" || name == "view-transition-old" || name == "view-transition-new" || name == "view-transition-group-children") {
        return true;
    }
    if !has_arg {
        return false;
    }
    let a = js_trim(arg);
    let b = bytes(&a);
    let n = b.len();
    let mut i: usize = 0;
    if n > 0 && b[0] == 42 {
        i = 1;
    } else {
        let e = ident_end(&b, 0);
        if e > 0 {
            if not_custom_ident(&a[0..e]) {
                return false;
            }
            i = e;
        }
    }
    let mut any = i > 0;
    while i < n {
        if b[i] != 46 {
            return false;
        }
        let e = ident_end(&b, i + 1);
        if e == i + 1 || not_custom_ident(&a[i + 1..e]) {
            return false;
        }
        i = e;
        any = true;
    }
    any
}

fn not_custom_ident(s: &str) -> bool {
    let l = lower(&unescape_ident(s));
    l == "initial" || l == "inherit" || l == "unset" || l == "revert" || l == "revert-layer" || l == "default"
}

fn known_pc(name: &str) -> bool {
    if name.starts_with("-webkit-") || name.starts_with("-moz-") || name.starts_with("-ms-") {
        return true;
    }
    // (a match: a const list is made anew at each call in C++)
    match name {
        "root" | "empty" | "first-child" | "last-child" | "only-child" | "first-of-type" | "last-of-type" | "only-of-type" | "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" | "nth-col" | "nth-last-col" | "not" | "is" | "where" | "matches" | "has" | "hover" | "active" | "focus" | "focus-visible" | "focus-within" | "visited" | "link" | "any-link" | "local-link" | "checked" | "disabled" | "enabled" | "default" | "indeterminate" | "required" | "optional" | "valid" | "invalid" | "user-valid" | "user-invalid" | "in-range" | "out-of-range" | "read-only" | "read-write" | "placeholder-shown" | "autofill" | "target" | "target-within" | "target-current" | "lang" | "dir" | "scope" | "defined" | "fullscreen" | "modal" | "popover-open" | "open" | "closed" | "playing" | "paused" | "seeking" | "buffering" | "stalled" | "muted" | "volume-locked" | "picture-in-picture" | "host" | "host-context" | "state" | "blank" | "current" | "past" | "future" | "heading" | "has-slotted" | "active-view-transition" | "active-view-transition-type" | "xr-overlay" => true,
        _ => false,
    }
}

/// the name's letters and hyphens at i: /^[a-zA-Z\-]+/
fn name_end(b: &Vec<u8>, i: usize) -> usize {
        let mut k = i;
    while k < b.len() && (is_alpha(b[k]) || b[k] == 45) {
        k += 1;
    }
    k
}

/// webapi.js parseNth: (a, b)
fn parse_nth(s0: &str) -> Option<(f64, f64)> {
    let mut s = String::new();
    for c in s0.chars() {
        if !js_ws(c) {
            s.push(c);
        }
    }
    let s = lower(&s);
    if s == "odd" {
        return Some((2.0, 1.0));
    }
    if s == "even" {
        return Some((2.0, 0.0));
    }
    let bs = bytes(&s);
    let n = bs.len();
    // /^([+-]?\d*)n([+-]\d+)?$/
    let mut i = 0;
    if i < n && (bs[i] == 43 || bs[i] == 45) {
        i += 1;
    }
    while i < n && is_digit(bs[i]) {
        i += 1;
    }
    if i < n && bs[i] == 110 {
        let a_s = &s[0..i];
        let mut k = i + 1;
        let mut ok = true;
        let mut b = 0.0;
        if k < n {
            if bs[k] == 43 || bs[k] == 45 {
                k += 1;
                let ds = k;
                while k < n && is_digit(bs[k]) {
                    k += 1;
                }
                if k == ds || k != n {
                    ok = false;
                } else {
                    b = js_int(&s[i + 1..n]);
                }
            } else {
                ok = false;
            }
        }
        if ok {
            let a = if a_s.is_empty() || a_s == "+" { 1.0 } else if a_s == "-" { -1.0 } else { js_int(a_s) };
            return Some((a, b));
        }
    }
    // /^[+-]?\d+$/
    let mut k = 0;
    if k < n && (bs[k] == 43 || bs[k] == 45) {
        k += 1;
    }
    let ds = k;
    while k < n && is_digit(bs[k]) {
        k += 1;
    }
    if k > ds && k == n {
        return Some((0.0, js_int(&s)));
    }
    None
}

/// parseInt(s, 10) of a [+-]?\d+
fn js_int(s: &str) -> f64 {
    let bs = bytes(&s);
    let mut i = 0;
    let neg = !bs.is_empty() && bs[0] == 45;
    if i < bs.len() && (bs[i] == 43 || bs[i] == 45) {
        i += 1;
    }
    let mut v: f64 = 0.0;
    while i < bs.len() && is_digit(bs[i]) {
        v = v * 10.0 + ((bs[i] - 48) as f64);
        i += 1;
    }
    if neg {
        -v
    } else {
        v
    }
}

/// the attribute selector's inside (webapi.js's regular expression):
/// (name, op, value, has value, i flag)
fn parse_attr(inner: &str) -> Option<(String, String, String, bool, bool)> {
    let bs = bytes(&inner);
    let n = bs.len();
    // [^\s~|^$*!=\]]+
    let mut i = 0;
    while i < n {
        let b = bs[i];
        if b == 126 || b == 124 || b == 94 || b == 36 || b == 42 || b == 33 || b == 61 || b == 93 || ws_len(&bs, i) > 0 {
            break;
        }
        i += clen(&bs, i);
    }
    if i == 0 {
        return None;
    }
    let name = inner[0..i].to_string();
    let mut p1 = i;
    loop {
        let w = ws_len(&bs, p1);
        if w == 0 {
            break;
        }
        p1 += w;
    }
    // with an operator and a value
    let mut k = p1;
    let mut op = String::new();
    if k < n && (bs[k] == 126 || bs[k] == 124 || bs[k] == 94 || bs[k] == 36 || bs[k] == 42 || bs[k] == 33) && k + 1 < n && bs[k + 1] == 61 {
        op = inner[k..k + 2].to_string();
        k += 2;
    } else if k < n && bs[k] == 61 {
        op = "=".to_string();
        k += 1;
    }
    if !op.is_empty() {
        loop {
            let w = ws_len(&bs, k);
            if w == 0 {
                break;
            }
            k += w;
        }
        // "..." or '...' ([\s\S] after a backslash)
        if k < n && (bs[k] == 34 || bs[k] == 39) {
            let q = bs[k];
            let mut e = k + 1;
            let mut closed = false;
            while e < n {
                if bs[e] == 92 {
                    if e + 1 >= n {
                        break;
                    }
                    e += 1 + clen(&bs, e + 1);
                    continue;
                }
                if bs[e] == q {
                    closed = true;
                    break;
                }
                e += 1;
            }
            if closed {
                let val = inner[k + 1..e].to_string();
                let fl = attr_flag_end(&bs, e + 1);
                if fl >= 0 {
                    return Some((name, op, val, true, fl == 1));
                }
            }
        }
        // [^\s\]]+
        let mut e = k;
        while e < n && bs[e] != 93 && ws_len(&bs, e) == 0 {
            e += clen(&bs, e);
        }
        if e > k {
            let fl = attr_flag_end(&bs, e);
            if fl >= 0 {
                return Some((name, op, inner[k..e].to_string(), true, fl == 1));
            }
        }
    }
    // without
    let fl = attr_flag_end(&bs, p1);
    if fl >= 0 {
        return Some((name, String::new(), String::new(), false, fl == 1));
    }
    None
}

/// \s*([iIsS])?$ at i: -1 when not, 1 with i or I, 0 otherwise
fn attr_flag_end(b: &Vec<u8>, i: usize) -> i64 {
        let n = b.len();
    let mut k = i;
    loop {
        let w = ws_len(b, k);
        if w == 0 {
            break;
        }
        k += w;
    }
    if k == n {
        return 0;
    }
    if k + 1 == n {
        let b = b[k];
        if b == 105 || b == 73 {
            return 1;
        }
        if b == 115 || b == 83 {
            return 0;
        }
    }
    -1
}

/// webapi.js parseCompound: (items, end, pseudo-element); None when
/// invalid. `bad` is set when a list inside could not be parsed at all
/// (parseSelectorList threw)
fn parse_compound(t: &str, i0: usize, bad: &mut Vec<bool>) -> Option<(Vec<SelItem>, usize, String)> {
    let bs = bytes(&t);
    let n = bs.len();
    let mut c: Vec<SelItem> = Vec::new();
    let mut pe = String::new();
    let start = i0;
    let mut i = i0;
    while i < n {
        let ch = bs[i];
        // (after a pseudo-element only pseudo-classes, CSS Selectors 3.6.3)
        if !pe.is_empty() && (ch == 35 || ch == 46 || ch == 91 || ch == 42) {
            return None;
        }
        if ch == 42 {
            i += 1;
            continue;
        }
        if ch == 35 || ch == 46 {
            let e = ident_end(&bs, i + 1);
            if e == i + 1 {
                return None;
            }
            let mut it = SelItem::new(if ch == 35 { "id" } else { "class" });
            it.v = unescape_ident(&t[i + 1..e]);
            it.has_v = true;
            c.push(it);
            i = e;
            continue;
        }
        if ch == 91 {
            let close = find_close(&bs, i, 91, 93);
            if close < 0 {
                return None;
            }
            let inner = js_trim(&t[i + 1..close as usize]);
            let am = parse_attr(&inner);
            if am.is_none() {
                return None;
            }
            let (an, op, val, hv, fi) = am.unwrap();
            let mut it = SelItem::new("attr");
            let mut nm = unescape_ident(&an);
            if nm.starts_with("*|") {
                nm = nm[2..].to_string();
            }
            it.n = lower(&nm);
            it.op = op;
            if hv {
                it.v = unescape_ident(&val);
                it.has_v = true;
            }
            it.ci = fi;
            c.push(it);
            i = close as usize + 1;
            continue;
        }
        if ch == 58 {
            let dbl = i + 1 < n && bs[i + 1] == 58;
            let p0 = i + if dbl { 2 } else { 1 };
            let ne = name_end(&bs, p0);
            if ne == p0 {
                return None;
            }
            let name = lower(&t[p0..ne]);
            let mut j = ne;
            let mut arg = String::new();
            let mut has_arg = false;
            if j < n && bs[j] == 40 {
                let cl = find_close(&bs, j, 40, 41);
                if cl < 0 {
                    return None;
                }
                arg = t[j + 1..cl as usize].to_string();
                has_arg = true;
                j = cl as usize + 1;
            }
            let pe_name = name == "before" || name == "after" || name == "first-line" || name == "first-letter" || name == "placeholder" || name == "selection" || name == "marker" || name == "backdrop" || name == "file-selector-button" || name.starts_with("-webkit-") || name.starts_with("-moz-");
            if dbl || pe_name {
                if !known_pe(&name) || !pseudo_arg_ok(&name, has_arg, &arg) {
                    return None;
                }
                pe = name.clone();
                let mut it = SelItem::new("pseudoel");
                it.n = name;
                if has_arg {
                    it.arg = js_trim(&arg);
                    it.has_arg = true;
                }
                c.push(it);
                i = j;
                continue;
            }
            if !known_pc(&name) {
                return None;
            }
            // (a view transition's pseudo-elements take no pseudo-class but
            // :only-child on the named ones, CSS View Transitions 1 3.2)
            if pe.starts_with("view-transition") && (name != "only-child" || pe == "view-transition") {
                return None;
            }
            let mut it = SelItem::new("pseudo");
            it.n = name.clone();
            if name == "not" || name == "is" || name == "where" || name == "matches" || name == "-webkit-any" || name == "has" {
                let subs = split_comma(&arg);
                it.has_list = true;
                for s in subs.iter() {
                    let sub = if name == "has" { parse_relative(s, bad) } else { parse_complex(s, bad) };
                    if !bad.is_empty() {
                        return None;
                    }
                    // (and :not() and :has() take no invalid selector,
                    // unlike the forgiving :is() and :where())
                    if sub.is_none() && (name == "not" || name == "has") && !js_trim(s).is_empty() {
                        bad.push(true);
                        return None;
                    }
                    if sub.is_some() {
                        let x: Complex = sub.unwrap();
                        // (a pseudo-element is no argument: it makes :not()
                        // and :has() invalid, and :is() leaves it out)
                        if !x.pseudo.is_empty() {
                            if name == "not" || name == "has" {
                                bad.push(true);
                                return None;
                            }
                        } else {
                            it.list.push(x);
                        }
                    }
                }
                if name == "matches" || name == "-webkit-any" {
                    it.n = "is".to_string();
                }
            } else if name.starts_with("nth-") {
                let (ab_text, of_text) = nth_of(&arg);
                let ab = parse_nth(&ab_text);
                if ab.is_none() {
                    return None;
                }
                let (a, b) = ab.unwrap();
                it.a = a;
                it.b = b;
                if of_text.is_some() {
                    let l = parse_selector_list(&of_text.unwrap());
                    if l.is_none() {
                        bad.push(true);
                        return None;
                    }
                    it.of = l.unwrap();
                    it.has_of = true;
                }
            } else if has_arg {
                it.arg = js_trim(&arg);
                it.has_arg = true;
            }
            c.push(it);
            i = j;
            continue;
        }
        let e = ident_end(&bs, i);
        if e > i && i == start {
            let tg = unescape_ident(&t[i..e]);
            if e < n && bs[e] == 124 {
                i = e + 1;
                continue;
            }
            let mut it = SelItem::new("tag");
            it.v = lower(&tg);
            it.has_v = true;
            it.raw = tg;
            c.push(it);
            i = e;
            continue;
        }
        if ch == 124 {
            i += 1;
            continue;
        }
        break;
    }
    if i == start {
        return None;
    }
    Some((c, i, pe))
}

/// /^(.*?)\s+of\s+(.*)$/ over an nth argument: (the a n + b part, the
/// selector list after `of`)
fn nth_of(arg: &str) -> (String, Option<String>) {
    let cs: Vec<char> = arg.chars().collect();
    let n = cs.len();
    let mut i = 0;
    while i < n {
        if line_term(cs[i]) && !js_ws(cs[i]) {
            break;
        }
        if !js_ws(cs[i]) {
            i += 1;
            continue;
        }
        // a run of white space from i: then `of`, white space, and a rest
        // with no line terminator
        let mut k = i;
        while k < n && js_ws(cs[k]) {
            k += 1;
        }
        if k + 2 < n && cs[k] == 'o' && cs[k + 1] == 'f' && js_ws(cs[k + 2]) {
            let mut r = k + 2;
            while r < n && js_ws(cs[r]) {
                r += 1;
            }
            let mut lt = false;
            let mut q = r;
            while q < n {
                if line_term(cs[q]) {
                    lt = true;
                }
                q += 1;
            }
            if !lt {
                let pre: String = cs[0..i].iter().collect();
                let after: String = cs[r..n].iter().collect();
                return (pre, Some(after));
            }
        }
        // (the prefix takes this run: a line terminator in it ends the search)
        let mut q = i;
        let mut stop = false;
        while q < k {
            if line_term(cs[q]) {
                stop = true;
            }
            q += 1;
        }
        if stop {
            break;
        }
        i = k;
    }
    (arg.to_string(), None)
}

/// webapi.js addSpec
fn add_spec(spec: &mut Vec<i64>, c: &Vec<SelItem>) {
    for s in c.iter() {
        if s.t == "id" {
            spec[0] += 1;
        } else if s.t == "class" || s.t == "attr" {
            spec[1] += 1;
        } else if s.t == "tag" {
            spec[2] += 1;
        } else if s.t == "pseudo" {
            if s.n == "where" {
                continue;
            }
            if (s.n == "not" || s.n == "is" || s.n == "has" || s.n == "matches") && s.has_list {
                let mut best: Vec<i64> = vec![0, 0, 0];
                for x in s.list.iter() {
                    if cmp_spec(&x.spec, &best) > 0 {
                        best = x.spec.clone();
                    }
                }
                spec[0] += best[0];
                spec[1] += best[1];
                spec[2] += best[2];
            } else if s.n == "nth-child" || s.n == "nth-last-child" {
                spec[1] += 1;
                if s.has_of {
                    let mut b2: Vec<i64> = vec![0, 0, 0];
                    for x in s.of.iter() {
                        if cmp_spec(&x.spec, &b2) > 0 {
                            b2 = x.spec.clone();
                        }
                    }
                    spec[0] += b2[0];
                    spec[1] += b2[1];
                    spec[2] += b2[2];
                }
            } else {
                spec[1] += 1;
            }
        }
    }
}

fn cmp_spec(a: &Vec<i64>, b: &Vec<i64>) -> i64 {
    if a[0] != b[0] {
        return a[0] - b[0];
    }
    if a[1] != b[1] {
        return a[1] - b[1];
    }
    a[2] - b[2]
}

/// webapi.js keyOf
pub fn key_of(c: &Vec<SelItem>) -> String {
    for s in c.iter() {
        if s.t == "id" {
            return format!("#{}", s.v);
        }
    }
    for s in c.iter() {
        if s.t == "class" {
            return format!(".{}", s.v);
        }
    }
    for s in c.iter() {
        if s.t == "tag" {
            return s.v.clone();
        }
    }
    "*".to_string()
}

/// webapi.js parseComplex
pub fn parse_complex(text: &str, bad: &mut Vec<bool>) -> Option<Complex> {
    let t = js_trim(text);
    if t.is_empty() {
        return None;
    }
    let bs = bytes(&t);
    let n = bs.len();
    let mut comps: Vec<Part> = Vec::new();
    let mut i = 0;
    let mut comb = String::new();
    let mut pe = String::new();
    while i < n {
        let mut ws = false;
        loop {
            let w = ws_len(&bs, i);
            if w == 0 {
                break;
            }
            i += w;
            ws = true;
        }
        if i >= n {
            break;
        }
        let ch = bs[i];
        if ch == 62 || ch == 43 || ch == 126 {
            comb = t[i..i + 1].to_string();
            i += 1;
            continue;
        }
        if !comps.is_empty() && comb.is_empty() && ws {
            comb = " ".to_string();
        }
        // (nothing follows a pseudo-element's compound, CSS Selectors 3.6.3)
        if !pe.is_empty() {
            return None;
        }
        let r = parse_compound(&t, i, bad);
        if r.is_none() {
            return None;
        }
        let (c, end, rpe) = r.unwrap();
        if !rpe.is_empty() {
            pe = rpe;
        }
        let cb = if comps.is_empty() { String::new() } else if comb.is_empty() { " ".to_string() } else { comb.clone() };
        comps.push(Part { c: c, comb: cb });
        comb = String::new();
        i = end;
    }
    if comps.is_empty() {
        return None;
    }
    let mut spec: Vec<i64> = vec![0, 0, 0];
    for p in comps.iter() {
        add_spec(&mut spec, &p.c);
    }
    if !pe.is_empty() {
        spec[2] += 1;
    }
    comps.reverse();
    let key = key_of(&comps[0].c);
    Some(Complex { parts: comps, spec: spec, pseudo: pe, key: key, rel: String::new() })
}

/// webapi.js parseRelative (a :has() argument)
fn parse_relative(text: &str, bad: &mut Vec<bool>) -> Option<Complex> {
    let mut t = js_trim(text);
    let mut comb = " ".to_string();
    if t.starts_with('>') || t.starts_with('+') || t.starts_with('~') {
        comb = t[0..1].to_string();
        t = t[1..].to_string();
    }
    let s = parse_complex(&t, bad);
    if s.is_none() {
        return None;
    }
    let mut x = s.unwrap();
    x.rel = comb;
    Some(x)
}

/// webapi.js parseSelectorList; None where it throws
pub fn parse_selector_list(text: &str) -> Option<Vec<Complex>> {
    let mut out: Vec<Complex> = Vec::new();
    let parts = split_comma(text);
    for p in parts.iter() {
        let mut bad: Vec<bool> = Vec::new();
        let s = parse_complex(p, &mut bad);
        if s.is_none() {
            return None;
        }
        out.push(s.unwrap());
    }
    Some(out)
}

// ---------------------------------------------------------------- JSON

/// s as a JSON string
pub fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    let bs = bytes(&s);
    let mut from = 0;
    let mut i = 0;
    while i < bs.len() {
        let b = bs[i];
        if b == 34 || b == 92 || b < 32 {
            out.push_str(&s[from..i]);
            if b == 34 {
                out.push_str("\\\"");
            } else if b == 92 {
                out.push_str("\\\\");
            } else if b == 10 {
                out.push_str("\\n");
            } else if b == 13 {
                out.push_str("\\r");
            } else if b == 9 {
                out.push_str("\\t");
            } else {
                let hx = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "a", "b", "c", "d", "e", "f"];
                out.push_str("\\u00");
                out.push_str(hx[(b / 16) as usize]);
                out.push_str(hx[(b % 16) as usize]);
            }
            from = i + 1;
        } else if b == 0xe2 && i + 2 < bs.len() && bs[i + 1] == 0x80 && (bs[i + 2] == 0xa8 || bs[i + 2] == 0xa9) {
            // (U+2028, U+2029 as escapes: the answer may be read as script)
            out.push_str(&s[from..i]);
            out.push_str(if bs[i + 2] == 0xa8 { "\\u2028" } else { "\\u2029" });
            i += 3;
            from = i;
            continue;
        }
        i += 1;
    }
    out.push_str(&s[from..]);
    out.push('"');
    out
}

// ---------------------------------------------------------------- the sheet

/// webapi.js stripComments, and CDO, CDC and CDATA's marks as spaces
pub fn strip_comments(css: &str) -> String {
    let t = strip1(css);
    let bs = bytes(&t);
    let n = bs.len();
    let mut hit = false;
    let mut i = 0;
    while i + 2 < n {
        if (bs[i] == 60 && bs[i + 1] == 33) || (bs[i] == 93 && bs[i + 1] == 93) || (bs[i] == 45 && bs[i + 1] == 45 && bs[i + 2] == 62) {
            hit = true;
            break;
        }
        i += 1;
    }
    if !hit {
        return t;
    }
    let mut out = String::new();
    let mut from = 0;
    let mut i = 0;
    while i < n {
        let mut m = 0;
        if starts_at(&bs, i, "<![CDATA[") {
            m = 9;
        } else if starts_at(&bs, i, "]]>") {
            m = 3;
        } else if starts_at(&bs, i, "<!--") {
            m = 4;
        } else if starts_at(&bs, i, "-->") {
            m = 3;
        }
        if m > 0 {
            out.push_str(&t[from..i]);
            out.push(' ');
            i += m;
            from = i;
            continue;
        }
        i += 1;
    }
    out.push_str(&t[from..]);
    out
}

fn strip1(css: &str) -> String {
    if !css.contains("/*") {
        return css.to_string();
    }
    let bs = bytes(&css);
    let n = bs.len();
    let mut out: Vec<String> = Vec::new();
    let mut from = 0;
    let mut i = 0;
    while i < n {
        let b = bs[i];
        if b == 34 || b == 39 {
            let mut j = i + 1;
            while j < n {
                let c = bs[j];
                if c == 92 {
                    j += 2;
                    continue;
                }
                if c == b {
                    break;
                }
                j += 1;
            }
            i = j + 1;
            continue;
        }
        if (b == 117 || b == 85) && url_open_at(&bs, i) >= 0 {
            let mut k = url_open_at(&bs, i) as usize;
            while k < n && bs[k] != 41 {
                if bs[k] == 92 {
                    k += 1;
                }
                k += 1;
            }
            i = k;
            continue;
        }
        if b == 47 && i + 1 < n && bs[i + 1] == 42 {
            out.push(css[from..i].to_string());
            let e = match css[i + 2..].find("*/") {
                Some(x) => (x + i + 2) as i64,
                None => -1,
            };
            if e >= 0 {
                let eu = e as usize;
                let before = i > 0 && (is_word(bs[i - 1]) || bs[i - 1] == 46 || bs[i - 1] == 37 || bs[i - 1] == 45);
                let after = eu + 2 < n && (is_digit(bs[eu + 2]) || bs[eu + 2] == 46);
                if before && after {
                    out.push(" ".to_string());
                }
            }
            from = if e < 0 { n } else { e as usize + 2 };
            i = from;
            if from >= n {
                break;
            }
            continue;
        }
        i += 1;
    }
    if from < n {
        out.push(css[from..].to_string());
    }
    out.join("")
}

/// webapi.js cssUrlEnd
fn css_url_end(b: &Vec<u8>, k0: usize) -> usize {
        let n = b.len();
    let mut u = k0 + 4;
    while u < n && (b[u] == 32 || (b[u] >= 9 && b[u] <= 13)) {
        u += 1;
    }
    let uc = if u < n { b[u] } else { 34 };
    let pc = if k0 > 0 { b[k0 - 1] } else { 32 };
    let named = is_alpha(pc) || is_digit(pc) || pc == 95 || pc == 45;
    if u >= k0 + 64 || uc == 34 || uc == 39 || named {
        return k0 + 3;
    }
    let mut k = k0 + 4;
    while k < n && b[k] != 41 {
        if b[k] == 92 {
            k += 1;
        }
        k += 1;
    }
    k + 1
}

/// webapi.js cssScan: where the first of `stops` is from i on, outside
/// strings, escapes and blocks; t's length if none is
fn css_scan(b: &Vec<u8>, i0: usize, stops: &str) -> usize {
        let sb = stops.as_bytes();
    let n = b.len();
    let mut st: Vec<i64> = Vec::new();
    let mut k = i0;
    while k < n {
        let ch = b[k];
        if ch == 34 || ch == 39 {
            let mut j = k + 1;
            while j < n {
                let cc = b[j];
                if cc == ch || cc == 10 {
                    break;
                }
                if cc == 92 {
                    j += 1;
                }
                j += 1;
            }
            k = j + 1;
            continue;
        }
        if ch == 92 {
            k += 2;
            continue;
        }
        if (ch == 117 || ch == 85) && url_at(b, k) {
            k = css_url_end(b, k);
            continue;
        }
        let is_stop = sb.contains(&ch);
        let special = ch == 40 || ch == 41 || ch == 91 || ch == 93 || ch == 123 || ch == 125;
        if !special && !is_stop {
            k += 1;
            continue;
        }
        if st.is_empty() && is_stop {
            return k;
        }
        if ch == 40 {
            st.push(41);
        } else if ch == 91 {
            st.push(93);
        } else if ch == 123 {
            st.push(125);
        } else if !st.is_empty() && (ch as i64) == st[st.len() - 1] {
            st.pop();
        }
        k += 1;
    }
    n
}

fn css_block_end(b: &Vec<u8>, i: usize) -> usize {
    let o = b[i];
    let c = if o == 40 { ")" } else if o == 91 { "]" } else { "}" };
    css_scan(b, i + 1, c)
}

/// /^--[\w-]+\s*:/
fn custom_value_prelude(pre: &str) -> bool {
    let bs = bytes(&pre);
    let n = bs.len();
    if n < 3 || bs[0] != 45 || bs[1] != 45 {
        return false;
    }
    let mut k = 2;
    while k < n && (is_word(bs[k]) || bs[k] == 45) {
        k += 1;
    }
    if k == 2 {
        return false;
    }
    loop {
        let w = ws_len(&bs, k);
        if w == 0 {
            break;
        }
        k += w;
    }
    k < n && bs[k] == 58
}

/// webapi.js supportsCondition
pub fn supports_condition(c0: &str) -> bool {
    let c = js_trim(c0);
    let bs = bytes(&c);
    if at_ci(&bs, 0, "not") && ws_len(&bs, 3) > 0 {
        let w = ws_len(&bs, 3);
        return !supports_condition(&c[3 + w..]);
    }
    if at_ci(&bs, 0, "selector(") {
        return true;
    }
    // /^\(\s*([a-zA-Z\-]+)\s*:\s*(.*)\)$/
    let n = bs.len();
    if n >= 2 && bs[0] == 40 && bs[n - 1] == 41 {
        let mut k = 1;
        loop {
            let w = ws_len(&bs, k);
            if w == 0 {
                break;
            }
            k += w;
        }
        let ns = k;
        let ne = name_end(&bs, k);
        if ne > ns {
            let mut j = ne;
            loop {
                let w = ws_len(&bs, j);
                if w == 0 {
                    break;
                }
                j += w;
            }
            if j < n && bs[j] == 58 {
                let mut lt = false;
                for ch in c[j + 1..n - 1].chars() {
                    if line_term(ch) {
                        lt = true;
                    }
                }
                if !lt && j + 1 <= n - 1 {
                    let name = &c[ns..ne];
                    return !(name.starts_with("-webkit-") || name.starts_with("-moz-") || name.starts_with("-ms-")) || name == "-webkit-backdrop-filter";
                }
            }
        }
    }
    true
}

/// a nested rule of a style rule's block
struct Nested {
    prelude: String,
    body: String,
}

/// CssParse::read's answer
pub struct SheetRead {
    pub json: String,
    pub sels: Vec<Rc<Sel>>,
}

/// A style sheet read into the JSON above (CssParse::sheet).
pub struct CssParse {
    out: String,
    /// the selectors as DomStyle matches them, in the order of the answer
    /// (read, with a key: keep), and what each asks (selAsks), a digit each
    keep: bool,
    sels: Vec<Rc<Sel>>,
    asks: String,
    /// (keep_sheet: the rules go to ks, no JSON of the style rules is made)
    only: bool,
    ks: KeptSheet,
    keys: KeyIndex,
    /// the place in its list of the selector flat is at
    nth: usize,
    /// (each open array: nothing in it yet)
    first: Vec<bool>,
    /// what drops a declaration its property does not take (the host's,
    /// its grammars compiled once)
    valid: Rc<RefCell<CssValid>>,
}

impl CssParse {
    pub fn new() -> CssParse {
        CssParse { out: String::new(), keep: false, sels: Vec::new(), asks: String::new(), only: false, ks: KeptSheet::new(), keys: KeyIndex::new(), nth: 0, first: Vec::new(), valid: Rc::new(RefCell::new(CssValid::new())) }
    }

    /// the sheet's text as webapi.js parseSheetText reads it, as JSON
    pub fn sheet(css: &str, v: &Rc<RefCell<CssValid>>) -> String {
        let mut p = CssParse::new();
        p.valid = v.clone();
        let text = strip_comments(css);
        p.open();
        p.rules_into(&text);
        p.close();
        p.out
    }

    /// sheet, and the selectors of it for DomStyle to keep; the answer
    /// ends with [7, key, what each selector asks]
    pub fn read(css: &str, key: &str, v: &Rc<RefCell<CssValid>>) -> SheetRead {
        let mut p = CssParse::new();
        p.valid = v.clone();
        p.keep = true;
        let text = strip_comments(css);
        p.open();
        p.rules_into(&text);
        p.item();
        let end = format!("[7,\"{}\",\"{}\"]", key, p.asks);
        p.out.push_str(&end);
        p.close();
        SheetRead { json: p.out, sels: p.sels }
    }

    /// a sheet that stays here (css_keep.rs)
    pub fn keep_sheet(css: &str, v: &Rc<RefCell<CssValid>>) -> KeptSheet {
        let mut p = CssParse::new();
        p.valid = v.clone();
        p.only = true;
        let text = strip_comments(css);
        p.open();
        p.rules_into(&text);
        let mut ks = p.ks;
        ks.keys = Rc::new(p.keys);
        ks
    }

    /// the declarations whose property takes their value
    fn valid_decls(&mut self, ds: Vec<(String, String, bool)>) -> Vec<(String, String, bool)> {
        let mut out: Vec<(String, String, bool)> = Vec::new();
        for d in ds.iter() {
            if self.valid.borrow_mut().ok(&d.0, &d.1) {
                out.push((d.0.clone(), d.1.clone(), d.2));
            }
        }
        out
    }

    /// selector k of the list text is, as JSON (flat)
    pub fn selJson(text: &str, k: usize) -> String {
        let mut p = CssParse::new();
        match parse_selector_list(text) {
            Some(list) => {
                if k < list.len() {
                    p.flat(&list[k], &list[k].spec);
                }
            }
            None => {}
        }
        if p.out.is_empty() {
            return "null".to_string();
        }
        p.out
    }

    /// an item that is no style rule, written at the end of the answer
    /// from at: for the sheet kept here
    fn other(&mut self, at: usize, rule: bool) {
        if self.only {
            let j = self.out[at..].to_string();
            self.ks.other(if j.starts_with(',') { &j[1..] } else { &j }, rule);
        }
    }

    fn open(&mut self) {
        self.out.push_str("[");
        self.first.push(true);
    }

    fn close(&mut self) {
        self.out.push_str("]");
        self.first.pop();
    }

    /// a new item of the open array
    fn item(&mut self) {
        let k = self.first.len() - 1;
        if self.first[k] {
            self.first[k] = false;
        } else {
            self.out.push_str(",");
        }
    }

    /// s as a JSON string, at the end of the answer
    fn q(&mut self, s: &str) {
        let bs = bytes(&s);
        let mut plain = true;
        let mut i = 0;
        while i < bs.len() {
            let b = bs[i];
            if b == 34 || b == 92 || b < 32 || b == 0xe2 {
                plain = false;
                break;
            }
            i += 1;
        }
        if plain {
            self.out.push_str("\"");
            self.out.push_str(s);
            self.out.push_str("\"");
        } else {
            self.out.push_str(&json_str(s));
        }
    }

    /// webapi.js flatTop(s) as JSON: a selector that is one :is() or
    /// :where() of one complex selector is that one, with s's specificity
    fn flat(&mut self, s: &Complex, spec: &Vec<i64>) {
        if s.parts.len() == 1 && s.pseudo.is_empty() && s.parts[0].c.len() == 1 {
            let x = &s.parts[0].c[0];
            if x.t == "pseudo" && (x.n == "is" || x.n == "where") && x.has_list && x.list.len() == 1 {
                let inner = &x.list[0];
                if inner.pseudo.is_empty() && !inner.parts.is_empty() {
                    self.flat(inner, spec);
                    return;
                }
            }
        }
        if self.keep {
            self.sels.push(Rc::new(selFrom(s, spec, true)));
            self.asks.push_str(&selAsks(s, true).to_string());
        }
        if self.only {
            let sl = Rc::new(selFrom(s, spec, true));
            let nth = self.nth;
            self.ks.sel(s, sl, nth, &mut self.keys);
            return;
        }
        self.complex(s, spec, true);
    }

    /// a complex selector as webapi.js's object (top: flatTop's, whose
    /// pseudo-element is none and which has no rel)
    fn complex(&mut self, s: &Complex, spec: &Vec<i64>, top: bool) {
        self.out.push_str("{\"parts\":[");
        let mut k = 0;
        for p in s.parts.iter() {
            if k > 0 {
                self.out.push_str(",");
            }
            self.out.push_str("{\"c\":[");
            let mut j = 0;
            for it in p.c.iter() {
                if j > 0 {
                    self.out.push_str(",");
                }
                self.item_json(it);
                j += 1;
            }
            self.out.push_str("],\"comb\":");
            self.q(&p.comb);
            self.out.push_str("}");
            k += 1;
        }
        self.out.push_str(&format!("],\"spec\":[{},{},{}],\"pseudo\":", spec[0], spec[1], spec[2]));
        if s.pseudo.is_empty() {
            self.out.push_str("null");
        } else {
            self.q(&s.pseudo);
        }
        self.out.push_str(",\"key\":");
        self.q(&s.key);
        if !top && !s.rel.is_empty() {
            self.out.push_str(",\"rel\":");
            self.q(&s.rel);
        }
        self.out.push_str("}");
    }

    fn list_json(&mut self, l: &Vec<Complex>) {
        self.out.push_str("[");
        let mut k = 0;
        for x in l.iter() {
            if k > 0 {
                self.out.push_str(",");
            }
            self.complex(x, &x.spec, false);
            k += 1;
        }
        self.out.push_str("]");
    }

    fn item_json(&mut self, s: &SelItem) {
        self.out.push_str("{\"t\":");
        self.q(&s.t);
        if s.t == "id" || s.t == "class" {
            self.out.push_str(",\"v\":");
            self.q(&s.v);
        } else if s.t == "tag" {
            self.out.push_str(",\"v\":");
            self.q(&s.v);
            self.out.push_str(",\"raw\":");
            self.q(&s.raw);
        } else if s.t == "attr" {
            self.out.push_str(",\"n\":");
            self.q(&s.n);
            self.out.push_str(",\"op\":");
            self.q(&s.op);
            if s.has_v {
                self.out.push_str(",\"v\":");
                self.q(&s.v);
            }
            self.out.push_str(if s.ci { ",\"i\":true" } else { ",\"i\":false" });
        } else {
            self.out.push_str(",\"n\":");
            self.q(&s.n);
            if s.has_list {
                self.out.push_str(",\"list\":");
                self.list_json(&s.list);
            }
            if s.t == "pseudo" && s.n.starts_with("nth-") && !s.has_list {
                self.out.push_str(&format!(",\"a\":{},\"b\":{}", js_num(s.a), js_num(s.b)));
                if s.has_of {
                    self.out.push_str(",\"of\":");
                    self.list_json(&s.of);
                }
            }
            if s.has_arg {
                self.out.push_str(",\"arg\":");
                self.q(&s.arg);
            }
        }
        self.out.push_str("}");
    }

    /// webapi.js parseRulesInto: the rules of text into the open array
    fn rules_into(&mut self, text: &str) {
        let bs = bytes(&text);
        let n = bs.len();
        let mut i = 0;
        while i < n {
            loop {
                let w = ws_len(&bs, i);
                if w == 0 {
                    break;
                }
                i += w;
            }
            if i >= n {
                break;
            }
            if bs[i] == 125 {
                i += 1;
                continue;
            }
            let j = css_scan(&bs, i, if bs[i] == 64 { ";{" } else { "{" });
            let prelude = js_trim(&text[i..j]);
            if j >= n {
                break;
            }
            if bs[j] == 59 {
                if starts_ci(&prelude, "@import") && ws_len(&bytes(&prelude), 7) > 0 {
                    let u = import_url(&prelude);
                    if !u.is_empty() {
                        let at = self.out.len();
                        self.item();
                        self.out.push_str(&format!("[6,{}]", json_str(&u)));
                        self.other(at, false);
                    }
                }
                i = j + 1;
                continue;
            }
            if !prelude.starts_with('@') {
                let mut decls: Vec<String> = Vec::new();
                let mut nested: Vec<Nested> = Vec::new();
                i = self.split_nested_in(text, &bs, j + 1, &mut decls, &mut nested) + 1;
                self.style_rule_into(&prelude, &decls, &nested);
                continue;
            }
            let close = css_block_end(&bs, j);
            let body = if close >= n { text[j + 1..].to_string() } else { text[j + 1..close].to_string() };
            i = close + 1;
            // /^@([a-zA-Z\-]+)\s*([\s\S]*)$/
            let ne = name_end(&bytes(&prelude), 1);
            let at = if ne > 1 { lower(&prelude[1..ne]) } else { String::new() };
            let cond = if ne > 1 { js_trim(&prelude[ne..]) } else { String::new() };
            if at == "media" {
                self.item();
                self.out.push_str(&format!("[4,{},", json_str(&cond)));
                self.open();
                let was = self.ks.enterMedia(&cond);
                self.rules_into(&body);
                self.ks.leaveMedia(&was);
                self.close();
                self.out.push_str(",0]");
            } else if at == "supports" {
                self.item();
                let ok = self.valid.borrow_mut().supports(&cond);
                self.out.push_str(&format!("[12,{},{},", json_str(&cond), if ok { 1 } else { 0 }));
                self.open();
                self.ks.enter(ok);
                self.rules_into(&body);
                self.ks.leave(ok);
                self.close();
                self.out.push_str("]");
            } else if at == "layer" || at == "container" || at == "scope" || at == "document" || at == "-moz-document" {
                self.item();
                self.out.push_str(&format!("[2,{},{},", if at == "layer" { 18 } else { 0 }, if at == "layer" || at == "scope" { 1 } else { 0 }));
                self.open();
                let ok = at == "layer" || at == "scope";
                self.ks.enter(ok);
                self.rules_into(&body);
                self.ks.leave(ok);
                self.close();
                self.out.push_str("]");
            } else if at == "property" && cond.starts_with("--") {
                let at = self.out.len();
                self.property(&prelude, &body, &cond);
                self.other(at, true);
            } else {
                let ty = if at == "font-face" { 5 } else if at == "keyframes" || at == "-webkit-keyframes" { 7 } else { 0 };
                let at0 = self.out.len();
                self.item();
                self.out.push_str(&format!("[5,{},{},{}]", ty, json_str(&format!("{}{{{}}}", prelude, body)), json_str(&cond)));
                self.other(at0, true);
            }
        }
    }

    /// @property (CSS Properties and Values API 1, 3)
    fn property(&mut self, prelude: &str, body: &str, cond: &str) {
        let mut syntax: Option<String> = None;
        let mut inherits: Option<String> = None;
        let mut initial: Option<String> = None;
        // /(syntax|inherits|initial-value)\s*:\s*("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|[^;]*)/gi
        let bs = bytes(&body);
        let n = bs.len();
        let mut i = 0;
        while i < n {
            let mut key = "";
            let mut kl = 0;
            if at_ci(&bs, i, "syntax") {
                key = "syntax";
                kl = 6;
            } else if at_ci(&bs, i, "inherits") {
                key = "inherits";
                kl = 8;
            } else if at_ci(&bs, i, "initial-value") {
                key = "initial-value";
                kl = 13;
            }
            if kl == 0 {
                i += 1;
                continue;
            }
            let mut k = i + kl;
            loop {
                let w = ws_len(&bs, k);
                if w == 0 {
                    break;
                }
                k += w;
            }
            if k >= n || bs[k] != 58 {
                i += 1;
                continue;
            }
            k += 1;
            loop {
                let w = ws_len(&bs, k);
                if w == 0 {
                    break;
                }
                k += w;
            }
            let mut e = js_string_end(&bs, k);
            if e < 0 {
                let mut j = k;
                while j < n && bs[j] != 59 {
                    j += 1;
                }
                e = j as i64;
            }
            let v = js_trim(&body[k..e as usize]);
            if key == "syntax" {
                syntax = Some(v);
            } else if key == "inherits" {
                inherits = Some(v);
            } else {
                initial = Some(v);
            }
            i = if (e as usize) > i { e as usize } else { i + 1 };
        }
        // psyn: the quotes at the ends off (an empty one is none)
        let psyn: Option<String> = match &syntax {
            Some(s) => {
                if s.is_empty() {
                    None
                } else {
                    let mut x = s.clone();
                    if x.starts_with('"') || x.starts_with('\'') {
                        x = x[1..].to_string();
                    }
                    if x.ends_with('"') || x.ends_with('\'') {
                        x = x[0..x.len() - 1].to_string();
                    }
                    Some(x)
                }
            }
            None => None,
        };
        let pinh: Option<String> = match &inherits {
            Some(s) => {
                if s.is_empty() {
                    None
                } else {
                    Some(lower(s))
                }
            }
            None => None,
        };
        let inh_true = pinh.is_some() && pinh.clone().unwrap() == "true";
        let inh_ok = pinh.is_some() && (pinh.clone().unwrap() == "true" || pinh.clone().unwrap() == "false");
        let reg = psyn.is_some() && inh_ok && (psyn.clone().unwrap() == "*" || initial.is_some());
        self.item();
        let init_json = match &initial {
            Some(s) => json_str(s),
            None => "null".to_string(),
        };
        let syn = match &psyn {
            Some(s) => s.clone(),
            None => String::new(),
        };
        self.out.push_str(&format!("[3,{},{},{},{},{},{}]", json_str(&format!("{}{{{}}}", prelude, body)), json_str(cond), json_str(&syn), if inh_true { "true" } else { "false" }, init_json, if reg { 1 } else { 0 }));
    }

    /// webapi.js splitNestedIn
    fn split_nested_in(&mut self, t: &str, tb: &Vec<u8>, from: usize, decls: &mut Vec<String>, nested: &mut Vec<Nested>) -> usize {
        let n = tb.len();
        let mut i = from;
        let mut start = from;
        while i < n {
            let k = css_scan(tb, i, ";{}");
            if k >= n {
                break;
            }
            let c = tb[k];
            if c == 125 {
                push_decl(decls, &t[start..k]);
                return k;
            }
            if c == 59 {
                push_decl(decls, &t[start..k]);
                start = k + 1;
                i = k + 1;
                continue;
            }
            let close = css_block_end(tb, k);
            let pre = js_trim(&t[start..k]);
            if custom_value_prelude(&pre) {
                i = close + 1;
                continue;
            }
            let body = if close >= n { t[k + 1..].to_string() } else { t[k + 1..close].to_string() };
            nested.push(Nested { prelude: pre, body: body });
            i = close + 1;
            start = i;
        }
        if start < n {
            push_decl(decls, &t[start..]);
        }
        n
    }

    /// webapi.js styleRuleInto
    fn style_rule_into(&mut self, prelude: &str, decls: &Vec<String>, nested: &Vec<Nested>) {
        for c in prelude.chars() {
            let u = c as u32;
            if u == 11 || u == 0xa0 || u == 0x1680 || (u >= 0x2000 && u <= 0x200f) || u == 0x2028 || u == 0x2029 || u == 0x202f || u == 0x205f || u == 0x3000 || u == 0xfeff {
                return;
            }
        }
        if self.only {
            self.kept_rule(prelude, decls);
            self.nested_rules(prelude, nested);
            return;
        }
        self.item();
        self.out.push_str("[1,");
        self.q(prelude);
        self.out.push_str(",[");
        let ds = self.valid_decls(parse_declarations(&decls.join(";")));
        let mut k = 0;
        for d in ds.iter() {
            if k > 0 {
                self.out.push_str(",");
            }
            self.q(&d.0);
            self.out.push_str(",");
            self.q(&d.1);
            self.out.push_str(if d.2 { ",1" } else { ",0" });
            k += 1;
        }
        self.out.push_str("],");
        match parse_selector_list(prelude) {
            Some(list) => {
                self.out.push_str("[");
                let mut j = 0;
                for s in list.iter() {
                    if j > 0 {
                        self.out.push_str(",");
                    }
                    self.flat(s, &s.spec);
                    j += 1;
                }
                self.out.push_str("]]");
            }
            None => {
                self.out.push_str("0]");
            }
        }
        self.nested_rules(prelude, nested);
    }

    /// a style rule of a sheet that stays here
    fn kept_rule(&mut self, prelude: &str, decls: &Vec<String>) {
        match parse_selector_list(prelude) {
            Some(list) => {
                let ds = self.valid_decls(parse_declarations(&decls.join(";")));
                self.ks.rule(prelude, &ds);
                let mut j = 0;
                for s in list.iter() {
                    self.nth = j;
                    self.flat(s, &s.spec);
                    j += 1;
                }
            }
            None => {}
        }
    }

    /// the rules nested in a style rule
    fn nested_rules(&mut self, prelude: &str, nested: &Vec<Nested>) {
        for nr in nested.iter() {
            let np = &nr.prelude;
            if np.starts_with('@') {
                // (@media inside: the parent's rules under its condition)
                let cond = if starts_ci(np, "@media") {
                    let k = skip_ws(&bytes(np), 6);
                    np[k..].to_string()
                } else {
                    np.clone()
                };
                self.item();
                self.out.push_str(&format!("[4,{},", json_str(&cond)));
                self.open();
                let was = self.ks.enterMedia(&cond);
                self.rules_into(&format!("{}{{{}}}", prelude, nr.body));
                self.ks.leaveMedia(&was);
                self.close();
                self.out.push_str(",1]");
                continue;
            }
            let outer = split_comma(prelude);
            let mut sels: Vec<String> = Vec::new();
            for s in split_comma(np).iter() {
                let mut each: Vec<String> = Vec::new();
                for p in outer.iter() {
                    if s.contains('&') {
                        each.push(amp_replace(s, p));
                    } else {
                        each.push(format!("{} {}", p, s));
                    }
                }
                sels.push(each.join(", "));
            }
            self.rules_into(&format!("{}{{{}}}", sels.join(", "), nr.body));
        }
    }
}

impl Default for CssParse {
    fn default() -> Self {
        CssParse::new()
    }
}

/// a declaration's text (an @-rule in a declaration list is none)
fn push_decl(decls: &mut Vec<String>, seg: &str) {
    if !js_trim(seg).starts_with('@') {
        decls.push(seg.to_string());
    }
}

/// /^@import\s+(?:url\(\s*)?["']?([^"')\s]+)/i: the address, "" if none
fn import_url(p: &str) -> String {
    let bs = bytes(p);
    let k = skip_ws(&bs, 7);
    if at_ci(&bs, k, "url(") {
        let r = import_word(p, &bs, skip_ws(&bs, k + 4));
        if !r.is_empty() {
            return r;
        }
    }
    import_word(p, &bs, k)
}

/// ["']?([^"')\s]+) at s
fn import_word(p: &str, bs: &Vec<u8>, s: usize) -> String {
    let n = bs.len();
    let mut j = s;
    if j < n && (bs[j] == 34 || bs[j] == 39) {
        j += 1;
    }
    let st = j;
    while j < n && bs[j] != 34 && bs[j] != 39 && bs[j] != 41 && ws_len(bs, j) == 0 {
        j += clen(bs, j);
    }
    p[st..j].to_string()
}

/// webapi.js parseDeclarations (declsMemo's split, then parseDecl1)
pub fn parse_declarations(text: &str) -> Vec<(String, String, bool)> {
    let mut parts: Vec<String> = Vec::new();
    let mut fast = !(text.contains('"') || text.contains('\'') || text.contains('\\') || text.contains('[') || text.contains('{') || has_url(text));
    if fast {
        for p in text.split(';') {
            if p.contains('(') && count_byte(p, 40) != count_byte(p, 41) {
                fast = false;
                break;
            }
            parts.push(p.to_string());
        }
    }
    if !fast {
        parts = Vec::new();
        let tb = bytes(text);
        let n = tb.len();
        let mut i = 0;
        while i <= n {
            let e = css_scan(&tb, i, ";");
            parts.push(text[i..e].to_string());
            i = e + 1;
        }
    }
    let mut out: Vec<(String, String, bool)> = Vec::new();
    for p in parts.iter() {
        match parse_decl(p) {
            Some(d) => out.push(d),
            None => {}
        }
    }
    out
}

/// s.replace(/&/g, p): each & as p, with JavaScript's $ patterns in p
/// ($$, $&, $` and $')
fn amp_replace(s: &str, p: &str) -> String {
    let sb = s.as_bytes();
    let mut out = String::new();
    let mut from = 0;
    let mut i = 0;
    while i < sb.len() {
        if sb[i] != 38 {
            i += 1;
            continue;
        }
        out.push_str(&s[from..i]);
        if !p.contains('$') {
            out.push_str(p);
        } else {
            let pb = p.as_bytes();
            let mut k = 0;
            let mut f = 0;
            while k < pb.len() {
                if pb[k] == 36 && k + 1 < pb.len() {
                    let c = pb[k + 1];
                    if c == 36 || c == 38 || c == 96 || c == 39 {
                        out.push_str(&p[f..k]);
                        if c == 36 {
                            out.push('$');
                        } else if c == 38 {
                            out.push('&');
                        } else if c == 96 {
                            out.push_str(&s[0..i]);
                        } else {
                            out.push_str(&s[i + 1..]);
                        }
                        k += 2;
                        f = k;
                        continue;
                    }
                }
                k += 1;
            }
            out.push_str(&p[f..]);
        }
        i += 1;
        from = i;
    }
    out.push_str(&s[from..]);
    out
}

fn count_byte(s: &str, b: u8) -> i64 {
    let bs = bytes(&s);
    let mut n = 0;
    let mut i = 0;
    while i < bs.len() {
        if bs[i] == b {
            n += 1;
        }
        i += 1;
    }
    n
}
