// :has() rules a change can reach without the whole page styled again
// (tests/RealmTest.rgr "hasReach"): Tailwind v4's `:root:has(.x) .y`,
// `:where([data-slot=a]:has(>[data-slot=b])) .c`, `:is(.f > *):has(+ [data-slot=p])`
// and `.cal:has([data-week=w0]:hover) [data-week=w0]` kept selectorReach
// at 0, so each hover restyled every element (reui.io: 9 700 for a move
// over its menu). Answers one line of results.
(function () {
  var $ = function (id) { return document.getElementById(id); };
  var inp = function (o) { return __input(JSON.stringify(o)); };
  function canon(v) {
    if (Array.isArray(v)) return '[' + v.map(canon).join(',') + ']';
    if (v && typeof v === 'object') return '{' + Object.keys(v).sort().map(function (k) { return k + ':' + canon(v[k]); }).join(',') + '}';
    return JSON.stringify(v);
  }
  function same() { var a = canon(JSON.parse(__render()).root); __webdom.restyleAll(); return a === canon(JSON.parse(__render()).root); }
  var filler = $('filler');
  for (var i = 0; i < 60; i++) { var d = document.createElement('div'); d.className = 'f' + (i % 5); d.innerHTML = '<span>t</span>'; filler.appendChild(d); }
  var o = [];
  __render();
  o.push(__webdom.reach() > 0);
  // the pointer onto the button: its chain and what its rules reach
  var m0 = __webdom.matchCount();
  inp({ type: 'move', target: $('chev').__id, x: 5, y: 5 });
  __render();
  var used = __webdom.matchCount() - m0;
  o.push(used < 40, getComputedStyle($('btn')).color, getComputedStyle($('chev')).color, same());
  // a [data-week] hovered inside .cal: its row of the same week
  inp({ type: 'move', target: $('w0a').__id, x: 5, y: 5 });
  o.push(getComputedStyle($('w0b')).backgroundColor, same());
  inp({ type: 'move', target: $('btn').__id, x: 5, y: 5 });
  o.push(getComputedStyle($('w0b')).backgroundColor, same());
  // the scroll area gets its scrollbar: what is in it takes the padding
  var sb = document.createElement('div'); sb.setAttribute('data-slot', 'sb'); $('sa').appendChild(sb);
  o.push(getComputedStyle($('pe')).paddingRight, same());
  // a frame panel after a frame's child: the child loses its rounding
  var fp = document.createElement('div'); fp.setAttribute('data-slot', 'fp'); $('fr').appendChild(fp);
  o.push(getComputedStyle($('fc')).borderTopLeftRadius, same());
  // an element with the class a :root:has() looks for
  var z = document.createElement('i'); z.className = 'zz'; document.body.appendChild(z);
  o.push(getComputedStyle($('ex')).color, same());
  // Tailwind's group-has-*: the :has() above the subject in an :is() of the
  // subject's own compound
  $('gu').className = 'on';
  o.push(getComputedStyle($('gi')).color, same());
  return o.join(',');
})()
