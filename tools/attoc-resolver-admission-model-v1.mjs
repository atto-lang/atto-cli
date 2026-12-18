// Abstract admission model; two identities, targets, profiles, and epochs; one compilation.
// Trusted receipt issuance is an assumption, not a cryptographic or OS implementation proof.
function exploreAdmission(mutation="none"){
 const init={claim:0,receipt:0,receiptTarget:0,receiptPolicy:0,epoch:1,receiptEpoch:0,selected:0,target:1,policy:1,staged:0,admitted:false,executed:false};
 const queue=[{s:init,trace:[]}],seen=new Set([JSON.stringify(init)]);let edges=0;
 for(let i=0;i<queue.length;i++){
  const {s,trace}=queue[i];
  // Receipt is an independent authority, not a self-asserted manifest field.
  const binding=s.receipt===s.selected&&s.receiptTarget===s.target&&s.receiptPolicy===s.policy&&s.receiptEpoch===s.epoch;
  if(s.executed&&(!s.admitted||!binding||s.staged!==s.selected||!s.selected))
   return {status:"COUNTEREXAMPLE",mutation,states:seen.size,edges,trace,reason:"execution without current bound receipt and exact staged identity"};
  if(s.executed)continue;
  const next=[];
  if(!s.admitted){
    for(const id of [1,2])next.push(["untrusted-claim-"+id,{...s,claim:id}]);
    if(!s.selected&&s.claim)next.push(["preview-select",{...s,selected:s.claim}]);
    // Trusted signer may authorize either identity/target/policy for this epoch.
    for(const id of [1,2])for(const target of [1,2])for(const policy of [1,2])
      next.push([`trusted-receipt-${id}-${target}-${policy}`,{...s,receipt:id,receiptTarget:target,receiptPolicy:policy,receiptEpoch:s.epoch}]);
    if(!s.selected)for(const target of [1,2])for(const policy of [1,2])
      next.push([`request-${target}-${policy}`,{...s,target,policy}]);
    if(s.selected&&!s.staged)for(const id of [1,2])
      if(id===s.selected||mutation==="substitute-binary")next.push(["stage-"+id,{...s,staged:id}]);
    const current=s.receiptEpoch===s.epoch||mutation==="ignore-revocation";
    const identity=s.receipt===s.selected||mutation==="trust-claim";
    const targetMatch=s.receiptTarget===s.target||mutation==="ignore-target";
    const policyMatch=s.receiptPolicy===s.policy||mutation==="ignore-policy";
    const receiptOK=mutation==="trust-claim"?s.claim===s.selected:current&&identity&&targetMatch&&policyMatch;
    if(s.selected&&s.staged&&(s.staged===s.selected||mutation==="substitute-binary")&&receiptOK)
      next.push(["admit",{...s,admitted:true}]);
  }
  // Revocation invalidates admission. Bound epoch count models one revocation.
  if(s.epoch===1)next.push(["revoke",{...s,epoch:2,admitted:mutation==="stale-admission"?s.admitted:false}]);
  if(s.admitted)next.push(["execute",{...s,executed:true}]);
  for(const [action,n] of next){edges++;const k=JSON.stringify(n);if(!seen.has(k)){seen.add(k);queue.push({s:n,trace:[...trace,action]});}}
 }
 return {status:"PASS_FINITE_MODEL_ONLY",mutation,states:seen.size,edges};
}
const base=exploreAdmission(), mutations=['trust-claim','ignore-revocation','ignore-target','ignore-policy','substitute-binary','stale-admission'].map(exploreAdmission);
if(base.status!=='PASS_FINITE_MODEL_ONLY'||mutations.some(x=>x.status!=='COUNTEREXAMPLE'))throw Error('unexpected model result');
console.log(JSON.stringify({base,mutations}));
