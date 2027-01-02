// SPDX-License-Identifier: MIT
//! NodeTable -- the page's elements as one table of nodes linked by their
//! places in it, kept as webapi.js's document is, for the searches page
//! scripts make (querySelector and its kind). webapi.js tells the whole
//! document once, then each change of it: an element put in or taken out,
//! an attribute set or removed. A question follows the changes in the same
//! request (`U+0001 S U+0001 T U+0001`, records joined by U+0000, fields by
//! U+0001):
//!
//!   R session doc          start again, doc the document's number
//!   + parent before tree   elements put in under parent, before the element
//!                          before (0: last). tree: for each element
//!                          `e id ns tag n (name value)*n`, its children, `/`
//!   - id                   an element taken out with all under it
//!   a id name value        an attribute set
//!   r id name              an attribute removed
//!   q session root how sel…
//!                          the elements under root one of the selectors
//!                          matches, in tree order: `n,n,…`. how: a all, f the
//!                          first, t only those not under another found.
//!                          "!" when the session is not the one told here
//!
//! A selector is the number of its compounds, then each from the right: the
//! combinator to the next one on its left ('-' the last one's), the number
//! of its items, and six fields an item: its kind (t tag, i id, c class,
//! a attribute), its value, the tag as written or the attribute's name, the
//! operator, 1 when in any case, 1 when so in HTML elements. What else a
//! selector can hold webapi.js matches itself.

use std::collections::HashMap;

struct TabNode {
    id: i64,
    html: bool,
    tag: String,
    /// name, value, name, value, …
    attrs: Vec<String>,
    classes: Vec<String>,
    /// places in the table, 0 none
    parent: usize,
    first: usize,
    last: usize,
    prev: usize,
    next: usize,
}

impl TabNode {
    fn new(id: i64) -> TabNode {
        TabNode { id: id, html: true, tag: String::new(), attrs: Vec::new(), classes: Vec::new(), parent: 0, first: 0, last: 0, prev: 0, next: 0 }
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
    session: String,
    nodes: Vec<TabNode>,
    at: HashMap<i64, usize>,
    free: Vec<usize>,
}

fn number(s: &str) -> i64 {
    match s.parse::<i64>() {
        Ok(v) => v,
        Err(_) => 0,
    }
}

fn class_list(v: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut w = String::new();
    for ch in v.chars() {
        let c = ch as u32;
        if c == 32 || c == 9 || c == 10 || c == 12 || c == 13 {
            if !w.is_empty() {
                out.push(w);
                w = String::new();
            }
        } else {
            w.push(ch);
        }
    }
    if !w.is_empty() {
        out.push(w);
    }
    out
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
        NodeTable { session: String::new(), nodes: Vec::new(), at: HashMap::new(), free: Vec::new() }
    }

    pub fn call(&mut self, request: &str) -> String {
        let mut out = String::new();
        for rec in request.split('\u{0}') {
            let f: Vec<&str> = rec.split('\u{1}').collect();
            let op = f[0];
            if op == "R" {
                if f.len() > 2 {
                    self.session = f[1].to_string();
                    self.nodes = Vec::new();
                    self.at = HashMap::new();
                    self.free = Vec::new();
                    self.nodes.push(TabNode::new(0));
                    let d = self.make(number(f[2]));
                    self.nodes[d].html = false;
                }
            } else if self.nodes.is_empty() {
                // (told nothing yet: a new host)
                out = "!".to_string();
            } else if op == "+" {
                self.put(&f);
            } else if op == "-" {
                let k = self.find(f[1]);
                if k > 0 {
                    self.take(k);
                }
            } else if op == "a" {
                let k = self.find(f[1]);
                if k > 0 && f.len() > 3 {
                    self.set(k, f[2], f[3]);
                }
            } else if op == "r" {
                let k = self.find(f[1]);
                if k > 0 && f.len() > 2 {
                    self.unset(k, f[2]);
                }
            } else if op == "q" {
                if f.len() < 5 || f[1] != self.session {
                    return "!".to_string();
                }
                let root = self.find(f[2]);
                if root == 0 {
                    return "!".to_string();
                }
                out = self.query(root, f[3], &f);
            }
        }
        out
    }

    fn find(&self, id: &str) -> usize {
        match self.at.get(&number(id)) {
            Some(&k) => k,
            None => 0,
        }
    }

    fn make(&mut self, id: i64) -> usize {
        let mut k = self.nodes.len();
        if self.free.is_empty() {
            self.nodes.push(TabNode::new(id));
        } else {
            k = self.free[self.free.len() - 1];
            self.free.pop();
            self.nodes[k] = TabNode::new(id);
        }
        self.at.insert(id, k);
        k
    }

