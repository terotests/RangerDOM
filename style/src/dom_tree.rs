// SPDX-License-Identifier: MIT
//! DomTree -- computed styles and render nodes on the host side, for the
//! subtrees of a page whose CSS DomTree knows (the RX path of webapi.js).
//!
//! webapi.js describes the elements under a node it renders (their
//! children, inline style, the attributes and accessibility the render
//! tree carries) and the declarations of its rule set's rules, expanded
//! to longhands. DomStyle matches; DomTree takes the declarations of the
//! rules that match, computes each element's style as webapi.js's
//! computeStyle does, finds what renderNode would write of it, and builds
//! the render tree's nodes (JsonValue, the type a host's DomPage keeps)
//! with no JSON text in between. An element whose style needs what
//! DomTree does not do (a custom property, calc(), a transition, a
//! ::before box, a table...) is a hole: webapi.js renders it and gives its
//! JSON, which is put in its place.
//!
//! This file has the values (computeValue's part, colours, lengths, JS
//! number text) and the styles as DomTree keeps them (Cs); the matching
//! and the walk are DomStyle's (dom_style.rs).

use rangerdom_json::{JsonParser, JsonValue};
use std::collections::HashMap;
use std::rc::Rc;

/// a computed style: the names it has (DomTree's numbers for them) in the
/// order webapi.js's object would have them, and the value of each
/// (DomTree's numbers for values; -1 undefined, -2 not there)
pub struct Cs {
    pub order: Vec<usize>,
    pub vals: Vec<i64>,
    pub fontPx: f64,
    pub fsKw: bool,
    /// the properties that were currentcolor (computeStyle's _cc)
    pub cc: Vec<usize>,
    /// an inline-level box absolutely positioned (renderNode's "ia")
    pub ia: bool,
    /// the session webapi.js was last given this style in
    pub sent: i64,
    /// its custom properties (DomTree's number for them, 0 none)
    pub vars: usize,
    /// one element's own, written over as its animations run (ownStyle)
    pub own: bool,
    /// its transform or translate had percentages, of a border box of
    /// bw by bh (webapi.js's _boxDep)
    pub pct: bool,
    pub bw: f64,
    pub bh: f64,
    /// its translate, when that had them
    pub tr: String,
}

/// custom properties (computeStyle's _vars): the element's own over its
/// parent's (a chain, as webapi.js's prototype one; GitHub's Primer has
/// some 2000 on :root); a value -1 is guaranteed-invalid (undefined)
pub struct Vars {
    pub parent: usize,
    pub keys: Vec<usize>,
    pub map: HashMap<usize, i64>,
}

impl Cs {
    pub fn new() -> Cs {
        Cs { order: Vec::new(), vals: Vec::new(), fontPx: 16.0, fsKw: true, cc: Vec::new(), ia: false, sent: -1, vars: 0, own: false, pct: false, bw: 0.0, bh: 0.0, tr: String::new() }
    }
    /// the value of name (-1 none)
    pub fn get(&self, n: usize) -> i64 {
        if n < self.vals.len() {
            let v = self.vals[n];
            if v < 0 {
                return -1;
            }
            return v;
        }
        -1
    }
    /// a copy (marked unsent)
    pub fn copy(&self) -> Cs {
        Cs { order: self.order.clone(), vals: self.vals.clone(), fontPx: self.fontPx, fsKw: self.fsKw, cc: self.cc.clone(), ia: self.ia, sent: -1, vars: self.vars, own: false, pct: self.pct, bw: self.bw, bh: self.bh, tr: self.tr.clone() }
    }
    pub fn has(&self, n: usize) -> bool {
        n < self.vals.len() && self.vals[n] != -2
    }
    /// set name (a new one goes last, one there keeps its place)
    pub fn set(&mut self, n: usize, v: i64) {
        while self.vals.len() <= n {
            self.vals.push(-2);
        }
        if self.vals[n] == -2 {
            self.order.push(n);
        }
        self.vals[n] = v;
    }
    pub fn del(&mut self, n: usize) {
        if n >= self.vals.len() || self.vals[n] == -2 {
            return;
        }
        self.vals[n] = -2;
        let mut i = 0;
        while i < self.order.len() {
            if self.order[i] == n {
                self.order.remove(i);
                break;
            }
            i += 1;
        }
    }
}

/// what lengths are of: font sizes, the viewport
pub struct Ctx {
    pub em: f64,
    pub rem: f64,
    pub vw: f64,
    pub vh: f64,
    /// ch and ex when the face says (Ahem, monospace), else -1
    pub ch: f64,
    pub ex: f64,
    pub pct: f64,
    pub hasPct: bool,
}

impl Ctx {
    pub fn new(em: f64, rem: f64, vw: f64, vh: f64) -> Ctx {
        Ctx { em, rem, vw, vh, ch: -1.0, ex: -1.0, pct: 0.0, hasPct: false }
    }
}

/// The names and values DomTree has numbers for, the tables webapi.js
/// gave (INHERITED, INITIAL, valueKind, the named colours) and the styles.
pub struct DomTree {
    pub names: Vec<String>,
    pub nameId: HashMap<String, usize>,
    pub inherited: Vec<bool>,
    pub initial: Vec<i64>,
    pub kind: Vec<i64>,
    /// INHERITED in webapi.js's order
    pub inhOrder: Vec<usize>,
    pub values: Vec<String>,
    pub valueId: HashMap<String, i64>,
    pub named: HashMap<String, String>,
    pub hasTables: bool,
    /// the styles by number (0 none), and by what they hold
    pub styles: Vec<Rc<Cs>>,
    pub styleId: HashMap<String, usize>,
    /// custom properties by number (0 none), made once for the same
    /// parent's and the same own ones; webapi.js's numbers for the ones it
    /// sent (W); the session each was last sent in
    pub varSets: Vec<Rc<Vars>>,
    pub varMemo: HashMap<String, usize>,
    pub extVars: HashMap<i64, usize>,
    pub varSent: Vec<i64>,
    /// the shorthands webapi.js expands only once var() is substituted
    pub shorthand: Vec<bool>,
    /// registered custom properties (@property): name, inherits, initial
    /// value (-1 none); whether one does not inherit
    pub regNames: Vec<usize>,
    pub regInh: Vec<bool>,
    pub regInit: Vec<i64>,
    pub regNoInherit: bool,
    /// the physical property a logical longhand is in horizontal writing,
    /// left to right and right to left (-1: not a logical one), by name
    pub physL: Vec<i64>,
    pub physR: Vec<i64>,
    /// when each name of the spec computed now was last set (rxSpec)
    pub seq: Vec<i64>,
    pub seqN: i64,
    /// calcPx's tokens, the next one, and whether its last value was a
    /// plain number
    calcToks: Vec<String>,
    calcAt: usize,
    calcNum: bool,
    /// unitlessCalc's text, place, and whether it cannot be read
    uSrc: Vec<u8>,
    uAt: usize,
    uBad: bool,
    /// resolveVars met a var() of an unset property with no fallback
    pub varInvalid: bool,
    /// a value DomTree cannot compute was met (the element is a hole)
    pub bad: bool,
    pub why: String,
    // names it looks at
    pub nDisplay: usize,
    pub nPosition: usize,
    pub nColor: usize,
    pub nFontSize: usize,
    pub nFontFamily: usize,
    pub nFontWeight: usize,
    pub nFloat: usize,
    pub nVisibility: usize,
    pub nTop: usize,
    pub nBottom: usize,
    pub nZ: usize,
    pub nTransform: usize,
    pub nTranslate: usize,
    /// the border box the last layout gave the element styled now (B), -1
    /// not told
    pub boxW: f64,
    pub boxH: f64,
    pub nRotate: usize,
    pub nScale: usize,
    pub nBoxShadow: usize,
    pub nTextTransform: usize,
    pub nFontVariant: usize,
    pub nFontVariantCaps: usize,
    pub nWhiteSpace: usize,
    pub nCounterReset: usize,
    pub nCounterIncrement: usize,
    pub nOverflowX: usize,
    pub nOverflowY: usize,
    pub nWritingMode: usize,
    pub nDirection: usize,
    pub nContent: usize,
    pub nAnimation: usize,
    pub nAnimationName: usize,
    pub nTransition: usize,
    pub nTransitionDuration: usize,
    pub nTransitionProperty: usize,
    pub nMask: usize,
    pub nWebkitMask: usize,
    pub nListPos: usize,
    pub nListType: usize,
    pub vNone: i64,
    pub vAuto: i64,
    pub vInline: i64,
}

impl DomTree {
    pub fn new() -> DomTree {
        let mut t = DomTree {
            names: Vec::new(),
            nameId: HashMap::new(),
            inherited: Vec::new(),
            initial: Vec::new(),
            kind: Vec::new(),
            inhOrder: Vec::new(),
            values: Vec::new(),
            valueId: HashMap::new(),
            named: HashMap::new(),
            hasTables: false,
            styles: Vec::new(),
            styleId: HashMap::new(),
            varSets: Vec::new(),
            varMemo: HashMap::new(),
            extVars: HashMap::new(),
            varSent: Vec::new(),
            shorthand: Vec::new(),
            varInvalid: false,
            physL: Vec::new(),
            physR: Vec::new(),
            seq: Vec::new(),
            seqN: 0,
            calcToks: Vec::new(),
            calcAt: 0,
            calcNum: false,
            uSrc: Vec::new(),
            uAt: 0,
            uBad: false,
            regNames: Vec::new(),
            regInh: Vec::new(),
            regInit: Vec::new(),
            regNoInherit: false,
            bad: false,
            why: String::new(),
            nDisplay: 0,
            nPosition: 0,
            nColor: 0,
            nFontSize: 0,
            nFontFamily: 0,
            nFontWeight: 0,
            nFloat: 0,
            nVisibility: 0,
            nTop: 0,
            nBottom: 0,
            nZ: 0,
            nTransform: 0,
            nTranslate: 0,
            boxW: -1.0,
            boxH: -1.0,
            nRotate: 0,
            nScale: 0,
            nBoxShadow: 0,
            nTextTransform: 0,
            nFontVariant: 0,
            nFontVariantCaps: 0,
            nWhiteSpace: 0,
            nCounterReset: 0,
            nCounterIncrement: 0,
            nOverflowX: 0,
            nOverflowY: 0,
            nWritingMode: 0,
            nDirection: 0,
            nContent: 0,
            nAnimation: 0,
            nAnimationName: 0,
            nTransition: 0,
            nTransitionDuration: 0,
            nTransitionProperty: 0,
            nMask: 0,
            nWebkitMask: 0,
            nListPos: 0,
            nListType: 0,
            vNone: 0,
            vAuto: 0,
            vInline: 0,
        };
        t.reset();
        t
    }

    pub fn reset(&mut self) {
        self.names = Vec::new();
        self.nameId = HashMap::new();
        self.inherited = Vec::new();
        self.initial = Vec::new();
        self.kind = Vec::new();
        self.inhOrder = Vec::new();
        self.values = Vec::new();
        self.valueId = HashMap::new();
        self.hasTables = false;
        self.styles = Vec::new();
        self.styles.push(Rc::new(Cs::new()));
        self.styleId = HashMap::new();
        self.varSets = Vec::new();
        self.varSets.push(Rc::new(Vars { parent: 0, keys: Vec::new(), map: HashMap::new() }));
        self.varMemo = HashMap::new();
        self.extVars = HashMap::new();
        self.varSent = vec![-1];
        self.shorthand = Vec::new();
        self.physL = Vec::new();
        self.physR = Vec::new();
        self.seq = Vec::new();
        self.seqN = 0;
        self.regNames = Vec::new();
        self.regInh = Vec::new();
        self.regInit = Vec::new();
        self.regNoInherit = false;
        self.nDisplay = self.name("display");
        self.nPosition = self.name("position");
        self.nColor = self.name("color");
        self.nFontSize = self.name("font-size");
        self.nFontFamily = self.name("font-family");
        self.nFontWeight = self.name("font-weight");
        self.nFloat = self.name("float");
        self.nVisibility = self.name("visibility");
        self.nTop = self.name("top");
        self.nBottom = self.name("bottom");
        self.nZ = self.name("z-index");
        self.nTransform = self.name("transform");
        self.nTranslate = self.name("translate");
        self.nRotate = self.name("rotate");
        self.nScale = self.name("scale");
        self.nBoxShadow = self.name("box-shadow");
        self.nTextTransform = self.name("text-transform");
        self.nFontVariant = self.name("font-variant");
        self.nFontVariantCaps = self.name("font-variant-caps");
        self.nWhiteSpace = self.name("white-space");
        self.nCounterReset = self.name("counter-reset");
        self.nCounterIncrement = self.name("counter-increment");
        self.nOverflowX = self.name("overflow-x");
        self.nOverflowY = self.name("overflow-y");
        self.nWritingMode = self.name("writing-mode");
        self.nDirection = self.name("direction");
        self.nContent = self.name("content");
        self.nAnimation = self.name("animation");
        self.nAnimationName = self.name("animation-name");
        self.nTransition = self.name("transition");
        self.nTransitionDuration = self.name("transition-duration");
        self.nTransitionProperty = self.name("transition-property");
        self.nMask = self.name("mask-image");
        self.nWebkitMask = self.name("-webkit-mask-image");
        self.nListPos = self.name("list-style-position");
        self.nListType = self.name("list-style-type");
        self.vNone = self.value("none");
        self.vAuto = self.value("auto");
        self.vInline = self.value("inline");
    }

    /// DomTree's number for a property name
    pub fn name(&mut self, n: &str) -> usize {
        if let Some(&k) = self.nameId.get(n) {
            return k;
        }
        let k = self.names.len();
        self.names.push(n.to_string());
        self.nameId.insert(n.to_string(), k);
        self.inherited.push(false);
        self.initial.push(-1);
        self.kind.push(-1);
        self.shorthand.push(false);
        self.physL.push(-1);
        self.physR.push(-1);
        self.seq.push(0);
        let l = phys_name(n, false);
        if !l.is_empty() {
            let r = phys_name(n, true);
            let li = self.name(&l) as i64;
            let ri = self.name(&r) as i64;
            self.physL[k] = li;
            self.physR[k] = ri;
        }
        k
    }
    /// (a declaration of the spec that compute reads next: set, and when)
    pub fn put(&mut self, spec: &mut Cs, n: usize, v: i64) {
        spec.set(n, v);
        self.seqN += 1;
        self.seq[n] = self.seqN;
    }
    /// DomTree's number for a value
    pub fn value(&mut self, v: &str) -> i64 {
        if let Some(&k) = self.valueId.get(v) {
            return k;
        }
        let k = self.values.len() as i64;
        self.values.push(v.to_string());
        self.valueId.insert(v.to_string(), k);
        k
    }
    /// the number of a value met before (-1 none)
    pub fn known(&self, v: &str) -> i64 {
        match self.valueId.get(v) {
            Some(&k) => k,
            None => -1,
        }
    }
    /// a place for a value (a style) that is written over, which no other
    /// element's is
    pub fn ownValue(&mut self) -> i64 {
        self.values.push(String::new());
        (self.values.len() - 1) as i64
    }
    pub fn ownStyle(&mut self) -> usize {
        self.styles.push(Rc::new(Cs::new()));
        self.styles.len() - 1
    }
    pub fn text(&self, v: i64) -> String {
        if v < 0 {
            return String::new();
        }
        self.values[v as usize].clone()
    }
    pub fn style(&self, id: usize) -> Rc<Cs> {
        self.styles[id].clone()
    }

