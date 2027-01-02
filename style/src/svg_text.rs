//! The markup of an inline <svg> for the host's painter (webapi.js
//! serializeSvg): what DomStyle's rxSvg needs of numbers, attributes and
//! text, with nothing of the page in it.

use crate::dom_tree::{is_nan, js_num, js_round, nan, parse_float};
const PI: f64 = 3.141592653589793;

/// the place of an attribute (-1 none)
pub fn attr_in(attrs: &Vec<(String, String)>, name: &str) -> i64 {
    let mut i = 0;
    while i < attrs.len() {
        if attrs[i].0 == name {
            return i as i64;
        }
        i += 1;
    }
    -1
}

pub fn escape_attr(s: &str) -> String {
    if !s.contains('&') && !s.contains('"') && !s.contains('\u{a0}') {
        return s.to_string();
    }
    s.replace("&", "&amp;").replace("\"", "&quot;").replace("\u{a0}", "&nbsp;")
}

pub fn escape_text(s: &str) -> String {
    if !s.contains('&') && !s.contains('<') && !s.contains('>') && !s.contains('\u{a0}') {
        return s.to_string();
    }
    s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\u{a0}", "&nbsp;")
}

/// v with each currentColor (in any case) the colour
pub fn current_color(v: &str, color: &str) -> String {
    if v.len() < 12 {
        return v.to_string();
    }
    let low = v.to_lowercase();
    if low.len() != v.len() || !low.contains("currentcolor") {
        return v.to_string();
    }
    let mut out = String::new();
    let mut at = 0;
    while at < v.len() {
        let f = low[at..].find("currentcolor");
        if f.is_none() {
            break;
        }
        let q = at + f.unwrap();
        out.push_str(&v[at..q]);
        out.push_str(color);
        at = q + 12;
    }
    out.push_str(&v[at..]);
    out
}

/// webapi.js fmtNum: to two decimals
pub fn js_num2(x: f64) -> String {
    js_num(js_round(x * 100.0) / 100.0)
}

/// the number of a value that is digits and px alone, else NaN
pub fn only_px(v: &str) -> f64 {
    if !v.ends_with("px") {
        return nan();
    }
    let t = &v[0..v.len() - 2];
    if digits(t) {
        parse_float(t)
    } else {
        nan()
    }
}

fn digits(t: &str) -> bool {
    if t.is_empty() {
        return false;
    }
    for b in t.bytes() {
        if !((b >= 48 && b <= 57) || b == 46) {
            return false;
        }
    }
    true
}

/// the viewBox of an <svg> as x, y, w, h; empty without a usable one
pub fn view_box(attrs: &Vec<(String, String)>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    let k = attr_in(attrs, "viewBox");
    if k < 0 {
        return out;
    }
    let t = attrs[k as usize].1.replace(",", " ").replace("\n", " ").replace("\t", " ");
    for p in t.split(' ') {
        if !p.is_empty() {
            out.push(parse_float(p));
        }
    }
    if out.len() != 4 || is_nan(out[0]) || is_nan(out[1]) || !(out[2] > 0.0) || !(out[3] > 0.0) {
        return Vec::new();
    }
    out
}

/// webapi.js svgOwnPar: a preserveAspectRatio the host's painter does not
/// follow (it fits every viewBox as xMidYMid meet)
pub fn svg_own_ratio(attrs: &Vec<(String, String)>) -> bool {
    let k = attr_in(attrs, "preserveAspectRatio");
    if k < 0 || view_box(attrs).is_empty() {
        return false;
    }
    let mut al = String::new();
    let mut fit = String::new();
    for p in attrs[k as usize].1.split(' ') {
        if p.is_empty() || (al.is_empty() && p == "defer") {
            continue;
        }
        if al.is_empty() {
            al = p.to_string();
        } else if fit.is_empty() {
            fit = p.to_string();
        }
    }
    let other = al == "none" || (al != "xMidYMid" && al.len() == 8 && al.starts_with("xM") && (al[4..].starts_with("YM")));
    other || fit == "slice"
}

