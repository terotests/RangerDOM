//! What a box's children become before the host lays them out (webapi.js
//! splitInline, groupOrder, anonTables, collapseTable): an inline broken
//! around the block in it, a table's parts in their order and in the
//! anonymous boxes CSS 2.1 17.2.1 gives them, and the borders a collapsed
//! table's cells share. On the nodes as rendered (JsonValue), which are
//! shared from walk to walk: what changes is a copy.

use crate::dom_tree::{is_nan, js_num, parse_float, parse_int};
use ranger::cell::RefCell;
use rangerdom_json::JsonValue;
use std::collections::HashMap;
use std::rc::Rc;

/// the members an inline's blocks take from it
pub struct BoxKids {
    pub inh: HashMap<String, bool>,
    parts: i64,
}

/// a collapsed table's parts as the last render left them: of a part, the
/// node it was made from, what of its borders was settled, and the result
pub struct TableMemo {
    at: HashMap<String, usize>,
    src: Vec<Rc<RefCell<JsonValue>>>,
    key: Vec<String>,
    out: Vec<Rc<RefCell<JsonValue>>>,
}

/// one side of a border: its width, style, colour, and whose it is
#[derive(Clone)]
struct Side {
    w: f64,
    st: String,
    c: String,
    rank: i64,
}

/// a cell in the grid: its node, its row, its first column, and what it
/// spans
struct TblCell {
    o: Rc<RefCell<JsonValue>>,
    r: usize,
    c: usize,
    rs: usize,
    cs: usize,
    won: Vec<Side>,
}

/// a collapsed table while its borders are settled
struct Grid {
    rowO: Vec<Rc<RefCell<JsonValue>>>,
    /// the group of each row (an index of grps, -1 none)
    rowG: Vec<i64>,
    grps: Vec<Rc<RefCell<JsonValue>>>,
    /// a column: its node and its group's, -1 none (of colO)
    colC: Vec<i64>,
    colG: Vec<i64>,
    colO: Vec<Rc<RefCell<JsonValue>>>,
    cells: Vec<TblCell>,
    /// the cell at each place, by row * ncols + column, -1 none
    at: Vec<i64>,
    ncols: usize,
    tc: String,
    tcolor: String,
}

pub fn is_block_level(d: &str) -> bool {
    d == "block" || d == "list-item" || d == "table" || d == "flex" || d == "grid" || d == "flow-root" || d == "grid-lanes"
}

/// a member of a node's style ("" none)
pub fn st_text(n: &Rc<RefCell<JsonValue>>, key: &str) -> String {
    let s = n.borrow().get("s");
    if s.borrow().kind != 5 {
        return String::new();
    }
    let t = s.borrow().getText(key);
    t
}

pub fn has_style(n: &Rc<RefCell<JsonValue>>) -> bool {
    let s = n.borrow().get("s");
    let k = s.borrow().kind;
    k == 5
}

/// a node's display, the initial one for a style that does not say
pub fn disp_of(n: &Rc<RefCell<JsonValue>>) -> String {
    if !has_style(n) {
        return String::new();
    }
    let d = st_text(n, "display");
    if d.is_empty() {
        return "inline".to_string();
    }
    d
}

fn in_flow(n: &Rc<RefCell<JsonValue>>) -> bool {
    let pos = st_text(n, "position");
    if pos == "absolute" || pos == "fixed" {
        return false;
    }
    let fl = st_text(n, "float");
    fl.is_empty() || fl == "none"
}

fn is_block_node(n: &Rc<RefCell<JsonValue>>) -> bool {
    has_style(n) && is_block_level(&disp_of(n)) && in_flow(n)
}

pub fn kids_of(n: &Rc<RefCell<JsonValue>>) -> Vec<Rc<RefCell<JsonValue>>> {
    let c = n.borrow().get("c");
    if c.borrow().kind != 4 {
        return Vec::new();
    }
    let items = c.borrow().items.clone();
    items
}

fn kid_block(n: &Rc<RefCell<JsonValue>>) -> bool {
    for k in kids_of(n).iter() {
        if is_block_node(k) {
            return true;
        }
    }
    false
}

/// an inline that is to be broken around a block in it (webapi.js
/// holdsBlock, pseudoBlock: an inline further in was broken already, when
/// its parent was made)
pub fn needs_split(n: &Rc<RefCell<JsonValue>>) -> bool {
    if n.borrow().kind != 5 || disp_of(n) != "inline" {
        return false;
    }
    let pos = st_text(n, "position");
    if pos == "absolute" || pos == "fixed" {
        return false;
    }
    let t = n.borrow().getText("t");
    if t.starts_with("svg:") || t == "img" || t == "input" || t == "textarea" || t == "select" || t == "button" || t == "br" || t == "iframe" || t == "video" || t == "audio" || t == "canvas" {
        return false;
    }
    kid_block(n)
}

fn is_blank(t: &str) -> bool {
    for b in t.bytes() {
        if b != 32 && b != 9 && b != 10 && b != 13 && b != 12 {
            return false;
        }
    }
    true
}