    /// the tables (I): {"inh": [names], "init": {name: value}, "kind":
    /// {name: k}, "named": {name: "r,g,b"}}
    pub fn setTables(&mut self, json: &str) {
        let p = JsonParser::parse(json.to_string());
        let v = p.borrow_mut().value();
        if !p.borrow().ok {
            return;
        }
        let inh = v.borrow().get("inh");
        let n = inh.borrow().count();
        let mut i = 0;
        self.inhOrder = Vec::new();
        while i < n {
            let nm = inh.borrow().item(i).borrow().text();
            let k = self.name(&nm);
            self.inherited[k] = true;
            self.inhOrder.push(k);
            i += 1;
        }
        let init = v.borrow().get("init");
        let keys = init.borrow().keys.clone();
        let mut j = 0;
        while j < keys.len() {
            let k = self.name(&keys[j]);
            let tv = init.borrow().items[j].borrow().text();
            self.initial[k] = self.value(&tv);
            j += 1;
        }
        let kinds = v.borrow().get("kind");
        let kk = kinds.borrow().keys.clone();
        let mut q = 0;
        while q < kk.len() {
            let k = self.name(&kk[q]);
            self.kind[k] = JsonValue::intOf(&kinds.borrow().items[q].clone(), 0);
            q += 1;
        }
        let sh = v.borrow().get("sh");
        let shn = sh.borrow().count();
        let mut si = 0;
        while si < shn {
            let nm = sh.borrow().item(si).borrow().text();
            let k = self.name(&nm);
            self.shorthand[k] = true;
            si += 1;
        }
        let named = v.borrow().get("named");
        let nk = named.borrow().keys.clone();
        let mut r = 0;
        self.named = HashMap::new();
        while r < nk.len() {
            let tv = named.borrow().items[r].borrow().text();
            self.named.insert(nk[r].clone(), tv);
            r += 1;
        }
        self.hasTables = true;
    }

    /// a style kept by what it holds: the same number for the same style
    pub fn intern(&mut self, c: Cs) -> usize {
        let mut key = String::new();
        for &n in c.order.iter() {
            key.push_str(&n.to_string());
            key.push(':');
            key.push_str(&c.vals[n].to_string());
            key.push(';');
        }
        key.push_str(&js_num(c.fontPx));
        key.push(if c.fsKw { 'k' } else { '-' });
        key.push(if c.ia { 'a' } else { '-' });
        key.push_str(&c.vars.to_string());
        key.push('v');
        if c.pct {
            key.push_str(&format!("%{};", c.tr));
        }
        for &n in c.cc.iter() {
            key.push_str(&n.to_string());
            key.push(',');
        }
        if let Some(&k) = self.styleId.get(&key) {
            return k;
        }
        // (a page that made very many: let go of all, from the next walk)
        let k = self.styles.len();
        self.styles.push(Rc::new(c));
        self.styleId.insert(key, k);
        k
    }