/// webapi.js svgViewMatrix for a preserveAspectRatio of its own, as the
/// group the drawing goes in
pub fn svg_view_group(attrs: &Vec<(String, String)>, w: f64, h: f64) -> String {
    let m = svg_view_matrix(attrs, w, h);
    format!("<g transform=\"matrix({} 0 0 {} {} {})\">", js_num2(m[0]), js_num2(m[1]), js_num2(m[2]), js_num2(m[3]))
}

/// webapi.js svgViewMatrix: the scales and the translation of a viewBox
pub fn svg_view_matrix(attrs: &Vec<(String, String)>, w: f64, h: f64) -> Vec<f64> {
    let vb = view_box(attrs);
    if vb.len() != 4 || !(w > 0.0) || !(h > 0.0) {
        return vec![1.0, 1.0, 0.0, 0.0];
    }
    let k = attr_in(attrs, "preserveAspectRatio");
    let mut al = String::new();
    let mut fit = String::new();
    let par = if k >= 0 { attrs[k as usize].1.clone() } else { String::new() };
    for p in par.split(' ') {
        if p.is_empty() || (al.is_empty() && p == "defer") {
            continue;
        }
        if al.is_empty() {
            al = p.to_string();
        } else if fit.is_empty() {
            fit = p.to_string();
        }
    }
    let mut sx = w / vb[2];
    let mut sy = h / vb[3];
    if al != "none" {
        let s = if fit == "slice" { if sx > sy { sx } else { sy } } else if sx < sy { sx } else { sy };
        sx = s;
        sy = s;
    }
    let mut tx = 0.0 - vb[0] * sx;
    let mut ty = 0.0 - vb[1] * sy;
    if al != "none" {
        let sh = al.len() == 8 && al.starts_with("xM");
        let x = if sh { al[1..4].to_string() } else { "Mid".to_string() };
        let y = if sh { al[5..8].to_string() } else { "Mid".to_string() };
        if x == "Mid" {
            tx += (w - vb[2] * sx) / 2.0;
        } else if x == "Max" {
            tx += w - vb[2] * sx;
        }
        if y == "Mid" {
            ty += (h - vb[3] * sy) / 2.0;
        } else if y == "Max" {
            ty += h - vb[3] * sy;
        }
    }
    vec![sx, sy, tx, ty]
}

/// webapi.js svgUsedSize (NaN for its null): the size CSS gives in px,
/// else the attribute's, else dflt
pub fn svg_used_size(css: &str, attrs: &Vec<(String, String)>, name: &str, dflt: f64) -> f64 {
    let neg = css.starts_with('-');
    let v = only_px(if neg { &css[1..] } else { css });
    if !is_nan(v) {
        return if neg { 0.0 - v } else { v };
    }
    let k = attr_in(attrs, name);
    if k >= 0 {
        let t = attrs[k as usize].1.trim().to_string();
        let u = if t.ends_with("px") { t[0..t.len() - 2].to_string() } else { t };
        return if digits(&u) { parse_float(&u) } else { nan() };
    }
    if !css.is_empty() && css != "auto" {
        return nan();
    }
    dflt
}

/// the paint properties written on a shape, in order (a gradient's stop
/// has its own two)
pub fn svg_paint(stop: bool) -> Vec<&'static str> {
    if stop {
        return vec!["stop-color", "stop-opacity"];
    }
    vec!["fill", "stroke", "stroke-width", "fill-opacity", "stroke-opacity", "opacity", "fill-rule", "stroke-linecap", "stroke-linejoin", "stroke-dasharray", "stroke-dashoffset", "stroke-miterlimit"]
}

/// whether an attribute is written from the style, not as it is
pub fn svg_painted(n: &str) -> bool {
    match n {
        "fill" | "stroke" | "stroke-width" | "fill-opacity" | "stroke-opacity" | "opacity" | "fill-rule" | "stroke-linecap" | "stroke-linejoin" | "stroke-dasharray" | "stroke-dashoffset" | "stroke-miterlimit" | "stop-color" | "stop-opacity" => true,
        _ => false,
    }
}

