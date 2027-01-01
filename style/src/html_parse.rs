// SPDX-License-Identifier: MIT
//! HtmlParse -- a page's markup read as webapi.js reads it (parseInto), for
//! webapi.js through the host (`__hostSync`, a request `U+0001 SHTML U+0001`,
//! a letter and the markup; DomStyle::call). The letter says what the nodes
//! go into: `d` a document, `f` an HTML element (innerHTML), `s` an SVG one.
//!
//! The markup crosses once and the finished tree comes back once, as fields
//! with U+0001 between them, in document order; webapi.js makes its nodes
//! from them (htmlBuild) and puts them in place at once:
//!
//!   h name (attr value)* ""   an HTML element, its children after it
//!   e name (attr value)* ""   an HTML element with no children
//!   s / v                     the same two for an SVG element
//!   t text                    a text
//!   c text                    a comment
//!   d                         a doctype
//!   /                         the children end
//!
//! A `template`'s children are its content's. A page with U+0001 in it (no
//! valid page has one) gets "": webapi.js reads that one itself.
//!
//! White space here is HTML's (ASCII), and names are lower case in ASCII.

use std::collections::HashMap;

const HTML: i64 = 1;
const SVG: i64 = 2;
const TEXT: i64 = 3;
const COMMENT: i64 = 8;
const ROOT: i64 = 9;
const DOCTYPE: i64 = 10;

struct HpNode {
    kind: i64,
    /// an element's name, a text's or comment's data
    text: String,
    /// name, value, name, value, ...
    attrs: Vec<String>,
    kids: Vec<usize>,
}

pub struct HtmlParse {
    nodes: Vec<HpNode>,
    stack: Vec<usize>,
    /// SVG's camel-case names by their lower-case ones (made when the
    /// first SVG element is met)
    svgTags: HashMap<String, String>,
    svgAttrs: HashMap<String, String>,
    svgReady: bool,
    out: String,
}

fn ws(b: u8) -> bool {
    b == 32 || (b >= 9 && b <= 13)
}

fn alpha(b: u8) -> bool {
    (b >= 65 && b <= 90) || (b >= 97 && b <= 122)
}

fn digit(b: u8) -> bool {
    b >= 48 && b <= 57
}

/// b has p (upper case where it has letters) at i, ASCII case ignored
fn at_upper(b: &Vec<u8>, i: usize, p: &Vec<u8>) -> bool {
    if i + p.len() > b.len() {
        return false;
    }
    let mut k = 0;
    while k < p.len() {
        let mut x = b[i + k];
        if x >= 97 && x <= 122 {
            x -= 32;
        }
        if x != p[k] {
            return false;
        }
        k += 1;
    }
    true
}

/// `<![CDATA[` at i
fn is_cdata(b: &Vec<u8>, i: usize) -> bool {
    i + 9 <= b.len() && b[i] == 60 && b[i + 1] == 33 && b[i + 2] == 91 && b[i + 3] == 67 && b[i + 4] == 68 && b[i + 5] == 65 && b[i + 6] == 84 && b[i + 7] == 65 && b[i + 8] == 91
}

/// the next byte c from i, b.len() when there is none
fn find1(b: &Vec<u8>, i: usize, c: u8) -> usize {
    let n = b.len();
    let mut k = i;
    while k < n && b[k] != c {
        k += 1;
    }
    k
}

/// the next c, c, d from i (`-->`, `]]>`), b.len() when there is none
fn find3(b: &Vec<u8>, i: usize, c: u8, d: u8) -> usize {
    let n = b.len();
    let mut k = i;
    while k + 3 <= n {
        if b[k] == c && b[k + 1] == c && b[k + 2] == d {
            return k;
        }
        k += 1;
    }
    n
}