    /// a style as webapi.js takes it (rxCs): {"p": {name: value}, "f":
    /// font px, "k": its size from the keywords, "c": [currentcolor names]}
    pub fn styleJson(&mut self, id: usize, session: i64) -> String {
        let c = self.styles[id].clone();
        let mut out = String::from(if c.own { "{\"o\":1,\"p\":{" } else { "{\"p\":{" });
        let mut first = true;
        for &n in c.order.iter() {
            let v = c.vals[n];
            if v < 0 {
                continue;
            }
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&JsonValue::quote(&self.names[n]));
            out.push(':');
            out.push_str(&JsonValue::quote(&self.values[v as usize]));
        }
        out.push_str("},\"f\":");
        out.push_str(&js_num(c.fontPx));
        out.push_str(",\"k\":");
        out.push_str(if c.fsKw { "true" } else { "false" });
        out.push_str(",\"c\":[");
        let mut i = 0;
        while i < c.cc.len() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&JsonValue::quote(&self.names[c.cc[i]]));
            i += 1;
        }
        out.push(']');
        if c.pct {
            out.push_str(",\"b\":1");
        }
        // (its custom properties by number: what they are only the first
        // time in a session, "w")
        if c.vars != 0 {
            out.push_str(",\"v\":");
            out.push_str(&c.vars.to_string());
            let w = self.varsJson(c.vars, session);
            if !w.is_empty() {
                out.push_str(",\"w\":[");
                out.push_str(&w);
                out.push(']');
            }
        }
        out.push('}');
        out
    }

    /// custom property n in vars: its value (-1 guaranteed-invalid), -2
    /// not there
    pub fn varOf(&self, vars: usize, n: usize) -> i64 {
        let mut k = vars;
        while k != 0 {
            let vs = self.varSets[k].clone();
            if let Some(&v) = vs.map.get(&n) {
                return v;
            }
            k = vs.parent;
        }
        -2
    }

    /// vars and the sets it is over that webapi.js was not given in this
    /// session, the outermost first: [number, its parent's, {name: value}],
    /// null a guaranteed-invalid one ("" none to give)
    pub fn varsJson(&mut self, vars: usize, session: i64) -> String {
        if vars == 0 || self.varSent[vars] == session {
            return String::new();
        }
        self.varSent[vars] = session;
        let vs = self.varSets[vars].clone();
        let mut out = self.varsJson(vs.parent, session);
        if !out.is_empty() {
            out.push(',');
        }
        out.push_str(&format!("[{},{},", vars, vs.parent));
        out.push('{');
        let mut first = true;
        for &n in vs.keys.iter() {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&JsonValue::quote(&self.names[n]));
            out.push(':');
            let v = match vs.map.get(&n) {
                Some(&x) => x,
                None => -1,
            };
            if v < 0 {
                out.push_str("null");
            } else {
                out.push_str(&JsonValue::quote(&self.values[v as usize]));
            }
        }
        out.push_str("}]");
        out
    }

    /// DomTree's number for webapi.js's number of a set: its own (A), or
    /// minus one of DomTree's
    fn varsOfExt(&self, n: i64) -> usize {
        if n < 0 {
            let k = (-n) as usize;
            return if k < self.varSets.len() { k } else { 0 };
        }
        match self.extVars.get(&n) {
            Some(&k) => k,
            None => 0,
        }
    }

    /// webapi.js's custom properties (A) by its number n, over those numbered pn
    pub fn varsFrom(&mut self, n: i64, pn: i64, json: &str) {
        let p = JsonParser::parse(json.to_string());
        let v = p.borrow_mut().value();
        if !p.borrow().ok {
            return;
        }
        let par = self.varsOfExt(pn);
        let mut vs = Vars { parent: par, keys: Vec::new(), map: HashMap::new() };
        let keys = v.borrow().keys.clone();
        let mut i = 0;
        while i < keys.len() {
            let k = self.name(&keys[i]);
            let it = v.borrow().items[i].clone();
            let mut vid: i64 = -1;
            if it.borrow().kind == 3 {
                let tv = it.borrow().str.clone();
                vid = self.value(&tv);
            }
            if !vs.map.contains_key(&k) {
                vs.keys.push(k);
            }
            vs.map.insert(k, vid);
            i += 1;
        }
        let id = self.varSets.len();
        self.varSets.push(Rc::new(vs));
        self.varSent.push(-1);
        self.extVars.insert(n, id);
    }

    /// the registered custom properties (M): [[name, inherits, initial
    /// or null]...]
    pub fn setRegistered(&mut self, json: &str) {
        let p = JsonParser::parse(json.to_string());
        let v = p.borrow_mut().value();
        if !p.borrow().ok {
            return;
        }
        self.regNames = Vec::new();
        self.regInh = Vec::new();
        self.regInit = Vec::new();
        self.regNoInherit = false;
        let n = v.borrow().count();
        let mut i = 0;
        while i < n {
            let it = v.borrow().item(i);
            let nm = it.borrow().item(0).borrow().text();
            let k = self.name(&nm);
            let inh = it.borrow().item(1).borrow().text() == "true";
            let iv = it.borrow().item(2);
            let mut init: i64 = -1;
            if iv.borrow().kind == 3 {
                let t = iv.borrow().str.clone();
                init = self.value(&t);
            }
            self.regNames.push(k);
            self.regInh.push(inh);
            self.regInit.push(init);
            if !inh {
                self.regNoInherit = true;
            }
            i += 1;
        }
        // (the properties made are of the registrations there were)
        self.varMemo = HashMap::new();
    }

    /// the custom properties of an element of declarations spec under
    /// parent style pc (computeStyle1's vars)
    pub fn varsFor(&mut self, spec: &Cs, pc: &Cs, hasP: bool) -> usize {
        let pv = if hasP { pc.vars } else { 0 };
        let mut own = false;
        for &n in spec.order.iter() {
            if self.names[n].starts_with("--") {
                own = true;
                break;
            }
        }
        // (a registered property that does not inherit starts again at its
        // initial value: the parent's only when it has those)
        if self.regNoInherit && hasP && !own {
            let mut r = 0;
            while r < self.regNames.len() {
                if !self.regInh[r] {
                    let mut x = self.varOf(pv, self.regNames[r]);
                    if x < 0 {
                        x = -1;
                    }
                    if x != self.regInit[r] {
                        own = true;
                        break;
                    }
                }
                r += 1;
            }
        }
        if !own && (hasP || self.regNames.is_empty()) {
            return pv;
        }
        let mut key = pv.to_string();
        for &n in spec.order.iter() {
            if self.names[n].starts_with("--") {
                key.push(';');
                key.push_str(&n.to_string());
                key.push(':');
                key.push_str(&spec.vals[n].to_string());
            }
        }
        if let Some(&k) = self.varMemo.get(&key) {
            return k;
        }
        let id = self.varSets.len();
        let mut vs = Vars { parent: pv, keys: Vec::new(), map: HashMap::new() };
        let mut r = 0;
        while r < self.regNames.len() {
            if !hasP || !self.regInh[r] {
                let k = self.regNames[r];
                if !vs.map.contains_key(&k) {
                    vs.keys.push(k);
                }
                vs.map.insert(k, self.regInit[r]);
            }
            r += 1;
        }
        for &n in spec.order.iter() {
            if self.names[n].starts_with("--") {
                if !vs.map.contains_key(&n) {
                    vs.keys.push(n);
                }
                vs.map.insert(n, spec.get(n));
            }
        }
        self.varSets.push(Rc::new(vs));
        self.varSent.push(-1);
        // (custom properties may use each other; one that refers to an
        // unset property with no fallback is guaranteed-invalid. Only the
        // element's own: the parent's were resolved there)
        for &n in spec.order.iter() {
            if !self.names[n].starts_with("--") {
                continue;
            }
            let cur = self.varOf(id, n);
            if cur < 0 || !self.values[cur as usize].contains("var(") {
                continue;
            }
            self.varInvalid = false;
            let t = self.values[cur as usize].clone();
            let rv = self.resolveVars(&t, id, 0);
            let nv = if self.varInvalid { -1 } else { self.value(&rv) };
            let mut vs2 = Vars { parent: pv, keys: Vec::new(), map: HashMap::new() };
            {
                let old = self.varSets[id].clone();
                vs2.keys = old.keys.clone();
                for &q in old.keys.iter() {
                    let x = match old.map.get(&q) {
                        Some(&y) => y,
                        None => -1,
                    };
                    vs2.map.insert(q, x);
                }
            }
            vs2.map.insert(n, nv);
            self.varSets[id] = Rc::new(vs2);
        }
        self.varMemo.insert(key, id);
        id
    }

    /// webapi.js resolveVars: each var() in v substituted (its fallback,
    /// or nothing and varInvalid, when the property is not set)
    pub fn resolveVars(&mut self, v: &str, vars: usize, depth: i64) -> String {
        if depth > 20 || !v.contains("var(") {
            return v.to_string();
        }
        let bs: Vec<u8> = v.as_bytes().to_vec();
        let mut out = String::new();
        let mut i: usize = 0;
        loop {
            let k = find_at(v, "var(", i);
            if k < 0 {
                out.push_str(&v[i..]);
                break;
            }
            let ku = k as usize;
            out.push_str(&v[i..ku]);
            let close = find_close(&bs, ku + 3);
            if close < 0 {
                out.push_str(&v[ku..]);
                break;
            }
            let cu = close as usize;
            let inner = v[ku + 4..cu].to_string();
            let comma = find_at(&inner, ",", 0);
            let name = (if comma < 0 { inner.clone() } else { inner[0..comma as usize].to_string() }).trim().to_string();
            let hasFb = comma >= 0;
            let fb = if hasFb { inner[comma as usize + 1..].trim().to_string() } else { String::new() };
            let mut val = String::new();
            let mut set = false;
            if let Some(&nid) = self.nameId.get(&name) {
                let x = self.varOf(vars, nid);
                if x >= 0 && self.values[x as usize] != "initial" {
                    val = self.values[x as usize].clone();
                    set = true;
                }
            }
            if !set {
                if !hasFb {
                    self.varInvalid = true;
                }
                val = fb;
            }
            let r = self.resolveVars(&val, vars, depth + 1);
            out.push_str(&r);
            i = cu + 1;
        }
        out.trim().to_string()
    }

    /// webapi.js's style object (P) as one of DomTree's
    pub fn styleFrom(&mut self, json: &str) -> usize {
        let p = JsonParser::parse(json.to_string());
        let v = p.borrow_mut().value();
        if !p.borrow().ok {
            return 0;
        }
        let mut c = Cs::new();
        let props = v.borrow().get("p");
        let keys = props.borrow().keys.clone();
        let mut i = 0;
        while i < keys.len() {
            let n = self.name(&keys[i]);
            let it = props.borrow().items[i].clone();
            if it.borrow().kind == 3 {
                let tv = it.borrow().str.clone();
                let vid = self.value(&tv);
                c.set(n, vid);
            }
            i += 1;
        }
        let f = v.borrow().get("f");
        if f.borrow().kind == 2 {
            c.fontPx = parse_float(&f.borrow().numText);
        }
        c.fsKw = v.borrow().getBool("k", true);
        let cc = v.borrow().get("c");
        let cn = cc.borrow().count();
        let mut j = 0;
        while j < cn {
            let nm = cc.borrow().item(j).borrow().text();
            let k = self.name(&nm);
            c.cc.push(k);
            j += 1;
        }
        let vn = v.borrow().get("v");
        if vn.borrow().kind == 2 {
            let w = parse_float(&vn.borrow().numText) as i64;
            c.vars = self.varsOfExt(w);
        }
        self.intern(c)
    }

    /// webapi.js expandShorthand of a `background` whose var()s are
    /// substituted: its longhands in names, vals
    fn backgroundParts(&self, v: &str, names: &mut Vec<String>, vals: &mut Vec<String>) -> bool {
        let mut bg: Vec<String> = Vec::new();
        for t in split_value(v).iter() {
            if t.contains('(') || !t.contains('/') {
                bg.push(t.clone());
                continue;
            }
            let mut j = 0;
            for u in t.split('/') {
                if j > 0 {
                    bg.push("/".to_string());
                }
                if !u.is_empty() {
                    bg.push(u.to_string());
                }
                j += 1;
            }
        }
        let mut color = "transparent".to_string();
        let mut image = "none".to_string();
        let mut rep = String::new();
        let mut pos = String::new();
        let mut size = "auto".to_string();
        let mut att = "scroll".to_string();
        let mut i = 0;
        while i < bg.len() {
            let t = bg[i].clone();
            let low = t.to_lowercase();
            if low == "repeat" || low == "repeat-x" || low == "repeat-y" || low == "no-repeat" || low == "space" || low == "round" {
                if !rep.is_empty() {
                    rep.push(' ');
                }
                rep.push_str(&low);
            } else if low == "scroll" || low == "fixed" || low == "local" {
                att = low;
            } else if t == "/" && i + 1 < bg.len() {
                i += 1;
                size = bg[i].clone();
                if i + 1 < bg.len() && (bg[i + 1].to_lowercase() == "auto" || bg_measure(&bg[i + 1], false)) {
                    i += 1;
                    size = format!("{} {}", size, bg[i]);
                }
            } else if low == "left" || low == "right" || low == "top" || low == "bottom" || low == "center" || bg_measure(&t, true) {
                if !pos.is_empty() {
                    pos.push(' ');
                }
                pos.push_str(&low);
            } else if !t.starts_with("var(") && self.colorWord(&t, &low) {
                color = t;
            } else if t.starts_with("url") || t.starts_with("linear-gradient") || t.starts_with("radial-gradient") || t.starts_with("repeating-") || t.starts_with("conic-gradient") {
                image = t;
            }
            i += 1;
        }
        if rep.is_empty() {
            rep = "repeat".to_string();
        }
        if pos.is_empty() {
            pos = "0% 0%".to_string();
        }
        let ns = ["background-color", "background-image", "background-repeat", "background-position", "background-size", "background-attachment"];
        for n in ns.iter() {
            names.push(n.to_string());
        }
        vals.push(color);
        vals.push(image);
        vals.push(rep);
        vals.push(pos);
        vals.push(size);
        vals.push(att);
        true
    }

    /// webapi.js isColorWord
    fn colorWord(&self, t: &str, low: &str) -> bool {
        for p in ["#", "rgb", "hsl", "hwb", "lab", "lch", "oklab", "oklch", "color(", "var("].iter() {
            if t.starts_with(*p) {
                return true;
            }
        }
        t == "transparent" || t == "currentcolor" || t == "currentColor" || self.named.contains_key(low)
    }

    /// the px of a computed length (-1e9 none)
    fn pxOf(&mut self, c: &Cs, name: &str) -> f64 {
        let n = self.name(name);
        let t = self.text(c.get(n));
        if t.len() < 3 || !t.ends_with("px") {
            return -1000000000.0;
        }
        let d = t[0..t.len() - 2].to_string();
        if is_signed_number(&d) { parse_float(&d) } else { -1000000000.0 }
    }

    fn sideOf(&mut self, c: &Cs, dim: &str, a: &str, b: &str) -> f64 {
        let mut v = self.pxOf(c, dim);
        if v < -999999999.0 {
            return v;
        }
        let bn = self.name("box-sizing");
        if self.text(c.get(bn)) != "border-box" {
            for n in [format!("padding-{}", a), format!("padding-{}", b), format!("border-{}-width", a), format!("border-{}-width", b)].iter() {
                let p = self.pxOf(c, n);
                if p > -999999999.0 {
                    v += p;
                }
            }
        }
        v
    }

    /// webapi.js transformPercents' box: c's own lengths, else the last
    /// layout's (boxW, boxH); false when that is not told (B)
    pub fn boxOf(&mut self, c: &mut Cs) -> bool {
        let mut w = self.sideOf(c, "width", "left", "right");
        let mut h = self.sideOf(c, "height", "top", "bottom");
        if w < -999999999.0 {
            w = self.boxW;
            if w < 0.0 {
                return false;
            }
        }
        if h < -999999999.0 {
            h = self.boxH;
            if h < 0.0 {
                return false;
            }
        }
        c.pct = true;
        c.bw = w;
        c.bh = h;
        true
    }

    /// c's translate with percentages as a transform (Cs.tr)
    pub fn translatePct(&mut self, c: &mut Cs, rootPx: f64, vw: f64, vh: f64) {
        let tr = self.text(c.get(self.nTranslate));
        c.tr = String::new();
        if !tr.contains('%') {
            return;
        }
        let t = translate_fn(&tr);
        let r = self.transformPct(&t, c, rootPx, vw, vh);
        c.tr = r;
    }

    /// webapi.js transformPercents: the percentages of each translation in
    /// t of c's box, in px
    pub fn transformPct(&mut self, t: &str, c: &Cs, rootPx: f64, vw: f64, vh: f64) -> String {
        let bs: Vec<u8> = t.as_bytes().to_vec();
        let ctx = Ctx::new(c.fontPx, rootPx, vw / 100.0, vh / 100.0);
        let mut out = String::new();
        let mut i: usize = 0;
        loop {
            let f = match t[i..].find("translate") {
                Some(x) => i + x,
                None => {
                    break;
                }
            };
            let mut o = f + 9;
            while o < bs.len() && bs[o] != 40 {
                o += 1;
            }
            let fx = t[f + 9..o].to_string();
            if o >= bs.len() || !(fx.is_empty() || fx == "X" || fx == "Y" || fx == "3d") {
                out.push_str(&t[i..f + 9]);
                i = f + 9;
                continue;
            }
            let close = find_close(&bs, o);
            if close < 0 {
                break;
            }
            let cu = close as usize;
            out.push_str(&t[i..o + 1]);
            let args = split_comma(&t[o + 1..cu]);
            let mut k = 0;
            for a in args.iter() {
                let y = fx == "Y" || (fx != "X" && k > 0);
                let r = pct_px(a.trim(), if y { c.bh } else { c.bw });
                let low = r.to_lowercase();
                let r2 = if low.contains("calc(") || low.contains("min(") || low.contains("max(") || low.contains("clamp(") { self.calcLengths(&r, &ctx, false) } else { r };
                if k > 0 {
                    out.push_str(", ");
                }
                out.push_str(&r2);
                k += 1;
            }
            out.push(')');
            i = cu + 1;
        }
        out.push_str(&t[i..]);
        out
    }

    fn fail(&mut self, why: &str) {
        if !self.bad {
            self.bad = true;
            self.why = why.to_string();
        }
    }

    // ---- computeStyle (webapi.js computeStyle1), for a spec without
    // custom properties, logical properties, animations or transitions

    /// the computed style of an element from its declarations (names and
    /// value numbers in the cascade's order), under parent (0 none); 0 and
    /// bad when it needs what DomTree does not do
    pub fn compute(&mut self, spec: &Cs, parent: usize, root: bool, rootPx: f64, vw: f64, vh: f64) -> usize {
        let pc = self.styles[parent].clone();
        let hasP = parent != 0;
        let mut out = Cs::new();
        out.vars = self.varsFor(spec, &pc, hasP);
        let vars = out.vars;
        // inherited from the parent first
        if hasP {
            let inh = self.inhOrder.clone();
            for &ip in inh.iter() {
                let pv = pc.get(ip);
                if pv >= 0 {
                    out.set(ip, pv);
                }
            }
        }
        let fontPx = if hasP { pc.fontPx } else { 16.0 };
        // (the root's rem is its own size; its size's rem is 16)
        let rootPx0 = if root { 16.0 } else { rootPx };
        let fsRaw = spec.get(self.nFontSize);
        if spec.has(self.nFontSize) && fsRaw >= 0 {
            let fs0 = self.text(fsRaw);
            let mut fs = self.resolveVars(&fs0, vars, 0);
            if fs == "inherit" {
                fs = if hasP { self.text(pc.get(self.nFontSize)) } else { "16px".to_string() };
            }
            let px = self.fontSizePx(&fs, fontPx, rootPx0, vw, vh);
            if self.bad {
                return 0;
            }
            let t = fmt_px(px);
            let vid = self.value(&t);
            out.set(self.nFontSize, vid);
            out.fontPx = px;
            out.fsKw = is_size_keyword(&fs) && (if hasP { pc.fsKw } else { true });
        } else {
            out.fontPx = fontPx;
            out.fsKw = if hasP { pc.fsKw } else { true };
            let famS = if spec.has(self.nFontFamily) { self.text(spec.get(self.nFontFamily)) } else if hasP { self.text(pc.get(self.nFontFamily)) } else { String::new() };
            let mono = famS.trim() == "monospace";
            let pMono = if hasP { self.text(pc.get(self.nFontFamily)).trim() == "monospace" } else { false };
            if out.fsKw && mono != pMono {
                out.fontPx = if mono { fontPx * 13.0 / 16.0 } else { fontPx * 16.0 / 13.0 };
                let t = fmt_px(out.fontPx);
                let vid = self.value(&t);
                out.set(self.nFontSize, vid);
            }
            if out.get(self.nFontSize) < 0 {
                let t = fmt_px(fontPx);
                let vid = self.value(&t);
                out.set(self.nFontSize, vid);
            }
        }
        let mut ctx = Ctx::new(out.fontPx, if root { out.fontPx } else { rootPx }, vw / 100.0, vh / 100.0);
        let fam0 = (if spec.has(self.nFontFamily) { self.text(spec.get(self.nFontFamily)) } else if hasP { self.text(pc.get(self.nFontFamily)) } else { String::new() }).to_lowercase();
        if fam0.contains("ahem") {
            ctx.ch = ctx.em;
            ctx.ex = ctx.em * 0.8;
        } else if fam0.contains("mono") || fam0.contains("courier") || fam0.contains("consolas") {
            ctx.ch = ctx.em * 0.6021;
        }
        let order = spec.order.clone();
        // (logical longhands go to the physical side of the element's own
        // writing mode and direction)
        let mut logical = false;
        for &n in order.iter() {
            if self.physL[n] >= 0 || (self.shorthand[n] && is_logical_shorthand(&self.names[n])) {
                logical = true;
                break;
            }
        }
        let mut rtl = false;
        if logical {
            let nWm = self.nWritingMode;
            let nDir = self.nDirection;
            let wm = self.ownOf(spec, nWm, vars, &pc, hasP);
            if wm.starts_with("vertical") || wm.starts_with("sideways") {
                self.fail("vertical writing");
                return 0;
            }
            rtl = self.ownOf(spec, nDir, vars, &pc, hasP) == "rtl";
        }
        for &n0 in order.iter() {
            let mut n = n0;
            if n == self.nFontSize {
                continue;
            }
            if logical {
                let ph = if rtl { self.physR[n] } else { self.physL[n] };
                if ph >= 0 {
                    // (of it and its physical property, the one set later)
                    let pn = ph as usize;
                    if spec.get(pn) >= 0 && self.seq[pn] > self.seq[n] {
                        continue;
                    }
                    n = pn;
                } else {
                    let lg = self.logicalOf(spec, n, rtl);
                    if lg >= 0 && self.seq[lg as usize] > self.seq[n] {
                        continue;
                    }
                }
            }
            let vid = spec.get(n0);
            if vid < 0 || self.names[n].starts_with("--") {
                continue;
            }
            let mut v = self.text(vid);
            if v.contains("var(") {
                v = self.resolveVars(&v, vars, 0);
                // (a shorthand's parts are known once it is substituted:
                // webapi.js's expandShorthand)
                if self.shorthand[n] {
                    let name = self.names[n].clone();
                    let mut ln: Vec<String> = Vec::new();
                    let mut lv: Vec<String> = Vec::new();
                    let known = if name == "background" { self.backgroundParts(&v, &mut ln, &mut lv) } else { expand_shorthand(&name, &v, &mut ln, &mut lv) };
                    if !known {
                        self.fail(&format!("var() in {}", name));
                        return 0;
                    }
                    let mut q = 0;
                    while q < ln.len() {
                        let mut k = self.name(&ln[q]);
                        let ph = if rtl { self.physR[k] } else { self.physL[k] };
                        if ph >= 0 {
                            k = ph as usize;
                        }
                        let cv = self.computeValue(k, &lv[q], &ctx, &pc, hasP);
                        if self.bad {
                            return 0;
                        }
                        let cid = self.value(&cv);
                        out.set(k, cid);
                        q += 1;
                    }
                    continue;
                }
            }
            let kw = v.to_lowercase();
            if kw == "inherit" {
                let cc = hasP && contains_name(&pc.cc, n);
                if cc {
                    let c = self.value("currentcolor");
                    out.set(n, c);
                } else if hasP && pc.get(n) >= 0 {
                    out.set(n, pc.get(n));
                } else {
                    out.set(n, self.initial[n]);
                }
                continue;
            }
            if kw == "initial" || kw == "revert" || kw == "revert-layer" {
                out.set(n, self.initial[n]);
                continue;
            }
            if kw == "unset" {
                if self.inherited[n] && hasP {
                    out.set(n, pc.get(n));
                } else {
                    out.set(n, self.initial[n]);
                }
                continue;
            }
            let cv = self.computeValue(n, &v, &ctx, &pc, hasP);
            if self.bad {
                return 0;
            }
            let cid = self.value(&cv);
            out.set(n, cid);
        }
        // (the animation shorthand and its longhands: the one set later)
        if spec.get(self.nAnimation) >= 0 {
            let sa = self.seq[self.nAnimation];
            for &n in order.iter() {
                if spec.get(n) < 0 || !self.names[n].starts_with("animation-") {
                    continue;
                }
                if self.seq[n] < sa {
                    out.del(n);
                } else if n == self.nAnimationName && out.get(n) == self.vNone {
                    out.set(self.nAnimation, self.vNone);
                }
            }
        }
        if out.get(self.nDisplay) < 0 {
            out.set(self.nDisplay, self.vInline);
        }
        if spec.get(self.nTransition) >= 0 {
            self.transitionLonghands(&mut out, spec);
        }
        // (a side with a style and no width has the initial one, medium)
        let sides = ["top", "right", "bottom", "left"];
        for sd in sides.iter() {
            let sn = self.name(&format!("border-{}-style", sd));
            let wn = self.name(&format!("border-{}-width", sd));
            let st = out.get(sn);
            if st >= 0 {
                let s = self.text(st);
                if s != "none" && s != "hidden" && !out.has(wn) {
                    let w = self.value("3px");
                    out.set(wn, w);
                }
            }
        }
        // the two-keyword forms of display as the one-keyword ones
        let d0 = self.text(out.get(self.nDisplay));
        if d0.trim().contains(' ') || d0.trim().contains('\t') {
            let low = d0.trim().to_lowercase();
            let ws: Vec<&str> = low.split_whitespace().collect();
            let mut dIn = false;
            let mut inner = String::new();
            for w in ws.iter() {
                if *w == "inline" {
                    dIn = true;
                } else if *w != "block" && *w != "run-in" && inner.is_empty() {
                    inner = w.to_string();
                }
            }
            if inner.is_empty() {
                inner = "flow".to_string();
            }
            let nd = if inner == "flow" {
                if dIn { "inline".to_string() } else { "block".to_string() }
            } else if inner == "flow-root" {
                if dIn { "inline-block".to_string() } else { "flow-root".to_string() }
            } else if inner == "flex" || inner == "grid" || inner == "grid-lanes" || inner == "table" {
                if dIn { format!("inline-{}", inner) } else { inner.clone() }
            } else if inner == "list-item" {
                "list-item".to_string()
            } else {
                d0.clone()
            };
            let ndv = self.value(&nd);
            out.set(self.nDisplay, ndv);
        }
        // (a translation's percentages are of the element's border box)
        let tf = self.text(out.get(self.nTransform));
        let tl = self.text(out.get(self.nTranslate));
        if tf.contains('%') || tl.contains('%') {
            if !self.boxOf(&mut out) {
                self.fail("transform %");
                return 0;
            }
            if tf.contains('%') {
                let t = self.transformPct(&tf, &out, rootPx, vw, vh);
                if self.bad {
                    return 0;
                }
                let tv = self.value(&t);
                out.set(self.nTransform, tv);
            }
            self.translatePct(&mut out, rootPx, vw, vh);
            if self.bad {
                return 0;
            }
        }
        // currentcolor in colours
        let col = if out.get(self.nColor) >= 0 { self.text(out.get(self.nColor)) } else { "rgb(0, 0, 0)".to_string() };
        let ord = out.order.clone();
        for &n in ord.iter() {
            if n == self.nColor {
                continue;
            }
            let v = out.get(n);
            if v < 0 {
                continue;
            }
            let s = self.values[v as usize].clone();
            if !s.to_lowercase().contains("currentcolor") {
                continue;
            }
            if s.to_lowercase() == "currentcolor" {
                out.cc.push(n);
            }
            let r = replace_ci(&s, "currentcolor", &col);
            let rv = self.value(&r);
            out.set(n, rv);
        }
        let disp = self.text(out.get(self.nDisplay));
        let pos = self.text(out.get(self.nPosition));
        let absol = pos == "absolute" || pos == "fixed";
        out.ia = absol && disp.starts_with("inline");
        if absol && disp.starts_with("inline") {
            let nd = if disp == "inline-flex" { "flex" } else if disp == "inline-grid" { "grid" } else if disp == "inline-grid-lanes" { "grid-lanes" } else { "block" };
            let v = self.value(nd);
            out.set(self.nDisplay, v);
        }
        if hasP {
            let pd = self.text(pc.get(self.nDisplay));
            let d2 = self.text(out.get(self.nDisplay));
            let fg = pd == "flex" || pd == "inline-flex" || pd == "grid" || pd == "inline-grid" || pd == "grid-lanes" || pd == "inline-grid-lanes";
            if fg && d2.starts_with("inline") {
                let nd = if d2 == "inline-flex" { "flex".to_string() } else if d2 == "inline-grid" { "grid".to_string() } else if d2 == "inline-grid-lanes" { "grid-lanes".to_string() } else if d2 == "inline-block" || d2 == "inline" { "block".to_string() } else { d2.clone() };
                let v = self.value(&nd);
                out.set(self.nDisplay, v);
            }
        }
        self.intern(out)
    }

    /// webapi.js transitionLonghands: the transition shorthand's longhands
    fn transitionLonghands(&mut self, out: &mut Cs, spec: &Cs) {
        let v = self.text(out.get(self.nTransition));
        let parts = if v.is_empty() || v == "none" { vec!["all 0s ease 0s".to_string()] } else { split_comma(&v) };
        let mut pr = String::new();
        let mut du = String::new();
        let mut de = String::new();
        let mut ti = String::new();
        for part in parts.iter() {
            let mut p = "all".to_string();
            let mut d: f64 = 0.0;
            let mut dl: f64 = 0.0;
            let mut tf = "ease".to_string();
            let mut times = 0;
            for tk in split_value(part).iter() {
                let lo = tk.to_lowercase();
                let num = if lo.ends_with("ms") { lo[0..lo.len() - 2].to_string() } else if lo.ends_with('s') { lo[0..lo.len() - 1].to_string() } else { String::new() };
                if is_signed_number(&num) {
                    let ms = parse_float(&num) * (if lo.ends_with("ms") { 1.0 } else { 1000.0 });
                    if times == 0 {
                        d = ms;
                    } else {
                        dl = ms;
                    }
                    times += 1;
                } else if is_easing(&lo) {
                    tf = lo;
                } else if lo != "normal" && lo != "allow-discrete" {
                    p = lo;
                }
            }
            if !pr.is_empty() {
                pr.push_str(", ");
                du.push_str(", ");
                de.push_str(", ");
                ti.push_str(", ");
            }
            pr.push_str(&p);
            du.push_str(&fmt_sec(d));
            de.push_str(&fmt_sec(dl));
            ti.push_str(&tf);
        }
        let ns = ["transition-property", "transition-duration", "transition-delay", "transition-timing-function"];
        let vs = [pr, du, de, ti];
        let mut i = 0;
        while i < 4 {
            let n = self.name(ns[i]);
            if spec.get(n) < 0 {
                let vid = self.value(&vs[i]);
                out.set(n, vid);
            }
            i += 1;
        }
    }

    /// whether style id has transitions or animations running times
    pub fn transits(&self, id: usize) -> bool {
        let c = self.styles[id].clone();
        let t = c.get(self.nTransition);
        if t >= 0 && t != self.vNone && !self.values[t as usize].is_empty() {
            return true;
        }
        let d = c.get(self.nTransitionDuration);
        if d >= 0 {
            for b in self.values[d as usize].bytes() {
                if b >= 49 && b <= 57 {
                    return true;
                }
            }
        }
        false
    }

    /// whether a transition may start from style `a` to style `b`
    /// (webapi.js startTransitions): a property b's list names, for longer
    /// than 0, changed, and not to one of the values that change at once.
    /// Only a sure no is false; webapi.js runs the others.
    pub fn transitStarts(&self, a: usize, b: usize) -> bool {
        let from = self.styles[a].clone();
        let to = self.styles[b].clone();
        if self.text(from.get(self.nDisplay)) == "none" || self.text(to.get(self.nDisplay)) == "none" {
            return false;
        }
        let tp = self.text(to.get(self.nTransitionProperty));
        let td = self.text(to.get(self.nTransitionDuration));
        if td.is_empty() {
            return true;
        }
        if tp.is_empty() && to.get(self.nTransition) >= 0 && self.text(to.get(self.nTransition)) != "none" {
            return true;
        }
        let props = split_comma(&(if tp.is_empty() { "all".to_string() } else { tp }).to_lowercase());
        let times = split_comma(&td);
        if times.is_empty() {
            return true;
        }
        // (the later of two that name a property is its own; one named
        // goes before `all`)
        let mut names: Vec<String> = Vec::new();
        let mut runs: Vec<bool> = Vec::new();
        let mut i = 0;
        while i < props.len() {
            names.push(props[i].trim().to_string());
            let mut some = false;
            for c in times[i % times.len()].bytes() {
                if c >= 49 && c <= 57 {
                    some = true;
                }
            }
            runs.push(some);
            i += 1;
        }
        let mut k = 0;
        while k < 2 {
            let order = if k == 0 { to.order.clone() } else { from.order.clone() };
            for &n in order.iter() {
                let mut x = from.get(n);
                let mut y = to.get(n);
                if x < 0 && n < self.initial.len() {
                    x = self.initial[n];
                }
                if y < 0 && n < self.initial.len() {
                    y = self.initial[n];
                }
                if x == y || x < 0 || y < 0 {
                    continue;
                }
                let name = self.names[n].clone();
                let mut own = false;
                let mut all = false;
                let mut named = false;
                let mut j = 0;
                while j < names.len() {
                    if names[j] == "all" {
                        all = runs[j];
                    } else if names[j] != "none" && transition_names(&names[j], &name) {
                        named = true;
                        own = runs[j];
                    }
                    j += 1;
                }
                let go = if named { own } else { all };
                if go && !at_once(&name) {
                    return true;
                }
            }
            k += 1;
        }
        false
    }

    /// webapi.js individualTransforms: translate, rotate, scale and the
    /// transform list as one list ("" none of the three); "%" when the
    /// translation is of the box
    pub fn oneTransform(&self, c: &Cs) -> String {
        let tr = self.text(c.get(self.nTranslate));
        let ro = self.text(c.get(self.nRotate));
        let sc = self.text(c.get(self.nScale));
        let hasT = !tr.is_empty() && tr != "none";
        let hasR = !ro.is_empty() && ro != "none";
        let hasS = !sc.is_empty() && sc != "none";
        if !hasT && !hasR && !hasS {
            return String::new();
        }
        let mut out: Vec<String> = Vec::new();
        if hasT {
            if !c.tr.is_empty() {
                out.push(c.tr.clone());
            } else if tr.contains('%') {
                return "%".to_string();
            } else {
                let f = translate_fn(&tr);
                if !f.is_empty() {
                    out.push(f);
                }
            }
        }
        if hasR {
            let r = split_value(&ro);
            if r.is_empty() {
                return "%".to_string();
            }
            let ang = r[r.len() - 1].clone();
            if r.len() == 1 || r[0] == "z" || (r.len() == 4 && parse_float(&r[0]) == 0.0 && parse_float(&r[1]) == 0.0) {
                out.push(format!("rotate({})", ang));
            } else if r[0] == "x" {
                out.push(format!("rotateX({})", ang));
            } else if r[0] == "y" {
                out.push(format!("rotateY({})", ang));
            } else if r.len() == 4 {
                out.push(format!("rotate3d({})", r.join(", ")));
            }
        }
        if hasS {
            let v = split_value(&sc);
            if v.is_empty() {
                return "%".to_string();
            }
            if v.len() > 2 {
                out.push(format!("scale3d({})", v.join(", ")));
            } else {
                let y = if v.len() > 1 { v[1].clone() } else { v[0].clone() };
                out.push(format!("scale({}, {})", v[0], y));
            }
        }
        let tf = self.text(c.get(self.nTransform));
        if !tf.is_empty() && tf != "none" {
            out.push(tf);
        }
        out.join(" ")
    }

    /// the element's own writing-mode or direction (computeStyle's wmOf)
    fn ownOf(&mut self, spec: &Cs, n: usize, vars: usize, pc: &Cs, hasP: bool) -> String {
        let mut w = String::new();
        if spec.get(n) >= 0 {
            let t = self.text(spec.get(n));
            w = self.resolveVars(&t, vars, 0);
        }
        if w == "initial" {
            return self.text(self.initial[n]);
        }
        if !w.is_empty() && w != "inherit" && w != "unset" {
            return w;
        }
        if hasP {
            return self.text(pc.get(n));
        }
        self.text(self.initial[n])
    }

    /// the logical longhand in spec that is the physical property n (-1)
    fn logicalOf(&self, spec: &Cs, n: usize, rtl: bool) -> i64 {
        for &m in spec.order.iter() {
            let ph = if rtl { self.physR[m] } else { self.physL[m] };
            if ph == n as i64 && spec.get(m) >= 0 {
                return m as i64;
            }
        }
        -1
    }

    pub fn fontSizePx(&mut self, v0: &str, parentPx: f64, rootPx: f64, vw: f64, vh: f64) -> f64 {
        let v = v0.trim().to_lowercase();
        if v == "xx-small" {
            return 9.0;
        }
        if v == "x-small" {
            return 10.0;
        }
        if v == "small" {
            return 13.0;
        }
        if v == "medium" {
            return 16.0;
        }
        if v == "large" {
            return 18.0;
        }
        if v == "x-large" {
            return 24.0;
        }
        if v == "xx-large" {
            return 32.0;
        }
        if v == "xxx-large" {
            return 48.0;
        }
        if v == "smaller" {
            return parentPx / 1.2;
        }
        if v == "larger" {
            return parentPx * 1.2;
        }
        let mut ctx = Ctx::new(parentPx, rootPx, vw / 100.0, vh / 100.0);
        ctx.pct = parentPx;
        ctx.hasPct = true;
        let l = self.lengthPx(&v, &ctx);
        if self.bad {
            return 0.0;
        }
        if is_nan(l) {
            return parentPx;
        }
        l
    }

    /// webapi.js calcPx: calc() and the like of terms with a length in px
    /// (NaN: none, as a % without what it is of)
    pub fn calcPx(&mut self, v: &str, ctx: &Ctx) -> f64 {
        let low = v.to_lowercase();
        let s = if low.starts_with("calc(") { low[4..].to_string() } else { low };
        let bs: Vec<u8> = s.as_bytes().to_vec();
        let n = bs.len();
        let mut toks: Vec<String> = Vec::new();
        let mut i: usize = 0;
        while i < n {
            while i < n && is_space(bs[i]) {
                i += 1;
            }
            if i >= n {
                break;
            }
            let c = bs[i];
            let mut j = i;
            if c == 45 {
                j += 1;
            }
            let d0 = j;
            while j < n && ((bs[j] >= 48 && bs[j] <= 57) || bs[j] == 46) {
                j += 1;
            }
            if j > d0 {
                // (a number: an exponent, its unit)
                if j < n && bs[j] == 101 {
                    let mut e = j + 1;
                    if e < n && bs[e] == 45 {
                        e += 1;
                    }
                    let e0 = e;
                    while e < n && bs[e] >= 48 && bs[e] <= 57 {
                        e += 1;
                    }
                    if e > e0 {
                        j = e;
                    }
                }
                while j < n && ((bs[j] >= 97 && bs[j] <= 122) || bs[j] == 37) {
                    j += 1;
                }
                toks.push(s[i..j].to_string());
                i = j;
                continue;
            }
            if c == 40 || c == 41 || c == 43 || c == 45 || c == 42 || c == 47 || c == 44 {
                toks.push(s[i..i + 1].to_string());
                i += 1;
                continue;
            }
            let rest = &s[i..];
            let f = if rest.starts_with("min(") { 4 } else if rest.starts_with("max(") { 4 } else if rest.starts_with("clamp(") { 6 } else if rest.starts_with("calc(") { 5 } else { 0 };
            if f == 0 {
                return nan();
            }
            toks.push(s[i..i + f].to_string());
            i += f;
        }
        self.calcToks = toks;
        self.calcAt = 0;
        self.calcNum = false;
        self.calcExpr(ctx)
    }
    fn calcTok(&self) -> String {
        if self.calcAt < self.calcToks.len() {
            return self.calcToks[self.calcAt].clone();
        }
        String::new()
    }
    fn calcPrimary(&mut self, ctx: &Ctx) -> f64 {
        let t = self.calcTok();
        self.calcAt += 1;
        if t == "(" || t == "calc(" {
            let e = self.calcExpr(ctx);
            self.calcAt += 1;
            return e;
        }
        if t == "min(" || t == "max(" || t == "clamp(" {
            let mut args: Vec<f64> = Vec::new();
            let mut plain = false;
            let mut none = false;
            loop {
                let a = self.calcExpr(ctx);
                if is_nan(a) {
                    none = true;
                } else if self.calcNum {
                    plain = true;
                }
                args.push(a);
                if self.calcTok() != "," {
                    break;
                }
                self.calcAt += 1;
            }
            self.calcAt += 1;
            self.calcNum = false;
            if none {
                return nan();
            }
            if plain || (t == "clamp(" && args.len() < 3) {
                // (webapi.js's is not a number)
                self.fail("min() of numbers");
                return nan();
            }
            if t == "clamp(" {
                let m = if args[1] < args[2] { args[1] } else { args[2] };
                return if args[0] > m { args[0] } else { m };
            }
            let mut r = args[0];
            for &a in args.iter() {
                if (t == "min(" && a < r) || (t == "max(" && a > r) {
                    r = a;
                }
            }
            return r;
        }
        if t == "-" {
            // (webapi.js: -{num} is not a number)
            let p = self.calcPrimary(ctx);
            if !is_nan(p) && self.calcNum {
                self.fail("minus a number");
                return nan();
            }
            return -p;
        }
        let bs: Vec<u8> = t.as_bytes().to_vec();
        let k: usize = if !bs.is_empty() && bs[0] == 45 { 1 } else { 0 };
        if k < bs.len() && ((bs[k] >= 48 && bs[k] <= 57) || bs[k] == 46) {
            let last = bs[bs.len() - 1];
            if (last >= 48 && last <= 57) || last == 46 {
                self.calcNum = true;
                return parse_float(&t);
            }
            self.calcNum = false;
            return self.lengthPx(&t, ctx);
        }
        nan()
    }
    fn calcTerm(&mut self, ctx: &Ctx) -> f64 {
        let mut a = self.calcPrimary(ctx);
        let mut aNum = self.calcNum;
        loop {
            let op = self.calcTok();
            if op != "*" && op != "/" {
                break;
            }
            self.calcAt += 1;
            let b = self.calcPrimary(ctx);
            if is_nan(a) || is_nan(b) {
                return nan();
            }
            a = if op == "*" { a * b } else { a / b };
            aNum = aNum && self.calcNum;
        }
        self.calcNum = aNum;
        a
    }
    fn calcExpr(&mut self, ctx: &Ctx) -> f64 {
        let mut a = self.calcTerm(ctx);
        loop {
            let op = self.calcTok();
            if op != "+" && op != "-" {
                break;
            }
            self.calcAt += 1;
            let b = self.calcTerm(ctx);
            if is_nan(a) || is_nan(b) {
                return nan();
            }
            a = if op == "+" { a + b } else { a - b };
            self.calcNum = false;
        }
        a
    }

    /// webapi.js calcLengths: each calc()/min()/max() in v that has a
    /// length, in px; own: only a function's own name (not minmax()'s max)
    fn calcLengths(&mut self, v: &str, ctx: &Ctx, own: bool) -> String {
        let low = v.to_lowercase();
        if low.len() != v.len() {
            self.fail("calc text");
            return v.to_string();
        }
        let bs: Vec<u8> = low.as_bytes().to_vec();
        let mut out = String::new();
        let mut i: usize = 0;
        let mut k: usize = 0;
        while k < bs.len() {
            let rest = &low[k..];
            let f: usize = if bs[k] != 99 && bs[k] != 109 { 0 } else if rest.starts_with("calc(") { 4 } else if rest.starts_with("min(") || rest.starts_with("max(") { 3 } else if rest.starts_with("clamp(") { 5 } else { 0 };
            let mut ok = f > 0;
            if ok && own && k > 0 {
                let c = bs[k - 1];
                ok = k > i && !((c >= 97 && c <= 122) || c == 45);
            }
            if !ok {
                k += 1;
                while k < bs.len() && (bs[k] & 192) == 128 {
                    k += 1;
                }
                continue;
            }
            let close = find_close(&bs, k + f);
            if close < 0 {
                break;
            }
            let cu = close as usize + 1;
            let px = self.calcPx(&v[k..cu], ctx);
            if self.bad {
                return v.to_string();
            }
            out.push_str(&v[i..k]);
            if is_nan(px) {
                out.push_str(&v[k..cu]);
            } else {
                out.push_str(&fmt_px(px));
            }
            i = cu;
            k = cu;
        }
        out.push_str(&v[i..]);
        out
    }

    /// each length of units in v, after a character of pre (or the start),
    /// in px; post: what may follow it ("" no letter, digit or _)
    fn lengthsPx(&mut self, v: &str, ctx: &Ctx, pre: &str, units: &str, post: &str) -> String {
        let bs: Vec<u8> = v.as_bytes().to_vec();
        let ps: Vec<u8> = pre.as_bytes().to_vec();
        let qs: Vec<u8> = post.as_bytes().to_vec();
        let n = bs.len();
        let mut out = String::new();
        let mut last: usize = 0;
        let mut p: usize = 0;
        let mut first = true;
        while p < n {
            // (at the start nothing, else the character at p, before it)
            let mut st = p;
            if !first {
                if !ps.contains(&bs[p]) {
                    p += 1;
                    continue;
                }
                st = p + 1;
            }
            let e = number_end(&bs, st);
            let mut hit = false;
            if e > st {
                let mut u = e;
                while u < n && is_word(bs[u]) {
                    u += 1;
                }
                let ok = if qs.is_empty() { true } else { u >= n || qs.contains(&bs[u]) };
                if u > e && ok {
                    let un = format!(" {} ", v[e..u].to_lowercase());
                    if units.contains(&un) {
                        let px = self.lengthPx(&v[st..u], ctx);
                        if !is_nan(px) {
                            out.push_str(&v[last..st]);
                            out.push_str(&fmt_px(px));
                            last = u;
                        }
                        p = u;
                        hit = true;
                    }
                }
            }
            if first {
                first = false;
                continue;
            }
            if !hit {
                p += 1;
            }
        }
        out.push_str(&v[last..]);
        out
    }

    /// webapi.js unitlessCalc: the number a calc() of plain numbers is
    /// (NaN: not one)
    fn unitlessCalc(&mut self, v: &str) -> f64 {
        let low = v.to_lowercase();
        if !is_calc(&low) {
            return nan();
        }
        // (calc as its parenthesis, min, max and clamp as m, M and c)
        let t = low.replace("calc(", "(").replace("min(", "\"(").replace("max(", "#(").replace("clamp(", "$(");
        let bs: Vec<u8> = t.as_bytes().to_vec();
        for &b in bs.iter() {
            if (b >= 97 && b <= 122) || b == 37 {
                return nan();
            }
        }
        self.uSrc = bs;
        self.uAt = 0;
        self.uBad = false;
        let r = self.uExpr();
        self.uSkip();
        if self.uBad || self.uAt != self.uSrc.len() || is_nan(r) || is_inf(r) {
            return nan();
        }
        r
    }
    fn uSkip(&mut self) {
        while self.uAt < self.uSrc.len() && is_space(self.uSrc[self.uAt]) {
            self.uAt += 1;
        }
    }
    fn uPeek(&self) -> u8 {
        if self.uAt < self.uSrc.len() {
            return self.uSrc[self.uAt];
        }
        0
    }
    fn uAtom(&mut self) -> f64 {
        self.uSkip();
        if self.uBad {
            return 0.0;
        }
        let c = self.uPeek();
        if c == 34 || c == 35 || c == 36 {
            self.uAt += 2;
            let mut args: Vec<f64> = Vec::new();
            args.push(self.uExpr());
            self.uSkip();
            while self.uPeek() == 44 && !self.uBad {
                self.uAt += 1;
                args.push(self.uExpr());
                self.uSkip();
            }
            if self.uPeek() != 41 || (c == 36 && args.len() < 3) {
                self.uBad = true;
                return 0.0;
            }
            self.uAt += 1;
            if c == 36 {
                let m = if args[0] > args[1] { args[0] } else { args[1] };
                return if m < args[2] { m } else { args[2] };
            }
            let mut r = args[0];
            for &a in args.iter() {
                if (c == 34 && a < r) || (c == 35 && a > r) {
                    r = a;
                }
            }
            return r;
        }
        if c == 40 {
            self.uAt += 1;
            let e = self.uExpr();
            self.uSkip();
            if self.uPeek() != 41 {
                self.uBad = true;
                return 0.0;
            }
            self.uAt += 1;
            return e;
        }
        let e = number_end(&self.uSrc, self.uAt);
        if e == self.uAt {
            self.uBad = true;
            return 0.0;
        }
        let mut t = String::new();
        let mut i = self.uAt;
        while i < e {
            t.push(self.uSrc[i] as char);
            i += 1;
        }
        self.uAt = e;
        parse_float(&t)
    }
    fn uTerm(&mut self) -> f64 {
        let mut x = self.uAtom();
        loop {
            self.uSkip();
            let c = self.uPeek();
            if c != 42 && c != 47 || self.uBad {
                return x;
            }
            self.uAt += 1;
            let y = self.uAtom();
            x = if c == 42 { x * y } else { x / y };
        }
    }
    fn uExpr(&mut self) -> f64 {
        let mut x = self.uTerm();
        loop {
            self.uSkip();
            let c = self.uPeek();
            if c != 43 && c != 45 || self.uBad {
                return x;
            }
            self.uAt += 1;
            let y = self.uTerm();
            x = if c == 43 { x + y } else { x - y };
        }
    }

    /// a length in px; NaN for none (auto, a keyword, % without what it is
    /// of)
    pub fn lengthPx(&mut self, v0: &str, ctx: &Ctx) -> f64 {
        let v = v0.trim();
        let low = v.to_lowercase();
        if is_calc(&low) {
            return self.calcPx(v, ctx);
        }
        let bs: Vec<u8> = v.as_bytes().to_vec();
        let mut i: usize = 0;
        if i < bs.len() && (bs[i] == 43 || bs[i] == 45) {
            i += 1;
        }
        let ds = i;
        while i < bs.len() && ((bs[i] >= 48 && bs[i] <= 57) || bs[i] == 46) {
            i += 1;
        }
        if i == ds {
            return nan();
        }
        // (an exponent: e, e-)
        if i < bs.len() && (bs[i] == 101 || bs[i] == 69) {
            let mut j = i + 1;
            if j < bs.len() && bs[j] == 45 {
                j += 1;
            }
            let d0 = j;
            while j < bs.len() && bs[j] >= 48 && bs[j] <= 57 {
                j += 1;
            }
            if j > d0 {
                i = j;
            }
        }
        let numPart = &v[0..i];
        let unit = v[i..].to_lowercase();
        let n = parse_float(numPart);
        if unit.is_empty() {
            return if n == 0.0 { 0.0 } else { n };
        }
        if unit == "px" {
            return n;
        }
        if unit == "em" {
            return n * ctx.em;
        }
        if unit == "rem" {
            return n * ctx.rem;
        }
        if unit == "vw" {
            return n * ctx.vw;
        }
        if unit == "vh" {
            return n * ctx.vh;
        }
        if unit == "vmin" {
            return n * (if ctx.vw < ctx.vh { ctx.vw } else { ctx.vh });
        }
        if unit == "vmax" {
            return n * (if ctx.vw > ctx.vh { ctx.vw } else { ctx.vh });
        }
        if unit == "pt" {
            return n * 4.0 / 3.0;
        }
        if unit == "pc" {
            return n * 16.0;
        }
        if unit == "in" {
            return n * 96.0;
        }
        if unit == "cm" {
            return n * 96.0 / 2.54;
        }
        if unit == "mm" {
            return n * 96.0 / 25.4;
        }
        if unit == "q" {
            return n * 96.0 / 101.6;
        }
        if unit == "ch" {
            return n * (if ctx.ch >= 0.0 { ctx.ch } else { ctx.em / 2.0 });
        }
        if unit == "ex" {
            return n * (if ctx.ex >= 0.0 { ctx.ex } else { ctx.em / 2.0 });
        }
        if unit == "%" {
            return if ctx.hasPct { n * ctx.pct / 100.0 } else { nan() };
        }
        nan()
    }

    /// webapi.js computeValue for the values DomTree computes
    pub fn computeValue(&mut self, n: usize, v0: &str, ctx: &Ctx, pc: &Cs, hasP: bool) -> String {
        let v = v0.trim().to_string();
        let low = v.to_lowercase();
        let calc = is_calc(&low);
        let hasCalc = low.contains("calc(") || low.contains("min(") || low.contains("max(") || low.contains("clamp(");
        // (a font's var() in a circle is left as it is, as webapi.js does)
        if low.contains("var(") && self.names[n] == "font-family" {
            return v;
        }
        if low.contains("var(") {
            let fw = format!("function value {}: {}", self.names[n], v);
            self.fail(&fw);
            return v;
        }
        let name = self.names[n].clone();
        let mut kind = self.kind[n];
        if kind < 0 {
            kind = value_kind(&name);
            self.kind[n] = kind;
        }
        if name == "line-height" {
            if is_plain_number(&v) {
                return if v.starts_with('+') { v[1..].to_string() } else { v };
            }
            if calc {
                let un = self.unitlessCalc(&v);
                if !is_nan(un) {
                    return js_num(js_round(un * 1000000.0) / 1000000.0);
                }
            }
            if v == "normal" {
                return v;
            }
            let mut c2 = Ctx::new(ctx.em, ctx.rem, ctx.vw, ctx.vh);
            c2.pct = ctx.em;
            c2.hasPct = true;
            let lh = self.lengthPx(&v, &c2);
            return if is_nan(lh) { v } else { fmt_px(lh) };
        }
        if calc && (name == "z-index" || name == "order") {
            let zi = self.unitlessCalc(&v);
            if !is_nan(zi) {
                return js_num(js_round(zi));
            }
        }
        if kind & 1 != 0 {
            if v == "thin" {
                return "1px".to_string();
            }
            if v == "medium" {
                return "3px".to_string();
            }
            if v == "thick" {
                return "5px".to_string();
            }
        }
        if name == "background-size" || name == "background-position" {
            if hasCalc {
                let cv = self.calcLengths(&v, ctx, false);
                return self.unitsToPx(&cv, ctx, false);
            }
            return self.unitsToPx(&v, ctx, false);
        }
        if name == "grid-template-columns" || name == "grid-template-rows" || name == "grid-auto-columns" || name == "grid-auto-rows" {
            let mut cv = v.clone();
            if hasCalc {
                cv = self.calcLengths(&v, ctx, true);
            }
            return self.lengthsPx(&cv, ctx, " \t\n\r(,", " rem em vw vh ", " \t\n\r),");
        }
        if name == "border-spacing" {
            let mut o = String::new();
            for w in v.split_whitespace() {
                if !o.is_empty() {
                    o.push(' ');
                }
                let q = self.lengthPx(w, ctx);
                if is_nan(q) {
                    o.push_str(w);
                } else {
                    o.push_str(&fmt_px(q));
                }
            }
            return o;
        }
        if name == "scrollbar-color" {
            if low == "auto" {
                return "auto".to_string();
            }
            // (each colour: a function to its first parenthesis closed)
            let mut o = String::new();
            for w in split_value(&v).iter() {
                if w.contains('(') && (w.split('(').count() != 2 || !w.ends_with(')')) {
                    self.fail("scrollbar-color");
                    return v;
                }
                if !o.is_empty() {
                    o.push(' ');
                }
                o.push_str(&self.normalizeColor(w));
            }
            return o;
        }
        if kind & 2 != 0 {
            if v.contains('%') && !calc {
                return v;
            }
            let px = self.lengthPx(&v, ctx);
            if !is_nan(px) {
                return fmt_px(px);
            }
            // (a calc() with a percentage stays one, its other lengths in px)
            if calc {
                return self.lengthsPx(&v, ctx, " \t\n\r(,*/+-", " rem em vw vh vmin vmax pt pc in cm mm q ch ex px ", "");
            }
            return v;
        }
        if kind & 4 != 0 {
            if low == "currentcolor" {
                if name == "color" {
                    return if hasP { self.text(pc.get(self.nColor)) } else { "rgb(0, 0, 0)".to_string() };
                }
                return v;
            }
            return self.normalizeColor(&v);
        }
        if name == "font-weight" {
            if v == "normal" {
                return "400".to_string();
            }
            if v == "bold" {
                return "700".to_string();
            }
            if v == "bolder" || v == "lighter" {
                let mut pw = 400.0;
                if hasP {
                    let t = self.text(pc.get(self.nFontWeight));
                    let p = parse_int(&t);
                    if !is_nan(p) && p != 0.0 {
                        pw = p;
                    }
                }
                if v == "bolder" {
                    return js_num(if pw + 300.0 < 900.0 { pw + 300.0 } else { 900.0 });
                }
                return js_num(if pw - 300.0 > 100.0 { pw - 300.0 } else { 100.0 });
            }
            return v;
        }
        if (name == "translate" || name == "transform") && hasCalc {
            let cv = self.calcLengths(&v, ctx, false);
            return self.emToPx(&cv, ctx);
        }
        if name == "translate" || name == "box-shadow" || name == "transform" || name == "text-shadow" {
            return self.emToPx(&v, ctx);
        }
        v
    }

    /// (n)(rem|em)\b as px, as computeValue's replace for translate,
    /// transform and the shadows
    fn emToPx(&mut self, v: &str, ctx: &Ctx) -> String {
        if !v.contains("em") {
            return v.to_string();
        }
        let bs: Vec<u8> = v.as_bytes().to_vec();
        let mut out = String::new();
        let mut i: usize = 0;
        let mut last: usize = 0;
        while i < bs.len() {
            let c = bs[i];
            let isStart = c == 45 || c == 46 || (c >= 48 && c <= 57);
            if !isStart {
                i += 1;
                continue;
            }
            // a run of -?[\d.]+ (the regex takes the longest at the first place it can)
            let st = i;
            let mut j = i;
            if bs[j] == 45 {
                j += 1;
            }
            let d0 = j;
            while j < bs.len() && ((bs[j] >= 48 && bs[j] <= 57) || bs[j] == 46) {
                j += 1;
            }
            if j == d0 {
                i += 1;
                continue;
            }
            let mut unitLen = 0;
            let mut isRem = false;
            if j + 3 <= bs.len() && &v[j..j + 3] == "rem" {
                unitLen = 3;
                isRem = true;
            } else if j + 2 <= bs.len() && &v[j..j + 2] == "em" {
                unitLen = 2;
            }
            if unitLen == 0 || (j + unitLen < bs.len() && is_word(bs[j + unitLen])) {
                i = j;
                continue;
            }
            let n = parse_float(&v[st..j]);
            out.push_str(&v[last..st]);
            out.push_str(&fmt_px(n * (if isRem { ctx.rem } else { ctx.em })));
            last = j + unitLen;
            i = last;
        }
        out.push_str(&v[last..]);
        out
    }

    /// background-size / -position: each length of rem, em, vw... in px
    fn unitsToPx(&mut self, v: &str, ctx: &Ctx, _x: bool) -> String {
        let low = v.to_lowercase();
        let units = ["rem", "em", "vw", "vh", "vmin", "vmax", "pt", "pc", "in", "cm", "mm", "q"];
        let mut any = false;
        for u in units.iter() {
            if low.contains(u) {
                any = true;
            }
        }
        if !any {
            return v.to_string();
        }
        // (tokens separated by spaces and commas)
        let mut out = String::new();
        let mut cur = String::new();
        for ch in v.chars() {
            if ch == ' ' || ch == ',' || ch == '\t' || ch == '\n' {
                out.push_str(&self.tokenPx(&cur, ctx));
                cur = String::new();
                out.push(ch);
            } else {
                cur.push(ch);
            }
        }
        out.push_str(&self.tokenPx(&cur, ctx));
        out
    }
    fn tokenPx(&mut self, t: &str, ctx: &Ctx) -> String {
        if t.is_empty() {
            return String::new();
        }
        let low = t.to_lowercase();
        let units = ["rem", "em", "vw", "vh", "vmin", "vmax", "pt", "pc", "in", "cm", "mm", "q"];
        for u in units.iter() {
            if low.ends_with(u) {
                let num = &t[0..t.len() - u.len()];
                if is_plain_number(num) || (num.starts_with('-') && is_plain_number(&num[1..])) {
                    let q = self.lengthPx(t, ctx);
                    if !is_nan(q) {
                        return fmt_px(q);
                    }
                }
                return t.to_string();
            }
        }
        t.to_string()
    }

    /// webapi.js colorMix: the body of color-mix() ("" not one it does)
    fn colorMix(&mut self, body: &str) -> String {
        let none = String::new();
        let parts = split_comma(body);
        if parts.len() != 3 {
            return none;
        }
        let p0 = parts[0].to_lowercase();
        let ws: Vec<&str> = p0.split_whitespace().collect();
        if ws.len() < 2 || ws[0] != "in" {
            return none;
        }
        let space = ws[1].to_string();
        let mut cs: Vec<Vec<f64>> = Vec::new();
        let mut ps: Vec<f64> = Vec::new();
        let mut i = 1;
        while i < 3 {
            let mut t = parts[i].trim().to_string();
            let mut pct = nan();
            // (a percentage last, or first)
            let sp = last_space(&t);
            if t.ends_with('%') && sp >= 0 && is_signed_number(&t[sp as usize + 1..t.len() - 1]) {
                let pt = t[sp as usize..].to_string();
                pct = parse_float(&t[sp as usize + 1..]) / 100.0;
                let at = find_at(&t, &pt, 0) as usize;
                t = format!("{}{}", &t[0..at], &t[at + pt.len()..]).trim().to_string();
            } else {
                let fs = find_at(&t, " ", 0);
                if fs > 1 && t[0..fs as usize].ends_with('%') && is_signed_number(&t[0..fs as usize - 1]) {
                    pct = parse_float(&t) / 100.0;
                    t = t[fs as usize..].trim().to_string();
                }
            }
            let nc = self.normalizeColor(&t);
            if self.bad {
                return none;
            }
            let c = parse_rgba(&nc);
            if c.is_empty() {
                return none;
            }
            cs.push(c);
            ps.push(pct);
            i += 1;
        }
        let mut p1 = ps[0];
        let mut p2 = ps[1];
        if is_nan(p1) && is_nan(p2) {
            p1 = 0.5;
            p2 = 0.5;
        } else if is_nan(p1) {
            p1 = 1.0 - p2;
        } else if is_nan(p2) {
            p2 = 1.0 - p1;
        }
        let sum = p1 + p2;
        if sum <= 0.0 {
            return none;
        }
        let mult = if sum < 1.0 { sum } else { 1.0 };
        let w2 = p2 / sum;
        let polar = space == "oklch" || space == "lch";
        let plain = space == "srgb" || space == "hsl" || space == "hwb";
        if space == "srgb-linear" {
            self.fail("color-mix srgb-linear");
            return none;
        }
        let a = mix_to(&cs[0], plain, polar);
        let b = mix_to(&cs[1], plain, polar);
        let a1 = cs[0][3];
        let a2 = cs[1][3];
        let alpha = a1 * (1.0 - w2) + a2 * w2;
        let mut out: Vec<f64> = Vec::new();
        let mut k = 0;
        while k < 3 {
            if polar && k == 2 {
                let mut h1 = a[2];
                let mut h2 = b[2];
                if a[1] < 0.000001 {
                    h1 = h2;
                }
                if b[1] < 0.000001 {
                    h2 = h1;
                }
                let d = h2 - h1;
                if d > 180.0 {
                    h1 += 360.0;
                } else if d < -180.0 {
                    h2 += 360.0;
                }
                out.push(h1 * (1.0 - w2) + h2 * w2);
            } else if alpha != 0.0 {
                out.push((a[k] * a1 * (1.0 - w2) + b[k] * a2 * w2) / alpha);
            } else {
                out.push(0.0);
            }
            k += 1;
        }
        let rgb = if plain {
            out
        } else if polar {
            let h = out[2] * PI / 180.0;
            oklab_to_rgb(out[0], out[1] * h.cos(), out[1] * h.sin())
        } else {
            oklab_to_rgb(out[0], out[1], out[2])
        };
        rgb_string(rgb[0], rgb[1], rgb[2], alpha * mult)
    }

    /// oklab() and oklch(): body the text between the parentheses
    fn okColor(&mut self, body: &str, polar: bool) -> String {
        let sl: Vec<&str> = body.split('/').collect();
        let p: Vec<&str> = sl[0].trim().split(' ').collect();
        if p.len() < 3 {
            self.fail("colour");
            return String::new();
        }
        let l = channel(p[0], 1.0);
        let c1 = channel(p[1], 0.4);
        let mut c2 = if polar { parse_float(p[2]) } else { channel(p[2], 0.4) };
        if polar && is_nan(c2) {
            c2 = 0.0;
        }
        let a = if sl.len() > 1 { alpha_of(sl[1]) } else { 1.0 };
        // ("none" and the like: webapi.js's)
        if is_nan(l) || is_nan(c1) || is_nan(c2) || is_nan(a) || p[0] == "none" || p[1] == "none" || p[2] == "none" && !polar {
            self.fail("colour");
            return String::new();
        }
        let rgb = if polar {
            let h = c2 * PI / 180.0;
            oklab_to_rgb(l, c1 * h.cos(), c1 * h.sin())
        } else {
            oklab_to_rgb(l, c1, c2)
        };
        rgb_string(rgb[0], rgb[1], rgb[2], a)
    }

    /// webapi.js colorRGBA: [r, g, b, a], empty for none
    pub fn rgba(&mut self, v: &str) -> Vec<f64> {
        if v.is_empty() {
            return Vec::new();
        }
        let t = self.normalizeColor(v);
        parse_rgba(&t)
    }

    pub fn inheritedNames(&self) -> HashMap<String, bool> {
        let mut out: HashMap<String, bool> = HashMap::new();
        for &n in self.inhOrder.iter() {
            out.insert(self.names[n].clone(), true);
        }
        out
    }

    /// webapi.js normalizeColor
    pub fn normalizeColor(&mut self, v: &str) -> String {
        let s = collapse_spaces(v.trim()).replace("( ", "(").replace(" )", ")").replace(" ,", ",");
        let low = s.to_lowercase();
        if low == "transparent" {
            return "rgba(0, 0, 0, 0)".to_string();
        }
        if let Some(rgb) = self.named.get(&low) {
            let p: Vec<&str> = rgb.split(',').collect();
            if p.len() == 3 {
                return rgb_string(parse_float(p[0]), parse_float(p[1]), parse_float(p[2]), 1.0);
            }
        }
        if s.starts_with('#') {
            let h0 = &s[1..];
            let ok = h0.len() >= 3 && h0.len() <= 8 && all_hex(h0);
            if ok {
                let mut h = String::new();
                if h0.len() == 3 || h0.len() == 4 {
                    for ch in h0.chars() {
                        h.push(ch);
                        h.push(ch);
                    }
                } else {
                    h = h0.to_string();
                }
                if h.len() != 6 && h.len() != 8 {
                    return s;
                }
                let r = i64::from_str_radix(&h[0..2], 16).unwrap_or(0) as f64;
                let g = i64::from_str_radix(&h[2..4], 16).unwrap_or(0) as f64;
                let b = i64::from_str_radix(&h[4..6], 16).unwrap_or(0) as f64;
                let a = if h.len() == 8 { i64::from_str_radix(&h[6..8], 16).unwrap_or(0) as f64 / 255.0 } else { 1.0 };
                return rgb_string(r, g, b, a);
            }
        }
        if low.starts_with("rgb") || low.starts_with("hsl") {
            let open = s.find('(');
            if open.is_none() || !s.ends_with(')') {
                return s;
            }
            let o = open.unwrap();
            let fname = low[0..o].to_string();
            if fname != "rgb" && fname != "rgba" && fname != "hsl" && fname != "hsla" {
                return s;
            }
            let body = s[o + 1..s.len() - 1].trim().to_string();
            let mut parts: Vec<String> = Vec::new();
            let mut alpha = String::new();
            let mut hasAlpha = false;
            if body.contains(',') {
                let ps: Vec<&str> = body.split(',').collect();
                let mut i = 0;
                while i < ps.len() {
                    if i < 3 {
                        parts.push(ps[i].to_string());
                    } else if i == 3 {
                        alpha = ps[i].to_string();
                        hasAlpha = true;
                    }
                    i += 1;
                }
            } else {
                let sl: Vec<&str> = body.split('/').collect();
                for p in sl[0].trim().split_whitespace() {
                    parts.push(p.to_string());
                }
                if sl.len() > 1 {
                    alpha = sl[1].to_string();
                    hasAlpha = true;
                }
            }
            if parts.len() < 3 {
                return s;
            }
            let a = if hasAlpha { alpha_of(&alpha) } else { 1.0 };
            if fname.starts_with("rgb") {
                let r = channel(&parts[0], 255.0);
                let g = channel(&parts[1], 255.0);
                let b = channel(&parts[2], 255.0);
                if is_nan(r) || is_nan(g) || is_nan(b) || is_nan(a) {
                    self.fail("colour");
                    return s;
                }
                return rgb_string(r, g, b, a);
            }
            let hh = parse_float(&parts[0]);
            let s1 = channel(&parts[1], 1.0) / (if parts[1].trim().ends_with('%') { 1.0 } else { 100.0 });
            let l1 = channel(&parts[2], 1.0) / (if parts[2].trim().ends_with('%') { 1.0 } else { 100.0 });
            if is_nan(hh) || is_nan(s1) || is_nan(l1) || is_nan(a) {
                self.fail("colour");
                return s;
            }
            let rgb = hsl_to_rgb(hh, s1, l1);
            return rgb_string(rgb[0], rgb[1], rgb[2], a);
        }
        if s.ends_with(')') {
            if low.starts_with("color-mix(") {
                let m = self.colorMix(&s[10..s.len() - 1]);
                if !m.is_empty() {
                    return m;
                }
                return s;
            }
            if low.starts_with("oklab(") || low.starts_with("oklch(") {
                return self.okColor(&s[6..s.len() - 1], low.starts_with("oklch("));
            }
        }
        s
    }

    /// renderNode's shadowLayers: the outer layers the host draws, rings
    /// and one drop shadow (box-ring, box-drop)
    pub fn shadowLayers(&mut self, bs: &str, color: &str) -> (String, String) {
        // (bad may be left from a style given up: colorMix stops at it)
        self.bad = false;
        let layers = split_comma(bs);
        let mut rings: Vec<String> = Vec::new();
        let mut drop = String::new();
        for layer in layers.iter() {
            let toks = split_value(layer);
            let mut lens: Vec<f64> = Vec::new();
            let mut col = String::new();
            let mut inset = false;
            for t in toks.iter() {
                if t == "inset" {
                    inset = true;
                    continue;
                }
                let fc = flat_calc(t);
                if is_px_number(&fc) {
                    lens.push(parse_float(&fc));
                    continue;
                }
                col = t.clone();
            }
            if inset || lens.len() < 2 {
                continue;
            }
            let src = if col.is_empty() || col == "currentcolor" { if color.is_empty() { "rgb(0, 0, 0)".to_string() } else { color.to_string() } } else { col.clone() };
            let nc = self.normalizeColor(&src);
            let c = parse_rgba(&nc);
            if c.len() != 4 || !(c[3] > 0.0) {
                continue;
            }
            let rgba = format!("rgba({},{},{},{})", js_num(js_round(c[0])), js_num(js_round(c[1])), js_num(js_round(c[2])), js_num(js_round(c[3] * 1000.0) / 1000.0));
            let dx = lens[0];
            let dy = lens[1];
            let blur = if lens.len() > 2 { lens[2] } else { 0.0 };
            let spread = if lens.len() > 3 { lens[3] } else { 0.0 };
            if dx == 0.0 && dy == 0.0 && blur == 0.0 {
                if spread > 0.0 {
                    rings.push(format!("{} {}", fmt_px(spread), rgba));
                }
            } else if drop.is_empty() {
                drop = format!("{} {} {} {}", fmt_px(dx), fmt_px(dy), fmt_px(blur), rgba);
            }
        }
        (rings.join(", "), drop)
    }
}