/// what an attribute's length in % is of: 1 the picture's width, 2 its
/// height, 3 its diagonal; 0 it is no such length
pub fn svg_axis(n: &str) -> i64 {
    match n {
        "x" | "width" | "cx" | "x1" | "x2" | "rx" => 1,
        "y" | "height" | "cy" | "y1" | "y2" | "ry" => 2,
        "r" => 3,
        _ => 0,
    }
}

/// name's own member of a node's style set (one there keeps its place)
pub fn put_own(names: &mut Vec<usize>, vals: &mut Vec<String>, n: usize, v: String) {
    let mut i = 0;
    while i < names.len() {
        if names[i] == n {
            vals[i] = v;
            return;
        }
        i += 1;
    }
    names.push(n);
    vals.push(v);
}

/// whether an SVG attribute stands for a property: 1, 2 a length (px when
/// it has no unit)
pub fn svg_hint(n: &str) -> i64 {
    match n {
        "font-size" | "letter-spacing" | "word-spacing" | "baseline-shift" => 2,
        "fill" | "stroke" | "stroke-width" | "opacity" | "fill-opacity" | "stroke-opacity" | "display" | "visibility" | "transform" | "fill-rule" | "stroke-linecap" | "stroke-linejoin" | "stop-color" | "stop-opacity" => 1,
        "stroke-dasharray" | "stroke-dashoffset" | "stroke-miterlimit" | "clip-rule" | "color" | "cursor" | "pointer-events" | "paint-order" | "shape-rendering" | "text-rendering" | "image-rendering" => 1,
        "font-family" | "font-weight" | "font-style" | "font-variant" | "font-stretch" | "text-anchor" | "dominant-baseline" | "alignment-baseline" => 1,
        "text-decoration" | "writing-mode" | "direction" | "unicode-bidi" | "marker-start" | "marker-mid" | "marker-end" | "vector-effect" => 1,
        "flood-color" | "flood-opacity" | "lighting-color" | "color-interpolation" | "color-interpolation-filters" => 1,
        _ => 0,
    }
}

/// a width or height attribute as a length: a bare number in px
pub fn px_hint(v: &str) -> String {
    if digits(v) {
        format!("{}px", v)
    } else {
        v.to_string()
    }
}

/// [-+]digits[.digits][e[-+]digits], the whole of t
pub fn is_number(t: &str) -> bool {
    let bs = t.as_bytes();
    let mut i = 0;
    if i < bs.len() && (bs[i] == 43 || bs[i] == 45) {
        i += 1;
    }
    let mut n = 0;
    while i < bs.len() && bs[i] >= 48 && bs[i] <= 57 {
        i += 1;
        n += 1;
    }
    if i < bs.len() && bs[i] == 46 {
        i += 1;
        while i < bs.len() && bs[i] >= 48 && bs[i] <= 57 {
            i += 1;
            n += 1;
        }
    }
    if n == 0 {
        return false;
    }
    if i < bs.len() && (bs[i] == 101 || bs[i] == 69) {
        i += 1;
        if i < bs.len() && (bs[i] == 43 || bs[i] == 45) {
            i += 1;
        }
        let d = i;
        while i < bs.len() && bs[i] >= 48 && bs[i] <= 57 {
            i += 1;
        }
        if i == d {
            return false;
        }
    }
    i == bs.len()
}

// ---- text over the picture, patterns and markers (webapi.js svgTexts,
// patternDef, svgMarkers)

/// webapi.js CANVAS_W: Arial's widths of U+0020 to U+007E
const WIDTHS: &str = "278 278 355 556 556 889 667 191 333 333 389 584 278 333 278 278 556 556 556 556 556 556 556 556 556 556 278 278 584 584 584 556 1015 667 667 722 722 667 611 778 722 278 500 667 556 833 722 778 667 778 722 667 611 722 667 944 667 667 611 278 278 278 469 556 333 556 556 500 556 556 278 556 556 222 222 500 222 833 556 556 556 556 333 500 278 556 500 722 500 500 500 334 260 334 584";
/// the letters U+00C0 to U+024F without their marks (? none)
const LATIN: &str = "AAAAAA?CEEEEIIII?NOOOOO??UUUUY??aaaaaa?ceeeeiiii?nooooo??uuuuy?yAaAaAaCcCcCcCcDd??EeEeEeEeEeGgGgGgGgHh??IiIiIiIiI???JjKk?LlLlLl????NnNnNn???OoOoOo??RrRrRrSsSsSsSsTtTt??UuUuUuUuUuUuWwYyYZzZzZz?????????????????????????????????Oo?????????????Uu????????????????????????????AaIiOoUuUuUuUuUu?AaAa????GgKkOoOo??j???Gg??NnAa????AaAaEeEeIiIiOoOoRrRrUuUuSsTt??Hh??????AaEeOoOoOoOoYy????????????????????????????";