fn entity(e: &str) -> &'static str {
    match e {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        "copy" => "\u{a9}",
        "reg" => "\u{ae}",
        "trade" => "\u{2122}",
        "hellip" => "\u{2026}",
        "mdash" => "\u{2014}",
        "ndash" => "\u{2013}",
        "lsquo" => "\u{2018}",
        "rsquo" => "\u{2019}",
        "ldquo" => "\u{201c}",
        "rdquo" => "\u{201d}",
        "bull" => "\u{2022}",
        "middot" => "\u{b7}",
        "laquo" => "\u{ab}",
        "raquo" => "\u{bb}",
        "times" => "\u{d7}",
        "divide" => "\u{f7}",
        "euro" => "\u{20ac}",
        "pound" => "\u{a3}",
        "yen" => "\u{a5}",
        "cent" => "\u{a2}",
        "sect" => "\u{a7}",
        "deg" => "\u{b0}",
        "plusmn" => "\u{b1}",
        "para" => "\u{b6}",
        "larr" => "\u{2190}",
        "rarr" => "\u{2192}",
        "uarr" => "\u{2191}",
        "darr" => "\u{2193}",
        "auml" => "\u{e4}",
        "ouml" => "\u{f6}",
        "uuml" => "\u{fc}",
        "Auml" => "\u{c4}",
        "Ouml" => "\u{d6}",
        "Uuml" => "\u{dc}",
        "aring" => "\u{e5}",
        "Aring" => "\u{c5}",
        "szlig" => "\u{df}",
        "eacute" => "\u{e9}",
        "egrave" => "\u{e8}",
        "zwj" => "\u{200d}",
        "zwnj" => "\u{200c}",
        "shy" => "\u{ad}",
        "ensp" => "\u{2002}",
        "emsp" => "\u{2003}",
        "thinsp" => "\u{2009}",
        "check" => "\u{2713}",
        _ => "",
    }
}

/// html[from..to] with its character references as their characters
fn decode(html: &str, b: &Vec<u8>, from: usize, to: usize) -> String {
    let mut i = from;
    while i < to && b[i] != 38 {
        i += 1;
    }
    if i >= to {
        return html[from..to].to_string();
    }
    let mut out = String::new();
    let mut at = from;
    while i < to {
        if b[i] != 38 {
            i += 1;
            continue;
        }
        let mut k = i + 1;
        if k < to && b[k] == 35 {
            k += 1;
            let hex = k + 1 < to && (b[k] | 32) == 120 && is_hex(b[k + 1]);
            if hex {
                k += 1;
            }
            let ds = k;
            let mut cp: u32 = 0;
            while k < to && (digit(b[k]) || (hex && is_hex(b[k]))) {
                let x = b[k] as u32;
                let v = if x >= 97 { x - 87 } else if x >= 65 { x - 55 } else { x - 48 };
                if cp < 0x110000 {
                    cp = cp * (if hex { 16 } else { 10 }) + v;
                }
                k += 1;
            }
            if k == ds {
                i += 1;
                continue;
            }
            out.push_str(&html[at..i]);
            if cp <= 1 || cp >= 0x110000 || (cp >= 0xd800 && cp <= 0xdfff) {
                out.push('\u{fffd}');
            } else {
                out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
            }
        } else {
            if k >= to || !alpha(b[k]) {
                i += 1;
                continue;
            }
            while k < to && (alpha(b[k]) || digit(b[k])) {
                k += 1;
            }
            let e = entity(&html[i + 1..k]);
            if e.is_empty() {
                i = k;
                continue;
            }
            out.push_str(&html[at..i]);
            out.push_str(e);
        }
        if k < to && b[k] == 59 {
            k += 1;
        }
        i = k;
        at = k;
    }
    out.push_str(&html[at..to]);
    out
}

fn is_hex(b: u8) -> bool {
    digit(b) || (b >= 97 && b <= 102) || (b >= 65 && b <= 70)
}

fn is_void(t: &str) -> bool {
    matches!(t, "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr")
}

fn is_raw(t: &str) -> bool {
    matches!(t, "script" | "style" | "textarea" | "title" | "xmp" | "iframe" | "noembed" | "noframes" | "plaintext")
}

/// a start tag that closes an open <p>
fn closes_p(t: &str) -> bool {
    matches!(
        t,
        "address" | "article" | "aside" | "blockquote" | "details" | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "form" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header" | "hgroup" | "hr" | "main" | "menu" | "nav" | "ol" | "p" | "pre" | "section" | "table" | "ul"
    )
}

/// what the search for an element to close stops at
fn is_scope(t: &str) -> bool {
    matches!(t, "div" | "ul" | "ol" | "table" | "body" | "html" | "dl" | "select" | "tbody" | "thead" | "tfoot" | "tr" | "td" | "th")
}

fn is_section(t: &str) -> bool {
    t == "tbody" || t == "thead" || t == "tfoot"
}

/// a start tag's own kind, which an open element of it ends at:
/// 1 cells, 2 rows, 3 table sections, 0 none of them
fn table_part(t: &str) -> i64 {
    if t == "td" || t == "th" {
        1
    } else if t == "tr" {
        2
    } else if is_section(t) {
        3
    } else {
        0
    }
}

