import {classify} from './attoc-capability-v1/object-format.mjs';
// Exhaustive finite header vocabulary. The independent oracle enumerates only
// four allowed class/machine pairs; no claim about complete ELF semantics.
const expected=new Map([[65539,'elf32-x86'],[65576,'elf32-arm'],[131134,'elf64-x86'],[131255,'elf64-arm']]);
let checked=0,accepted=0;
for(let c=0;c<4;c++){
 const base=c===1?52:64, section=c===1?40:64, offset=c===1?32:40;
 const b=Buffer.alloc(base+section);
 b.set([127,69,76,70,c,1,1]);b[16]=1;b[20]=1;
 b.writeUInt32LE(base,offset);
 b.writeUInt16LE(base,c===1?40:52);
 b.writeUInt16LE(section,c===1?46:58);
 b.writeUInt16LE(1,c===1?48:60);
 for(let m=0;m<=65535;m++){
  b.writeUInt16LE(m,18);
  const e=expected.get(c*65536+m)??null;
  if(classify(b)!==e)throw Error('class/machine mismatch');
  checked++;if(e!==null)accepted++;
 }
}
if(accepted!==4)throw Error('unexpected acceptance');
console.log(JSON.stringify({status:'PASS_FINITE_HEADER_ORACLE_ONLY',checked,accepted,rejected:checked-accepted}));
