import test from 'node:test';
import assert from 'node:assert/strict';
import { tracePairs, predicate, type Row } from '../../src/components/visuals/joins/nested-loop-model.ts';
const l: Row[] = [{id:'A',key:2},{id:'B',key:1},{id:'C',key:null}];
const r: Row[] = [{id:'X',key:2},{id:'Y',key:2},{id:'Z',key:3}];
test('each pair once, duplicates preserved, block count changes', () => {
  for (const b of [1,2,3,8]) {
    const steps=tracePairs(l,r,b,'eq');
    assert.equal(steps.length,9);
    assert.equal(new Set(steps.map(s=>s.i+':'+s.j)).size,9);
    assert.deepEqual(steps.filter(s=>s.result==='TRUE').map(s=>l[s.i].id+r[s.j].id).sort(),['AX','AY']);
    assert.equal(steps.filter(s=>s.result==='UNKNOWN').length,3);
    assert.equal(new Set(steps.map(s=>s.block)).size,Math.ceil(l.length/b));
  }
  assert.deepEqual(tracePairs(l,r,2,'eq').slice(0,3).map(s=>[s.i,s.j]),[[0,0],[1,0],[0,1]]);
});
test('non-equality, null-safe equality, empty inputs and invalid block', () => {
  assert.deepEqual(tracePairs(l,r,2,'lt').filter(s=>s.result==='TRUE').map(s=>l[s.i].id+r[s.j].id).sort(),['AZ','BX','BY','BZ']);
  const nullable=[...r.slice(0,2),{id:'Z',key:null}];
  assert.deepEqual(tracePairs(l,nullable,3,'safe').filter(s=>s.result==='TRUE').map(s=>l[s.i].id+nullable[s.j].id).sort(),['AX','AY','CZ']);
  assert.equal(predicate(null,null,'eq'),'UNKNOWN');
  assert.deepEqual(tracePairs([],r,1,'eq'),[]);
  assert.deepEqual(tracePairs(l,[],1,'empty'),[]);
  assert.throws(()=>tracePairs(l,r,0,'eq'),RangeError);
});
