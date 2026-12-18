import {spawn} from 'node:child_process';
// Fixed synthetic fixture only. No user executable, shell, compiler, or arbitrary code.
const fixture = "const mode=process.argv[1];if(mode==='ok'){process.stdout.write('artifact');process.stderr.write('note')}else if(mode==='overflow'){process.stdout.write('x'.repeat(8192));process.stderr.write('y'.repeat(8192))}else if(mode==='mixed'){process.stdout.write('x'.repeat(80));process.stderr.write('y'.repeat(80))}else if(mode==='fail'){process.stdout.write('partial');process.exitCode=7}else if(mode==='hang'){setInterval(()=>{},1000)}";
const denied=reason=>({status:'DENIED',reason,execution_authorized:false,qualification_verified:false});
export function runMock(mode,{timeoutMs=2000,maxBytes=1024,signal}={}){
 if(!['ok','overflow','mixed','fail','hang'].includes(mode)||!Number.isSafeInteger(timeoutMs)||timeoutMs<1||timeoutMs>10000||!Number.isSafeInteger(maxBytes)||maxBytes<1||maxBytes>65536||(signal!==undefined&&!(signal instanceof AbortSignal)))return Promise.resolve(denied('input'));
 if(signal?.aborted)return Promise.resolve(denied('cancelled'));
 return new Promise(resolve=>{
  let child;
  try{child=spawn(process.execPath,['--input-type=module','-e',fixture,mode],{shell:false,env:{},stdio:['ignore','pipe','pipe'],windowsHide:true});}catch{return resolve(denied('spawn'));}
  let reason=null,total=0,finished=false;
  const out=[],err=[];
  const reject=why=>{if(reason!==null)return;reason=why;out.length=0;err.length=0;child.kill('SIGKILL');};
  const onAbort=()=>reject('cancelled');
  const timer=setTimeout(()=>reject('timeout'),timeoutMs);
  signal?.addEventListener('abort',onAbort,{once:true});
  if(signal?.aborted)onAbort();
  function collect(bucket,chunk){
   if(reason!==null)return;
   if(chunk.length>maxBytes-total){reject('output-limit');return;}
   total+=chunk.length;bucket.push(Buffer.from(chunk));
  }
  child.stdout.on('data',chunk=>collect(out,chunk));
  child.stderr.on('data',chunk=>collect(err,chunk));
  child.stdout.on('error',()=>reject('pipe'));
  child.stderr.on('error',()=>reject('pipe'));
  child.on('error',()=>reject('spawn'));
  child.once('close',(code,termSignal)=>{
   if(finished)return;finished=true;clearTimeout(timer);signal?.removeEventListener('abort',onAbort);
   if(reason!==null)return resolve(denied(reason));
   if(code!==0||termSignal!==null)return resolve(denied('exit'));
   resolve({status:'LOCAL_MOCK_COMPLETED',stdout:Buffer.concat(out),stderr:Buffer.concat(err),execution_authorized:false,qualification_verified:false});
  });
 });
}
