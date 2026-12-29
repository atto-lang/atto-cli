// Finite abstract model: two compiler identities, one compilation, atomic actions.
// Not a proof of filesystem behavior, OS process launch, or production concurrency.
function explore(mutation="none") {
  const initial={installed:1,pin:0,staged:0,executed:0,verified:0,published:0,cancelled:false};
  const key=s=>JSON.stringify(s);
  const queue=[{s:initial,trace:[]}],seen=new Set([key(initial)]);
  let edges=0;
  for(let i=0;i<queue.length;i++){
    const {s,trace}=queue[i];
    const fail=msg=>({status:"COUNTEREXAMPLE",mutation,reason:msg,trace,states:seen.size,edges});
    if(s.staged && s.staged!==s.pin)return fail("staged bytes differ from selected digest");
    if(s.executed && s.executed!==s.pin)return fail("executed bytes differ from selected digest");
    if(s.verified && s.verified!==s.executed)return fail("verification not bound to executed bytes");
    if(s.published && (s.published!==s.pin || s.published!==s.verified || s.cancelled))return fail("published without matching verification or after cancellation");
    const next=[];
    if(!s.published&&!s.cancelled) {
      next.push(["install-v1",{...s,installed:1}],["install-v2",{...s,installed:2}],["uninstall",{...s,installed:0}]);
      if(!s.pin&&s.installed)next.push(["resolve",{...s,pin:s.installed}]);
      if(s.pin&&!s.staged&&s.installed&&(s.pin===s.installed||mutation==="stale-stage"))next.push(["stage",{...s,staged:s.installed}]);
      if(s.staged&&!s.executed)next.push(["execute",{...s,executed:s.staged}]);
      if(s.executed&&!s.verified)next.push(["verify-artifact",{...s,verified:s.executed}]);
      if(s.executed&&(s.verified===s.pin||mutation==="early-publish"))next.push(["publish",{...s,published:s.executed}]);
      next.push(["cancel",{...s,cancelled:true}]);
    }
    if(s.cancelled&&!s.published&&mutation==="cancel-publish"&&s.verified)next.push(["publish-after-cancel",{...s,published:s.verified}]);
    for(const [action,n] of next){
      edges++;
      const k=key(n);if(!seen.has(k)){seen.add(k);queue.push({s:n,trace:[...trace,action]});}
    }
  }
  return {status:"PASS_FINITE_MODEL_ONLY",mutation,states:seen.size,edges};
}
const baseline=explore();
const mutants=['stale-stage','early-publish','cancel-publish'].map(explore);
if(baseline.status!=='PASS_FINITE_MODEL_ONLY'||mutants.some(x=>x.status!=='COUNTEREXAMPLE'))throw Error('model verification failed');
console.log(JSON.stringify({baseline,mutants}));