pub fn blank_text(t: &str) -> bool {
    is_blank(t)
}

/// a copy of an object with its members (the members themselves shared)
pub fn copy_obj(n: &Rc<RefCell<JsonValue>>) -> Rc<RefCell<JsonValue>> {
    let o = JsonValue::mkObj();
    o.borrow_mut().keys = n.borrow().keys.clone();
    o.borrow_mut().items = n.borrow().items.clone();
    o
}

/// a copy of a node with a style of its own
pub fn copy_node(n: &Rc<RefCell<JsonValue>>) -> Rc<RefCell<JsonValue>> {
    let o = copy_obj(n);
    let s = n.borrow().get("s");
    let ns = if s.borrow().kind == 5 { copy_obj(&s) } else { JsonValue::mkObj() };
    o.borrow_mut().put("s", ns);
    o
}

fn del_key(o: &Rc<RefCell<JsonValue>>, key: &str) {
    let i = o.borrow().keyAt(key);
    if i >= 0 {
        o.borrow_mut().keys.remove(i as usize);
        o.borrow_mut().items.remove(i as usize);
    }
}

fn put_st(n: &Rc<RefCell<JsonValue>>, key: &str, v: &str) {
    let s = n.borrow().get("s");
    s.borrow_mut().put(key, JsonValue::mkStr(v.to_string()));
}

fn del_st(n: &Rc<RefCell<JsonValue>>, key: &str) {
    let s = n.borrow().get("s");
    del_key(&s, key);
}

fn set_kids(n: &Rc<RefCell<JsonValue>>, kids: Vec<Rc<RefCell<JsonValue>>>) {
    let arr = JsonValue::mkArr();
    arr.borrow_mut().items = kids;
    n.borrow_mut().put("c", arr);
}

/// a box no element makes
fn anon_box(id: String, d: &str, kids: Vec<Rc<RefCell<JsonValue>>>) -> Rc<RefCell<JsonValue>> {
    let o = JsonValue::mkObj();
    o.borrow_mut().put("i", JsonValue::mkStr(id));
    o.borrow_mut().put("t", JsonValue::mkStr("div".to_string()));
    let s = JsonValue::mkObj();
    s.borrow_mut().put("display", JsonValue::mkStr(d.to_string()));
    o.borrow_mut().put("s", s);
    set_kids(&o, kids);
    o
}

fn sides4() -> Vec<String> {
    vec!["left".to_string(), "right".to_string(), "top".to_string(), "bottom".to_string()]
}

impl BoxKids {
    pub fn new() -> BoxKids {
        BoxKids { inh: HashMap::new(), parts: 0 }
    }

    /// webapi.js splitInline: an inline broken around the blocks in it:
    /// what is before and after are pieces of it, the blocks go in its
    /// parent's flow as they are, with what they inherit from it
    pub fn split(&mut self, o: &Rc<RefCell<JsonValue>>) -> Vec<Rc<RefCell<JsonValue>>> {
        let mut list: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        for k in kids_of(o).iter() {
            if has_style(k) && disp_of(k) == "inline" && kid_block(k) {
                for p in self.split(k).iter() {
                    list.push(p.clone());
                }
            } else {
                list.push(k.clone());
            }
        }
        let mut out: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        let mut inline: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        let mut run: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        self.parts = 0;
        for k in list.iter() {
            if is_block_node(k) {
                if !run.is_empty() {
                    let r = run.clone();
                    self.piece(o, r, &mut inline, &mut out);
                    run = Vec::new();
                }
                out.push(self.block_out(o, k));
            } else {
                run.push(k.clone());
            }
        }
        if !run.is_empty() {
            self.piece(o, run, &mut inline, &mut out);
        }
        // the left side only on the first piece, the right only on the last
        let n = inline.len();
        let mut i = 0;
        while i < n {
            let s = inline[i].borrow().get("s");
            let keys = s.borrow().keys.clone();
            for key in keys.iter() {
                let left = key.starts_with("border-left") || key.starts_with("padding-left") || key.starts_with("margin-left");
                let right = key.starts_with("border-right") || key.starts_with("padding-right") || key.starts_with("margin-right");
                if (left && i > 0) || (right && i + 1 < n) {
                    del_key(&s, key);
                }
            }
            i += 1;
        }
        out
    }

    fn piece(&mut self, o: &Rc<RefCell<JsonValue>>, run: Vec<Rc<RefCell<JsonValue>>>, inline: &mut Vec<Rc<RefCell<JsonValue>>>, out: &mut Vec<Rc<RefCell<JsonValue>>>) {
        let mut blank = true;
        for k in run.iter() {
            if k.borrow().keyAt("x") < 0 || !is_blank(&k.borrow().getText("x")) {
                blank = false;
                break;
            }
        }
        if blank {
            return;
        }
        let f = copy_node(o);
        set_kids(&f, run);
        if !inline.is_empty() {
            let id = format!("{}f{}", o.borrow().getText("i"), self.parts);
            self.parts += 1;
            f.borrow_mut().put("i", JsonValue::mkStr(id));
        }
        inline.push(f.clone());
        out.push(f);
    }