pub fn char_widths() -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for p in WIDTHS.split(' ') {
        out.push(parse_float(p));
    }
    out
}

/// webapi.js canvasTextWidth
pub fn text_width(s: &str, size: f64, weight: &str, ws: &Vec<f64>) -> f64 {
    let lat: Vec<u8> = LATIN.as_bytes().to_vec();
    let mut w: f64 = 0.0;
    for ch in s.chars() {
        let c = ch as i64;
        if c >= 32 && c <= 126 {
            w += ws[(c - 32) as usize];
        } else if c >= 192 && c <= 591 {
            let b = lat[(c - 192) as usize];
            w += if b == 63 { 556.0 } else { ws[(b as usize) - 32] };
        } else if (c >= 11904 && c <= 40959) || (c >= 44032 && c <= 55215) || (c >= 65280 && c <= 65519) {
            w += 1000.0;
        } else {
            w += 556.0;
        }
    }
    w = w * size / 1000.0;
    let n = parse_float(weight);
    if n >= 600.0 {
        w *= 1.06;
    }
    w
}

/// a length attribute's first number, em of size
pub fn first_len(v: &str, size: f64) -> f64 {
    let t = v.replace(",", " ").replace("\n", " ").replace("\t", " ");
    let t2 = t.trim().to_string();
    let p: Vec<&str> = t2.split(' ').collect();
    if p.is_empty() {
        return 0.0;
    }
    let n = parse_float(p[0]);
    if is_nan(n) {
        return 0.0;
    }
    if p[0].ends_with("em") { n * size } else { n }
}

/// webapi.js svgLength
pub fn svg_length(v: &str, total: f64) -> f64 {
    let n = parse_float(v.trim());
    if is_nan(n) {
        return 0.0;
    }
    if v.trim().ends_with('%') { n / 100.0 * total } else { n }
}

fn angle(s: &str) -> f64 {
    let n = parse_float(s);
    let v = if is_nan(n) { 0.0 } else { n };
    if s.ends_with("turn") {
        return v * 2.0 * PI;
    }
    if s.ends_with("grad") {
        return v * PI / 200.0;
    }
    if s.ends_with("rad") {
        return v;
    }
    v * PI / 180.0
}

/// a then b (DOMMatrix.multiply, 2D)
pub fn mat_mul(a: &Vec<f64>, b: &Vec<f64>) -> Vec<f64> {
    vec![a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1], a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3], a[0] * b[4] + a[2] * b[5] + a[4], a[1] * b[4] + a[3] * b[5] + a[5]]
}

