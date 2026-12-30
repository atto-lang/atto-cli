import {resolve} from './attoc-resolver-model-v1.mjs';
const base={target:"linux",arch:"amd64",abi:"gnu",emit:"exe"};
const candidate=(backend,rank,c,bits)=>({...base,backend,rank,digest:c.repeat(64),installed:!!(bits&1),verified:!!(bits&2),release:!!(bits&4),guestAot:!!(bits&8),hostAot:!!(bits&8)&&!!(bits&16),guestZeroGc:!!(bits&32),hostZeroGc:!!(bits&32)&&!!(bits&64),hardRt:!!(bits&128)});
const rows=[];
for(let i=0;i<32;i++){
  const a=i<4?[0,255,255,0][i]:((i*73+19)&255);
  const b=i<4?[255,0,255,0][i]:((i*137+251)&255);
  const entries=[candidate("llvm",0,"a",a),candidate("forge",1,"b",b)];
  for(const profile of ["dev","release","strict-aot","hard-rt"])for(const scope of ["guest","host"])for(const gc of ["none","allowed"])for(const backend of [null,"llvm","forge"]){
    const r=resolve({...base,profile,scope,gc,backend,pin:null},entries);
    const expected=r.status==="rejected"?0:r.backend==="llvm"?1:2;
    rows.push([a,b,profile,scope,gc,backend??"auto",expected].join("\t"));
  }
}
console.log(rows.join("\n"));