    /// a block of an inline o in the flow of o's parent: with what it
    /// inherits from o, its relative offset and its opacity
    fn block_out(&mut self, o: &Rc<RefCell<JsonValue>>, b: &Rc<RefCell<JsonValue>>) -> Rc<RefCell<JsonValue>> {
        let c = copy_obj(b);
        let s = JsonValue::mkObj();
        let os = o.borrow().get("s");
        let bs = b.borrow().get("s");
        let ok = os.borrow().keys.clone();
        for k in ok.iter() {
            if self.inh.contains_key(k) {
                let v = os.borrow().get(k);
                s.borrow_mut().put(k, v);
            }
        }
        let bk = bs.borrow().keys.clone();
        for k in bk.iter() {
            let v = bs.borrow().get(k);
            s.borrow_mut().put(k, v);
        }
        let rel = st_text(o, "position") == "relative";
        let bp = st_text(b, "position");
        for sd in sides4().iter() {
            if !rel || !os.borrow().has(sd) {
                continue;
            }
            if bp.is_empty() || bp == "static" {
                if !bs.borrow().has(sd) {
                    let v = os.borrow().get(sd);
                    s.borrow_mut().put(sd, v);
                }
            } else if bp == "relative" {
                // (both offsets: the inline's as rel-top and so on)
                let v = os.borrow().get(sd);
                s.borrow_mut().put(&format!("rel-{}", sd), v);
            }
        }
        if rel && (bp.is_empty() || bp == "static") {
            s.borrow_mut().put("position", JsonValue::mkStr("relative".to_string()));
        }
        if os.borrow().has("opacity") && !bs.borrow().has("opacity") {
            let v = os.borrow().get("opacity");
            s.borrow_mut().put("opacity", v);
        }
        c.borrow_mut().put("s", s);
        c
    }
}

fn is_group(d: &str) -> bool {
    d == "table-row-group" || d == "table-header-group" || d == "table-footer-group"
}

/// (webapi.js TABLE_GROUP)
fn is_part(d: &str) -> bool {
    is_group(d) || d == "table-caption" || d == "table-column" || d == "table-column-group"
}

fn index_of(kd: &Vec<String>, v: &str) -> i64 {
    let mut i = 0;
    while i < kd.len() {
        if kd[i] == v {
            return i as i64;
        }
        i += 1;
    }
    -1
}

/// webapi.js groupOrder: a table's first header group before its rows and
/// its first footer group after them (empty: as they are)
pub fn group_order(kd: &Vec<String>) -> Vec<usize> {
    let h = index_of(kd, "table-header-group");
    let f = index_of(kd, "table-footer-group");
    let mut out: Vec<usize> = Vec::new();
    if h < 0 && f < 0 {
        return out;
    }
    let mut mid: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < kd.len() {
        if i as i64 != h && i as i64 != f {
            mid.push(i);
        }
        i += 1;
    }
    // (columns and captions stay ahead of the header)
    let mut lead = 0;
    while lead < mid.len() && lead_part(&kd[mid[lead]]) {
        lead += 1;
    }
    let mut j = 0;
    while j < lead {
        out.push(mid[j]);
        j += 1;
    }
    if h >= 0 {
        out.push(h as usize);
    }
    while j < mid.len() {
        out.push(mid[j]);
        j += 1;
    }
    if f >= 0 {
        out.push(f as usize);
    }
    out
}

fn lead_part(d: &str) -> bool {
    d == "#ws" || d == "table-column" || d == "table-column-group" || d == "table-caption"
}

/// webapi.js anonTables: the children kids (of displays kd) of a box of
/// display pd, table parts out of their place in anonymous ones; None when
/// they stay as they are
pub fn anon_tables(pd: &str, kids: &Vec<Rc<RefCell<JsonValue>>>, kd: &Vec<String>, id: &str) -> Option<Vec<Rc<RefCell<JsonValue>>>> {
    if pd == "table-row" {
        return anon_cells(kids, kd, id);
    }
    if pd == "table-column-group" || pd == "flex" || pd == "inline-flex" || pd == "grid" || pd == "inline-grid" {
        return None;
    }
    // (in a table or a row group, cells only are wrapped: in a row)
    let inTable = pd == "table" || pd == "inline-table" || is_group(pd);
    let mut has = false;
    for d in kd.iter() {
        if d == "table-cell" || (!inTable && (d == "table-row" || is_part(d))) {
            has = true;
            break;
        }
    }
    if !has {
        return None;
    }
    let mut out: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
    let mut k = 0;
    while k < kids.len() {
        if kd[k] != "table-cell" && (inTable || (kd[k] != "table-row" && !is_part(&kd[k]))) {
            out.push(kids[k].clone());
            k += 1;
            continue;
        }
        // the run's rows: a row or a group, or a row of cells to make
        let mut cells: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        let mut rows: Vec<Vec<Rc<RefCell<JsonValue>>>> = Vec::new();
        let mut rd: Vec<String> = Vec::new();
        while k < kids.len() {
            let d = kd[k].clone();
            if d == "table-cell" {
                cells.push(kids[k].clone());
            } else if !inTable && (d == "table-row" || is_part(&d)) {
                if !cells.is_empty() {
                    rows.push(cells.clone());
                    rd.push(String::new());
                    cells = Vec::new();
                }
                rows.push(vec![kids[k].clone()]);
                rd.push(d);
            } else if d != "#ws" {
                break;
            }
            k += 1;
        }
        if !cells.is_empty() {
            rows.push(cells.clone());
            rd.push(String::new());
        }
        let mut order: Vec<usize> = Vec::new();
        if !inTable {
            let mut rd1: Vec<String> = Vec::new();
            for d in rd.iter() {
                rd1.push(if d.is_empty() { "table-row".to_string() } else { d.clone() });
            }
            order = group_order(&rd1);
        }
        let mut parts: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        let mut i = 0;
        while i < rows.len() {
            let r = if order.is_empty() { i } else { order[i] };
            if rd[r].is_empty() {
                parts.push(anon_box(format!("{}ar{}-{}", id, out.len(), i), "table-row", rows[r].clone()));
            } else {
                parts.push(rows[r][0].clone());
            }
            i += 1;
        }
        if inTable {
            for p in parts.iter() {
                out.push(p.clone());
            }
            continue;
        }
        let tid = format!("{}at{}", id, out.len());
        out.push(anon_box(tid, if pd == "inline" { "inline-table" } else { "table" }, parts));
    }
    Some(out)
}