/// webapi.js transformList for 2D: [] when it is not one
pub fn mat_of(s: &str) -> Vec<f64> {
    let mut m: Vec<f64> = vec![1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let none: Vec<f64> = Vec::new();
    let mut any = false;
    for part in s.split(')') {
        let o = match part.find("(") {
            Some(x) => x,
            None => {
                continue;
            }
        };
        let name = part[..o].replace(",", " ").trim().to_string();
        let args = part[o + 1..].replace(",", " ").replace("\n", " ").replace("\t", " ");
        let mut raw: Vec<String> = Vec::new();
        let mut n: Vec<f64> = Vec::new();
        for a in args.split(' ') {
            if !a.is_empty() {
                let v = parse_float(a);
                raw.push(a.to_string());
                n.push(if is_nan(v) { 0.0 } else { v });
            }
        }
        any = true;
        let n0 = if n.len() > 0 { n[0] } else { 0.0 };
        let n1 = if n.len() > 1 { n[1] } else { 0.0 };
        let a0 = if raw.len() > 0 { angle(&raw[0]) } else { 0.0 };
        let a1 = if raw.len() > 1 { angle(&raw[1]) } else { 0.0 };
        let t: Vec<f64> = if name == "matrix" && n.len() >= 6 {
            vec![n[0], n[1], n[2], n[3], n[4], n[5]]
        } else if name == "translate" {
            vec![1.0, 0.0, 0.0, 1.0, n0, n1]
        } else if name == "translateX" {
            vec![1.0, 0.0, 0.0, 1.0, n0, 0.0]
        } else if name == "translateY" {
            vec![1.0, 0.0, 0.0, 1.0, 0.0, n0]
        } else if name == "scale" && n.len() > 0 {
            vec![n0, 0.0, 0.0, if n.len() > 1 { n1 } else { n0 }, 0.0, 0.0]
        } else if name == "scaleX" && n.len() > 0 {
            vec![n0, 0.0, 0.0, 1.0, 0.0, 0.0]
        } else if name == "scaleY" && n.len() > 0 {
            vec![1.0, 0.0, 0.0, n0, 0.0, 0.0]
        } else if name == "rotate" {
            vec![a0.cos(), a0.sin(), 0.0 - a0.sin(), a0.cos(), 0.0, 0.0]
        } else if name == "skewX" {
            vec![1.0, 0.0, a0.sin() / a0.cos(), 1.0, 0.0, 0.0]
        } else if name == "skewY" {
            vec![1.0, a0.sin() / a0.cos(), 0.0, 1.0, 0.0, 0.0]
        } else if name == "skew" {
            vec![1.0, a1.sin() / a1.cos(), a0.sin() / a0.cos(), 1.0, 0.0, 0.0]
        } else {
            return none;
        };
        m = mat_mul(&m, &t);
    }
    if any { m } else { none }
}

/// how far under its y a text's baseline is, in its font size (webapi.js
/// svgTextBox)
pub fn base_shift(db: &str) -> f64 {
    if db == "central" {
        0.3465
    } else if db == "middle" {
        0.26
    } else if db == "hanging" {
        0.72
    } else if db == "text-before-edge" || db == "text-top" {
        0.905
    } else if db == "text-after-edge" || db == "text-bottom" || db == "ideographic" {
        -0.212
    } else if db == "mathematical" {
        0.35
    } else {
        0.0
    }
}

/// the id a url(#id) in v names, "" none; whole: v is nothing else
pub fn url_id(v: &str, whole: bool) -> String {
    let t = v.trim().to_string();
    let f = match t.find("url(") {
        Some(x) => x,
        None => {
            return String::new();
        }
    };
    if whole && f != 0 {
        return String::new();
    }
    let r = t[f + 4..].to_string();
    let e = match r.find(")") {
        Some(x) => x,
        None => {
            return String::new();
        }
    };
    if whole && e + 1 != r.len() {
        return String::new();
    }
    let q = r[..e].trim().replace("\"", "").replace("'", "");
    if q.len() < 2 || !q.starts_with('#') {
        return String::new();
    }
    q[1..].to_string()
}

/// the numbers written in t, as webapi.js's /-?[\d.]+(?:e-?\d+)?/g
fn nums_in(t: &str) -> Vec<f64> {
    let bs: Vec<u8> = t.as_bytes().to_vec();
    let mut out: Vec<f64> = Vec::new();
    let mut i: usize = 0;
    while i < bs.len() {
        let st = i;
        let mut j = i;
        if bs[j] == 45 {
            j += 1;
        }
        let d = j;
        while j < bs.len() && ((bs[j] >= 48 && bs[j] <= 57) || bs[j] == 46) {
            j += 1;
        }
        if j == d {
            i += 1;
            continue;
        }
        if j + 1 < bs.len() && bs[j] == 101 {
            let mut k = j + 1;
            if bs[k] == 45 {
                k += 1;
            }
            let k0 = k;
            while k < bs.len() && bs[k] >= 48 && bs[k] <= 57 {
                k += 1;
            }
            if k > k0 {
                j = k;
            }
        }
        out.push(parse_float(&t[st..j]));
        i = j;
    }
    out
}

/// webapi.js svgEndPoints: x, y of the first point, the one after it, the
/// one before the last and the last; [] when they are not read
pub fn end_points(tag: &str, attrs: &Vec<(String, String)>) -> Vec<f64> {
    let mut n: Vec<f64> = Vec::new();
    let none: Vec<f64> = Vec::new();
    if tag == "line" {
        for a in ["x1", "y1", "x2", "y2"].iter() {
            let k = attr_in(attrs, a);
            let v = if k >= 0 { parse_float(&attrs[k as usize].1) } else { 0.0 };
            n.push(if is_nan(v) { 0.0 } else { v });
        }
    } else {
        let k = attr_in(attrs, if tag == "path" { "d" } else { "points" });
        if k < 0 {
            return none;
        }
        let d = attrs[k as usize].1.clone();
        let bs: Vec<u8> = d.as_bytes().to_vec();
        for &b in bs.iter() {
            // (relative, H, V and A commands: not read; e is a number's)
            if b == 65 || b == 72 || b == 86 || b == 97 || b == 104 || b == 118 || (b >= 98 && b <= 100) || (b >= 102 && b <= 122) {
                return none;
            }
        }
        n = nums_in(&d);
    }
    if n.len() < 4 {
        return none;
    }
    let l = n.len() - 2;
    let mut ax = n[0];
    let mut ay = n[1];
    let mut i: usize = 2;
    while i <= l {
        if n[i] != n[0] || n[i + 1] != n[1] {
            ax = n[i];
            ay = n[i + 1];
            break;
        }
        i += 2;
    }
    let mut bx = n[l];
    let mut by = n[l + 1];
    let mut j = l as i64 - 2;
    while j >= 0 {
        let q = j as usize;
        if n[q] != n[l] || n[q + 1] != n[l + 1] {
            bx = n[q];
            by = n[q + 1];
            break;
        }
        j -= 2;
    }
    vec![n[0], n[1], ax, ay, bx, by, n[l], n[l + 1]]
}

/// the group a marker's content goes in: at a path's end (ends of
/// end_points), turned along it, scaled (webapi.js svgMarkers)
pub fn marker_group(mk: &Vec<(String, String)>, pts: &Vec<f64>, end: bool, sw: f64) -> String {
    let at = |name: &str| -> String {
        let k = attr_in(mk, name);
        if k >= 0 { mk[k as usize].1.clone() } else { String::new() }
    };
    let numOr = |name: &str, d: f64| -> f64 {
        let k = attr_in(mk, name);
        if k < 0 {
            return d;
        }
        let v = parse_float(&mk[k as usize].1);
        if is_nan(v) || v == 0.0 { d } else { v }
    };
    let px = if end { pts[6] } else { pts[0] };
    let py = if end { pts[7] } else { pts[1] };
    let mut ang: f64 = if end { (pts[7] - pts[5]).atan2(pts[6] - pts[4]) } else { (pts[3] - pts[1]).atan2(pts[2] - pts[0]) };
    let orient = at("orient");
    if orient == "auto-start-reverse" && !end {
        ang += PI;
    } else if orient != "auto" && orient != "auto-start-reverse" {
        let o = parse_float(&orient);
        ang = (if is_nan(o) { 0.0 } else { o }) * PI / 180.0;
    }
    let mw = numOr("markerWidth", 3.0);
    let mh = numOr("markerHeight", 3.0);
    let unit = if at("markerUnits") == "userSpaceOnUse" { 1.0 } else { sw };
    let vb = view_box(mk);
    let sx = if vb.len() == 4 { mw / vb[2] } else { 1.0 };
    let sy = if vb.len() == 4 { mh / vb[3] } else { 1.0 };
    let sc = (if sx < sy { sx } else { sy }) * unit;
    let rx = numOr("refX", 0.0);
    let ry = numOr("refY", 0.0);
    let c = ang.cos() * sc;
    let si = ang.sin() * sc;
    let e = px - (c * rx - si * ry);
    let f = py - (si * rx + c * ry);
    format!("<g transform=\"matrix({} {} {} {} {} {})\">", js_num2(c), js_num2(si), js_num2(0.0 - si), js_num2(c), js_num2(e), js_num2(f))
}
