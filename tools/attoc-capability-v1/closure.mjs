import {createHash} from 'node:crypto';
const MAX_FILES=64, MAX_BYTES=64*1024*1024;
const sha=b=>createHash('sha256').update(b).digest('hex');
const hex=s=>typeof s==='string'&&s.length===64&&!/[^0-9a-f]/.test(s);
const own=(o,k)=>Object.hasOwn(o,k);
const exact=(o,keys)=>o!==null&&typeof o==='object'&&!Array.isArray(o)&&Object.keys(o).length===keys.length&&keys.every(k=>own(o,k));
// Deliberately portable, conservative names. No absolute paths, aliases, devices,
// alternate data streams, trailing dots or case-folded collisions.
function pathOK(s){
 if(typeof s!=='string'||s.length<1||s.length>200||/[^a-z0-9._/-]/.test(s))return false;
 return s.split('/').every(p=>p.length>0&&p.length<=64&&/^[a-z0-9]/.test(p)&&!p.endsWith('.')&&!/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/.test(p));
}
const deny=reason=>({status:'DENIED',reason,execution_authorized:false,qualification_verified:false});
// In-memory closure verification ONLY. The expected root must come from an
// independently authenticated authority; this routine does not discover dependencies.
export function verifyClosure(manifest,files,expectedRoot){
 try{
  if(!hex(expectedRoot)||!exact(manifest,['schema','entries'])||manifest.schema!==1||!Array.isArray(manifest.entries)||manifest.entries.length<1||manifest.entries.length>MAX_FILES||!Array.isArray(files)||files.length!==manifest.entries.length)return deny('shape');
  const entries=[];let total=0,prev='',compiler=0,loader=0;
  for(const e of manifest.entries){
   if(!exact(e,['path','role','sha256','size'])||!pathOK(e.path)||!['compiler','loader','dependency'].includes(e.role)||!hex(e.sha256)||!Number.isSafeInteger(e.size)||e.size<1||e.size>MAX_BYTES||e.path<=prev)return deny('entry');
   // Prefix conflicts: a file cannot also be a directory (e.g. lib and lib/a).
   if(entries.some(x=>e.path.startsWith(x.path+'/')))return deny('path-prefix');
   prev=e.path;total+=e.size;if(total>MAX_BYTES)return deny('budget');
   if(e.role==='compiler')compiler++;if(e.role==='loader')loader++;
   entries.push({path:e.path,role:e.role,sha256:e.sha256,size:e.size});
  }
  if(compiler!==1||loader!==1)return deny('roles');
  const root=sha(Buffer.from(JSON.stringify({schema:1,entries})));
  if(root!==expectedRoot)return deny('root');
  const seen=new Set();
  for(const f of files){
   if(!exact(f,['path','bytes'])||!pathOK(f.path)||seen.has(f.path)||!Buffer.isBuffer(f.bytes)||f.bytes.buffer instanceof SharedArrayBuffer)return deny('file');
   const e=entries.find(x=>x.path===f.path);if(!e||f.bytes.length!==e.size)return deny('file');
   const copy=Buffer.from(f.bytes);if(sha(copy)!==e.sha256)return deny('bytes');
   seen.add(f.path);
  }
  return {status:'LOCAL_CLOSURE_BYTES_MATCH',root_sha256:root,file_count:entries.length,byte_count:total,execution_authorized:false,qualification_verified:false};
 }catch{return deny('invalid-input');}
}