fn is_other(d: &str) -> bool {
    d != "table-cell" && d != "#ws" && d != "none" && d != "table-row" && !is_part(d)
}

/// webapi.js anonCells: what is not a cell in a row, a run of it, in an
/// anonymous cell
fn anon_cells(kids: &Vec<Rc<RefCell<JsonValue>>>, kd: &Vec<String>, id: &str) -> Option<Vec<Rc<RefCell<JsonValue>>>> {
    let mut any = false;
    for d in kd.iter() {
        if is_other(d) {
            any = true;
            break;
        }
    }
    if !any {
        return None;
    }
    let mut out: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
    let mut k = 0;
    while k < kids.len() {
        // (white space before a run is in it: only that between two cells
        // goes)
        let mut nx = k;
        while nx < kids.len() && kd[nx] == "#ws" {
            nx += 1;
        }
        let run0 = nx < kids.len() && is_other(&kd[nx]);
        if !run0 {
            if kd[k] != "#ws" {
                out.push(kids[k].clone());
            }
            k += 1;
            continue;
        }
        let mut run: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        while k < kids.len() && kd[k] != "table-cell" {
            run.push(kids[k].clone());
            k += 1;
        }
        let cid = format!("{}ac{}", id, out.len());
        out.push(anon_box(cid, "table-cell", run));
    }
    Some(out)
}

fn style_rank(s: &str) -> i64 {
    match s {
        "double" => 8,
        "solid" => 7,
        "dashed" => 6,
        "dotted" => 5,
        "ridge" => 4,
        "outset" => 3,
        "groove" => 2,
        "inset" => 1,
        _ => 0,
    }
}

fn no_side() -> Side {
    Side { w: 0.0, st: "none".to_string(), c: String::new(), rank: 0 }
}

fn color_of(o: &Rc<RefCell<JsonValue>>, inh: &str) -> String {
    let c = st_text(o, "color");
    if c.is_empty() {
        return inh.to_string();
    }
    c
}

fn side_of(o: &Rc<RefCell<JsonValue>>, sd: &str, rank: i64, inh: &str) -> Side {
    let mut st = st_text(o, &format!("border-{}-style", sd));
    if st.is_empty() {
        st = "none".to_string();
    }
    let mut w = 0.0;
    if st != "none" && st != "hidden" {
        w = parse_float(&st_text(o, &format!("border-{}-width", sd)));
        if is_nan(w) {
            w = 0.0;
        }
    }
    let mut c = st_text(o, &format!("border-{}-color", sd));
    if c.is_empty() || c == "currentcolor" {
        c = color_of(o, inh);
    }
    Side { w, st, c, rank }
}

/// CSS 2.1 17.6.2.1: whether b wins over a
fn beats(a: &Side, b: &Side) -> bool {
    if a.st == "hidden" {
        return false;
    }
    if b.st == "hidden" {
        return true;
    }
    if a.st == "none" && b.st != "none" {
        return true;
    }
    if b.st == "none" {
        return false;
    }
    if a.w != b.w {
        return b.w > a.w;
    }
    let ra = style_rank(&a.st);
    let rb = style_rank(&b.st);
    if ra != rb {
        return rb > ra;
    }
    b.rank > a.rank
}

fn better(a: Side, b: Side) -> Side {
    if beats(&a, &b) {
        return b;
    }
    a
}

/// (of two of a kind the one to the left, or above, wins)
fn ahead(a: Side, b: Side, first: bool) -> Side {
    if beats(&a, &b) {
        return b;
    }
    if first && a.w == b.w && a.st == b.st && a.rank == b.rank {
        return b;
    }
    a
}