/// the start tag `t` ends an open `o` (dt and dd, option and optgroup)
fn closes_same(t: &str, o: &str) -> bool {
    if t == "dt" || t == "dd" {
        return o == "dt" || o == "dd";
    }
    if t == "option" {
        return o == "option";
    }
    t == "optgroup" && (o == "option" || o == "optgroup")
}

impl HtmlParse {
    /// the nodes of the markup, as the fields above
    pub fn parse(into: &str, html: &str) -> String {
        let mut p = HtmlParse { nodes: Vec::new(), stack: Vec::new(), svgTags: HashMap::new(), svgAttrs: HashMap::new(), svgReady: false, out: String::new() };
        let root = if into == "s" { SVG } else if into == "d" { ROOT } else { HTML };
        p.node(root, "");
        p.stack.push(0);
        if !p.read(html, into == "d") {
            return String::new();
        }
        p.write();
        p.out.clone()
    }

    fn node(&mut self, kind: i64, text: &str) -> usize {
        self.nodes.push(HpNode { kind, text: text.to_string(), attrs: Vec::new(), kids: Vec::new() });
        self.nodes.len() - 1
    }

    fn cur(&self) -> usize {
        self.stack[self.stack.len() - 1]
    }

    /// a new node, the last child of the one that is open
    fn add(&mut self, kind: i64, text: &str) -> usize {
        let at = self.node(kind, text);
        let c = self.cur();
        self.nodes[c].kids.push(at);
        at
    }

    /// a text, joined to one before it
    fn text(&mut self, t: &str) {
        if t.is_empty() {
            return;
        }
        let c = self.cur();
        let n = self.nodes[c].kids.len();
        if n > 0 {
            let last = self.nodes[c].kids[n - 1];
            if self.nodes[last].kind == TEXT {
                self.nodes[last].text.push_str(t);
                return;
            }
        }
        self.add(TEXT, t);
    }

    /// an HTML <template>: what is in it stands apart (its content)
    fn is_tpl(&self, at: usize) -> bool {
        self.nodes[at].kind == HTML && self.nodes[at].text == "template"
    }

    fn svg_names(&mut self) {
        if self.svgReady {
            return;
        }
        self.svgReady = true;
        let tags = "altGlyph altGlyphDef altGlyphItem animateColor animateMotion animateTransform clipPath feBlend feColorMatrix feComponentTransfer feComposite feConvolveMatrix feDiffuseLighting feDisplacementMap feDistantLight feDropShadow feFlood feFuncA feFuncB feFuncG feFuncR feGaussianBlur feImage feMerge feMergeNode feMorphology feOffset fePointLight feSpecularLighting feSpotLight feTile feTurbulence foreignObject glyphRef linearGradient radialGradient textPath";
        for t in tags.split(' ') {
            self.svgTags.insert(t.to_ascii_lowercase(), t.to_string());
        }
        let attrs = "attributeName attributeType baseFrequency baseProfile calcMode clipPathUnits diffuseConstant edgeMode filterUnits glyphRef gradientTransform gradientUnits kernelMatrix kernelUnitLength keyPoints keySplines keyTimes lengthAdjust limitingConeAngle markerHeight markerUnits markerWidth maskContentUnits maskUnits numOctaves pathLength patternContentUnits patternTransform patternUnits pointsAtX pointsAtY pointsAtZ preserveAlpha preserveAspectRatio primitiveUnits refX refY repeatCount repeatDur requiredExtensions requiredFeatures specularConstant specularExponent spreadMethod startOffset stdDeviation stitchTiles surfaceScale systemLanguage tableValues targetX targetY textLength viewBox viewTarget xChannelSelector yChannelSelector zoomAndPan";
        for a in attrs.split(' ') {
            self.svgAttrs.insert(a.to_ascii_lowercase(), a.to_string());
        }
    }

    /// the document's <html> (its first element), or its <head> or <body>; -1 none
    fn page_part(&self, name: &str) -> i64 {
        let mut h: i64 = -1;
        for k in self.nodes[0].kids.iter() {
            let kind = self.nodes[*k].kind;
            if kind == HTML || kind == SVG {
                h = *k as i64;
                break;
            }
        }
        if h < 0 {
            return -1;
        }
        let hu = h as usize;
        if name == "html" {
            return if self.nodes[hu].text == "html" { h } else { -1 };
        }
        // (a template's children are not its own)
        if self.is_tpl(hu) {
            return -1;
        }
        for k in self.nodes[hu].kids.iter() {
            let kind = self.nodes[*k].kind;
            if (kind == HTML || kind == SVG) && self.nodes[*k].text == name {
                return *k as i64;
            }
        }
        -1
    }

