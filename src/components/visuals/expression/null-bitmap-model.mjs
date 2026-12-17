// Pure 8-lane validity bitmap & SQL 3VL kernel evaluation model.
export function evaluateLanes({ leftVals, leftValid, rightVals, rightValid, op = 'add' }) {
  const toMask = (bits) => bits.reduce((acc, v, i) => acc | ((v ? 1 : 0) << i), 0);
  const toHex = (m) => '0x' + m.toString(16).padStart(2, '0');
  const toBin = (m) => m.toString(2).padStart(8, '0');

  const lMask = toMask(leftValid);
  const rMask = toMask(rightValid);
  const outValid = [];
  const outVals = [];
  const hazards = [];

  for (let i = 0; i < 8; i++) {
    const lv = Boolean(leftValid[i]);
    const rv = Boolean(rightValid[i]);
    const l = leftVals[i];
    const r = rightVals[i];

    if (op === 'add') {
      const ok = lv && rv;
      outValid.push(ok);
      outVals.push(ok ? l + r : null);
    } else if (op === 'div') {
      if (!rv && r === 0) hazards.push(i);
      const ok = lv && rv && r !== 0;
      if (lv && rv && r === 0) hazards.push(i);
      outValid.push(ok);
      outVals.push(ok ? Math.trunc(l / r) : null);
    } else if (op === 'and3vl') {
      // SQL 3VL AND: FALSE AND NULL => FALSE (valid!)
      const lb = lv ? l !== 0 : null;
      const rb = rv ? r !== 0 : null;
      if (lb === false || rb === false) {
        outValid.push(true);
        outVals.push(0);
      } else if (lb === true && rb === true) {
        outValid.push(true);
        outVals.push(1);
      } else {
        outValid.push(false);
        outVals.push(null);
      }
    } else {
      // SQL 3VL OR: TRUE OR NULL => TRUE (valid!)
      const lb = lv ? l !== 0 : null;
      const rb = rv ? r !== 0 : null;
      if (lb === true || rb === true) {
        outValid.push(true);
        outVals.push(1);
      } else if (lb === false && rb === false) {
        outValid.push(true);
        outVals.push(0);
      } else {
        outValid.push(false);
        outVals.push(null);
      }
    }
  }

  const outMask = toMask(outValid);
  return {
    op,
    lMask,
    rMask,
    outMask,
    andMask: lMask & rMask,
    lHex: toHex(lMask),
    rHex: toHex(rMask),
    outHex: toHex(outMask),
    lBin: toBin(lMask),
    rBin: toBin(rMask),
    outBin: toBin(outMask),
    outValid,
    outVals,
    hazards: [...new Set(hazards)],
    matchesBitwiseAnd: outMask === (lMask & rMask),
  };
}
