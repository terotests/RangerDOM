// SPDX-License-Identifier: MIT
//! DomStyle -- the page's elements as selectors see them, and which of the
//! page's rules match one, for webapi.js's cascade (cascade1).
//!
//! webapi.js describes the elements whose style it asks for (and their
//! ancestors), again when that changed, with the rules of the page's
//! sheets; records joined by U+0000, fields by U+0001:
//!
//!   P                      answered "rsx1": a host that has DomStyle
//!   R  xhtml session doc   start again: no elements, no rules (xhtml "1":
//!                          attribute values match case-sensitively); the
//!                          questions that follow carry `session`
//!   +  - = r x h v       the page's tree and its changes (dom_nodes.rs)
//!   S  n json              a selector as webapi.js parsed it, by its
//!                          number n (kept until R)
//!   s  n sels flags ua decls idx pidx
//!                          one sheet's rules, by its number n (512 kept):
//!                          each rule's selector and flags, in the sheet's
//!                          order; their declarations (RX only, declsOf's
//!                          form with a fourth field, rules joined by
//!                          U+0004); key U+0002 rule,rule… joined by U+0003,
//!                          for a pseudo-element after its name and U+0002
//!   l  n s,s,…             rule set n, the rules of those sheets one after
//!                          the other, in use from now; 64 are kept
//!   U  n                   rule set n again (one let go of: the next Q is
//!                          answered "!")
//!   t  n key ua bits decls exp
//!                          as s, of a sheet kept here whole (css_keep.rs)
//!                          by its key: bits says 1 or 0 for each of its
//!                          media queries, exp the declarations webapi.js
//!                          expands, decls 1 with declarations (RX)
//!   F  i,f,i,f…            flags changed (a media query answered anew)
//!   D  i key bits          the same for the kept sheet key, whose rules
//!                          are in the set in use from i on
//!   Q  id pe session       which rules match element id (or its ::pe);
//!                          "!" when `session` is not R's (a new host)
//!   T                      what it did: {"queries", "elements", "rules",
//!                          "sets"}
//!
//! A request with Q gets "h,h,…|c,c,…": the rules (by their place in the set)
//! that match, and the ones it leaves to webapi.js (state the page holds,
//! as :hover or :checked, :has(), a sibling combinator), which it then
//! matches itself. "?" when it was not told of the element.
//!
//! The rules come as webapi.js parsed them (parseComplex), so both match
//! the same selectors; the index (key to rules) is webapi.js's too.

use crate::box_kids::{anon_tables, blank_text, collapse_table, copy_node, copy_obj, disp_of, group_order, needs_split, st_text, BoxKids, TableMemo};
use crate::box_text::{border_picture, box_node, color_over, content_pieces, counts, fills_box, first_part, has_small, has_word, mask_background, mask_known, no_text, pre_line, quote_mark, small_caps, st_del, transformed, Counters, Piece};
use crate::css_keep::{expand_kind, expand_sides, KeptSheet};
use crate::css_parse::{json_str, parse_selector_list, Complex, CssParse, SelItem};
use crate::css_valid::CssValid;
use crate::dom_nodes::{NodeTable, TreeNode};
use crate::dom_tree::{flat_calc, is_nan, js_num, nan, parse_float, parse_int, split_comma, split_value, Cs, Ctx, DomTree};
use crate::html_parse::HtmlParse;
use crate::svg_text::{attr_in, base_shift, char_widths, end_points, first_len, marker_group, mat_mul, mat_of, svg_length, svg_view_matrix, text_width, url_id, current_color, escape_attr, escape_text, is_number, js_num2, only_px, put_own, px_hint, svg_axis, svg_hint, svg_own_ratio, svg_paint, svg_painted, svg_used_size, svg_view_group, view_box};
use ranger::cell::RefCell;
use rangerdom_json::{JsonNodes, JsonParser, JsonValue};
use std::collections::HashMap;
use std::rc::Rc;

/// what changed at a place of the tree (TreeNode.chg): what is drawn of it,
/// its children, what selectors see of it, a text in it
const C_OWN: i64 = 1;
const C_KIDS: i64 = 2;
const C_SEL: i64 = 4;
const C_TEXT: i64 = 8;

// item kinds of a compound
const K_TAG: i64 = 1;
const K_ID: i64 = 2;
const K_CLASS: i64 = 3;
const K_ATTR: i64 = 4;
const K_PSEUDO: i64 = 5;
const K_PSEUDOEL: i64 = 6;

// pseudo-classes DomStyle answers
const P_NOT: i64 = 1;
const P_IS: i64 = 2;
const P_ROOT: i64 = 3;
const P_FIRST: i64 = 4;
const P_LAST: i64 = 5;
const P_ONLY: i64 = 6;
const P_FIRST_T: i64 = 7;
const P_LAST_T: i64 = 8;
const P_ONLY_T: i64 = 9;
const P_NTH: i64 = 10;
const P_NTH_LAST: i64 = 11;
const P_NTH_T: i64 = 12;
const P_NTH_LAST_T: i64 = 13;
const P_LINK: i64 = 14;
const P_FALSE: i64 = 15;
const P_TRUE: i64 = 16;
const P_REQUIRED: i64 = 17;
const P_OPTIONAL: i64 = 18;
const P_OPEN: i64 = 19;
const P_DIR: i64 = 20;
// the states webapi.js tells (W)
const P_FOCUS: i64 = 21;
const P_FOCUS_VISIBLE: i64 = 22;
const P_FOCUS_WITHIN: i64 = 23;
const P_HOVER: i64 = 24;
const P_ACTIVE: i64 = 25;
// one webapi.js answers itself
const P_JS: i64 = 99;
// :host and :host-context: in the page's own tree (RX renders no page with
// shadow roots) none; a question (Q) leaves them to webapi.js
const P_HOST: i64 = 26;
// :has(): RX matches it over the elements it was told with their children;
// a question leaves it to webapi.js
const P_HAS: i64 = 27;
const P_LANG: i64 = 28;
const P_DISABLED: i64 = 29;
const P_ENABLED: i64 = 30;

/// elements kept before DomStyle lets go of them all
const MAX_ELEMENTS: usize = 200000;
/// selectors of sheets read here kept (keepSheet)
const MAX_KEPT: usize = 400000;

pub struct Item {
    pub kind: i64,
    /// tag (lower case), id, class, attribute value, a pseudo-class's arg
    pub v: String,
    /// the tag as written
    pub raw: String,
    /// an attribute's name (lower case)
    pub n: String,
    pub op: String,
    pub hasV: bool,
    /// [i]: in any case
    pub ci: bool,
    /// an attribute HTML matches in any ASCII case
    pub hci: bool,
    pub pc: i64,
    pub a: i64,
    pub b: i64,
    pub list: Vec<Sel>,
}

pub struct Part {
    pub items: Vec<Item>,
    /// how this compound relates to the next one (its left): ' ', '>',
    /// '+', '~'; "" for the last
    pub comb: String,
    /// the bits of its own names (type, id, classes), as in an element's
    /// bits: most elements are told apart by them without the strings
    pub own: Vec<i64>,
}

pub struct Sel {
    pub parts: Vec<Part>,
    /// webapi.js matches it (a pseudo-class not answered here)
    pub js: bool,
    /// the ancestor filter's bits of the names its ancestors must have
    /// (webapi.js needOf)
    pub need: Vec<i64>,
    /// it reads a state (:hover, :focus...): matched here for the render
    /// nodes (RX), left to webapi.js when it asks (Q), whose cascade keeps
    /// the hits of elements alike and tries again only what it was left
    pub state: bool,
    /// an argument of :has(): how its subject is to the element (' ', '>',
    /// '+', '~'), and a class its subject needs ("" none)
    pub rel: String,
    pub ck: String,
    /// its specificity
    pub spec: Vec<i64>,
}

pub struct El {
    pub tag: String,
    pub lower: String,
    pub html: bool,
    pub names: Vec<String>,
    pub values: Vec<String>,
    pub classes: Vec<String>,
    pub parent: i64,
    /// places among the parent's element children (1 from the start or
    /// the end, of all and of the same type)
    pub pE: i64,
    pub pEE: i64,
    pub pT: i64,
    pub pTE: i64,
    /// the ancestor filter, good while ancGen is DomStyle's gen
    pub anc: Vec<i64>,
    pub ancGen: i64,
    /// told of (a slot made for a parent not told of yet is not)
    pub known: bool,
    /// the parent's slot (0 none)
    pub pslot: usize,
    /// its own names' bits in the ancestor filter (type, id, classes)
    pub bits: Vec<i64>,
    /// the states webapi.js told (treeState)
    pub st: String,
}

impl El {
    fn new(tag: &str, html: bool, parent: i64) -> El {
        El {
            tag: tag.to_string(),
            lower: tag.to_lowercase(),
            html,
            names: Vec::new(),
            values: Vec::new(),
            classes: Vec::new(),
            parent,
            pE: 0,
            pEE: 0,
            pT: 0,
            pTE: 0,
            anc: vec![0, 0, 0, 0],
            ancGen: 0,
            known: false,
            pslot: 0,
            bits: vec![0, 0, 0, 0],
            st: String::new(),
        }
    }
    /// webapi.js attrOf: by the exact name
    fn attr(&self, name: &str) -> Option<&String> {
        let mut i = 0;
        while i < self.names.len() {
            if self.names[i] == name {
                return Some(&self.values[i]);
            }
            i += 1;
        }
        None
    }
    /// webapi.js attrValue: a selector's name (lower case), an element not
    /// HTML's by any case
    fn attrSel(&self, name: &str) -> Option<&String> {
        if self.html {
            return self.attr(name);
        }
        let mut i = 0;
        while i < self.names.len() {
            if self.names[i].to_lowercase() == name {
                return Some(&self.values[i]);
            }
            i += 1;
        }
        None
    }
    fn setClasses(&mut self) {
        self.classes.clear();
        let v = match self.attr("class") {
            Some(s) => s.clone(),
            None => String::new(),
        };
        // (classSet: split at ASCII white space, each name once)
        let mut cur = String::new();
        for ch in v.chars() {
            if ch == ' ' || ch == '\t' || ch == '\n' || ch == '\u{c}' || ch == '\r' {
                self.addClass(&cur);
                cur = String::new();
            } else {
                cur.push(ch);
            }
        }
        self.addClass(&cur);
    }
    fn addClass(&mut self, c: &str) {
        if c.is_empty() {
            return;
        }
        for x in self.classes.iter() {
            if x == c {
                return;
            }
        }
        self.classes.push(c.to_string());
    }
}

/// what DomTree keeps of an element for its walks (B, and its last node)
pub struct RxEl {
    /// children: webapi.js's number * 4 + 0 element, 1 text, 2 a hole
    pub kids: Vec<i64>,
    /// its style attribute: name, value, !important
    pub inline: Vec<(usize, i64, bool)>,
    pub a: String,
    pub ax: String,
    pub sc: String,
    pub flags: String,
    pub dirty: bool,
    pub told: bool,
    /// the last walk: its style, its parent's, the epoch, why it is a hole
    pub cs: usize,
    pub pcs: usize,
    /// a hole for its transitions: the style it was drawn with before
    pub base: usize,
    /// a hole whose style cannot be told here (a shadow host)
    pub opaque: bool,
    /// what is drawn on the canvas it is (i)
    pub cv: String,
    /// a hole with its inline style and hints (h), low: below the UA's
    /// rules too
    pub own: bool,
    /// the attributes its node carries as webapi.js says them ("" those of
    /// the tree), and the flags it says: O its children are all absolutely
    /// placed, L they are not rendered
    pub said: String,
    pub told6: String,
    /// the walk (to come) its subtree is dirty for (rxHasUp)
    pub down: i64,
    pub ep: i64,
    pub why: String,
    /// 0 not walked, 1 a node, 2 nothing (display none), 3 a hole
    pub state: i64,
    /// children in painting order
    pub order: Vec<i64>,
    pub holeText: String,
    /// a hole DomTree could not style whose node turned out to need its
    /// parent rendered by webapi.js (a table part, an inline holding a
    /// block, a stacking child): its parent is a hole then, till it is
    /// described again
    pub holeBad: bool,
    pub node: Option<Rc<RefCell<JsonValue>>>,
    pub kidNodes: Vec<Rc<RefCell<JsonValue>>>,
    pub ownKey: String,
    pub handle: i64,
    pub handleNode: Option<Rc<RefCell<JsonValue>>>,
    /// a change in it or under it (B, X, N), and the one the last walk saw
    pub touch: i64,
    pub walked: i64,
    /// styled again by the walk's phase A: phase B builds its node again
    pub fresh: bool,
    /// a hole: webapi.js gave its JSON since it was last listed; an
    /// element: every node under it was there at the last phase B
    pub got: bool,
    pub complete: bool,
    /// inline values G set since its style was found, and nothing else
    /// changed in it (patchOk): name, the value before, the value now.
    /// Its next style is the last one with those values (rxPatch), not a
    /// whole cascade.
    pub patch: Vec<(usize, i64, i64)>,
    pub patchOk: bool,
    /// the names rxPatch wrote: phase B writes them over its last node
    pub patched: Vec<usize>,
    /// its ::before and ::after boxes as JSON ("" none)
    pub pb: String,
    pub pa: String,
    /// the styles of those whose text counts (counters, quotes: theirs is
    /// found in the walk's order, rxCount), of its ::first-letter and its
    /// ::first-line box (0 none); pe: it has any of the four
    pub pbs: usize,
    pub pas: usize,
    pub pls: usize,
    pub pns: usize,
    pub pe: bool,
    /// a list item's number among its parent's
    pub item: i64,
    /// a table: its columns' backgrounds (-1 none) and whether each is
    /// collapsed (none when no column has either)
    pub colBg: Vec<i64>,
    pub colGone: Vec<bool>,
    /// a cell over collapsed columns: how many others it spans
    pub cut: i64,
    /// a collapsed table's parts, and the inlines broken around a block
    /// with their pieces, as the last node has them
    pub table: Option<Rc<TableMemo>>,
    pub splitOf: Vec<Rc<RefCell<JsonValue>>>,
    pub splitTo: Vec<Vec<Rc<RefCell<JsonValue>>>>,
    /// more members of its node, as JSON (what it shows is not of its
    /// style: a picture's pixels, "t" drawn as another tag)
    pub more: String,
    /// what it adds to its picture's markup (the outer <svg>: all of it)
    pub svg: String,
    /// the texts over it (webapi.js svgTexts), as JSON nodes
    pub svgT: String,
    /// an <svg> left to webapi.js: the styles elements in it had before
    /// (rxBases), until it has drawn it
    pub svgFrom: Vec<(i64, usize)>,
    /// the values its running animations and transitions give it now
    /// (name, value), over its style; overOn: webapi.js runs some
    pub over: Vec<(usize, String)>,
    pub overOn: bool,
    /// nothing but those changed since it was styled
    pub overOnly: bool,
    /// its style without them, and the one made with them (its own, used
    /// again each frame) and its values
    pub cs0: usize,
    /// webapi.js drew it last: the style its transitions go from is there
    pub byJs: bool,
    pub overCs: usize,
    pub overVal: Vec<i64>,
    /// its border box in the last layout (B: told when its style needs
    /// it), -1 not told
    pub bw: f64,
    pub bh: f64,
    /// the size an <svg> is drawn at (G: told when its markup takes it),
    /// -1 not told, and the width and height it was told for
    pub gw: f64,
    pub gh: f64,
    pub gKey: String,
}

impl RxEl {
    fn new() -> RxEl {
        RxEl {
            kids: Vec::new(),
            inline: Vec::new(),
            a: String::new(),
            ax: String::new(),
            sc: String::new(),
            flags: String::new(),
            dirty: true,
            told: false,
            cs: 0,
            pcs: 0,
            base: 0,
            opaque: false,
            cv: String::new(),
            own: false,
            said: String::new(),
            told6: String::new(),
            down: 0,
            ep: 0,
            why: String::new(),
            state: 0,
            order: Vec::new(),
            holeText: String::new(),
            holeBad: false,
            node: None,
            kidNodes: Vec::new(),
            ownKey: String::new(),
            handle: 0,
            handleNode: None,
            touch: 1,
            walked: 0,
            fresh: true,
            got: false,
            complete: false,
            patch: Vec::new(),
            patchOk: false,
            patched: Vec::new(),
            pb: String::new(),
            pa: String::new(),
            pbs: 0,
            pas: 0,
            pls: 0,
            pns: 0,
            pe: false,
            item: 0,
            colBg: Vec::new(),
            colGone: Vec::new(),
            cut: 0,
            table: None,
            splitOf: Vec::new(),
            splitTo: Vec::new(),
            more: String::new(),
            svg: String::new(),
            svgFrom: Vec::new(),
            over: Vec::new(),
            overOn: false,
            bw: -1.0,
            bh: -1.0,
            gw: -1.0,
            gh: -1.0,
            gKey: String::new(),
            svgT: String::new(),
            overOnly: false,
            cs0: 0,
            byJs: false,
            overCs: 0,
            overVal: Vec::new(),
        }
    }
}

/// a rule's declarations, and what the cascade orders it by (webapi.js
/// buildSpec's sort; its sheet's place is the rule's own in the set)
pub struct RuleDecl {
    pub ua: bool,
    pub s0: i64,
    pub s1: i64,
    pub s2: i64,
    pub names: Vec<usize>,
    pub vals: Vec<i64>,
    pub imp: Vec<bool>,
    pub del: Vec<bool>,
}

/// logical properties (inline-size, margin-inline-start...) webapi.js maps
/// by writing mode: left to it
fn logical_name(n: &str) -> bool {
    n.contains("-inline") || n.contains("-block") || n.starts_with("inset-") || n == "inline-size" || n == "block-size" || n.contains("inline-size") || n.contains("block-size")
}

/// one sheet's rules (s), kept for every rule set it is in
pub struct SheetRec {
    pub rules: Vec<Rc<Sel>>,
    pub flags: Vec<i64>,
    pub decls: Vec<Rc<RuleDecl>>,
    pub keys: Rc<KeyIndex>,
    pub sib: bool,
    pub has: bool,
    /// one of them starts with + or ~
    pub side: bool,
    pub ups: Vec<Vec<i64>>,
}

/// rules by key: a key's list by its place in lists (a list in a map is
/// copied out of it in C++); a pseudo-element's keys after its name and
/// U+0001
pub struct KeyIndex {
    pub at: HashMap<String, usize>,
    pub lists: Vec<Vec<usize>>,
    /// the pseudo-elements that have rules
    pub pes: Vec<String>,
    /// the keys, in the order they came
    pub names: Vec<String>,
}

impl KeyIndex {
    pub fn new() -> KeyIndex {
        KeyIndex { at: HashMap::new(), lists: Vec::new(), pes: Vec::new(), names: Vec::new() }
    }

    /// the place in lists of key's list, a new one when it has none
    fn place(&mut self, key: &str) -> usize {
        let k = match self.at.get(key) {
            Some(&q) => q as i64,
            None => -1,
        };
        if k >= 0 {
            return k as usize;
        }
        self.at.insert(key.to_string(), self.lists.len());
        self.names.push(key.to_string());
        self.lists.push(Vec::new());
        self.lists.len() - 1
    }

    /// rule no under key
    pub fn push(&mut self, key: &str, no: usize) {
        let i = self.place(key);
        self.lists[i].push(no);
    }

    /// the same, when it is not there already as the last one
    pub fn pushOnce(&mut self, key: &str, no: usize) {
        let i = self.place(key);
        let n = self.lists[i].len();
        if n == 0 || self.lists[i][n - 1] != no {
            self.lists[i].push(no);
        }
    }

    /// pseudo-element pe has rules
    pub fn pe(&mut self, pe: &str) {
        let p = pe.to_string();
        if !self.pes.contains(&p) {
            self.pes.push(p);
        }
    }

    fn add(&mut self, key: &str, l: &Vec<usize>, base: usize) {
        let i = self.place(key);
        // (pushed in place: a list taken out first is a copy in C++)
        for &r in l.iter() {
            self.lists[i].push(r + base);
        }
    }
}

/// a rule set webapi.js sent before (l), kept for when it is used again (U)
pub struct RuleSet {
    pub rules: Vec<Rc<Sel>>,
    /// per rule: 1 it applies (its media query, its sheet's pseudo-elements),
    /// 2 it is under more than one key
    pub flags: Vec<i64>,
    pub decls: Vec<Rc<RuleDecl>>,
    /// the small sheets' rules in one index, the large ones' in their own
    /// with the place of their first rule
    pub keys: KeyIndex,
    pub big: Vec<Rc<SheetRec>>,
    pub bases: Vec<usize>,
    pub pes: HashMap<String, i64>,
    /// a rule has a sibling combinator: a change in an element restyles
    /// the siblings after it (RX)
    pub sib: bool,
    /// a rule has :has(): a change under an element restyles it (RX)
    pub has: bool,
    /// one of them starts with + or ~
    pub side: bool,
    /// the compounds with a :has() that style other elements than their
    /// own (hasUps): a change under one restyles what is under it
    pub ups: Vec<Vec<i64>>,
    /// of a shadow tree: the rules for its host (:host), and for what its
    /// slots take (::slotted)
    pub hosts: Vec<usize>,
    pub slotted: Vec<usize>,
}

pub struct DomStyle {
    /// which declarations are valid (css_valid.rs): for the sheets read
    /// here and webapi.js's own (V, W)
    pub valid: Rc<RefCell<CssValid>>,
    /// the page's tree: a node for each place of els
    pub table: NodeTable,
    /// the elements by slot (0 none), and webapi.js's number for each
    pub els: Vec<El>,
    pub slot: HashMap<i64, usize>,
    /// the attributes the rules' selectors read (lower case), and whether
    /// one reads a place among siblings
    attrRead: HashMap<String, bool>,
    placeRead: bool,
    /// the numbers of the elements' types (TreeNode.tagN)
    tagNs: HashMap<String, usize>,
    /// tags webapi.js draws, attributes that stand for declarations,
    /// attributes a render node carries
    holeTags: HashMap<String, bool>,
    drawnAttrs: HashMap<String, bool>,
    pub xhtml: bool,
    /// the selectors webapi.js sent (S), by its number for them
    pub sels: HashMap<i64, Rc<Sel>>,
    /// the selectors of the sheets read here (keepSheet), whatever page
    /// they are for: a reset keeps them
    pub kept: HashMap<String, Rc<Vec<Rc<Sel>>>>,
    pub keptN: i64,
    pub keptSels: usize,
    /// the sheets that stay here whole (css_keep.rs), by their key
    pub whole: HashMap<String, Rc<KeptSheet>>,
    /// told something since: every ancestor filter is made again
    pub gen: i64,
    /// the rule set in use (webapi.js's number cur), and all it sent
    pub rs: Rc<RefCell<RuleSet>>,
    /// what a selector needed and RX was not told (siblings, children, a
    /// state webapi.js holds): the element is webapi.js's then
    sibMiss: Rc<RefCell<Vec<String>>>,
    /// one element's style for webapi.js (H): its inline declarations and
    /// those its attributes stand for (oneLow: below the UA's too)
    one: bool,
    oneInl: Vec<(usize, i64, bool)>,
    oneHint: Vec<(usize, i64, bool)>,
    oneLow: bool,
    /// the candidates of elements alike (queryList), for rule set candCur
    /// at rxEpoch candEp
    candAt: HashMap<String, usize>,
    candL: Vec<Vec<usize>>,
    candEp: i64,
    candCur: i64,
    /// computed styles by what they are of (rxSpec's rules and inline
    /// style, the parent's style csPcs), while csOf holds: the rule set,
    /// the viewport and the root's font size
    csAt: HashMap<String, usize>,
    csOf: Vec<f64>,
    csPcs: usize,
    /// rxSpec's key in it, and the style found (0 none)
    csKey: String,
    csHit: usize,
    /// the pseudo-element box the element styled last has ("" none)
    rxPe: String,
    /// the rules of its ::before and ::after, when one gives it content
    rxPb: Vec<usize>,
    rxPa: Vec<usize>,
    /// why the last walk's nodes are not all there
    missWhy: String,
    /// the classes of :has() subjects some element of the page has (O)
    hasCls: HashMap<String, bool>,
    pub hasRules: bool,
    cur: i64,
    sets: HashMap<i64, Rc<RefCell<RuleSet>>>,
    /// a rule under several keys taken once per element
    stamp: i64,
    stamps: Vec<i64>,
    pub queries: i64,
    /// the page's number for what it told this host (R): a question with
    /// another one is answered "!", and the page starts again
    pub session: i64,
    /// webapi.js's number of the element in each slot
    ids: Vec<i64>,
    // ---- RX (computed styles and render nodes)
    pub tree: DomTree,
    rx: Vec<RxEl>,
    sheets: HashMap<i64, Rc<SheetRec>>,
    texts: HashMap<i64, String>,
    textNodes: HashMap<i64, (String, Rc<RefCell<JsonValue>>)>,
    holeJson: HashMap<i64, String>,
    psMap: HashMap<i64, usize>,
    /// the walks' nodes by handle, for the page's {"rx": n} (DomPage)
    pub ext: Rc<RefCell<JsonNodes>>,
    /// a node a hole's delta named that the host does not keep
    holeMiss: bool,
    /// why the <svg> being drawn is webapi.js's ("" it is not), and the
    /// styles elements in one had before, for their transitions
    svgBad: String,
    boxKids: BoxKids,
    vListItem: i64,
    /// the counters in scope in a walk (rxCount), and whether any box of
    /// the page's shows one
    ctr: Counters,
    ctrUsed: bool,
    /// what rxBox found besides the box: the style of one whose text counts
    boxS: usize,
    /// the rules of ::first-letter and ::first-line (rxSpec)
    rxPl: Vec<usize>,
    rxPn: Vec<usize>,
    /// a length in it is of the picture's size: its markup is not kept
    svgPct: bool,
    /// the style of the <svg> drawn now, the widths of letters
    svgCs: usize,
    svgWs: Vec<f64>,
    /// why the elements webapi.js was left with were, and how often (T)
    holeWhy: HashMap<String, i64>,
    rxBases: Vec<(i64, usize)>,
    jsonMemo: HashMap<String, Rc<RefCell<JsonValue>>>,
    rxHoles: Vec<(i64, usize)>,
    handleN: i64,
    rxEpoch: i64,
    /// the page has a shadow tree
    shadows: bool,
    /// the rule sets of shadow trees by number (k), and the number of each
    /// shadow root's (w)
    scopes: HashMap<i64, Rc<RefCell<RuleSet>>>,
    scopeOf: HashMap<usize, i64>,
    /// while an element in a shadow tree is styled: its host, the number
    /// of its rules (-1 not told), and the page's rules
    ctxHost: usize,
    scNo: i64,
    pageRs: Rc<RefCell<RuleSet>>,
    /// the declarations a host and a slotted element have from inside a
    /// shadow tree, in the cascade's order, and what names them
    inner: Vec<Rc<RuleDecl>>,
    innerKey: String,
    rxEp: i64,
    rxEpKey: String,
    rxRootPx: f64,
    rxVw: f64,
    rxVh: f64,
    pub walks: i64,
    rxTick: i64,
    /// webapi.js's virtual rows are on (a box of 32 children or more may
    /// render only some: webapi.js renders it)
    rxVirt: bool,
    /// the slot a walk starts from (0 between walks)
    pub rxRootAt: usize,
    stHover: i64,
    stActive: i64,
    stFocus: i64,
    stFv: bool,
}

impl Default for DomStyle {
    fn default() -> Self {
        DomStyle::new()
    }
}

impl RuleSet {
    pub fn new() -> RuleSet {
        RuleSet { rules: Vec::new(), flags: Vec::new(), decls: Vec::new(), keys: KeyIndex::new(), big: Vec::new(), bases: Vec::new(), pes: HashMap::new(), sib: false, has: false, side: false, ups: Vec::new(), hosts: Vec::new(), slotted: Vec::new() }
    }
}

impl DomStyle {
    pub fn new() -> DomStyle {
        let mut s = DomStyle {
            valid: Rc::new(RefCell::new(CssValid::new())),
            els: Vec::new(),
            table: NodeTable::new(),
            slot: HashMap::new(),
            attrRead: HashMap::new(),
            placeRead: false,
            tagNs: HashMap::new(),
            holeTags: wordMap(""),
            drawnAttrs: wordMap("src alt href placeholder type role aria-label aria-hidden aria-expanded aria-selected aria-checked title viewBox d points cx cy r rx ry x y x1 y1 x2 y2 width height transform fill-rule clip-rule stroke-linecap stroke-linejoin tabindex contenteditable id class style rows clear colspan rowspan span"),
            xhtml: false,
            sels: HashMap::new(),
            kept: HashMap::new(),
            keptN: 0,
            keptSels: 0,
            whole: HashMap::new(),
            gen: 1,
            rs: Rc::new(RefCell::new(RuleSet::new())),
            sibMiss: Rc::new(RefCell::new(Vec::new())),
            one: false,
            oneInl: Vec::new(),
            oneHint: Vec::new(),
            oneLow: false,
            candAt: HashMap::new(),
            candL: Vec::new(),
            candEp: -1,
            candCur: -2,
            csAt: HashMap::new(),
            csOf: Vec::new(),
            csPcs: 0,
            csKey: String::new(),
            csHit: 0,
            rxPe: String::new(),
            rxPb: Vec::new(),
            rxPa: Vec::new(),
            missWhy: String::new(),
            hasCls: HashMap::new(),
            hasRules: false,
            cur: -1,
            sets: HashMap::new(),
            stamp: 0,
            stamps: Vec::new(),
            queries: 0,
            session: -1,
            ids: Vec::new(),
            tree: DomTree::new(),
            rx: Vec::new(),
            sheets: HashMap::new(),
            texts: HashMap::new(),
            textNodes: HashMap::new(),
            holeJson: HashMap::new(),
            psMap: HashMap::new(),
            ext: Rc::new(RefCell::new(JsonNodes::new())),
            holeMiss: false,
            svgBad: String::new(),
            boxKids: BoxKids::new(),
            vListItem: 0,
            ctr: Counters::new(),
            ctrUsed: false,
            boxS: 0,
            rxPl: Vec::new(),
            rxPn: Vec::new(),
            svgPct: false,
            svgCs: 0,
            svgWs: Vec::new(),
            holeWhy: HashMap::new(),
            rxBases: Vec::new(),
            jsonMemo: HashMap::new(),
            rxHoles: Vec::new(),
            handleN: 0,
            rxEpoch: 0,
            shadows: false,
            scopes: HashMap::new(),
            scopeOf: HashMap::new(),
            ctxHost: 0,
            scNo: 0,
            pageRs: Rc::new(RefCell::new(RuleSet::new())),
            inner: Vec::new(),
            innerKey: String::new(),
            rxEp: 0,
            rxEpKey: String::new(),
            rxRootPx: 16.0,
            rxVw: 0.0,
            rxVh: 0.0,
            walks: 0,
            rxTick: 1,
            rxVirt: false,
            rxRootAt: 0,
            stHover: 0,
            stActive: 0,
            stFocus: 0,
            stFv: false,
        };
        s.reset();
        s
    }

    /// Whether a __hostSync request is DomStyle's (U+0001 'S').
    pub fn mine(request: &str) -> bool {
        request.starts_with("\u{1}S")
    }

    fn reset(&mut self) {
        self.els = Vec::new();
        self.els.push(El::new("", true, -1));
        self.slot = HashMap::new();
        self.table = NodeTable::new();
        self.table.nodes.push(TreeNode::new());
        self.attrRead = HashMap::new();
        self.placeRead = false;
        self.sels = HashMap::new();
        self.sets = HashMap::new();
        self.scopes = HashMap::new();
        self.scopeOf = HashMap::new();
        self.shadows = false;
        self.ctxHost = 0;
        self.scNo = 0;
        self.cur = -1;
        self.rs = Rc::new(RefCell::new(RuleSet::new()));
        self.hasRules = false;
        self.gen += 1;
        self.ids = vec![0];
        self.rx = Vec::new();
        self.sheets = HashMap::new();
        self.texts = HashMap::new();
        self.textNodes = HashMap::new();
        self.holeJson = HashMap::new();
        self.psMap = HashMap::new();
        self.hasCls = HashMap::new();
        self.rxEpoch += 1;
        // (a new page, maybe in a new realm that numbers its sessions from
        // the start again: no style is taken as sent)
        self.tree.reset();
        self.jsonMemo = HashMap::new();
        self.stHover = 0;
        self.stActive = 0;
        self.stFocus = 0;
        self.stFv = false;
    }

