// Pure miniature SQL tokenizer and precedence-climbing expression parser.
const KEYWORDS = new Set(['SELECT', 'FROM', 'WHERE', 'AND', 'OR', 'NOT', 'AS', 'ORDER', 'BY', 'LIMIT', 'TRUE', 'FALSE', 'NULL']);

export function tokenizeSql(input) {
  const tokens = [];
  let i = 0;
  while (i < input.length) {
    const ch = input[i];
    if (/\s/.test(ch)) {
      i++;
      continue;
    }
    if (ch === '"' || ch === "'") {
      const quote = ch;
      let j = i + 1;
      while (j < input.length && input[j] !== quote) j++;
      const text = input.slice(i, Math.min(j + 1, input.length));
      tokens.push({ kind: quote === '"' ? 'IDENT' : 'STRING', text });
      i = j + 1;
      continue;
    }
    if (/[0-9]/.test(ch)) {
      let j = i;
      while (j < input.length && /[0-9.]/.test(input[j])) j++;
      tokens.push({ kind: 'NUMBER', text: input.slice(i, j) });
      i = j;
      continue;
    }
    if (/[A-Za-z_]/.test(ch)) {
      let j = i;
      while (j < input.length && /[A-Za-z0-9_.]/.test(input[j])) j++;
      const text = input.slice(i, j);
      const upper = text.toUpperCase();
      tokens.push({ kind: KEYWORDS.has(upper) ? 'KEYWORD' : 'IDENT', text });
      i = j;
      continue;
    }
    const two = input.slice(i, i + 2);
    if (['>=', '<=', '!=', '<>'].includes(two)) {
      tokens.push({ kind: 'OP', text: two });
      i += 2;
      continue;
    }
    if ('+-*/=<>(),;'.includes(ch)) {
      tokens.push({ kind: '().,;'.includes(ch) ? 'PUNCT' : 'OP', text: ch });
      i++;
      continue;
    }
    tokens.push({ kind: 'UNKNOWN', text: ch });
    i++;
  }
  return tokens;
}

const PREC = { OR: 1, AND: 2, '=': 3, '!=': 3, '<>': 3, '<': 3, '>': 3, '<=': 3, '>=': 3, '+': 4, '-': 4, '*': 5, '/': 5 };

export function parseExprToSExpr(exprText) {
  const toks = tokenizeSql(exprText).filter((t) => t.kind !== 'UNKNOWN');
  let pos = 0;

  function parsePrimary() {
    const t = toks[pos];
    if (!t) return '?';
    if (t.text.toUpperCase() === 'NOT') {
      pos++;
      return `(NOT ${parsePrimary()})`;
    }
    if (t.text === '(') {
      pos++;
      const inner = parsePrec(1);
      if (toks[pos]?.text === ')') pos++;
      return inner;
    }
    pos++;
    return t.text;
  }

  function parsePrec(minPrec) {
    let left = parsePrimary();
    while (pos < toks.length) {
      const op = toks[pos].text.toUpperCase();
      const prec = PREC[op];
      if (!prec || prec < minPrec) break;
      pos++;
      const right = parsePrec(prec + 1);
      left = `(${op} ${left} ${right})`;
    }
    return left;
  }

  return { tokens: toks, sExpr: toks.length ? parsePrec(1) : '∅' };
}
