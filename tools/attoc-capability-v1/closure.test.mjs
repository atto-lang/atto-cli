import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {verifyClosure} from './closure.mjs';
const sha=b=>createHash('sha256').update(b).digest('hex');
function fixture(){
 const files=[{path:'bin/compiler',bytes:Buffer.from('compiler')},{path:'bin/loader',bytes:Buffer.from('loader')},{path:'lib/core.so',bytes:Buffer.from('dependency')}];
 const entries=files.map((f,i)=>({path:f.path,role:['compiler','loader','dependency'][i],sha256:sha(f.bytes),size:f.bytes.length}));
 const manifest={schema:1,entries};return {manifest,files,root:sha(Buffer.from(JSON.stringify(manifest)))};
}
const run=f=>verifyClosure(f.manifest,f.files,f.root);
function deny(f){const r=run(f);assert.equal(r.status,'DENIED');assert.equal(r.execution_authorized,false);}
function repin(f){f.root=sha(Buffer.from(JSON.stringify(f.manifest)));return f;}
test('complete closure matches without authorization',()=>{const r=run(fixture());assert.equal(r.status,'LOCAL_CLOSURE_BYTES_MATCH');assert.equal(r.file_count,3);assert.equal(r.execution_authorized,false);assert.equal(r.qualification_verified,false);});
test('file arrival order irrelevant',()=>{const f=fixture();f.files.reverse();assert.equal(run(f).status,'LOCAL_CLOSURE_BYTES_MATCH');});
for(const [name,change] of Object.entries({
 compilerSwap:f=>f.files[0].bytes[0]^=1,loaderSwap:f=>f.files[1].bytes[0]^=1,dependencySwap:f=>f.files[2].bytes[0]^=1,
 missing:f=>f.files.pop(),duplicate:f=>f.files[2]=f.files[0],extra:f=>f.files.push({path:'extra',bytes:Buffer.from('x')}),
 root:f=>f.root='0'.repeat(64),order:f=>{f.manifest.entries.reverse();repin(f);},
 noLoader:f=>{f.manifest.entries[1].role='dependency';repin(f);},twoCompilers:f=>{f.manifest.entries[2].role='compiler';repin(f);},
 shared:f=>{const b=Buffer.from(new SharedArrayBuffer(f.files[0].bytes.length));f.files[0].bytes.copy(b);f.files[0].bytes=b;},
 extraField:f=>{f.manifest.entries[0].mode=511;repin(f);},size:f=>{f.manifest.entries[0].size=1;repin(f);},
 prefix:f=>{f.manifest.entries[0].path='bin';f.files[0].path='bin';repin(f);}
}))test(name,()=>{const f=fixture();change(f);deny(f);});
for(const name of ['../compiler','/compiler','bin//compiler','bin/./compiler','bin/../compiler','bin/Compiler','bin/compiler.','bin/con.txt','bin/aux','bin/lpt1','bin/compiler:stream','bin\\compiler','bin/compiler\n'])test('reject path '+JSON.stringify(name),()=>{const f=fixture();f.manifest.entries[0].path=name;f.files[0].path=name;deny(repin(f));});
test('one read of caller-controlled file path',()=>{const f=fixture();let reads=0;Object.defineProperty(f.files[0],'path',{enumerable:true,get(){return ++reads===1?'bin/compiler':'bin/loader';}});assert.equal(run(f).status,'LOCAL_CLOSURE_BYTES_MATCH');assert.equal(reads,1);});
test('one read of caller-controlled bytes',()=>{const f=fixture();const original=f.files[0].bytes;let reads=0;Object.defineProperty(f.files[0],'bytes',{enumerable:true,get(){return ++reads===1?original:Buffer.from('malicious');}});assert.equal(run(f).status,'LOCAL_CLOSURE_BYTES_MATCH');assert.equal(reads,1);});
test('one read of manifest field',()=>{const f=fixture();let reads=0;Object.defineProperty(f.manifest.entries[0],'role',{enumerable:true,get(){return ++reads===1?'compiler':'dependency';}});assert.equal(run(f).status,'LOCAL_CLOSURE_BYTES_MATCH');assert.equal(reads,1);});