    /// A request (DomStyle::mine) and its answer.
    pub fn call(&mut self, request: &str) -> String {
        // (a style sheet to read, webapi.js rcss: its text is the rest of
        // the request, whatever characters it has. \u{1} before C: no
        // record starts so, a C record (a parent style) first is not one)
        if request.starts_with("\u{1}S\u{1}C\u{1}") {
            return CssParse::sheet(&request[5..], &self.valid);
        }
        // (the same, and its selectors kept here: webapi.js names them by
        // the key the answer ends with, op n, and does not send them)
        // (V name U+0001 value: whether the declaration is valid; W
        // condition: whether an @supports condition holds)
        if request.starts_with("\u{1}S\u{1}V\u{1}") {
            let f: Vec<&str> = request[5..].split('\u{1}').collect();
            if f.len() < 2 {
                return "0".to_string();
            }
            let value = f[1..].join("\u{1}");
            let ok = self.valid.borrow_mut().ok(f[0], &value);
            return if ok { "1".to_string() } else { "0".to_string() };
        }
        // (X name U+0001 value: a shorthand's longhands' values, U+0001
        // between, "" when it is not taken apart here; Y name U+0001
        // values: the shorthand's value for them; Z name: its longhands,
        // spaces between, "" for a longhand)
        if request.starts_with("\u{1}S\u{1}X\u{1}") {
            let f: Vec<&str> = request[5..].split('\u{1}').collect();
            if f.len() < 2 {
                return String::new();
            }
            let value = f[1..].join("\u{1}");
            let got = self.valid.borrow_mut().expand(f[0], &value);
            return got.join("\u{1}");
        }
        if request.starts_with("\u{1}S\u{1}Y\u{1}") {
            let f: Vec<&str> = request[5..].split('\u{1}').collect();
            let mut vals: Vec<String> = Vec::new();
            let mut i = 1;
            while i < f.len() {
                vals.push(f[i].to_string());
                i += 1;
            }
            return self.valid.borrow_mut().serialize(f[0], &vals);
        }
        // (Q name U+0001 em U+0001 rem U+0001 ex U+0001 ch U+0001 vw U+0001 vh
        // U+0001 value (ex and ch 0 when not known; vw and vh 1% of the
        // viewport): the value as
        // getComputedStyle gives it, CssValid.computed_text)
        if request.starts_with("\u{1}S\u{1}Q\u{1}") {
            let f: Vec<&str> = request[5..].split('\u{1}').collect();
            if f.len() < 8 {
                return String::new();
            }
            let em = f[1].parse::<f64>().unwrap_or(16.0);
            let rem = f[2].parse::<f64>().unwrap_or(16.0);
            let ex = f[3].parse::<f64>().unwrap_or(0.0);
            let ch = f[4].parse::<f64>().unwrap_or(0.0);
            let vw = f[5].parse::<f64>().unwrap_or(0.0);
            let vh = f[6].parse::<f64>().unwrap_or(0.0);
            let value = f[7..].join("\u{1}");
            return self.valid.borrow_mut().computed_text(f[0], &value, em, rem, ex, ch, vw, vh);
        }
        // (M name U+0001 t U+0001 a U+0001 b: the value t of the way from
        // a to b when their units differ, CssValid.mix_text; "" when not)
        if request.starts_with("\u{1}S\u{1}M\u{1}") {
            let f: Vec<&str> = request[5..].split('\u{1}').collect();
            if f.len() != 4 {
                return String::new();
            }
            let t = f[1].parse::<f64>().unwrap_or(0.0);
            return self.valid.borrow_mut().mix_text(f[0], f[2], f[3], t);
        }
        // (J name: its initial value as the specs write it, "" when prose,
        // "?" when the specs do not know the property)
        if request.starts_with("\u{1}S\u{1}J\u{1}") {
            let name = &request[5..];
            if !self.valid.borrow_mut().known(name) {
                return "?".to_string();
            }
            return self.valid.borrow_mut().initial(name);
        }
        if request.starts_with("\u{1}S\u{1}Z\u{1}") {
            let ls = self.valid.borrow_mut().longhands(&request[5..]);
            return ls.join(" ");
        }
        if request.starts_with("\u{1}S\u{1}W\u{1}") {
            let ok = self.valid.borrow_mut().supports(&request[5..]);
            return if ok { "1".to_string() } else { "0".to_string() };
        }
        if request.starts_with("\u{1}S\u{1}K\u{1}") {
            return self.keepSheet(&request[5..]);
        }
        if request.starts_with("\u{1}S\u{1}L\u{1}") {
            return self.keepWhole(&request[5..]);
        }
        if request.starts_with("\u{1}S\u{1}g\u{1}") || request.starts_with("\u{1}S\u{1}f\u{1}") || request.starts_with("\u{1}S\u{1}x\u{1}") {
            let f: Vec<&str> = request.split('\u{1}').collect();
            if f.len() < 5 || !self.whole.contains_key(f[3]) {
                return "!".to_string();
            }
            let ks = self.whole.get(f[3]).unwrap().clone();
            if f[2] == "x" {
                return ks.keyNames();
            }
            return if f[2] == "g" { ks.rulesJson(f[4]) } else { ks.featured(f[4]) };
        }
        // (a page's markup, webapi.js rhtml)
        if request.starts_with("\u{1}SHTML\u{1}") {
            if request.len() < 8 {
                return "html1".to_string();
            }
            return HtmlParse::parse(&request[7..8], &request[8..]);
        }
        self.call1(request)
    }

    /// K: a sheet read and its selectors kept, by a key: its number here
    /// and its length (another host's sheet of that number is not taken
    /// for it)
    fn keepSheet(&mut self, css: &str) -> String {
        self.keptN += 1;
        let key = format!("{}:{}", self.keptN, css.len());
        let r = CssParse::read(css, &key, &self.valid);
        // (let go of all: the page sends their text when it is told "!")
        self.keptSels += r.sels.len();
        if self.keptSels > MAX_KEPT {
            self.kept = HashMap::new();
            self.keptSels = r.sels.len();
        }
        self.kept.insert(key, Rc::new(r.sels));
        r.json
    }

    /// L: a sheet read that stays here; what webapi.js needs of it
    fn keepWhole(&mut self, css: &str) -> String {
        self.keptN += 1;
        let key = format!("{}:{}", self.keptN, css.len());
        let ks = CssParse::keep_sheet(css, &self.valid);
        self.keptSels += ks.sels.len();
        if self.keptSels > MAX_KEPT {
            self.kept = HashMap::new();
            self.whole = HashMap::new();
            self.keptSels = ks.sels.len();
        }
        let out = ks.summary(&key);
        self.whole.insert(key, Rc::new(ks));
        out
    }

    /// t: sheet f[1]'s rules are those of the one kept as f[2]. f[3] the
    /// UA's, f[4] per media query whether it holds, f[5] with declarations,
    /// f[6] those webapi.js expands (KeptSheet askedL), as s has them
    fn wholeRules(&mut self, f: &Vec<&str>) {
        if !self.whole.contains_key(f[2]) {
            self.session = -1;
            return;
        }
        let ks = self.whole.get(f[2]).unwrap().clone();
        let ua = f[3] == "1";
        let bits: Vec<u8> = f[4].as_bytes().to_vec();
        let n = ks.sels.len();
        let mut r = SheetRec { rules: Vec::new(), flags: Vec::new(), decls: Vec::new(), keys: ks.keys.clone(), sib: false, has: false, side: false, ups: Vec::new() };
        let asked: Vec<&str> = f[6].split('\u{4}').collect();
        let mut i = 0;
        while i < n {
            let sl = ks.sels[i].clone();
            if selSib(&sl) {
                r.sib = true;
            }
            if selHas(&sl) {
                r.has = true;
                r.side = r.side || hasSide(&sl);
                hasUps(&sl, false, &mut r.ups);
            }
            self.selReads(&sl);
            r.flags.push(ks.flag(i, &bits));
            if f[5] == "1" {
                let mut rd = RuleDecl { ua: ua, s0: sl.spec[0], s1: sl.spec[1], s2: sl.spec[2], names: Vec::new(), vals: Vec::new(), imp: Vec::new(), del: Vec::new() };
                let st = ks.style[i];
                let mut q = 0;
                while q < ks.decls[st].len() {
                    let nm = ks.decls[st][q].0.clone();
                    let v = ks.decls[st][q].1.clone();
                    let imp = ks.decls[st][q].2;
                    q += 1;
                    let kind = expand_kind(&nm, &v);
                    if kind == 3 {
                        let a = match ks.asked.get(&format!("{}\u{1}{}", nm, v)) {
                            Some(&x) => x,
                            None => asked.len(),
                        };
                        if a < asked.len() {
                            self.declsInto(asked[a], imp, &mut rd);
                        }
                        continue;
                    }
                    if kind == 0 {
                        let nid = self.tree.name(&nm);
                        let vid = self.tree.value(&v);
                        rd.names.push(nid);
                        rd.vals.push(vid);
                        rd.imp.push(imp);
                        rd.del.push(false);
                        continue;
                    }
                    for (ln, lv) in expand_sides(&nm, &v, kind).iter() {
                        let nid = self.tree.name(ln);
                        let vid = self.tree.value(lv);
                        rd.names.push(nid);
                        rd.vals.push(vid);
                        rd.imp.push(imp);
                        rd.del.push(false);
                    }
                    // (the shorthand's own name goes)
                    let nid = self.tree.name(&nm);
                    let vid = self.tree.value("");
                    rd.names.push(nid);
                    rd.vals.push(vid);
                    rd.imp.push(imp);
                    rd.del.push(true);
                }
                r.decls.push(Rc::new(rd));
            }
            r.rules.push(sl);
            i += 1;
        }
        if self.sheets.len() >= 512 {
            self.sheets = HashMap::new();
        }
        self.sheets.insert(num(f[1]), Rc::new(r));
    }

    /// declarations as webapi.js rxDecls writes them (imp: important, when
    /// the text does not say)
    fn declsInto(&mut self, dt: &str, imp: bool, rd: &mut RuleDecl) {
        if dt.is_empty() {
            return;
        }
        for d in dt.split('\u{3}') {
            let p: Vec<&str> = d.split('\u{2}').collect();
            if p.len() < 4 {
                continue;
            }
            let nid = self.tree.name(p[0]);
            let vid = self.tree.value(p[1]);
            rd.names.push(nid);
            rd.vals.push(vid);
            rd.imp.push(imp || p[2] == "1");
            rd.del.push(p[3] == "1");
        }
    }

    /// D: the media queries of the kept sheet f[2], whose rules are in the
    /// rule set in use from f[1] on, answered again (f[3])
    fn wholeMedia(&mut self, f: &Vec<&str>) {
        if !self.whole.contains_key(f[2]) {
            self.session = -1;
            return;
        }
        let ks = self.whole.get(f[2]).unwrap().clone();
        let base = num(f[1]) as usize;
        let bits: Vec<u8> = f[3].as_bytes().to_vec();
        let mut i = 0;
        while i < ks.sels.len() {
            if ks.media[i] >= 0 && base + i < self.rs.borrow().flags.len() {
                self.rs.borrow_mut().flags[base + i] = ks.flag(i, &bits);
            }
            i += 1;
        }
        self.rxEpoch += 1;
    }

    /// n: selectors f[1].. are those of a kept sheet, f[4] of them from
    /// the one at f[3]
    fn namedSels(&mut self, f: &Vec<&str>) {
        let from = num(f[3]) as usize;
        let n = num(f[4]) as usize;
        let no = num(f[1]);
        let l = match self.kept.get(f[2]) {
            Some(x) => x.clone(),
            None => Rc::new(Vec::new()),
        };
        if from + n > l.len() {
            self.session = -1;
            return;
        }
        let mut i = 0;
        while i < n {
            self.sels.insert(no + (i as i64), l[from + i].clone());
            i += 1;
        }
    }

