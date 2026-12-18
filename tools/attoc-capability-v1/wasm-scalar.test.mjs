import {test} from 'node:test';
import assert from 'node:assert/strict';
import {inspectScalarWasm} from './wasm-scalar.mjs';
import {spawnSync} from 'node:child_process';
import {mkdtempSync,writeFileSync,readFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
const head=[0,97,115,109,1,0,0,0];
const sections=[[1,[1,96,0,1,126]],[3,[1,0]],[5,[1,1,2,2]],[7,[2,6,109,101,109,111,114,121,2,0,4,109,97,105,110,0,0]],[10,[1,4,0,66,42,11]]];
const moduleBytes=(s=sections)=>Buffer.from([...head,...s.flatMap(([id,b])=>[id,b.length,...b])]);
const change=(id,payload)=>moduleBytes(sections.map(([k,v])=>[k,k===id?payload:v]));
const deny=b=>{const r=inspectScalarWasm(b);assert.equal(r.status,'DENIED');assert.equal(r.execution_authorized,false);assert.equal(r.qualification_verified,false);};
test('exact scalar fixture',()=>{const b=moduleBytes();const r=inspectScalarWasm(b);assert.equal(r.status,'LOCAL_SCALAR_WASM_MATCH');assert.equal(r.value,'42');assert.equal(r.execution_authorized,false);assert.equal(r.qualification_verified,false);assert.equal(new WebAssembly.Instance(new WebAssembly.Module(b)).exports.main(),42n);});
test('negative constant',()=>assert.equal(inspectScalarWasm(change(10,[1,4,0,66,127,11])).value,'-1'));
test('all truncated prefixes reject',()=>{const b=moduleBytes();for(let i=0;i<b.length;i++)deny(b.subarray(0,i));});
for(const [name,b] of Object.entries({imports:moduleBytes([...sections.slice(0,1),[2,[0]],...sections.slice(1)]),start:moduleBytes([...sections.slice(0,-1),[8,[0]],sections.at(-1)]),custom:moduleBytes([[0,[0]],...sections]),duplicate:moduleBytes([sections[0],...sections]),memoryGrow:change(5,[1,1,2,3]),unbounded:change(5,[1,0,2]),shared:change(5,[1,3,2,2]),memory64:change(5,[1,5,2,2]),wrongType:change(1,[1,96,0,1,127]),wrongExport:change(7,[1,4,109,97,105,110,0,0]),codeExtra:change(10,[1,5,0,66,42,1,11]),noncanonicalConst:change(10,[1,5,0,66,170,0,11]),wrongLength:change(10,[1,5,0,66,42,11]),badOrder:moduleBytes([...sections].reverse()),element:moduleBytes([...sections.slice(0,-1),[9,[0]],sections.at(-1)]),data:moduleBytes([...sections,[11,[0]]]),headerOnly:Buffer.from(head),overlongSize:Buffer.from([...head,1,133,0,1,96,0,1,126])}))test(name,()=>deny(b));
test('malformed and shared inputs reject',()=>{deny(null);deny(Buffer.alloc(65537));deny(Buffer.from(new SharedArrayBuffer(8)));});
test('real linked Clang fixture executes 42',{skip:process.env.ATTOC_CLANG_SMOKE!=='1'},()=>{
 const d=mkdtempSync(join(tmpdir(),'attoc-wasm-'));
 try{const src=join(d,'fixture.c'),out=join(d,'fixture.wasm');writeFileSync(src,'__attribute__((export_name("main"))) long long atto_fixture(void) { return 42; }\n');const r=spawnSync('clang',['--target=wasm32','-O2','-ffreestanding','-nostdlib','-Wl,--no-entry','-Wl,--export-memory','-Wl,--initial-memory=131072','-Wl,--max-memory=131072','-Wl,--strip-all',src,'-o',out],{shell:false,timeout:10000,maxBuffer:65536});assert.equal(r.status,0,String(r.stderr));const b=readFileSync(out);assert.equal(inspectScalarWasm(b).value,'42');const i=new WebAssembly.Instance(new WebAssembly.Module(b));assert.equal(i.exports.main(),42n);assert.equal(i.exports.memory.buffer.byteLength,131072);assert.throws(()=>i.exports.memory.grow(1),RangeError);}finally{rmSync(d,{recursive:true,force:true});}
});
