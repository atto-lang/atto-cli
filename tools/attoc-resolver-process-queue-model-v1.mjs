// Bounded two-stream producer/consumer queue abstraction; no OS liveness proof.
function explore(mutation="none"){
 const init={queue:[],produced:[0,0],sentEof:[false,false],read:[0,0],eof:[false,false],exit:0,failed:false,delivered:false};
 const q=[{s:init,trace:[]}],seen=new Set([JSON.stringify(init)]);let edges=0;
 for(let i=0;i<q.length;i++){
  const {s,trace}=q[i];
  const bad=s.queue.length>2 || (s.delivered&&(s.failed||s.exit!==1||!s.eof.every(Boolean)||s.queue.length!==0||s.read[0]+s.read[1]>3||s.read.some((v,j)=>v!==s.produced[j])));
  if(bad)return {status:"COUNTEREXAMPLE",mutation,states:seen.size,edges,trace};
  if(s.failed||s.delivered)continue;
  const next=[];
  const set=(xs,j,v)=>xs.map((x,k)=>k===j?v:x);
  if(s.queue.length<2||mutation==="unbounded-queue"){
   for(let j=0;j<2;j++)if(!s.sentEof[j]){
    if(s.produced[j]<2)next.push([`write-${j}`,{...s,queue:[...s.queue,[j,"data"]],produced:set(s.produced,j,s.produced[j]+1)}]);
    next.push([`eof-${j}`,{...s,queue:[...s.queue,[j,"eof"]],sentEof:set(s.sentEof,j,true)}]);
   }
  }
  if(s.queue.length){
   const [[j,type],...queue]=s.queue;
   if(type==="eof")next.push([`drain-eof-${j}`,{...s,queue,eof:set(s.eof,j,true)}]);
   else {
    const read=set(s.read,j,s.read[j]+1);
    const over=read[0]+read[1]>3;
    next.push([`drain-data-${j}`,{...s,queue,read,failed:over&&mutation!=="ignore-budget"}]);
   }
  }
  if(s.exit===0)next.push(["exit-zero",{...s,exit:1}],["exit-error",{...s,exit:2}]);
  next.push(["cancel",{...s,failed:true}],["timeout",{...s,failed:true}]);
  if((s.exit===1||mutation==="ignore-exit")&&(s.eof.every(Boolean)||mutation==="early-delivery")&&(!s.failed))next.push(["deliver",{...s,delivered:true}]);
  for(const [a,n] of next){edges++;const key=JSON.stringify(n);if(!seen.has(key)){seen.add(key);q.push({s:n,trace:[...trace,a]});}}
 }
 return {status:"PASS_FINITE_MODEL_ONLY",mutation,states:seen.size,edges};
}
const baseline=explore(),mutants=['unbounded-queue','ignore-budget','ignore-exit','early-delivery'].map(explore);
if(baseline.status!=='PASS_FINITE_MODEL_ONLY'||mutants.some(x=>x.status!=='COUNTEREXAMPLE'))throw Error('model failed');
console.log(JSON.stringify({baseline,mutants}));
