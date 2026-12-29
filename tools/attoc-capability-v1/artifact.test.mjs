import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createHash,generateKeyPairSync,sign} from 'node:crypto';
import {TYPE,pae} from './receipt.mjs';
import {verifyArtifact} from './artifact.mjs';
const hash=b=>createHash('sha256').update(b).digest('hex');
const {publicKey,privateKey}=generateKeyPairSync('ed25519');
const publicPem=publicKey.export({type:'spki',format:'pem'});
const keyid=hash(publicKey.export({type:'spki',format:'der'}));
const bytes=Buffer.from('synthetic compiler bytes, never executed');
function fixture(){
 const receipt={backend:'rust',repository:'atto-lang/atto-source.rs',head:'a'.repeat(40),tree:'b'.repeat(40),artifact:hash(bytes),target:'linux',arch:'amd64',abi:'gnu',emit:'exe',profile:'strict-aot',scope:'host',gc:'none',policy_epoch:2,suite:'d'.repeat(64),run_id:1,attempt:1,job_id:2,runner_id:3,steps:2,fixture:'e'.repeat(64),output:'f'.repeat(64),expires:100};
 const payload=Buffer.from(JSON.stringify(receipt));
 const envelope=Buffer.from(JSON.stringify({payloadType:TYPE,payload:payload.toString('base64'),signatures:[{keyid,sig:sign(null,pae(payload),privateKey).toString('base64')}]}));
 return {envelope,publicPem,expected:{receipt,keyid,envelope:hash(envelope)},now:99,epoch:2};
}
function deny(f,b){const r=verifyArtifact(f,b);assert.equal(r.status,'DENIED');assert.equal(r.execution_authorized,false);assert.equal(r.qualification_verified,false);}
test('exact bytes match but no permission',()=>{const r=verifyArtifact(fixture(),bytes);assert.equal(r.status,'LOCAL_SIGNATURE_PINS_AND_BYTES_MATCH');assert.equal(r.artifact_sha256,hash(bytes));assert.equal(r.artifact_size,bytes.length);assert.equal(r.execution_authorized,false);assert.equal(r.qualification_verified,false);});
test('every single-byte mutation rejected',()=>{for(let i=0;i<bytes.length;i++){const b=Buffer.from(bytes);b[i]^=1;deny(fixture(),b);}});
test('truncated and appended bytes rejected',()=>{deny(fixture(),bytes.subarray(0,-1));deny(fixture(),Buffer.concat([bytes,Buffer.from([0])]));});
test('wrong type and empty rejected',()=>{for(const b of [null,{},'bytes',new Uint8Array(bytes),Buffer.alloc(0)])deny(fixture(),b);});
test('oversize rejected',()=>deny(fixture(),Buffer.alloc(64*1024*1024+1)));
test('shared memory rejected',()=>{const b=Buffer.from(new SharedArrayBuffer(bytes.length));bytes.copy(b);deny(fixture(),b);});
test('revoked and expired receipt rejected despite matching bytes',()=>{deny({...fixture(),epoch:3},bytes);deny({...fixture(),now:100},bytes);});
test('substituted expected digest rejected even with matching bytes',()=>{const f=fixture();f.expected.receipt.artifact=hash(Buffer.from('other'));deny(f,Buffer.from('other'));});
test('digest is read from verified payload, not mutable caller expectations',()=>{const f=fixture();const original=f.expected.receipt.artifact;let reads=0;Object.defineProperty(f.expected.receipt,'artifact',{enumerable:true,get(){return ++reads<=2?original:hash(Buffer.from('other'));}});deny(f,Buffer.from('other'));});
