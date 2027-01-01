// Two boxes with one endless animation, each between its own colours, a
// timer, and an animation that ends: what moves, and what __endless says.
(function () {
  var o = [];
  function bg(id) { return getComputedStyle(document.getElementById(id)).backgroundColor; }
  function at(ms) { __tick(ms); __render(); }
  __render();
  o.push(__endless(400));
  at(500); o.push(bg('a'), bg('b'), __endless(400));
  at(250); o.push(bg('a'), bg('b'), __endless(400));
  setTimeout(function () {}, 300);
  o.push(__endless(400), __endless(200));
  at(300);
  document.getElementById('c').className = 'o';
  __render(); o.push(__endless(400));
  at(16); at(600); at(16); at(16);
  o.push(__endless(400));
  return o.join();
})()
