import {createHash,randomBytes} from 'node:crypto';
import {open,link,unlink,lstat,realpath} from 'node:fs/promises';
import {join,isAbsolute} from 'node:path';
const LIMIT=64*1024*1024;
const deny=reason=>({status:'DENIED',reason,execution_authorized:false,qualification_verified:false});
// Reference only: caller must own and exclusively control the directory and
// its ancestors. This is not a sandbox, nor a crash-durable filesystem API.
// Publish an already supplied byte snapshot (never compiler execution).
export async function publishSnapshot(directory,name,bytes,expectedDigest){
 let temp=null,handle=null,created=false;
 try{
  if(typeof directory!=='string'||!isAbsolute(directory)||typeof name!=='string'||name.length>80||! /^[a-z0-9]/.test(name)||/[^a-z0-9._-]/.test(name)||name.endsWith('.')||/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/.test(name)||!Buffer.isBuffer(bytes)||bytes.buffer instanceof SharedArrayBuffer||bytes.length<1||bytes.length>LIMIT||typeof expectedDigest!=='string'||expectedDigest.length!==64||/[^0-9a-f]/.test(expectedDigest))return deny('input');
  const snapshot=Buffer.from(bytes);
  if(createHash('sha256').update(snapshot).digest('hex')!==expectedDigest)return deny('digest');
  const st=await lstat(directory);
  if(!st.isDirectory()||st.isSymbolicLink()||await realpath(directory)!==directory)return deny('directory');
  temp=join(directory,'.attoc-stage-'+randomBytes(16).toString('hex'));
  handle=await open(temp,'wx',0o600);created=true;
  await handle.writeFile(snapshot);await handle.sync();await handle.close();handle=null;
  // Hard link is the no-replace publication linearization point; EEXIST is
  // rejection. Never delete or overwrite a public destination, even on error.
  await link(temp,join(directory,name));
  return {status:'LOCAL_SNAPSHOT_PUBLISHED',artifact_sha256:expectedDigest,execution_authorized:false,qualification_verified:false};
 }catch(e){return deny(e?.code==='EEXIST'?'destination-exists':'publication-failed');}
 finally{
  if(handle)await handle.close().catch(()=>{});
  if(created)await unlink(temp).catch(()=>{});
 }
}
