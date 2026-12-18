// Compare an operator's output columns with its inputs' columns, for the operator-schema lab.
// Nodes are recorded in pre-order: { depth, op, fields: [[qualifiedName, type, nullable, bareName], ...] }.

/** Direct inputs: later nodes exactly one level deeper, until the node's subtree ends. */
export function inputsOf(nodes, i) {
  const out = [];
  for (let k = i + 1; k < nodes.length && nodes[k].depth > nodes[i].depth; k++) {
    if (nodes[k].depth === nodes[i].depth + 1) out.push(nodes[k]);
  }
  return out;
}

/** The input column each output column came from. Operators that pass every input column through in
 *  order (scans, filters, joins, aliases) are matched by position, comparing unqualified names because an
 *  alias renames the qualifier. Others (projections, aggregates) are matched by qualified name. */
export function sources(node, inputs) {
  const all = inputs.flatMap((n) => n.fields);
  const positional = all.length === node.fields.length && all.every((g, k) => g[3] === node.fields[k][3]);
  return node.fields.map((f, k) => (positional ? all[k] : inputs[0]?.fields.find((g) => g[0] === f[0])));
}

/** A short note on how a column differs from its source, or '' if unchanged. */
export function change(field, src, hasInput) {
  if (!hasInput) return '';
  if (!src) return 'new';
  const notes = [];
  if (src[1] !== field[1]) notes.push(`was ${src[1]}`);
  if (src[2] !== field[2]) notes.push(field[2] ? 'now nullable' : 'now not null');
  return notes.join(', ');
}
