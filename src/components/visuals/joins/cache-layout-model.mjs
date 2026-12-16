// A deliberately tiny, deterministic inner-equijoin and fully associative LRU model.
/** @typedef {{id:string,key:number|null}} Row */
/** @typedef {{key:number,ids:string[]}} Group */
/** @typedef {{layout?:string,tags?:boolean,capacity?:number,empty?:boolean}} Options */
/** @typedef {{probe:string,key:number|null,stage:string,detail:string,slot:number|null,group:number|null,line:string|null,hit:boolean|null,evicted:string|null,cache:string[],output:string[],misses:number,accesses:number,comparisons:number,probeMisses:number}} Event */
/** @type {Row[]} */
export const buildRows = [{"id":"A","key":1},{"id":"B","key":17},{"id":"C","key":65},{"id":"D","key":1}];
/** @type {Row[]} */
export const probeRows = [{"id":"Q1","key":65},{"id":"Q2","key":33},{"id":"Q3","key":1},{"id":"Q4","key":129},{"id":"Q5","key":null},{"id":"Q6","key":65}];
/** @param {number} key */
export function tag(key){return Math.floor(key/16)%4}
/** @param {Row[]} rows */
export function buildTable(rows){
  /** @type {(number|null)[]} */
  const slots=Array(16).fill(null);
  /** @type {Group[]} */
  const groups=[];
  for(const row of rows){
    if(row.key===null)continue;
    if(!Number.isSafeInteger(row.key)||row.key<0)throw new Error("expected nonnegative safe integer key");
    let placed=false;
    for(let d=0;d<16;d++){
      const s=(row.key%16+d)%16, g=slots[s];
      if(g===null){slots[s]=groups.length;groups.push({key:row.key,ids:[row.id]});placed=true;break;}
      if(groups[g].key===row.key){groups[g].ids.push(row.id);placed=true;break;}
    }
    if(!placed)throw new Error("table full");
  }
  const payload=groups.flatMap(g=>g.ids);
  return {slots,groups,payload};
}
/** @param {Options} options */
export function traceLayout(options){
  const {layout="packed",tags=true,capacity=4,empty=false}=options;
  const {slots,groups,payload}=buildTable(empty?[]:buildRows);
  if(!Number.isInteger(capacity)||capacity<1)throw new Error("invalid cache capacity");
  /** @type {string[]} */
  const cache=[];
  /** @type {string[]} */
  const output=[];
  /** @type {Event[]} */
  const events=[];
  let misses=0,accesses=0,comparisons=0,probeMisses=0;
  /** @param {Row} probe
   * @param {string} stage
   * @param {string} detail
   * @param {number|null} slot
   * @param {number|null} group
   * @param {string|null} line
   * @param {string|null} emitted
   */
  const add=(probe,stage,detail,slot=null,group=null,line=null,emitted=null)=>{
    let hit=null,evicted=null;
    if(line!==null){
      accesses++;const i=cache.indexOf(line);hit=i>=0;
      if(hit)cache.splice(i,1);
      else {misses++;probeMisses++;if(cache.length===capacity)evicted=cache.pop()??null;}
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
