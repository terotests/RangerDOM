// querySelectorAll looks at what a selector's subject must have before it
// matches it: the same elements, in tree order, as matches() finds one by one
(function () {
  var h = document.getElementById('q'), bad = [], all = [];
  h.innerHTML = '<p class="a b" id=one>x<b class="ab">y</b></p><div class="b a"><P data-k="v w" class=a><i>z</i></p></div>' +
    '<svg><linearGradient id=g class="a"></linearGradient><a class="b"></a></svg><a id="a:b" title="a,b" class="a-b c,d">q</a><template><p class=a></p></template>';
  h.appendChild(document.createElementNS('http://www.w3.org/2000/svg', 'feBlend')).setAttribute('id', 'one');
  (function walk(n) { for (var c = n.firstChild; c; c = c.nextSibling) if (c.nodeType === 1) { all.push(c); walk(c); } })(h);
  ['p', 'P', '.a', '.a.b', 'p.a', '#one', 'b#one', '#a\\:b', 'lineargradient', 'linearGradient', 'feblend, b', '*', '.b, .a', ':not(.a)', '[class~=a]',
    'p:first-child', 'div > .a', 'p + div p', '.a:is(p, svg *)', 'i, p, #g', '.nothing', 'a.b, a.a-b', '[data-k^="v"]', 'b::before, b', '[title="a,b"]', '.c\\,d, i', '[title="a,b"], p'].forEach(function (s) {
    var q = Array.from(h.querySelectorAll(s)), m = all.filter(function (e) { return e.matches(s); });
    if (q.length !== m.length || q.some(function (e, i) { return e !== m[i]; }) || h.querySelector(s) !== (m[0] || null)) bad.push(s + ' ' + q.length + '/' + m.length);
  });
  return (bad.length ? bad.join(' | ') : 'same') + ',' + h.querySelectorAll('.a').length + ',' + document.getElementById('one').localName + ',' + document.getElementById('') + ',' + (document.getElementById('none') === null);
})()
