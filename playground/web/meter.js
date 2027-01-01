// SPDX-License-Identifier: MIT
//
// What a step costs, measured alike in the browser and in RangerDOM.
// Time on the clock does not say it: a step waits for the display (a frame
// is 17 ms at 60 Hz, whatever was done in it), for the page's own timers
// and for files. So two things are measured apart:
//
//   work   how long the main thread was busy with the page: its scripts,
//          style, layout, painting. No waits.
//   shown  from the step's start until the frame with its result was made,
//          waits and all: what a user waits.
//
// RangerDOM is called from the playground, so its calls are timed
// (workClock). The browser's own style, layout and painting cannot be
// called, but they run on this thread: a message posted in a task comes
// after that task, and one posted in an animation frame callback comes
// after that frame's style, layout and painting. So each task of the page
// is timed from its start to such a message (watchPage). A step that only
// changes the page costs its script and the frame after it, not the wait
// between them. bench/check-meter.mjs compares it with Chromium's own
// account of its main thread.
//
// Neither side's work has what other threads and the GPU do with the
// drawing commands (the browser's raster, WebGL's execution).

// The page in window `w` timed from now on (bench-page.js calls it before
// the page's scripts, so that what they schedule is seen): its timers,
// animation frames, message ports and the events a frame starts with.
export function watchPage(w) {
  const now = () => performance.now();
  const ch = new MessageChannel();
  const raf = w.requestAnimationFrame.bind(w);
  let ms = 0, t0 = 0, open = false, on = false, round = 0;
  ch.port1.onmessage = () => { if (open) { ms += now() - t0; open = false; } };
  // (nested or following tasks before the message are in the same piece)
  const begin = () => {
    if (!on || open) return;
    open = true;
    t0 = now();
    ch.port2.postMessage(0);
  };
  const timed = (f) => (typeof f !== "function" ? f : function () { begin(); return f.apply(this, arguments); });
  for (const n of ["setTimeout", "setInterval"]) {
    const own = w[n];
    w[n] = function (f, ...rest) { return own.call(w, timed(f), ...rest); };
  }
  for (const n of ["requestAnimationFrame", "requestIdleCallback"]) {
    const own = w[n];
    if (own) w[n] = function (f, ...rest) { return own.call(w, timed(f), ...rest); };
  }
  const port = Object.getOwnPropertyDescriptor(w.MessagePort.prototype, "onmessage");
  const handlers = new WeakMap();
  Object.defineProperty(w.MessagePort.prototype, "onmessage", {
    configurable: true, enumerable: true,
    get() { return handlers.has(this) ? handlers.get(this) : port.get.call(this); },
    set(f) { handlers.set(this, f); port.set.call(this, timed(f)); },
  });
  for (const t of ["message", "scroll", "resize", "transitionend", "animationend"]) w.addEventListener(t, begin, true);
  // (a frame without a callback of the page's still draws: a CSS animation)
  const everyFrame = (r) => raf(() => { if (on && r === round) { everyFrame(r); begin(); } });
  return {
    // from here, in the caller's task
    start() { ms = 0; open = false; on = true; begin(); everyFrame(++round); },
    // the work since start(); call it after frameMade(w)
    stop() { on = false; if (open) { ms += now() - t0; open = false; } return ms; },
  };
}

// The next frame of `w` made: resolves in the first task after its
// animation frame callbacks, style, layout and painting.
export function frameMade(w = window) {
  return new Promise((ok) => w.requestAnimationFrame(() => {
    const ch = new MessageChannel();
    ch.port1.onmessage = () => { ch.port1.close(); ok(); };
    ch.port2.postMessage(0);
  }));
}

// A page load's work: it has no script of its own to watch from until the
// first one runs. A message posted over and over comes late by what the
// thread did in between; waits for files are not in it. (Not for a step
// of many frames: the messages themselves slow those down, up to 2x.)
export function loadMeter() {
  const ch = new MessageChannel();
  const min = globalThis.crossOriginIsolated ? 0.05 : 0.15; // the clock's own step: 0.005 or 0.1 ms
  let on = true, ms = 0, last = performance.now();
  const upTo = () => {
    const t = performance.now();
    if (t - last >= min) ms += t - last;
    last = t;
  };
  ch.port1.onmessage = () => { if (on) { upTo(); ch.port2.postMessage(0); } };
  ch.port2.postMessage(0);
  return { stop() { upTo(); on = false; ch.port1.close(); return ms; } };
}

// calls timed one by one
export function workClock() {
  return {
    ms: 0,
    run(f) {
      const t = performance.now();
      try { return f(); } finally { this.ms += performance.now() - t; }
    },
  };
}
