import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createHash,generateKeyPairSync,sign} from 'node:crypto';
import {TYPE,pae,verifyReceipt} from './receipt.mjs';
const hash = v => createHash('sha256').update(v).digest('hex');
const {publicKey,privateKey} = generateKeyPairSync('ed25519');
const publicPem=publicKey.export({type:'spki',format:'pem'});
const keyid=hash(publicKey.export({type:'spki',format:'der'}));
const receipt={backend:'rust',repository:'atto-lang/atto-source.rs',head:'a'.repeat(40),tree:'b'.repeat(40),artifact:'c'.repeat(64),target:'linux',arch:'amd64',abi:'gnu',emit:'exe',profile:'strict-aot',scope:'host',gc:'none',policy_epoch:2,suite:'d'.repeat(64),run_id:1,attempt:1,job_id:2,runner_id:3,steps:2,fixture:'e'.repeat(64),output:'f'.repeat(64),expires:100};
function fixture(r=receipt, raw=Buffer.from(JSON.stringify(r))) {
  const envelope=Buffer.from(JSON.stringify({payloadType:TYPE,payload:raw.toString('base64'),signatures:[{keyid,sig:sign(null,pae(raw),privateKey).toString('base64')}]}));
  return {envelope,publicPem,expected:{receipt:r,keyid,envelope:hash(envelope)},now:99,epoch:2};
}
function denied(x) { const r=verifyReceipt(x); assert.equal(r.status,'DENIED'); assert.equal(r.execution_authorized,false); assert.equal(r.qualification_verified,false); }
test('valid local signature never authorizes',()=>{const r=verifyReceipt(fixture());assert.equal(r.status,'LOCAL_SIGNATURE_AND_PINS_MATCH');assert.equal(r.execution_authorized,false);assert.equal(r.qualification_verified,false);});
for(const [backend,suffix] of Object.entries({java:'java',llvm:'llvm',forge:'forge',rust:'rs',cranelift:'cranelift',js:'js',wasm:'wasm',net:'net',hdl:'hdl',realtime:'realtime',atto:'atto'})) test('canonical backend '+backend,()=>assert.equal(verifyReceipt(fixture({...receipt,backend,repository:'atto-lang/atto-source.'+suffix})).status,'LOCAL_SIGNATURE_AND_PINS_MATCH'));
for(const [field,value] of Object.entries({backend:'llvm',repository:'atto-lang/atto-source.rust',head:'0'.repeat(40),tree:'0'.repeat(40),artifact:'0'.repeat(64),target:'browser',arch:'arm64',abi:'musl',emit:'wasm',profile:'dev',scope:'guest',gc:'allowed',policy_epoch:3,suite:'0'.repeat(64),run_id:9,attempt:2,job_id:9,runner_id:9,steps:3,fixture:'0'.repeat(64),output:'0'.repeat(64),expires:101})) test('pin mismatch '+field,()=>{const f=fixture();f.expected.receipt={...receipt,[field]:value};denied(f);});
for(const [name,mutate] of Object.entries({expired:f=>f.now=100,revoked:f=>f.epoch=3,zeroRunner:f=>Object.assign(f,fixture({...receipt,runner_id:0})),zeroSteps:f=>Object.assign(f,fixture({...receipt,steps:0})),wrongRepo:f=>Object.assign(f,fixture({...receipt,repository:'atto-lang/atto-source.rust'})),unknownField:f=>Object.assign(f,fixture({...receipt,extra:true})),badKey:f=>f.publicPem=generateKeyPairSync('ed25519').publicKey.export({type:'spki',format:'pem'}),duplicate:f=>Object.assign(f,fixture(receipt,Buffer.from(JSON.stringify(receipt).replace('"backend":"rust"','"backend":"rust","backend":"rust"')))),badSignature:f=>{const e=JSON.parse(f.envelope);e.signatures[0].sig=Buffer.alloc(64).toString('base64');f.envelope=Buffer.from(JSON.stringify(e));f.expected.envelope=hash(f.envelope);},badEnvelope:f=>f.envelope=Buffer.from('{}'),hardRtGc:f=>Object.assign(f,fixture({...receipt,profile:'hard-rt',gc:'allowed'}))})) test(name,()=>{const f=fixture();mutate(f);denied(f);});
for(const [name,change] of Object.entries({newlineDigest:{artifact:'a'.repeat(63)+'\n'},newlineTarget:{target:'linux\n'},arrayBackend:{backend:['rust']}})) test(name,()=>denied(fixture({...receipt,...change})));
