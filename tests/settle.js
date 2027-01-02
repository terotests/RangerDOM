// DomRealm.settle: what the page has done by the time it is done. Each case
// is a page's script; its answer is read after settle(500).
var settleCases = {
  // a chain of timers, each due within the quiet time: all of it runs
  chain: "var o = document.getElementById('o'), n = 0; (function f() { o.textContent = String(++n); if (n < 5) setTimeout(f, 400); })();",
  // a timer too far away is not waited for
  far: "setTimeout(function () { document.getElementById('o').textContent = 'late'; }, 3000);",
  // Date and the timers go on together
  clock: "var t = Date.now(); setTimeout(function () { var d = Date.now() - t; document.getElementById('o').textContent = d >= 395 && d < 3000 ? 'ok' : String(d); }, 400);",
  // a ticker that never ends
  ticker: "setInterval(function () { var o = document.getElementById('o'), s = document.createElement('i'); o.replaceChildren(s); s.setAttribute('a', '1'); window.n = (window.n || 0) + 1; }, 100);",
  // a poll that writes what was there
  poll: "document.getElementById('o').textContent = 'x'; setInterval(function () { document.getElementById('o').textContent = 'x'; window.n = (window.n || 0) + 1; }, 50);",
  // a list that fills up is waited for
  list: "var k = 0, iv = setInterval(function () { document.getElementById('o').appendChild(document.createElement('b')); if (++k === 30) clearInterval(iv); }, 100);",
  // a 0 ms timer set again and again
  spin: "(function f() { setTimeout(f, 0); })();"
};
