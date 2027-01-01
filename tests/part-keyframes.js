(function () {
  var a = document.getElementById('a'), b = document.getElementById('b'), out = [], t = __clock;
  [0, 250, 700].forEach(function (x) {
    __clock = t + x;
    out.push(getComputedStyle(a).transform, getComputedStyle(b).opacity);
  });
  __clock = t;
  return out.join(',');
})()
