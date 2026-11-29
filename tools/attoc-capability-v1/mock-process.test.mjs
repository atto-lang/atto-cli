import {test} from 'node:test';
import assert from 'node:assert/strict';
import {runMock} from './mock-process.mjs';
function denied(r,reason){assert.equal(r.status,'DENIED');assert.equal(r.reason,reason);assert.equal(r.execution_authorized,false);assert.equal(r.qualification_verified,false);assert.equal(Object.hasOwn(r,'stdout'),false);assert.equal(Object.hasOwn(r,'stderr'),false);}
test('complete stdout and stderr only after successful close',async()=>{const r=await runMock('ok');assert.equal(r.status,'LOCAL_MOCK_COMPLETED');assert.equal(r.stdout.toString(),'artifact');assert.equal(r.stderr.toString(),'note');assert.equal(r.execution_authorized,false);});
test('combined stream budget',async()=>denied(await runMock('mixed',{maxBytes:100}),'output-limit'));
test('large output rejected',async()=>denied(await runMock('overflow'),'output-limit'));
test('nonzero exit discards partial output',async()=>denied(await runMock('fail'),'exit'));
test('timeout kills direct fixture',async()=>denied(await runMock('hang',{timeoutMs:100}),'timeout'));
test('pre-cancelled fixture never starts',async()=>{const a=new AbortController();a.abort();denied(await runMock('ok',{signal:a.signal}),'cancelled');});
test('active cancellation rejects',async()=>{const a=new AbortController();const p=runMock('hang',{signal:a.signal});a.abort();denied(await p,'cancelled');});
test('unknown executable or invalid limits rejected',async()=>{denied(await runMock('/bin/sh'),'input');denied(await runMock('ok',{maxBytes:0}),'input');denied(await runMock('ok',{timeoutMs:10001}),'input');});
