// A Promise of the page's own in the global one's place, as core-js puts
// its polyfill there: reactions scheduled with window.queueMicrotask. The
// calls are counted, so a loop ends here and not at a time limit.
(function () {
  var log = [], jobs = 0;
  function schedule(fn) {
    if (++jobs > 50) throw new Error('queueMicrotask calls the page\'s Promise');
    queueMicrotask(fn);
  }
  function P(run) {
    var self = this;
    self.s = 0; self.v = undefined; self.q = [];
    run(function (v) { if (self.s) return; self.s = 1; self.v = v; self.q.forEach(function (f) { schedule(f); }); }, function () {});
  }
  P.prototype.then = function (f) {
    var self = this;
    return new P(function (ok) {
      function job() { ok(f(self.v)); }
      if (self.s) schedule(job); else self.q.push(job);
    });
  };
  P.resolve = function (v) { return new P(function (ok) { ok(v); }); };
  window.Promise = P;
  function say(t) { log.push(t); document.getElementById('o').textContent = log.join(); }
  queueMicrotask(function () { say('micro'); });
  Promise.resolve(1).then(function (v) { say('then ' + v); return v + 1; }).then(function (v) {
    say('then ' + v);
    new MutationObserver(function () { say('mutation'); }).observe(document.getElementById('d'), { attributes: true });
    document.getElementById('d').setAttribute('x', '1');
  });
})();
