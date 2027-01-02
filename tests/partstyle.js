// A change goes through the elements webapi.js styled, not the page
// (dropUnder, styledUnder; tests/RealmTest.rgr "partStyle"): random changes
// on a page of which only some elements have been styled, then every
// element's style as it is kept against the same page styled from nothing.
// Answers "ok <styles compared>" or the first style that differs.
(function (seed, steps) {
  var r = seed, n = 0;
  function rnd(k) { r = (r * 1103515245 + 12345) % 2147483648; return Math.floor(r / 65536) % k; }
  var st = document.createElement('style');
  st.textContent = 'li:nth-child(odd){color:#a00}li + .b{color:#0a0}.a ~ .c{padding:2px}.a > b{color:#00a}[data-m] i{color:#a0a}[data-n="2"]{margin:1px;color:#123}.w:has(i.c){background:#eee}.a:has(u) .b{color:#456}p:empty{height:9px}.c:last-child{color:#0aa}:is(.a,.b):not([data-m]) u{color:#880}.w .w i{top:1px}b:first-of-type{width:9px}[style*=red]{border:1px solid #000}.a:hover b{color:#789}';
  document.head.appendChild(st);
  document.body.innerHTML = '<div id=box></div>';
  var box = document.getElementById('box');
  // three that kept an old style: the attribute removed, a match under a
  // match, a place taken and given back with the page restyled between
  function css(e, n) { return getComputedStyle(e)[n]; }
  box.innerHTML = '<p style="color:red"><i>x</i></p>';
  var p = box.firstChild, i1 = p.firstChild;
  p.style.color; css(i1, 'color'); p.removeAttribute('style');
  if (css(p, 'color') !== 'rgb(0, 0, 0)' || css(i1, 'color') !== 'rgb(0, 0, 0)') return 'style attribute removed: ' + css(p, 'color') + ' ' + css(i1, 'color');
  box.innerHTML = '<div class=a><b class=a><b>x</b></b></div>';
  var h = box.firstChild, b2 = h.firstChild.firstChild;
  css(b2, 'color');
  __input(JSON.stringify({ type: 'move', target: h.__id, x: 5, y: 5 }));
  if (css(b2, 'color') !== 'rgb(119, 136, 153)') return 'hover, a match under a match: ' + css(b2, 'color');
  box.innerHTML = '<i class=b></i><i class=c></i>';
  var c1 = box.lastChild, x = document.createElement('i');
  css(c1, 'color'); box.appendChild(x); css(c1, 'color');
  x.remove(); __webdom.restyleAll(); box.appendChild(x); css(c1, 'color'); __webdom.restyleAll(); x.remove(); __webdom.restyleAll(); css(c1, 'color'); box.appendChild(x);
  if (css(c1, 'color') !== 'rgb(0, 0, 0)') return 'no longer the last child: ' + css(c1, 'color');
  box.innerHTML = '';
  var out = [], hosts = [], log = [];
  function one(d) {
    var t = ['div', 'li', 'p', 'b', 'i', 'u', 'span'][rnd(7)], e = document.createElement(t);
    if (rnd(2)) e.className = ['a', 'b', 'c', 'w', 'a b'][rnd(5)];
    if (rnd(4) === 0) e.style.color = 'red';
    if (d > 0) for (var k = rnd(4); k > 0; k--) e.appendChild(rnd(3) ? one(d - 1) : document.createTextNode('t'));
    return e;
  }
  function all() {
    var l = Array.from(box.querySelectorAll('*'));
    hosts.forEach(function (h) { if (h.isConnected) l = l.concat(Array.from(h.shadowRoot.querySelectorAll('*'))); });
    return l;
  }
  function look(e) { var c = getComputedStyle(e); return [c.color, c.backgroundColor, c.paddingTop, c.marginTop, c.height, c.width, c.top, c.borderTopWidth, c.fontSize, c.display].join(' '); }
  for (var s = 0; s < steps; s++) {
    for (var k = 0; k < 3; k++) {
      var l = all(), a = l.length ? l[rnd(l.length)] : box, b = l.length ? l[rnd(l.length)] : box, w = rnd(16);
      if (l.length < 15) { box.appendChild(one(3)); continue; }
      log.push(s + ':' + w);
      if (w === 0) a.className = ['a', 'b', 'c', 'w', ''][rnd(5)];
      else if (w === 1) a.setAttribute('data-m', s);
      else if (w === 2) a.removeAttribute('data-m');
      else if (w === 3) a.setAttribute('data-n', rnd(4));
      else if (w === 4) a.remove();
      else if (w === 5) { if (!a.contains(b) && !(a.shadowRoot && a.shadowRoot.contains(b))) b.insertBefore(a, b.firstChild); }
      else if (w === 6) a.style.fontSize = (9 + rnd(9)) + 'px';
      else if (w === 7) a.removeAttribute('style');
      else if (w === 8) b.parentNode.insertBefore(one(2), b);
      else if (w === 9) a.style.transform = 'scale(' + rnd(4) + ')';
      else if (w === 10) a.textContent = rnd(2) ? 'y' : '';
      else if (w === 11) { out.push(a); a.remove(); var o = out[rnd(out.length)]; o.className = 'c'; if (!o.contains(box)) box.appendChild(o); }
      else if (w === 12) a.innerHTML = '<b>q</b>z<i class=c></i>';
      else if (w === 13) __input(JSON.stringify({ type: 'move', target: a.__id, x: 5, y: 5 }));
      else if (w === 14 && s % 3 === 0 && a.localName === 'div' && !a.shadowRoot && hosts.length < 3) { hosts.push(a); a.attachShadow({ mode: 'open' }).innerHTML = '<style>b{color:#321}::slotted(.c){color:#654}</style><p><slot></slot><b class=c>s</b></p>'; }
      else if (w === 15) a.style.color = ['red', 'blue', ''][rnd(3)];
      // (a few elements styled: what is in between is or is not)
      if (rnd(2)) look(all()[rnd(all().length || 1)] || box);
    }
    if (s % 3) continue;
    var els = all(), kept = els.map(look);
    __webdom.restyleAll();
    for (var i = 0; i < els.length; i++, n++) {
      var now = look(els[i]);
      if (now !== kept[i]) return 'seed ' + seed + ' step ' + s + ' ' + els[i].localName + '.' + els[i].className + ': kept ' + kept[i] + ', anew ' + now + ' after ' + log.slice(-12).join(' ') + '\n' + box.innerHTML;
    }
    // (next from a page with no style kept, or all kept)
    if (rnd(2)) __webdom.restyleAll();
  }
  return 'ok ' + n;
})