// ---- values

/// webapi.js EASING
fn is_easing(t: &str) -> bool {
    t == "linear" || t == "ease" || t == "ease-in" || t == "ease-out" || t == "ease-in-out" || t == "step-start" || t == "step-end" || (t.ends_with(')') && (t.starts_with("cubic-bezier(") || t.starts_with("steps(") || t.starts_with("linear(")))
}
/// milliseconds as transitionLonghands writes them
fn fmt_sec(ms: f64) -> String {
    format!("{}s", js_num(js_round(ms / 1000.0 * 10000.0) / 10000.0))
}

/// webapi.js flatCalc: a calc() sum of percentages and px as one of each
pub fn flat_calc(v: &str) -> String {
    if !v.starts_with("calc(") || !v.ends_with(')') {
        return v.to_string();
    }
    let b = &v[5..v.len() - 1];
    if b.contains('(') || b.contains("calc") || b.contains("var") || b.contains('\n') {
        return v.to_string();
    }
    let bs: Vec<u8> = b.as_bytes().to_vec();
    let n = bs.len();
    let mut pc: f64 = 0.0;
    let mut px: f64 = 0.0;
    let mut i: usize = 0;
    let mut first = true;
    while i < n {
        while i < n && is_space(bs[i]) {
            i += 1;
        }
        let mut neg = false;
        if i < n && (bs[i] == 43 || bs[i] == 45) {
            neg = bs[i] == 45;
            i += 1;
        } else if !first {
            return v.to_string();
        }
        // (one term: a length, or a length and a number multiplied)
        let mut val: f64 = 1.0;
        let mut unit = 0;
        let mut k = 0;
        loop {
            while i < n && is_space(bs[i]) {
                i += 1;
            }
            let st = i;
            if i < n && bs[i] == 45 {
                i += 1;
            }
            let d0 = i;
            while i < n && ((bs[i] >= 48 && bs[i] <= 57) || bs[i] == 46) {
                i += 1;
            }
            if i == d0 {
                return v.to_string();
            }
            val *= parse_float(&b[st..i]);
            let mut u = 0;
            if i < n && bs[i] == 37 {
                u = 1;
                i += 1;
            } else if i + 1 < n && bs[i] == 112 && bs[i + 1] == 120 {
                u = 2;
                i += 2;
            }
            if u != 0 && unit != 0 {
                return v.to_string();
            }
            if u != 0 {
                unit = u;
            }
            k += 1;
            while i < n && is_space(bs[i]) {
                i += 1;
            }
            if i < n && bs[i] == 42 {
                if k == 2 {
                    return v.to_string();
                }
                i += 1;
                continue;
            }
            break;
        }
        if unit == 0 {
            return v.to_string();
        }
        if neg {
            val = -val;
        }
        if unit == 1 {
            pc += val;
        } else {
            px += val;
        }
        first = false;
    }
    if first {
        return v.to_string();
    }
    let rp = js_round(pc * 10000.0) / 10000.0;
    if px == 0.0 {
        return format!("{}%", js_num(rp));
    }
    if pc == 0.0 {
        return format!("{}px", js_num(js_round(px * 10000.0) / 10000.0));
    }
    let ax = if px < 0.0 { -px } else { px };
    format!("calc({}% {} {}px)", js_num(rp), if px < 0.0 { "-" } else { "+" }, js_num(js_round(ax * 10000.0) / 10000.0))
}