    /// k (in no place) put under p, before b (0: last)
    fn link(&mut self, k: usize, p: usize, b: usize) {
        let prev = if b > 0 { self.nodes[b].prev } else { self.nodes[p].last };
        self.nodes[k].parent = p;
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

    fn put(&mut self, f: &Vec<&str>) {
        if f.len() < 4 {
            return;
        }
        let top = self.find(f[1]);
        if top == 0 {
            return;
        }
        let before = if f[2] == "0" { 0 } else { self.find(f[2]) };
        let mut open: Vec<usize> = Vec::new();
        let mut i = 3;
        while i < f.len() {
            if f[i] == "/" {
                open.pop();
                i += 1;
                continue;
            }
            if i + 4 >= f.len() {
                return;
            }
            let k = self.make(number(f[i + 1]));
            self.nodes[k].html = f[i + 2].is_empty();
            self.nodes[k].tag = f[i + 3].to_string();
            let n = number(f[i + 4]) as usize;
            i += 5;
            let mut a = 0;
            while a < n && i + 1 < f.len() {
                self.nodes[k].attrs.push(f[i].to_string());
                self.nodes[k].attrs.push(f[i + 1].to_string());
                if f[i] == "class" {
                    self.nodes[k].classes = class_list(f[i + 1]);
                }
                i += 2;
                a += 1;
            }
            if open.is_empty() {
                self.link(k, top, before);
            } else {
                let p = open[open.len() - 1];
                self.link(k, p, 0);
            }
            open.push(k);
        }
    }

    fn take(&mut self, k: usize) {
        let p = self.nodes[k].parent;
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
        let mut st: Vec<usize> = Vec::new();
        st.push(k);
        while !st.is_empty() {
            let n = st[st.len() - 1];
            st.pop();
            let mut c = self.nodes[n].first;
            while c > 0 {
                st.push(c);
                c = self.nodes[c].next;
            }
            let id = self.nodes[n].id;
            self.at.remove(&id);
            self.nodes[n] = TabNode::new(0);
            self.free.push(n);
        }
    }

    fn set(&mut self, k: usize, name: &str, v: &str) {
        if name == "class" {
            self.nodes[k].classes = class_list(v);
        }
        let mut i = 0;
        while i < self.nodes[k].attrs.len() {
            if self.nodes[k].attrs[i] == name {
                self.nodes[k].attrs[i + 1] = v.to_string();
                return;
            }
            i += 2;
        }
        self.nodes[k].attrs.push(name.to_string());
        self.nodes[k].attrs.push(v.to_string());
    }

    fn unset(&mut self, k: usize, name: &str) {
        if name == "class" {
            self.nodes[k].classes = Vec::new();
        }
        let mut i = 0;
        while i < self.nodes[k].attrs.len() {
            if self.nodes[k].attrs[i] == name {
                self.nodes[k].attrs.remove(i);
                self.nodes[k].attrs.remove(i);
                return;
            }
            i += 2;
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

    fn query(&self, root: usize, how: &str, f: &Vec<&str>) -> String {
        let sels = NodeTable::selectors(f);
        let mut out: Vec<String> = Vec::new();
        let mut n = self.nodes[root].first;
        while n > 0 {
            let mut hit = false;
            for s in sels.iter() {
                if self.matches(n, s, 0) {
                    hit = true;
                    break;
                }
            }
            if hit {
                out.push(self.nodes[n].id.to_string());
                if how == "f" {
                    break;
                }
            }
            // the next one in tree order
            if self.nodes[n].first > 0 && !(hit && how == "t") {
                n = self.nodes[n].first;
                continue;
            }
            while n != root && n > 0 && self.nodes[n].next == 0 {
                n = self.nodes[n].parent;
            }
            if n == root || n == 0 {
                break;
            }
            n = self.nodes[n].next;
        }
        out.join(",")
    }

    /// the element n matches the selector's compounds from k on; the
    /// document is no element (its parent is 0)
    fn matches(&self, n: usize, sel: &Vec<QPart>, k: usize) -> bool {
        if !self.compound(n, &sel[k].items) {
            return false;
        }
        if k + 1 >= sel.len() {
            return true;
        }
        let comb = sel[k].comb.as_str();
        if comb == ">" {
            let p = self.nodes[n].parent;
            return p > 0 && self.nodes[p].parent > 0 && self.matches(p, sel, k + 1);
        }
        if comb == " " {
            let mut a = self.nodes[n].parent;
            while a > 0 && self.nodes[a].parent > 0 {
                if self.matches(a, sel, k + 1) {
                    return true;
                }
                a = self.nodes[a].parent;
            }
            return false;
        }
        let mut s = self.nodes[n].prev;
        while s > 0 {
            if self.matches(s, sel, k + 1) {
                return true;
            }
            if comb == "+" {
                return false;
            }
            s = self.nodes[s].prev;
        }
        false
    }

    fn compound(&self, n: usize, items: &Vec<QItem>) -> bool {
        let e = &self.nodes[n];
        for q in items.iter() {
            if q.kind == "t" {
                if e.html {
                    if e.tag != q.v {
                        return false;
                    }
                } else if e.tag != q.raw && e.tag.to_lowercase() != q.v {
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
                let mut at = 0;
                while i < e.attrs.len() {
                    if e.attrs[i] == want || (!e.html && q.kind == "a" && e.attrs[i].to_lowercase() == want) {
                        at = i + 1;
                        break;
                    }
                    i += 2;
                }
                if at == 0 {
                    return false;
                }
                if q.kind == "i" {
                    if e.attrs[at] != q.v {
                        return false;
                    }
                } else if !q.op.is_empty() && !NodeTable::value(&e.attrs[at], q, e.html) {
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
