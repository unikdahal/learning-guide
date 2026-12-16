import {test} from 'node:test';
import assert from 'node:assert/strict';
import {planRead} from '../../src/components/visuals/representation/read-granularity.mjs';

test('sparse and dense selections conserve useful bytes, but not fetched bytes or ranges',()=>{
  const cases=[["scattered",2,16,384,6,32],["scattered",2,4,96,6,32],["contiguous",2,16,128,2,64],["contiguous",2,4,64,4,64],["dense",2,16,512,8,512],["dense",2,4,512,32,512],["empty",2,4,0,0,0],["duplicates",2,4,64,4,16],["scattered",1,4,48,3,16],["scattered",4,4,192,12,64]];
  const scenarios={"scattered":[2,3,18,49],"contiguous":[0,1,2,3,4,5,6,7],"dense":[0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47,48,49,50,51,52,53,54,55,56,57,58,59,60,61,62,63],"empty":[],"duplicates":[49,2,49]};
  for(const [s,c,u,b,r,v] of cases){
    const a=planRead(scenarios[s],c,u);
    assert.deepEqual([a.bytes,a.requests,a.useful],[b,r,v]);
    assert.equal(a.groups.reduce((sum,g)=>sum+g.hits,0),new Set(scenarios[s]).size);
  }
});
test('duplicates and ordering are preserved, empty amplification is undefined, invalid rows fail',()=>{
  assert.deepEqual(planRead([49,2,49],2,4).output,[
    {row:49,values:[490,491]},{row:2,values:[20,21]},{row:49,values:[490,491]}
  ]);
  assert.equal(planRead([],2,4).amplification,null);
  assert.throws(()=>planRead([64],2,4),RangeError);
  assert.throws(()=>planRead([-1],2,4),RangeError);
});