const PI: f64 = 3.141592653589793;

fn is_space(b: u8) -> bool {
    b == 32 || (b >= 9 && b <= 13)
}

/// v (lower case) starts with calc(), min(), max() or clamp()
fn is_calc(low: &str) -> bool {
    low.starts_with("calc(") || low.starts_with("min(") || low.starts_with("max(") || low.starts_with("clamp(")
}

/// the end of [+-]?(\d+\.?\d*|\.\d+) at i (i: no number there)
fn number_end(bs: &Vec<u8>, i: usize) -> usize {
    let n = bs.len();
    let mut j = i;
    if j < n && (bs[j] == 43 || bs[j] == 45) {
        j += 1;
    }
    let d0 = j;
    while j < n && bs[j] >= 48 && bs[j] <= 57 {
        j += 1;
    }
    let whole = j > d0;
    if j < n && bs[j] == 46 {
        let f0 = j + 1;
        let mut f = f0;
        while f < n && bs[f] >= 48 && bs[f] <= 57 {
            f += 1;
        }
        if f > f0 || whole {
            j = f;
        }
    }
    if j == d0 || (!whole && j == d0 + 1) {
        return i;
    }
    j
}

/// -?[\d.]+
fn is_signed_number(t: &str) -> bool {
    let u = if t.starts_with('-') { &t[1..] } else { t };
    !u.is_empty() && all_num(u)
}

