// Parse S-expressions like "(+ 2 (* 3 4))" into trees and lay them out for a small SVG.
// The trees themselves are recorded parser output (see parse-trees-data.mjs); this file only draws them.

export function parseSexpr(text) {
  const tokens = text.replace(/\(/g, ' ( ').replace(/\)/g, ' ) ').trim().split(/\s+/);
  let pos = 0;
  function node() {
    const t = tokens[pos++];
    if (t === undefined) throw new Error(`unexpected end of ${text}`);
    if (t !== '(') return { label: t, children: [] };
    const label = tokens[pos++];
    const children = [];
    while (tokens[pos] !== ')') {
      if (pos >= tokens.length) throw new Error(`unbalanced ${text}`);
      children.push(node());
    }
    pos++;
    return { label, children };
  }
  const root = node();
  if (pos !== tokens.length) throw new Error(`trailing input in ${text}`);
  return root;
}

// Leaves are spaced evenly left to right; each parent sits centred over its children.
export function layoutTree(root, { gap = 52, level = 50, pad = 22 } = {}) {
  const nodes = [];
  const edges = [];
  let leaf = 0;
  let depth = 0;
  function place(n, d) {
    depth = Math.max(depth, d);
    let x;
    if (n.children.length === 0) {
      x = pad + leaf * gap;
      leaf++;
    } else {
      const xs = n.children.map((c) => place(c, d + 1));
      x = (xs[0] + xs[xs.length - 1]) / 2;
    }
    const me = { x, y: pad + d * level, label: n.label, leaf: n.children.length === 0 };
    nodes.push(me);
    for (const c of n.children) edges.push({ from: me, to: c._pos });
    n._pos = me;
    return x;
  }
  place(root, 0);
  return { nodes, edges, width: pad * 2 + (leaf - 1) * gap, height: pad * 2 + depth * level };
}

const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

// Operators get a filled box, operands a plain one.
export function treeSvg(sexpr, label) {
  const { nodes, edges, width, height } = layoutTree(parseSexpr(sexpr));
  const parts = [];
  for (const e of edges) {
    parts.push(`<line x1="${e.from.x}" y1="${e.from.y + 11}" x2="${e.to.x}" y2="${e.to.y - 11}" class="pt-edge"/>`);
  }
  for (const n of nodes) {
    const w = Math.max(28, n.label.length * 7.4 + 14);
    parts.push(
      `<g class="${n.leaf ? 'pt-leaf' : 'pt-op'}"><rect x="${n.x - w / 2}" y="${n.y - 11}" width="${w}" height="22" rx="6"/>` +
        `<text x="${n.x}" y="${n.y + 4}" text-anchor="middle">${esc(n.label)}</text></g>`,
    );
  }
  return (
    `<svg viewBox="0 0 ${width} ${height}" width="${width}" role="img" aria-label="${esc(label)}">` +
    parts.join('') +
    `</svg>`
  );
}