fn attr_num(o: &Rc<RefCell<JsonValue>>, name: &str) -> usize {
    let a = o.borrow().get("a");
    if a.borrow().kind != 5 {
        return 1;
    }
    let v = parse_int(&a.borrow().getText(name));
    if is_nan(v) || v < 1.0 {
        return 1;
    }
    v as usize
}

fn put_side(n: &Rc<RefCell<JsonValue>>, sd: &str, b: &Side, half: bool) {
    let sn = format!("border-{}-style", sd);
    let wn = format!("border-{}-width", sd);
    let cn = format!("border-{}-color", sd);
    if b.st == "hidden" || b.st == "none" || b.w == 0.0 {
        del_st(n, &sn);
        del_st(n, &wn);
        del_st(n, &cn);
        return;
    }
    put_st(n, &sn, &b.st);
    put_st(n, &wn, &format!("{}px", js_num(if half { b.w / 2.0 } else { b.w })));
    put_st(n, &cn, &b.c);
}

impl Grid {
    fn cell_at(&self, r: i64, c: i64) -> i64 {
        if r < 0 || c < 0 || c as usize >= self.ncols || r as usize >= self.rowO.len() {
            return -1;
        }
        self.at[(r as usize) * self.ncols + (c as usize)]
    }
    fn grp_color(&self, r: usize) -> String {
        let g = self.rowG[r];
        if g < 0 {
            return self.tc.clone();
        }
        color_of(&self.grps[g as usize], &self.tc)
    }
    fn row_color(&self, r: usize) -> String {
        color_of(&self.rowO[r], &self.grp_color(r))
    }

    /// the winner on one side of a cell, against what is across
    fn edge(&self, k: usize, sd: &str, tbl: &Rc<RefCell<JsonValue>>) -> Side {
        let cell = &self.cells[k];
        let opp = match sd {
            "left" => "right",
            "right" => "left",
            "top" => "bottom",
            _ => "top",
        };
        let n = self.ncols as i64;
        let nr = self.rowO.len() as i64;
        let r0 = cell.r as i64;
        let r1 = r0 + cell.rs as i64 - 1;
        let c0 = cell.c as i64;
        let c1 = c0 + cell.cs as i64 - 1;
        let mut w = side_of(&cell.o, sd, 6, &self.row_color(cell.r));
        if sd == "left" || sd == "right" {
            let lf = sd == "left";
            let out = if lf { c0 == 0 } else { c1 == n - 1 };
            let mut y = r0;
            while out && y <= r1 {
                let yu = y as usize;
                w = better(w, side_of(&self.rowO[yu], sd, 5, &self.grp_color(yu)));
                let g = self.rowG[yu];
                if g >= 0 {
                    w = better(w, side_of(&self.grps[g as usize], sd, 4, &self.tc));
                }
                y += 1;
            }
            let cx = if lf { c0 } else { c1 };
            let nc = self.colC.len() as i64;
            let mut cg: i64 = -2;
            if cx < nc {
                w = better(w, side_of(&self.colO[self.colC[cx as usize] as usize], sd, 3, &self.tc));
                cg = self.colG[cx as usize];
                let by = if lf { cx - 1 } else { cx + 1 };
                let edge = by < 0 || by >= nc || self.colG[by as usize] != cg;
                if cg >= 0 && edge {
                    w = better(w, side_of(&self.colO[cg as usize], sd, 2, &self.tc));
                }
            }
            let nx = if lf { c0 - 1 } else { c1 + 1 };
            if nx < 0 || nx >= n {
                return better(w, side_of(tbl, sd, 1, &self.tcolor));
            }
            let nb = self.cell_at(r0, nx);
            if nb >= 0 {
                let no = &self.cells[nb as usize];
                // (the row's colour over the table's, its group's is not
                // looked at: webapi.js edge)
                w = ahead(w, side_of(&no.o, opp, 6, &color_of(&self.rowO[no.r], &self.tc)), lf);
                if nx < nc {
                    let ncc = self.colC[nx as usize];
                    let ncg = self.colG[nx as usize];
                    w = ahead(w, side_of(&self.colO[ncc as usize], opp, 3, &self.tc), lf);
                    if ncg >= 0 && ncg != ncc && cg != ncg {
                        w = ahead(w, side_of(&self.colO[ncg as usize], opp, 2, &self.tc), lf);
                    }
                }
            }
            return w;
        }
        let up = sd == "top";
        let ro = (if up { r0 } else { r1 }) as usize;
        let g = self.rowG[ro];
        w = better(w, side_of(&self.rowO[ro], sd, 5, &self.grp_color(ro)));
        let ny = if up { r0 - 1 } else { r1 + 1 };
        let out = ny < 0 || ny >= nr;
        if g >= 0 {
            let edge = out || self.rowG[ny as usize] != g;
            if edge {
                w = better(w, side_of(&self.grps[g as usize], sd, 4, &self.tc));
            }
        }
        if out {
            let mut x = c0;
            while x <= c1 && x < self.colC.len() as i64 {
                let cc = self.colC[x as usize];
                let cg = self.colG[x as usize];
                w = better(w, side_of(&self.colO[cc as usize], sd, 3, &self.tc));
                if cg >= 0 {
                    w = better(w, side_of(&self.colO[cg as usize], sd, 2, &self.tc));
                }
                x += 1;
            }
            return better(w, side_of(tbl, sd, 1, &self.tcolor));
        }
        let yu = ny as usize;
        w = ahead(w, side_of(&self.rowO[yu], opp, 5, &self.grp_color(yu)), up);
        let g2 = self.rowG[yu];
        if g2 >= 0 && g2 != g {
            w = ahead(w, side_of(&self.grps[g2 as usize], opp, 4, &self.tc), up);
        }
        let nb = self.cell_at(ny, c0);
        if nb >= 0 {
            let no = &self.cells[nb as usize];
            w = ahead(w, side_of(&no.o, opp, 6, &color_of(&self.rowO[no.r], &self.tc)), up);
        }
        w
    }

