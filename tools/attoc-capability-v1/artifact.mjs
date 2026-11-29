import {createHash} from 'node:crypto';
import {verifyReceipt} from './receipt.mjs';
const MAX_BYTES=64*1024*1024;
const deny=reason=>({status:'DENIED',reason,execution_authorized:false,qualification_verified:false});
// Verify one bounded in-memory byte snapshot against the signed digest.
// Never interprets bytes as code, resolves dependencies, or grants execution.
export function verifyArtifact(input, artifactBytes) {
  try {
    if (!Buffer.isBuffer(artifactBytes) || artifactBytes.length===0 || artifactBytes.length>MAX_BYTES ||
        artifactBytes.buffer instanceof SharedArrayBuffer) return deny('artifact-input');
    const snapshot=Buffer.from(artifactBytes);
    const receipt=verifyReceipt(input);
    if(receipt.status!=='LOCAL_SIGNATURE_AND_PINS_MATCH')return receipt;
    const digest=createHash('sha256').update(snapshot).digest('hex');
    if(digest!==input.expected.receipt.artifact)return deny('artifact-digest');
    return {status:'LOCAL_SIGNATURE_PINS_AND_BYTES_MATCH',backend:receipt.backend,artifact_sha256:digest,artifact_size:snapshot.length,execution_authorized:false,qualification_verified:false};
  } catch {return deny('invalid-input');}
}
