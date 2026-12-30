// Finite model of the component verify contract. Not a proof of Rust/OS behavior.
// Run: node formal/component-verification-v1.mjs
function checkComponentVerification() {
  const names = ["gen", "build", "compiler", "run", "runtime"];
  const deps = {build:"compiler",run:"runtime"};
  const states = ["missing","valid","invalid"];
  const masks = Array.from({length:1<<names.length},(_,mask)=>mask);
  const caught = {ignoreDependency:0,acceptInvalid:0,installOnMiss:0,emptyMeansNone:0};
  let cases = 0, assertions = 0;
  function assert(ok,msg){assertions++;if(!ok)throw Error(msg);}
  function verify(catalog,cache,selection,mutant="") {
    const before = {...cache};
    const selected = selection.length ? selection : mutant==="emptyMeansNone" ? [] : names.filter(n=>catalog.includes(n));
    let ok = true;
    for(const n of selected) {
      if(!catalog.includes(n)){ok=false;break;}
      for(const x of [n,...(deps[n]&&mutant!=="ignoreDependency"?[deps[n]]:[])]) {
        if(cache[x]==="missing"&&mutant==="installOnMiss"){cache[x]="valid";}
        if(cache[x]!=="valid"&&!(mutant==="acceptInvalid"&&cache[x]==="invalid")){ok=false;break;}
      }
      if(!ok)break;
    }
    return {ok,unchanged:names.every(n=>cache[n]===before[n])};
  }
  for(const cm of masks) {
    const catalog=names.filter((_,i)=>cm&(1<<i));
    if(catalog.some(n=>deps[n]&&!catalog.includes(deps[n])))continue;
    for(let code=0;code<3**names.length;code++){
      let v=code;const cache={};for(const n of names){cache[n]=states[v%3];v=Math.floor(v/3);}
      for(const sm of masks){
        const selection=names.filter((_,i)=>sm&(1<<i));
        const requested=selection.length?selection:catalog;
        const need=new Set(requested);
        for(const n of requested)if(deps[n])need.add(deps[n]);
        const expected=[...need].every(n=>catalog.includes(n)&&cache[n]==="valid");
        const normal=verify(catalog,{...cache},selection);
        assert(normal.ok===expected,"incorrect verification verdict");
        assert(normal.unchanged,"verification changed cache");
        for(const mutant of Object.keys(caught)){
          const result=verify(catalog,{...cache},selection,mutant);
          if(result.ok!==expected||!result.unchanged)caught[mutant]++;
        }
        cases++;
      }
    }
  }
  for(const [name,n] of Object.entries(caught))assert(n>0,`surviving mutant: ${name}`);
  return {cases,assertions,caught,scope:"finite host abstraction; no Rust, OS or guest proof"};
}
console.log(JSON.stringify(checkComponentVerification(),null,2));
