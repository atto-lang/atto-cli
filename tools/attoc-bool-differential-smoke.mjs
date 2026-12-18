// Opt-in local differential witness: pinned independent compiler modules.
// Identical pure Bool expressions in backend-specific wrappers. Not RTL simulation,
// general same-program parity, WCET, production admission, or host AOT/GC evidence.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdtempSync,readFileSync,writeFileSync,rmSync,realpathSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join,isAbsolute} from 'node:path';
import {pathToFileURL} from 'node:url';
import {spawnSync} from 'node:child_process';
const pins={hdl:{head:'2b4323ec2b0e4f3f4bdb200905a6bedd2bd1bf7a',blob:'b33887622a471aa8913fb78f772e428a0cb4f273'},realtime:{head:'633f2e9a2fb34492aae9dc4d0cfa7590b89cf0de',blob:'1db000bab87f574bc530a4519b24de1cc589f073'}};
const sha=b=>createHash('sha256').update(b).digest('hex');
const blob=b=>createHash('sha1').update('blob '+b.length+'\0').update(b).digest('hex');
const [hdlPath,rtPath,clang]=process.argv.slice(2);
assert.equal(process.argv.length,5);assert.ok([hdlPath,rtPath,clang].every(isAbsolute));
const h=readFileSync(hdlPath),r=readFileSync(rtPath);assert.equal(blob(h),pins.hdl.blob);assert.equal(blob(r),pins.realtime.blob);
// Independent bounded evaluator for emitted, closed, two-state one-bit expressions.
// No eval, no arbitrary SystemVerilog execution, no parameters or x/z semantics.
function evaluate(sv){
 const prefix='module atto_bool_gate(\n    output logic out_result\n);\n    assign out_result = ',suffix=';\nendmodule\n';
 assert.ok(sv.startsWith(prefix)&&sv.endsWith(suffix)&&sv.length<=16384);
 const expr=sv.slice(prefix.length,-suffix.length),ts=[];
 const lex=/\s+|1'b[01]|[()!&|^]/gy;
 for(let i=0;i<expr.length;){lex.lastIndex=i;const m=lex.exec(expr);assert.ok(m,'invalid RTL token');i=lex.lastIndex;if(!/^\s/.test(m[0]))ts.push(m[0]);}
 assert.ok(ts.length<=4096);let p=0;
 const take=()=>ts[p++],eat=t=>ts[p]===t?(p++,true):false;
 function atom(d){assert.ok(d<=64);if(eat('!'))return 1-atom(d+1);if(eat('(')){const v=expression(0,d+1);assert.equal(take(),')');return v;}const t=take();assert.ok(t==="1'b0"||t==="1'b1");return Number(t.at(-1));}
 const prec={'|':1,'^':2,'&':3};
 function expression(min,d){assert.ok(d<=64);let a=atom(d);while((prec[ts[p]]??-1)>=min){const op=take(),b=expression(prec[op]+1,d+1);a=op==='&'?a&b:op==='|'?a|b:a^b;}return a;}
 const result=expression(0,0);assert.equal(p,ts.length);return result;
}
const scratch=mkdtempSync(join(realpathSync(tmpdir()),'attoc-bool-'));
const hs=e=>'pub fnc gate(): bool { return '+e+'; }\n';
const rs=e=>'pub fnc main(): int { if '+e+' then return 1; fi return 0; }\n';
const cases=[];
for(let n=0;n<=5;n++)for(let mask=0;mask<2**n;mask++){
 const bits=Array.from({length:n},(_,i)=>(mask>>i)&1),args=bits.map(b=>b?'true':'false').join(',');
 for(const gate of ['And','Or','Xor']){
  const want=gate==='And'?Number(bits.every(Boolean)):gate==='Or'?Number(bits.some(Boolean)):bits.reduce((sum,b)=>sum+b,0)%2;
  cases.push([gate+'(['+args+'])',want]);if(n>=2)cases.push([gate+'('+args+')',want]);
 }
}
cases.push(['!false',1],['!true',0],['true || false && false',1],['(true || false) && false',0],['Xor([true,And([]),Or([])])',0],['And([!false,Xor([true,false]),Or([false,true])])',1],['Or([And([true,false]),!true])',0],['Xor([Xor([true,true]),!false])',1]);
const negative=['And(true)','Or(false)','Xor(true)','And([true,])','missing','true false','Xor(['+Array(33).fill('true').join(',')+'])','!'.repeat(40)+'true'];
const run=(exe,args)=>{const p=spawnSync(exe,args,{cwd:scratch,shell:false,timeout:15000,maxBuffer:262144,encoding:'utf8'});assert.equal(p.status,0,p.error?.message||p.stderr);return p.stdout;};
try{
 const hp=join(scratch,'hdl.mjs'),rp=join(scratch,'rt.mjs');writeFileSync(hp,h,{flag:'wx',mode:0o400});writeFileSync(rp,r,{flag:'wx',mode:0o400});
 const {compileBooleanReduction:hdl}=await import(pathToFileURL(hp).href),{compileClosedBoolean:rt}=await import(pathToFileURL(rp).href);
 const rows=[],functions=[];let rtlMutation=0;
 for(const [i,[e,want]] of cases.entries()){
  const hsrc=hs(e),rsrc=rs(e),hv=hdl(hsrc),rv=rt(rsrc);
  assert.equal(hv.parameterCount,0);assert.equal(rv.wcetCertified,false);assert.equal(evaluate(hv.systemVerilog),want,e);
  assert.equal((rv.c.match(/\batto_rt_entry\b/g)||[]).length,1);functions.push(rv.c.replace('atto_rt_entry','entry_'+i));
  if(evaluate(hv.systemVerilog.replaceAll(' ^ ',' | '))!==want)rtlMutation++;
  rows.push({expression:e,want,hdl_source_sha256:sha(hsrc),realtime_source_sha256:sha(rsrc),rtl_sha256:sha(hv.systemVerilog),c_sha256:sha(rv.c)});
 }
 for(const e of negative){assert.throws(()=>hdl(hs(e)),/HDL_BOOL_/);assert.throws(()=>rt(rs(e)),/E_RT_BOOL_/);}
 assert.ok(rtlMutation>0);
 const observer='#include <stdio.h>\n#include <inttypes.h>\nint main(void){\n'+cases.map((_,i)=>'printf("%" PRId64 "\\n",entry_'+i+'());').join('\n')+'\nreturn 0;}\n';
 const c=functions.join('\n')+observer,expected=cases.map(x=>x[1]).join('\n')+'\n';
 const input=join(scratch,'all.c');writeFileSync(input,c,{flag:'wx'});
 const builds=[];
 for(const opt of ['-O0','-O2']){const exe=join(scratch,'guest'+opt);run(clang,['-std=c11',opt,'-Wall','-Wextra','-Werror',input,'-o',exe]);assert.equal(run(exe,[]),expected);builds.push({opt,artifact_sha256:sha(readFileSync(exe)),observations:cases.length});}
 const mutant=join(scratch,'mutant.c'),mutantExe=join(scratch,'mutant');writeFileSync(mutant,c.replaceAll(' % 2)',' != 0)'),{flag:'wx'});run(clang,['-std=c11','-O2','-Wall','-Wextra','-Werror',mutant,'-o',mutantExe]);const mutated=run(mutantExe,[]).trim().split('\n');assert.equal(mutated.length,cases.length);const nativeMutation=mutated.filter((v,i)=>v!==String(cases[i][1])).length;assert.ok(nativeMutation>0);
 // A narrowing observer could mistake 2^32 for 0. Inject the full-width value
 // into one zero-returning generated fixture and require exact stdout detection.
 assert.equal(cases[1][1],0);const wide=functions.map((f,i)=>i===1?f.replace('return INT64_C(0);','return INT64_C(4294967296);'):f).join('\n')+observer;
 const widePath=join(scratch,'wide.c'),wideExe=join(scratch,'wide');writeFileSync(widePath,wide,{flag:'wx'});run(clang,['-std=c11','-O2','-Wall','-Wextra','-Werror',widePath,'-o',wideExe]);const wideValues=run(wideExe,[]).trim().split('\n');assert.equal(wideValues.length,cases.length);assert.equal(wideValues[1],'4294967296');assert.equal(wideValues.filter((v,i)=>v!==String(cases[i][1])).length,1);
 console.log(JSON.stringify({status:'LOCAL_BOUNDED_EXPRESSION_DIFFERENTIAL_PASS',pins,compiler_sha256:{hdl:sha(h),realtime:sha(r)},expressions:cases.length,negative_cases_per_backend:negative.length,rtl_expression_observations:cases.length,native_observations:cases.length*builds.length,builds,rtl_mutant_mismatches:rtlMutation,native_mutant_mismatches:nativeMutation,wide_observer_mutant_detected:true,fixture_evidence_sha256:sha(JSON.stringify(rows)),execution_authorized:false,qualification_verified:false},null,2));
}finally{rmSync(scratch,{recursive:true,force:true});}
