// SPDX-License-Identifier: MIT
export default {
  area: "SVG sizing",
  about: "Inline <svg> sized by its viewBox: auto width in a block (100 %, height by the ratio), in flex and grid, one side set, width and height attributes, preserveAspectRatio (meet, none, xMaxYMax, slice), no viewBox; <text> inside each placed through the viewBox (font-size, font-family, font-weight, font-style, text-anchor as attributes and inherited from a <g>). Probe: each svg's box and each text's screen matrix.",
  page: (ctx) => ({
    css: "body{margin:0;font:14px Arial}#app{width:600px;padding:8px}.blk{width:400px;background:#eee;margin-bottom:6px}.row{display:flex;width:500px;background:#efe;margin-bottom:6px}.grid{display:grid;grid-template-columns:200px 1fr;width:500px;background:#eef;margin-bottom:6px}svg{background:#fafafa}",
    body: '<div id="app"></div>',
    scripts: [ctx.file("pages/svg-viewbox.js")],
  }),
};
