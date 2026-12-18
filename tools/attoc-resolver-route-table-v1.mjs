import {readFileSync} from 'node:fs';
// Exhaustive finite vocabulary against the actual Rust route table, not native execution.
function check(source){
 const expected=[
 ["llvm","linux","amd64","gnu","llvm-ir","LlvmLinuxAmd64Ir"],
 ["llvm","linux","arm64","gnu","llvm-ir","LlvmLinuxArm64Ir"],
 ["llvm","linux","i686","gnu","llvm-ir","LlvmLinuxI686Ir"],
 ["llvm","wasm","wasm32","bare","llvm-ir","LlvmWasm32Ir"],
 ["llvm","linux","armv7","gnueabihf","llvm-ir","LlvmLinuxArmv7Ir"],
 ["llvm","bare-metal","thumbv7m","eabi","llvm-ir","LlvmThumbv7mIr"],
 ["rust","wasm","wasm32","bare","wasm","RustWasmStrict"],
 ["rust","javascript","portable","none","js","RustJs"],
 ["js","javascript","portable","none","js","JsScalar"],
 ["forge","native","amd64","unspecified","asm","ForgeX86Assembly"],
 ["cranelift","host","host","host","object","CraneliftHostStrictObject"],
 ["net","dotnet","portable","cil","dll","NetCil"],
 ["hdl","hardware","unspecified","none","sv","HdlStrictRtl"],
 ["realtime","c","portable","none","c","RealtimeStrictC"]];
 const actual=[...source.matchAll(/\("([^"]+)", "([^"]+)", "([^"]+)", "([^"]+)", "([^"]+)"\) => Route::(\w+),/g)].map(m=>m.slice(1));
 if(actual.length!==14)throw Error("route count");
 const key=a=>JSON.stringify(a.slice(0,5));
 const oracle=new Map(expected.map(x=>[key(x),x[5]]));
 const table=new Map(actual.map(x=>[key(x),x[5]]));
 if(table.size!==actual.length)throw Error("duplicate tuple");
 const dims=Array.from({length:5},(_,i)=>[...new Set([...expected.map(x=>x[i]),"unknown"])]);
 dims[0].push("java","wasm","atto");
 let count=0,accepted=0;
 const mutations={ignoreAbi:false,ignoreArch:false,ignoreEmit:false,ignoreBackend:false,ignorePlatform:false,remap:false};
 function walk(t){
  if(t.length!==5){for(const v of dims[t.length])walk([...t,v]);return;}
  count++;
  const e=oracle.get(key(t)),a=table.get(key(t));
  if(a!==e)throw Error("route mismatch "+key(t));
  if(e)accepted++;
  for(const [name,i] of [["ignoreAbi",3],["ignoreArch",2],["ignoreEmit",4],["ignoreBackend",0],["ignorePlatform",1]]){
    const found=actual.find(row=>t.every((v,k)=>k===i||v===row[k]))?.[5];
    if(found!==e)mutations[name]=true;
  }
  const remapped=table.get(key(t))===actual[0][5]?actual[1][5]:table.get(key(t));
  if(remapped!==e)mutations.remap=true;
 }
 walk([]);
 if(accepted!==14||Object.values(mutations).some(x=>!x))throw Error("missing control");
 return {status:"PASS_STATIC_TABLE_ORACLE_ONLY",count,accepted,mutations};
}
console.log(JSON.stringify(check(readFileSync(new URL('../crates/oreslang-compiler-client/src/route_binding.rs',import.meta.url),'utf8'))));