    fn give(&mut self, at: usize, name: &str, value: &str) {
        let mut k = 0;
        while k < self.nodes[at].attrs.len() {
            // (the first of two of a name stands)
            if self.nodes[at].attrs[k] == name {
                return;
            }
            k += 2;
        }
        self.nodes[at].attrs.push(name.to_string());
        self.nodes[at].attrs.push(value.to_string());
    }

    fn read(&mut self, html: &str, page: bool) -> bool {
        let b: Vec<u8> = html.as_bytes().to_vec();
        let n = b.len();
        if find1(&b, 0, 1) < n {
            return false;
        }
        let doctype: Vec<u8> = "<!DOCTYPE".as_bytes().to_vec();
        let mut i = 0;
        while i < n {
            let lt = find1(&b, i, 60);
            if lt > i {
                let t = decode(html, &b, i, lt);
                self.text(&t);
            }
            if lt >= n {
                break;
            }
            i = lt;
            let c1 = if i + 1 < n { b[i + 1] } else { 0 };
            if c1 == 33 {
                if i + 3 < n && b[i + 2] == 45 && b[i + 3] == 45 {
                    // (<!--> and <!---> close at once: an empty comment)
                    if i + 4 < n && b[i + 4] == 62 {
                        self.add(COMMENT, "");
                        i += 5;
                        continue;
                    }
                    if i + 5 < n && b[i + 4] == 45 && b[i + 5] == 62 {
                        self.add(COMMENT, "");
                        i += 6;
                        continue;
                    }
                    let end = find3(&b, i + 4, 45, 62);
                    self.add(COMMENT, &html[i + 4..end]);
                    i = end + 3;
                    continue;
                }
                if at_upper(&b, i, &doctype) {
                    if page {
                        let d = self.node(DOCTYPE, "");
                        self.nodes[0].kids.push(d);
                    }
                    i = find1(&b, i, 62) + 1;
                    continue;
                }
                if is_cdata(&b, i) {
                    let e3 = find3(&b, i, 93, 62);
                    if e3 > i + 9 {
                        self.text(&html[i + 9..e3]);
                    }
                    i = e3 + 3;
                    continue;
                }
            }
            if c1 == 47 {
                i = self.end_tag(html, &b, i);
                continue;
            }
            if c1 == 33 || c1 == 63 {
                // a bogus comment: <? keeps its ?, <! drops the !
                let e4 = find1(&b, i, 62);
                let from = if c1 == 63 { i + 1 } else { i + 2 };
                self.add(COMMENT, &html[from..e4]);
                i = e4 + 1;
                continue;
            }
            if !alpha(c1) {
                self.text("<");
                i += 1;
                continue;
            }
            i = self.start_tag(html, &b, i, page);
        }
        true
    }

    /// the end tag at i; where the markup goes on
    fn end_tag(&mut self, html: &str, b: &Vec<u8>, i: usize) -> usize {
        let n = b.len();
        if i + 2 >= n {
            self.text("</");
            return n;
        }
        let gt = find1(b, i + 2, 62);
        if !alpha(b[i + 2]) || gt >= n {
            // </> is dropped; </ and anything but a letter is a comment
            // up to the next >
            if gt == i + 2 {
                return i + 3;
            }
            self.add(COMMENT, &html[i + 2..gt]);
            return gt + 1;
        }
        let mut e = i + 2;
        while e < n && !ws(b[e]) && b[e] != 47 && b[e] != 62 {
            e += 1;
        }
        let name = html[i + 2..e].to_ascii_lowercase();
        let mut k = self.stack.len() - 1;
        while k > 0 {
            let q = self.stack[k];
            if self.nodes[q].text == name || (self.nodes[q].kind == SVG && self.nodes[q].text.to_ascii_lowercase() == name) {
                self.stack.truncate(k);
                break;
            }
            k -= 1;
        }
        gt + 1
    }

