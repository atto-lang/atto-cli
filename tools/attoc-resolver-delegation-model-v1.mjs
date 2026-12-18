// Finite chain oracle: three backend labels, four artifact identities, max three hops.
function checkChain(chain,driver,limit,mutation="none"){
 if(chain.length===0 || (chain.length>limit&&mutation!=="unbounded"))return false;
 const ids=new Set(),backends=new Set();
 for(const [backend,id] of chain){
   if((id===driver&&mutation!=="driver")||(ids.has(id)&&mutation!=="alias")||(backends.has(backend)&&mutation!=="backend"))return false;
   ids.add(id);backends.add(backend);
 }
 return true;
}
function verifyChain(){
 const pairs=[];for(let b=0;b<3;b++)for(let id=0;id<4;id++)pairs.push([b,id]);
 let count=0,accepted=0;const found={driver:null,alias:null,backend:null,unbounded:null};
 function walk(chain){
   const oracle=chain.length>0&&chain.length<=3&&chain.every(([b,id],i)=>id!==3&&chain.slice(0,i).every(([pb,pi])=>pb!==b&&pi!==id));
   if(checkChain(chain,3,3)!==oracle)throw Error("chain mismatch");
   count++;if(oracle)accepted++;
   for(const k of Object.keys(found))if(!oracle&&checkChain(chain,3,3,k)&&found[k]===null)found[k]=chain;
   if(chain.length<4)for(const hop of pairs)walk([...chain,hop]);
 }
 walk([]);
 // With 3 backend names, a 4-hop chain necessarily repeats a backend. Use a
 // larger distinct witness to exercise the depth guard independently.
 const longer=[[0,0],[1,1],[2,2],[4,4]];
 if(checkChain(longer,3,3,"unbounded")&&!checkChain(longer,3,3))found.unbounded=longer;
 if(Object.values(found).some(v=>v===null))throw Error("missing negative control");
 return {status:"PASS_BOUNDED_MODEL_ONLY",count,accepted,mutations:found};
}
console.log(JSON.stringify(verifyChain()));
