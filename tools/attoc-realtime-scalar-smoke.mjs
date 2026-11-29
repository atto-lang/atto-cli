// Explicit local parity witness for one pinned Atto Realtime compiler module.
// No production admission, cross-org checkout, host AOT/GC or WCET claim.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdtempSync,readFileSync,writeFileSync,rmSync,realpathSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join,isAbsolute} from 'node:path';
import {pathToFileURL} from 'node:url';
import {spawnSync} from 'node:child_process';
const HEAD='633f2e9a2fb34492aae9dc4d0cfa7590b89cf0de';
const BLOB='d2956446fba89258f57b33616df36c73e10dd5a6';
const sha=b=>createHash('sha256').update(b).digest('hex');
const blob=b=>createHash('sha1').update(`blob ${b.length}\0`).update(b).digest('hex');
const [modulePath,clang]=process.argv.slice(2);
assert.equal(process.argv.length,4);assert.ok(isAbsolute(modulePath)&&isAbsolute(clang));
const bytes=readFileSync(modulePath);assert.equal(blob(bytes),BLOB);
const scratch=mkdtempSync(join(realpathSync(tmpdir()),'attoc-rt-'));
const source=b=>'type Bounded = int where self >= 1 and self <= 42; pub fnc main() -> int { '+b+' }\n';
const cases=[['literal','return 42;',42n],['precedence','return 6*7;',42n],['division','return 84/2;',42n],['refinement','return 42 as Bounded;',42n],['min','return -9223372036854775808;',-(1n<<63n)],['max','return 9223372036854775807;',(1n<<63n)-1n],['negative','return -3;',-3n],['binding','val int x=40; val y=x+2; return y;',42n],['array','val a=Array.of(7,42); val i=1; return a[i];',42n],['option','val Option<int> x = Some(42); return match<int> trap! x.unwrap() over on Ok(n):int -> n, on Err():int -> 7, end;',42n]];
const negatives=[['zero-divisor','return 42/0;','E_VERIFY_UNPROVEN'],['overflow','return 9223372036854775807+1;','E_VERIFY_UNPROVEN'],['min-div','return -9223372036854775808/-1;','E_VERIFY_UNPROVEN'],['refinement','return 43 as Bounded;','E_VERIFY_UNPROVEN'],['unused-overflow','val x=9223372036854775807+1; return 42;','E_VERIFY_UNPROVEN'],['unused-array','val a=Array.of(42,1/0); return a[0];','E_VERIFY_UNPROVEN'],['bounds','val a=Array.of(42); return a[1];','E_VERIFY_UNPROVEN'],['negative-index','val a=Array.of(42); return a[-1];','E_VERIFY_UNPROVEN'],['missing-init','val int x; return 42;','E_MISSING_INITIALIZER'],['rebind','val x=42; val x=1; return x;','E_VERIFY_UNSUPPORTED'],['unsafe','unsafe return 42;','E_UNSAFE_UNSUPPORTED'],['loop','while 1 { } return 42;','E_VERIFY_UNSUPPORTED']];
const run=(exe,args)=>{const r=spawnSync(exe,args,{cwd:scratch,shell:false,timeout:10000,maxBuffer:65536,encoding:'utf8'});assert.equal(r.status,0,r.error?.message||r.stderr);return r.stdout;};
try{
 const staged=join(scratch,'compiler.mjs');writeFileSync(staged,bytes,{flag:'wx',mode:0o400});
 const {compileStrictClosedScalar:compile}=await import(pathToFileURL(staged).href);
 const host=join(scratch,'observer.c');writeFileSync(host,'#include <stdint.h>\n#include <inttypes.h>\n#include <stdio.h>\nextern int64_t atto_rt_entry(void);\nint main(void){printf("%" PRId64 "\\n",atto_rt_entry());return 0;}\n');
 const records=[];
 for(const [id,body,want] of cases){const src=source(body),r=compile(src);assert.equal(r.value,want.toString());assert.equal(r.wcetCertified,false);const c=join(scratch,id+'.c'),exe=join(scratch,id);writeFileSync(c,r.c,{flag:'wx'});run(clang,['-std=c11','-O2','-Wall','-Wextra','-Werror',c,host,'-o',exe]);const out=run(exe,[]);assert.equal(out,want+'\n');records.push({id,source_sha256:sha(src),generated_c_sha256:sha(r.c),output:out.trim()});}
 for(const [id,body,code] of negatives){assert.throws(()=>compile(source(body)),e=>e.code===code,id);}
 let oracle=0,denied=0;
 for(let a=-5n;a<=5n;a++)for(let b=-5n;b<=5n;b++)for(const op of ['+','-','*','/']){const s=source(`return (${a})${op}(${b});`);if(op==='/'&&b===0n){assert.throws(()=>compile(s),e=>e.code==='E_VERIFY_UNPROVEN');denied++;}else{const n=op==='+'?a+b:op==='-'?a-b:op==='*'?a*b:a/b;assert.equal(compile(s).value,n.toString());}oracle++;}
 console.log(JSON.stringify({status:'LOCAL_PINNED_BACKEND_FIXTURE_PASS',backend:'realtime',head:HEAD,compiler_blob:BLOB,compiler_sha256:sha(bytes),native_executions:records.length,negative_cases:negatives.length,arithmetic_oracle_cases:oracle,arithmetic_denials:denied,records,qualification_verified:false,execution_authorized:false},null,2));
}finally{rmSync(scratch,{recursive:true,force:true});}
