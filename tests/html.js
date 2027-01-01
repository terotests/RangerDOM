// markup as webapi.js reads it (parseInto), and with a host that answers
// (HtmlParse) the same
(function () {
  function inner(h) { var d = document.createElement('div'); d.innerHTML = h; return d.innerHTML; }
  function page(h) { var d = new DOMParser().parseFromString(h, 'text/html'); return (d.doctype ? '!' : '') + d.documentElement.outerHTML; }
  var long = new Array(3000).join('x'), r = [];
  function is(got, want) { r.push(got === want ? 'ok' : got); }
  is(inner('<select><optgroup label="a"><option>1<option>2<optgroup label="b"><option>3</select>'), '<select><optgroup label="a"><option>1</option><option>2</option></optgroup><optgroup label="b"><option>3</option></optgroup></select>');
  is(inner('<p>a<p>b<div>c</div><ul><li>1<li>2</ul>'), '<p>a</p><p>b</p><div>c</div><ul><li>1</li><li>2</li></ul>');
  is(inner('<table><tr><td>1<td>2<tr><td>3</table>'), '<table><tbody><tr><td>1</td><td>2</td></tr><tr><td>3</td></tr></tbody></table>');
  is(inner('<a x=1 X=2 b=\'"\' c>t</a>'), '<a x="1" b="&quot;" c="">t</a>');
  is(inner('<o:p>a</o:p>b'), '<o:p>a</o:p>b');
  is(inner('<img src=' + long + '>'), '<img src="' + long + '">');
  is(inner('<svg viewbox="0 0 1 1"><LinearGradient gradientunits=u /><path D=m /></svg><b>x</b>'), '<svg viewBox="0 0 1 1"><linearGradient gradientUnits="u"></linearGradient><path d="m"></path></svg><b>x</b>');
  is(inner('<template><td>1</td></template><!-- c --><?pi?>&amp;&#228;&euro;&nope;<script>a<b && "</p>"</script>'), '<template><td>1</td></template><!-- c --><!--?pi?-->&amp;\u00e4\u20ac&amp;nope;<script>a<b && "</p>"</script>');
  is(page('<!doctype html><title>t</title><p>hi'), '!<html><head><title>t</title></head><body><p>hi</p></body></html>');
  is(page('<html lang=fi><body class=a><p>1</p><body id=b class=c>2'), '<html lang="fi"><head></head><body class="a" id="b"><p>1</p>2</body></html>');
  is(page(''), '<html><head></head><body></body></html>');
  is(new DOMParser().parseFromString('just text', 'text/html').body.textContent, 'just text');
  return r.join();
})()
