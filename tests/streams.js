// ReadableStream, TransformStream and TextDecoder (tests/RealmTest.rgr
// "streams"): Next.js' RSC client reads the page's flight data through
// ReadableStream; without it React never hydrated (reui.io). Run once to
// start the reads, then once more to answer what they gave.
(function () {
  if (globalThis.__st) return __st.join(',');
  var o = globalThis.__st = [];
  var bytes = new TextEncoder().encode('aä€😀b');
  o.push(new TextDecoder().decode(bytes));
  var big = ''; for (var i = 0; i < 5000; i++) big += 'x';
  o.push(new TextDecoder().decode(new TextEncoder().encode(big + 'ö')).length);
  var rs = new ReadableStream({ start: function (c) { c.enqueue('a'); c.enqueue('b'); c.close(); } });
  var r = rs.getReader(), got = '';
  (function pump() { r.read().then(function (x) { if (x.done) { o.push(got); return; } got += x.value; pump(); }); })();
  var up = new TransformStream({ transform: function (ch, c) { c.enqueue(ch.toUpperCase()); } });
  var src = new ReadableStream({ start: function (c) { c.enqueue('q'); c.close(); } });
  var r2 = src.pipeThrough(up).getReader();
  r2.read().then(function (x) { o.push(x.value); });
  return 'started';
})()