/// the last space of t (-1 none)
fn last_space(t: &str) -> i64 {
    let bs = t.as_bytes();
    let mut i = bs.len();
    while i > 0 {
        i -= 1;
        if bs[i] == 32 {
            return i as i64;
        }
    }
    -1
}

fn srgb_lin(x0: f64) -> f64 {
    let x = x0 / 255.0;
    if x <= 0.04045 {
        return x / 12.92;
    }
    ((x + 0.055) / 1.055).powf(2.4)
}
fn srgb_gam(x: f64) -> f64 {
    if x <= 0.0031308 {
        return 12.92 * x;
    }
    1.055 * x.powf(1.0 / 2.4) - 0.055
}

/// webapi.js rgbToOklab
fn rgb_to_oklab(r0: f64, g0: f64, b0: f64) -> Vec<f64> {
    let r = srgb_lin(r0);
    let g = srgb_lin(g0);
    let b = srgb_lin(b0);
    let third: f64 = 1.0 / 3.0;
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).powf(third);
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).powf(third);
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).powf(third);
    vec![0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s, 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s]
}

/// webapi.js oklabToRgb
fn oklab_to_rgb(l0: f64, a: f64, b: f64) -> Vec<f64> {
    let l1 = l0 + 0.3963377774 * a + 0.2158037573 * b;
    let m1 = l0 - 0.1055613458 * a - 0.0638541728 * b;
    let s1 = l0 - 0.0894841775 * a - 1.2914855480 * b;
    let l = l1 * l1 * l1;
    let m = m1 * m1 * m1;
    let s = s1 * s1 * s1;
    let r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
    let g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
    let bb = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s;
    vec![srgb_gam(r) * 255.0, srgb_gam(g) * 255.0, srgb_gam(bb) * 255.0]
}