    fn is_outer(&self, k: usize, sd: &str) -> bool {
        let c = &self.cells[k];
        match sd {
            "left" => c.c == 0,
            "right" => c.c + c.cs == self.ncols,
            "top" => c.r == 0,
            _ => c.r + c.rs == self.rowO.len(),
        }
    }
}

impl TableMemo {
    pub fn new() -> TableMemo {
        TableMemo { at: HashMap::new(), src: Vec::new(), key: Vec::new(), out: Vec::new() }
    }
    fn had(&self, id: &str, n: &Rc<RefCell<JsonValue>>, key: &str) -> Option<Rc<RefCell<JsonValue>>> {
        let i = match self.at.get(id) {
            Some(&x) => x,
            None => return None,
        };
        if !Rc::ptr_eq(&self.src[i], n) || self.key[i] != key {
            return None;
        }
        Some(self.out[i].clone())
    }
    fn keep(&mut self, id: String, n: &Rc<RefCell<JsonValue>>, key: String, o: &Rc<RefCell<JsonValue>>) {
        self.at.insert(id, self.src.len());
        self.src.push(n.clone());
        self.key.push(key);
        self.out.push(o.clone());
    }

    /// the same children as a part's last result has
    fn same_kids(o: &Rc<RefCell<JsonValue>>, kids: &Vec<Rc<RefCell<JsonValue>>>) -> bool {
        let c = kids_of(o);
        if c.len() != kids.len() {
            return false;
        }
        let mut i = 0;
        while i < kids.len() {
            if !Rc::ptr_eq(&c[i], &kids[i]) {
                return false;
            }
            i += 1;
        }
        true
    }

    /// a row, a group or a column of a collapsed table: it draws no border
    /// of its own (kids: its children now, none given for a column)
    fn bare(&mut self, was: &Rc<TableMemo>, n: &Rc<RefCell<JsonValue>>, kids: Option<Vec<Rc<RefCell<JsonValue>>>>) -> Rc<RefCell<JsonValue>> {
        let id = n.borrow().getText("i");
        let old = was.had(&id, n, "-");
        if old.is_some() {
            let o = old.unwrap();
            let same = match kids.as_ref() {
                Some(k) => TableMemo::same_kids(&o, k),
                None => true,
            };
            if same {
                self.keep(id, n, "-".to_string(), &o);
                return o;
            }
        }
        let o = copy_node(n);
        for sd in sides4().iter() {
            del_st(&o, &format!("border-{}-style", sd));
            del_st(&o, &format!("border-{}-width", sd));
        }
        if let Some(k) = kids {
            set_kids(&o, k);
        }
        self.keep(id, n, "-".to_string(), &o);
        o
    }
}

