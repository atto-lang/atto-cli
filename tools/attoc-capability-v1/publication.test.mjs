import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdtemp,rm,readFile,writeFile,readdir,realpath,symlink} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {publishSnapshot} from './publication.mjs';
const bytes=Buffer.from('synthetic artifact only');
const hash=b=>createHash('sha256').update(b).digest('hex');
async function withDir(fn){const d=await mkdtemp(join(await realpath(tmpdir()),'attoc-publish-'));try{await fn(d);}finally{await rm(d,{recursive:true,force:true});}}
test('publish complete verified bytes and remove staging link',()=>withDir(async d=>{const r=await publishSnapshot(d,'guest.o',bytes,hash(bytes));assert.equal(r.status,'LOCAL_SNAPSHOT_PUBLISHED');assert.equal(r.execution_authorized,false);assert.deepEqual(await readFile(join(d,'guest.o')),bytes);assert.deepEqual(await readdir(d),['guest.o']);}));
test('digest mismatch publishes nothing',()=>withDir(async d=>{assert.equal((await publishSnapshot(d,'guest.o',bytes,'0'.repeat(64))).status,'DENIED');assert.deepEqual(await readdir(d),[]);}));
test('existing destination preserved',()=>withDir(async d=>{await writeFile(join(d,'guest.o'),'original');assert.equal((await publishSnapshot(d,'guest.o',bytes,hash(bytes))).reason,'destination-exists');assert.equal(await readFile(join(d,'guest.o'),'utf8'),'original');assert.deepEqual(await readdir(d),['guest.o']);}));
test('concurrent publishers exactly one wins',()=>withDir(async d=>{const other=Buffer.from('other');const results=await Promise.all([publishSnapshot(d,'guest.o',bytes,hash(bytes)),publishSnapshot(d,'guest.o',other,hash(other))]);assert.equal(results.filter(r=>r.status==='LOCAL_SNAPSHOT_PUBLISHED').length,1);const winner=results[0].status==='LOCAL_SNAPSHOT_PUBLISHED'?bytes:other;assert.deepEqual(await readFile(join(d,'guest.o')),winner);assert.deepEqual(await readdir(d),['guest.o']);}));
test('reject path escapes and invalid names',()=>withDir(async d=>{for(const name of ['../guest.o','/guest.o','a/b','a\\b','a:stream','con.o','guest.','Guest.o',''])assert.equal((await publishSnapshot(d,name,bytes,hash(bytes))).status,'DENIED');assert.deepEqual(await readdir(d),[]);}));
test('caller byte mutation after call cannot affect snapshot',()=>withDir(async d=>{const b=Buffer.from(bytes);const p=publishSnapshot(d,'guest.o',b,hash(b));b.fill(0);assert.equal((await p).status,'LOCAL_SNAPSHOT_PUBLISHED');assert.deepEqual(await readFile(join(d,'guest.o')),bytes);}));
test('symlink destination preserved',{skip:process.platform==='win32'},()=>withDir(async d=>{await writeFile(join(d,'original'),'original');await symlink(join(d,'original'),join(d,'guest.o'));assert.equal((await publishSnapshot(d,'guest.o',bytes,hash(bytes))).reason,'destination-exists');assert.equal(await readFile(join(d,'original'),'utf8'),'original');}));
