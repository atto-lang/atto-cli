// Local, opt-in check-only qualification; never installs or runs guest code.
// Supply exact trusted compiler executable paths; wrapper dependencies and provenance
// must be verified externally. No mock results are compiler qualification.
import {spawnSync} from "node:child_process";
import {createHash} from "node:crypto";
import {mkdtempSync, readFileSync, writeFileSync, rmSync, realpathSync, statSync, mkdirSync} from "node:fs";
import {tmpdir} from "node:os";
import {join, isAbsolute} from "node:path";
function checkVerdict(result, negative) {
  if (result.error || result.signal || result.status === null) return "NOT_EXECUTED";
  let report;
  try { report = JSON.parse(result.stdout); } catch { return "FAILED"; }
  if (!report || report.version !== 1 || typeof report.ok !== "boolean" ||
      !Array.isArray(report.diagnostics) || report.diagnostics.some(
        d => !d || typeof d.severity !== "string")) return "FAILED";
  const errors = report.diagnostics.filter(d => d.severity === "error");
  if (result.status === 2 || errors.some(d => d.code === "ATTO-E-BACKEND-NO-VERDICT")) return "NOT_EXECUTED";
  if (negative) return result.status === 1 && report.ok === false && errors.length > 0 ? "PASSED" : "FAILED";
  return result.status === 0 && report.ok === true && errors.length === 0 ? "PASSED" : "FAILED";
}
function directVerdict(result, negative) {
  if (result.error || result.signal || result.status === null || result.status === 2) return "NOT_EXECUTED";
  if (!negative) return result.status === 0 ? "PASSED" : "FAILED";
  return result.status === 1 && (result.stderr || result.stdout || "").trim() ? "PASSED" : "FAILED";
}
function qualifiedNegative(native, cli, positiveControlsPassed) {
  if (!positiveControlsPassed) return "NOT_EXECUTED";
  if (native !== "PASSED") return native;
  return cli;
}
// The backend exit code alone is not a typed semantic rejection witness.
function typeWitness(backend, text) {
  if (backend === "rs" || backend === "llvm")
    return /(?:^|\n|: )E_TYPE: return value has type bool but expected int(?:\s|$)/.test(text);
  if (backend === "java")
    return /(?:^|: )\[module: __root__\] return value has type BOOL but expected INT\s*$/.test(text);
  if (backend === "js")
    return text.trim() === "error: program IR: boolean value cannot be used as non-bool";
  return false;
}
function combine(native, cli, negative, scalarControl, witness) {
  if (native === "FAILED" || cli === "FAILED") return "FAILED";
  if (negative && (!scalarControl || !witness)) return "NOT_EXECUTED";
  if (native === "PASSED" && cli === "PASSED") return "PASSED";
  return "NOT_EXECUTED";
}
function aggregate(statuses, unchanged) {
  if (!unchanged || statuses.includes("FAILED")) return "FAILED";
  return statuses.length > 0 && statuses.every(s => s === "PASSED") ? "PASSED" : "NOT_EXECUTED";
}
function finiteAdmissionModel() {
  const states=["PASSED","FAILED","NOT_EXECUTED"];
  let cases=0, assertions=0;
  const check=(condition)=>{assertions++;if(!condition)throw Error("admission invariant");};
  for(const native of states)for(const cli of states)
    for(const negative of [false,true])for(const control of [false,true])for(const witness of [false,true]){
      const value=combine(native,cli,negative,control,witness);cases++;
      check((value==="PASSED")===(native==="PASSED"&&cli==="PASSED"&&(!negative||(control&&witness))));
      check(!(negative&&(!control||!witness))||value!=="PASSED");
      check(!(native==="FAILED"||cli==="FAILED")||value==="FAILED");
    }
  for(const a of states)for(const b of states)for(const c of states)for(const d of states)for(const e of states)
    for(const unchanged of [false,true]){
      const inputs=[a,b,c,d,e],value=aggregate(inputs,unchanged);cases++;
      check((value==="PASSED")===(unchanged&&inputs.every(s=>s==="PASSED")));
      check(unchanged||value==="FAILED");
    }
  check(aggregate([],true)!=="PASSED");
  // Mutants are deliberately incorrect implementations of the admission rules.
  const mutants=[
    ["ignore_witness", (n,c,neg,control,witness)=>combine(n,c,neg,control,true)],
    ["ignore_scalar_control", (n,c,neg,control,witness)=>combine(n,c,neg,true,witness)],
    ["ignore_launcher", (n,c,neg,control,witness)=>combine(n,"PASSED",neg,control,witness)],
    ["ignore_native", (n,c,neg,control,witness)=>combine("PASSED",c,neg,control,witness)]
  ];
  const detected={};
  for(const [name,mutant] of mutants){
    let disagreements=0;
    for(const n of states)for(const c of states)
      for(const neg of [false,true])for(const control of [false,true])for(const witness of [false,true]){
        const shouldPass=n==="PASSED"&&c==="PASSED"&&(!neg||(control&&witness));
        if((mutant(n,c,neg,control,witness)==="PASSED")!==shouldPass)disagreements++;
      }
    check(disagreements>0);detected[name]=disagreements;
  }
  return {cases,assertions,mutants:detected};
}
function selfTest() {
  const r=(status,ok,diagnostics=[],version=1)=>({status,stdout:JSON.stringify({version,ok,diagnostics})});
  const cases=[
    [r(0,true),false,"PASSED"], [r(0,true,[{severity:"warning"}]),false,"PASSED"],
    [r(1,false,[{severity:"error"}]),true,"PASSED"], [r(0,true),true,"FAILED"],
    [r(1,false),true,"FAILED"], [r(0,true,[{severity:"error"}]),false,"FAILED"],
    [r(1,false,[{severity:"error"}]),false,"FAILED"], [r(2,false,[{severity:"error"}]),true,"NOT_EXECUTED"],
    [r(0,true,[],2),false,"FAILED"], [{status:0,stdout:""},false,"FAILED"],
    [{status:null,error:Error("missing")},true,"NOT_EXECUTED"],
    [{status:null,signal:"SIGTERM"},true,"NOT_EXECUTED"],
    [r(1,false,[null]),true,"FAILED"], [r(0,false),false,"FAILED"],
    [r(1,false,[{severity:"error",code:"ATTO-E-BACKEND-NO-VERDICT"}]),true,"NOT_EXECUTED"]
  ];
  for(const [result,negative,expected] of cases)if(checkVerdict(result,negative)!==expected)throw Error("verdict regression");
  const directCases=[
    [{status:0},false,"PASSED"], [{status:1,stderr:"source rejected"},true,"PASSED"],
    [{status:1,stderr:""},true,"FAILED"], [{status:2,stderr:"usage"},true,"NOT_EXECUTED"],
    [{status:null,signal:"SIGTERM"},true,"NOT_EXECUTED"], [{status:0},true,"FAILED"]
  ];
  for(const [result,negative,expected] of directCases)if(directVerdict(result,negative)!==expected)throw Error("native verdict regression");
  for(const [native,cli,positive,expected] of [
    ["PASSED","PASSED",false,"NOT_EXECUTED"],["PASSED","PASSED",true,"PASSED"],
    ["FAILED","PASSED",true,"FAILED"],["PASSED","NOT_EXECUTED",true,"NOT_EXECUTED"]
  ])if(qualifiedNegative(native,cli,positive)!==expected)throw Error("negative admission regression");
  const witnesses=[
    ["rs","1:30: E_TYPE: return value has type bool but expected int",true],
    ["llvm","E_TYPE: return value has type bool but expected int",true],
    ["js","error: program IR: boolean value cannot be used as non-bool",true],
    ["java","E_TYPE: return value has type bool but expected int",false],
    ["java","invalid.atto:1:1: error: [module: __root__] return value has type BOOL but expected INT",true],
    ["java","[module: __root__] return value has type BOOL but expected INT",true],
    ["java","[module: Other] return value has type BOOL but expected INT",false],
    ["rs","usage: compiler --check",false],["rs","E_UNSUPPORTED: return type",false],
    ["js","error: program v2: unsupported declaration",false]
  ];
  for(const [backend,message,expected] of witnesses)if(typeWitness(backend,message)!==expected)throw Error("semantic witness regression");
  return {cases:cases.length+directCases.length+4+witnesses.length,finite:finiteAdmissionModel(),scope:"host classifier only; no guest execution"};
}
const BACKENDS=["java","llvm","net","forge","cranelift","rs","js","hdl"];
const sha=b=>createHash("sha256").update(b).digest("hex");
function executable(path) {
  if(!isAbsolute(path))throw Error("use absolute executable paths");
  const real=realpathSync(path);
  if(!statSync(real).isFile())throw Error("expected a regular executable");
  return real;
}
function main(args){
  if(args.length===1&&args[0]==="--self-test"){
    console.log(JSON.stringify(selfTest()));return 0;
  }
  if(args.length<3||args[0]!=="--launcher")throw Error("usage: --launcher /abs/atto BACKEND=/abs/attoc [...]");
  const launcher=executable(args[1]), launcherHash=sha(readFileSync(launcher)), compilers=new Map();
  for(const arg of args.slice(2)){
    const split=arg.indexOf("="),backend=arg.slice(0,split);
    if(split<1||!BACKENDS.includes(backend)||compilers.has(backend))throw Error("invalid or duplicate backend");
    compilers.set(backend,executable(arg.slice(split+1)));
  }
  const root=mkdtempSync(join(tmpdir(),"atto-gen-qualification-"));
  const env={...process.env,ATTO_COMPONENTS_OFFLINE:"1"};
  // Prevent inherited compiler or extension overrides from selecting another tool.
  for(const key of ["ATTO_GEN_CLI","ATTO_GEN_DISPATCH_ACTIVE","ATTO_MANAGED_COMPILER","ORESLANG_COMPILER","ORESLANG_COMPILER_JAR","ATTOC"])delete env[key];
  function invoke(program,argv,cwd){return spawnSync(program,argv,{cwd,env,encoding:"utf8",timeout:60000,maxBuffer:4*1024*1024,windowsHide:true});}
  function run(argv,cwd){return invoke(launcher,argv,cwd);}
  const reports=[];
  try{
    const fixtures=[];
    for(const [id,kind,name,extra] of [
      ["module","module","Billing",[]],["actor","actor","Worker",[]],["serial_actor","actor","SerialWorker",["--serial"]]
    ]){
      const dir=join(root,id);mkdirSync(dir);
      const preview=run(["gen",kind,name,...extra,"--dry-run"],dir);
      const repeat=run(["gen",kind,name,...extra,"--dry-run"],dir);
      if(preview.status!==0||repeat.status!==0||!preview.stdout||preview.stdout!==repeat.stdout)throw Error("generator preview failed: "+id);
      const generated=run(["gen",kind,name,...extra],dir);
      const file=join(dir,name+".atto");
      if(generated.status!==0||readFileSync(file,"utf8")!==preview.stdout)throw Error("preview/write mismatch: "+id);
      if(run(["gen",kind,name,...extra,"--check"],dir).status!==0)throw Error("regeneration check failed: "+id);
      const source=preview.stdout+"\npub fnc main(): int { return 42; }\n";
      writeFileSync(file,source);
      fixtures.push({id,file,hash:sha(source),negative:false});
    }
    const scalarDir=join(root,"scalar");mkdirSync(scalarDir);
    const scalarFile=join(scalarDir,"scalar.atto"),scalarSource="pub fnc main(): int { return 42; }\n";
    writeFileSync(scalarFile,scalarSource);
    fixtures.unshift({id:"scalar",file:scalarFile,hash:sha(scalarSource),negative:false});
    const dir=join(root,"negative");mkdirSync(dir);
    const file=join(dir,"invalid.atto"),source="pub fnc main(): int { return true; }\n";
    writeFileSync(file,source);
    fixtures.push({id:"type_mismatch",file,hash:sha(source),negative:true});
    for(const backend of BACKENDS){
      const compiler=compilers.get(backend);
      if(!compiler){reports.push({backend,status:"NOT_EXECUTED",reason:"no compiler supplied"});continue;}
      const compilerHash=sha(readFileSync(compiler));
      let scalarControl=false;
      const checks=fixtures.map(f=>{
        // Independent check-only baseline. Never use this path to bypass launcher policy for execution.
        const direct=invoke(compiler,["--permission-check=runtime","--check",f.file],root);
        const result=run(["check","--format=json","--compiler",compiler,f.file],root);
        const native=directVerdict(direct,f.negative), cli=checkVerdict(result,f.negative);
        let diagnostics=[];
        try{diagnostics=JSON.parse(result.stdout).diagnostics.map(d=>({code:d.code,severity:d.severity,message:String(d.message).slice(0,512)}));}catch{}
        const witness=!f.negative||(typeWitness(backend,direct.stderr||"")&&diagnostics.some(d=>d.severity==="error"&&typeWitness(backend,d.message)));
        const status=combine(native,cli,f.negative,scalarControl,witness);
        if(f.id==="scalar")scalarControl=status==="PASSED";
        return {fixture:f.id,source_sha256:f.hash,status,native_check:native,launcher_check:cli,
          native_exit:direct.status,exit_code:result.status,diagnostics};
      });
      const unchanged=compilerHash===sha(readFileSync(compiler))&&launcherHash===sha(readFileSync(launcher));
      const status=aggregate(checks.map(c=>c.status),unchanged);
      reports.push({backend,status,compiler_sha256:compilerHash,checks});
    }
    console.log(JSON.stringify({version:1,scope:"direct and public CLI check-only; not native guest execution or release evidence",launcher_sha256:launcherHash,backends:reports},null,2));
    return reports.filter(r=>compilers.has(r.backend)).every(r=>r.status==="PASSED")?0:1;
  }finally{rmSync(root,{recursive:true,force:true});}
}
try{process.exitCode=main(process.argv.slice(2));}catch(e){console.error("qualification:",e.message);process.exitCode=2;}
