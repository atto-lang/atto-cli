// Differential check against atto-spec #684's pinned reference (public source).
// Usage: node scripts/qualify-schema-ir.mjs /absolute/atto-gen /absolute/reference-directory
import assert from "node:assert/strict";
import {spawnSync} from "node:child_process";
import {mkdtempSync,readFileSync,writeFileSync,rmSync,readdirSync} from "node:fs";
import {join,isAbsolute} from "node:path";
import {pathToFileURL} from "node:url";
import {tmpdir} from "node:os";
import {createHash} from "node:crypto";

const [binary,reference]=process.argv.slice(2);
assert.ok(binary&&reference&&isAbsolute(binary)&&isAbsolute(reference));
const {importJsonSchema,exportJsonSchema}=await import(pathToFileURL(join(reference,"schema-json-scalar-v1.mjs")));
const {canonicalSchema}=await import(pathToFileURL(join(reference,"schema-ir-scalar-v1.mjs")));
const sha=bytes=>createHash("sha256").update(bytes).digest("hex");
const binaryHash=sha(readFileSync(binary));
const root=mkdtempSync(join(tmpdir(),"atto-schema-ir-diff-"));
const docFile=join(root,"schema.json"),idFile=join(root,"identity.json"),irFile=join(root,"ir.json");
let cases=0, exports=0, roundtrips=0;
const names=["email","active","display_name"], ids=["field_c","field_a","field_b"];
const modes=Array.from({length:8},(_,i)=>({type:i&1?"boolean":"string",required:!!(i&2),nullable:!!(i&4)}));
const identity={id:"user_v1",name:"user",fields:Object.fromEntries(names.map((name,i)=>[name,ids[i]]))};
function document(choice,reverse=false){
  const rows=names.map((name,i)=>[name,choice[i]]);
  if(reverse)rows.reverse();
  return {$schema:"https://json-schema.org/draft/2020-12/schema",type:"object",additionalProperties:false,
    properties:Object.fromEntries(rows.map(([name,mode])=>[name,{type:mode.nullable?(reverse?["null",mode.type]:[mode.type,"null"]):mode.type}])),
    required:rows.filter(([,mode])=>mode.required).map(([name])=>name)};
}
function run(doc,id,expected){
  writeFileSync(docFile,JSON.stringify(doc));
  writeFileSync(idFile,JSON.stringify(id));
  const result=spawnSync(binary,["schema-ir",docFile,"--identity",idFile],{cwd:root,encoding:"utf8",timeout:10000,maxBuffer:2*1024*1024});
  assert.ifError(result.error);
  assert.equal(result.signal,null);
  assert.equal(result.status,0,result.stderr);
  assert.equal(result.stdout,expected+"\n");
  assert.deepEqual(readdirSync(root).sort(),["identity.json","schema.json"]);
  cases++;
  writeFileSync(irFile,result.stdout);
  const projection=spawnSync(binary,["schema-json",irFile],{cwd:root,encoding:"utf8",timeout:10000,maxBuffer:2*1024*1024});
  assert.ifError(projection.error);
  assert.equal(projection.status,0,projection.stderr);
  const envelope=JSON.parse(projection.stdout);
  assert.deepEqual(envelope,exportJsonSchema(JSON.parse(expected)));
  exports++;
  writeFileSync(docFile,JSON.stringify(envelope.document));
  writeFileSync(idFile,JSON.stringify(envelope.identity));
  const again=spawnSync(binary,["schema-ir",docFile,"--identity",idFile],{cwd:root,encoding:"utf8",timeout:10000,maxBuffer:2*1024*1024});
  assert.ifError(again.error);
  assert.equal(again.status,0,again.stderr);
  assert.equal(again.stdout,result.stdout);
  roundtrips++;
  assert.deepEqual(readdirSync(root).sort(),["identity.json","ir.json","schema.json"]);
  rmSync(irFile);
}
try {
  for(const a of modes)for(const b of modes)for(const c of modes){
    const normal=document([a,b,c]);
    const ir=importJsonSchema(normal,identity),canonical=canonicalSchema(ir);
    const roundtrip=exportJsonSchema(ir);
    assert.equal(canonicalSchema(importJsonSchema(roundtrip.document,roundtrip.identity)),canonical);
    run(normal,identity,canonical);
    const reverse=document([a,b,c],true);
    const reverseId={fields:Object.fromEntries(Object.entries(identity.fields).reverse()),name:identity.name,id:identity.id};
    assert.equal(canonicalSchema(importJsonSchema(reverse,reverseId)),canonical);
    run(reverse,reverseId,canonical);
  }
  assert.equal(sha(readFileSync(binary)),binaryHash);
  console.log(JSON.stringify({cases,exports,roundtrips,compiler:"atto-gen host adapter",binary_sha256:binaryHash,scope:"exhaustive three-field string/bool presence/nullability cross-product, order variants; not declaration lowering"}));
} finally {rmSync(root,{recursive:true,force:true});}
