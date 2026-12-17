// Pure simulation model for Module 06 #1: Interpreting expression trees.

export function evalExprTreePerRow({ rows = 100_000, nodes = 7 } = {}) {
  // Example tree: (+ (* a b) (- c 10)) => 7 AST nodes (3 ops + 4 leaves)
  const recursiveCalls = rows * nodes;
  const virtualDispatches = rows * nodes;
  const vectorizedLoopOps = Math.ceil(rows / 2048) * 3; // 3 tight SIMD loops per batch
  return {
    rows,
    nodes,
    recursiveCalls,
    virtualDispatches,
    vectorizedLoopOps,
    dispatchRatio: Math.round(virtualDispatches / Math.max(1, vectorizedLoopOps)),
    trace: [
      'eval(Add)',
      ' ├─ eval(Mul) → eval(Col a)=12, eval(Col b)=4 → 48',
      ' └─ eval(Sub) → eval(Col c)=30, eval(Lit 10)=10 → 20',
      '⇒ returns 68 (7 recursive calls for ONE row!)',
    ],
  };
}
