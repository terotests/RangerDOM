// SPDX-License-Identifier: MIT
// Inline SVG sizing by viewBox and text through the viewBox (svg-viewbox case)
(function () {
  var shapes = function (w, h, label, extra) {
    return '<rect x="2" y="2" width="' + (w - 4) + '" height="' + (h - 4) + '" fill="none" stroke="#c33" stroke-width="2"/>' +
      '<circle cx="' + w / 2 + '" cy="' + h / 2 + '" r="' + Math.min(w, h) / 3 + '" fill="#48c"/>' +
      '<text x="' + w / 2 + '" y="' + (h / 2 + 6) + '" text-anchor="middle" font-size="' + Math.round(h / 4) + '" font-family="Arial" font-weight="bold" fill="#000"' + (extra || '') + '>' + label + '</text>';
  };
  var cases = [
    // auto width in a block: the block's width, height by the ratio
    ['blk', '<svg id="a" viewBox="0 0 200 100">' + shapes(200, 100, 'Block') + '</svg>'],
    // in a flex row and in a grid cell
    ['row', '<svg id="b" viewBox="0 0 100 50">' + shapes(100, 50, 'Flex') + '</svg><span>after</span>'],
    ['grid', '<svg id="h" viewBox="0 0 100 100">' + shapes(100, 100, 'Grid') + '</svg><span>cell</span>'],
    // the attributes' size, the viewBox fitted in it
    ['blk', '<svg id="c" width="300" height="100" viewBox="0 0 100 100">' + shapes(100, 100, 'Meet') + '</svg>'],
    ['blk', '<svg id="d" width="300" height="100" viewBox="0 0 100 100" preserveAspectRatio="none">' + shapes(100, 100, 'None') + '</svg>'],
    ['blk', '<svg id="e" width="300" height="100" viewBox="0 0 100 100" preserveAspectRatio="xMaxYMax meet">' + shapes(100, 100, 'Max') + '</svg>'],
    ['blk', '<svg id="s" width="300" height="100" viewBox="0 0 100 100" preserveAspectRatio="xMidYMid slice">' + shapes(100, 100, 'Slice') + '</svg>'],
    // one side from CSS, the other by the ratio
    ['blk', '<svg id="f" style="width:50%" viewBox="0 0 300 100">' + shapes(300, 100, 'Half') + '</svg>'],
    ['blk', '<svg id="g" style="height:90px" viewBox="0 0 120 60"><g font-size="14" text-anchor="end" font-style="italic" font-family="Arial" fill="#063"><text x="116" y="20">end</text><text x="116" y="40" font-weight="700">bold end</text></g><text x="4" y="56" font-size="10">start</text></svg>'],
    // no viewBox: 300 x 150, user units are px
    ['blk', '<svg id="n"><circle cx="40" cy="40" r="30" fill="#c84"/><text x="80" y="45" font-size="18">no viewBox</text></svg>'],
  ];
  window.__benchCase = {
    setup: function () {
      var app = document.getElementById('app');
      app.innerHTML = cases.map(function (c) { return '<div class="' + c[0] + '">' + c[1] + '</div>'; }).join('');
    },
    steps: [
      { name: 'narrower', run: function () { document.querySelectorAll('.blk').forEach(function (b) { b.style.width = '300px'; }); } },
    ],
    probe: function () {
      var r = function (v) { return Math.round(v); };
      var out = {};
      document.querySelectorAll('svg').forEach(function (s) {
        var b = s.getBoundingClientRect();
        var t = [];
        s.querySelectorAll('text').forEach(function (x) {
          var m = x.getScreenCTM();
          t.push([r(m.a * 100) / 100, r(m.d * 100) / 100, r(m.e - b.left), r(m.f - b.top)]);
        });
        out[s.id] = [r(b.width), r(b.height), t];
      });
      return out;
    },
  };
})();
