// SPDX-License-Identifier: MIT
//! NodeTable -- the page's tree: every element and text of the document,
//! linked by their places in DomStyle's table of elements (`els`, `rx`: the
//! same place in each). webapi.js tells the whole document once, then each
//! change of it; DomStyle works the changes into what the selectors, the
//! styles and the render nodes read once, before the next question
//! (treeSync). The records, in a DomStyle request (fields by U+0001):
//!
//!   + parent before tree   nodes put in under parent (0: a tree that is in
//!                          no document), before the node before (0: last).
//!                          tree: for each element `e id ns tag n (name
//!                          value)*n`, its children, `/`; for a text `t id
//!                          data`; a host's shadow root, before its
//!                          children, `R id mode`, what is in it, `/` (mode
//!                          m: slots assigned by script). ns: "" HTML's, s
//!                          SVG's, x another
//!   b host id mode         a shadow root attached, empty
//!   - id                   a node taken out with all under it
//!   = id name value        an attribute set
//!   r id name              an attribute removed
//!   x id data              a text's data
//!   h id why inline hint scroll flags
//!                          what webapi.js alone knows of an element: a
//!                          letter for each reason it draws it itself
//!                          (below), its style attribute's declarations and
//!                          what its attributes stand for as such, how far
//!                          it is scrolled, flags (O: its children are all
//!                          out of flow, no virtual rows)
//!   v id,id…               drawn again: something changed at or under them
//!                          that is not in the tree ("*": anywhere)
//!   q session root how sel…
//!                          the elements under root one of the selectors
//!                          matches, in tree order: `n,n,…`. how: a all, f the
//!                          first, t only those not under another found.
//!                          "!" when the session is not the one told here
//!   c                      the tree as text (a test's)
//!
//! The reasons (why): S a shadow root, P the top layer, V virtual rows, T a
//! transition, B an animation's base style, A a CSS animation, W one of a
//! script, 3 a 3D scene, F it has the focus, D a disabled button.
//!
//! A selector is the number of its compounds, then each from the right: the
//! combinator to the next one on its left ('-' the last one's), the number
//! of its items, and six fields an item: its kind (t tag, i id, c class,
//! a attribute), its value, the tag as written or the attribute's name, the
//! operator, 1 when in any case, 1 when so in HTML elements. What else a
//! selector can hold webapi.js matches itself.

use crate::dom_style::El;

/// a place of the tree, beside the element in the same place of `els`
pub struct TreeNode {
    /// 0 none (a place no node of the tree has), 1 an element, 2 a text, 3
    /// the document, 4 a shadow root (up: its host)
    pub kind: i64,
    /// its namespace: "" HTML's, "s" SVG's, "x" another
    pub ns: String,
    /// places, 0 none
    pub up: usize,
    pub first: usize,
    pub last: usize,
    pub prev: usize,
    pub next: usize,
    /// a text's data
    pub data: String,
    /// why webapi.js draws it itself, a letter each (h)
    pub why: String,
    /// it is drawn by webapi.js: for `why`, its tag or its attributes
    pub hole: bool,
    /// a host's shadow root, 0 none
    pub shadow: usize,
    /// a shadow root whose slots a script assigns: not known here
    pub manual: bool,
    /// :empty, as of the last treeSync
    pub empty: bool,
    /// its type's number (the names of a type counted for :nth-of-type())
    pub tagN: usize,
    /// what changed since the last treeSync (C_…)
    pub chg: i64,
}

impl TreeNode {
    pub fn new() -> TreeNode {
        TreeNode { kind: 0, ns: String::new(), up: 0, first: 0, last: 0, prev: 0, next: 0, data: String::new(), why: String::new(), hole: false, shadow: 0, manual: false, empty: true, tagN: 0, chg: 0 }
    }
}

struct QItem {
    kind: String,
    v: String,
    raw: String,
    op: String,
    ci: bool,
    hci: bool,
}

struct QPart {
    comb: String,
    items: Vec<QItem>,
}

pub struct NodeTable {
    pub nodes: Vec<TreeNode>,
    /// the places something changed in since the last treeSync
    pub changed: Vec<usize>,
}

