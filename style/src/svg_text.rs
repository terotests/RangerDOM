//! The markup of an inline <svg> for the host's painter (webapi.js
//! serializeSvg): what DomStyle's rxSvg needs of numbers, attributes and
//! text, with nothing of the page in it.

use crate::dom_tree::{is_nan, js_num, js_round, nan, parse_float};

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
    let vb = view_box(attrs);
    if vb.len() != 4 || !(w > 0.0) || !(h > 0.0) {
        return "<g transform=\"matrix(1 0 0 1 0 0)\">".to_string();
    }
    let k = attr_in(attrs, "preserveAspectRatio");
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
    format!("<g transform=\"matrix({} 0 0 {} {} {})\">", js_num2(sx), js_num2(sy), js_num2(tx), js_num2(ty))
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
