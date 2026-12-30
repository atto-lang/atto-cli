// Exhaustive finite host abstraction, NOT execution of Rust or a deployer.
function verifyTwoGraphPlanning(){
 const n=3, all=(1<<n)-1, pairs=[[0,1],[0,2],[1,2]], graphs=[];
 for(let present=0;present<=all;present++)for(let units=0;units<=all;units++){
   if(units&~present)continue;
   for(let mask=0;mask<8;mask++){
      const edges=pairs.filter((_,i)=>mask&(1<<i));
      if(edges.some(([c,d])=>!(present&(1<<c))||!(present&(1<<d))))continue;
      graphs.push({present,units,mask,edges});
   }
 }
 let cases=0;const caught={ignore_graph_change:0,forget_retirement:0,ignore_transitive:0};
 for(const old of graphs)for(const head of graphs)for(let changed=0;changed<=all;changed++){
   const graphChanged=old.present!==head.present||old.units!==head.units||old.mask!==head.mask;
   let closure=changed;for(;;){const before=closure;for(const [c,d] of head.edges)if(closure&(1<<d))closure|=1<<c;if(before===closure)break;}
   // A path for a missing new member is unknown and causes conservative selection.
   const unknown=Boolean(changed&~head.present);
   const selected=(graphChanged||unknown?head.units:closure&head.units);
   const retired=old.units&~head.units;
   const reaches=(v)=>Boolean(changed&(1<<v))||head.edges.some(([c,d])=>c===v&&reaches(d));
   let expected=0,expectedRetired=0;
   for(let i=0;i<n;i++){
      const b=1<<i;
      if((head.units&b)&&(graphChanged||unknown||reaches(i)))expected|=b;
      if((old.units&b)&&!(head.units&b))expectedRetired|=b;
   }
   if(selected!==expected||retired!==expectedRetired||(selected&retired))throw Error("plan invariant");
   if((unknown?head.units:closure&head.units)!==expected)caught.ignore_graph_change++;
   if(expectedRetired)caught.forget_retirement++;
   let direct=changed;for(const [c,d] of head.edges)if(changed&(1<<d))direct|=1<<c;
   if((graphChanged||unknown?head.units:direct&head.units)!==expected)caught.ignore_transitive++;
   cases++;
 }
 if(Object.values(caught).some(v=>v===0))throw Error("mutant survived");
 return {nodes:n,graphs:graphs.length,cases,violations:0,caught};
}
console.log(JSON.stringify(verifyTwoGraphPlanning(),null,2));