fn number(s: &str) -> i64 {
    match s.parse::<i64>() {
        Ok(v) => v,
        Err(_) => 0,
    }
}

/// its runs of white space as one space, one at each end
fn spaced(v: &str) -> String {
    let mut out = String::from(" ");
    for w in v.split_whitespace() {
        out.push_str(w);
        out.push_str(" ");
    }
    out
}

impl NodeTable {
    pub fn new() -> NodeTable {
        NodeTable { nodes: Vec::new(), changed: Vec::new() }
    }

    /// what changed at place k, for the next treeSync
    pub fn mark(&mut self, k: usize, what: i64) {
        if k == 0 {
            return;
        }
        if self.nodes[k].chg == 0 {
            self.changed.push(k);
        }
        self.nodes[k].chg = self.nodes[k].chg | what;
    }

    /// k (in no place) put under p, before b (0: last)
    pub fn link(&mut self, k: usize, p: usize, b: usize) {
        let prev = if b > 0 { self.nodes[b].prev } else { self.nodes[p].last };
        self.nodes[k].up = p;
        self.nodes[k].prev = prev;
        self.nodes[k].next = b;
        if prev > 0 {
            self.nodes[prev].next = k;
        } else {
            self.nodes[p].first = k;
        }
        if b > 0 {
            self.nodes[b].prev = k;
        } else {
            self.nodes[p].last = k;
        }
    }

    pub fn unlink(&mut self, k: usize) {
        let p = self.nodes[k].up;
        let prev = self.nodes[k].prev;
        let next = self.nodes[k].next;
        if prev > 0 {
            self.nodes[prev].next = next;
        } else if p > 0 {
            self.nodes[p].first = next;
        }
        if next > 0 {
            self.nodes[next].prev = prev;
        } else if p > 0 {
            self.nodes[p].last = prev;
        }
        self.nodes[k].up = 0;
        self.nodes[k].prev = 0;
        self.nodes[k].next = 0;
    }

    /// k, about to be told again, out of the place it has here, as far as
    /// that place still names it. What is taken out of the page stays linked
    /// under what went with it, and one of those put back alone left its old
    /// parent pointing into the page: a walk of the old tree never ended.
    pub fn unhook(&mut self, k: usize) {
        let p = self.nodes[k].up;
        if p == 0 {
            return;
        }
        let prev = self.nodes[k].prev;
        let next = self.nodes[k].next;
        if prev > 0 && self.nodes[prev].next == k {
            self.nodes[prev].next = next;
        }
        if next > 0 && self.nodes[next].prev == k {
            self.nodes[next].prev = prev;
        }
        if self.nodes[p].first == k {
            self.nodes[p].first = next;
        }
        if self.nodes[p].last == k {
            self.nodes[p].last = prev;
        }
    }

    /// the next element after n in tree order under root, 0 none; over: not
    /// what is under n
    pub fn after(&self, root: usize, n0: usize, over: bool) -> usize {
        let mut n = n0;
        let mut skip = over;
        loop {
            if !skip && self.nodes[n].first > 0 {
                n = self.nodes[n].first;
            } else {
                while n != root && n > 0 && self.nodes[n].next == 0 {
                    n = self.nodes[n].up;
                }
                if n == root || n == 0 {
                    return 0;
                }
                n = self.nodes[n].next;
            }
            if self.nodes[n].kind == 1 {
                return n;
            }
            // (a text has nothing under it)
            skip = false;
        }
    }

    /// the selectors from field 4 on
    fn selectors(f: &Vec<&str>) -> Vec<Vec<QPart>> {
        let mut out: Vec<Vec<QPart>> = Vec::new();
        let mut i = 4;
        while i < f.len() {
            let parts = number(f[i]);
            i += 1;
            let mut sel: Vec<QPart> = Vec::new();
            let mut p = 0;
            while p < parts && i + 1 < f.len() {
                let comb = f[i].to_string();
                let n = number(f[i + 1]);
                i += 2;
                let mut items: Vec<QItem> = Vec::new();
                let mut k = 0;
                while k < n && i + 5 < f.len() {
                    items.push(QItem { kind: f[i].to_string(), v: f[i + 1].to_string(), raw: f[i + 2].to_string(), op: f[i + 3].to_string(), ci: f[i + 4] == "1", hci: f[i + 5] == "1" });
                    i += 6;
                    k += 1;
                }
                sel.push(QPart { comb: comb, items: items });
                p += 1;
            }
            if sel.is_empty() {
                return Vec::new();
            }
            out.push(sel);
        }
        out
    }

