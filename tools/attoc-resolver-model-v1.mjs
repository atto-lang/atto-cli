// Bounded reference model, not the production attoc resolver or a capability receipt.
// Run: node tools/attoc-resolver-model-v1.mjs
import {pathToFileURL} from 'node:url';
export function resolve(request, entries) {
  const isToken = x => typeof x === "string" && /^[a-z0-9]/.test(x) && !/[^a-z0-9._-]/.test(x);
  const isDigest = x => typeof x === "string" && x.length === 64 && !/[^0-9a-f]/.test(x);
  const fail = reason => ({status:"rejected",reason});
  if (!request || !isToken(request.target) || !isToken(request.arch) || !isToken(request.abi) || !isToken(request.emit) ||
      !["dev","release","strict-aot","hard-rt"].includes(request.profile) ||
      !["allowed","none"].includes(request.gc) || !["guest","host"].includes(request.scope) ||
      (request.backend !== null && !isToken(request.backend)) ||
      (request.pin !== null && (!request.backend || !isDigest(request.pin)))) return fail("invalid-request");
  if (!Array.isArray(entries)) return fail("invalid-registry");
  const identities = new Set(), ranks = new Set();
  for (const e of entries) {
    if (!e || ![e.backend,e.target,e.arch,e.abi,e.emit].every(isToken) || !isDigest(e.digest) ||
        !Number.isSafeInteger(e.rank) || e.rank < 0 || e.rank > 0xffffffff ||
        ![e.installed,e.verified,e.release,e.guestAot,e.hostAot,e.guestZeroGc,e.hostZeroGc,e.hardRt].every(x=>typeof x==="boolean") ||
        (e.hostAot&&!e.guestAot) || (e.hostZeroGc&&!e.guestZeroGc)) return fail("invalid-registry");
  }
  for (const e of entries) {
    const identity = JSON.stringify([e.backend,e.target,e.arch,e.abi,e.emit,e.digest]);
    if (identities.has(identity) || ranks.has(e.rank)) return fail("ambiguous-registry");
    identities.add(identity); ranks.add(e.rank);
  }
  const requiresAot = ["strict-aot","hard-rt"].includes(request.profile);
  const requiresNoGc = request.gc==="none" || request.profile==="hard-rt";
  const eligible = entries.filter(e =>
    e.target===request.target && e.arch===request.arch && e.abi===request.abi && e.emit===request.emit &&
    (request.backend===null || e.backend===request.backend) && (request.pin===null || e.digest===request.pin) &&
    e.installed && e.verified && (request.profile==="dev" || e.release) &&
    (!requiresAot || (request.scope==="host" ? e.hostAot : e.guestAot)) &&
    (!requiresNoGc || (request.scope==="host" ? e.hostZeroGc : e.guestZeroGc)) &&
    (request.profile!=="hard-rt" || e.hardRt)
  ).sort((a,b)=>a.rank-b.rank);
  return eligible.length ? {status:"selected",backend:eligible[0].backend,digest:eligible[0].digest,rank:eligible[0].rank} : fail("no-qualified-backend");
}

function verify() {
  let assertions=0, states=0;
  const assert=(b,msg)=>{assertions++;if(!b)throw Error(msg)};
  const digest = c => c.repeat(64);
  const base={target:"linux",arch:"amd64",abi:"gnu",emit:"exe",installed:true,verified:true,release:true,guestAot:true,hostAot:true,guestZeroGc:true,hostZeroGc:true,hardRt:true};
  const req={target:"linux",arch:"amd64",abi:"gnu",emit:"exe",profile:"strict-aot",gc:"none",scope:"host",backend:null,pin:null};
  const make=(backend,rank,c,bits)=>({...base,backend,rank,digest:digest(c),installed:!!(bits&1),verified:!!(bits&2),release:!!(bits&4),guestAot:!!(bits&8),hostAot:!!(bits&8)&&!!(bits&16),guestZeroGc:!!(bits&32),hostZeroGc:!!(bits&32)&&!!(bits&64),hardRt:!!(bits&128)});
  for(let a=0;a<256;a++)for(let b=0;b<256;b++){
    const entries=[make("llvm",0,"a",a),make("forge",1,"b",b)];
    for(const profile of ["dev","release","strict-aot","hard-rt"])for(const scope of ["guest","host"])for(const gc of ["none","allowed"])for(const backend of [null,"llvm","forge"]){
      const q={...req,profile,scope,gc,backend};
      const result=resolve(q,entries);
      const expectedMask=3|(profile==="dev"?0:4)|(["strict-aot","hard-rt"].includes(profile)?(scope==="host"?24:8):0)|((gc==="none"||profile==="hard-rt")?(scope==="host"?96:32):0)|(profile==="hard-rt"?128:0);
      const eligible=(bits)=>(bits&expectedMask)===expectedMask;
      const expected=backend!=="forge"&&eligible(a)?"llvm":backend!=="llvm"&&eligible(b)?"forge":null;
      assert((result.status==="selected"?result.backend:null)===expected,"eligibility/non-downgrade");
      assert(JSON.stringify(result)===JSON.stringify(resolve(q,[...entries].reverse())),"order independence");
      if(result.status==="selected")assert(result.digest===digest(result.backend==="llvm"?"a":"b"),"identity binding");
      states++;
    }
  }
  const a=make("llvm",0,"a",255), b=make("forge",1,"b",255);
  for(const key of ["target","arch","abi","emit"])assert(resolve({...req,[key]:"other"},[a,b]).status==="rejected","tuple mismatch: "+key);
  assert(resolve({...req,backend:"llvm",pin:digest("b")},[a,b]).status==="rejected","pin mismatch");
  assert(resolve({...req,backend:"forge",pin:digest("b")},[a,b]).backend==="forge","pin match");
  assert(resolve({...req,backend:"llvm"},[{...a,verified:false},b]).status==="rejected","explicit no fallback");
  assert(resolve(req,[a,{...b,rank:0}]).reason==="ambiguous-registry","rank collision");
  assert(resolve(req,[a,{...a,rank:2}]).reason==="ambiguous-registry","identity collision");
  assert(resolve(req,[{...a,guestAot:false}]).reason==="invalid-registry","inconsistent scope");
  assert(resolve(req,[{...a,digest:"abc"}]).reason==="invalid-registry","malformed digest");
  assert(resolve({...req,backend:"../llvm"},[a]).reason==="invalid-request","invalid backend");
  assert(resolve({...req,profile:"unknown"},[a]).reason==="invalid-request","invalid profile");
  assert(resolve({...req,pin:digest("a")},[a]).reason==="invalid-request","unscoped pin");
  assert(resolve(req,[{...a,rank:0x100000000}]).reason==="invalid-registry","rank exceeds u32");
  assert(resolve(req,[{...a,rank:0xffffffff}]).backend==="llvm","max u32 rank");
  const invalid={...b,digest:"bad",rank:3};
  const duplicate={...a,rank:2};
  assert(resolve(req,[a,duplicate,invalid]).reason==="invalid-registry","malformed precedes duplicate");
  assert(resolve(req,[invalid,duplicate,a]).reason==="invalid-registry","malformed precedence independent of order");
  assert(resolve({...req,target:"linux\n"},[a]).reason==="invalid-request","trailing newline in target");
  assert(resolve(req,[{...a,digest:"a".repeat(63)+"\n"}]).reason==="invalid-registry","trailing newline in digest");
  return {states,assertions,status:"PASS_BOUNDED_MODEL_ONLY"};
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  console.log(JSON.stringify(verify()));
}