    /// the start tag at i, and the text of an element that holds only text;
    /// where the markup goes on
    fn start_tag(&mut self, html: &str, b: &Vec<u8>, i: usize, page: bool) -> usize {
        let n = b.len();
        let mut j = i + 1;
        while j < n && !ws(b[j]) && b[j] != 47 && b[j] != 62 {
            j += 1;
        }
        let tag = html[i + 1..j].to_ascii_lowercase();
        // its attributes: name, value, ...
        let mut attrs: Vec<String> = Vec::new();
        let mut selfClose = false;
        loop {
            while j < n && ws(b[j]) {
                j += 1;
            }
            if j >= n {
                break;
            }
            let ch = b[j];
            if ch == 62 {
                j += 1;
                break;
            }
            if ch == 47 {
                if j + 1 < n && b[j + 1] == 62 {
                    selfClose = true;
                    j += 2;
                    break;
                }
                j += 1;
                continue;
            }
            if ch == 34 || ch == 39 || ch == 61 {
                j += 1;
                continue;
            }
            let ns = j;
            let mut nul = false;
            while j < n && !ws(b[j]) && b[j] != 34 && b[j] != 39 && b[j] != 62 && b[j] != 47 && b[j] != 61 {
                if b[j] == 0 {
                    nul = true;
                }
                j += 1;
            }
            let ne = j;
            while j < n && ws(b[j]) {
                j += 1;
            }
            let mut value = String::new();
            if j < n && b[j] == 61 {
                j += 1;
                while j < n && ws(b[j]) {
                    j += 1;
                }
                if j < n && (b[j] == 34 || b[j] == 39) {
                    let qe = find1(b, j + 1, b[j]);
                    value = decode(html, b, j + 1, qe);
                    j = if qe < n { qe + 1 } else { n };
                } else {
                    let vs = j;
                    while j < n && !ws(b[j]) && b[j] != 62 {
                        j += 1;
                    }
                    value = decode(html, b, vs, j);
                }
            }
            if !nul {
                attrs.push(html[ns..ne].to_string());
                attrs.push(value);
            }
        }
        let parent = self.cur();
        let inSvg = self.nodes[parent].kind == SVG && self.nodes[parent].text != "foreignObject";
        if inSvg || tag == "svg" {
            self.svg_names();
            let name = match self.svgTags.get(&tag) {
                Some(x) => x.clone(),
                None => tag.clone(),
            };
            let el = self.add(SVG, &name);
            let mut a = 0;
            while a < attrs.len() {
                let l = attrs[a].to_ascii_lowercase();
                let an = match self.svgAttrs.get(&l) {
                    Some(x) => x.clone(),
                    None => l.clone(),
                };
                self.give(el, &an, &attrs[a + 1]);
                a += 2;
            }
            if !selfClose {
                self.stack.push(el);
            }
            return j;
        }
        self.implied(&tag);
        if page && (tag == "html" || tag == "head" || tag == "body") {
            let have = self.page_part(&tag);
            if have >= 0 {
                let hu = have as usize;
                let mut a = 0;
                while a < attrs.len() {
                    let l = attrs[a].to_ascii_lowercase();
                    self.give(hu, &l, &attrs[a + 1]);
                    a += 2;
                }
                let mut open = false;
                for s in self.stack.iter() {
                    if *s == hu {
                        open = true;
                    }
                }
                if !open {
                    self.stack.push(hu);
                }
                return j;
            }
        }
        let el = self.add(HTML, &tag);
        let mut a = 0;
        while a < attrs.len() {
            let l = attrs[a].to_ascii_lowercase();
            self.give(el, &l, &attrs[a + 1]);
            a += 2;
        }
        if is_raw(&tag) {
            return self.raw_text(html, b, j, el, &tag);
        }
        if !is_void(&tag) {
            self.stack.push(el);
        }
        j
    }

    /// the end tags a start tag implies, and a table's implied sections and rows
    fn implied(&mut self, tag: &str) {
        let part = table_part(tag);
        let mut k = self.stack.len() - 1;
        if part > 0 {
            // a cell, row or section start closes the open one, up to its table
            while k > 0 {
                let q = self.stack[k];
                if self.is_tpl(q) || self.nodes[q].text == "table" {
                    break;
                }
                if table_part(&self.nodes[q].text) == part {
                    self.stack.truncate(k);
                    break;
                }
                k -= 1;
            }
            let c = self.cur();
            if self.nodes[c].text == "table" {
                if part < 3 {
                    let s = self.add(HTML, "tbody");
                    self.stack.push(s);
                }
            }
            let c2 = self.cur();
            if part == 1 && is_section(&self.nodes[c2].text) {
                let r = self.add(HTML, "tr");
                self.stack.push(r);
            }
            return;
        }
        let pc = closes_p(tag);
        while k > 0 {
            let q = self.stack[k];
            if self.is_tpl(q) {
                break;
            }
            let t = &self.nodes[q].text;
            if (tag == "li" && t == "li") || (pc && t == "p") || closes_same(tag, t) {
                // (an <optgroup> ends the open option and the group it is in)
                let group = tag == "optgroup" && t == "option" && k > 1 && self.nodes[self.stack[k - 1]].text == "optgroup";
                self.stack.truncate(if group { k - 1 } else { k });
                break;
            }
            if is_scope(t) {
                break;
            }
            k -= 1;
        }
    }