    fn call1(&mut self, request: &str) -> String {
        let body = if request.len() >= 2 { &request[2..] } else { "" };
        let mut out = String::new();
        for rec in body.split('\u{0}') {
            if rec.is_empty() {
                continue;
            }
            let f: Vec<&str> = rec.split('\u{1}').collect();
            match f[0] {
                "R" => {
                    self.reset();
                    self.xhtml = f.len() > 1 && f[1] == "1";
                    self.session = if f.len() > 2 { num(f[2]) } else { 0 };
                    if f.len() > 3 {
                        let d = self.slotOf(num(f[3]));
                        self.table.nodes[d].kind = 3;
                    }
                }
                "P" => {
                    out = "rsx1".to_string();
                }
                "T" => {
                    let mut hw = String::new();
                    for (k, n) in self.holeWhy.iter() {
                        hw.push_str(&format!("{}{}:{}", if hw.is_empty() { "" } else { "," }, JsonValue::quote(k), n));
                    }
                    out = format!("{{\"queries\":{},\"elements\":{},\"rules\":{},\"sets\":{},\"walks\":{},\"styles\":{},\"left\":{{{}}}}}", self.queries, self.slot.len(), self.rs.borrow().rules.len(), self.sets.len(), self.walks, self.tree.styles.len(), hw);
                }
                "+" => {
                    if f.len() >= 4 {
                        self.treePut(&f);
                    }
                }
                "-" => {
                    if f.len() >= 2 {
                        self.treeTake(num(f[1]));
                    }
                }
                "=" => {
                    if f.len() >= 4 {
                        self.treeAttr(num(f[1]), f[2], f[3], true);
                    }
                }
                "r" => {
                    if f.len() >= 3 {
                        self.treeAttr(num(f[1]), f[2], "", false);
                    }
                }
                "x" => {
                    if f.len() >= 3 {
                        self.treeText(num(f[1]), f[2]);
                    }
                }
                "b" => {
                    if f.len() >= 4 {
                        self.treeShadow(num(f[1]), num(f[2]), f[3]);
                    }
                }
                "h" => {
                    if f.len() >= 7 {
                        self.treeDrawn(&f);
                    }
                }
                "v" => {
                    if f.len() >= 2 {
                        self.treeSync();
                        self.treeSeen(f[1]);
                    }
                }
                "q" => {
                    if f.len() < 5 || num(f[1]) != self.session {
                        out = "!".to_string();
                    } else {
                        let root = match self.slot.get(&num(f[2])) {
                            Some(&k) => k,
                            None => 0,
                        };
                        out = if root == 0 || self.table.nodes[root].kind == 0 { "!".to_string() } else { self.table.query(&self.els, &self.ids, root, f[3], &f) };
                    }
                }
                "c" => {
                    self.treeSync();
                    out = self.treeDump();
                }
                "S" => {
                    if f.len() >= 3 {
                        let p = JsonParser::parse(f[2].to_string());
                        let v = p.borrow_mut().value();
                        if p.borrow().ok {
                            self.sels.insert(num(f[1]), Rc::new(selOf(&v)));
                        }
                    }
                }
                "n" => {
                    if f.len() >= 5 {
                        self.namedSels(&f);
                    }
                }
                "U" => {
                    // (a rule set sent before; one let go of: the page is
                    // asked to send it all again)
                    if f.len() >= 2 {
                        let n = num(f[1]);
                        if self.sets.contains_key(&n) {
                            self.rs = self.sets.get(&n).unwrap().clone();
                            self.cur = n;
                            self.hasRules = true;
                        } else {
                            self.session = -1;
                        }
                    }
                }
                "k" => {
                    // (a shadow tree's rule set; the page's comes back, U)
                    if f.len() >= 3 {
                        let ep = self.rxEpoch;
                        let cur = self.cur;
                        let n = num(f[1]);
                        self.setRules(n, f[2]);
                        self.scopes.insert(n, self.rs.clone());
                        self.setScoped();
                        self.cur = cur;
                        self.rxEpoch = ep;
                    }
                }
                "w" => {
                    if f.len() >= 3 {
                        self.treeScope(num(f[1]), num(f[2]));
                    }
                }
                "s" => {
                    if f.len() >= 8 {
                        self.sheetRules(&f);
                    }
                }
                "t" => {
                    if f.len() >= 7 {
                        self.wholeRules(&f);
                    }
                }
                "D" => {
                    if f.len() >= 4 {
                        self.wholeMedia(&f);
                    }
                }
                "l" => {
                    if f.len() >= 3 {
                        let n = num(f[1]);
                        self.setRules(n, f[2]);
                    }
                }
                "F" => {
                    if f.len() >= 2 {
                        let v: Vec<&str> = f[1].split(',').collect();
                        let mut i = 0;
                        while i + 1 < v.len() {
                            let k = num(v[i]) as usize;
                            if k < self.rs.borrow().flags.len() {
                                self.rs.borrow_mut().flags[k] = num(v[i + 1]);
                            }
                            i += 2;
                        }
                        self.rxEpoch += 1;
                    }
                }
                "I" => {
                    if f.len() >= 2 {
                        self.tree.setTables(f[1]);
                        self.vListItem = self.tree.value("list-item");
                        self.boxKids.inh = HashMap::new();
                        self.rxEpoch += 1;
                    }
                }
                "W" => {
                    if f.len() >= 5 {
                        self.treeSync();
                        self.setStates(num(f[1]), num(f[2]), num(f[3]), f[4] == "1");
                    }
                }
                "V" => {
                    // (is this the host webapi.js told? a restored page asks
                    // before it names the host's nodes)
                    out = if f.len() > 1 && num(f[1]) == self.session { "ok".to_string() } else { "!".to_string() };
                }
                "Y" => {
                    if f.len() >= 2 {
                        let h = num(f[1]);
                        out = match self.ext.borrow().map.get(&h) {
                            Some(n) => n.borrow().toJson(),
                            None => String::new(),
                        };
                    }
                }
                "A" => {
                    if f.len() >= 4 {
                        self.tree.varsFrom(num(f[1]), num(f[2]), f[3]);
                    }
                }
                "O" => {
                    // (classes of :has() subjects now in the page: each
                    // element styled again)
                    if f.len() >= 2 {
                        for c in f[1].split(' ') {
                            if !c.is_empty() {
                                self.hasCls.insert(c.to_string(), true);
                            }
                        }
                        self.rxEpoch += 1;
                    }
                }
                "M" => {
                    if f.len() >= 2 {
                        self.tree.setRegistered(f[1]);
                        self.rxEpoch += 1;
                    }
                }
                "C" => {
                    if f.len() >= 3 {
                        let c = self.tree.styleFrom(f[2]);
                        self.psMap.insert(num(f[1]), c);
                    }
                }
                "Z" => {
                    self.treeSync();
                    self.walks += 1;
                    out = self.rxWalk(&f);
                }
                "m" => {
                    if f.len() >= 4 {
                        self.rxOver(&f);
                    }
                }
                "i" => {
                    if f.len() >= 3 {
                        let k = self.slotOf(num(f[1]));
                        self.rxEl(k);
                        self.rx[k].cv = f[2].to_string();
                        self.rx[k].patchOk = false;
                        self.rx[k].dirty = true;
                        self.rx[k].overOnly = false;
                        self.rxTick += 1;
                        self.rxTouchUp(k);
                    }
                }
                "B" | "G" => {
                    if f.len() >= 4 {
                        let k = self.slotOf(num(f[1]));
                        self.rxEl(k);
                        if f[0] == "B" {
                            self.rx[k].bw = parse_float(f[2]);
                            self.rx[k].bh = parse_float(f[3]);
                        } else {
                            self.rx[k].gw = parse_float(f[2]);
                            self.rx[k].gh = parse_float(f[3]);
                            self.rx[k].gKey = String::new();
                        }
                        self.rx[k].patchOk = false;
                        self.rx[k].dirty = true;
                        self.rx[k].overOnly = false;
                        self.rxTick += 1;
                        self.rxTouchUp(k);
                    }
                }
                "y" => {
                    if f.len() >= 3 {
                        self.treeState(num(f[1]), f[2]);
                    }
                }
                "a" => {
                    if f.len() >= 3 {
                        let k = self.slotOf(num(f[1]));
                        self.treeSync();
                        self.rxEl(k);
                        if self.rx[k].ax != f[2] {
                            self.rx[k].ax = f[2].to_string();
                            self.rx[k].patchOk = false;
                            self.rx[k].dirty = true;
                            self.rx[k].overOnly = false;
                            self.rxTick += 1;
                            self.rxTouchUp(k);
                        }
                    }
                }
                "H" => {
                    self.treeSync();
                    out = self.rxOne(&f);
                }
                "J" => {
                    if f.len() >= 3 {
                        self.holeJson.insert(num(f[1]), f[2].to_string());
                    }
                }
                "K" => {
                    if f.len() >= 2 {
                        let at = match self.slot.get(&num(f[1])) {
                            Some(&k) => k,
                            None => 0,
                        };
                        out = if at != 0 && at < self.rx.len() { self.rxFinish(at) } else { "0".to_string() };
                    }
                }
                "Q" => {
                    // (a page this host was not told about: one restored
                    // from a snapshot sends it all again)
                    if f.len() > 3 && num(f[3]) != self.session {
                        out = "!".to_string();
                    } else {
                        self.treeSync();
                        out = self.query(num(f[1]), if f.len() > 2 { f[2] } else { "" });
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// the slot of webapi.js's element id (made when not there yet)
    fn slotOf(&mut self, id: i64) -> usize {
        if let Some(&k) = self.slot.get(&id) {
            return k;
        }
        let k = self.els.len();
        self.els.push(El::new("", true, -1));
        self.slot.insert(id, k);
        self.ids.push(id);
        self.table.nodes.push(TreeNode::new());
        k
    }

    // ---- the page's tree (dom_nodes.rs)

    /// the document, or an element out of it, with all in it
    fn treePut(&mut self, f: &Vec<&str>) {
        // (a page that made many elements: let go of all, and the page
        // tells what it has again)
        if self.slot.len() >= MAX_ELEMENTS {
            self.reset();
            self.session = -1;
            return;
        }
        let pid = num(f[1]);
        let mut top = 0;
        if pid != 0 {
            top = match self.slot.get(&pid) {
                Some(&k) => k,
                None => 0,
            };
            if top == 0 {
                return;
            }
        }
        let bid = num(f[2]);
        let mut before = 0;
        if bid != 0 {
            before = match self.slot.get(&bid) {
                Some(&k) => k,
                None => 0,
            };
        }
        let mut open: Vec<usize> = Vec::new();
        let mut i = 3;
        while i < f.len() {
            if f[i] == "/" {
                open.pop();
                i += 1;
                continue;
            }
            if i + 2 >= f.len() {
                break;
            }
            let k = self.slotOf(num(f[i + 1]));
            let p = if open.is_empty() { top } else { open[open.len() - 1] };
            let inDoc = open.is_empty() && p != 0 && self.table.nodes[p].kind == 3;
            let chg = self.table.nodes[k].chg;
            self.table.unhook(k);
            self.table.nodes[k] = TreeNode::new();
            self.table.nodes[k].chg = chg;
            if f[i] == "R" {
                self.table.nodes[k].kind = 4;
                self.table.nodes[k].manual = f[i + 2] == "m";
                self.table.nodes[k].up = p;
                self.table.nodes[p].shadow = k;
                self.shadows = true;
                open.push(k);
                i += 3;
                continue;
            }
            if f[i] == "t" {
                self.table.nodes[k].kind = 2;
                self.table.nodes[k].data = f[i + 2].to_string();
                self.texts.insert(num(f[i + 1]), f[i + 2].to_string());
                i += 3;
                if p != 0 {
                    self.table.link(k, p, if open.is_empty() { before } else { 0 });
                }
                continue;
            }
            if i + 4 >= f.len() {
                break;
            }
            let was = self.els[k].known;
            // (at the top of a shadow tree: no parent to the selectors)
            let top1 = p == 0 || self.table.nodes[p].kind == 4;
            let parent = if top1 { -1 } else if inDoc { 0 } else { self.ids[p] };
            let mut e = El::new(f[i + 3], f[i + 2].is_empty(), parent);
            let n = num(f[i + 4]);
            self.table.nodes[k].kind = 1;
            self.table.nodes[k].ns = f[i + 2].to_string();
            i += 5;
            let mut a = 0;
            while a < n && i + 1 < f.len() {
                e.names.push(f[i].to_string());
                e.values.push(f[i + 1].to_string());
                i += 2;
                a += 1;
            }
            e.setClasses();
            e.known = true;
            e.pslot = if inDoc || top1 { 0 } else { p };
            e.bits = elBits(&e);
            let tagN = match self.tagNs.get(&e.tag) {
                Some(&x) => x,
                None => self.tagNs.len() + 1,
            };
            self.tagNs.insert(e.tag.clone(), tagN);
            self.table.nodes[k].tagN = tagN;
            self.els[k] = e;
            self.rxEl(k);
            if p != 0 {
                self.table.link(k, p, if open.is_empty() { before } else { 0 });
            }
            // (one that was elsewhere: what matches it and all under it may
            // be another now)
            self.table.mark(k, if was && open.is_empty() { C_OWN | C_KIDS | C_SEL } else { C_OWN | C_KIDS });
            open.push(k);
        }
        self.table.mark(top, C_KIDS);
    }

    /// b: an empty shadow root attached to an element
    fn treeShadow(&mut self, host: i64, id: i64, mode: &str) {
        let h = match self.slot.get(&host) {
            Some(&x) => x,
            None => 0,
        };
        if h == 0 {
            return;
        }
        let k = self.slotOf(id);
        self.table.nodes[k] = TreeNode::new();
        self.table.nodes[k].kind = 4;
        self.table.nodes[k].manual = mode == "m";
        self.table.nodes[k].up = h;
        self.table.nodes[h].shadow = k;
        self.shadows = true;
        self.table.mark(h, C_OWN);
    }

    /// the shadow root slot k is in, 0 none
    pub fn treeRoot(&self, k: usize) -> usize {
        let mut q = k;
        while q > 0 && self.table.nodes[q].kind != 4 {
            q = self.table.nodes[q].up;
        }
        q
    }

    fn treeSlotName(&self, k: usize, attr: &str) -> String {
        if self.table.nodes[k].kind != 1 {
            return String::new();
        }
        match self.els[k].attr(attr) {
            Some(v) => v.clone(),
            None => String::new(),
        }
    }

    fn treeIsSlot(&self, k: usize) -> bool {
        self.table.nodes[k].kind == 1 && self.els[k].html && self.els[k].tag == "slot"
    }

    /// the children of slot k where it is rendered (webapi.js flatKids): a
    /// host's shadow tree, a <slot>'s assigned nodes, else its own
    pub fn treeFlat(&self, k: usize) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        let mut from = k;
        if self.table.nodes[k].shadow > 0 {
            from = self.table.nodes[k].shadow;
        } else if self.treeIsSlot(k) {
            let r = self.treeRoot(k);
            if r > 0 {
                let name = self.treeSlotName(k, "name");
                // (the first of its name in the tree takes them)
                let mut first = self.table.after(r, r, false);
                while first > 0 && !(self.treeIsSlot(first) && self.treeSlotName(first, "name") == name) {
                    first = self.table.after(r, first, false);
                }
                if first == k {
                    let mut c = self.table.nodes[self.table.nodes[r].up].first;
                    while c > 0 {
                        if self.treeSlotName(c, "slot") == name {
                            out.push(c);
                        }
                        c = self.table.nodes[c].next;
                    }
                }
                if !out.is_empty() {
                    return out;
                }
            }
        }
        let mut c = self.table.nodes[from].first;
        while c > 0 {
            out.push(c);
            c = self.table.nodes[c].next;
        }
        out
    }

    fn treeTake(&mut self, id: i64) {
        let k = match self.slot.get(&id) {
            Some(&x) => x,
            None => 0,
        };
        if k == 0 {
            return;
        }
        let p = self.table.nodes[k].up;
        self.table.unlink(k);
        self.els[k].parent = -1;
        self.els[k].pslot = 0;
        self.gen += 1;
        self.table.mark(p, C_KIDS);
    }

    /// an attribute set (on) or removed
    fn treeAttr(&mut self, id: i64, name: &str, v: &str, on: bool) {
        let k = match self.slot.get(&id) {
            Some(&x) => x,
            None => 0,
        };
        if k == 0 || self.table.nodes[k].kind != 1 {
            return;
        }
        let cnt = self.els[k].names.len();
        let mut i = 0;
        while i < cnt && self.els[k].names[i] != name {
            i += 1;
        }
        let had = i < cnt;
        if had && on {
            self.els[k].values[i] = v.to_string();
        } else if had {
            self.els[k].names.remove(i);
            self.els[k].values.remove(i);
        } else if on {
            self.els[k].names.push(name.to_string());
            self.els[k].values.push(v.to_string());
        } else {
            return;
        }
        if name == "class" {
            self.els[k].setClasses();
        }
        let named = name == "class" || name == "id";
        if named {
            let b = elBits(&self.els[k]);
            self.els[k].bits = b;
        }
        let seen = had != on || named || name == "lang" || name == "xml:lang" || name == "dir" || name == "type" || self.attrRead.contains_key(&name.to_lowercase());
        // (a shape's attributes are in its style: fill, stroke)
        if !self.els[k].html {
            self.rxEl(k);
            self.rx[k].dirty = true;
            self.rx[k].patchOk = false;
            self.rx[k].overOnly = false;
        }
        self.table.mark(k, if seen { C_OWN | C_SEL } else { C_OWN });
    }

    fn treeText(&mut self, id: i64, v: &str) {
        let k = match self.slot.get(&id) {
            Some(&x) => x,
            None => 0,
        };
        if k == 0 || self.table.nodes[k].kind != 2 {
            return;
        }
        self.table.nodes[k].data = v.to_string();
        self.texts.insert(id, v.to_string());
        let p = self.table.nodes[k].up;
        self.table.mark(p, C_TEXT);
    }

    /// h: what webapi.js knows of an element
    fn treeDrawn(&mut self, f: &Vec<&str>) {
        let k = match self.slot.get(&num(f[1])) {
            Some(&x) => x,
            None => 0,
        };
        if k == 0 || self.table.nodes[k].kind != 1 {
            return;
        }
        self.rxEl(k);
        if self.table.nodes[k].why != f[2] {
            self.table.nodes[k].why = f[2].to_string();
            self.table.mark(k, C_OWN);
        }
        let more = if f.len() > 7 { f[7] } else { "" };
        if self.rx[k].said != f[4] || self.rx[k].sc != f[5] || self.rx[k].told6 != f[6] || self.rx[k].more != more {
            self.rx[k].said = f[4].to_string();
            self.rx[k].sc = f[5].to_string();
            self.rx[k].told6 = f[6].to_string();
            self.rx[k].more = more.to_string();
            self.rx[k].patchOk = false;
            self.rx[k].dirty = true;
            self.rx[k].overOnly = false;
            self.table.mark(k, C_OWN);
        }
        let inl = self.declsOf(f[3]);
        if self.rx[k].inline == inl {
            return;
        }
        self.table.mark(k, C_OWN);
        self.rx[k].dirty = true;
        self.rx[k].overOnly = false;
        let n = inl.len();
        let mut i = 0;
        let mut alike = self.rx[k].patchOk && self.rx[k].inline.len() == n;
        while alike && i < n {
            let o = self.rx[k].inline[i];
            alike = o.0 == inl[i].0 && o.2 == inl[i].2 && (o.1 == inl[i].1 || !o.2);
            i += 1;
        }
        if !alike {
            self.rx[k].patchOk = false;
            self.rx[k].patch = Vec::new();
            self.rx[k].holeBad = false;
            self.rx[k].inline = inl;
            return;
        }
        // (values only: written over the style it has, rxPatch)
        i = 0;
        while i < n {
            let o = self.rx[k].inline[i];
            let v = inl[i].1;
            if o.1 != v {
                let mut seen = false;
                let pn = self.rx[k].patch.len();
                let mut q = 0;
                while q < pn {
                    if self.rx[k].patch[q].0 == o.0 {
                        self.rx[k].patch[q].2 = v;
                        seen = true;
                    }
                    q += 1;
                }
                if !seen {
                    self.rx[k].patch.push((o.0, o.1, v));
                }
            }
            i += 1;
        }
        self.rx[k].inline = inl;
    }

    fn treeSeen(&mut self, ids: &str) {
        self.rxTick += 1;
        if ids == "*" {
            let t = self.rxTick;
            let n = self.rx.len();
            let mut k = 1;
            while k < n {
                self.rx[k].touch = t;
                k += 1;
            }
            return;
        }
        for t in ids.split(',') {
            if let Some(&k) = self.slot.get(&num(t)) {
                self.rxTouchUp(k);
            }
        }
    }

    /// is the element of slot k drawn by webapi.js
    fn treeHole(&self, k: usize) -> bool {
        let w = &self.table.nodes[k].why;
        for b in w.bytes() {
            // (D, F, R: the host draws those)
            if b != 68 && b != 70 && b != 82 {
                return true;
            }
        }
        let e = &self.els[k];
        if e.html {
            return self.holeTags.contains_key(&e.tag);
        }
        // (an <svg> is drawn with what is in it)
        self.table.nodes[k].ns == "s" && e.tag != "svg" && !self.inSvg(k)
    }

    fn inSvg(&self, k: usize) -> bool {
        let mut p = self.els[k].pslot;
        while p != 0 {
            if !self.els[p].html && self.els[p].tag == "svg" {
                return true;
            }
            p = self.els[p].pslot;
        }
        false
    }

    /// what its tag makes of an element's node: L its children are not
    /// rendered, P it has no ::before or ::after, I a text field's size in
    /// characters; and what webapi.js says (O, L)
    fn treeFlags(&self, k: usize) -> String {
        let mut f = self.rx[k].told6.clone();
        let e = &self.els[k];
        if !e.html {
            return f;
        }
        let t = e.tag.as_str();
        if t == "textarea" || t == "select" || t == "template" || t == "canvas" {
            f.push('L');
        }
        if f.contains('L') || t == "input" || t == "img" || t == "br" || t == "hr" || t == "iframe" || t == "video" || t == "audio" {
            f.push('P');
        }
        if t == "input" {
            let ty = match e.attr("type") {
                Some(v) => v.to_lowercase(),
                None => String::new(),
            };
            let other = match ty.as_str() {
                "hidden" | "date" | "month" | "week" | "time" | "datetime-local" | "range" | "color" | "checkbox" | "radio" | "file" | "submit" | "image" | "reset" | "button" => true,
                _ => false,
            };
            if !other {
                let z = match e.attr("size") {
                    Some(v) => parse_int(v),
                    None => 0.0,
                };
                f.push_str(&format!("I{}", if z > 0.0 { js_num(z) } else { "20".to_string() }));
            }
        }
        f
    }

    fn hintPut(&mut self, out: &mut Vec<(usize, i64, bool)>, n: &str, v: &str) {
        let n1 = self.tree.name(n);
        let v1 = self.tree.value(v);
        out.push((n1, v1, false));
    }

    /// what the attributes of the element in slot k stand for (webapi.js
    /// presentationalHints)
    fn treeHints(&mut self, k: usize) -> Vec<(usize, i64, bool)> {
        let mut out: Vec<(usize, i64, bool)> = Vec::new();
        let n = self.els[k].names.len();
        let tag = self.els[k].tag.clone();
        let t = tag.as_str();
        let html = self.els[k].html;
        let cell = html && (t == "td" || t == "th");
        if n == 0 && !cell {
            return out;
        }
        let sides = ["top", "right", "bottom", "left"];
        if !html {
            let mut w = String::new();
            let mut h = String::new();
            let mut i = 0;
            while i < n {
                let a = self.els[k].names[i].clone();
                let kind = svg_hint(&a);
                if kind != 0 {
                    let v = self.els[k].values[i].clone();
                    let px = kind == 2 && is_number(v.trim());
                    self.hintPut(&mut out, &a, &(if px { format!("{}px", v.trim()) } else { v }));
                } else if t == "svg" && (a == "width" || a == "height") {
                    let v = px_hint(&self.els[k].values[i]);
                    if a == "width" {
                        w = v;
                    } else {
                        h = v;
                    }
                }
                i += 1;
            }
            if !w.is_empty() {
                self.hintPut(&mut out, "width", &w);
            }
            if !h.is_empty() {
                self.hintPut(&mut out, "height", &h);
            }
            return out;
        }
        if n != 0 {
            let sized = cell || t == "img" || t == "video" || t == "iframe" || t == "table";
            let part = cell || t == "tr" || t == "tbody" || t == "thead" || t == "tfoot";
            let mut i = 0;
            while i < n {
                let a = self.els[k].names[i].to_lowercase();
                let v = self.els[k].values[i].clone();
                i += 1;
                match a.as_str() {
                    "width" | "height" => {
                        if sized {
                            self.hintPut(&mut out, &a, &px_hint(&v));
                        }
                    }
                    "align" => {
                        let head = t.len() == 2 && t.starts_with('h') && t >= "h1" && t <= "h6";
                        if !v.is_empty() && (cell || t == "div" || t == "p" || t == "tr" || head) {
                            self.hintPut(&mut out, "text-align", &v);
                        }
                    }
                    "bgcolor" => {
                        if !v.is_empty() {
                            self.hintPut(&mut out, "background-color", &v);
                        }
                    }
                    "valign" => {
                        if !v.is_empty() && part {
                            self.hintPut(&mut out, "vertical-align", &v.to_lowercase());
                        }
                    }
                    "cellspacing" => {
                        let c = parse_int(&v);
                        if t == "table" && !is_nan(c) && c >= 0.0 {
                            self.hintPut(&mut out, "border-spacing", &format!("{}px", js_num(c)));
                        }
                    }
                    "border" => {
                        if t == "table" {
                            let b0 = parse_int(&v);
                            let b = if v.is_empty() || !(b0 >= 0.0) { 1.0 } else { b0 };
                            for sd in sides.iter() {
                                self.hintPut(&mut out, &format!("border-{}-width", sd), &format!("{}px", js_num(b)));
                                self.hintPut(&mut out, &format!("border-{}-style", sd), "outset");
                                self.hintPut(&mut out, &format!("border-{}-color", sd), "gray");
                            }
                        }
                    }
                    "clear" => {
                        if t == "br" {
                            let c = v.to_lowercase();
                            if c == "all" || c == "both" {
                                self.hintPut(&mut out, "clear", "both");
                            } else if c == "left" || c == "right" {
                                self.hintPut(&mut out, "clear", &c);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if cell {
            let mut p = self.els[k].pslot;
            while p != 0 && self.els[p].tag != "table" {
                p = self.els[p].pslot;
            }
            if p != 0 {
                let cp = match self.els[p].attr("cellpadding") {
                    Some(v) => parse_int(v),
                    None => -1.0,
                };
                if cp >= 0.0 {
                    for sd in sides.iter() {
                        self.hintPut(&mut out, &format!("padding-{}", sd), &format!("{}px", js_num(cp)));
                    }
                }
                let b = match self.els[p].attr("border") {
                    Some(v) => parse_int(v),
                    None => 0.0,
                };
                if b != 0.0 {
                    for sd in sides.iter() {
                        self.hintPut(&mut out, &format!("border-{}-width", sd), "1px");
                        self.hintPut(&mut out, &format!("border-{}-style", sd), "inset");
                        self.hintPut(&mut out, &format!("border-{}-color", sd), "gray");
                    }
                }
            }
        }
        out
    }

    /// the attributes of slot k, name and value
    fn attrsOf(&self, k: usize) -> Vec<(String, String)> {
        let e = &self.els[k];
        let mut out: Vec<(String, String)> = Vec::new();
        let mut i = 0;
        while i < e.names.len() {
            out.push((e.names[i].clone(), e.values[i].clone()));
            i += 1;
        }
        out
    }

    /// the attributes its node carries (webapi.js renderNode), as JSON
    fn treeAttrs(&self, k: usize) -> String {
        let e = &self.els[k];
        let mut out = String::new();
        let n = e.names.len();
        let mut i = 0;
        while i < n {
            if self.drawn(&e.names[i]) {
                out.push_str(if out.is_empty() { "{" } else { "," });
                out.push_str(&json_str(&e.names[i]));
                out.push_str(":");
                out.push_str(&json_str(&e.values[i]));
            }
            i += 1;
        }
        let w = &self.table.nodes[k].why;
        if w.contains("D") {
            out.push_str(if out.is_empty() { "{" } else { "," });
            out.push_str("\"disabled\":true");
        }
        if w.contains("F") {
            out.push_str(if out.is_empty() { "{" } else { "," });
            out.push_str("\"focused\":true");
        }
        if !out.is_empty() {
            out.push_str("}");
        }
        out
    }

    /// what changed in the tree since the last question, worked into what
    /// the styles and the render nodes are made from
    fn treeSync(&mut self) {
        if self.table.changed.is_empty() {
            return;
        }
        // (one step for all of it: an element touched has its ancestors
        // touched, rxTouchUp stops there; so always before rxDirtyDown)
        self.rxTick += 1;
        let list = self.table.changed.clone();
        self.table.changed = Vec::new();
        // what is drawn of each, by whom: its parent's children say so too
        let mut kids: Vec<usize> = Vec::new();
        for &k in list.iter() {
            let c = self.table.nodes[k].chg;
            if c & C_KIDS != 0 {
                kids.push(k);
            }
            if c & C_OWN != 0 && self.table.nodes[k].kind == 1 && self.treeOwn(k) {
                let p = self.table.nodes[k].up;
                if p != 0 && self.table.nodes[p].chg & C_KIDS == 0 {
                    self.table.nodes[p].chg = self.table.nodes[p].chg | C_KIDS;
                    kids.push(p);
                }
            }
        }
        let mut sel: Vec<usize> = Vec::new();
        for &k in list.iter() {
            if self.table.nodes[k].chg & C_SEL != 0 {
                sel.push(k);
            }
        }
        for &k in kids.iter() {
            self.treeKids(k, &mut sel);
        }
        if self.shadows {
            // (a host and its slots draw other than their own children)
            let mut hosts: Vec<usize> = Vec::new();
            for &k in list.iter() {
                let r = self.treeRoot(k);
                let up = self.table.nodes[k].up;
                for &h in [k, up, if r != 0 { self.table.nodes[r].up } else { 0 }].iter() {
                    if h != 0 && self.table.nodes[h].shadow > 0 && !hosts.contains(&h) {
                        hosts.push(h);
                    }
                }
            }
            for &h in hosts.iter() {
                self.treeReflat(h);
            }
            for &k in kids.iter() {
                self.scopeDirty(k);
            }
            for &k in sel.iter() {
                self.scopeDirty(k);
            }
        }
        for &k in sel.iter() {
            // (what selectors see of it changed: its styles and all under
            // it, the filters below it made again)
            self.gen += 1;
            self.rxTouchUp(k);
            self.rxDirtyDown(k);
            let p = self.els[k].pslot;
            if self.rs.borrow().sib {
                let id = self.ids[k];
                self.rxDirtyAfter(p, id);
            }
            self.rxHasUp(p);
            self.rxHasSide(k);
        }
        for &k in list.iter() {
            if self.table.nodes[k].chg & C_TEXT != 0 && self.table.nodes[k].kind == 1 {
                self.rxEl(k);
                // (its node's children change: not patched)
                self.rx[k].patchOk = false;
                self.rxTouchUp(k);
                self.treeEmpty(k);
            }
            self.table.nodes[k].chg = 0;
        }
        for &k in kids.iter() {
            self.table.nodes[k].chg = 0;
        }
    }

    fn treeEmpty(&mut self, k: usize) {
        let e = self.emptyOf(k) == 1;
        if self.table.nodes[k].empty != e {
            self.table.nodes[k].empty = e;
            self.rxEmptied(k);
        }
    }

    /// what is drawn of slot k; true when who draws it changed
    fn treeOwn(&mut self, k: usize) -> bool {
        self.rxEl(k);
        let hole = self.treeHole(k);
        let was = self.table.nodes[k].hole;
        self.table.nodes[k].hole = hole;
        // (what is in an <svg> is in its markup)
        let inSvg = self.table.nodes[k].ns == "s" && self.els[k].tag != "svg";
        let a = if inSvg { String::new() } else if !self.rx[k].said.is_empty() { self.rx[k].said.clone() } else { self.treeAttrs(k) };
        let fl = self.treeFlags(k);
        if self.rx[k].flags != fl {
            self.rx[k].flags = fl;
            self.rx[k].patchOk = false;
            self.rx[k].dirty = true;
            self.rx[k].overOnly = false;
        }
        if self.rx[k].a != a {
            self.rx[k].a = a;
            self.rx[k].dirty = true;
            self.rx[k].overOnly = false;
        }
        let w = self.table.nodes[k].why.contains("W");
        let other = self.table.nodes[k].ns == "x";
        self.rx[k].told = !hole;
        self.rx[k].own = hole && !other && !w;
        self.rx[k].opaque = self.table.nodes[k].why.contains("S");
        if hole != was {
            self.rx[k].patchOk = false;
            self.rx[k].holeBad = false;
            self.rx[k].dirty = true;
            self.rx[k].overOnly = false;
        }
        self.rxTouchUp(k);
        hole != was
    }

    /// the children of slot k: what the walk goes by, their places; those
    /// whose place selectors read and that changed into sel
    fn treeKids(&mut self, k: usize, sel: &mut Vec<usize>) {
        let mut kids: Vec<i64> = Vec::new();
        let mut cnt: Vec<i64> = Vec::new();
        let mut els: Vec<usize> = Vec::new();
        let mut c = self.table.nodes[k].first;
        while c > 0 {
            let id = self.ids[c];
            if self.table.nodes[c].kind == 1 {
                kids.push(id * 4 + (if self.table.nodes[c].hole { 2 } else { 0 }));
                els.push(c);
                let t = self.table.nodes[c].tagN;
                while cnt.len() <= t {
                    cnt.push(0);
                }
                cnt[t] = cnt[t] + 1;
            } else {
                kids.push(id * 4 + 1);
            }
            c = self.table.nodes[c].next;
        }
        let mut seen: Vec<i64> = Vec::new();
        while seen.len() < cnt.len() {
            seen.push(0);
        }
        let n = els.len() as i64;
        let mut i: i64 = 0;
        for &q in els.iter() {
            i += 1;
            let t = self.table.nodes[q].tagN;
            seen[t] = seen[t] + 1;
            let ee = n - i + 1;
            let te = cnt[t] - seen[t] + 1;
            let moved = self.els[q].pE != i || self.els[q].pEE != ee || self.els[q].pT != seen[t] || self.els[q].pTE != te;
            if moved {
                let fresh = self.els[q].pE == 0;
                self.els[q].pE = i;
                self.els[q].pEE = ee;
                self.els[q].pT = seen[t];
                self.els[q].pTE = te;
                if !fresh && self.placeRead && self.table.nodes[q].chg & C_SEL == 0 {
                    sel.push(q);
                }
            }
        }
        if self.table.nodes[k].kind != 1 {
            return;
        }
        self.rxEl(k);
        self.rxTouchUp(k);
        // (treeReflat's, which comes after)
        let flat = self.shadows && (self.table.nodes[k].shadow > 0 || (self.treeIsSlot(k) && self.treeRoot(k) != 0));
        if !flat && self.rx[k].kids != kids {
            self.rx[k].patchOk = false;
            self.rx[k].patch = Vec::new();
            self.rx[k].holeBad = false;
            self.rx[k].kids = kids;
            self.rx[k].dirty = true;
            self.rx[k].overOnly = false;
            self.rxHasUp(k);
            if els.len() > 1 {
                self.rxHasSide(els[els.len() - 1]);
            }
            self.rxHasSide(k);
            if self.rs.borrow().sib {
                for &q in els.iter() {
                    self.rxDirtyDown(q);
                }
            }
        }
        self.treeEmpty(k);
    }

    /// c: the tree as text, for a test
    fn treeDump(&self) -> String {
        let mut out = String::new();
        let n = self.table.nodes.len();
        let mut k = 1;
        while k < n {
            if self.table.nodes[k].kind == 3 {
                self.treeDumpOf(k, &mut out);
            }
            k += 1;
        }
        out
    }

    fn treeDumpOf(&self, k: usize, out: &mut String) {
        let t = self.table.nodes[k].kind;
        out.push_str(&self.ids[k].to_string());
        if t == 2 {
            out.push_str("=");
            out.push_str(&self.table.nodes[k].data);
        } else if t == 1 {
            let e = &self.els[k];
            out.push_str("<");
            out.push_str(&self.table.nodes[k].ns);
            out.push_str(":");
            out.push_str(&e.tag);
            let mut i = 0;
            while i < e.names.len() {
                out.push_str(" ");
                out.push_str(&e.names[i]);
                out.push_str("=");
                out.push_str(&e.values[i]);
                i += 1;
            }
        }
        if self.table.nodes[k].shadow > 0 {
            out.push_str("\n#");
            self.treeDumpOf(self.table.nodes[k].shadow, out);
        }
        let r = if self.treeIsSlot(k) { self.treeRoot(k) } else { 0 };
        if self.table.nodes[k].shadow > 0 || (r > 0 && !self.table.nodes[r].manual) {
            out.push_str(" ~");
            let l = self.treeFlat(k);
            let mut i = 0;
            while i < l.len() {
                if i > 0 {
                    out.push_str(",");
                }
                out.push_str(&self.ids[l[i]].to_string());
                i += 1;
            }
        }
        let mut c = self.table.nodes[k].first;
        while c > 0 {
            out.push_str("\n");
            self.treeDumpOf(c, out);
            c = self.table.nodes[c].next;
        }
        out.push_str("/");
    }

    /// the attributes sel reads, and places among siblings
    fn selReads(&mut self, sel: &Sel) {
        for p in sel.parts.iter() {
            for it in p.items.iter() {
                if it.kind == K_ATTR {
                    self.attrRead.insert(it.n.clone(), true);
                }
                if it.pc >= P_FIRST && it.pc <= P_NTH_LAST_T {
                    self.placeRead = true;
                }
                for x in it.list.iter() {
                    self.selReads(x);
                }
            }
        }
    }

    /// an attribute a render node carries (webapi.js RENDER_ATTRS)
    fn drawn(&self, n: &String) -> bool {
        if self.drawnAttrs.contains_key(n) {
            return true;
        }
        n.starts_with("data-") && (n == "data-testid" || n.starts_with("data-expected-") || n.starts_with("data-offset-"))
    }

    /// s: one sheet's rules
    fn sheetRules(&mut self, f: &Vec<&str>) {
        let mut r = SheetRec { rules: Vec::new(), flags: Vec::new(), decls: Vec::new(), keys: Rc::new(KeyIndex::new()), sib: false, has: false, side: false, ups: Vec::new() };
        let mut keys = KeyIndex::new();
        let ua = f[4] == "1";
        if !f[2].is_empty() {
            for t in f[2].split(',') {
                let k = num(t);
                if self.sels.contains_key(&k) {
                    let sl = self.sels.get(&k).unwrap().clone();
                    if selSib(&sl) {
                        r.sib = true;
                    }
                    if selHas(&sl) {
                        r.has = true;
                        r.side = r.side || hasSide(&sl);
                r.side = r.side || hasSide(&sl);
                        hasUps(&sl, false, &mut r.ups);
                    }
                    self.selReads(&sl);
                    r.rules.push(sl);
                } else {
                    r.rules.push(Rc::new(noSel()));
                }
            }
            for t in f[3].split(',') {
                r.flags.push(num(t));
            }
        }
        if !f[5].is_empty() && !r.rules.is_empty() {
            let mut i = 0;
            for dt in f[5].split('\u{4}') {
                if i >= r.rules.len() {
                    break;
                }
                let sl = r.rules[i].clone();
                let mut rd = RuleDecl { ua: ua, s0: sl.spec[0], s1: sl.spec[1], s2: sl.spec[2], names: Vec::new(), vals: Vec::new(), imp: Vec::new(), del: Vec::new() };
                self.declsInto(dt, false, &mut rd);
                r.decls.push(Rc::new(rd));
                i += 1;
            }
        }
        if !f[6].is_empty() {
            for e in f[6].split('\u{3}') {
                let p: Vec<&str> = e.split('\u{2}').collect();
                if p.len() > 1 {
                    let l = placesOf(p[1]);
                    keys.add(p[0], &l, 0);
                }
            }
        }
        if !f[7].is_empty() {
            for e in f[7].split('\u{3}') {
                let p: Vec<&str> = e.split('\u{2}').collect();
                if p.len() > 2 {
                    let l = placesOf(p[2]);
                    keys.add(&format!("{}\u{1}{}", p[0], p[1]), &l, 0);
                    keys.pe(p[0]);
                }
            }
        }
        r.keys = Rc::new(keys);
        if self.sheets.len() >= 512 {
            self.sheets = HashMap::new();
        }
        self.sheets.insert(num(f[1]), Rc::new(r));
    }

    /// l: a rule set of sheets sent before
    fn setRules(&mut self, n: i64, list: &str) {
        self.hasRules = false;
        let mut set = RuleSet::new();
        if !list.is_empty() {
            for t in list.split(',') {
                let k = num(t);
                if !self.sheets.contains_key(&k) {
                    // (one let go of: the page sends it all again)
                    self.session = -1;
                    return;
                }
                let r = self.sheets.get(&k).unwrap().clone();
                let base = set.rules.len();
                for x in r.rules.iter() {
                    set.rules.push(x.clone());
                }
                for &x in r.flags.iter() {
                    set.flags.push(x);
                }
                for x in r.decls.iter() {
                    set.decls.push(x.clone());
                }
                for x in r.keys.pes.iter() {
                    set.pes.insert(x.clone(), 1);
                }
                set.sib = set.sib || r.sib;
                set.has = set.has || r.has;
                set.side = set.side || r.side;
                for u in r.ups.iter() {
                    addUp(u, &mut set.ups);
                }
                if r.rules.len() > 400 {
                    set.big.push(r);
                    set.bases.push(base);
                } else {
                    for (key, &q) in r.keys.at.iter() {
                        set.keys.add(key, &r.keys.lists[q], base);
                    }
                }
            }
        }
        // (at most 64 kept: the page sends again one let go of)
        if self.sets.len() >= 256 {
            self.sets = HashMap::new();
        }
        self.rs = Rc::new(RefCell::new(set));
        self.sets.insert(n, self.rs.clone());
        self.cur = n;
        self.hasRules = true;
        self.rxEpoch += 1;
    }

    // ---- RX: computed styles and render nodes (DomTree)

    fn rxEl(&mut self, k: usize) {
        while self.rx.len() <= k {
            self.rx.push(RxEl::new());
        }
    }

    /// B: an element's render description (its children, inline style,
    /// what webapi.js gives of it)
    /// a change at slot k: it and its ancestors are walked again
    /// (a :has() rule: a change at or under slot k styles k and its
    /// ancestors again)
    fn rxHasUp(&mut self, k: usize) {
        if !self.rs.borrow().has {
            return;
        }
        let n = self.rs.borrow().ups.len();
        let mut q = k;
        let mut top = 0;
        let mut guard = 0;
        while q != 0 && q < self.rx.len() && guard < 100000 {
            self.rx[q].dirty = true;
            self.rx[q].overOnly = false;
            if n > 0 {
                let t = self.rxUpOf(q);
                if t != 0 {
                    top = t;
                }
            }
            q = self.els[q].pslot;
            guard += 1;
        }
        // (once between two walks: what is told of under it meanwhile is
        // dirty itself)
        if top != 0 && self.rx[top].down != self.walks + 1 {
            self.rx[top].down = self.walks + 1;
            self.rxDirtyDown(top);
        }
    }

    /// a change at slot k, for rules with :has(+ …) or :has(~ …): the
    /// siblings before it, and before what it is in, are styled again
    fn rxHasSide(&mut self, k: usize) {
        if !self.rs.borrow().side {
            return;
        }
        let mut q = k;
        while q != 0 {
            let p = self.els[q].pslot;
            let sibs = self.prevSibs(q);
            for &s in sibs.iter() {
                if s != 0 {
                    self.rxDirtyDown(s);
                    self.rxTouchUp(s);
                }
            }
            q = p;
        }
    }

    /// the element whose whole subtree a change at or under slot q can
    /// style through a compound with :has() (RuleSet.ups): q, its parent
    /// when siblings are in it, 0 none
    fn rxUpOf(&self, q: usize) -> usize {
        let rs = self.rs.clone();
        let set = rs.borrow();
        let p = self.els[q].pslot;
        let n = set.ups.len();
        let mut out = 0;
        let mut i = 0;
        while i < n {
            let side = set.ups[i][4] == 1;
            if self.hasBits(q, &set.ups[i]) {
                if !side || p == 0 || p >= self.rx.len() {
                    out = q;
                } else {
                    return p;
                }
            } else if side && p != 0 && p < self.rx.len() {
                let mut j = 0;
                while j < self.rx[p].kids.len() {
                    let code = self.rx[p].kids[j];
                    j += 1;
                    if code % 4 == 1 {
                        continue;
                    }
                    if let Some(&ks) = self.slot.get(&(code / 4)) {
                        if self.hasBits(ks, &set.ups[i]) {
                            return p;
                        }
                    }
                }
            }
            i += 1;
        }
        out
    }

    fn hasBits(&self, at: usize, b: &Vec<i64>) -> bool {
        let mut i = 0;
        while i < 4 {
            if self.els[at].bits[i] & b[i] != b[i] {
                return false;
            }
            i += 1;
        }
        true
    }

    /// is the element of slot k :empty: 1 yes, 0 no, -1 when it is not in
    /// the tree
    fn emptyOf(&self, k: usize) -> i64 {
        if k == 0 || self.table.nodes[k].kind != 1 {
            return -1;
        }
        let mut c = self.table.nodes[k].first;
        while c > 0 {
            if self.table.nodes[c].kind == 1 || !self.table.nodes[c].data.is_empty() {
                return 0;
            }
            c = self.table.nodes[c].next;
        }
        1
    }

    /// slot k became :empty or is no more: it is styled again, and its
    /// siblings when a rule reads siblings
    fn rxEmptied(&mut self, k: usize) {
        if k == 0 || k >= self.rx.len() {
            return;
        }
        self.rx[k].dirty = true;
        self.rx[k].overOnly = false;
        self.rxHasUp(k);
        let p = self.els[k].pslot;
        if p == 0 || p >= self.rx.len() || !self.rs.borrow().sib {
            return;
        }
        let kids = self.rx[p].kids.clone();
        for &code in kids.iter() {
            if code % 4 != 1 {
                let ks = match self.slot.get(&(code / 4)) {
                    Some(&q) => q,
                    None => 0,
                };
                if ks != 0 {
                    self.rxDirtyDown(ks);
                }
            }
        }
    }

    /// the element over slot q, out of a shadow tree its host
    fn treeOver(&self, q: usize) -> usize {
        let p = self.els[q].pslot;
        if p != 0 {
            return p;
        }
        let u = self.table.nodes[q].up;
        if u != 0 && self.table.nodes[u].kind == 4 {
            return self.table.nodes[u].up;
        }
        0
    }

    fn rxTouchUp(&mut self, k: usize) {
        let t = self.rxTick;
        let mut q = k;
        let mut guard = 0;
        while q != 0 && guard < 100000 {
            self.rxEl(q);
            if self.rx[q].touch == t {
                break;
            }
            self.rx[q].touch = t;
            // (drawn in the slot that takes it)
            let sl = if self.shadows { self.treeSlotOf(q) } else { 0 };
            q = if sl != 0 { sl } else { self.treeOver(q) };
            guard += 1;
        }
    }

    /// m: what the running animations and transitions of an element give
    /// it now (webapi.js runs them): 1 while any run, then name and value
    fn rxOver(&mut self, f: &Vec<&str>) {
        let k = self.slotOf(num(f[1]));
        self.rxEl(k);
        let mut over: Vec<(usize, String)> = Vec::new();
        if !f[3].is_empty() {
            for d in f[3].split('\u{3}') {
                let p: Vec<&str> = d.split('\u{2}').collect();
                if p.len() > 1 {
                    over.push((self.tree.name(p[0]), p[1].to_string()));
                }
            }
        }
        let r = &mut self.rx[k];
        r.over = over;
        let on = f[2] == "1";
        r.overOnly = on && r.overOn && (!r.dirty || r.overOnly);
        r.overOn = on;
        r.dirty = true;
        self.rxTick += 1;
        self.rxTouchUp(k);
    }

    /// the style cs with the values its animations give it now, in the
    /// element's own style (written over each frame: none of a value or a
    /// style an animation went through is kept). What its children take
    /// from it changed: they are styled again.
    fn rxOverStyle(&mut self, at: usize, cs: usize) -> usize {
        let over = self.rx[at].over.clone();
        if over.is_empty() {
            return cs;
        }
        let mut out = self.tree.style(cs).copy();
        let mut below = self.rx[at].overCs == 0 || self.rx[at].cs != self.rx[at].overCs || self.rx[at].cs0 != cs;
        let was = if self.rx[at].overCs != 0 { self.tree.style(self.rx[at].overCs) } else { Rc::new(Cs::new()) };
        let mut i = 0;
        while i < over.len() {
            let n = over[i].0;
            let t = over[i].1.clone();
            let known = self.tree.known(&t);
            let v = if known >= 0 {
                known
            } else if (n < self.tree.inherited.len() && self.tree.inherited[n]) || n == self.tree.nDisplay {
                self.tree.value(&t)
            } else {
                while self.rx[at].overVal.len() <= i {
                    let id = self.tree.ownValue();
                    self.rx[at].overVal.push(id);
                }
                let id = self.rx[at].overVal[i];
                self.tree.values[id as usize] = t;
                id
            };
            out.set(n, v);
            if (n < self.tree.inherited.len() && self.tree.inherited[n] && was.get(n) != v) || (n == self.tree.nDisplay && was.get(n) != v) {
                below = true;
            }
            i += 1;
        }
        let tr = self.tree.text(out.get(self.tree.nTranslate));
        if tr.contains('%') {
            self.rxBoxOf(at);
            if self.tree.boxOf(&mut out) {
                self.tree.translatePct(&mut out, self.rxRootPx, self.rxVw, self.rxVh);
            }
        } else {
            out.tr = String::new();
        }
        // (another number when what its children take from it changed: what
        // is kept by the number of a parent's style is not theirs then)
        if below {
            self.rx[at].overCs = self.tree.ownStyle();
        }
        let id = self.rx[at].overCs;
        out.own = true;
        self.tree.styles[id] = Rc::new(out);
        id
    }

    /// the declarations an element's style is from (buildSpec), in
    /// `spec`; false when DomTree cannot style it (and why)
    fn rxSpec(&mut self, at: usize, id: i64, spec: &mut Cs) -> bool {
        let mut hits: Vec<usize> = Vec::new();
        let mut check: Vec<usize> = Vec::new();
        let mut miss: Vec<usize> = Vec::new();
        self.sibMiss.borrow_mut().clear();
        if self.scNo < 0 {
            self.tree.why = "shadow rules not told".to_string();
            return false;
        }
        if self.queryList(id, "", &mut hits, &mut check, &mut miss, true) == 0 {
            self.tree.why = "not told".to_string();
            return false;
        }
        if !check.is_empty() {
            let sel = self.rs.borrow().rules[check[0]].clone();
            self.tree.why = format!("selector for webapi.js{}", jsWhy(&sel));
            return false;
        }
        if !self.sibMiss.borrow().is_empty() {
            self.tree.why = self.sibMiss.borrow()[0].clone();
            return false;
        }
        let rs = self.rs.clone();
        let dset = rs.borrow();
        if dset.decls.len() != dset.rules.len() {
            self.tree.why = "no declarations".to_string();
            return false;
        }
        // (a box of its own for ::first-letter and the like: webapi.js's.
        // One of ::before and ::after without content is none, pseudoBox;
        // with content it is made once the element's own style is, rxBox:
        // Tailwind's `*, ::before, ::after` rules reach every element's)
        let pes = ["before", "after", "first-letter", "first-line"];
        // (P: a replaced element has no boxes of its own, nor an <svg>)
        let noPe = self.one || self.rx[at].flags.contains('P') || !self.els[at].html;
        for pe in pes.iter() {
            if noPe {
                break;
            }
            if !self.rs.borrow().pes.contains_key(*pe) {
                continue;
            }
            let mut ph: Vec<usize> = Vec::new();
            let mut pc: Vec<usize> = Vec::new();
            self.queryList(id, pe, &mut ph, &mut pc, &mut miss, true);
            let mut boxed = !pc.is_empty() || !self.sibMiss.borrow().is_empty();
            if *pe == "first-letter" || *pe == "first-line" {
                for &h in ph.iter() {
                    boxed = boxed || h >= dset.decls.len();
                }
                if boxed {
                    self.rxPe = format!("::{}", pe);
                    break;
                }
                if *pe == "first-letter" {
                    self.rxPl = ph;
                } else {
                    self.rxPn = ph;
                }
                continue;
            }
            let mut content = false;
            for &h in ph.iter() {
                if boxed || h >= dset.decls.len() {
                    boxed = true;
                    break;
                }
                let rd = &dset.decls[h];
                let mut j = 0;
                while j < rd.names.len() {
                    if rd.names[j] == self.tree.nContent && !rd.del[j] {
                        let t = self.tree.text(rd.vals[j]);
                        let c = t.trim();
                        if c != "none" && c != "normal" {
                            content = true;
                        }
                    }
                    j += 1;
                }
            }
            if boxed {
                // (its style is known all the same: only what it holds is
                // webapi.js's)
                self.rxPe = format!("::{}", pe);
                break;
            }
            if content && *pe == "before" {
                self.rxPb = ph;
            } else if content {
                self.rxPa = ph;
            }
        }
        for &h in hits.iter() {
            if h >= dset.decls.len() {
                self.tree.why = "rule without declarations".to_string();
                return false;
            }
        }
        let inl = if self.one { self.oneInl.clone() } else { self.rx[at].inline.clone() };
        // (elements with the same rules and inline style under the same
        // parent style have one style)
        self.innerOf(at);
        let mut key = self.csPcs.to_string();
        if self.scNo != 0 {
            key.push_str(&format!(":{}", self.scNo));
        }
        key.push_str(&self.innerKey);
        for &h in hits.iter() {
            key.push(',');
            key.push_str(&h.to_string());
        }
        for &(n, v, p) in inl.iter() {
            key.push_str(&format!(";{},{}{}", n, v, if p { "!" } else { "" }));
        }
        if !self.one {
            self.oneHint = self.treeHints(at);
            self.oneLow = !self.els[at].html;
        }
        if !self.oneHint.is_empty() {
            key.push_str(if self.oneLow { "<" } else { ">" });
            for &(n, v, _p) in self.oneHint.iter() {
                key.push_str(&format!(";{},{}", n, v));
            }
        }
        self.csHit = match self.csAt.get(&key) {
            Some(&c) => c,
            None => 0,
        };
        self.csKey = key;
        if self.csHit == 0 {
            self.rxDeclsOf(&hits, &inl, spec);
        }
        self.inner = Vec::new();
        true
    }

    /// the rules of the element in slot at are those of the tree it is in:
    /// until rxBack
    fn rxInto(&mut self, at: usize) {
        if self.scopeOf.is_empty() {
            return;
        }
        let root = self.treeRoot(at);
        if root == 0 {
            return;
        }
        self.pageRs = self.rs.clone();
        let n = match self.scopeOf.get(&root) {
            Some(&x) => x,
            None => -1,
        };
        self.scNo = n;
        self.ctxHost = self.table.nodes[root].up;
        if n >= 0 {
            self.rs = self.scopes.get(&n).unwrap().clone();
        }
    }

    fn rxBack(&mut self) {
        if self.scNo != 0 {
            self.rs = self.pageRs.clone();
            self.scNo = 0;
            self.ctxHost = 0;
        }
    }

    /// webapi.js innerHits: what the rules inside shadow trees give a host
    /// (:host) and an element a slot takes (::slotted), into inner
    fn innerOf(&mut self, at: usize) {
        self.inner = Vec::new();
        self.innerKey = String::new();
        if self.scopeOf.is_empty() {
            return;
        }
        let ctx = self.ctxHost;
        let sr = self.table.nodes[at].shadow;
        if sr > 0 {
            if let Some(&n) = self.scopeOf.get(&sr) {
                let set = self.scopes.get(&n).unwrap().clone();
                let rs = set.borrow();
                self.ctxHost = at;
                let mut i = 0;
                while i < rs.hosts.len() {
                    let h = rs.hosts[i];
                    i += 1;
                    let sel = rs.rules[h].clone();
                    if rs.flags[h] & 1 != 0 && h < rs.decls.len() && self.matchFrom(at, &sel, 0) {
                        self.innerPut(n, h, rs.decls[h].clone());
                    }
                }
                self.ctxHost = ctx;
            }
        }
        let p = self.els[at].pslot;
        if p != 0 && self.table.nodes[p].shadow > 0 {
            let sp = self.table.nodes[p].shadow;
            let slot = self.treeSlotOf(at);
            if slot != 0 {
                if let Some(&n) = self.scopeOf.get(&sp) {
                    let set = self.scopes.get(&n).unwrap().clone();
                    let rs = set.borrow();
                    let mut i = 0;
                    while i < rs.slotted.len() {
                        let h = rs.slotted[i];
                        i += 1;
                        if rs.flags[h] & 1 == 0 || h >= rs.decls.len() {
                            continue;
                        }
                        let sel = rs.rules[h].clone();
                        let mut ok = false;
                        for x in sel.parts[0].items.iter() {
                            if x.kind == K_PSEUDOEL {
                                for l in x.list.iter() {
                                    if self.matchOuter(at, l, 0) {
                                        ok = true;
                                    }
                                }
                            }
                        }
                        if ok {
                            self.ctxHost = p;
                            ok = self.matchFrom(slot, &sel, 0);
                            self.ctxHost = ctx;
                        }
                        if ok {
                            self.innerPut(n, h, rs.decls[h].clone());
                        }
                    }
                }
            }
        }
    }

    fn innerPut(&mut self, n: i64, h: usize, d: Rc<RuleDecl>) {
        self.innerKey.push_str(&format!("i{}.{}", n, h));
        let mut p = self.inner.len();
        while p > 0 {
            let q = self.inner[p - 1].clone();
            if q.s0 < d.s0 || (q.s0 == d.s0 && (q.s1 < d.s1 || (q.s1 == d.s1 && q.s2 <= d.s2))) {
                break;
            }
            p -= 1;
        }
        self.inner.insert(p, d);
    }

    /// the slot in the shadow tree of its parent that takes slot k, 0 none
    fn treeSlotOf(&self, k: usize) -> usize {
        let p = self.table.nodes[k].up;
        if p == 0 || self.table.nodes[p].shadow == 0 {
            return 0;
        }
        let r = self.table.nodes[p].shadow;
        let name = self.treeSlotName(k, "slot");
        let mut c = self.table.after(r, r, false);
        while c > 0 && !(self.treeIsSlot(c) && self.treeSlotName(c, "name") == name) {
            c = self.table.after(r, c, false);
        }
        c
    }

    /// w: the rule set of a shadow tree
    fn treeScope(&mut self, root: i64, n: i64) {
        let k = match self.slot.get(&root) {
            Some(&x) => x,
            None => 0,
        };
        if !self.scopes.contains_key(&n) {
            self.session = -1;
            return;
        }
        if k == 0 {
            return;
        }
        self.scopeOf.insert(k, n);
        let h = self.table.nodes[k].up;
        if h != 0 {
            self.rxTick += 1;
            self.rxTouchUp(h);
            self.rxDirtyDown(h);
        }
    }

    /// the rules of the set just made that are for a host or for slotted
    /// elements
    fn setScoped(&mut self) {
        let n = self.rs.borrow().rules.len();
        let mut i = 0;
        while i < n {
            let sel = self.rs.borrow().rules[i].clone();
            let mut host = false;
            let mut slotted = false;
            if !sel.parts.is_empty() {
                for x in sel.parts[0].items.iter() {
                    if x.kind == K_PSEUDO && x.pc == P_HOST {
                        host = true;
                    }
                    if x.kind == K_PSEUDOEL {
                        slotted = x.v == "slotted";
                        host = false;
                    }
                }
            }
            if slotted {
                self.rs.borrow_mut().slotted.push(i);
            } else if host {
                self.rs.borrow_mut().hosts.push(i);
            }
            i += 1;
        }
    }

    /// a change at slot k that selectors see, in a shadow tree whose rules
    /// look at siblings or under elements: all of it styled again
    fn scopeDirty(&mut self, k: usize) {
        if self.scopeOf.is_empty() {
            return;
        }
        let r = self.treeRoot(k);
        if r == 0 {
            return;
        }
        let wide = match self.scopeOf.get(&r) {
            Some(&n) => {
                let set = self.scopes.get(&n).unwrap().clone();
                let rs = set.borrow();
                rs.sib || rs.has
            }
            None => true,
        };
        if wide {
            let h = self.table.nodes[r].up;
            self.rxTouchUp(h);
            self.rxDirtyDown(h);
        }
    }

    /// what the host in slot h and the slots in its shadow tree draw
    fn treeReflat(&mut self, h: usize) {
        if h == 0 || self.table.nodes[h].kind != 1 {
            return;
        }
        self.flatKidsOf(h);
        let r = self.table.nodes[h].shadow;
        if r == 0 {
            return;
        }
        let mut c = self.table.after(r, r, false);
        while c > 0 {
            if self.treeIsSlot(c) {
                self.flatKidsOf(c);
            }
            c = self.table.after(r, c, false);
        }
    }

    fn flatKidsOf(&mut self, k: usize) {
        let mut kids: Vec<i64> = Vec::new();
        let l = self.treeFlat(k);
        for &c in l.iter() {
            let id = self.ids[c];
            if self.table.nodes[c].kind == 1 {
                kids.push(id * 4 + (if self.table.nodes[c].hole { 2 } else { 0 }));
            } else {
                kids.push(id * 4 + 1);
            }
        }
        self.rxEl(k);
        if self.rx[k].kids != kids {
            self.rx[k].patchOk = false;
            self.rx[k].patch = Vec::new();
            self.rx[k].holeBad = false;
            self.rx[k].kids = kids;
            self.rxTouchUp(k);
            self.rxDirtyDown(k);
            for &c in l.iter() {
                self.rxDirtyDown(c);
            }
        }
    }

    /// the declarations of the rules in hits and the inline ones, as the
    /// cascade has them, into spec
    fn rxDeclsOf(&mut self, hits: &Vec<usize>, inl: &Vec<(usize, i64, bool)>, spec: &mut Cs) {
        let rs = self.rs.clone();
        let dset = rs.borrow();
        // (in the cascade's order, buildSpec's sort)
        let mut order: Vec<usize> = Vec::new();
        for &h in hits.iter() {
            let mut p = order.len();
            while p > 0 && rankAfter(&dset.decls[order[p - 1]], &dset.decls[h], order[p - 1], h) {
                p -= 1;
            }
            order.insert(p, h);
        }
        let mut imp: Vec<i64> = Vec::new();
        // (what attributes stand for: under the author's rules, an SVG
        // element's under all, as presentationalHints has it)
        // (what comes from inside a shadow tree: under the page's rules)
        let mut all: Vec<Rc<RuleDecl>> = Vec::new();
        let inner = self.inner.clone();
        let mut low = !inner.is_empty();
        for &h in order.iter() {
            if low && !dset.decls[h].ua {
                low = false;
                for x in inner.iter() {
                    all.push(x.clone());
                }
            }
            all.push(dset.decls[h].clone());
        }
        if low {
            for x in inner.iter() {
                all.push(x.clone());
            }
        }
        let mut hint = !self.oneHint.is_empty();
        if hint && self.oneLow {
            self.rxHints(spec);
            hint = false;
        }
        for rd in all.iter() {
            if hint && !rd.ua {
                self.rxHints(spec);
                hint = false;
            }
            let mut j = 0;
            while j < rd.names.len() {
                let n = rd.names[j];
                if rd.del[j] {
                    spec.del(n);
                } else {
                    self.tree.put(spec, n, rd.vals[j]);
                }
                j += 1;
            }
        }
        if hint {
            self.rxHints(spec);
        }
        for &(n, v, _p) in inl.iter() {
            if n < imp.len() && imp[n] != 0 {
                continue;
            }
            self.tree.put(spec, n, v);
        }
        for rd in all.iter() {
            let mut j = 0;
            while j < rd.names.len() {
                if rd.imp[j] && rd.del[j] {
                    spec.del(rd.names[j]);
                } else if rd.imp[j] {
                    let n = rd.names[j];
                    self.tree.put(spec, n, rd.vals[j]);
                    while imp.len() <= n {
                        imp.push(0);
                    }
                    imp[n] = if rd.ua { 1 } else { 2 };
                }
                j += 1;
            }
        }
        for &(n, v, p) in inl.iter() {
            if p {
                self.tree.put(spec, n, v);
            }
        }
    }

    /// the computed style of a box of the element's own (::before …) from
    /// the rules in hits, under its style cs (0: DomTree cannot style it)
    fn rxPeStyle(&mut self, hits: &Vec<usize>, cs: usize) -> usize {
        let mut spec = Cs::new();
        let none: Vec<(usize, i64, bool)> = Vec::new();
        self.oneHint = Vec::new();
        self.rxDeclsOf(hits, &none, &mut spec);
        self.tree.bad = false;
        let ps = self.tree.compute(&spec, cs, false, self.rxRootPx, self.rxVw, self.rxVh);
        if self.tree.bad {
            return 0;
        }
        ps
    }

    /// webapi.js pseudoBox: the ::before or ::after box (its JSON) of the
    /// element in slot at, of computed style cs, from the rules in hits;
    /// "" none, "!" one left to webapi.js. One whose text depends on what
    /// came before it in the page is made in the walk's order (rxCount):
    /// its style in boxS.
    fn rxBox(&mut self, at: usize, hits: &Vec<usize>, pe: &str, cs: usize) -> String {
        self.boxS = 0;
        if hits.is_empty() {
            return String::new();
        }
        if self.els[at].parent == 0 || self.rx[at].flags.contains('L') {
            return String::new();
        }
        let mut spec = Cs::new();
        let none: Vec<(usize, i64, bool)> = Vec::new();
        self.oneHint = Vec::new();
        self.rxDeclsOf(hits, &none, &mut spec);
        let ct = self.tree.text(spec.get(self.tree.nContent));
        let ct0 = ct.trim();
        if spec.get(self.tree.nContent) < 0 || ct0 == "none" || ct0 == "normal" {
            return String::new();
        }
        let ps = self.rxPeStyle(hits, cs);
        if ps == 0 {
            return if self.tree.why == "transform %" { "!transform %".to_string() } else { "!style".to_string() };
        }
        let c = self.tree.style(ps);
        let d = self.tree.text(c.get(self.tree.nDisplay));
        let content = self.tree.text(c.get(self.tree.nContent)).trim().to_string();
        if d == "none" || content.is_empty() || content == "none" || content == "normal" {
            return String::new();
        }
        let pieces = content_pieces(&content);
        let mut cts = counts(&pieces);
        for &n in [self.tree.nCounterReset, self.tree.nCounterIncrement].iter() {
            let v = c.get(n);
            if v >= 0 && self.tree.values[v as usize] != "none" {
                cts = true;
            }
        }
        if cts {
            // (the page's walk alone goes past all that counts)
            if self.els[self.rxRootAt].parent != 0 {
                return "!counter".to_string();
            }
            self.ctrUsed = true;
            self.boxS = ps;
            return String::new();
        }
        let text = self.rxBoxText(at, &pieces, ps);
        self.rxBoxJson(at, pe, ps, cs, &text)
    }

    /// the text of a box's content
    fn rxBoxText(&mut self, at: usize, pieces: &Vec<Piece>, ps: usize) -> String {
        let id = self.rxIdOf(at);
        let mut out = String::new();
        for p in pieces.iter() {
            if p.kind == 0 {
                out.push_str(&p.text);
            } else if p.kind == 1 {
                let n = if self.els[at].html { p.text.to_lowercase() } else { p.text.clone() };
                self.attrRead.insert(p.text.to_lowercase(), true);
                if let Some(v) = self.els[at].attr(&n) {
                    out.push_str(v);
                }
            } else if p.kind == 2 {
                let t = self.ctr.one(&p.text, &p.style, id);
                out.push_str(&t);
            } else if p.kind == 3 {
                let t = self.ctr.all(&p.text, &p.sep, &p.style, id);
                out.push_str(&t);
            } else {
                let c = self.tree.style(ps);
                let q = self.svgValue(&c, "quotes");
                let t = quote_mark(&mut self.ctr, p.kind, &q);
                out.push_str(&t);
            }
        }
        out
    }

    /// what a style writes of itself under the one it inherits from: names
    /// and values, side by side
    fn rxStyleOwn(&self, ps: usize, cs: usize, calc: bool, names: &mut Vec<String>, vals: &mut Vec<String>) {
        let c = self.tree.style(ps);
        let p = self.tree.style(cs);
        for &n in c.order.iter() {
            let v = c.vals[n];
            if v < 0 || n == self.tree.nContent {
                continue;
            }
            if self.tree.inherited[n] {
                if p.get(n) == v {
                    continue;
                }
            } else if self.tree.initial[n] == v {
                continue;
            }
            let t = self.tree.values[v as usize].clone();
            names.push(self.tree.names[n].clone());
            vals.push(if calc && t.starts_with("calc(") { flat_calc(&t) } else { t });
        }
    }

    /// a ::before or ::after box of style ps and its text, as JSON
    fn rxBoxJson(&mut self, at: usize, pe: &str, ps: usize, cs: usize, text: &str) -> String {
        let mut names: Vec<String> = Vec::new();
        let mut vals: Vec<String> = Vec::new();
        self.rxStyleOwn(ps, cs, true, &mut names, &mut vals);
        if !names.contains(&"display".to_string()) {
            names.push("display".to_string());
            vals.push("inline".to_string());
        }
        let c = self.tree.style(ps);
        let mut tag = "span";
        let mut a = String::new();
        if text.is_empty() {
            if !mask_known(&self.tree.text(c.get(self.tree.nMask))) || !mask_known(&self.tree.text(c.get(self.tree.nWebkitMask))) {
                return "!mask".to_string();
            }
            let bg = self.svgValue(&c, "background-color");
            let rgb = self.tree.rgba(&bg);
            if !mask_background(&mut names, &mut vals, &rgb) {
                let col = self.tree.text(c.get(self.tree.nColor));
                let pic = border_picture(&mut names, &mut vals, &col);
                if !pic.is_empty() {
                    tag = "img";
                    a = format!(",\"a\":{{\"src\":{}}}", JsonValue::quote(&pic));
                }
            }
        }
        let id = format!("{}{}", self.rxIdOf(at), pe);
        let mut out = format!("{{\"i\":\"{}\",\"t\":\"{}\",\"pe\":1{},\"s\":{{", id, tag, a);
        let mut i = 0;
        while i < names.len() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&JsonValue::quote(&names[i]));
            out.push(':');
            out.push_str(&JsonValue::quote(&vals[i]));
            i += 1;
        }
        out.push('}');
        if !text.is_empty() {
            out.push_str(",\"c\":[");
            if text.contains('\n') && self.tree.text(c.get(self.tree.nWhiteSpace)) == "pre-line" {
                let mut first = true;
                for n in pre_line(&format!("{}t", id), text).iter() {
                    if !first {
                        out.push(',');
                    }
                    first = false;
                    out.push_str(&n.borrow().toJson());
                }
            } else {
                out.push_str(&format!("{{\"i\":\"{}t\",\"x\":{}}}", id, JsonValue::quote(text)));
            }
            out.push(']');
        }
        out.push('}');
        out
    }

    /// the counters of the page in the order it is painted (ctrApply,
    /// ctrLeave), and the texts of the boxes that show them; whether any of
    /// those under slot at changed
    fn rxCount(&mut self, at: usize, owner: i64) -> bool {
        let st = self.rx[at].state;
        let cs = self.rx[at].cs;
        if st == 2 || st == 0 || cs == 0 || !self.els[at].html {
            return false;
        }
        let id = self.rxIdOf(at);
        let c = self.tree.style(cs);
        let mut reset = self.tree.text(c.get(self.tree.nCounterReset));
        let mut inc = self.tree.text(c.get(self.tree.nCounterIncrement));
        let t = self.els[at].tag.clone();
        // (CSS Lists 4.4: the lists reset list-item, an <ol> to start - 1,
        // and a list item adds 1 to it)
        if (t == "ol" || t == "ul" || t == "menu") && !has_word(&reset, "list-item") {
            let mut n = 0.0;
            if t == "ol" {
                if let Some(v) = self.els[at].attr("start") {
                    let s = parse_int(v);
                    n = if is_nan(s) || s == 0.0 { 0.0 } else { s - 1.0 };
                }
            }
            if reset == "none" {
                reset = String::new();
            }
            reset = format!("{} list-item {}", reset, js_num(n));
        }
        if self.tree.text(c.get(self.tree.nDisplay)) == "list-item" && !has_word(&inc, "list-item") {
            if inc == "none" {
                inc = String::new();
            }
            inc = format!("{} list-item 1", inc);
        }
        self.ctr.apply(&reset, &inc, owner);
        let mut changed = false;
        if st == 1 {
            let pbs = self.rx[at].pbs;
            if pbs != 0 && self.rxCountBox(at, id, pbs, true) {
                changed = true;
            }
            let codes = self.rx[at].order.clone();
            for &code in codes.iter() {
                if code % 4 != 1 {
                    let ks = self.slotOf(code / 4);
                    if ks < self.rx.len() && self.rxCount(ks, id) {
                        changed = true;
                    }
                }
            }
            let pas = self.rx[at].pas;
            if pas != 0 && self.rxCountBox(at, id, pas, false) {
                changed = true;
            }
        }
        self.ctr.leave(id);
        if changed {
            self.rx[at].fresh = true;
        }
        changed
    }

    fn rxCountBox(&mut self, at: usize, id: i64, ps: usize, before: bool) -> bool {
        let c = self.tree.style(ps);
        let reset = self.tree.text(c.get(self.tree.nCounterReset));
        let inc = self.tree.text(c.get(self.tree.nCounterIncrement));
        self.ctr.apply(&reset, &inc, id);
        let pieces = content_pieces(&self.tree.text(c.get(self.tree.nContent)));
        let text = self.rxBoxText(at, &pieces, ps);
        let cs = self.rx[at].cs;
        let mut j = self.rxBoxJson(at, if before { "pb" } else { "pa" }, ps, cs, &text);
        if j.starts_with('!') {
            j = String::new();
        }
        let r = &mut self.rx[at];
        if before {
            if r.pb == j {
                return false;
            }
            r.pb = j;
        } else {
            if r.pa == j {
                return false;
            }
            r.pa = j;
        }
        true
    }

    /// webapi.js insideMarker: a list item's marker inside it, its first
    /// box ("" none)
    fn rxMarker(&mut self, at: usize, c: &Rc<Cs>) -> String {
        if self.tree.text(c.get(self.tree.nDisplay)) != "list-item" || self.tree.text(c.get(self.tree.nListPos)) != "inside" {
            return String::new();
        }
        let mut ty = self.tree.text(c.get(self.tree.nListType));
        if ty.is_empty() {
            ty = "disc".to_string();
        }
        if ty == "none" {
            return String::new();
        }
        let id = self.rxIdOf(at);
        let sym = match ty.as_str() {
            "disc" => "\u{2022}",
            "circle" => "\u{25e6}",
            "square" => "\u{25aa}",
            _ => "",
        };
        if !sym.is_empty() {
            let f = parse_float(&self.tree.text(c.get(self.tree.nFontSize)));
            let w = crate::dom_tree::js_round((if is_nan(f) || f == 0.0 { 16.0 } else { f }) * 1.3 + 2.0);
            return format!("{{\"i\":\"{}pm\",\"t\":\"span\",\"pe\":1,\"s\":{{\"display\":\"inline-block\",\"width\":\"{}px\"}},\"c\":[{{\"i\":\"{}pmt\",\"x\":\"{}\"}}]}}", id, js_num(w), id, sym);
        }
        let n = self.rx[at].item;
        let t = match ty.as_str() {
            "lower-alpha" | "lower-latin" => letter(96 + n),
            "upper-alpha" | "upper-latin" => letter(64 + n),
            "lower-roman" | "upper-roman" => crate::box_text::fmt_counter(n, &ty),
            _ => n.to_string(),
        };
        format!("{{\"i\":\"{}pm\",\"t\":\"span\",\"pe\":1,\"s\":{{\"display\":\"inline\"}},\"c\":[{{\"i\":\"{}pmt\",\"x\":{}}}]}}", id, id, JsonValue::quote(&format!("{}. ", t)))
    }

    /// webapi.js firstLetter: the ::first-letter (or ::first-line) box of
    /// the element in slot at, among its children codes: the place of the
    /// child it comes of (-1 none), the box and what is left of the text;
    /// keep: the child stays after it
    fn rxFirst(&mut self, at: usize, codes: &Vec<i64>, line: bool, keep: &mut bool, out: &mut Vec<Rc<RefCell<JsonValue>>>) -> i64 {
        let ps = if line { self.rx[at].pns } else { self.rx[at].pls };
        let cs = self.rx[at].cs;
        if ps == 0 {
            return -1;
        }
        let c = self.tree.style(cs);
        let d = self.tree.text(c.get(self.tree.nDisplay));
        if !(d == "block" || d == "inline-block" || d == "list-item" || d == "table-cell" || d == "table-caption" || d == "flow-root") {
            return -1;
        }
        let id = self.rxIdOf(at);
        let mut i = 0;
        let mut t = String::new();
        let mut found = false;
        while i < codes.len() && !found {
            let kid = codes[i] / 4;
            if codes[i] % 4 == 1 {
                if let Some(s) = self.texts.get(&kid) {
                    if !no_text(s) {
                        t = s.clone();
                        found = true;
                        continue;
                    }
                }
                i += 1;
                continue;
            }
            let ks = self.slotOf(kid);
            let kc = self.tree.style(self.rx[ks].cs);
            let kd = self.tree.text(kc.get(self.tree.nDisplay));
            let pos = self.tree.text(kc.get(self.tree.nPosition));
            let fl = self.tree.text(kc.get(self.tree.nFloat));
            if kd == "none" || pos == "absolute" || pos == "fixed" || (!fl.is_empty() && fl != "none") {
                i += 1;
                continue;
            }
            // (a line that starts with an inline box: a zero-width space
            // before it)
            if line && (kd.is_empty() || kd.starts_with("inline")) {
                t = "\u{200b}".to_string();
                found = true;
                *keep = true;
                continue;
            }
            return -1;
        }
        if !found {
            return -1;
        }
        let m = if *keep { t.clone() } else { first_part(&t, line, &self.tree.text(c.get(self.tree.nWhiteSpace))) };
        if m.is_empty() {
            return -1;
        }
        let mut names: Vec<String> = Vec::new();
        let mut vals: Vec<String> = Vec::new();
        self.rxStyleOwn(ps, cs, false, &mut names, &mut vals);
        st_del(&mut names, &mut vals, "display");
        let fl = self.tree.text(self.tree.styles[ps].get(self.tree.nFloat));
        let block = !line && !fl.is_empty() && fl != "none";
        if line {
            st_del(&mut names, &mut vals, "float");
        }
        let b = box_node(JsonValue::mkStr(format!("{}pl", id)), "span", if block { "block" } else { "inline" }, vec![crate::box_text::text_node(format!("{}plt", id), m.clone())]);
        let s = b.borrow().get("s");
        let mut j = 0;
        while j < names.len() {
            s.borrow_mut().put(&names[j], JsonValue::mkStr(vals[j].clone()));
            j += 1;
        }
        b.borrow_mut().put("pe", JsonValue::mkInt(1));
        // (the same node for the same box)
        let bt = b.borrow().toJson();
        if let Some(n) = self.rxJson(&bt) {
            out.push(n);
        }
        if !*keep && m.len() < t.len() {
            let rest = format!("{{\"i\":{},\"x\":{}}}", codes[i] / 4, JsonValue::quote(&t[m.len()..]));
            if let Some(n) = self.rxJson(&rest) {
                out.push(n);
            }
        }
        i as i64
    }

    fn rxHints(&mut self, spec: &mut Cs) {
        let hs = self.oneHint.clone();
        for &(n, v, _p) in hs.iter() {
            self.tree.put(spec, n, v);
        }
    }

    /// the computed style of the element in slot at under parent style
    /// pcs (0 none, the root); 0 when DomTree cannot style it
    fn rxStyle(&mut self, at: usize, id: i64, pcs: usize) -> usize {
        let mut spec = Cs::new();
        self.rxPe = String::new();
        self.rxPb = Vec::new();
        self.rxPa = Vec::new();
        self.rxPl = Vec::new();
        self.rxPn = Vec::new();
        let root = self.els[at].parent == 0;
        let of = [self.rxEpoch as f64, self.cur as f64, self.rxVw, self.rxVh, self.rxRootPx];
        let mut same = self.csOf.len() == 5 && !root;
        let mut i = 0;
        while same && i < 5 {
            same = self.csOf[i] == of[i];
            i += 1;
        }
        if !same {
            self.csAt = HashMap::new();
            self.csOf = Vec::new();
            for &v in of.iter() {
                self.csOf.push(v);
            }
        }
        self.csPcs = pcs;
        if !self.rxSpec(at, id, &mut spec) {
            return 0;
        }
        self.rxBoxOf(at);
        if self.csHit != 0 {
            return self.csHit;
        }
        self.tree.bad = false;
        let cs = self.tree.compute(&spec, pcs, root, self.rxRootPx, self.rxVw, self.rxVh);
        if self.tree.bad || cs == 0 {
            return 0;
        }
        if root {
            self.rxRootPx = self.tree.styles[cs].fontPx;
        } else if !self.tree.styles[cs].pct {
            let key = self.csKey.clone();
            self.csAt.insert(key, cs);
        }
        cs
    }

    fn rxBoxOf(&mut self, at: usize) {
        let has = at < self.rx.len();
        self.tree.boxW = if has { self.rx[at].bw } else { -1.0 };
        self.tree.boxH = if has { self.rx[at].bh } else { -1.0 };
    }

    /// rxStyle for a hole: with its inline style and its hints, i
    fn rxHoleStyle(&mut self, at: usize, id: i64, pcs: usize) -> usize {
        self.rxInto(at);
        if !self.rx[at].own {
            let c0 = self.rxStyle(at, id, pcs);
            self.rxBack();
            return c0;
        }
        self.oneInl = self.rx[at].inline.clone();
        self.oneHint = self.treeHints(at);
        self.oneLow = !self.els[at].html;
        self.one = true;
        let cs = self.rxStyle(at, id, pcs);
        self.one = false;
        self.rxBack();
        cs
    }

    /// rxStyle for an element whose inline transform or opacity alone
    /// changed (RxEl.patch): its last style cs with the new values, when
    /// the old ones were what won the cascade and the new ones need no
    /// more than the element's own font size; 0 when not so
    fn rxPatch(&mut self, at: usize, cs: usize) -> usize {
        let old = self.tree.style(cs);
        let nT = self.tree.name("transform");
        let nO = self.tree.name("opacity");
        let ctx = Ctx::new(old.fontPx, self.rxRootPx, self.rxVw / 100.0, self.rxVh / 100.0);
        let pc = self.tree.style(self.rx[at].pcs);
        let hasP = self.rx[at].pcs != 0;
        let mut out = old.copy();
        let ps = self.rx[at].patch.clone();
        for &(n, a, b) in ps.iter() {
            if n != nT && n != nO {
                return 0;
            }
            let at0 = self.tree.text(a);
            let bt = self.tree.text(b);
            if !rx_patchable(&at0) || !rx_patchable(&bt) {
                return 0;
            }
            self.tree.bad = false;
            let ca = self.tree.computeValue(n, &at0, &ctx, &pc, hasP);
            if self.tree.bad || old.get(n) < 0 || self.tree.text(old.get(n)) != ca {
                return 0;
            }
            let cb = self.tree.computeValue(n, &bt, &ctx, &pc, hasP);
            if self.tree.bad {
                return 0;
            }
            let vid = self.tree.value(&cb);
            // (to or from the initial value the node gains or loses the
            // member: built whole)
            if vid == self.tree.initial[n] {
                return 0;
            }
            out.set(n, vid);
        }
        self.tree.intern(out)
    }

    /// whether DomTree draws an element of computed style cs as webapi.js
    /// would (the parts of renderNode it does)
    fn rxDrawable(&mut self, cs: usize, over: bool) -> bool {
        let c = self.tree.style(cs);
        let d = self.tree.text(c.get(self.tree.nDisplay));
        if !(d == "block" || d == "inline" || d == "inline-block" || d == "flex" || d == "inline-flex" || d == "grid" || d == "inline-grid" || d == "flow-root" || d == "list-item" || d == "-webkit-box" || d == "-webkit-inline-box" || d == "none" || d == "contents" || d.starts_with("table") || d == "inline-table") {
            self.tree.why = format!("display {}", d);
            return false;
        }
        if d == "none" {
            return true;
        }
        if self.tree.oneTransform(&c) == "%" {
            self.tree.why = "transform %".to_string();
            return false;
        }
        let none_or_absent = [self.tree.nCounterReset, self.tree.nCounterIncrement, self.tree.nMask, self.tree.nWebkitMask, self.tree.nAnimation, self.tree.nAnimationName];
        let page = self.els[self.rxRootAt].parent == 0;
        for &n in none_or_absent.iter() {
            // (webapi.js told what its animations give it, m)
            if over && (n == self.tree.nAnimation || n == self.tree.nAnimationName) {
                continue;
            }
            let v = c.get(n);
            if page && (n == self.tree.nCounterReset || n == self.tree.nCounterIncrement) {
                continue;
            }
            if (n == self.tree.nMask || n == self.tree.nWebkitMask) && mask_known(&self.tree.text(v)) {
                continue;
            }
            if v >= 0 && self.tree.values[v as usize] != "none" {
                self.tree.why = format!("property {}", self.tree.names[n]);
                return false;
            }
        }
        true
    }

    /// Phase A of a walk: styles (and whether DomTree draws it) of the
    /// element in slot at under parent style pcs, and all under it that
    /// changed. 1 a node, 2 nothing (display: none), 3 a hole (webapi.js
    /// renders it). The holes to render again go to rxHoles with their
    /// parent's style.
    fn rxA(&mut self, at: usize, pcs: usize, force: bool) -> i64 {
        self.rxEl(at);
        let id = self.rxIdOf(at);
        // (nothing in it or under it changed since the last walk, under the
        // same parent style: what that walk found holds, its holes too)
        {
            let r = &self.rx[at];
            if !force && !r.dirty && r.pcs == pcs && r.ep == self.rxEp && r.state != 0 && r.walked == r.touch && r.complete {
                return r.state;
            }
        }
        let again = force || self.rx[at].dirty || self.rx[at].pcs != pcs || self.rx[at].ep != self.rxEp || self.rx[at].state == 0;
        let samePcs = self.rx[at].pcs == pcs;
        let sameEp = self.rx[at].ep == self.rxEp;
        let moved = self.rx[at].walked != self.rx[at].touch;
        self.rx[at].walked = self.rx[at].touch;
        self.rx[at].fresh = true;
        self.rx[at].complete = false;
        let mut cs = self.rx[at].cs;
        // (an <svg> with something in it changed: tried again; not while
        // webapi.js has yet to draw it, as a walk given up leaves it)
        if !again && self.rx[at].why.starts_with("svg: ") && (self.rx[at].got || moved) {
            self.rx[at].why = String::new();
        }
        if again {
            self.rx[at].dirty = false;
            self.rx[at].pcs = pcs;
            self.rx[at].ep = self.rxEp;
            self.rx[at].why = String::new();
            // (only inline values G set, under the same parent style and
            // rules: the last style with those values)
            let pc0 = self.rx[at].cs;
            let canPatch = !force && !self.rx[at].overOn && self.rx[at].patchOk && !self.rx[at].patch.is_empty() && self.rx[at].state == 1 && pc0 != 0 && samePcs && sameEp && !self.rx[at].pe && self.rx[at].cut == 0;
            let mut pcsx: usize = 0;
            if canPatch {
                pcsx = self.rxPatch(at, pc0);
            }
            // (only what its animations give it moved on: its own style holds)
            let onlyOver = pcsx == 0 && !force && self.rx[at].overOnly && self.rx[at].cs0 != 0 && samePcs && sameEp && self.rx[at].state == 1 && !self.rx[at].pe;
            self.rx[at].overOnly = false;
            self.rx[at].patched = Vec::new();
            if pcsx != 0 {
                let ps = self.rx[at].patch.clone();
                for &(n, _a, _b) in ps.iter() {
                    self.rx[at].patched.push(n);
                }
            }
            self.rx[at].patch = Vec::new();
            self.rx[at].patchOk = true;
            self.rxInto(at);
            cs = if pcsx != 0 { pcsx } else if onlyOver { self.rx[at].cs0 } else if self.rx[at].told { self.rxStyle(at, id, pcs) } else { 0 };
            if onlyOver {
                self.rxPe = String::new();
                self.rxPb = Vec::new();
                self.rxPa = Vec::new();
                self.rxPl = Vec::new();
                self.rxPn = Vec::new();
            }
            // (one with a pseudo-element box: an inline is not told apart
            // from one holding a block)
            let mut pe = if pcsx != 0 { String::new() } else { self.rxPe.clone() };
            if pcsx == 0 {
                let any = !(self.rxPb.is_empty() && self.rxPa.is_empty() && self.rxPl.is_empty() && self.rxPn.is_empty());
                let r = &mut self.rx[at];
                r.pb = String::new();
                r.pa = String::new();
                r.pbs = 0;
                r.pas = 0;
                r.pls = 0;
                r.pns = 0;
                r.pe = any;
            }
            if pcsx == 0 && cs != 0 && pe.is_empty() && self.tree.text(self.tree.styles[cs].get(self.tree.nDisplay)) != "none" {
                let hb = self.rxPb.clone();
                let ha = self.rxPa.clone();
                let b = self.rxBox(at, &hb, "pb", cs);
                let bs = self.boxS;
                let a = self.rxBox(at, &ha, "pa", cs);
                let bas = self.boxS;
                let hl = self.rxPl.clone();
                let hn = self.rxPn.clone();
                let ls = if hl.is_empty() { 0 } else { self.rxPeStyle(&hl, cs) };
                let ns = if hn.is_empty() { 0 } else { self.rxPeStyle(&hn, cs) };
                if b.starts_with('!') {
                    pe = format!("::before {}", &b[1..]);
                } else if a.starts_with('!') {
                    pe = format!("::after {}", &a[1..]);
                } else if (!hl.is_empty() && ls == 0) || (!hn.is_empty() && ns == 0) {
                    pe = "::first-letter style".to_string();
                } else {
                    self.rx[at].pbs = bs;
                    self.rx[at].pas = bas;
                    self.rx[at].pls = ls;
                    self.rx[at].pns = ns;
                    self.rx[at].pb = b;
                    self.rx[at].pa = a;
                }
            }
            self.rxBack();
            self.rx[at].base = 0;
            // (transitions run, and its own style changed: webapi.js finds
            // what they go to now)
            let was0 = self.rx[at].cs0;
            let turned = cs != 0 && self.rxTurns(at, cs);
            let from = if self.rx[at].byJs { 0 } else { was0 };
            let over = self.rx[at].overOn && !turned;
            let cs0 = cs;
            if cs != 0 && over {
                cs = self.rxOverStyle(at, cs);
            }
            self.rx[at].cs0 = cs0;
            self.rx[at].cut = 0;
            if cs != 0 && self.tree.text(self.tree.styles[cs].get(self.tree.nDisplay)) == "table-cell" {
                cs = self.rxCell(at, cs);
            }
            self.rx[at].cs = cs;
            if cs == 0 {
                let w = if self.rx[at].told { self.tree.why.clone() } else { "not described".to_string() };
                self.rx[at].why = w;
            } else if turned {
                // (from one style to another: webapi.js runs the transitions
                // from the one drawn here, base)
                self.rx[at].why = "transition".to_string();
                self.rx[at].base = from;
            } else if !self.rxDrawable(cs, over) {
                let w = self.tree.why.clone();
                self.rx[at].why = w;
            } else if !pe.is_empty() && self.tree.text(self.tree.styles[cs].get(self.tree.nDisplay)) != "none" {
                self.rx[at].why = pe;
            }
        }
        let svgRoot = !self.els[at].html && self.els[at].tag == "svg";
        if cs != 0 && svgRoot && self.rx[at].why.is_empty() && self.tree.text(self.tree.styles[cs].get(self.tree.nDisplay)) != "none" {
            self.svgBad = String::new();
            self.rxBases = Vec::new();
            self.svgPct = false;
            self.svgCs = cs;
            let t = self.rxSvg(at, cs, at);
            let tx = self.svgTexts(at, id, cs);
            if self.svgBad.is_empty() {
                self.rx[at].svg = t;
                self.rx[at].svgT = tx;
            } else {
                // (tried again once something in it changed)
                let w = self.svgBad.clone();
                self.rx[at].why = if w == "box" { "svg box".to_string() } else { format!("svg: {}", w) };
                self.rx[at].svgFrom = self.rxBases.clone();
                self.rxByJs(at);
            }
        }
        if cs == 0 || !self.rx[at].why.is_empty() {
            self.rx[at].byJs = true;
            self.rx[at].state = 3;
            self.rx[at].got = false;
            self.rxHoles.push((id, pcs));
            if at == self.rxRootAt {
                self.rxBases = self.rx[at].svgFrom.clone();
            }
            return 3;
        }
        let c = self.tree.style(cs);
        let d0 = self.tree.text(c.get(self.tree.nDisplay));
        let mut gone = d0 == "none" || self.rx[at].cut < 0;
        if d0 == "contents" {
            gone = self.rx[at].kids.is_empty();
        }
        // (CSS 2.1 17.5.5: a collapsed row or column takes no room)
        if d0.starts_with("table-") && d0 != "table-cell" && d0 != "table-caption" && self.tree.text(c.get(self.tree.nVisibility)) == "collapse" {
            gone = true;
        }
        if gone {
            self.rx[at].state = 2;
            self.rx[at].byJs = false;
            self.rx[at].complete = true;
            return 2;
        }
        let kids = self.rx[at].kids.clone();
        let leaf = svgRoot || self.rx[at].flags.contains('L');
        // (a box of many children with virtual rows: webapi.js renders it,
        // none of them styled here first)
        // (O: webapi.js found its children all absolutely placed, which no
        // virtual rows leave out: checked below once they are styled)
        let outKids = self.rx[at].flags.contains('O');
        if self.rxVirt && !leaf && !outKids {
            let mut ne = 0;
            for &code in kids.iter() {
                if code % 4 != 1 {
                    ne += 1;
                }
            }
            if ne >= 32 {
                self.rx[at].byJs = true;
                self.rx[at].state = 3;
                self.rx[at].why = "many children".to_string();
                self.rx[at].dirty = true;
                self.rx[at].overOnly = false;
                self.rx[at].got = false;
                self.rxHoles.push((id, pcs));
                return 3;
            }
        }
        let mut kcs: Vec<usize> = Vec::new();
        let mut nEl = 0;
        // (a table's columns, walked before its rows; a list's items)
        let isTable = d0 == "table" || d0 == "inline-table";
        let mut colsTold = false;
        let mut colBg: Vec<i64> = Vec::new();
        let mut colGone: Vec<bool> = Vec::new();
        let mut item = 0;
        if self.els[at].html && self.els[at].tag == "ol" {
            if let Some(v) = self.els[at].attr("start") {
                let s = parse_int(v);
                item = if is_nan(s) || s == 0.0 { 0 } else { s as i64 - 1 };
            }
        }
        let holes0 = self.rxHoles.len();
        let mut ok = true;
        let mut why = String::new();
        if !leaf {
            for &code in kids.iter() {
                let kid = code / 4;
                let kind = code % 4;
                if kind == 1 {
                    kcs.push(0);
                    continue;
                }
                nEl += 1;
                let ks = self.slotOf(kid);
                if kind == 2 {
                    // (a hole webapi.js gave: its style, when DomTree can
                    // tell, for the checks below; rendered again by webapi.js
                    // when it or its parent's style changed)
                    self.rxEl(ks);
                    let stale = {
                        let r = &self.rx[ks];
                        r.state != 3 || r.pcs != cs || r.ep != self.rxEp || r.walked != r.touch || !r.got
                    };
                    if stale {
                        let hc = if self.els[ks].known && !self.rx[ks].opaque { self.rxHoleStyle(ks, kid, cs) } else { 0 };
                        let r = &mut self.rx[ks];
                        r.cs = hc;
                        r.cs0 = hc;
                        r.byJs = true;
                        r.pcs = cs;
                        r.ep = self.rxEp;
                        r.walked = r.touch;
                        r.state = 3;
                        r.dirty = false;
                        r.got = false;
                        r.complete = false;
                        self.rxHoles.push((kid, cs));
                    }
                    kcs.push(self.rx[ks].cs);
                    continue;
                }
                if isTable && !colsTold && self.els[ks].tag != "col" && self.els[ks].tag != "colgroup" && self.els[ks].tag != "caption" {
                    colsTold = true;
                    self.rxColsSet(at, &kids, &colBg, &colGone);
                }
                self.rxA(ks, cs, force);
                let kc = self.rx[ks].cs;
                kcs.push(kc);
                if kc == 0 {
                    continue;
                }
                let kdv = self.tree.styles[kc].get(self.tree.nDisplay);
                if kdv == self.vListItem {
                    item += 1;
                    if self.rx[ks].item != item {
                        self.rx[ks].item = item;
                        if self.tree.text(self.tree.styles[kc].get(self.tree.nListPos)) == "inside" {
                            self.rx[ks].fresh = true;
                        }
                    }
                } else if isTable && !colsTold {
                    self.rxColAdd(ks, kc, &mut colBg, &mut colGone);
                }
            }
        }
        if nEl >= 32 && self.rxVirt {
            let mut out = outKids;
            let mut i = 0;
            while out && i < kids.len() {
                if kids[i] % 4 != 1 {
                    let kc = kcs[i];
                    let pos = if kc == 0 { String::new() } else { self.tree.text(self.tree.styles[kc].get(self.tree.nPosition)) };
                    out = pos == "absolute" || pos == "fixed";
                }
                i += 1;
            }
            if !out {
                ok = false;
                why = "many children".to_string();
            }
        }
        if ok && !leaf {
            for &code in kids.iter() {
                if code % 4 != 1 {
                    let ks = self.slotOf(code / 4);
                    if self.rx[ks].holeBad {
                        ok = false;
                        why = "unknown child".to_string();
                    }
                }
            }
        }
        if !ok {
            self.rxHoles.truncate(holes0);
            self.rx[at].byJs = true;
            self.rx[at].state = 3;
            self.rx[at].why = why;
            // (styled again next walk: its children's holes went with it)
            self.rx[at].dirty = true;
            self.rx[at].overOnly = false;
            self.rx[at].got = false;
            self.rxHoles.push((id, pcs));
            return 3;
        }
        // painting order (paintOrder): positioned children with a z-index
        let mut order: Vec<usize> = Vec::new();
        let mut keys: Vec<i64> = Vec::new();
        let mut keyed = false;
        let mut i = 0;
        while i < kids.len() && !leaf {
            let mut z: i64 = 0;
            if kids[i] % 4 != 1 && kcs[i] != 0 {
                let kc = self.tree.style(kcs[i]);
                let pos = self.tree.text(kc.get(self.tree.nPosition));
                let zt = self.tree.text(kc.get(self.tree.nZ));
                let top = self.tree.text(kc.get(self.tree.nTop));
                let bot = self.tree.text(kc.get(self.tree.nBottom));
                let staticY = (top.is_empty() || top == "auto") && (bot.is_empty() || bot == "auto");
                if (pos == "absolute" || pos == "fixed") && !zt.is_empty() && zt != "auto" && !staticY {
                    let zz = parse_int(&zt);
                    z = if is_nan(zz) { 0 } else { zz as i64 };
                    if z != 0 {
                        keyed = true;
                    }
                }
            }
            let mut p = order.len();
            if keyed {
                while p > 0 && keys[p - 1] > z {
                    p -= 1;
                }
            }
            order.insert(p, i);
            keys.insert(p, z);
            i += 1;
        }
        let mut codes: Vec<i64> = Vec::new();
        for &o in order.iter() {
            codes.push(kids[o]);
        }
        self.rx[at].order = codes;
        self.rx[at].state = 1;
        self.rx[at].byJs = false;
        1
    }

    /// webapi.js serializeSvg: the markup of the SVG element in slot at, of
    /// style cs, in the picture of the outer <svg> in slot root, with the
    /// paint the cascade gives each shape; "" what it does not draw. What
    /// only webapi.js draws (its text, a pattern, a marker, a
    /// preserveAspectRatio of its own) goes in svgBad (the first of it: the
    /// rest is styled all the same, for its transitions later).
    fn rxSvg(&mut self, at: usize, cs: usize, root: usize) -> String {
        let outer = at == root;
        let c = self.tree.style(cs);
        if self.tree.text(c.get(self.tree.nDisplay)) == "none" {
            return String::new();
        }
        let tag = self.els[at].tag.clone();
        let attrs = self.attrsOf(at);
        let fill = self.svgValue(&c, "fill");
        let mut def = String::new();
        if !outer && fill.starts_with("url(") && self.hasTag(root, "pattern") {
            let pid = url_id(&fill, true);
            let pat = if pid.is_empty() { 0 } else { self.svgById(root, "pattern", &pid) };
            if pat != 0 {
                def = self.svgPattern(pat, &pid, root);
                if def.is_empty() {
                    return String::new();
                }
            }
        }
        let mut markers = String::new();
        if tag == "path" || tag == "line" || tag == "polyline" {
            markers = self.svgMarkers(&c, &tag, &attrs, root);
        }
        let mut color = self.tree.text(c.get(self.tree.nColor));
        if color.is_empty() {
            color = "rgb(0, 0, 0)".to_string();
        }
        let mut out = format!("{}<{}", def, tag);
        let mut sized = false;
        if outer && attr_in(&attrs, "viewBox") < 0 {
            let w = svg_used_size(&self.svgValue(&c, "width"), &attrs, "width", 300.0);
            let h = svg_used_size(&self.svgValue(&c, "height"), &attrs, "height", 150.0);
            if !is_nan(w) && !is_nan(h) {
                out.push_str(&format!(" width=\"{}\" height=\"{}\"", js_num(w), js_num(h)));
                sized = true;
            }
        }
        // (a preserveAspectRatio the host's painter does not follow: the
        // box's own px as the viewBox, the drawing in a group)
        let mut group = String::new();
        if outer && svg_own_ratio(&attrs) {
            let sz = self.svgBox(at, &c, &attrs);
            if sz.len() == 2 {
                out.push_str(&format!(" viewBox=\"0 0 {} {}\"", js_num2(sz[0]), js_num2(sz[1])));
                group = svg_view_group(&attrs, sz[0], sz[1]);
            } else {
                self.svgNo("box");
                group = "<g>".to_string();
            }
        }
        let paint = svg_paint(tag == "stop");
        for a in attrs.iter() {
            if a.0 == "class" || a.0 == "style" || svg_painted(&a.0) {
                continue;
            }
            if sized && (a.0 == "width" || a.0 == "height") {
                continue;
            }
            if !group.is_empty() && (a.0 == "viewBox" || a.0 == "preserveAspectRatio") {
                continue;
            }
            let mut v = a.1.clone();
            let axis = if outer { 0 } else { svg_axis(&a.0) };
            if axis != 0 && v.trim_end().ends_with('%') {
                self.svgPct = true;
                // (of the picture's own size, its viewBox)
                let ra = self.attrsOf(root);
                let vb = view_box(&ra);
                let mut tw: f64 = 300.0;
                let mut th: f64 = 150.0;
                if vb.len() == 4 {
                    tw = vb[2];
                    th = vb[3];
                } else {
                    let rc = self.tree.style(self.svgCs);
                    let sz = self.svgBox(root, &rc, &ra);
                    if sz.len() == 2 {
                        tw = sz[0];
                        th = sz[1];
                    } else {
                        self.svgNo("box");
                    }
                }
                let tot = if axis == 1 { tw } else if axis == 2 { th } else { ((tw * tw + th * th) / 2.0).sqrt() };
                let pf = parse_float(&v);
                v = js_num2((if is_nan(pf) { 0.0 } else { pf }) / 100.0 * tot);
            }
            out.push_str(&format!(" {}=\"{}\"", a.0, escape_attr(&current_color(&v, &color))));
        }
        for p in paint.iter() {
            let mut v = self.svgValue(&c, p);
            if v.is_empty() {
                continue;
            }
            if v.to_lowercase() == "currentcolor" {
                v = color.clone();
            }
            out.push_str(&format!(" {}=\"{}\"", p, escape_attr(&v)));
        }
        out.push('>');
        out.push_str(&group);
        let kids = self.rx[at].kids.clone();
        for &code in kids.iter() {
            let kid = code / 4;
            if code % 4 == 1 {
                if let Some(t) = self.texts.get(&kid) {
                    out.push_str(&escape_text(t));
                }
                continue;
            }
            let ks = self.slotOf(kid);
            let t = self.rxSvgKid(ks, kid, cs, root);
            out.push_str(&t);
        }
        if !group.is_empty() {
            out.push_str("</g>");
        }
        out.push_str(&format!("</{}>", tag));
        out.push_str(&markers);
        out
    }

    /// the first <tag> of id in the tree of slot k (0 none)
    fn svgById(&self, k: usize, tag: &str, id: &str) -> usize {
        let mut c = self.table.nodes[k].first;
        while c > 0 {
            if self.table.nodes[c].kind == 1 {
                if self.els[c].tag == tag && self.els[c].attrSel("id").map_or(false, |v| v == id) {
                    return c;
                }
                let r = self.svgById(c, tag, id);
                if r != 0 {
                    return r;
                }
            }
            c = self.table.nodes[c].next;
        }
        0
    }

    /// the style of an element in the <svg> in slot root whose markup is
    /// not made in its place (a pattern, a marker), those over it first
    fn svgUp(&mut self, k: usize, root: usize) -> usize {
        if k == root {
            return self.svgCs;
        }
        if k == 0 {
            return 0;
        }
        let up = self.els[k].pslot;
        let pcs = self.svgUp(up, root);
        if pcs == 0 {
            return 0;
        }
        self.rxEl(k);
        let id = self.rxIdOf(k);
        if !self.rxSvgStyle(k, id, pcs) {
            return 0;
        }
        self.rx[k].cs
    }

    /// what is in the element in slot k, drawn elsewhere
    fn svgInside(&mut self, k: usize, root: usize) -> String {
        let mut out = String::new();
        // (built again each time: a change in it does not reach this place)
        self.svgPct = true;
        let cs = self.svgUp(k, root);
        if cs == 0 {
            return out;
        }
        let kids = self.rx[k].kids.clone();
        for &code in kids.iter() {
            let kid = code / 4;
            if code % 4 == 1 {
                if let Some(t) = self.texts.get(&kid) {
                    out.push_str(&escape_text(t));
                }
                continue;
            }
            let ks = self.slotOf(kid);
            let t = self.rxSvgKid(ks, kid, cs, root);
            out.push_str(&t);
        }
        out
    }

    /// webapi.js patternDef: the pattern in slot k written out before a
    /// shape it fills; "" when its tile has no size
    fn svgPattern(&mut self, k: usize, pid: &str, root: usize) -> String {
        let rc = self.tree.style(self.svgCs);
        let ra = self.attrsOf(root);
        self.svgPct = true;
        let sz = self.svgBox(root, &rc, &ra);
        if sz.len() != 2 {
            self.svgNo("box");
            return "<g></g>".to_string();
        }
        let a = self.attrsOf(k);
        let v = |n: &str, tot: f64| -> f64 {
            let i = attr_in(&a, n);
            if i < 0 { 0.0 } else { svg_length(&a[i as usize].1, tot) }
        };
        let pw = v("width", sz[0]);
        let ph = v("height", sz[1]);
        if !(pw > 0.5) || !(ph > 0.5) {
            return String::new();
        }
        let mut ox = v("x", sz[0]);
        let mut oy = v("y", sz[1]);
        let ti = attr_in(&a, "patternTransform");
        if ti >= 0 {
            let t = a[ti as usize].1.clone();
            if let Some(f) = t.find("translate(") {
                let r = t[f + 10..].to_string();
                if let Some(e) = r.find(")") {
                    let w = r[..e].replace(",", " ");
                    let mut n = 0;
                    for p in w.split(' ') {
                        if p.is_empty() {
                            continue;
                        }
                        let x = parse_float(p);
                        if !is_nan(x) {
                            if n == 0 {
                                ox += x;
                            } else if n == 1 {
                                oy += x;
                            }
                        }
                        n += 1;
                    }
                }
            }
        }
        let body = self.svgInside(k, root);
        format!("<pattern id=\"{}\" patternUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\">{}</pattern>", escape_attr(pid), js_num2(ox), js_num2(oy), js_num2(pw), js_num2(ph), body)
    }

    /// webapi.js svgMarkers: the markers at the ends of a path of style c
    fn svgMarkers(&mut self, c: &Rc<Cs>, tag: &str, attrs: &Vec<(String, String)>, root: usize) -> String {
        let mut out = String::new();
        for e in 0..2 {
            let name = if e == 0 { "marker-start" } else { "marker-end" };
            let ai = attr_in(attrs, name);
            let mut r = if ai >= 0 { attrs[ai as usize].1.clone() } else { String::new() };
            if r.is_empty() {
                r = self.svgValue(c, name);
            }
            let mid = url_id(&r, false);
            if mid.is_empty() {
                continue;
            }
            let mk = self.svgById(root, "marker", &mid);
            if mk == 0 {
                // (in another <svg>, styled in its own place)
                self.svgNo("marker");
                continue;
            }
            let pts = end_points(tag, attrs);
            if pts.is_empty() {
                continue;
            }
            let ma = self.attrsOf(mk);
            let w0 = parse_float(&self.svgValue(c, "stroke-width"));
            let sw = if is_nan(w0) || w0 == 0.0 { 1.0 } else { w0 };
            let end = e == 1;
            out.push_str(&marker_group(&ma, &pts, end, sw));
            out.push_str(&self.svgInside(mk, root));
            out.push_str("</g>");
        }
        out
    }

    /// webapi.js svgTexts: the texts of the <svg> in slot at, of style cs,
    /// as spans over the picture ("" none)
    fn svgTexts(&mut self, at: usize, id: i64, cs: usize) -> String {
        if !self.hasTag(at, "text") {
            return String::new();
        }
        let c = self.tree.style(cs);
        let attrs = self.attrsOf(at);
        let sz = self.svgBox(at, &c, &attrs);
        if sz.len() != 2 {
            self.svgNo("box");
            return String::new();
        }
        if !self.svgBad.is_empty() {
            return String::new();
        }
        if self.svgWs.is_empty() {
            self.svgWs = char_widths();
        }
        let vm = svg_view_matrix(&attrs, sz[0], sz[1]);
        let m: Vec<f64> = vec![vm[0], 0.0, 0.0, vm[1], vm[2], vm[3]];
        let arr = JsonValue::mkArr();
        self.svgRuns(at, id, &m, &arr);
        if arr.borrow().items.is_empty() {
            return String::new();
        }
        let t = arr.borrow().toJson();
        t
    }

    fn textUnder(&self, k: usize) -> String {
        let mut out = String::new();
        let mut c = self.table.nodes[k].first;
        while c > 0 {
            if self.table.nodes[c].kind == 1 {
                out.push_str(&self.textUnder(c));
            } else if let Some(t) = self.texts.get(&self.ids[c]) {
                out.push_str(t);
            }
            c = self.table.nodes[c].next;
        }
        out
    }

    fn svgRuns(&mut self, k: usize, id: i64, m: &Vec<f64>, arr: &Rc<RefCell<JsonValue>>) {
        let kids = self.rx[k].kids.clone();
        for &code in kids.iter() {
            if code % 4 == 1 {
                continue;
            }
            let s = self.slotOf(code / 4);
            let tag = self.els[s].tag.clone();
            if tag == "pattern" || tag == "defs" || tag == "clipPath" || tag == "mask" || tag == "marker" || tag == "symbol" || tag == "title" || tag == "desc" || tag == "style" || tag == "script" {
                continue;
            }
            let c = self.tree.style(self.rx[s].cs);
            if self.svgValue(&c, "display") == "none" {
                continue;
            }
            let a = self.attrsOf(s);
            let ti = attr_in(&a, "transform");
            let mut cm = m.clone();
            if ti >= 0 && !a[ti as usize].1.is_empty() {
                let t = mat_of(&a[ti as usize].1);
                if t.len() == 6 {
                    cm = mat_mul(m, &t);
                }
            }
            if tag == "text" {
                self.svgRun(s, id, &c, &a, &cm, arr);
            } else {
                self.svgRuns(s, id, &cm, arr);
            }
        }
    }

    /// one <text> of svgRuns: where its matrix cm puts it, its font
    fn svgRun(&mut self, s: usize, id: i64, c: &Rc<Cs>, a: &Vec<(String, String)>, cm: &Vec<f64>, arr: &Rc<RefCell<JsonValue>>) {
        if self.svgValue(c, "visibility") == "hidden" {
            return;
        }
        let txt = self.textUnder(s);
        if txt.is_empty() {
            return;
        }
        let at = |n: &str| -> String {
            let i = attr_in(a, n);
            if i < 0 { String::new() } else { a[i as usize].1.clone() }
        };
        let fs0 = parse_float(&self.svgValue(c, "font-size"));
        let fs = if is_nan(fs0) || fs0 == 0.0 { 16.0 } else { fs0 };
        let fw = self.svgValue(c, "font-weight");
        let mut w = text_width(&txt, fs, &fw, &self.svgWs);
        let ls = parse_float(&self.svgValue(c, "letter-spacing"));
        let spaced = !is_nan(ls) && ls != 0.0;
        if spaced {
            let mut n: f64 = 0.0;
            for ch in txt.chars() {
                n += if (ch as i64) > 65535 { 2.0 } else { 1.0 };
            }
            w += ls * n;
        }
        let x = first_len(&at("x"), fs) + first_len(&at("dx"), fs);
        let y = first_len(&at("y"), fs) + first_len(&at("dy"), fs);
        let mut anchor = self.svgValue(c, "text-anchor");
        if anchor.is_empty() {
            anchor = at("text-anchor");
        }
        let rtl = self.svgValue(c, "direction") == "rtl";
        let frac = if anchor == "middle" { 0.5 } else if (anchor == "end") != rtl { 1.0 } else { 0.0 };
        let mut db = self.svgValue(c, "dominant-baseline");
        if db.is_empty() {
            db = at("dominant-baseline");
        }
        if db.is_empty() {
            db = at("alignment-baseline");
        }
        let base = y + base_shift(&db) * fs;
        let mut k = cm[3].abs();
        let mut turn = String::new();
        if !(cm[1].abs() < 0.000000001 && cm[2].abs() < 0.000000001) {
            k = (cm[0] * cm[3] - cm[1] * cm[2]).abs().sqrt();
            turn = format!("rotate({}deg)", js_num2(cm[1].atan2(cm[0]) * 180.0 / 3.141592653589793));
        }
        if k == 0.0 {
            k = 1.0;
        }
        let ul0 = (cm[0] * cm[0] + cm[1] * cm[1]).sqrt();
        let ul = if ul0 == 0.0 { 1.0 } else { ul0 };
        let back = frac * w * k;
        let px = cm[0] * x + cm[2] * base + cm[4] - back * cm[0] / ul;
        let py = cm[1] * x + cm[3] * base + cm[5] - back * cm[1] / ul;
        let size = fs * k;
        let mut fill = self.svgValue(c, "fill");
        if fill.is_empty() || fill.starts_with("none") || fill.starts_with("url(") {
            fill = "rgb(0, 0, 0)".to_string();
        }
        if fill.to_lowercase() == "currentcolor" {
            let cc = self.svgValue(c, "color");
            fill = if cc.is_empty() { "rgb(0, 0, 0)".to_string() } else { cc };
        }
        let st = JsonValue::mkObj();
        let sp = format!("{}px", js_num2(size));
        put_str(&st, "display", "block");
        put_str(&st, "position", "absolute");
        put_str(&st, "left", &format!("{}px", js_num2(px)));
        put_str(&st, "top", &format!("{}px", js_num2(py - size * 0.89)));
        put_str(&st, "font-size", &sp);
        put_str(&st, "line-height", &sp);
        let fam = self.svgValue(c, "font-family");
        put_str(&st, "font-family", if fam.is_empty() { "Arial" } else { &fam });
        let col = self.tree.normalizeColor(&fill);
        put_str(&st, "color", &col);
        put_str(&st, "white-space", "pre");
        if !fw.is_empty() && fw != "400" && fw != "normal" {
            put_str(&st, "font-weight", &fw);
        }
        for n in ["font-style", "font-variant"].iter() {
            let v = self.svgValue(c, n);
            if !v.is_empty() && v != "normal" {
                put_str(&st, n, &v);
            }
        }
        if spaced {
            put_str(&st, "letter-spacing", &format!("{}px", js_num2(ls * size / fs)));
        }
        let td = self.svgValue(c, "text-decoration");
        if !td.is_empty() && !td.starts_with("none") {
            put_str(&st, "text-decoration", &td);
        }
        let fo = parse_float(&self.svgValue(c, "fill-opacity"));
        let oo = parse_float(&self.svgValue(c, "opacity"));
        let op = (if fo >= 0.0 { fo } else { 1.0 }) * (if oo >= 0.0 { oo } else { 1.0 });
        if op < 1.0 {
            put_str(&st, "opacity", &js_num2(op));
        }
        if !turn.is_empty() {
            put_str(&st, "transform", &turn);
            put_str(&st, "transform-origin", &format!("0px {}px", js_num2(size * 0.89)));
        }
        let j = arr.borrow().items.len() + 1;
        let k2 = JsonValue::mkObj();
        put_str(&k2, "i", &format!("{}c{}", id, j));
        put_str(&k2, "t", "span");
        k2.borrow_mut().put("s", st);
        let xo = JsonValue::mkObj();
        put_str(&xo, "i", &format!("{}c{}t", id, j));
        put_str(&xo, "x", &txt);
        let a2 = JsonValue::mkArr();
        a2.borrow_mut().items.push(xo);
        k2.borrow_mut().put("c", a2);
        arr.borrow_mut().items.push(k2);
    }

    fn svgNo(&mut self, why: &str) {
        if self.svgBad.is_empty() {
            self.svgBad = why.to_string();
        }
    }

    /// (webapi.js draws the <svg> in slot at: what is in it too)
    fn rxByJs(&mut self, at: usize) {
        let kids = self.rx[at].kids.clone();
        for &code in kids.iter() {
            if code % 4 != 1 {
                let ks = self.slotOf(code / 4);
                self.rxEl(ks);
                self.rx[ks].byJs = true;
                self.rx[ks].state = 0;
                self.rxByJs(ks);
            }
        }
    }

    /// whether the transitions of the element in slot at have to be looked
    /// at, its own style going to cs: some run, or may start from the style
    /// it was drawn with (webapi.js knows that one when it drew it)
    fn rxTurns(&self, at: usize, cs: usize) -> bool {
        let r = &self.rx[at];
        let was = r.cs0;
        if was == cs {
            return false;
        }
        if r.byJs {
            return self.tree.transits(cs) || !r.over.is_empty();
        }
        if r.state != 1 || was == 0 {
            return false;
        }
        if !r.over.is_empty() && (self.tree.transits(cs) || self.tree.transits(was)) {
            return true;
        }
        self.tree.transits(cs) && self.tree.transitStarts(was, cs)
    }

    fn hasTag(&self, k: usize, tag: &str) -> bool {
        let mut c = self.table.nodes[k].first;
        while c > 0 {
            if self.table.nodes[c].kind == 1 && (self.els[c].tag == tag || self.hasTag(c, tag)) {
                return true;
            }
            c = self.table.nodes[c].next;
        }
        false
    }

    /// webapi.js svgBoxSize: the size the <svg> in slot at is drawn at, as
    /// its style or attributes say in px, else as told (G); [] not told
    fn svgBox(&mut self, at: usize, c: &Rc<Cs>, attrs: &Vec<(String, String)>) -> Vec<f64> {
        let ws = self.svgValue(c, "width");
        let hs = self.svgValue(c, "height");
        let w = svg_used_size(&ws, attrs, "width", nan());
        let h = svg_used_size(&hs, attrs, "height", nan());
        let mut out: Vec<f64> = Vec::new();
        if !is_nan(w) && !is_nan(h) {
            out.push(w);
            out.push(h);
            return out;
        }
        let key = format!("{}|{}|{}|{}", ws, hs, js_num2(if is_nan(w) { -1.0 } else { w }), js_num2(if is_nan(h) { -1.0 } else { h }));
        if self.rx[at].gKey.is_empty() {
            self.rx[at].gKey = key.clone();
        }
        if self.rx[at].gw >= 0.0 && self.rx[at].gKey == key {
            out.push(self.rx[at].gw);
            out.push(self.rx[at].gh);
        }
        out
    }

    fn svgValue(&mut self, c: &Rc<Cs>, n: &str) -> String {
        let k = self.tree.name(n);
        self.tree.text(c.get(k))
    }

    /// an element in an <svg>: its style, as rxA's, and its markup
    fn rxSvgKid(&mut self, at: usize, id: i64, pcs: usize, root: usize) -> String {
        self.rxEl(at);
        if self.els[at].html {
            self.svgNo("HTML in it");
            return String::new();
        }
        let t = self.els[at].tag.clone();
        if t == "title" || t == "desc" || t == "style" || t == "script" || t == "pattern" || t == "marker" {
            return String::new();
        }
        if self.table.nodes[at].hole {
            self.svgNo("running");
        }
        let same = {
            let r = &self.rx[at];
            !r.dirty && r.pcs == pcs && r.ep == self.rxEp && r.state == 1
        };
        if same && self.rx[at].walked == self.rx[at].touch {
            return self.rx[at].svg.clone();
        }
        if !self.rxSvgStyle(at, id, pcs) {
            return String::new();
        }
        let cs = self.rx[at].cs;
        // (a text goes over the picture, svgTexts)
        let s = if t == "text" { String::new() } else { self.rxSvg(at, cs, root) };
        let pct = self.svgPct;
        let r = &mut self.rx[at];
        r.state = 1;
        r.byJs = false;
        r.complete = true;
        r.walked = if pct { 0 } else { r.touch };
        r.svg = s.clone();
        s
    }

    /// its style; false when it cannot be told
    fn rxSvgStyle(&mut self, at: usize, id: i64, pcs: usize) -> bool {
        let same = {
            let r = &self.rx[at];
            !r.dirty && r.pcs == pcs && r.ep == self.rxEp && r.state == 1
        };
        if !same {
            self.rxInto(at);
            let cs0 = self.rxStyle(at, id, pcs);
            self.rxBack();
            if cs0 == 0 {
                let w = self.tree.why.clone();
                self.svgNo(&w);
                return false;
            }
            let over = self.rx[at].overOn;
            if self.rxTurns(at, cs0) {
                self.svgNo("transition");
                if !self.rx[at].byJs {
                    self.rxBases.push((id, self.rx[at].cs0));
                }
            }
            for &n in [self.tree.nAnimation, self.tree.nAnimationName].iter() {
                let v = self.tree.styles[cs0].get(n);
                if !over && v >= 0 && self.tree.values[v as usize] != "none" {
                    self.svgNo("animation");
                }
            }
            let cs = if over { self.rxOverStyle(at, cs0) } else { cs0 };
            let r = &mut self.rx[at];
            r.cs0 = cs0;
            r.cs = cs;
            r.pcs = pcs;
            r.ep = self.rxEp;
            r.dirty = false;
            r.overOnly = false;
            r.patch = Vec::new();
            r.patchOk = false;
            r.why = String::new();
            // (its markup is to be made from it)
            r.walked = 0;
        }
        true
    }

    /// a parent style as webapi.js names it: one it told (C), or below 0
    /// one of DomTree's own; 0 when it is not known
    fn psOf(&self, n: i64) -> usize {
        if n < 0 {
            let k = (0 - n) as usize;
            return if k < self.tree.styles.len() { k } else { 0 };
        }
        match self.psMap.get(&n) {
            Some(&c) => c,
            None => 0,
        }
    }

    /// H: the computed style of one element under a parent style, for
    /// webapi.js's own cascade (computedOf): "P", its number, whether it
    /// was an inline out of flow ("ia"), and its JSON when not sent before;
    /// "-why" when DomTree cannot style it
    fn rxOne(&mut self, f: &Vec<&str>) -> String {
        if f.len() < 10 {
            return "-bad request".to_string();
        }
        if num(f[6]) != self.session {
            return "!".to_string();
        }
        if !self.tree.hasTables || !self.hasRules {
            return "-no tables".to_string();
        }
        let id = num(f[1]);
        let pcs = self.psOf(num(f[2]));
        let at = match self.slot.get(&id) {
            Some(&k) => k,
            None => 0,
        };
        if at == 0 || pcs == 0 {
            return "-not told".to_string();
        }
        self.rxVw = parse_float(f[3]);
        self.rxVh = parse_float(f[4]);
        self.rxRootPx = parse_float(f[5]);
        self.oneInl = self.declsOf(f[7]);
        self.oneHint = self.declsOf(f[8]);
        self.oneLow = f[9] == "1";
        self.one = true;
        self.rxInto(at);
        let cs = self.rxStyle(at, id, pcs);
        self.rxBack();
        self.one = false;
        if cs == 0 {
            return format!("-{}", self.tree.why);
        }
        let ia = if self.tree.styles[cs].ia { "1" } else { "" };
        if self.tree.styles[cs].sent == self.session {
            return format!("P\u{1}{}\u{1}{}", cs, ia);
        }
        let j = self.tree.styleJson(cs, self.session);
        self.markSent(cs);
        format!("P\u{1}{}\u{1}{}\u{1}{}", cs, ia, j)
    }

    /// (Rc: marked sent through a fresh copy)
    fn markSent(&mut self, cs: usize) {
        let c = self.tree.styles[cs].clone();
        let mut n = c.copy();
        n.own = c.own;
        n.sent = self.session;
        self.tree.styles[cs] = Rc::new(n);
    }

    /// declarations as webapi.js sends them (name, value, important)
    fn declsOf(&mut self, t: &str) -> Vec<(usize, i64, bool)> {
        let mut out: Vec<(usize, i64, bool)> = Vec::new();
        if t.is_empty() {
            return out;
        }
        for d in t.split('\u{3}') {
            let p: Vec<&str> = d.split('\u{2}').collect();
            if p.len() < 3 {
                continue;
            }
            let n = self.tree.name(p[0]);
            let v = self.tree.value(p[1]);
            out.push((n, v, p[2] == "1"));
        }
        out
    }

    fn rxIdOf(&self, at: usize) -> i64 {
        if at < self.ids.len() {
            self.ids[at]
        } else {
            0
        }
    }

    /// (a sibling selector: the element children of slot p after the one
    /// numbered id, and all under them, styled again)
    fn rxDirtyAfter(&mut self, p: usize, id: i64) {
        if p == 0 || p >= self.rx.len() {
            return;
        }
        let kids = self.rx[p].kids.clone();
        let mut after = false;
        for &code in kids.iter() {
            if code % 4 == 1 {
                continue;
            }
            if after {
                if let Some(&ks) = self.slot.get(&(code / 4)) {
                    self.rxDirtyDown(ks);
                }
            } else if code / 4 == id {
                after = true;
            }
        }
    }

    /// slot k and all under it styled again. (Not only what a walk has
    /// drawn: webapi.js may draw k and ask for what is under it)
    fn rxDirtyDown(&mut self, k: usize) {
        if k == 0 || k >= self.rx.len() {
            return;
        }
        let t = self.rxTick;
        let mut q = k;
        loop {
            if q < self.rx.len() {
                self.rx[q].dirty = true;
                self.rx[q].overOnly = false;
                self.rx[q].touch = t;
            }
            if self.table.nodes[q].shadow > 0 {
                let sr = self.table.nodes[q].shadow;
                self.rxEl(sr);
                self.rxDirtyDown(sr);
            }
            if self.table.nodes[q].first > 0 {
                q = self.table.nodes[q].first;
                continue;
            }
            while q != k && self.table.nodes[q].next == 0 {
                q = self.table.nodes[q].up;
            }
            if q == k {
                return;
            }
            q = self.table.nodes[q].next;
        }
    }

    /// how the texts of a style are drawn: "" as they are, else what
    /// smallCapsText goes by
    fn rxTextHow(&self, c: &Rc<Cs>) -> String {
        let mut tt = self.tree.text(c.get(self.tree.nTextTransform));
        if tt == "none" {
            tt = String::new();
        }
        let mut fv = self.tree.text(c.get(self.tree.nFontVariantCaps));
        if fv.is_empty() {
            fv = self.tree.text(c.get(self.tree.nFontVariant));
        }
        let caps = fv.contains("small-caps");
        let pre = self.tree.text(c.get(self.tree.nWhiteSpace)) == "pre-line";
        if tt.is_empty() && !caps && !pre {
            return String::new();
        }
        format!("{}|{}{}", tt, if caps { "c" } else { "" }, if pre { "p" } else { "" })
    }

    /// webapi.js smallCapsText: the node of a text that is not drawn as it
    /// stands (how: rxTextHow)
    fn rxTextNode(&self, id: i64, t0: &str, how: &str, c: &Rc<Cs>) -> Rc<RefCell<JsonValue>> {
        let cutAt = match how.find('|') {
            Some(x) => x,
            None => 0,
        };
        let t = transformed(t0, &how[0..cutAt]);
        let rest = how[cutAt + 1..].to_string();
        let sid = id.to_string();
        if rest.contains('p') && t.contains('\n') {
            return box_node(JsonValue::mkInt(id), "span", "inline", pre_line(&sid, &t));
        }
        if rest.contains('c') && has_small(&t) {
            let f = parse_float(&self.tree.text(c.get(self.tree.nFontSize)));
            return box_node(JsonValue::mkInt(id), "span", "inline", small_caps(&sid, &t, if is_nan(f) || f == 0.0 { 16.0 } else { f }));
        }
        let o = JsonValue::mkObj();
        o.borrow_mut().put("i", JsonValue::mkInt(id));
        o.borrow_mut().put("x", JsonValue::mkStr(t));
        o
    }

    /// a hole DomTree could not style that needs nothing of its parent's
    /// render: not HTML, or a replaced element or control
    fn rxPlainHole(&self, ks: usize) -> bool {
        let e = &self.els[ks];
        if !e.known {
            return false;
        }
        if !e.html {
            return true;
        }
        let t = e.lower.as_str();
        t == "img" || t == "input" || t == "textarea" || t == "select" || t == "button" || t == "br" || t == "iframe" || t == "video" || t == "audio" || t == "canvas" || t == "svg"
    }

    /// whether a hole's node (webapi.js's render of a child DomTree could
    /// not style) keeps its place among its parent's children: nothing that
    /// the painting order would move (a z-index)
    fn rxHoleFits(&self, n: &Rc<RefCell<JsonValue>>) -> bool {
        let pos = st_text(n, "position");
        let z = st_text(n, "z-index");
        if (pos != "absolute" && pos != "fixed") || z.is_empty() || z == "auto" {
            return true;
        }
        let zn = parse_int(&z);
        let top = st_text(n, "top");
        let bot = st_text(n, "bottom");
        is_nan(zn) || zn == 0.0 || ((top.is_empty() || top == "auto") && (bot.is_empty() || bot == "auto"))
    }

    /// the background of a style as a cell takes it from its column: -1 for
    /// none
    fn rxBgOf(&mut self, cs: usize) -> i64 {
        if cs == 0 {
            return -1;
        }
        let n = self.tree.name("background-color");
        let v = self.tree.styles[cs].get(n);
        if v < 0 {
            return -1;
        }
        let t = self.tree.text(v);
        if t.is_empty() || t == "transparent" || t.replace(" ", "") == "rgba(0,0,0,0)" {
            return -1;
        }
        v
    }

    fn rxSpan(&self, k: usize, name: &str) -> i64 {
        let v = match self.els[k].attr(name) {
            Some(t) => parse_int(t),
            None => 1.0,
        };
        if is_nan(v) || v < 1.0 { 1 } else { v as i64 }
    }

    /// a table's column or column group (slot ks, style kc) among its
    /// columns: each one's background, its group's when it has none, and
    /// whether it is collapsed
    fn rxColAdd(&mut self, ks: usize, kc: usize, bg: &mut Vec<i64>, gone: &mut Vec<bool>) {
        let d = self.tree.text(self.tree.styles[kc].get(self.tree.nDisplay));
        let hid = self.tree.text(self.tree.styles[kc].get(self.tree.nVisibility)) == "collapse";
        let own = self.rxBgOf(kc);
        if d == "table-column" {
            let mut q = self.rxSpan(ks, "span");
            while q > 0 {
                bg.push(own);
                gone.push(hid);
                q -= 1;
            }
            return;
        }
        if d != "table-column-group" {
            return;
        }
        let mut any = false;
        let kids = self.rx[ks].kids.clone();
        for &code in kids.iter() {
            if code % 4 == 1 {
                continue;
            }
            let q = self.slotOf(code / 4);
            let mut qc = self.rx[q].cs;
            if qc == 0 && !hid {
                continue;
            }
            // (in a collapsed group: not walked)
            if qc == 0 {
                qc = kc;
            } else if self.tree.text(self.tree.styles[qc].get(self.tree.nDisplay)) != "table-column" {
                continue;
            }
            any = true;
            let qb = self.rxBgOf(qc);
            let qh = hid || self.tree.text(self.tree.styles[qc].get(self.tree.nVisibility)) == "collapse";
            let mut n = self.rxSpan(q, "span");
            while n > 0 {
                bg.push(if qb >= 0 { qb } else { own });
                gone.push(qh);
                n -= 1;
            }
        }
        if !any {
            let mut n = self.rxSpan(ks, "span");
            while n > 0 {
                bg.push(own);
                gone.push(hid);
                n -= 1;
            }
        }
    }

    /// a table's columns as its cells see them: the rows styled again when
    /// that changed
    fn rxColsSet(&mut self, at: usize, kids: &Vec<i64>, bg: &Vec<i64>, gone: &Vec<bool>) {
        let mut some = false;
        let mut i = 0;
        while i < bg.len() {
            if bg[i] >= 0 || gone[i] {
                some = true;
            }
            i += 1;
        }
        let mut same = self.rx[at].colBg.len() == (if some { bg.len() } else { 0 });
        i = 0;
        while same && some && i < bg.len() {
            same = self.rx[at].colBg[i] == bg[i] && self.rx[at].colGone[i] == gone[i];
            i += 1;
        }
        if same {
            return;
        }
        self.rx[at].colBg = if some { bg.clone() } else { Vec::new() };
        self.rx[at].colGone = if some { gone.clone() } else { Vec::new() };
        for &code in kids.iter() {
            if code % 4 == 1 {
                continue;
            }
            let ks = self.slotOf(code / 4);
            let t = self.els[ks].tag.clone();
            if t != "col" && t != "colgroup" {
                self.rxDirtyDown(ks);
            }
        }
    }

    /// a cell's style with what its column gives it: a background shows
    /// where the cell, its row and its row group have none (CSS 2.1
    /// 17.5.1), and the columns collapsed under it are cut off it (cut:
    /// what is left of its span, -1 nothing)
    fn rxCell(&mut self, at: usize, cs: usize) -> usize {
        let mut p = self.els[at].pslot;
        let mut plain = self.rxBgOf(cs) < 0;
        let bi = self.tree.style(cs);
        let img = self.svgValue(&bi, "background-image");
        if !img.is_empty() && img != "none" {
            plain = false;
        }
        let mut inRow = false;
        let mut steps = 0;
        while p != 0 && steps < 3 {
            let pc = self.rx[p].cs;
            if pc == 0 {
                return cs;
            }
            let d = self.tree.text(self.tree.styles[pc].get(self.tree.nDisplay));
            if d == "table" || d == "inline-table" {
                break;
            }
            let row = d == "table-row";
            if (steps == 0 && !row) || (steps == 1 && d != "table-row-group" && d != "table-header-group" && d != "table-footer-group") || steps == 2 {
                return cs;
            }
            inRow = true;
            if self.rxBgOf(pc) >= 0 {
                plain = false;
            }
            p = self.els[p].pslot;
            steps += 1;
        }
        if p == 0 || self.rx[p].colBg.is_empty() {
            return cs;
        }
        let mut col: i64 = 0;
        let mut k = self.table.nodes[at].prev;
        while k > 0 {
            if self.table.nodes[k].kind == 1 {
                let kc = self.rx[k].cs;
                if kc != 0 && self.tree.text(self.tree.styles[kc].get(self.tree.nDisplay)) == "table-cell" {
                    col += self.rxSpan(k, "colspan");
                } else if !inRow {
                    break;
                }
            }
            k = self.table.nodes[k].prev;
        }
        let n = self.rxSpan(at, "colspan");
        let cols = self.rx[p].colBg.len() as i64;
        let mut left = 0;
        let mut i = col;
        while i < col + n {
            if i >= cols || !self.rx[p].colGone[i as usize] {
                left += 1;
            }
            i += 1;
        }
        if left != n {
            self.rx[at].cut = if left == 0 { -1 } else { left };
        }
        if !plain || col >= cols || self.rx[p].colBg[col as usize] < 0 {
            return cs;
        }
        let mut o = bi.copy();
        let bn = self.tree.name("background-color");
        o.set(bn, self.rx[p].colBg[col as usize]);
        self.tree.intern(o)
    }

    /// what renderNode writes of a style under its parent's (the own
    /// members, s) as JSON text
    fn rxOwn(&mut self, at: usize, cs: usize, pcs: usize) -> String {
        let c = self.tree.style(cs);
        let p = self.tree.style(pcs);
        let hasP = pcs != 0;
        let mut names: Vec<usize> = Vec::new();
        let mut vals: Vec<String> = Vec::new();
        for &n in c.order.iter() {
            let v = c.vals[n];
            if v < 0 {
                continue;
            }
            if self.tree.inherited[n] {
                if hasP && p.get(n) == v {
                    continue;
                }
            } else if self.tree.initial[n] == v {
                continue;
            }
            names.push(n);
            vals.push(self.tree.values[v as usize].clone());
        }
        let mut f = 0;
        while f < vals.len() {
            if vals[f].starts_with("calc(") {
                vals[f] = flat_calc(&vals[f]);
            }
            f += 1;
        }
        let tf = self.tree.oneTransform(&c);
        if !tf.is_empty() {
            let mut i = 0;
            while i < names.len() && names[i] != self.tree.nTransform {
                i += 1;
            }
            if i < names.len() {
                vals[i] = tf;
            } else {
                names.push(self.tree.nTransform);
                vals.push(tf);
            }
        }
        // (a border with no colour of its own is in the element's colour)
        let col = c.get(self.tree.nColor);
        if col >= 0 {
            let colT = self.tree.values[col as usize].clone();
            let sides = ["top", "right", "bottom", "left"];
            for sd in sides.iter() {
                let sn = self.tree.name(&format!("border-{}-style", sd));
                let cn = self.tree.name(&format!("border-{}-color", sd));
                let mut bst = String::new();
                let mut ci: i64 = -1;
                let mut i = 0;
                while i < names.len() {
                    if names[i] == sn {
                        bst = vals[i].clone();
                    }
                    if names[i] == cn {
                        ci = i as i64;
                    }
                    i += 1;
                }
                if !bst.is_empty() && bst != "none" && bst != "hidden" && (ci < 0 || vals[ci as usize] == "currentcolor") {
                    if ci < 0 {
                        names.push(cn);
                        vals.push(colT.clone());
                    } else {
                        vals[ci as usize] = colT.clone();
                    }
                }
            }
        }
        // (an <svg> with one side set takes the other from its viewBox,
        // svgRatioSide)
        if !self.els[at].html && self.els[at].tag == "svg" {
            let nW = self.tree.name("width");
            let nH = self.tree.name("height");
            let wt = self.tree.text(c.get(nW));
            let ht = self.tree.text(c.get(nH));
            let wpx = only_px(&wt);
            let hpx = only_px(&ht);
            let vb = view_box(&self.attrsOf(at));
            if vb.len() == 4 && is_nan(wpx) != is_nan(hpx) {
                if !is_nan(wpx) && (ht.is_empty() || ht == "auto") {
                    put_own(&mut names, &mut vals, nH, format!("{}px", js_num2(wpx * vb[3] / vb[2])));
                } else if !is_nan(hpx) && (wt.is_empty() || wt == "auto") {
                    put_own(&mut names, &mut vals, nW, format!("{}px", js_num2(hpx * vb[2] / vb[3])));
                }
            }
        }
        // (a text field's width of its size in characters, renderNode)
        let fi = self.rx[at].flags.find('I');
        if fi.is_some() {
            let size = parse_float(&self.rx[at].flags[fi.unwrap() + 1..]);
            self.rxFieldWidth(&c, &p, hasP, size, &mut names, &mut vals);
        }
        self.rxOwnMore(at, &c, &p, hasP, &mut names, &mut vals);
        let mut extra: Vec<String> = Vec::new();
        let mut xv: Vec<String> = Vec::new();
        let mut bsi: i64 = -1;
        let mut i = 0;
        while i < names.len() {
            if names[i] == self.tree.nBoxShadow {
                bsi = i as i64;
            }
            i += 1;
        }
        if bsi >= 0 && vals[bsi as usize] != "none" {
            let colT = if col >= 0 { self.tree.values[col as usize].clone() } else { String::new() };
            let bsv = vals[bsi as usize].clone();
            let (rings, drop) = self.tree.shadowLayers(&bsv, &colT);
            if !rings.is_empty() {
                extra.push("box-ring".to_string());
                xv.push(rings);
            }
            if !drop.is_empty() {
                extra.push("box-drop".to_string());
                xv.push(drop);
            }
        }
        // (the root's first body child gives its overflow to the viewport)
        let mut skipOv = false;
        if self.els[at].lower == "body" && self.els[at].html {
            let ps = self.els[at].pslot;
            if ps != 0 && self.els[ps].lower == "html" && self.els[ps].parent == 0 {
                let mut hasOv = false;
                for &n in names.iter() {
                    if n == self.tree.nOverflowX || n == self.tree.nOverflowY {
                        hasOv = true;
                    }
                }
                if hasOv && self.rxFirstBody(ps) == self.rxIdOf(at) {
                    let ox = self.tree.text(p.get(self.tree.nOverflowX));
                    let oy = self.tree.text(p.get(self.tree.nOverflowY));
                    if (ox.is_empty() || ox == "visible") && (oy.is_empty() || oy == "visible") {
                        skipOv = true;
                    }
                }
            }
        }
        let mut out = String::from("{");
        let mut first = true;
        let mut j = 0;
        while j < names.len() {
            let n = names[j];
            if skipOv && (n == self.tree.nOverflowX || n == self.tree.nOverflowY) {
                j += 1;
                continue;
            }
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&JsonValue::quote(&self.tree.names[n]));
            out.push(':');
            out.push_str(&JsonValue::quote(&vals[j]));
            j += 1;
        }
        let mut q = 0;
        while q < extra.len() {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&JsonValue::quote(&extra[q]));
            out.push(':');
            out.push_str(&JsonValue::quote(&xv[q]));
            q += 1;
        }
        out.push('}');
        out
    }

    /// what renderNode changes of a style that few have: an inset shadow
    /// that fills the box as its background, an empty box under a mask as
    /// the mask's picture, and what does not apply to a table's parts
    fn rxOwnMore(&mut self, at: usize, c: &Rc<Cs>, p: &Rc<Cs>, hasP: bool, names: &mut Vec<usize>, vals: &mut Vec<String>) {
        let mut inset: i64 = -1;
        let mut mask = false;
        let mut i = 0;
        while i < names.len() {
            if names[i] == self.tree.nBoxShadow && vals[i].contains("inset") {
                inset = i as i64;
            }
            if names[i] == self.tree.nMask || names[i] == self.tree.nWebkitMask {
                mask = true;
            }
            i += 1;
        }
        if inset >= 0 {
            let v = vals[inset as usize].clone();
            let mut lens: Vec<String> = Vec::new();
            let mut col = String::new();
            if split_comma(&v).len() == 1 {
                for t in split_value(&v).iter() {
                    if t == "inset" {
                        continue;
                    }
                    let f = parse_float(t);
                    if is_nan(f) {
                        col = t.clone();
                    } else {
                        lens.push(t.clone());
                    }
                }
            }
            if fills_box(&lens) {
                names.remove(inset as usize);
                vals.remove(inset as usize);
                let rgb = self.tree.rgba(&col);
                if rgb.len() == 4 && rgb[3] > 0.0 {
                    let bn = self.tree.name("background-color");
                    let mut bi: i64 = -1;
                    i = 0;
                    while i < names.len() {
                        if names[i] == bn {
                            bi = i as i64;
                        }
                        i += 1;
                    }
                    let under = if bi >= 0 { self.tree.rgba(&vals[bi as usize].clone()) } else { Vec::new() };
                    let t = color_over(&rgb, &under);
                    put_own(names, vals, bn, t);
                }
            }
        }
        if mask {
            let kids = self.rx[at].kids.clone();
            for &code in kids.iter() {
                if code % 4 != 1 {
                    mask = false;
                } else if let Some(t) = self.texts.get(&(code / 4)) {
                    if !no_text(t) {
                        mask = false;
                    }
                }
            }
        }
        if mask {
            let mut nm: Vec<String> = Vec::new();
            for &n in names.iter() {
                nm.push(self.tree.names[n].clone());
            }
            let bg = self.svgValue(c, "background-color");
            let rgb = self.tree.rgba(&bg);
            if mask_background(&mut nm, vals, &rgb) {
                names.clear();
                for n in nm.iter() {
                    let k = self.tree.name(n);
                    names.push(k);
                }
            }
        }
        let d = self.tree.text(c.get(self.tree.nDisplay));
        if !d.starts_with("table-") {
            return;
        }
        let row = d == "table-row" || d == "table-row-group" || d == "table-header-group" || d == "table-footer-group";
        if !row && d != "table-column" && d != "table-column-group" {
            return;
        }
        let fl = self.tree.text(c.get(self.tree.nFloat));
        let pos = self.tree.text(c.get(self.tree.nPosition));
        let pd = if hasP { self.tree.text(p.get(self.tree.nDisplay)) } else { String::new() };
        if (!fl.is_empty() && fl != "none") || pos == "absolute" || pos == "fixed" || pd.contains("flex") || pd.contains("grid") {
            return;
        }
        let off = if row { ["width", "min-width", "max-width"] } else { ["height", "min-height", "max-height"] };
        i = 0;
        while i < names.len() {
            let n = self.tree.names[names[i]].clone();
            if n == off[0] || n == off[1] || n == off[2] {
                names.remove(i);
                vals.remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// renderNode's width of a text field of `size` characters: with an
    /// auto width, in a line; a percentage in a flex row as wide as its
    /// content takes it for its least width
    fn rxFieldWidth(&mut self, c: &Rc<Cs>, p: &Rc<Cs>, hasP: bool, size: f64, names: &mut Vec<usize>, vals: &mut Vec<String>) {
        let w = self.svgValue(c, "width");
        let pd = if hasP { self.tree.text(p.get(self.tree.nDisplay)) } else { String::new() };
        let fg = pd.contains("flex") || pd.contains("grid");
        let pos = self.tree.text(c.get(self.tree.nPosition));
        let auto = w.is_empty() || w == "auto";
        let line = auto && self.tree.text(c.get(self.tree.nDisplay)) == "inline-block" && (pos.is_empty() || pos == "static" || pos == "relative") && !fg;
        let mut least = false;
        if !line && w.ends_with('%') && (pd == "flex" || pd == "inline-flex") {
            let pw = self.svgValue(p, "width");
            let mw = self.svgValue(c, "min-width");
            least = (pw.is_empty() || pw == "auto") && !self.svgValue(p, "flex-direction").contains("column") && (mw.is_empty() || mw == "auto");
        }
        if !line && !least {
            return;
        }
        let fs0 = parse_float(&self.svgValue(c, "font-size"));
        let fs = if is_nan(fs0) || fs0 == 0.0 { 13.333 } else { fs0 };
        let mono = self.svgValue(c, "font-family").contains("monospace");
        let mut fw = fs * (0.6 * size + (if mono { 0.75 } else { 1.275 }));
        if self.svgValue(c, "box-sizing") == "border-box" {
            for n in ["padding-left", "padding-right", "border-left-width", "border-right-width"].iter() {
                let v = parse_float(&self.svgValue(c, n));
                if !is_nan(v) {
                    fw += v;
                }
            }
        }
        let n = self.tree.name(if line { "width" } else { "min-width" });
        put_own(names, vals, n, format!("{}px", js_num2(fw)));
    }

    /// the id of html's first body child (0 none)
    fn rxFirstBody(&mut self, hs: usize) -> i64 {
        if hs >= self.rx.len() {
            return 0;
        }
        let kids = self.rx[hs].kids.clone();
        for &code in kids.iter() {
            if code % 4 == 1 {
                continue;
            }
            let ks = self.slotOf(code / 4);
            if self.els[ks].lower == "body" {
                return code / 4;
            }
        }
        0
    }

    /// a JSON text as a node, the same object for the same text
    fn rxJson(&mut self, text: &str) -> Option<Rc<RefCell<JsonValue>>> {
        if text.is_empty() {
            return None;
        }
        if let Some(v) = self.jsonMemo.get(text) {
            return Some(v.clone());
        }
        let p = JsonParser::parse(text.to_string());
        let v = p.borrow_mut().value();
        if !p.borrow().ok {
            return None;
        }
        if self.jsonMemo.len() >= 20000 {
            self.jsonMemo = HashMap::new();
        }
        self.jsonMemo.insert(text.to_string(), v.clone());
        Some(v)
    }

    /// a hole's JSON (webapi.js's render of it) as nodes, the nodes of the
    /// page's other DomTree walks in it ({"rx": n}) put in
    fn rxHoleNode(&mut self, text: &str) -> Option<Rc<RefCell<JsonValue>>> {
        if text.is_empty() {
            return None;
        }
        let p = JsonParser::parse(text.to_string());
        let v = p.borrow_mut().value();
        if !p.borrow().ok {
            return None;
        }
        // (a delta: the nodes it names, {"r": n}, the host keeps; one it
        // does not keep, and the hole is not had)
        // ("ax":{"r":"img"} is a role)
        let refs = text.replace("{\"r\":\"", "").contains("{\"r\":");
        if refs && !self.ext.borrow().shares {
            return None;
        }
        if refs || text.contains("\"rx\":") {
            self.holeMiss = false;
            let r = self.rxResolve(&v);
            if self.holeMiss {
                return None;
            }
            return Some(r);
        }
        Some(v)
    }
    fn rxResolve(&mut self, n: &Rc<RefCell<JsonValue>>) -> Rc<RefCell<JsonValue>> {
        if n.borrow().kind != 5 {
            return n.clone();
        }
        if n.borrow().keys.len() == 1 && n.borrow().keys[0] == "r" {
            let k = n.borrow().getInt("r", -1);
            let got = self.ext.borrow().by_n.get(&k).cloned();
            if got.is_some() {
                return got.unwrap();
            }
            self.holeMiss = true;
            return n.clone();
        }
        if n.borrow().keyAt("rx") >= 0 {
            let h = n.borrow().getInt("rx", -1);
            let got = self.ext.borrow().map.get(&h).cloned();
            if got.is_some() {
                return got.unwrap();
            }
            return n.clone();
        }
        let c = n.borrow().get("c");
        if c.borrow().kind == 4 {
            let items = c.borrow().items.clone();
            let mut out: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
            for k in items.iter() {
                out.push(self.rxResolve(k));
            }
            c.borrow_mut().items = out;
        }
        n.clone()
    }

    /// a hole's JSON webapi.js gave this walk (J) as its node; none given:
    /// its node of the last walk
    fn rxHoleTake(&mut self, k: usize, id: i64) {
        let t = match self.holeJson.get(&id) {
            Some(s) => s.clone(),
            None => return,
        };
        self.rx[k].got = true;
        self.rx[k].svgFrom = Vec::new();
        self.rx[k].complete = true;
        if self.rx[k].holeText == t && (self.rx[k].node.is_some() || t.is_empty()) {
            return;
        }
        let n = self.rxHoleNode(&t);
        // (a delta that names a node the host does not keep, or bad text:
        // not had, the walk incomplete; webapi.js renders it then)
        if n.is_none() && !t.is_empty() {
            let r = &mut self.rx[k];
            r.got = false;
            r.complete = false;
            r.holeText = String::new();
            r.node = None;
            r.kidNodes = Vec::new();
            r.ownKey = String::new();
            r.fresh = true;
            return;
        }
        // (the node it had, named now: nothing changed)
        let mut same = false;
        if n.is_some() && self.rx[k].node.is_some() {
            let a = n.clone().unwrap();
            let b = self.rx[k].node.clone().unwrap();
            same = Rc::ptr_eq(&a, &b);
        }
        if same {
            self.rx[k].holeText = t;
            return;
        }
        let r = &mut self.rx[k];
        r.holeText = t;
        r.node = n;
        r.kidNodes = Vec::new();
        r.ownKey = String::new();
        r.fresh = true;
    }

    /// Phase B: the element's node (none: display none), its children's
    /// first; the node of the last walk again when nothing in it changed
    /// rxB for an element rxPatch styled: a copy of its last node with
    /// the patched members of its style and its attributes anew, when its
    /// children are the nodes they were (None: built as rxB builds it)
    fn rxPatchNode(&mut self, at: usize, cs: usize) -> Option<Rc<RefCell<JsonValue>>> {
        let old = self.rx[at].node.clone()?;
        let codes = self.rx[at].order.clone();
        for &code in codes.iter() {
            let kind = code % 4;
            if kind == 1 {
                // (a text changed under it: X touched it, and it is styled whole)
                continue;
            }
            if kind == 2 {
                return None;
            }
            let ks = self.slotOf(code / 4);
            if ks >= self.rx.len() || self.rx[ks].fresh || self.rx[ks].walked != self.rx[ks].touch || !self.rx[ks].complete {
                return None;
            }
        }
        let os = old.borrow().get("s");
        if os.borrow().kind != 5 {
            return None;
        }
        let c = self.tree.style(cs);
        let ns = JsonValue::mkObj();
        ns.borrow_mut().keys = os.borrow().keys.clone();
        ns.borrow_mut().items = os.borrow().items.clone();
        let names = self.rx[at].patched.clone();
        for &n in names.iter() {
            let key = self.tree.names[n].clone();
            if !ns.borrow().has(&key) {
                return None;
            }
            let v = c.get(n);
            if v < 0 {
                return None;
            }
            let t = self.tree.values[v as usize].clone();
            ns.borrow_mut().put(&key, JsonValue::mkStr(t));
        }
        let o = JsonValue::mkObj();
        o.borrow_mut().keys = old.borrow().keys.clone();
        o.borrow_mut().items = old.borrow().items.clone();
        o.borrow_mut().put("s", ns);
        let a = self.rx[at].a.clone();
        if let Some(av) = self.rxJson(&a) {
            o.borrow_mut().put("a", av);
        }
        self.rx[at].patched = Vec::new();
        // (the next whole build compares with nothing: built anew)
        self.rx[at].ownKey = String::new();
        self.rx[at].node = Some(o.clone());
        self.rx[at].complete = true;
        Some(o)
    }

    fn rxB(&mut self, at: usize) -> Option<Rc<RefCell<JsonValue>>> {
        let state = self.rx[at].state;
        if state == 2 {
            return None;
        }
        let id = self.rxIdOf(at);
        if state == 3 {
            self.rxHoleTake(at, id);
            let g = self.rx[at].got;
            self.rx[at].complete = g;
            return self.rx[at].node.clone();
        }
        // (not styled again this walk: its node of the last)
        if !self.rx[at].fresh && self.rx[at].node.is_some() {
            return self.rx[at].node.clone();
        }
        self.rx[at].fresh = false;
        let cs = self.rx[at].cs;
        let pcs = self.rx[at].pcs;
        // (a style rxPatch made: the last node with those members written
        // over, its children the same nodes when they are)
        if !self.rx[at].patched.is_empty() {
            if let Some(n) = self.rxPatchNode(at, cs) {
                return Some(n);
            }
        }
        let sText = self.rxOwn(at, cs, pcs);
        let ia = self.tree.styles[cs].ia;
        let r = &self.rx[at];
        let own = format!("{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}", sText, r.a, r.ax, if ia { "1" } else { "" }, r.sc, self.els[at].tag);
        let own = format!("{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}", own, r.more, r.svg, r.svgT, r.cv);
        let codes = r.order.clone();
        let cut = r.cut;
        let own = format!("{}\u{1}{}", own, cut);
        let mut kidNodes: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        // (a text of white space only, by its place in kidNodes)
        let mut blank: Vec<usize> = Vec::new();
        let c = self.tree.style(cs);
        let how = self.rxTextHow(&c);
        let pm = if self.els[at].html { self.rxMarker(at, &c) } else { String::new() };
        if let Some(mn) = self.rxJson(&pm) {
            kidNodes.push(mn);
        }
        let pb = self.rx[at].pb.clone();
        let mut first = self.rx[at].pls != 0 || self.rx[at].pns != 0;
        if let Some(bn) = self.rxJson(&pb) {
            if bn.borrow().has("c") {
                first = false;
            }
            kidNodes.push(bn);
        }
        let mut firstAt: i64 = -1;
        let mut firstKeep = false;
        let mut firstBox: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        if first {
            firstAt = self.rxFirst(at, &codes, false, &mut firstKeep, &mut firstBox);
            if firstAt < 0 {
                firstAt = self.rxFirst(at, &codes, true, &mut firstKeep, &mut firstBox);
            }
        }
        let mut all = true;
        let mut ci: i64 = -1;
        for &code in codes.iter() {
            let kid = code / 4;
            let kind = code % 4;
            ci += 1;
            if ci == firstAt {
                for n in firstBox.iter() {
                    kidNodes.push(n.clone());
                }
                if !firstKeep {
                    continue;
                }
            }
            if kind == 1 {
                let t = match self.texts.get(&kid) {
                    Some(s) => s.clone(),
                    None => String::new(),
                };
                if t.is_empty() {
                    continue;
                }
                if blank_text(&t) {
                    blank.push(kidNodes.len());
                }
                let key = if how.is_empty() { format!("{}\u{1}{}", kid, t) } else { format!("{}\u{1}{}\u{1}{}\u{1}{}", kid, t, how, c.fontPx) };
                // (no guard in the match: Ranger's C++ read the value
                // before it knew there was one)
                let mut tn: Option<Rc<RefCell<JsonValue>>> = None;
                if let Some(p) = self.textNodes.get(&kid) {
                    if p.0 == key {
                        tn = Some(p.1.clone());
                    }
                }
                let node = if tn.is_some() {
                    tn.unwrap()
                } else {
                    let o = if how.is_empty() {
                        let o1 = JsonValue::mkObj();
                        o1.borrow_mut().put("i", JsonValue::mkInt(kid));
                        o1.borrow_mut().put("x", JsonValue::mkStr(t.clone()));
                        o1
                    } else {
                        self.rxTextNode(kid, &t, &how, &c)
                    };
                    self.textNodes.insert(kid, (key, o.clone()));
                    o
                };
                kidNodes.push(node);
                continue;
            }
            let ks = self.slotOf(kid);
            if kind == 2 {
                self.rxEl(ks);
                self.rxHoleTake(ks, kid);
                if !self.rx[ks].got {
                    all = false;
                    if self.missWhy.is_empty() {
                        self.missWhy = "no node".to_string();
                    }
                }
                if let Some(n) = self.rx[ks].node.clone() {
                    let fits = self.rxPlainHole(ks) || self.rx[ks].cs != 0 || self.rxHoleFits(&n);
                    if !fits {
                        if self.missWhy.is_empty() {
                            self.missWhy = "hole with a z-index".to_string();
                        }
                        self.rx[ks].holeBad = true;
                        self.rx[at].dirty = true;
                        self.rx[at].overOnly = false;
                        all = false;
                    }
                    kidNodes.push(n);
                }
                continue;
            }
            if let Some(n) = self.rxB(ks) {
                // (a hole DomTree could not style: one webapi.js's render of
                // this box would treat apart is not taken, and this box is
                // a hole the next walk)
                if self.rx[ks].state == 3 && self.rx[ks].cs == 0 && !self.rxPlainHole(ks) && !self.rxHoleFits(&n) {
                    if self.missWhy.is_empty() {
                        self.missWhy = format!("child {}", self.rx[ks].why);
                    }
                    self.rx[ks].holeBad = true;
                    self.rx[at].dirty = true;
                    self.rx[at].overOnly = false;
                    all = false;
                }
                kidNodes.push(n);
            }
            if !self.rx[ks].complete {
                if self.missWhy.is_empty() {
                    self.missWhy = format!("child not had: {} {}", self.rx[ks].state, self.rx[ks].why);
                }
                all = false;
            }
        }
        let pa = self.rx[at].pa.clone();
        if let Some(an) = self.rxJson(&pa) {
            kidNodes.push(an);
        }
        self.rx[at].complete = all;
        // (the same members and the same children: the same node)
        let same = {
            let r = &self.rx[at];
            r.node.is_some() && r.ownKey == own && r.kidNodes.len() == kidNodes.len() && {
                let mut eq = true;
                let mut i = 0;
                while i < kidNodes.len() {
                    if !Rc::ptr_eq(&r.kidNodes[i], &kidNodes[i]) {
                        eq = false;
                        break;
                    }
                    i += 1;
                }
                eq
            }
        };
        if same {
            return self.rx[at].node.clone();
        }
        let o = JsonValue::mkObj();
        o.borrow_mut().put("i", JsonValue::mkInt(id));
        let tag = if self.table.nodes[at].ns != "s" { self.els[at].tag.clone() } else { format!("svg:{}", self.els[at].tag) };
        o.borrow_mut().put("t", JsonValue::mkStr(tag));
        let sv = match self.rxJson(&sText) {
            Some(v) => v,
            None => JsonValue::mkObj(),
        };
        o.borrow_mut().put("s", sv);
        let a = self.rx[at].a.clone();
        if let Some(av) = self.rxJson(&a) {
            o.borrow_mut().put("a", av);
        }
        if cut > 0 {
            let a0 = o.borrow().get("a");
            let a1 = if a0.borrow().kind == 5 { copy_obj(&a0) } else { JsonValue::mkObj() };
            a1.borrow_mut().put("colspan", JsonValue::mkStr(cut.to_string()));
            o.borrow_mut().put("a", a1);
        }
        let ax = self.rx[at].ax.clone();
        if let Some(xv) = self.rxJson(&ax) {
            o.borrow_mut().put("ax", xv);
        }
        if ia {
            o.borrow_mut().put("ia", JsonValue::mkInt(1));
        }
        let sc = self.rx[at].sc.clone();
        if let Some(scv) = self.rxJson(&sc) {
            o.borrow_mut().put("sc", scv);
        }
        if !self.rx[at].svg.is_empty() {
            let sv = self.rx[at].svg.clone();
            o.borrow_mut().put("svg", JsonValue::mkStr(sv));
        }
        if !self.rx[at].more.is_empty() {
            let mp = JsonParser::parse(self.rx[at].more.clone());
            let mv = mp.borrow_mut().value();
            if mp.borrow().ok && mv.borrow().kind == 5 {
                let ks = mv.borrow().keys.clone();
                for mk in ks.iter() {
                    let v = mv.borrow().get(mk);
                    o.borrow_mut().put(mk, v);
                }
            }
        }
        let drawn = if self.rx[at].cv.is_empty() { self.rxKids(at, &c, &o, &kidNodes, &blank) } else { self.rxCanvas(at, id, &c, &o) };
        let stx = self.rx[at].svgT.clone();
        if !stx.is_empty() {
            if let Some(tv) = self.rxJson(&stx) {
                o.borrow_mut().put("c", tv);
            }
        }
        if !drawn.is_empty() {
            let arr = JsonValue::mkArr();
            arr.borrow_mut().items = drawn;
            o.borrow_mut().put("c", arr);
        }
        let r = &mut self.rx[at];
        r.ownKey = own;
        r.kidNodes = kidNodes;
        r.node = Some(o.clone());
        Some(o)
    }

    /// webapi.js canvasRender: the picture drawn on the canvas in slot at
    /// and its texts, in the canvas's box of style c; its node o clips them
    fn rxCanvas(&mut self, at: usize, id: i64, c: &Rc<Cs>, o: &Rc<RefCell<JsonValue>>) -> Vec<Rc<RefCell<JsonValue>>> {
        let mut out: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        let cp = JsonParser::parse(self.rx[at].cv.clone());
        let cv = cp.borrow_mut().value();
        if !cp.borrow().ok || cv.borrow().kind != 5 {
            return out;
        }
        let w = num_in(&cv, "w");
        let h = num_in(&cv, "h");
        let nW = self.tree.name("width");
        let nH = self.tree.name("height");
        let cw = px_or(&self.tree.text(c.get(nW)), w);
        let ch = px_or(&self.tree.text(c.get(nH)), h);
        let kx = cw / w;
        let ky = ch / h;
        let tx = cv.borrow().get("tx");
        let n = tx.borrow().count();
        let s0 = JsonValue::mkObj();
        put_str(&s0, "display", "block");
        if n > 0 {
            put_str(&s0, "position", "absolute");
            put_str(&s0, "left", "0px");
            put_str(&s0, "top", "0px");
        }
        put_str(&s0, "width", &format!("{}px", js_num2(cw)));
        put_str(&s0, "height", &format!("{}px", js_num2(ch)));
        let pic = JsonValue::mkObj();
        put_str(&pic, "i", &format!("{}c0", id));
        let png = cv.borrow().getText("png");
        put_str(&pic, "t", if png.is_empty() { "svg:svg" } else { "img" });
        pic.borrow_mut().put("s", s0);
        let pa = JsonValue::mkObj();
        if png.is_empty() {
            put_str(&pa, "viewBox", &format!("0 0 {} {}", js_num(w), js_num(h)));
        }
        pic.borrow_mut().put("a", pa);
        if png.is_empty() {
            put_str(&pic, "svg", &cv.borrow().getText("svg"));
        } else {
            put_str(&pic, "png", &png);
        }
        out.push(pic);
        let mut j = 0;
        while j < n {
            let t = tx.borrow().item(j);
            j += 1;
            let size = num_in(&t, "size") * ky;
            let px = format!("{}px", js_num2(size));
            let s = JsonValue::mkObj();
            put_str(&s, "display", "block");
            put_str(&s, "position", "absolute");
            put_str(&s, "left", &format!("{}px", js_num2(num_in(&t, "x") * kx)));
            put_str(&s, "top", &format!("{}px", js_num2(num_in(&t, "y") * ky - size * 0.89)));
            put_str(&s, "font-size", &px);
            put_str(&s, "line-height", &px);
            put_str(&s, "font-family", &t.borrow().getText("family"));
            put_str(&s, "color", &t.borrow().getText("color"));
            put_str(&s, "white-space", "pre");
            let fw = t.borrow().getText("weight");
            if fw != "400" {
                put_str(&s, "font-weight", &fw);
            }
            let fs = t.borrow().getText("style");
            if fs != "normal" {
                put_str(&s, "font-style", &fs);
            }
            let k = JsonValue::mkObj();
            put_str(&k, "i", &format!("{}c{}", id, j));
            put_str(&k, "t", "span");
            k.borrow_mut().put("s", s);
            let x = JsonValue::mkObj();
            put_str(&x, "i", &format!("{}c{}t", id, j));
            put_str(&x, "x", &t.borrow().getText("text"));
            let arr = JsonValue::mkArr();
            arr.borrow_mut().items.push(x);
            k.borrow_mut().put("c", arr);
            out.push(k);
        }
        let os = o.borrow().get("s");
        let ns = if os.borrow().kind == 5 { copy_obj(&os) } else { JsonValue::mkObj() };
        if n > 0 {
            let p = ns.borrow().getText("position");
            if p.is_empty() || p == "static" {
                put_str(&ns, "position", "relative");
            }
        }
        put_str(&ns, "overflow", "hidden");
        put_str(&ns, "overflow-x", "hidden");
        put_str(&ns, "overflow-y", "hidden");
        o.borrow_mut().put("s", ns);
        out
    }

    /// the children of the box in slot at (its node o, of style c) as the
    /// host lays them out: an inline broken around a block in it, table
    /// parts in their order and in anonymous boxes, a collapsed table's
    /// borders; blank: the places of the texts of white space
    fn rxKids(&mut self, at: usize, c: &Rc<Cs>, o: &Rc<RefCell<JsonValue>>, raw: &Vec<Rc<RefCell<JsonValue>>>, blank: &Vec<usize>) -> Vec<Rc<RefCell<JsonValue>>> {
        let pd = self.tree.text(c.get(self.tree.nDisplay));
        let mut table = pd.starts_with("table") || pd == "inline-table";
        let mut kids: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        let mut kd: Vec<String> = Vec::new();
        let mut splitOf: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        let mut splitTo: Vec<Vec<Rc<RefCell<JsonValue>>>> = Vec::new();
        let mut bi = 0;
        let mut i = 0;
        while i < raw.len() {
            let n = raw[i].clone();
            if bi < blank.len() && blank[bi] == i {
                bi += 1;
                kids.push(n);
                kd.push("#ws".to_string());
                i += 1;
                continue;
            }
            i += 1;
            let d = disp_of(&n);
            if d == "inline" && needs_split(&n) {
                let mut got: i64 = -1;
                let mut q = 0;
                while q < self.rx[at].splitOf.len() {
                    if Rc::ptr_eq(&self.rx[at].splitOf[q], &n) {
                        got = q as i64;
                    }
                    q += 1;
                }
                if self.boxKids.inh.is_empty() {
                    self.boxKids.inh = self.tree.inheritedNames();
                }
                let ps = if got >= 0 { self.rx[at].splitTo[got as usize].clone() } else { self.boxKids.split(&n) };
                for p in ps.iter() {
                    kids.push(p.clone());
                    kd.push(disp_of(p));
                }
                splitOf.push(n);
                splitTo.push(ps);
                continue;
            }
            if d.starts_with("table") {
                table = true;
            }
            kids.push(n);
            kd.push(d);
        }
        self.rx[at].splitOf = splitOf;
        self.rx[at].splitTo = splitTo;
        if !table {
            return kids;
        }
        let whole = pd == "table" || pd == "inline-table";
        if whole {
            let go = group_order(&kd);
            if !go.is_empty() {
                let mut k2: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
                let mut d2: Vec<String> = Vec::new();
                for &x in go.iter() {
                    k2.push(kids[x].clone());
                    d2.push(kd[x].clone());
                }
                kids = k2;
                kd = d2;
            }
        }
        let id = self.rxIdOf(at).to_string();
        let anon = anon_tables(&pd, &kids, &kd, &id);
        if anon.is_some() {
            kids = anon.unwrap();
        }
        if whole && self.svgValue(c, "border-collapse") == "collapse" {
            // (its style written: its own)
            let own = copy_node(o);
            let col = self.tree.text(c.get(self.tree.nColor));
            let was0 = self.rx[at].table.clone();
            let was = if was0.is_some() { was0.unwrap() } else { Rc::new(TableMemo::new()) };
            let mut now = TableMemo::new();
            kids = collapse_table(&own, &kids, &col, &was, &mut now);
            self.rx[at].table = Some(Rc::new(now));
            let s = own.borrow().get("s");
            o.borrow_mut().put("s", s);
        }
        kids
    }

    /// Z: a walk from element id under parent style psN (webapi.js's
    /// number, 0 none): "-why" DomTree does not draw it, "0" nothing to
    /// draw, "N handle" its node, or "H holes styles" when webapi.js is to
    /// render the holes first (then J and K). A hole's render may walk
    /// again under it before this walk's K.
    fn rxWalk(&mut self, f: &Vec<&str>) -> String {
        if f.len() < 8 {
            return "-bad request".to_string();
        }
        if num(f[7]) != self.session {
            return "!".to_string();
        }
        if !self.tree.hasTables || !self.hasRules {
            return "-no tables".to_string();
        }
        let id = num(f[1]);
        let psN = num(f[2]);
        let vw = parse_float(f[3]);
        let vh = parse_float(f[4]);
        let rootPx = parse_float(f[5]);
        // (what every style is of: the rule set, its flags, the viewport,
        // the root's font size)
        self.rxVirt = f[6] == "1";
        let ep = format!("{}:{}:{}:{}:{}:{}", self.cur, f[3], f[4], f[5], f[6], self.rxEpoch);
        if ep != self.rxEpKey {
            self.rxEpKey = ep;
            self.rxEp += 1;
        }
        self.rxVw = vw;
        self.rxVh = vh;
        self.rxRootPx = rootPx;
        let pcs = self.psOf(psN);
        if pcs == 0 && psN != 0 {
            return "-parent style not told".to_string();
        }
        let at = match self.slot.get(&id) {
            Some(&k) => k,
            None => 0,
        };
        if at == 0 || at >= self.rx.len() || !self.rx[at].told {
            return "-not described".to_string();
        }
        self.rxHoles = Vec::new();
        self.rxBases = Vec::new();
        self.holeJson = HashMap::new();
        self.rxRootAt = at;
        let st = self.rxA(at, pcs, false);
        self.rxRootAt = 0;
        if st == 3 {
            let w = self.rx[at].why.clone();
            let base = if w == "transition" { self.rx[at].base } else { 0 };
            if base != 0 {
                return format!("-{}\u{1}{}\u{1}{}", w, base, self.tree.styleJson(base, self.session));
            }
            return format!("-{}{}", w, self.basesText());
        }
        if st == 2 {
            return "0".to_string();
        }
        if self.ctrUsed && self.els[at].parent == 0 {
            self.ctr = Counters::new();
            self.rxCount(at, 0);
        }
        if self.rxHoles.is_empty() {
            let h = self.rxFinish(at);
            return if h.starts_with('-') { h } else { format!("N\u{1}{}", h) };
        }
        let mut holes = String::new();
        let mut styles = String::new();
        let hl = self.rxHoles.clone();
        self.rxBases = Vec::new();
        let mut sent: Vec<usize> = Vec::new();
        for &(hid, hcs) in hl.iter() {
            if !holes.is_empty() {
                holes.push(';');
            }
            let hk = self.slotOf(hid);
            let fr = self.rx[hk].svgFrom.clone();
            for &b in fr.iter() {
                self.rxBases.push(b);
            }
            let hw = if self.rx[hk].why.is_empty() || !self.rx[hk].told { format!("<{}>", self.els[hk].lower) } else { self.rx[hk].why.clone() };
            let hn = match self.holeWhy.get(&hw) {
                Some(&q) => q + 1,
                None => 1,
            };
            self.holeWhy.insert(hw, hn);
            let base = if hk < self.rx.len() && self.rx[hk].why == "transition" { self.rx[hk].base } else { 0 };
            // (its own style under that parent, when it is known in full)
            let own = if hk < self.rx.len() && hcs != 0 && self.rx[hk].pcs == hcs && !self.rx[hk].opaque && (self.rx[hk].told || self.rx[hk].own) { self.rx[hk].cs } else { 0 };
            let bs = if base != 0 { base.to_string() } else { String::new() };
            // (an animation webapi.js has not started: rxStarts)
            let starts = if hk >= self.rx.len() { "" } else if self.rx[hk].why.starts_with("property animation") { "a" } else if needs_box(&self.rx[hk].why) { "b" } else if self.rx[hk].why == "svg box" { "g" } else { "" };
            if own != 0 {
                let ia = if self.tree.styles[own].ia { "1" } else { "" };
                holes.push_str(&format!("{},{},{},{},{},{}", hid, hcs, bs, own, ia, starts));
            } else {
                holes.push_str(&format!("{},{},{},,,{}", hid, hcs, bs, starts));
            }
            for &st in [hcs, base, own].iter() {
                if st != 0 && self.tree.styles[st].sent != self.session && !sent.contains(&st) {
                    sent.push(st);
                    if !styles.is_empty() {
                        styles.push('\u{3}');
                    }
                    styles.push_str(&format!("{}\u{2}{}", st, self.tree.styleJson(st, self.session)));
                }
            }
        }
        for &s in sent.iter() {
            // (Rc: marked sent through a fresh copy)
            let c = self.tree.styles[s].clone();
            let mut n = c.copy();
            n.own = c.own;
            n.sent = self.session;
            self.tree.styles[s] = Rc::new(n);
        }
        format!("H\u{1}{}\u{1}{}{}", holes, styles, self.basesText())
    }

    /// the styles elements in an <svg> left to webapi.js had, as the end of
    /// an answer: id, style, its JSON
    fn basesText(&mut self) -> String {
        let l = self.rxBases.clone();
        let mut out = String::new();
        for &(id, cs) in l.iter() {
            out.push_str(if out.is_empty() { "\u{1}" } else { "\u{3}" });
            out.push_str(&format!("{}\u{2}{}\u{2}{}", id, cs, self.tree.styleJson(cs, self.session)));
        }
        out
    }

    /// K: the walk's nodes from element id, the holes' JSON put in: its
    /// handle ("0" none). The node of the last walk keeps its handle; a new
    /// one gets a new handle and the old is let go.
    fn rxFinish(&mut self, at: usize) -> String {
        self.missWhy = String::new();
        let n = self.rxB(at);
        if n.is_none() {
            return "0".to_string();
        }
        let node = n.unwrap();
        // (an inline holding a block is broken around it by its parent,
        // which webapi.js renders, from its JSON)
        if needs_split(&node) {
            self.rxByJs(at);
            self.rx[at].byJs = true;
            self.rx[at].state = 0;
            return "-inline root".to_string();
        }
        // (a hole under it that webapi.js did not give: it renders this one)
        if !self.rx[at].complete {
            return format!("-incomplete: {}", self.missWhy);
        }
        let old = self.rx[at].handle;
        if old > 0 && self.rx[at].handleNode.is_some() && Rc::ptr_eq(self.rx[at].handleNode.as_ref().unwrap(), &node) && self.ext.borrow().map.contains_key(&old) {
            return old.to_string();
        }
        if old > 0 {
            self.ext.borrow_mut().map.remove(&old);
        }
        self.handleN += 1;
        let h = self.handleN;
        self.ext.borrow_mut().map.insert(h, node.clone());
        let r2 = &mut self.rx[at];
        r2.handle = h;
        r2.handleNode = Some(node);
        h.to_string()
    }

    // ---- matching

    fn query(&mut self, id: i64, pe: &str) -> String {
        self.queries += 1;
        let mut hl: Vec<usize> = Vec::new();
        let mut cl: Vec<usize> = Vec::new();
        let mut ml: Vec<usize> = Vec::new();
        let r = self.queryList(id, pe, &mut hl, &mut cl, &mut ml, false);
        if r == 0 {
            return "?".to_string();
        }
        let mut hits = String::new();
        for &h in hl.iter() {
            if !hits.is_empty() {
                hits.push(',');
            }
            hits.push_str(&h.to_string());
        }
        hits.push('|');
        let mut check = String::new();
        for &c in cl.iter() {
            if !check.is_empty() {
                check.push(',');
            }
            check.push_str(&c.to_string());
        }
        hits.push_str(&check);
        // (and those it tried that do not match: one that reads more than
        // the element's own names may match the next element alike)
        hits.push('|');
        let mut k = 0;
        for &m in ml.iter() {
            if k > 0 {
                hits.push(',');
            }
            hits.push_str(&m.to_string());
            k += 1;
        }
        hits
    }

    /// the rules that match element id (or its ::pe) in hits, those left
    /// to webapi.js in check; 0 when it was not told of the element
    fn queryList(&mut self, id: i64, pe: &str, hits: &mut Vec<usize>, check: &mut Vec<usize>, miss: &mut Vec<usize>, states: bool) -> i64 {
        let at = match self.slot.get(&id) {
            Some(&k) => k,
            None => 0,
        };
        if !self.hasRules || at == 0 || !self.els[at].known {
            return 0;
        }
        let rs = self.rs.clone();
        let set = rs.borrow();
        while self.stamps.len() < set.rules.len() {
            self.stamps.push(0);
        }
        if !pe.is_empty() && !set.pes.contains_key(pe) {
            return 1;
        }
        // (elements alike in what the keys are of have the same candidates:
        // found once, until the rule set changes)
        let mut sig = String::new();
        {
            let e = &self.els[at];
            if self.scNo != 0 {
                sig.push_str(&format!("{}:", self.scNo));
            }
            sig.push_str(pe);
            sig.push_str(if e.parent == 0 { "\u{1}r" } else { "\u{1}" });
            sig.push_str(&e.tag);
            for c in e.classes.iter() {
                sig.push('.');
                sig.push_str(c);
            }
            if let Some(v) = e.attr("id") {
                sig.push('#');
                sig.push_str(v);
            }
            for n in e.names.iter() {
                sig.push('[');
                sig.push_str(n);
            }
            if !e.html {
                sig.push('!');
            }
        }
        if self.candEp != self.rxEpoch || self.candCur != self.cur {
            self.candEp = self.rxEpoch;
            self.candCur = self.cur;
            self.candAt = HashMap::new();
            self.candL = Vec::new();
        }
        let kept = match self.candAt.get(&sig) {
            Some(&q) => q as i64,
            None => -1,
        };
        let mut cand: Vec<usize> = Vec::new();
        if kept < 0 {
            self.candOf(at, pe, &mut cand);
            self.candAt.insert(sig, self.candL.len());
            self.candL.push(cand);
        }
        let ci = if kept < 0 { self.candL.len() - 1 } else { kept as usize };
        let cn = self.candL[ci].len();
        let mut i = 0;
        while i < cn {
            let r = self.candL[ci][i];
            i += 1;
            if set.flags[r] & 1 == 0 {
                continue;
            }
            let sel = set.rules[r].clone();
            if sel.js || (sel.state && !states) {
                check.push(r);
                continue;
            }
            if states {
                if self.matchSel(at, &sel) {
                    hits.push(r);
                }
                continue;
            }
            // (one whose match hung on something not told: webapi.js's)
            self.sibMiss.borrow_mut().clear();
            let hit = self.matchSel(at, &sel);
            if !self.sibMiss.borrow().is_empty() {
                check.push(r);
            } else if hit {
                hits.push(r);
            } else {
                miss.push(r);
            }
        }
        1
    }

    /// the rules whose subject may be the element in slot at (its keys'),
    /// each once
    fn candOf(&mut self, at: usize, pe: &str, cand: &mut Vec<usize>) {
        let rs = self.rs.clone();
        let set = rs.borrow();
        self.stamp += 1;
        // (the keys first: the set's maps and the stamps are read in place,
        // which no copy of them in C++ is made for)
        let mut ks: Vec<String> = Vec::new();
        {
            let e = &self.els[at];
            if let Some(v) = e.attr("id") {
                if !v.is_empty() {
                    ks.push(format!("#{}", v));
                }
            }
            for c in e.classes.iter() {
                ks.push(format!(".{}", c));
            }
            ks.push(e.tag.clone());
            if !e.html && e.tag != e.lower {
                ks.push(e.lower.clone());
            }
            ks.push("*".to_string());
            if e.parent == 0 {
                ks.push(":root".to_string());
            }
            for n in e.names.iter() {
                ks.push(format!("[{}", n.to_lowercase()));
            }
        }
        for key in ks.iter() {
            let full = if pe.is_empty() { key.clone() } else { format!("{}\u{1}{}", pe, key) };
            if let Some(&q) = set.keys.at.get(&full) {
                self.takeKey(&set, &set.keys.lists[q], 0, cand);
            }
            let mut b = 0;
            while b < set.big.len() {
                let big = set.big[b].clone();
                if let Some(&q) = big.keys.at.get(&full) {
                    self.takeKey(&set, &big.keys.lists[q], set.bases[b], cand);
                }
                b += 1;
            }
        }
    }

    fn takeKey(&mut self, set: &RuleSet, l: &Vec<usize>, base: usize, cand: &mut Vec<usize>) {
        for &r0 in l.iter() {
            let r = r0 + base;
            if set.flags[r] & 2 != 0 {
                if self.stamps[r] == self.stamp {
                    continue;
                }
                self.stamps[r] = self.stamp;
            }
            cand.push(r);
        }
    }

    /// sel matches the element in slot at
    fn matchSel(&mut self, at: usize, sel: &Sel) -> bool {
        // (the names its ancestors must have, WebKit's and Blink's
        // ancestor filter: most rules end here)
        // (made even when sel itself needs none: the selectors in its :is()
        // and :not() read it)
        self.ancestors(at);
        if !self.hasAncs(at, sel) {
            return false;
        }
        self.matchFrom(at, sel, 0)
    }

    /// whether the filter of at's ancestors, when it is made, has the names
    /// sel's ancestors must have
    fn hasAncs(&self, at: usize, sel: &Sel) -> bool {
        if self.els[at].ancGen != self.gen {
            return true;
        }
        let mut i = 0;
        while i < 4 {
            if self.els[at].anc[i] & sel.need[i] != sel.need[i] {
                return false;
            }
            i += 1;
        }
        true
    }

    /// whether slot at's own names have the bits of compound k's
    fn hasOwn(&self, at: usize, sel: &Sel, k: usize) -> bool {
        let mut i = 0;
        while i < 4 {
            if self.els[at].bits[i] & sel.parts[k].own[i] != sel.parts[k].own[i] {
                return false;
            }
            i += 1;
        }
        true
    }

    /// the filter of the names (types, ids, classes) of at's ancestors,
    /// kept in its anc
    fn ancestors(&mut self, at: usize) {
        if self.els[at].ancGen == self.gen {
            return;
        }
        let p = self.els[at].pslot;
        let mut out = vec![0, 0, 0, 0];
        if p > 0 && self.els[p].known {
            self.ancestors(p);
            let mut i = 0;
            while i < 4 {
                out[i] = self.els[p].anc[i] | self.els[p].bits[i];
                i += 1;
            }
        }
        let gen = self.gen;
        let e = &mut self.els[at];
        e.anc = out;
        e.ancGen = gen;
    }

    /// the same for a selector of :has() of the element in slot top: its
    /// first compound is to top what the combinator it starts with says
    fn relFrom(&self, at: usize, sel: &Sel, k: usize, top: usize) -> bool {
        if at == 0 || !self.els[at].known {
            return false;
        }
        if !self.hasOwn(at, sel, k) || !self.matchCompound(at, &sel.parts[k].items) {
            return false;
        }
        let last = k + 1 >= sel.parts.len();
        let comb = if last { sel.rel.clone() } else { sel.parts[k].comb.clone() };
        if comb == ">" {
            let p = self.els[at].pslot;
            if last {
                return p == top;
            }
            return self.relFrom(p, sel, k + 1, top);
        }
        if comb == " " {
            let mut a = self.els[at].pslot;
            while a > 0 && self.els[a].known {
                if last {
                    if a == top {
                        return true;
                    }
                } else if self.relFrom(a, sel, k + 1, top) {
                    return true;
                }
                a = self.els[a].pslot;
            }
            return false;
        }
        let sibs = self.prevSibs(at);
        for &q in sibs.iter() {
            if last {
                if q == top {
                    return true;
                }
            } else if self.relFrom(q, sel, k + 1, top) {
                return true;
            }
            if comb == "+" {
                return false;
            }
        }
        false
    }

    /// the element a combinator goes up to from slot at: out of the top of
    /// the shadow tree whose rules are tried its host, and no further
    fn upOf(&self, at: usize) -> usize {
        if self.ctxHost == 0 {
            return self.els[at].pslot;
        }
        if at == self.ctxHost {
            return 0;
        }
        self.treeOver(at)
    }

    fn matchFrom(&self, at: usize, sel: &Sel, k: usize) -> bool {
        // (an element it was not told of: no match; webapi.js describes
        // every ancestor before it asks)
        if at == 0 || !self.els[at].known {
            return false;
        }
        if !self.hasOwn(at, sel, k) || !self.matchCompound(at, &sel.parts[k].items) {
            return false;
        }
        if k + 1 >= sel.parts.len() {
            return true;
        }
        let comb = sel.parts[k].comb.as_str();
        if comb == ">" {
            return self.matchFrom(self.upOf(at), sel, k + 1);
        }
        if comb == " " {
            let mut a = self.upOf(at);
            while a > 0 && self.els[a].known {
                if self.matchFrom(a, sel, k + 1) {
                    return true;
                }
                a = self.upOf(a);
            }
            return false;
        }
        if comb == "+" || comb == "~" {
            let sibs = self.prevSibs(at);
            if sibs.len() == 1 && sibs[0] == 0 {
                // (not told: the walk leaves the element to webapi.js)
                self.sibMiss.borrow_mut().push("relatives not told".to_string());
                return false;
            }
            for &q in sibs.iter() {
                if self.matchFrom(q, sel, k + 1) {
                    return true;
                }
                if comb == "+" {
                    return false;
                }
            }
            return false;
        }
        false
    }

    /// the element siblings after slot at, the nearest first; [0] when not
    /// told
    fn nextSibs(&self, at: usize) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        let p = self.sibsIn(at);
        if p == 0 {
            return out;
        }
        let mut all: Vec<usize> = Vec::new();
        if !self.kidsOf(p, &mut all) {
            return vec![0];
        }
        let mut found = false;
        for &q in all.iter() {
            if found {
                out.push(q);
            } else if q == at {
                found = true;
            }
        }
        if !found {
            return vec![0];
        }
        out
    }

    /// what slot at's siblings are in: its parent, a shadow root
    fn sibsIn(&self, at: usize) -> usize {
        let p = self.els[at].pslot;
        if p == 0 {
            let u = self.table.nodes[at].up;
            if u != 0 && self.table.nodes[u].kind == 4 {
                return u;
            }
        }
        p
    }

    /// the element children of slot p in order, into out; false when it is
    /// not in the tree
    fn kidsOf(&self, p: usize, out: &mut Vec<usize>) -> bool {
        if self.table.nodes[p].kind != 1 && self.table.nodes[p].kind != 4 {
            return false;
        }
        let mut c = self.table.nodes[p].first;
        while c > 0 {
            if self.table.nodes[c].kind == 1 {
                out.push(c);
            }
            c = self.table.nodes[c].next;
        }
        true
    }

    /// the elements under slot at (its children only: kids), in the
    /// document's order, into out; false when RX was not told them all
    fn descendants(&self, at: usize, kids: bool, out: &mut Vec<usize>) -> bool {
        let mut all: Vec<usize> = Vec::new();
        if !self.kidsOf(at, &mut all) {
            return false;
        }
        for &q in all.iter() {
            out.push(q);
            if !kids && !self.descendants(q, false, out) {
                return false;
            }
        }
        true
    }

    /// the element siblings before slot at, the nearest first, from its
    /// parent's children as RX was told them; [0] when not told
    fn prevSibs(&self, at: usize) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        let p = self.sibsIn(at);
        if p == 0 {
            // (the root element: no element siblings)
            return out;
        }
        let mut all: Vec<usize> = Vec::new();
        if !self.kidsOf(p, &mut all) {
            return vec![0];
        }
        let mut n = 0;
        while n < all.len() && all[n] != at {
            n += 1;
        }
        if n >= all.len() {
            return vec![0];
        }
        while n > 0 {
            n -= 1;
            out.push(all[n]);
        }
        out
    }

    fn matchCompound(&self, at: usize, items: &Vec<Item>) -> bool {
        // (a host is only :host to the rules inside it)
        if self.ctxHost != 0 && at == self.ctxHost {
            let mut host = false;
            for s in items.iter() {
                if s.pc == P_HOST {
                    host = true;
                }
            }
            if !host {
                return false;
            }
        }
        for s in items.iter() {
            if s.kind == K_PSEUDO {
                if !self.matchPseudo(at, s) {
                    return false;
                }
                continue;
            }
            if !self.matchName(at, s) {
                return false;
            }
        }
        true
    }

    /// a type, id, class or attribute of a compound
    fn matchName(&self, at: usize, s: &Item) -> bool {
        let e = &self.els[at];
        if s.kind == K_TAG {
            if e.html {
                if e.tag != s.v {
                    return false;
                }
            } else if e.tag != s.raw && e.lower != s.v {
                return false;
            }
        } else if s.kind == K_ID {
            match e.attr("id") {
                Some(v) => {
                    if *v != s.v {
                        return false;
                    }
                }
                None => return false,
            }
        } else if s.kind == K_CLASS {
            // (by index: what an iterator hands out is a copy in C++)
            let mut i = 0;
            while i < e.classes.len() && e.classes[i] != s.v {
                i += 1;
            }
            if i >= e.classes.len() {
                return false;
            }
        } else if s.kind == K_ATTR {
            let have0 = match e.attrSel(&s.n) {
                Some(v) => v.clone(),
                None => return false,
            };
            if s.op.is_empty() {
                return true;
            }
            let ci = s.ci || (s.hci && e.html && !self.xhtml);
            let (want, have) = if ci { (s.v.to_lowercase(), have0.to_lowercase()) } else { (s.v.clone(), have0) };
            let op = s.op.as_str();
            if op == "=" && have != want {
                return false;
            }
            if op == "~=" && (want.is_empty() || !spaced(&have).contains(&format!(" {} ", want))) {
                return false;
            }
            if op == "|=" && have != want && !have.starts_with(&format!("{}-", want)) {
                return false;
            }
            if op == "^=" && (want.is_empty() || !have.starts_with(&want)) {
                return false;
            }
            if op == "$=" && (want.is_empty() || !have.ends_with(&want)) {
                return false;
            }
            if op == "*=" && (want.is_empty() || !have.contains(&want)) {
                return false;
            }
            if op == "!=" && have == want {
                return false;
            }
        }
        true
    }

    /// whether slot at is the element id or one of its ancestors
    fn inChain(&self, at: usize, id: i64) -> bool {
        if id <= 0 {
            return false;
        }
        let mut q = match self.slot.get(&id) {
            Some(&k) => k,
            None => 0,
        };
        let mut guard = 0;
        while q != 0 && guard < 100000 {
            if q == at {
                return true;
            }
            q = self.els[q].pslot;
            guard += 1;
        }
        false
    }

    /// the focused element is slot at or in it, in its shadow tree too
    /// (host: only there)
    fn focusIn(&self, at: usize, host: bool) -> bool {
        let mut q = match self.slot.get(&self.stFocus) {
            Some(&k) => k,
            None => 0,
        };
        while q != 0 {
            if host {
                q = self.table.nodes[self.treeRoot(q)].up;
            }
            if q == at {
                return true;
            }
            if !host {
                q = self.treeOver(q);
            }
        }
        false
    }

    /// the slots of id and its ancestors
    fn chainOf(&self, id: i64) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        if id <= 0 {
            return out;
        }
        let mut q = match self.slot.get(&id) {
            Some(&k) => k,
            None => 0,
        };
        while q != 0 && out.len() < 100000 {
            out.push(q);
            q = self.treeOver(q);
        }
        out
    }

    /// W: the hovered, active and focused elements (0 none) and whether the
    /// focus is visible; what came in or out of their chains styled again
    fn setStates(&mut self, h: i64, a: i64, fo: i64, fv: bool) {
        let olds = vec![self.chainOf(self.stHover), self.chainOf(self.stActive), self.chainOf(self.stFocus)];
        let fvWas = self.stFv;
        let focusWas = self.stFocus;
        self.stHover = h;
        self.stActive = a;
        self.stFocus = fo;
        self.stFv = fv;
        let news = vec![self.chainOf(h), self.chainOf(a), self.chainOf(fo)];
        let mut hit: Vec<usize> = Vec::new();
        let mut i = 0;
        while i < 3 {
            for &k in olds[i].iter() {
                if !news[i].contains(&k) && !hit.contains(&k) {
                    hit.push(k);
                }
            }
            for &k in news[i].iter() {
                if !olds[i].contains(&k) && !hit.contains(&k) {
                    hit.push(k);
                }
            }
            i += 1;
        }
        if fvWas != fv && focusWas == fo {
            if let Some(&k) = self.slot.get(&fo) {
                hit.push(k);
            }
        }
        if hit.is_empty() {
            return;
        }
        self.rxTick += 1;
        for &k in hit.iter() {
            self.rxTouchUp(k);
            self.rxDirtyDown(k);
        }
    }

    /// :host, :host() and :host-context() of the host in slot at (its
    /// argument is of the tree the host is in: matchList there)
    fn matchHost(&self, at: usize, s: &Item) -> bool {
        if s.v.is_empty() {
            return s.raw == "host";
        }
        let mut q = at;
        while q != 0 {
            for sel in s.list.iter() {
                if self.matchOuter(q, sel, 0) {
                    return true;
                }
            }
            if s.raw == "host" {
                return false;
            }
            q = self.treeOver(q);
        }
        false
    }

    /// matchFrom by the rules of the tree slot at is in: for an argument
    /// of :host(), whose own rules are the inner tree's
    fn matchOuter(&self, at: usize, sel: &Sel, k: usize) -> bool {
        if at == 0 || !self.els[at].known || !self.hasOwn(at, sel, k) {
            return false;
        }
        for x in sel.parts[k].items.iter() {
            if x.kind == K_PSEUDO && x.pc == P_HOST {
                return false;
            }
            if x.kind == K_PSEUDO && (x.pc == P_NOT || x.pc == P_IS) {
                let mut any = false;
                for l in x.list.iter() {
                    if self.matchOuter(at, l, 0) {
                        any = true;
                    }
                }
                if any == (x.pc == P_NOT) {
                    return false;
                }
                continue;
            }
            if x.kind == K_PSEUDO {
                if !self.matchPseudo(at, x) {
                    return false;
                }
                continue;
            }
            if !self.matchName(at, x) {
                return false;
            }
        }
        if k + 1 >= sel.parts.len() {
            return true;
        }
        let comb = sel.parts[k].comb.as_str();
        let mut a = self.els[at].pslot;
        while a > 0 {
            if self.matchOuter(a, sel, k + 1) {
                return true;
            }
            if comb == ">" {
                return false;
            }
            a = self.els[a].pslot;
        }
        false
    }

    /// :read-write: a text field that takes text, or edited content
    fn writable(&self, at: usize) -> bool {
        let t = self.els[at].tag.as_str();
        let mut field = t == "textarea";
        if t == "input" {
            let ty = match self.els[at].attrSel("type") {
                Some(v) => v.to_lowercase(),
                None => String::new(),
            };
            let y = ty.as_str();
            field = !(y == "checkbox" || y == "radio" || y == "button" || y == "submit" || y == "reset" || y == "image" || y == "file" || y == "hidden" || y == "range" || y == "color");
        }
        if field && self.els[at].attrSel("readonly").is_none() {
            let mut off = self.els[at].attrSel("disabled").is_some();
            let mut q = self.els[at].pslot;
            while q != 0 && !off {
                let e = &self.els[q];
                off = e.tag == "fieldset" && e.attrSel("disabled").is_some();
                q = e.pslot;
            }
            if !off {
                return true;
            }
        }
        let mut q = at;
        while q != 0 {
            let c = match self.els[q].attrSel("contenteditable") {
                Some(v) => v.to_string(),
                None => "-".to_string(),
            };
            if c.is_empty() || c == "true" {
                return true;
            }
            if c == "false" {
                return false;
            }
            q = self.els[q].pslot;
        }
        false
    }

    /// y: the states of an element only webapi.js knows
    fn treeState(&mut self, id: i64, st: &str) {
        let k = match self.slot.get(&id) {
            Some(&x) => x,
            None => 0,
        };
        if k == 0 || self.els[k].st == st {
            return;
        }
        self.els[k].st = st.to_string();
        self.table.mark(k, C_SEL);
    }

    fn matchPseudo(&self, at: usize, s: &Item) -> bool {
        let pc = s.pc;
        if pc == P_NOT {
            for sel in s.list.iter() {
                if self.hasAncs(at, sel) && self.matchFrom(at, sel, 0) {
                    return false;
                }
            }
            return true;
        }
        if pc == P_IS {
            for sel in s.list.iter() {
                if self.hasAncs(at, sel) && self.matchFrom(at, sel, 0) {
                    return true;
                }
            }
            return false;
        }
        if pc == P_FALSE {
            return false;
        }
        if pc == P_HOST {
            return self.ctxHost != 0 && at == self.ctxHost && self.matchHost(at, s);
        }
        if pc == P_JS {
            // (a state webapi.js holds: the element is its own, unless no
            // element of this kind can have it)
            let t = self.els[at].lower.as_str();
            let n = s.raw.as_str();
            if (n == "checked" && t != "input" && t != "option") || (n == "indeterminate" && t != "input") || (n == "placeholder-shown" && t != "input" && t != "textarea") || (n == "modal" && t != "dialog") || (n == "popover-open" && self.els[at].attrSel("popover").is_none()) || (n == "state" && !t.contains('-')) {
                return false;
            }
            if n == "empty" {
                let e = self.emptyOf(at);
                if e >= 0 {
                    return e == 1;
                }
            }
            // (those webapi.js told of: treeState)
            let st = &self.els[at].st;
            if n == "checked" && t == "input" {
                return st.contains('c');
            }
            if n == "indeterminate" {
                return st.contains('i');
            }
            if n == "placeholder-shown" {
                return st.contains('p');
            }
            if n == "modal" {
                return st.contains('m');
            }
            if n == "popover-open" {
                return st.contains('o');
            }
            if n == "valid" || n == "invalid" || n == "in-range" || n == "out-of-range" {
                return st.contains(if n == "valid" { 'v' } else if n == "invalid" { 'x' } else if n == "in-range" { 'r' } else { 'R' });
            }
            if n == "state" {
                let w = format!(" {} ", s.v);
                return st.contains(&w);
            }
            if n == "read-write" || n == "read-only" {
                return self.writable(at) == (n == "read-write");
            }
            self.sibMiss.borrow_mut().push(format!("selector for webapi.js :{}", n));
            return false;
        }
        if pc == P_LANG {
            let want = s.v.to_lowercase();
            let mut q = at;
            while q != 0 {
                let e = &self.els[q];
                let mut l = e.attr("xml:lang");
                if l.is_none() {
                    l = e.attr("lang");
                }
                if l.is_some() {
                    return l.unwrap().to_lowercase().starts_with(&want);
                }
                q = e.pslot;
            }
            return false;
        }
        if pc == P_DISABLED || pc == P_ENABLED {
            let t = self.els[at].tag.as_str();
            if !(t == "button" || t == "input" || t == "select" || t == "textarea" || t == "optgroup" || t == "option" || t == "fieldset") {
                return false;
            }
            let mut off = self.els[at].attrSel("disabled").is_some();
            let mut q = self.els[at].pslot;
            while q != 0 && !off {
                let e = &self.els[q];
                off = e.tag == "fieldset" && e.attrSel("disabled").is_some();
                q = e.pslot;
            }
            return off == (pc == P_DISABLED);
        }
        if pc == P_HAS {
            for rel in s.list.iter() {
                // (a class no element of the page has: none)
                if !rel.ck.is_empty() && !self.hasCls.contains_key(&rel.ck) {
                    continue;
                }
                if rel.rel == "+" || rel.rel == "~" {
                    let sibs = self.nextSibs(at);
                    if sibs.len() == 1 && sibs[0] == 0 {
                        self.sibMiss.borrow_mut().push("relatives not told".to_string());
                        return false;
                    }
                    let deep = rel.parts.len() > 1;
                    for &q in sibs.iter() {
                        if self.relFrom(q, rel, 0, at) {
                            return true;
                        }
                        if deep {
                            let mut ds: Vec<usize> = Vec::new();
                            self.descendants(q, false, &mut ds);
                            for &d in ds.iter() {
                                if self.relFrom(d, rel, 0, at) {
                                    return true;
                                }
                            }
                        } else if rel.rel == "+" {
                            break;
                        }
                    }
                } else {
                    let mut ds: Vec<usize> = Vec::new();
                    if !self.descendants(at, rel.rel == ">" && rel.parts.len() < 2, &mut ds) {
                        self.sibMiss.borrow_mut().push("relatives not told".to_string());
                        return false;
                    }
                    for &d in ds.iter() {
                        if self.relFrom(d, rel, 0, at) {
                            return true;
                        }
                    }
                }
            }
            return false;
        }
        if pc == P_TRUE {
            return true;
        }
        if pc == P_DIR {
            return s.v == "ltr";
        }
        if pc >= P_FOCUS && pc <= P_ACTIVE {
            if pc == P_HOVER {
                return self.inChain(at, self.stHover);
            }
            if pc == P_ACTIVE {
                return self.inChain(at, self.stActive);
            }
            if pc == P_FOCUS_WITHIN {
                if self.scopeOf.is_empty() {
                    return self.inChain(at, self.stFocus);
                }
                return self.focusIn(at, false);
            }
            if pc == P_FOCUS && self.table.nodes[at].shadow > 0 && self.focusIn(at, true) {
                return true;
            }
            let f = match self.slot.get(&self.stFocus) {
                Some(&k) => k,
                None => 0,
            };
            return f == at && f != 0 && (pc == P_FOCUS || self.stFv);
        }
        let parent = self.els[at].parent;
        if pc == P_ROOT {
            return parent == 0;
        }
        if pc >= P_FIRST && pc <= P_NTH_LAST_T {
            return posTest(&self.els[at], pc, s.a, s.b);
        }
        let e = &self.els[at];
        if pc == P_LINK {
            return (e.tag == "a" || e.tag == "area") && e.attrSel("href").is_some();
        }
        if pc == P_REQUIRED || pc == P_OPTIONAL {
            if !(e.tag == "input" || e.tag == "select" || e.tag == "textarea") {
                return false;
            }
            let r = e.attrSel("required").is_some();
            return if pc == P_REQUIRED { r } else { !r };
        }
        if pc == P_OPEN {
            return e.attrSel("open").is_some();
        }
        false
    }
}

/// a place test (:first-child, :nth-child(an+b)...) on an element
fn posTest(e: &El, pc: i64, a: i64, b: i64) -> bool {
    match pc {
        P_FIRST => e.pE == 1,
        P_LAST => e.pEE == 1,
        P_ONLY => e.pE == 1 && e.pEE == 1,
        P_FIRST_T => e.pT == 1,
        P_LAST_T => e.pTE == 1,
        P_ONLY_T => e.pT == 1 && e.pTE == 1,
        P_NTH => nth(a, b, e.pE),
        P_NTH_LAST => nth(a, b, e.pEE),
        P_NTH_T => nth(a, b, e.pT),
        _ => nth(a, b, e.pTE),
    }
}

fn num(s: &str) -> i64 {
    s.parse::<i64>().unwrap_or(0)
}

/// webapi.js nthMatch
fn nth(a: i64, b: i64, pos: i64) -> bool {
    if a == 0 {
        return pos == b;
    }
    let d = pos - b;
    d % a == 0 && d / a >= 0
}

/// ' ' + the value with each run of white space one space + ' '
fn spaced(v: &str) -> String {
    let mut out = String::from(" ");
    let mut ws = false;
    for ch in v.chars() {
        if ch.is_whitespace() {
            if !ws {
                out.push(' ');
            }
            ws = true;
        } else {
            out.push(ch);
            ws = false;
        }
    }
    out.push(' ');
    out
}

fn letter(n: i64) -> String {
    match char::from_u32(n as u32) {
        Some(c) => c.to_string(),
        None => String::new(),
    }
}

fn hexOf(c: char) -> i64 {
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

/// a selector webapi.js did not send: left to it
fn noSel() -> Sel {
    Sel { parts: Vec::new(), js: true, need: vec![0, 0, 0, 0], state: false, rel: String::new(), ck: String::new(), spec: vec![0, 0, 0] }
}

fn placesOf(t: &str) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    if !t.is_empty() {
        for x in t.split(',') {
            out.push(num(x) as usize);
        }
    }
    out
}

/// whether rule a (at i in the set) comes after rule b (at j) in the
/// cascade: origin, specificity, sheet, place in it
fn rankAfter(a: &RuleDecl, b: &RuleDecl, i: usize, j: usize) -> bool {
    if a.ua != b.ua {
        return b.ua;
    }
    if a.s0 != b.s0 {
        return a.s0 > b.s0;
    }
    if a.s1 != b.s1 {
        return a.s1 > b.s1;
    }
    if a.s2 != b.s2 {
        return a.s2 > b.s2;
    }
    i > j
}

/// HTML attributes whose values match in any ASCII case (webapi.js
/// HTML_CI_ATTRS)
const HTML_CI: [&str; 46] = [
    "accept", "accept-charset", "align", "alink", "axis", "bgcolor", "charset", "checked", "clear", "codetype", "color", "compact", "declare", "defer", "dir", "direction", "disabled", "enctype", "face", "frame", "hreflang", "http-equiv", "lang", "language", "link", "media", "method", "multiple", "nohref", "noresize", "noshade", "nowrap", "readonly", "rel", "rev", "rules", "scope", "scrolling", "selected", "shape", "target", "text", "type", "valign", "valuetype", "vlink",
];

/// a selector as webapi.js parsed it ({parts: [{c: [item…], comb}…]})
fn selOf(v: &Rc<RefCell<JsonValue>>) -> Sel {
    let mut sel = Sel { parts: Vec::new(), js: false, need: vec![0, 0, 0, 0], state: false, rel: v.borrow().getText("rel"), ck: String::new(), spec: vec![0, 0, 0] };
    let sp = v.borrow().get("spec");
    if sp.borrow().count() >= 3 {
        sel.spec = vec![JsonValue::intOf(&sp.borrow().item(0), 0), JsonValue::intOf(&sp.borrow().item(1), 0), JsonValue::intOf(&sp.borrow().item(2), 0)];
    }
    let parts = v.borrow().get("parts");
    let n = parts.borrow().count();
    if n == 0 {
        sel.js = true;
    }
    let mut i = 0;
    while i < n {
        let p = parts.borrow().item(i);
        let comb = p.borrow().getText("comb");
        // (a sibling combinator: webapi.js has the siblings when it asks;
        // RX has those of the elements it was told with their children)
        if i + 1 < n && (comb == "+" || comb == "~") {
            sel.state = true;
        }
        let c = p.borrow().get("c");
        let m = c.borrow().count();
        let mut all: Vec<Item> = Vec::new();
        let mut j = 0;
        while j < m {
            all.push(itemOf(&c.borrow().item(j)));
            j += 1;
        }
        selPart(&mut sel, all, comb);
        i += 1;
    }
    selNeed(&mut sel);
    sel
}

/// one compound of sel, its items as they are written
fn selPart(sel: &mut Sel, all: Vec<Item>, comb: String) {
    let mut items: Vec<Item> = Vec::new();
    let mut last: Vec<Item> = Vec::new();
    for it in all {
        if it.list.iter().any(|x| x.js) {
            sel.js = true;
        }
        if it.pc >= P_JS || (it.pc >= P_FOCUS && it.pc <= P_ACTIVE) || (it.pc >= P_HOST && it.pc <= P_ENABLED) || it.list.iter().any(|x| x.state) {
            sel.state = true;
        }
        // (the pseudo-classes last: what the element is told of first)
        if it.kind == K_PSEUDO {
            last.push(it);
        } else {
            items.push(it);
        }
    }
    for it in last {
        items.push(it);
    }
    let mut own = vec![0, 0, 0, 0];
    for x in items.iter() {
        itemBits(&mut own, x);
    }
    sel.parts.push(Part { items, comb, own });
}

/// the bits of the name x needs (none for an attribute or pseudo-class)
fn itemBits(f: &mut Vec<i64>, x: &Item) {
    if x.kind == K_CLASS {
        bloom(f, "c:", &x.v);
    } else if x.kind == K_ID {
        bloom(f, "i:", &x.v);
    } else if x.kind == K_TAG && x.v != "*" {
        bloom(f, "t:", &x.v);
    }
}

/// the names sel's ancestors must have
fn selNeed(sel: &mut Sel) {
    let mut k = 1;
    while k < sel.parts.len() {
        let cb = sel.parts[k - 1].comb.clone();
        if cb == " " || cb == ">" {
            let mut need = sel.need.clone();
            for x in sel.parts[k].items.iter() {
                itemBits(&mut need, x);
            }
            sel.need = need;
        }
        k += 1;
    }
}

/// a selector CssParse read, as selOf has it from its JSON (top: flatTop's,
/// with the specificity of the one it stood for, and no rel)
pub fn selFrom(s: &Complex, spec: &Vec<i64>, top: bool) -> Sel {
    let rel = if top { String::new() } else { s.rel.clone() };
    let mut sel = Sel { parts: Vec::new(), js: false, need: vec![0, 0, 0, 0], state: false, rel: rel, ck: String::new(), spec: vec![spec[0], spec[1], spec[2]] };
    let n = s.parts.len();
    if n == 0 {
        sel.js = true;
    }
    let mut i = 0;
    while i < n {
        let comb = s.parts[i].comb.clone();
        if i + 1 < n && (comb == "+" || comb == "~") {
            sel.state = true;
        }
        let mut all: Vec<Item> = Vec::new();
        for x in s.parts[i].c.iter() {
            all.push(itemFrom(x));
        }
        selPart(&mut sel, all, comb);
        i += 1;
    }
    selNeed(&mut sel);
    sel
}

/// a name (with its kind: "t:", "i:", "c:") into an ancestor filter: two
/// bits of 120, 30 in each of its four numbers (the same on every target)
fn wordMap(l: &str) -> HashMap<String, bool> {
    let mut m: HashMap<String, bool> = HashMap::new();
    for w in l.split(' ') {
        m.insert(w.to_string(), true);
    }
    m
}

/// an element's own names' bits in the ancestor filter
fn elBits(e: &El) -> Vec<i64> {
    let mut b = vec![0, 0, 0, 0];
    bloom(&mut b, "t:", &e.lower);
    if let Some(v) = e.attr("id") {
        if !v.is_empty() {
            bloom(&mut b, "i:", v);
        }
    }
    for c in e.classes.iter() {
        bloom(&mut b, "c:", c);
    }
    b
}

fn bloom(f: &mut Vec<i64>, kind: &str, name: &str) {
    let mut h: i64 = 5381;
    for b in kind.bytes() {
        h = (h * 33 + (b as i64)) % 1000003;
    }
    for b in name.bytes() {
        h = (h * 33 + (b as i64)) % 1000003;
    }
    let a = (h % 120) as usize;
    let c = ((h / 120) % 120) as usize;
    f[a / 30] |= 1 << (a % 30);
    f[c / 30] |= 1 << (c % 30);
}

fn newItem() -> Item {
    Item {
        kind: 0,
        v: String::new(),
        raw: String::new(),
        n: String::new(),
        op: String::new(),
        hasV: false,
        ci: false,
        hci: false,
        pc: 0,
        a: 0,
        b: 0,
        list: Vec::new(),
    }
}

/// what a pseudo-class is matched as (of: nth-child's `of` list)
fn pcOf(n: &str, of: bool) -> i64 {
    match n {
        "not" => P_NOT,
        "is" | "where" => P_IS,
        "root" => P_ROOT,
        "first-child" => P_FIRST,
        "last-child" => P_LAST,
        "only-child" => P_ONLY,
        "first-of-type" => P_FIRST_T,
        "last-of-type" => P_LAST_T,
        "only-of-type" => P_ONLY_T,
        "nth-child" => {
            if of {
                P_JS
            } else {
                P_NTH
            }
        }
        "nth-last-child" => {
            if of {
                P_JS
            } else {
                P_NTH_LAST
            }
        }
        "nth-of-type" => P_NTH_T,
        "nth-last-of-type" => P_NTH_LAST_T,
        "link" | "any-link" => P_LINK,
        "visited" | "target" | "user-invalid" | "user-valid" | "fullscreen" | "autofill" | "-webkit-autofill" => P_FALSE,
        "defined" => P_TRUE,
        "required" => P_REQUIRED,
        "optional" => P_OPTIONAL,
        "open" => P_OPEN,
        "dir" => P_DIR,
        // what webapi.js answers from state it holds, and :has()
        "focus" => P_FOCUS,
        "focus-visible" => P_FOCUS_VISIBLE,
        "focus-within" => P_FOCUS_WITHIN,
        "hover" => P_HOVER,
        "active" => P_ACTIVE,
        "host" | "host-context" => P_HOST,
        "has" => P_HAS,
        "lang" => P_LANG,
        "disabled" => P_DISABLED,
        "enabled" => P_ENABLED,
        "scope" => P_ROOT,
        "empty" | "checked" | "indeterminate" | "read-only" | "read-write" | "placeholder-shown" | "valid" | "invalid" | "in-range" | "out-of-range" | "modal" | "popover-open" | "state" => P_JS,
        // the ones webapi.js's matchPseudo answers false for
        _ => P_FALSE,
    }
}

/// a selector of the list of it, a :not(), :is() or :has()
fn itemSel(it: &mut Item, sl0: Sel) {
    let mut sl = sl0;
    if it.pc == P_HAS {
        // (webapi.js relClassNeed: a class of its subject)
        if !sl.parts.is_empty() {
            for x in sl.parts[0].items.iter() {
                if x.kind == K_CLASS {
                    sl.ck = x.v.clone();
                    break;
                }
            }
        }
        if sl.rel.is_empty() {
            sl.rel = " ".to_string();
        }
    }
    it.list.push(sl);
}

/// itemOf of an item as CssParse has it (item_json: what it writes of it)
fn itemFrom(s: &SelItem) -> Item {
    let mut it = newItem();
    if s.t == "tag" {
        it.kind = K_TAG;
        it.v = s.v.clone();
        it.raw = s.raw.clone();
    } else if s.t == "id" {
        it.kind = K_ID;
        it.v = s.v.clone();
    } else if s.t == "class" {
        it.kind = K_CLASS;
        it.v = s.v.clone();
    } else if s.t == "attr" {
        it.kind = K_ATTR;
        it.n = s.n.clone();
        it.op = s.op.clone();
        it.hasV = s.has_v;
        if s.has_v {
            it.v = s.v.clone();
        }
        it.ci = s.ci;
        it.hci = HTML_CI.contains(&it.n.as_str());
    } else if s.t == "pseudoel" {
        it.kind = K_PSEUDOEL;
        it.v = s.n.clone();
        if s.has_arg && s.n == "slotted" {
            itemArg(&mut it, &s.arg);
        }
    } else if s.t == "pseudo" {
        it.kind = K_PSEUDO;
        if s.has_arg {
            it.v = s.arg.clone();
        }
        let mut of = false;
        if s.n.starts_with("nth-") && !s.has_list {
            if s.a == s.a {
                it.a = s.a as i64;
            }
            if s.b == s.b {
                it.b = s.b as i64;
            }
            of = s.has_of;
        }
        it.pc = pcOf(&s.n, of);
        if it.pc == P_JS || it.pc == P_HOST {
            it.raw = s.n.clone();
        }
        if it.pc == P_HOST && s.has_arg {
            itemArg(&mut it, &s.arg);
        }
        if (it.pc == P_NOT || it.pc == P_IS || it.pc == P_HAS) && s.has_list {
            for x in s.list.iter() {
                let sl = selFrom(x, &x.spec, false);
                itemSel(&mut it, sl);
            }
        }
    }
    it
}

/// what webapi.js asks of a selector's text when it sends it (rsxSheet): 1
/// it reads places among siblings, 2 a sibling combinator, 4 :has()
pub fn selAsks(s: &Complex, top: bool) -> i64 {
    let mut f: i64 = 0;
    if !top && (s.rel == "+" || s.rel == "~") {
        f |= 2;
    }
    for p in s.parts.iter() {
        if p.comb == "+" || p.comb == "~" {
            f |= 2;
        }
        for x in p.c.iter() {
            if x.n.starts_with("first-") || x.n.starts_with("last-") || x.n.starts_with("only-") || x.n.starts_with("nth-") {
                f |= 1;
            }
            if x.t == "pseudo" && x.n == "has" {
                f |= 4;
            }
            for y in x.list.iter() {
                f |= selAsks(y, false);
            }
            for y in x.of.iter() {
                f |= selAsks(y, false);
            }
        }
    }
    f
}

/// the selector list a :host() or ::slotted() has as its argument's text
fn itemArg(it: &mut Item, arg: &str) {
    if let Some(l) = parse_selector_list(arg) {
        for x in l.iter() {
            let sl = selFrom(x, &x.spec, false);
            it.list.push(sl);
        }
    }
}

fn itemOf(v: &Rc<RefCell<JsonValue>>) -> Item {
    let o = v.borrow();
    let t = o.getText("t");
    let mut it = newItem();
    if t == "tag" {
        it.kind = K_TAG;
        it.v = o.getText("v");
        it.raw = o.getText("raw");
    } else if t == "id" {
        it.kind = K_ID;
        it.v = o.getText("v");
    } else if t == "class" {
        it.kind = K_CLASS;
        it.v = o.getText("v");
    } else if t == "attr" {
        it.kind = K_ATTR;
        it.n = o.getText("n");
        it.op = o.getText("op");
        it.hasV = o.has("v");
        it.v = o.getText("v");
        it.ci = o.getBool("i", false);
        it.hci = HTML_CI.contains(&it.n.as_str());
    } else if t == "pseudoel" {
        it.kind = K_PSEUDOEL;
        it.v = o.getText("n");
        if it.v == "slotted" {
            itemArg(&mut it, &o.getText("arg"));
        }
    } else if t == "pseudo" {
        it.kind = K_PSEUDO;
        let n = o.getText("n");
        it.v = o.getText("arg");
        it.a = o.getInt("a", 0);
        it.b = o.getInt("b", 0);
        let of = o.has("of");
        it.pc = pcOf(&n, of);
        if it.pc == P_JS || it.pc == P_HOST {
            it.raw = n.clone();
        }
        if it.pc == P_HOST && !it.v.is_empty() {
            let arg = it.v.clone();
            itemArg(&mut it, &arg);
        }
        if it.pc == P_NOT || it.pc == P_IS || it.pc == P_HAS {
            let l = o.get("list");
            let k = l.borrow().count();
            let mut i = 0;
            while i < k {
                let sl = selOf(&l.borrow().item(i));
                itemSel(&mut it, sl);
                i += 1;
            }
        }
    }
    it
}

/// sel has a sibling combinator (in an :is() too)
fn selSib(sel: &Sel) -> bool {
    let mut k = 0;
    while k + 1 < sel.parts.len() {
        let cb = &sel.parts[k].comb;
        if cb == "+" || cb == "~" {
            return true;
        }
        k += 1;
    }
    for p in sel.parts.iter() {
        for it in p.items.iter() {
            for x in it.list.iter() {
                if selSib(x) {
                    return true;
                }
            }
        }
    }
    false
}

/// sel has :has()
fn selHas(sel: &Sel) -> bool {
    for p in sel.parts.iter() {
        for it in p.items.iter() {
            if it.pc == P_HAS {
                return true;
            }
            for x in it.list.iter() {
                if selHas(x) {
                    return true;
                }
            }
        }
    }
    false
}

/// the compounds of sel with a :has() whose match styles other elements
/// (below: sel is left of a combinator itself, in an :is()) or reads
/// siblings: the bits of the names it needs, and 1 when siblings are in it
fn hasUps(sel: &Sel, below: bool, out: &mut Vec<Vec<i64>>) {
    let mut k = 0;
    while k < sel.parts.len() {
        let under = below || k > 0;
        let mut side = k > 0 && (sel.parts[k - 1].comb == "+" || sel.parts[k - 1].comb == "~");
        let mut has = false;
        let mut b = sel.parts[k].own.clone();
        for it in sel.parts[k].items.iter() {
            if it.pc == P_HAS {
                has = true;
                for x in it.list.iter() {
                    if x.rel == "+" || x.rel == "~" || selSib(x) {
                        side = true;
                    }
                }
                continue;
            }
            // (:where(.group):has(...): the names in it are the compound's)
            if it.pc == P_IS && it.list.len() == 1 && it.list[0].parts.len() == 1 {
                let mut i = 0;
                while i < 4 {
                    b[i] = b[i] | it.list[0].parts[0].own[i];
                    i += 1;
                }
            }
            for x in it.list.iter() {
                hasUps(x, under, out);
            }
        }
        if has && (under || side) {
            b.push(if side { 1 } else { 0 });
            addUp(&b, out);
        }
        k += 1;
    }
}

fn addUp(u: &Vec<i64>, out: &mut Vec<Vec<i64>>) {
    let mut i = 0;
    while i < out.len() {
        let mut same = true;
        let mut j = 0;
        while j < 5 {
            if out[i][j] != u[j] {
                same = false;
            }
            j += 1;
        }
        if same {
            return;
        }
        i += 1;
    }
    out.push(u.clone());
}

/// (what makes sel webapi.js's: the first pseudo-class, for a note)
/// whether a :has() in sel looks at the siblings after its element
fn hasSide(sel: &Sel) -> bool {
    for p in sel.parts.iter() {
        for it in p.items.iter() {
            for x in it.list.iter() {
                if (it.pc == P_HAS && (x.rel == "+" || x.rel == "~")) || hasSide(x) {
                    return true;
                }
            }
        }
    }
    false
}

fn put_str(o: &Rc<RefCell<JsonValue>>, k: &str, v: &str) {
    o.borrow_mut().put(k, JsonValue::mkStr(v.to_string()));
}

/// a length in px, d for any other value (webapi.js canvasRender)
fn px_or(v: &str, d: f64) -> f64 {
    let n = only_px(v);
    if n == n {
        n
    } else {
        d
    }
}

/// a number written as a member's text
fn num_in(o: &Rc<RefCell<JsonValue>>, k: &str) -> f64 {
    parse_float(&o.borrow().getText(k))
}

fn jsWhy(sel: &Sel) -> String {
    if sel.parts.is_empty() {
        return " (not told)".to_string();
    }
    let mut k = 0;
    while k + 1 < sel.parts.len() {
        let cb = &sel.parts[k].comb;
        if cb == "+" || cb == "~" {
            return format!(" {}", cb);
        }
        k += 1;
    }
    for p in sel.parts.iter() {
        for it in p.items.iter() {
            if it.pc == P_JS {
                return format!(" :{}", it.raw);
            }
            for x in it.list.iter() {
                let w = jsWhy(x);
                if !w.is_empty() {
                    return w;
                }
            }
        }
    }
    if sel.state {
        return " (state)".to_string();
    }
    String::new()
}

/// a hole that is one for its border box not being told (B)
fn needs_box(why: &str) -> bool {
    why == "transform %" || why == "::before transform %" || why == "::after transform %"
}

/// an inline value rxPatch takes: none that depends on more than the
/// element's own font size (webapi.js patchedStyle's checks)
fn rx_patchable(v: &str) -> bool {
    if v.is_empty() || v.contains('%') || v.contains("var(") || v.contains("calc(") {
        return false;
    }
    let l = v.to_lowercase();
    if l == "inherit" || l == "initial" || l == "unset" || l == "revert" || l == "revert-layer" || l.contains("currentcolor") {
        return false;
    }
    for u in ["ch", "ex", "cap", "ic", "lh", "rlh", "vw", "vh", "vmin", "vmax", "rem"].iter() {
        if l.contains(u) {
            return false;
        }
    }
    true
}
