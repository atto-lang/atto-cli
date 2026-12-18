// Bounded transition oracle for BytePublication.tla (baseline only).
function explore(mutation="none"){
 const init={phase:"pending",bytes:0,expected:1,staged:0,synced:false,dest:0,external:false};
 const q=[{s:init,t:[]}],seen=new Set([JSON.stringify(init)]);let edges=0;
 for(let i=0;i<q.length;i++){
  const {s,t}=q[i];
  if((s.external&&s.dest!==3)||(s.phase==="published"&&(s.dest!==s.expected||s.staged!==s.expected||!s.synced))||(s.phase==="cancelled"&&!s.external&&s.dest!==0))return {status:"COUNTEREXAMPLE",mutation,states:seen.size,edges,trace:t};
  const next=[];
  if(s.dest===0&&s.phase==="pending")next.push(["external",{...s,dest:3,external:true}]);
  if(s.phase==="pending"){
   if(!s.staged)for(const b of [1,2])next.push(["supply-"+b,{...s,bytes:b}]);
   if(s.bytes&&!s.staged&&(s.bytes===s.expected||mutation==="ignore-match"))next.push(["stage",{...s,staged:s.bytes}]);
   if(s.staged&&!s.synced)next.push(["sync",{...s,synced:true}]);
   next.push(["cancel",{...s,phase:"cancelled"}]);
  }
  if((s.phase==="pending"||(s.phase==="cancelled"&&mutation==="cancel-publish"))&&s.staged&&(s.synced||mutation==="ignore-sync")&&(s.dest===0||mutation==="overwrite"))next.push(["publish",{...s,phase:s.phase==="cancelled"?"cancelled":"published",dest:s.staged}]);
  for(const [a,n] of next){edges++;const k=JSON.stringify(n);if(!seen.has(k)){seen.add(k);q.push({s:n,t:[...t,a]});}}
 }
 return {status:"PASS_FINITE_MODEL_ONLY",mutation,states:seen.size,edges};
}
const base=explore(),mutants=['ignore-match','ignore-sync','overwrite','cancel-publish'].map(explore);
if(base.status!=='PASS_FINITE_MODEL_ONLY'||mutants.some(m=>m.status!=='COUNTEREXAMPLE'))throw Error('negative control failure');
console.log(JSON.stringify({base,mutants}));
