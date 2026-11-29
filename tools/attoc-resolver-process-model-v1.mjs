// Abstract direct-child completion protocol, combined budget 2, finite event orders.
// Does not prove OS scheduling, kill success, process-tree isolation, or production implementation.
function explore(mut="none"){
 const initial={bytes:0,exit:0,out:false,err:false,failure:false,delivered:false};
 const q=[{s:initial,trace:[]}],seen=new Set([JSON.stringify(initial)]);let edges=0;
 for(let i=0;i<q.length;i++){
  const {s,trace}=q[i];
  if(s.delivered&&(s.failure||s.exit!==1||!s.out||!s.err||s.bytes>2))return {status:"COUNTEREXAMPLE",mut,states:seen.size,edges,trace};
  if(s.delivered)continue;
  const n=[];
  if(!s.failure&&s.bytes<3&&(!s.out||!s.err)){
   const bytes=s.bytes+1;n.push(["data",{...s,bytes,failure:bytes>2&&mut!=="ignore-budget"}]);
  }
  if(s.exit===0){n.push(["exit-zero",{...s,exit:1}],["exit-nonzero",{...s,exit:2}]);}
  if(!s.out)n.push(["stdout-eof",{...s,out:true}]);
  if(!s.err)n.push(["stderr-eof",{...s,err:true}]);
  if(!s.failure)n.push(["timeout",{...s,failure:true}],["cancel",{...s,failure:true}],["pipe-error",{...s,failure:true}]);
  if((!s.failure||mut==="ignore-failure")&&(s.exit===1||(mut==="ignore-exit"&&s.exit!==0))&&((s.out&&s.err)||mut==="early-output")&&(s.bytes<=2||mut==="ignore-budget"))n.push(["deliver",{...s,delivered:true}]);
  for(const [action,t] of n){edges++;const k=JSON.stringify(t);if(!seen.has(k)){seen.add(k);q.push({s:t,trace:[...trace,action]});}}
 }
 return {status:"PASS_FINITE_MODEL_ONLY",mut,states:seen.size,edges};
}
const baseline=explore(),mutants=['ignore-failure','ignore-exit','early-output','ignore-budget'].map(explore);
if(baseline.status!=='PASS_FINITE_MODEL_ONLY'||mutants.some(x=>x.status!=='COUNTEREXAMPLE'))throw Error('model failed');
console.log(JSON.stringify({baseline,mutants}));