    /// the text of a script, a style, a title, ... from i to its end tag
    fn raw_text(&mut self, html: &str, b: &Vec<u8>, i: usize, el: usize, tag: &str) -> usize {
        let n = b.len();
        let close: Vec<u8> = format!("</{}", tag.to_ascii_uppercase()).as_bytes().to_vec();
        let mut e = i;
        let mut next = n;
        loop {
            e = find1(b, e, 60);
            if e >= n {
                e = n;
                break;
            }
            if at_upper(b, e, &close) {
                let mut k = e + close.len();
                while k < n && ws(b[k]) {
                    k += 1;
                }
                if k < n && b[k] == 62 {
                    next = k + 1;
                    break;
                }
            }
            e += 1;
        }
        let mut from = i;
        let mut to = e;
        if tag == "script" {
            // (an XHTML page's script in <![CDATA[ ]]>)
            let mut f = i;
            while f < e && ws(b[f]) {
                f += 1;
            }
            let mut g = e;
            while g > f && ws(b[g - 1]) {
                g -= 1;
            }
            if g >= f + 12 && is_cdata(b, f) && b[g - 3] == 93 && b[g - 2] == 93 && b[g - 1] == 62 {
                from = f + 9;
                to = g - 3;
            }
        }
        if to > from {
            let t = if tag == "textarea" || tag == "title" {
                let s = if b[from] == 10 { from + 1 } else { from };
                decode(html, b, s, to)
            } else {
                html[from..to].to_string()
            };
            let x = self.node(TEXT, &t);
            self.nodes[el].kids.push(x);
        }
        next
    }

    /// the nodes under the root, written out (an open element's place and
    /// how many of its children are written, kept here: markup can nest
    /// deeper than a stack of calls)
    fn write(&mut self) {
        // (a literal with a control character pushed as it is loses it in
        // Ranger's JS output; one bound first keeps it)
        let end = "\u{1}/";
        let mut open: Vec<usize> = vec![0];
        let mut done: Vec<usize> = vec![0];
        while !open.is_empty() {
            let d = open.len() - 1;
            let at = open[d];
            let k = done[d];
            if k >= self.nodes[at].kids.len() {
                open.truncate(d);
                done.truncate(d);
                if d > 0 {
                    self.out.push_str(end);
                }
                continue;
            }
            done[d] = k + 1;
            let kid = self.nodes[at].kids[k];
            if self.put(kid) {
                open.push(kid);
                done.push(0);
            }
        }
    }

    /// one node, without its children; whether it has any
    fn put(&mut self, at: usize) -> bool {
        let sep = "\u{1}";
        if !self.out.is_empty() {
            self.out.push_str(sep);
        }
        let kind = self.nodes[at].kind;
        if kind == TEXT || kind == COMMENT {
            self.out.push_str(if kind == TEXT { "t\u{1}" } else { "c\u{1}" });
            self.out.push_str(&self.nodes[at].text);
            return false;
        }
        if kind == DOCTYPE {
            self.out.push('d');
            return false;
        }
        let leaf = self.nodes[at].kids.is_empty();
        let html = kind == HTML;
        if html {
            self.out.push_str(if leaf { "e\u{1}" } else { "h\u{1}" });
        } else {
            self.out.push_str(if leaf { "v\u{1}" } else { "s\u{1}" });
        }
        self.out.push_str(&self.nodes[at].text);
        // (each attribute's name after a U+0001, and its value after one;
        // the one after the last makes the empty field that ends them)
        self.out.push_str(sep);
        for a in self.nodes[at].attrs.iter() {
            self.out.push_str(a);
            self.out.push_str(sep);
        }
        !leaf
    }
}
