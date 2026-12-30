import {test} from 'node:test';
import assert from 'node:assert/strict';
import {classify,families} from './object-format.mjs';
import {spawnSync} from 'node:child_process';
import {mkdtempSync,writeFileSync,readFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
function elf(c,m){
 const [h,s,o,z,n]=c===1?[52,40,32,46,48]:[64,64,40,58,60];
 const b=Buffer.alloc(h+s);Buffer.from([127,69,76,70,c,1,1]).copy(b);
 b.writeUInt16LE(1,16);b.writeUInt16LE(m,18);b.writeUInt32LE(1,20);
 b.writeUInt32LE(h,o);b.writeUInt16LE(h,z-6);b.writeUInt16LE(s,z);b.writeUInt16LE(1,n);
 return b;
}
for(const [c,m,f] of [[1,3,'elf32-x86'],[1,40,'elf32-arm'],[2,62,'elf64-x86'],[2,183,'elf64-arm']]){
 test(f+' valid and every truncated prefix',()=>{const b=elf(c,m);assert.equal(classify(b),f);for(let i=0;i<b.length;i++)assert.equal(classify(b.subarray(0,i)),null);});
 test(f+' corrupted headers',()=>{const b=elf(c,m);for(const [i,v] of [[0,0],[4,3],[5,2],[6,2],[16,2],[18,255],[20,0],[c===1?48:60,0]]){const bad=Buffer.from(b);bad[i]=v;assert.equal(classify(bad),null);}});
}
test('wasm v1 header only',()=>{const b=Buffer.from([0,97,115,109,1,0,0,0]);assert.equal(classify(b),'wasm-v1');for(let i=0;i<8;i++)assert.equal(classify(b.subarray(0,i)),null);b[4]=2;assert.equal(classify(b),null);});
test('ARM subtype is intentionally ambiguous',()=>assert.equal(families['armv7-unknown-linux-gnueabihf'],families['thumbv7m-none-eabi']));
test('non-buffer and shared buffer rejected',()=>{assert.equal(classify(null),null);assert.equal(classify(Buffer.from(new SharedArrayBuffer(8))),null);});
// Fixed source-only fixture: no Atto compiler or guest is invoked.
// Required on the explicit Clang smoke invocation, optional in ordinary Node suite.
test('six real Clang cross-target object headers',{skip:process.env.ATTOC_CLANG_SMOKE!=='1'},()=>{
 const d=mkdtempSync(join(tmpdir(),'attoc-object-'));
 try {
  const src=join(d,'fixture.c');writeFileSync(src,'int atto_fixture(void) { return 42; }\n');
  for(const [target,family] of Object.entries(families)){
   const out=join(d,target+'.o');
   const r=spawnSync('clang',['--target='+target,'-ffreestanding','-fno-stack-protector','-c',src,'-o',out],{shell:false,timeout:10000,maxBuffer:65536});
   assert.equal(r.status,0,String(r.stderr));const b=readFileSync(out);assert.equal(classify(b),family,target);
   for(const other of new Set(Object.values(families)))if(other!==family)assert.notEqual(classify(b),other);
  }
 }finally{rmSync(d,{recursive:true,force:true});}
});
