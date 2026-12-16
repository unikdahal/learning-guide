// Educational model: 64 required Int32 rows, one logical range per touched unit and column.
/** @param {number[]} rows @param {number} columns @param {number} unit */
export function planRead(rows, columns, unit) {
  if (![4,16].includes(unit) || ![1,2,4].includes(columns) || rows.some(r=>!Number.isInteger(r)||r<0||r>=64)) throw new RangeError("Invalid gather");
  const unique = [...new Set(rows)];
  const groups = Array.from({length:64/unit},(_,i)=>({start:i*unit,end:(i+1)*unit-1,hits:unique.filter(r=>Math.floor(r/unit)===i).length}));
  const touched=groups.filter(g=>g.hits>0).length;
  const bytes=touched*unit*columns*4;
  const useful=unique.length*columns*4;
  return {groups,touched,requests:touched*columns,bytes,useful,amplification:useful===0?null:bytes/useful,output:rows.map(r=>({row:r,values:Array.from({length:columns},(_,c)=>10*r+c)}))};
}
