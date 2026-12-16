import test from 'node:test';
import assert from 'node:assert/strict';
import { buildRows, probeRows, buildTable, traceLayout } from '../../src/components/visuals/joins/cache-layout-model.mjs';

test('linear probing and duplicate groups preserve every build row',()=>{
  const t=buildTable(buildRows);
  assert.deepEqual(t.slots.slice(0,5),[null,0,1,2,null]);
  assert.deepEqual(t.groups.map(g=>g.ids),[['A','D'],['B'],['C']]);
  assert.deepEqual(t.payload,['A','D','B','C']);
});
test('layout, tag and LRU options preserve SQL bag and count accesses',()=>{
  const expected=probeRows.flatMap(p=>buildRows.filter(b=>p.key!==null&&p.key===b.key).map(b=>p.id+'–'+b.id)).sort();
  for(const layout of ['packed','wide'])for(const tags of [true,false])for(const capacity of [2,4,8])for(const empty of [false,true]){
    const {events}=traceLayout({layout,tags,capacity,empty});
    const last=events.at(-1);
    assert.deepEqual([...last.output].sort(),empty?[]:expected);
    assert.equal(last.accesses,events.filter(e=>e.line!==null).length);
    assert.equal(last.misses,events.filter(e=>e.hit===false).length);
    assert.ok(events.every(e=>e.cache.length<=capacity&&new Set(e.cache).size===e.cache.length));
    assert.ok(events.filter(e=>e.probe==='Q5').every(e=>e.line===null));
  }
});
test('cold Q1 has three packed misses, four wide misses; tags reject Q2',()=>{
  const first=(layout,tags,probe)=>traceLayout({layout,tags,capacity:4}).events.filter(e=>e.probe===probe);
  assert.deepEqual(first('packed',true,'Q1').map(e=>e.line),['B0','K0','B0','B0','K0','P3']);
  assert.equal(first('packed',true,'Q1').at(-1).probeMisses,3);
  assert.equal(first('wide',true,'Q1').at(-1).probeMisses,4);
  assert.equal(first('packed',true,'Q2').filter(e=>e.stage==='key').length,0);
  assert.equal(first('packed',false,'Q2').filter(e=>e.stage==='key').length,3);
  assert.equal(first('packed',true,'Q4').filter(e=>e.stage==='key').length,2);
});
