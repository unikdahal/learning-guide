// Pure Dremel / Parquet Repetition (R) and Definition (D) level encoder & decoder for nested lists.
export const fixtures = {
  links: {
    name: 'Optional list of required elements: [7, 8], NULL, []',
    maxRep: 1,
    maxDef: 2,
    docs: [
      { id: 'doc0', list: [7, 8] },
      { id: 'doc1', list: null },
      { id: 'doc2', list: [] },
    ],
  },
  nullableItems: {
    name: 'Optional list of optional elements: [10, NULL, 30], []',
    maxRep: 1,
    maxDef: 3,
    docs: [
      { id: 'doc0', list: [10, null, 30] },
      { id: 'doc1', list: [] },
    ],
  },
  nestedLists: {
    name: 'Repeated list of repeated ints: [[1, 2], []], [[]]',
    maxRep: 2,
    maxDef: 3,
    nested: true,
    docs: [
      { id: 'doc0', list: [[1, 2], []] },
      { id: 'doc1', list: [[]] },
    ],
  },
};

export function encodeFixture(key = 'links') {
  const fx = fixtures[key] ?? fixtures.links;
  const triples = [];

  if (fx.nested) {
    for (const doc of fx.docs) {
      let firstInDoc = true;
      for (const inner of doc.list) {
        if (inner.length === 0) {
          triples.push({ doc: doc.id, val: null, r: firstInDoc ? 0 : 1, d: 2, note: 'Empty inner list (D=2 < maxDef=3)' });
          firstInDoc = false;
        } else {
          let firstInInner = true;
          for (const v of inner) {
            const r = firstInDoc ? 0 : firstInInner ? 1 : 2;
            triples.push({ doc: doc.id, val: v, r, d: 3, note: r === 0 ? 'New doc & inner list' : r === 1 ? 'New inner list' : 'Repeated element in inner list' });
            firstInDoc = false;
            firstInInner = false;
          }
        }
      }
    }
    return { ...fx, triples };
  }

  for (const doc of fx.docs) {
    if (doc.list === null) {
      triples.push({ doc: doc.id, val: null, r: 0, d: 0, note: 'Outer list is NULL (D=0)' });
    } else if (doc.list.length === 0) {
      triples.push({ doc: doc.id, val: null, r: 0, d: 1, note: 'Outer list present, empty (D=1)' });
    } else {
      doc.list.forEach((v, idx) => {
        const r = idx === 0 ? 0 : 1;
        if (v === null) {
          triples.push({ doc: doc.id, val: null, r, d: 2, note: 'List element slot exists, value is NULL (D=2 < 3)' });
        } else {
          triples.push({ doc: doc.id, val: v, r, d: fx.maxDef, note: r === 0 ? 'First element in new record' : 'Repeated element in same list (R=1)' });
        }
      });
    }
  }
  return { ...fx, triples };
}
