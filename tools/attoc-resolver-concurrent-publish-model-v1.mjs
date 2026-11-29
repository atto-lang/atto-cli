// Abstract two-publisher model: no overwrite, verified bytes, sync, cancellation.
// Atomic transitions and exclusive staging ownership are assumptions; no crash durability proof.
function explore(mutation="none"){
 const initial={p:[{stage:0,synced:false,cancelled:false,done:false},{stage:0,synced:false,cancelled:false,done:false}],dest:0,commits:0};
 const q=[{s:initial,trace:[]}],seen=new Set([JSON.stringify(initial)]);let edges=0;
 for(let i=0;i<q.length;i++){
  const {s,trace}=q[i];
  if(s.commits>1 || (s.dest!==0&&s.dest!==3&&(s.dest<1||s.dest>2||!s.p[s.dest-1].done||!s.p[s.dest-1].synced||s.p[s.dest-1].stage!==s.dest||s.p[s.dest-1].cancelled)))return {status:"COUNTEREXAMPLE",mutation,states:seen.size,edges,trace};
  const next=[];
  if(s.dest===0)next.push(["preexisting", {...s,dest:3}]);
  for(let j=0;j<2;j++){
   const p=s.p[j];if(p.done)continue;
   const update=(name,patch,extra={})=>{const ps=s.p.map((v,k)=>k===j?{...v,...patch}:v);next.push([`${name}-${j+1}`,{...s,...extra,p:ps}]);};
   if(!p.cancelled){
    if(p.stage===0){update("stage-good",{stage:j+1});update("stage-bad",{stage:4});}
    if(p.stage!==0&&!p.synced)update("sync",{synced:true});
    update("cancel",{cancelled:true});
   }
   if(p.stage!==0&&(p.synced||mutation==="unsynced")&&(p.stage===j+1||mutation==="wrong-bytes")&&(!p.cancelled||mutation==="cancelled")&&(s.dest===0||mutation==="overwrite")){
     update("publish",{done:true},{dest:p.stage,commits:s.commits+1});
     // The invariant also observes prior destination, so overwrite of existing
     // external bytes is a violation even when only one publisher commits.
     if(s.dest===3&&mutation==="overwrite")return {status:"COUNTEREXAMPLE",mutation,states:seen.size,edges:edges+1,trace:[...trace,`publish-${j+1}`]};
   }
   if(p.stage!==0)update("cleanup",{done:true});
  }
  for(const [action,n] of next){edges++;const k=JSON.stringify(n);if(!seen.has(k)){seen.add(k);q.push({s:n,trace:[...trace,action]});}}
 }
 return {status:"PASS_FINITE_MODEL_ONLY",mutation,states:seen.size,edges};
}
const base=explore(),mutants=['overwrite','unsynced','wrong-bytes','cancelled'].map(explore);
if(base.status!=='PASS_FINITE_MODEL_ONLY'||mutants.some(x=>x.status!=='COUNTEREXAMPLE'))throw Error('model failed');
console.log(JSON.stringify({base,mutants}));
