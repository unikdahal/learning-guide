// A deliberately tiny, deterministic inner-equijoin and fully associative LRU model.
export const buildRows = [{"id":"A","key":1},{"id":"B","key":17},{"id":"C","key":65},{"id":"D","key":1}];
export const probeRows = [{"id":"Q1","key":65},{"id":"Q2","key":33},{"id":"Q3","key":1},{"id":"Q4","key":129},{"id":"Q5","key":null},{"id":"Q6","key":65}];
export function tag(key){return Math.floor(key/16)%4}
export function buildTable(rows){
  const slots=Array(16).fill(null),groups=[];
  for(const row of rows){
    if(row.key===null)continue;
    let s=row.key%16;
    while(slots[s]!==null && groups[slots[s]].key!==row.key)s=(s+1)%16;
    if(slots[s]===null){slots[s]=groups.length;groups.push({key:row.key,ids:[]});}
    groups[slots[s]].ids.push(row.id);
  }
  const payload=groups.flatMap(g=>g.ids);
  return {slots,groups,payload};
}
export function traceLayout(options){
  const {layout="packed",tags=true,capacity=4,empty=false}=options;
  const {slots,groups,payload}=buildTable(empty?[]:buildRows);
  let cache=[],output=[],events=[],misses=0,accesses=0,comparisons=0,probeMisses=0;
  const add=(probe,stage,detail,slot=null,group=null,line=null,emitted=null)=>{
    let hit=null,evicted=null;
    if(line!==null){
      accesses++;const i=cache.indexOf(line);hit=i>=0;
      if(hit)cache.splice(i,1);
      else {misses++;probeMisses++;if(cache.length===capacity)evicted=cache.pop();}
      cache.unshift(line);
    }
    if(stage==="key")comparisons++;
    if(emitted!==null)output.push(probe.id+"–"+emitted);
    events.push({probe:probe.id,key:probe.key,stage,detail,slot,group,line,hit,evicted,cache:[...cache],output:[...output],misses,accesses,comparisons,probeMisses});
  };
  for(const p of probeRows){
    probeMisses=0;
    if(p.key===null){add(p,"skip","NULL = any key is not TRUE; skip.");continue;}
    for(let offset=0;offset<16;offset++){
      const s=(p.key%16+offset)%16,g=slots[s];
      const line="B"+Math.floor(s/8);
      if(g===null){add(p,"bucket","Empty slot: no match; stop.",s,null,line);break;}
      const entry=groups[g],mismatch=tags&&tag(p.key)!==tag(entry.key);
      add(p,"bucket",mismatch?"Tag differs; reject without loading key.":tags?"Tag agrees; compare full key.":"Tag disabled; compare full key.",s,g,line);
      if(mismatch)continue;
      add(p,"key",entry.key===p.key?"Full key equals; gather every row in group.":"Full key differs; continue linear probing.",s,g,"K"+(layout==="packed"?Math.floor(g/4):g*2));
      if(entry.key!==p.key)continue;
      for(const id of entry.ids)add(p,"payload","Gather "+id+" and emit "+p.id+"–"+id+".",s,g,"P"+payload.indexOf(id),id);
      break;
    }
  }
  return {slots,groups,payload,events};
}