    pub fn query(&self, els: &Vec<El>, ids: &Vec<i64>, root: usize, how: &str, f: &Vec<&str>) -> String {
        let sels = NodeTable::selectors(f);
        let mut out: Vec<String> = Vec::new();
        let mut n = self.after(root, root, false);
        while n > 0 {
            let mut hit = false;
            for s in sels.iter() {
                if self.matches(els, n, s, 0) {
                    hit = true;
                    break;
                }
            }
            if hit {
                out.push(ids[n].to_string());
                if how == "f" {
                    break;
                }
            }
            n = self.after(root, n, hit && how == "t");
        }
        out.join(",")
    }

    /// the element n matches the selector's compounds from k on
    fn matches(&self, els: &Vec<El>, n: usize, sel: &Vec<QPart>, k: usize) -> bool {
        if !NodeTable::compound(&els[n], &sel[k].items) {
            return false;
        }
        if k + 1 >= sel.len() {
            return true;
        }
        let comb = sel[k].comb.as_str();
        if comb == ">" {
            let p = els[n].pslot;
            return p > 0 && self.matches(els, p, sel, k + 1);
        }
        if comb == " " {
            let mut a = els[n].pslot;
            while a > 0 {
                if self.matches(els, a, sel, k + 1) {
                    return true;
                }
                a = els[a].pslot;
            }
            return false;
        }
        let mut s = self.nodes[n].prev;
        while s > 0 {
            if self.nodes[s].kind == 1 {
                if self.matches(els, s, sel, k + 1) {
                    return true;
                }
                if comb == "+" {
                    return false;
                }
            }
            s = self.nodes[s].prev;
        }
        false
    }

    fn compound(e: &El, items: &Vec<QItem>) -> bool {
        for q in items.iter() {
            if q.kind == "t" {
                if e.html {
                    if e.tag != q.v {
                        return false;
                    }
                } else if e.tag != q.raw && e.lower != q.v {
                    return false;
                }
            } else if q.kind == "c" {
                let mut has = false;
                for c in e.classes.iter() {
                    if *c == q.v {
                        has = true;
                        break;
                    }
                }
                if !has {
                    return false;
                }
            } else {
                let want = if q.kind == "i" { "id" } else { q.raw.as_str() };
                let mut i = 0;
                while i < e.names.len() {
                    if e.names[i] == want || (!e.html && q.kind == "a" && e.names[i].to_lowercase() == want) {
                        break;
                    }
                    i += 1;
                }
                if i >= e.names.len() {
                    return false;
                }
                if q.kind == "i" {
                    if e.values[i] != q.v {
                        return false;
                    }
                } else if !q.op.is_empty() && !NodeTable::value(&e.values[i], q, e.html) {
                    return false;
                }
            }
        }
        true
    }

    /// an attribute's value is what the item asks (webapi.js matchCompound)
    fn value(have0: &String, q: &QItem, html: bool) -> bool {
        let ci = q.ci || (q.hci && html);
        let have = if ci { have0.to_lowercase() } else { have0.clone() };
        let want = if ci { q.v.to_lowercase() } else { q.v.clone() };
        let op = q.op.as_str();
        if op == "=" {
            return have == want;
        }
        if op == "!=" {
            return have != want;
        }
        if op == "|=" {
            return have == want || have.starts_with(&format!("{}-", want));
        }
        if want.is_empty() {
            return false;
        }
        if op == "~=" {
            return spaced(&have).contains(&format!(" {} ", want));
        }
        if op == "^=" {
            return have.starts_with(&want);
        }
        if op == "$=" {
            return have.ends_with(&want);
        }
        if op == "*=" {
            return have.contains(&want);
        }
        true
    }
}