/// a colour [r, g, b, a] in color-mix()'s space: sRGB, oklch or oklab
fn mix_to(c: &Vec<f64>, plain: bool, polar: bool) -> Vec<f64> {
    if plain {
        return vec![c[0], c[1], c[2]];
    }
    let o = rgb_to_oklab(c[0], c[1], c[2]);
    if !polar {
        return o;
    }
    let ch = (o[1] * o[1] + o[2] * o[2]).sqrt();
    let h = o[2].atan2(o[1]) * 180.0 / PI;
    vec![o[0], ch, h]
}

/// webapi.js physicalOf in horizontal writing ("" not a logical longhand)
fn phys_name(n: &str, rtl: bool) -> String {
    if n.ends_with("-size") {
        let b = &n[0..n.len() - 5];
        for m in ["", "min-", "max-"].iter() {
            if b == format!("{}inline", m) {
                return format!("{}width", m);
            }
            if b == format!("{}block", m) {
                return format!("{}height", m);
            }
        }
        return String::new();
    }
    for base in ["margin", "padding", "inset", "border"].iter() {
        for axis in ["inline", "block"].iter() {
            for end in ["start", "end"].iter() {
                let h = format!("{}-{}-{}", base, axis, end);
                if !n.starts_with(&h) {
                    continue;
                }
                let part = n[h.len()..].to_string();
                if !(part.is_empty() || part == "-width" || part == "-style" || part == "-color") {
                    continue;
                }
                let st = *end == "start";
                let side = if *axis == "block" { if st { "top" } else { "bottom" } } else if st != rtl { "left" } else { "right" };
                if *base == "inset" {
                    return side.to_string();
                }
                return format!("{}-{}{}", base, side, part);
            }
        }
    }
    String::new()
}

/// padding-inline, border-block-color and the like
fn is_logical_shorthand(n: &str) -> bool {
    n.contains("-inline") || n.contains("-block")
}

fn is_border_style(t: &str) -> bool {
    t == "none" || t == "hidden" || t == "dotted" || t == "dashed" || t == "solid" || t == "double" || t == "groove" || t == "ridge" || t == "inset" || t == "outset"
}

/// webapi.js isLength
fn is_length(t: &str) -> bool {
    if t == "thin" || t == "medium" || t == "thick" || is_calc(t) {
        return true;
    }
    let bs: Vec<u8> = t.as_bytes().to_vec();
    let mut i: usize = 0;
    if i < bs.len() && (bs[i] == 43 || bs[i] == 45) {
        i += 1;
    }
    let d0 = i;
    while i < bs.len() && ((bs[i] >= 48 && bs[i] <= 57) || bs[i] == 46) {
        i += 1;
    }
    if i == d0 {
        return false;
    }
    let u = t[i..].to_lowercase();
    u.is_empty() || " px em rem % vh vw vmin vmax pt pc in cm mm q ch ex ".contains(&format!(" {} ", u))
}

/// /^[\d.]+[a-z%]*$/i; of a position, /^-?[\d.]+([a-z]+|%)?$/i
fn bg_measure(t: &str, pos: bool) -> bool {
    let bs: Vec<u8> = t.as_bytes().to_vec();
    let mut i: usize = 0;
    if pos && i < bs.len() && bs[i] == 45 {
        i += 1;
    }
    let d0 = i;
    while i < bs.len() && ((bs[i] >= 48 && bs[i] <= 57) || bs[i] == 46) {
        i += 1;
    }
    if i == d0 {
        return false;
    }
    if pos && i + 1 == bs.len() && bs[i] == 37 {
        return true;
    }
    while i < bs.len() {
        let c = bs[i];
        if !((c >= 97 && c <= 122) || (c >= 65 && c <= 90) || (!pos && c == 37)) {
            return false;
        }
        i += 1;
    }
    true
}

/// webapi.js expandShorthand of a shorthand whose var() is substituted:
/// its longhands in names, vals; false for one left to webapi.js
fn expand_shorthand(n: &str, v: &str, names: &mut Vec<String>, vals: &mut Vec<String>) -> bool {
    let p = split_value(v);
    if p.is_empty() {
        // (nothing substituted: no part has a value)
        return n != "flex" && !n.starts_with("border") || n == "border-radius" || n.ends_with("-width") || n.ends_with("-style") || n.ends_with("-color");
    }
    let sides = ["top", "right", "bottom", "left"];
    if n == "margin" || n == "padding" || n == "inset" || n == "border-width" || n == "border-style" || n == "border-color" || n == "border-radius" {
        // (an ellipse's first radii only, as webapi.js has it)
        if n == "border-radius" && v.contains('/') {
            let h = v.split('/').next().unwrap().to_string();
            if h.contains('/') {
                return false;
            }
            return expand_shorthand(n, &h, names, vals);
        }
        if p.len() > 4 {
            return false;
        }
        let corners = ["top-left", "top-right", "bottom-right", "bottom-left"];
        let mut i = 0;
        while i < 4 {
            let nm = if n == "inset" {
                sides[i].to_string()
            } else if n == "border-radius" {
                format!("border-{}-radius", corners[i])
            } else if n == "margin" || n == "padding" {
                format!("{}-{}", n, sides[i])
            } else {
                format!("border-{}-{}", sides[i], &n[7..])
            };
            let k = if i < p.len() { i } else if i == 3 && p.len() > 1 { 1 } else { 0 };
            names.push(nm);
            vals.push(p[k].clone());
            i += 1;
        }
        return true;
    }
    if n == "gap" || n == "grid-gap" || n == "overflow" || n == "place-items" || n == "place-content" || n == "place-self" {
        let two = if n == "overflow" {
            ["overflow-x", "overflow-y"]
        } else if n == "place-items" {
            ["align-items", "justify-items"]
        } else if n == "place-content" {
            ["align-content", "justify-content"]
        } else if n == "place-self" {
            ["align-self", "justify-self"]
        } else {
            ["row-gap", "column-gap"]
        };
        names.push(two[0].to_string());
        vals.push(p[0].clone());
        names.push(two[1].to_string());
        vals.push(if p.len() > 1 { p[1].clone() } else { p[0].clone() });
        return true;
    }
    let low = v.trim().to_lowercase();
    let wide = low == "inherit" || low == "initial" || low == "unset" || low == "revert" || low == "revert-layer";
    let logicalSide = is_logical_shorthand(n) && (n.ends_with("-start") || n.ends_with("-end"));
    if n == "border" || n == "outline" || n == "border-top" || n == "border-right" || n == "border-bottom" || n == "border-left" || logicalSide {
        let mut w = "medium".to_string();
        let mut st = "none".to_string();
        let mut c = "currentcolor".to_string();
        if wide {
            w = low.clone();
            st = low.clone();
            c = low.clone();
        } else {
            for t in p.iter() {
                if is_border_style(t) || (n == "outline" && t == "auto") {
                    st = t.clone();
                } else if is_length(t) {
                    w = t.clone();
                } else {
                    c = t.clone();
                }
            }
            if low == "none" || low == "0" {
                st = "none".to_string();
                w = if low == "0" { "0".to_string() } else { "medium".to_string() };
            }
        }
        let mut bases: Vec<String> = Vec::new();
        if n == "border" {
            for s in sides.iter() {
                bases.push(format!("border-{}", s));
            }
        } else {
            bases.push(n.to_string());
        }
        for b in bases.iter() {
            names.push(format!("{}-width", b));
            vals.push(w.clone());
            names.push(format!("{}-style", b));
            vals.push(st.clone());
            names.push(format!("{}-color", b));
            vals.push(c.clone());
        }
        return true;
    }
    if is_logical_shorthand(n) {
        // (padding-inline, border-block-color: two ends)
        let mut base = n.to_string();
        let mut part = String::new();
        for x in ["-width", "-style", "-color"].iter() {
            if n.ends_with(x) {
                base = n[0..n.len() - 6].to_string();
                part = x.to_string();
            }
        }
        if base.starts_with("border") && part.is_empty() {
            return false;
        }
        names.push(format!("{}-start{}", base, part));
        vals.push(p[0].clone());
        names.push(format!("{}-end{}", base, part));
        vals.push(if p.len() > 1 { p[1].clone() } else { p[0].clone() });
        return true;
    }
    if n == "flex" && !wide {
        let mut g = "1".to_string();
        let mut s = "1".to_string();
        let mut b = "0%".to_string();
        if low == "none" {
            g = "0".to_string();
            s = "0".to_string();
            b = "auto".to_string();
        } else if low == "auto" {
            b = "auto".to_string();
        } else {
            let mut k = 0;
            for t in p.iter() {
                if all_num(t) {
                    if k == 0 {
                        g = t.clone();
                    } else if k == 1 {
                        s = t.clone();
                    } else {
                        return false;
                    }
                    k += 1;
                } else {
                    b = t.clone();
                }
            }
        }
        names.push("flex-grow".to_string());
        vals.push(g);
        names.push("flex-shrink".to_string());
        vals.push(s);
        names.push("flex-basis".to_string());
        vals.push(b);
        return true;
    }
    false
}

/// where what is in v from byte at (-1 none)
pub fn find_at(v: &str, what: &str, at: usize) -> i64 {
    let bs = v.as_bytes();
    let ws = what.as_bytes();
    if ws.len() > bs.len() {
        return -1;
    }
    let mut i = at;
    while i + ws.len() <= bs.len() {
        let mut j = 0;
        while j < ws.len() && bs[i + j] == ws[j] {
            j += 1;
        }
        if j == ws.len() {
            return i as i64;
        }
        i += 1;
    }
    -1
}

