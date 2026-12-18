import {createHash, createPublicKey, verify} from 'node:crypto';
export const TYPE = 'application/vnd.atto.compiler-capability.v1+json';
const LIMIT = 128 * 1024;
const REPOS = Object.freeze({java:'java',llvm:'llvm',forge:'forge',rust:'rs',cranelift:'cranelift',js:'js',wasm:'wasm',net:'net',hdl:'hdl',realtime:'realtime',atto:'atto'});
const fields = ['backend','repository','head','tree','artifact','target','arch','abi','emit','profile','scope','gc','policy_epoch','suite','run_id','attempt','job_id','runner_id','steps','fixture','output','expires'];
const keys = (v, k) => v !== null && typeof v === 'object' && !Array.isArray(v) && Object.keys(v).length === k.length && k.every(x => Object.hasOwn(v,x));
const hex = (v,n) => typeof v === 'string' && v.length === n && !/[^0-9a-f]/.test(v);
const token = v => typeof v === 'string' && v.length <= 128 && /^[a-z0-9]/.test(v) && !/[^a-z0-9._-]/.test(v);
const positive = v => Number.isSafeInteger(v) && v > 0;
const hash = v => createHash('sha256').update(v).digest('hex');
const deny = reason => ({status:'DENIED',reason,execution_authorized:false,qualification_verified:false});
function canonical(bytes) {
  if (!Buffer.isBuffer(bytes) || bytes.length === 0 || bytes.length > LIMIT) throw Error('input');
  const value = JSON.parse(new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(bytes));
  if (!Buffer.from(JSON.stringify(value)).equals(bytes)) throw Error('canonical');
  return value;
}
function base64(v) {
  if (typeof v !== 'string' || v.length > LIMIT || !/^[A-Za-z0-9+/]+={0,2}$/.test(v)) throw Error('base64');
  const b = Buffer.from(v,'base64');
  if (b.toString('base64') !== v) throw Error('base64');
  return b;
}
export function pae(payload) {
  return Buffer.concat([Buffer.from(`DSSEv1 ${Buffer.byteLength(TYPE)} ${TYPE} ${payload.length} `),payload]);
}
function valid(r) {
  return keys(r,fields) && typeof r.backend === 'string' && Object.hasOwn(REPOS,r.backend) && r.repository === `atto-lang/atto-source.${REPOS[r.backend]}` &&
    hex(r.head,40) && hex(r.tree,40) && [r.artifact,r.suite,r.fixture,r.output].every(v=>hex(v,64)) &&
    [r.target,r.arch,r.abi,r.emit].every(token) && ['dev','release','strict-aot','hard-rt'].includes(r.profile) &&
    ['guest','host'].includes(r.scope) && ['allowed','none'].includes(r.gc) && (r.profile !== 'hard-rt' || r.gc === 'none') &&
    [r.policy_epoch,r.run_id,r.attempt,r.job_id,r.runner_id,r.steps,r.expires].every(positive);
}
// The caller must independently authenticate pins, clock and signer authority. This
// reference verifier NEVER authorizes execution or verifies live CI or capability truth.
export function verifyReceipt({envelope, publicPem, expected, now, epoch} = {}) {
  try {
    if (!valid(expected?.receipt) || !hex(expected?.keyid,64) || !hex(expected?.envelope,64) || !positive(now) || !positive(epoch)) return deny('invalid-pins');
    if (!Buffer.isBuffer(envelope) || envelope.length > LIMIT || hash(envelope) !== expected.envelope) return deny('envelope-pin');
    if (typeof publicPem !== 'string' || publicPem.length > 4096 || !/^-----BEGIN PUBLIC KEY-----\n(?:[A-Za-z0-9+/]{1,64}={0,2}\n)+-----END PUBLIC KEY-----\n?$/.test(publicPem)) return deny('public-key');
    const key = createPublicKey(publicPem);
    if (key.asymmetricKeyType !== 'ed25519' || hash(key.export({type:'spki',format:'der'})) !== expected.keyid) return deny('public-key');
    const env = canonical(envelope);
    if (!keys(env,['payloadType','payload','signatures']) || env.payloadType !== TYPE || !Array.isArray(env.signatures) || env.signatures.length !== 1 || !keys(env.signatures[0],['keyid','sig']) || env.signatures[0].keyid !== expected.keyid) return deny('envelope');
    const payload = base64(env.payload), sig = base64(env.signatures[0].sig);
    if (sig.length !== 64 || !verify(null,pae(payload),key,sig)) return deny('signature');
    const receipt = canonical(payload);
    if (!valid(receipt) || fields.some(k=>receipt[k] !== expected.receipt[k])) return deny('receipt-binding');
    if (receipt.policy_epoch !== epoch || now >= receipt.expires) return deny('stale-receipt');
    return {status:'LOCAL_SIGNATURE_AND_PINS_MATCH',execution_authorized:false,qualification_verified:false,backend:receipt.backend,artifact_sha256:receipt.artifact};
  } catch { return deny('invalid-input'); }
}