/// webapi.js collapseTable: the borders of a collapsed table tbl (a node
/// whose style is its own, written here) settled among its parts kids.
/// The parts as they are drawn; was is what the last render kept, and now
/// what this one keeps.
pub fn collapse_table(tbl: &Rc<RefCell<JsonValue>>, kids: &Vec<Rc<RefCell<JsonValue>>>, tcolor: &str, was: &Rc<TableMemo>, now: &mut TableMemo) -> Vec<Rc<RefCell<JsonValue>>> {
    let mut g = Grid {
        rowO: Vec::new(),
        rowG: Vec::new(),
        grps: Vec::new(),
        colC: Vec::new(),
        colG: Vec::new(),
        colO: Vec::new(),
        cells: Vec::new(),
        at: Vec::new(),
        ncols: 0,
        tc: color_of(tbl, tcolor),
        tcolor: tcolor.to_string(),
    };
    let mut capt = false;
    for k in kids.iter() {
        let d = disp_of(k);
        if d == "table-caption" {
            capt = true;
        } else if d == "table-row" {
            g.rowO.push(k.clone());
            g.rowG.push(-1);
        } else if is_group(&d) {
            let gi = g.grps.len() as i64;
            g.grps.push(k.clone());
            for r in kids_of(k).iter() {
                if disp_of(r) == "table-row" {
                    g.rowO.push(r.clone());
                    g.rowG.push(gi);
                }
            }
        } else if d == "table-column" {
            let ci = g.colO.len() as i64;
            g.colO.push(k.clone());
            let mut q = attr_num(k, "span");
            while q > 0 {
                g.colC.push(ci);
                g.colG.push(-1);
                q -= 1;
            }
        } else if d == "table-column-group" {
            let gi = g.colO.len() as i64;
            g.colO.push(k.clone());
            let mut any = false;
            for c in kids_of(k).iter() {
                if disp_of(c) != "table-column" {
                    continue;
                }
                any = true;
                let ci = g.colO.len() as i64;
                g.colO.push(c.clone());
                let mut q = attr_num(c, "span");
                while q > 0 {
                    g.colC.push(ci);
                    g.colG.push(gi);
                    q -= 1;
                }
            }
            if !any {
                let mut q = attr_num(k, "span");
                while q > 0 {
                    g.colC.push(gi);
                    g.colG.push(gi);
                    q -= 1;
                }
            }
        }
    }
    let nr = g.rowO.len();
    if nr == 0 {
        return kids.clone();
    }
    // the grid: which cell is at each place (the columns taken by cells
    // that span down from the rows above, by column: rows left)
    let mut down: Vec<usize> = Vec::new();
    let mut r = 0;
    while r < nr {
        let mut ci = 0;
        for o in kids_of(&g.rowO[r]).iter() {
            if disp_of(o) != "table-cell" {
                continue;
            }
            while ci < down.len() && down[ci] > r {
                ci += 1;
            }
            let cs = attr_num(o, "colspan");
            let mut rs = attr_num(o, "rowspan");
            if rs > nr - r {
                rs = nr - r;
            }
            let mut x = 0;
            while x < cs {
                while down.len() <= ci + x {
                    down.push(0);
                }
                down[ci + x] = r + rs;
                x += 1;
            }
            g.cells.push(TblCell { o: o.clone(), r, c: ci, rs, cs, won: Vec::new() });
            ci += cs;
        }
        r += 1;
    }
    g.ncols = down.len();
    let total = nr * g.ncols;
    while g.at.len() < total {
        g.at.push(-1);
    }
    let nc = g.cells.len();
    let mut k = 0;
    while k < nc {
        let (r0, c0, rs, cs) = (g.cells[k].r, g.cells[k].c, g.cells[k].rs, g.cells[k].cs);
        let mut y = 0;
        while y < rs {
            let mut x = 0;
            while x < cs {
                let p = (r0 + y) * g.ncols + c0 + x;
                g.at[p] = k as i64;
                x += 1;
            }
            y += 1;
        }
        k += 1;
    }
    let sd4 = sides4();
    k = 0;
    while k < nc {
        let mut won: Vec<Side> = Vec::new();
        for sd in sd4.iter() {
            won.push(g.edge(k, sd, tbl));
        }
        g.cells[k].won = won;
        k += 1;
    }
    // the table's own borders: the widest along each side
    let mut outer: Vec<Side> = vec![no_side(), no_side(), no_side(), no_side()];
    let mut has: Vec<bool> = vec![false, false, false, false];
    let mut mixed: Vec<bool> = vec![false, false, false, false];
    let mut i = 0;
    while i < 4 {
        k = 0;
        while k < nc {
            if g.is_outer(k, &sd4[i]) {
                let b = g.cells[k].won[i].clone();
                if b.st != "hidden" && b.w != 0.0 && (!has[i] || b.w > outer[i].w) {
                    outer[i] = b;
                    has[i] = true;
                }
            }
            k += 1;
        }
        // (edges that differ along a side: each outer cell paints its own
        // outer half with a strip over the table's border)
        k = 0;
        while k < nc && has[i] && !capt && !mixed[i] {
            if g.is_outer(k, &sd4[i]) {
                let b = &g.cells[k].won[i];
                if b.st != outer[i].st || b.w != outer[i].w || b.c != outer[i].c {
                    mixed[i] = true;
                }
            }
            k += 1;
        }
        i += 1;
    }
    let anyMixed = mixed[0] || mixed[1] || mixed[2] || mixed[3];
    let mut cellOut: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
    k = 0;
    while k < nc {
        let o = g.cells[k].o.clone();
        let mut key = String::new();
        i = 0;
        while i < 4 {
            let b = &g.cells[k].won[i];
            key.push_str(&format!("{} {} {}", b.st, js_num(b.w), b.c));
            if g.is_outer(k, &sd4[i]) {
                key.push_str(if capt { "!" } else { "o" });
                if anyMixed {
                    key.push_str(&format!("{} {}", js_num(outer[i].w), if mixed[i] { "m" } else { "" }));
                }
            }
            key.push('|');
            i += 1;
        }
        let id = o.borrow().getText("i");
        let old = was.had(&id, &o, &key);
        let n = match old {
            Some(x) => x,
            None => {
                let c = copy_node(&o);
                i = 0;
                while i < 4 {
                    let half = !(capt && g.is_outer(k, &sd4[i]));
                    put_side(&c, &sd4[i], &g.cells[k].won[i], half);
                    i += 1;
                }
                if anyMixed {
                    strips_of(&g, k, &c, &outer, &has, &mixed, &id);
                }
                c
            }
        };
        now.keep(id, &o, key, &n);
        cellOut.push(n);
        k += 1;
    }
    // the rows with those cells, their groups with the rows
    let mut rowOut: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
    let mut at = 0;
    r = 0;
    while r < nr {
        let ro = g.rowO[r].clone();
        let mut ks: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
        for o in kids_of(&ro).iter() {
            if disp_of(o) == "table-cell" {
                ks.push(cellOut[at].clone());
                at += 1;
            } else {
                ks.push(o.clone());
            }
        }
        let some = ro.borrow().has("c");
        rowOut.push(now.bare(was, &ro, if some { Some(ks) } else { None }));
        r += 1;
    }
    let mut out: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
    let mut ri = 0;
    for kd in kids.iter() {
        let d = disp_of(kd);
        if d == "table-row" {
            out.push(rowOut[ri].clone());
            ri += 1;
        } else if is_group(&d) {
            let mut ks: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
            let mut rows = 0;
            for o in kids_of(kd).iter() {
                if disp_of(o) == "table-row" {
                    ks.push(rowOut[ri].clone());
                    ri += 1;
                    rows += 1;
                } else {
                    ks.push(o.clone());
                }
            }
            // (webapi.js takes the borders off the groups of rows alone)
            if rows > 0 {
                out.push(now.bare(was, kd, Some(ks)));
            } else {
                out.push(kd.clone());
            }
        } else if d == "table-column" {
            out.push(now.bare(was, kd, None));
        } else if d == "table-column-group" {
            let mut ks: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
            for o in kids_of(kd).iter() {
                if disp_of(o) == "table-column" {
                    ks.push(now.bare(was, o, None));
                } else {
                    ks.push(o.clone());
                }
            }
            let some = kd.borrow().has("c");
            out.push(now.bare(was, kd, if some { Some(ks) } else { None }));
        } else {
            out.push(kd.clone());
        }
    }
    i = 0;
    while i < 4 {
        let none = no_side();
        put_side(tbl, &sd4[i], if capt || !has[i] { &none } else { &outer[i] }, true);
        if mixed[i] {
            put_st(tbl, &format!("border-{}-color", sd4[i]), "transparent");
        }
        del_st(tbl, &format!("padding-{}", sd4[i]));
        i += 1;
    }
    out
}