/// webapi.js findClose for ( ): the ) that closes the ( at or after i,
/// quotes and escapes skipped (-1 none)
pub fn find_close(bs: &Vec<u8>, i: usize) -> i64 {
    let mut depth: i64 = 0;
    let mut q: u8 = 0;
    let mut k = i;
    while k < bs.len() {
        let ch = bs[k];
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
        if ch == 40 {
            depth += 1;
        } else if ch == 41 {
            depth -= 1;
            if depth == 0 {
                return k as i64;
            }
        }
        k += 1;
    }
    -1
}

fn contains_name(l: &Vec<usize>, n: usize) -> bool {
    for &x in l.iter() {
        if x == n {
            return true;
        }
    }
    false
}

fn is_word(b: u8) -> bool {
    (b >= 48 && b <= 57) || (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || b == 95
}

/// /^\+?[\d.]+$/
fn is_plain_number(v: &str) -> bool {
    let bs = v.as_bytes();
    let mut i = 0;
    if i < bs.len() && bs[i] == 43 {
        i += 1;
    }
    if i >= bs.len() {
        return false;
    }
    while i < bs.len() {
        if !((bs[i] >= 48 && bs[i] <= 57) || bs[i] == 46) {
            return false;
        }
        i += 1;
    }
    true
}

/// /^-?[\d.]+(px)?$/
fn is_px_number(v: &str) -> bool {
    let mut t = v;
    if t.ends_with("px") {
        t = &t[0..t.len() - 2];
    }
    if t.starts_with('-') {
        t = &t[1..];
    }
    if t.is_empty() {
        return false;
    }
    all_num(t)
}

fn is_size_keyword(fs: &str) -> bool {
    let k = fs;
    k == "xx-small" || k == "x-small" || k == "small" || k == "medium" || k == "large" || k == "x-large" || k == "xx-large" || k == "xxx-large" || k == "smaller" || k == "larger" || k == "initial"
}

/// webapi.js valueKind
pub fn value_kind(name: &str) -> i64 {
    let mut k = 0;
    if name.ends_with("-width") && (name.starts_with("border-") || name.starts_with("outline-")) {
        k |= 1;
    }
    let lp = [
        "width", "height", "min-width", "min-height", "max-width", "max-height", "top", "right", "bottom", "left", "margin-top", "margin-right", "margin-bottom", "margin-left", "padding-top", "padding-right", "padding-bottom", "padding-left", "border-top-width", "border-right-width", "border-bottom-width", "border-left-width", "border-top-left-radius", "border-top-right-radius", "border-bottom-left-radius", "border-bottom-right-radius", "row-gap", "column-gap", "flex-basis", "letter-spacing", "word-spacing", "text-indent", "outline-width", "outline-offset", "line-height", "gap",
    ];
    for p in lp.iter() {
        if *p == name {
            k |= 2;
        }
    }
    if name == "color" || name.ends_with("-color") || name == "fill" || name == "stroke" {
        k |= 4;
    }
    k
}

/// JS parseFloat: the number at the start of s (NaN for none)
pub fn parse_float(s0: &str) -> f64 {
    let s = trim_start(s0);
    let bs = s.as_bytes();
    let mut i = 0;
    if i < bs.len() && (bs[i] == 43 || bs[i] == 45) {
        i += 1;
    }
    if s[i..].starts_with("Infinity") {
        return if s.starts_with('-') { -inf() } else { inf() };
    }
    let ds = i;
    while i < bs.len() && bs[i] >= 48 && bs[i] <= 57 {
        i += 1;
    }
    let mut digits = i > ds;
    if i < bs.len() && bs[i] == 46 {
        i += 1;
        let fs = i;
        while i < bs.len() && bs[i] >= 48 && bs[i] <= 57 {
            i += 1;
        }
        if i > fs {
            digits = true;
        }
    }
    if !digits {
        return nan();
    }
    let mut end = i;
    if i < bs.len() && (bs[i] == 101 || bs[i] == 69) {
        let mut j = i + 1;
        if j < bs.len() && (bs[j] == 43 || bs[j] == 45) {
            j += 1;
        }
        let es = j;
        while j < bs.len() && bs[j] >= 48 && bs[j] <= 57 {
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
        nan()
    }
}

/// s without the white space at its start (JS trimStart's ASCII part)
fn trim_start(s: &str) -> String {
    let bs = s.as_bytes();
    let mut i = 0;
    while i < bs.len() && (bs[i] == 32 || bs[i] == 9 || bs[i] == 10 || bs[i] == 12 || bs[i] == 13) {
        i += 1;
    }
    s[i..].to_string()
}

/// NaN and infinity, and their tests, made of plain arithmetic (the
/// targets Ranger writes have no f64::NAN or is_nan)
pub fn nan() -> f64 {
    let z: f64 = 0.0;
    z / z
}

pub fn is_nan(x: f64) -> bool {
    x != x
}

pub fn inf() -> f64 {
    let z: f64 = 0.0;
    1.0 / z
}

pub fn is_inf(x: f64) -> bool {
    x == inf() || x == -inf()
}

/// JS parseInt(s, 10)
pub fn parse_int(s0: &str) -> f64 {
    let s = trim_start(s0);
    let bs = s.as_bytes();
    let mut i = 0;
    let neg = i < bs.len() && bs[i] == 45;
    if i < bs.len() && (bs[i] == 43 || bs[i] == 45) {
        i += 1;
    }
    let ds = i;
    let mut n: f64 = 0.0;
    while i < bs.len() && bs[i] >= 48 && bs[i] <= 57 {
        n = n * 10.0 + (bs[i] - 48) as f64;
        i += 1;
    }
    if i == ds {
        return nan();
    }
    if neg {
        -n
    } else {
        n
    }
}

/// JS Math.round
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// JS String(number)
pub fn js_num(x: f64) -> String {
    if is_nan(x) {
        return "NaN".to_string();
    }
    if is_inf(x) {
        return if x > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() };
    }
    if x == 0.0 {
        return "0".to_string();
    }
    let a = x.abs();
    if a >= 1e21 || a < 1e-6 {
        // (exponent form: d[.ddd]e+n)
        let s = format!("{:e}", x);
        let parts: Vec<&str> = s.split('e').collect();
        let exp = parts[1];
        let e2 = if exp.starts_with('-') { exp.to_string() } else { format!("+{}", exp) };
        return format!("{}e{}", parts[0], e2);
    }
    format!("{}", x)
}

/// webapi.js fmtPx
/// translate's value as a transform function
fn translate_fn(tr: &str) -> String {
    let t = split_value(tr);
    if t.is_empty() {
        return String::new();
    }
    if t.len() > 2 {
        return format!("translate3d({}, {}, {})", t[0], t[1], t[2]);
    }
    let y = if t.len() > 1 { t[1].clone() } else { "0px".to_string() };
    format!("translate({}, {})", t[0], y)
}

/// each percentage in a of side, in px
fn pct_px(a: &str, side: f64) -> String {
    let bs: Vec<u8> = a.as_bytes().to_vec();
    let mut out = String::new();
    let mut last: usize = 0;
    let mut i: usize = 0;
    while i < bs.len() {
        let c = bs[i];
        let dg = (c >= 48 && c <= 57) || c == 46;
        if !dg && !(c == 45 && i + 1 < bs.len() && ((bs[i + 1] >= 48 && bs[i + 1] <= 57) || bs[i + 1] == 46)) {
            i += 1;
            continue;
        }
        let e = number_end(&bs, i);
        if e <= i {
            i += 1;
            continue;
        }
        if e < bs.len() && bs[e] == 37 {
            out.push_str(&a[last..i]);
            out.push_str(&fmt_px(parse_float(&a[i..e]) / 100.0 * side));
            last = e + 1;
            i = e + 1;
        } else {
            i = e;
        }
    }
    out.push_str(&a[last..]);
    out
}

pub fn fmt_px(n: f64) -> String {
    format!("{}px", js_num(js_round(n * 1000.0) / 1000.0))
}

fn clamp255(n: f64) -> f64 {
    let r = js_round(n);
    if r < 0.0 {
        0.0
    } else if r > 255.0 {
        255.0
    } else {
        r
    }
}

fn rgb_string(r: f64, g: f64, b: f64, a: f64) -> String {
    if a >= 1.0 {
        return format!("rgb({}, {}, {})", js_num(clamp255(r)), js_num(clamp255(g)), js_num(clamp255(b)));
    }
    let am = if a < 0.0 { 0.0 } else { a };
    format!("rgba({}, {}, {}, {})", js_num(clamp255(r)), js_num(clamp255(g)), js_num(clamp255(b)), js_num(js_round(am * 1000.0) / 1000.0))
}

fn channel(t0: &str, scale: f64) -> f64 {
    let t = t0.trim();
    if t == "none" {
        return 0.0;
    }
    if t.ends_with('%') {
        return parse_float(t) / 100.0 * scale;
    }
    parse_float(t)
}

fn alpha_of(t0: &str) -> f64 {
    let t = t0.trim();
    if t == "none" {
        return 0.0;
    }
    if t.ends_with('%') {
        return parse_float(t) / 100.0;
    }
    parse_float(t)
}

fn hue(p: f64, q: f64, t0: f64) -> f64 {
    let mut t = t0;
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        return p + (q - p) * 6.0 * t;
    }
    if t < 1.0 / 2.0 {
        return q;
    }
    if t < 2.0 / 3.0 {
        return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
    }
    p
}

fn hsl_to_rgb(h0: f64, s0: f64, l0: f64) -> Vec<f64> {
    let h = ((h0 % 360.0) + 360.0) % 360.0 / 360.0;
    let s = if s0 < 0.0 { 0.0 } else if s0 > 1.0 { 1.0 } else { s0 };
    let l = if l0 < 0.0 { 0.0 } else if l0 > 1.0 { 1.0 } else { l0 };
    if s == 0.0 {
        let g = l * 255.0;
        return vec![g, g, g];
    }
    let q2 = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p2 = 2.0 * l - q2;
    vec![hue(p2, q2, h + 1.0 / 3.0) * 255.0, hue(p2, q2, h) * 255.0, hue(p2, q2, h - 1.0 / 3.0) * 255.0]
}

/// webapi.js parseRGBA of a normalised colour: [r, g, b, a] or empty
fn parse_rgba(s: &str) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    let o = s.find('(');
    if o.is_none() || !s.ends_with(')') || !(s.starts_with("rgb(") || s.starts_with("rgba(")) {
        return out;
    }
    let body = &s[o.unwrap() + 1..s.len() - 1];
    for p in body.split(',') {
        let t = p.trim();
        if t.is_empty() || !all_num(t) {
            return Vec::new();
        }
        out.push(parse_float(t));
    }
    if out.len() == 3 {
        out.push(1.0);
    }
    if out.len() != 4 {
        return Vec::new();
    }
    out
}

fn collapse_spaces(v: &str) -> String {
    let mut out = String::new();
    let mut sp = false;
    for ch in v.chars() {
        if ch == ' ' || ch == '\t' || ch == '\n' || ch == '\r' || ch == '\u{c}' {
            sp = true;
            continue;
        }
        if sp {
            out.push(' ');
            sp = false;
        }
        out.push(ch);
    }
    out
}

/// s with every `what` (any ASCII case) as `with`
fn replace_ci(s: &str, what: &str, with: &str) -> String {
    let low = s.to_lowercase();
    if low.len() != s.len() {
        return s.replace(what, with);
    }
    let mut out = String::new();
    let mut i = 0;
    while i < s.len() {
        if low[i..].starts_with(what) {
            out.push_str(with);
            i += what.len();
        } else {
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// webapi.js splitValue: at white space outside parentheses
pub fn split_value(v: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut depth = 0;
    let mut cur = String::new();
    for ch in v.chars() {
        if ch == '(' {
            depth += 1;
        }
        if ch == ')' {
            depth -= 1;
        }
        if depth == 0 && (ch == ' ' || ch == '\t' || ch == '\n' || ch == '\r' || ch == '\u{c}') {
            if !cur.is_empty() {
                out.push(cur);
            }
            cur = String::new();
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// webapi.js splitComma: at commas outside parentheses, each trimmed
pub fn split_comma(v: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut depth = 0;
    let mut cur = String::new();
    for ch in v.chars() {
        if ch == '(' {
            depth += 1;
        }
        if ch == ')' {
            depth -= 1;
        }
        if depth == 0 && ch == ',' {
            out.push(cur.trim().to_string());
            cur = String::new();
        } else {
            cur.push(ch);
        }
    }
    out.push(cur.trim().to_string());
    out
}

fn all_hex(s: &str) -> bool {
    let bs = s.as_bytes();
    let mut i = 0;
    while i < bs.len() {
        let b = bs[i];
        if !((b >= 48 && b <= 57) || (b >= 97 && b <= 102) || (b >= 65 && b <= 70)) {
            return false;
        }
        i += 1;
    }
    true
}

/// only digits and dots
fn all_num(s: &str) -> bool {
    let bs = s.as_bytes();
    let mut i = 0;
    while i < bs.len() {
        let b = bs[i];
        if !((b >= 48 && b <= 57) || b == 46) {
            return false;
        }
        i += 1;
    }
    true
}

/// whether `p` in a transition list is the property n (webapi.js
/// shorthandParts: a shorthand's longhands)
fn transition_names(p: &str, n: &str) -> bool {
    if p == n {
        return true;
    }
    let side = n == "top" || n == "right" || n == "bottom" || n == "left";
    if p == "margin" || p == "padding" || p == "flex" || p == "overflow" || p == "outline" || p == "grid" || p == "grid-template" || p == "border" || p == "list-style" || p == "border-top" || p == "border-right" || p == "border-bottom" || p == "border-left" {
        return n.len() > p.len() && n.starts_with(p) && n.as_bytes()[p.len()] == 45;
    }
    if p == "inset" {
        return side;
    }
    if p == "border-width" {
        return n.starts_with("border-") && n.ends_with("-width");
    }
    if p == "border-style" {
        return n.starts_with("border-") && n.ends_with("-style");
    }
    if p == "border-color" {
        return n.starts_with("border-") && n.ends_with("-color");
    }
    if p == "border-radius" {
        return n.starts_with("border-") && n.ends_with("-radius");
    }
    if p == "font" {
        return n.starts_with("font-") || n == "line-height";
    }
    if p == "gap" || p == "grid-gap" {
        return n == "row-gap" || n == "column-gap";
    }
    if p == "grid-row-gap" {
        return n == "row-gap";
    }
    if p == "grid-column-gap" {
        return n == "column-gap";
    }
    if p == "flex-flow" || p == "place-items" || p == "place-content" || p == "place-self" {
        return n.starts_with("flex-") || n.starts_with("align-") || n.starts_with("justify-");
    }
    false
}

/// a property whose values change at once (keywords only, and the
/// transition's own)
fn at_once(n: &str) -> bool {
    n == "display" || n == "position" || n == "transition" || n.starts_with("transition-") || n == "cursor" || n == "pointer-events" || n == "user-select" || n == "overflow-x" || n == "overflow-y" || n == "white-space" || n == "float" || n == "clear" || n == "box-sizing" || n == "text-align" || n == "flex-direction" || n == "flex-wrap" || n == "align-items" || n == "align-self" || n == "align-content" || n == "justify-content" || n == "justify-items" || n == "justify-self" || n == "text-transform" || n == "font-style" || n == "list-style-type" || n == "list-style-position"
}
