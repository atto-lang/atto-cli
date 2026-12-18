// Abstract compiler, loader, and dependency-closure identity model. Not an OS execution proof.
function explore(mutation="none"){
 const expected={compiler:1,loader:1,closure:1,epoch:1};
 const init={compiler:0,loader:0,closure:0,epoch:1,admitted:false,launched:false};
 const q=[{s:init,trace:[]}],seen=new Set([JSON.stringify(init)]);let edges=0;
 for(let i=0;i<q.length;i++){
  const {s,trace}=q[i];
  const valid=s.compiler===expected.compiler&&s.loader===expected.loader&&s.closure===expected.closure&&s.epoch===expected.epoch;
  if(s.launched&&(!s.admitted||!valid))return {status:"COUNTEREXAMPLE",mutation,states:seen.size,edges,trace};
  if(s.launched)continue;
  const next=[];
  // All untrusted changes invalidate admission unless a particular mutation weakens it.
  for(const k of ["compiler","loader","closure"])for(const v of [1,2]){
   if(v!==s[k])next.push([`stage-${k}-${v}`,{...s,[k]:v,admitted:mutation==="stale-stage"?s.admitted:false}]);
  }
  if(s.epoch===1)next.push(["revoke",{...s,epoch:2,admitted:mutation==="stale-epoch"?s.admitted:false}]);
  const checked=s.compiler===1&&(s.loader===1||mutation==="ignore-loader")&&(s.closure===1||mutation==="ignore-closure")&&s.epoch===1;
  if(checked)next.push(["admit",{...s,admitted:true}]);
  if(s.admitted)next.push(["launch",{...s,launched:true}]);
  for(const [action,n] of next){edges++;const k=JSON.stringify(n);if(!seen.has(k)){seen.add(k);q.push({s:n,trace:[...trace,action]});}}
 }
 return {status:"PASS_FINITE_MODEL_ONLY",mutation,states:seen.size,edges};
}
const baseline=explore(),mutants=['ignore-loader','ignore-closure','stale-stage','stale-epoch'].map(explore);
if(baseline.status!=='PASS_FINITE_MODEL_ONLY'||mutants.some(x=>x.status!=='COUNTEREXAMPLE'))throw Error('model failed');
console.log(JSON.stringify({baseline,mutants}));