/// the strips a cell along a side of differing edges paints over the
/// table's border
fn strips_of(g: &Grid, k: usize, c: &Rc<RefCell<JsonValue>>, outer: &Vec<Side>, has: &Vec<bool>, mixed: &Vec<bool>, id: &str) {
    let sd4 = sides4();
    let mut bw: Vec<f64> = Vec::new();
    for sd in sd4.iter() {
        let w = parse_float(&st_text(c, &format!("border-{}-width", sd)));
        bw.push(if is_nan(w) { 0.0 } else { w });
    }
    let mut strips: Vec<Rc<RefCell<JsonValue>>> = Vec::new();
    let mut i = 0;
    while i < 4 {
        let b = &g.cells[k].won[i];
        if !mixed[i] || !g.is_outer(k, &sd4[i]) || b.st == "hidden" || b.st == "none" || b.w == 0.0 {
            i += 1;
            continue;
        }
        let h = b.w / 2.0;
        let horiz = i < 2;
        let o = JsonValue::mkObj();
        o.borrow_mut().put("i", JsonValue::mkStr(format!("{}cb{}", id, &sd4[i][0..1])));
        o.borrow_mut().put("t", JsonValue::mkStr("div".to_string()));
        o.borrow_mut().put("s", JsonValue::mkObj());
        put_st(&o, "position", "absolute");
        put_st(&o, "box-sizing", "border-box");
        put_st(&o, &sd4[i], &format!("{}px", js_num(0.0 - (bw[i] + h))));
        put_st(&o, if horiz { "width" } else { "height" }, &format!("{}px", js_num(h)));
        let ends: Vec<usize> = if horiz { vec![2, 3] } else { vec![0, 1] };
        for &e in ends.iter() {
            let ext = if g.is_outer(k, &sd4[e]) && has[e] { outer[e].w / 2.0 } else { 0.0 };
            put_st(&o, &sd4[e], &format!("{}px", js_num(0.0 - (bw[e] + ext))));
        }
        put_st(&o, &format!("border-{}-style", sd4[i]), &b.st);
        put_st(&o, &format!("border-{}-width", sd4[i]), &format!("{}px", js_num(h)));
        put_st(&o, &format!("border-{}-color", sd4[i]), &b.c);
        set_kids(&o, Vec::new());
        strips.push(o);
        i += 1;
    }
    if strips.is_empty() {
        return;
    }
    let pos = st_text(c, "position");
    if pos.is_empty() || pos == "static" {
        put_st(c, "position", "relative");
    }
    let mut ks = kids_of(c);
    for s in strips.iter() {
        ks.push(s.clone());
    }
    set_kids(c, ks);
}
