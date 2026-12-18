import {inspectScalarWasm} from './attoc-capability-v1/wasm-scalar.mjs';
// Independent oracle for all one- and two-byte signed LEB payloads in a fixed module.
const prefix=[0,97,115,109,1,0,0,0,1,5,1,96,0,1,126,3,2,1,0,5,4,1,1,2,2,7,17,2,6,109,101,109,111,114,121,2,0,4,109,97,105,110,0,0];
function fixture(v){return Buffer.from([...prefix,10,v.length+5,1,v.length+3,0,66,...v,11]);}
let checked=0,accepted=0;
function verify(v,expected){const r=inspectScalarWasm(fixture(v));const actual=r.status==='LOCAL_SCALAR_WASM_MATCH'?Number(r.value):null;if(actual!==expected)throw Error('encoding mismatch '+JSON.stringify(v));checked++;if(expected!==null)accepted++;}
for(let a=0;a<256;a++){
 verify([a],a<128?(a<64?a:a-128):null);
 for(let b=0;b<256;b++){
  let expected=null;
  if(a>=128&&b<128){const n=(a-128)+128*(b<64?b:b-128);if(n< -64||n>63)expected=n;}
  verify([a,b],expected);
 }
}
if(checked!==65792||accepted!==16384)throw Error('oracle totals');
console.log(JSON.stringify({status:'PASS_FINITE_ENCODING_ORACLE_ONLY',checked,accepted,rejected:checked-accepted}));
