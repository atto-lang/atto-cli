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
  if (negative) return result.status === 1 && report.ok === false && errors.length > 0 ? "PASSED" : "FAILED";
  return result.status === 0 && report.ok === true && errors.length === 0 ? "PASSED" : "FAILED";
}
function selfTest() {
  const r=(status,ok,diagnostics=[],version=1)=>({status,stdout:JSON.stringify({version,ok,diagnostics})});
  const cases=[
    [r(0,true),false,"PASSED"], [r(0,true,[{severity:"warning"}]),false,"PASSED"],
    [r(1,false,[{severity:"error"}]),true,"PASSED"], [r(0,true),true,"FAILED"],
    [r(1,false),true,"FAILED"], [r(0,true,[{severity:"error"}]),false,"FAILED"],
    [r(1,false,[{severity:"error"}]),false,"FAILED"], [r(2,false,[{severity:"error"}]),true,"FAILED"],
    [r(0,true,[],2),false,"FAILED"], [{status:0,stdout:""},false,"FAILED"],
    [{status:null,error:Error("missing")},true,"NOT_EXECUTED"],
    [{status:null,signal:"SIGTERM"},true,"NOT_EXECUTED"],
    [r(1,false,[null]),true,"FAILED"], [r(0,false),false,"FAILED"]
  ];
  for(const [result,negative,expected] of cases)if(checkVerdict(result,negative)!==expected)throw Error("verdict regression");
  return {cases:cases.length,scope:"host classifier only; no guest execution"};
}
const BACKENDS=["java","llvm","wasm","net","forge","cranelift","rs","js","hdl"];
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
  function run(argv,cwd){return spawnSync(launcher,argv,{cwd,env,encoding:"utf8",timeout:60000,maxBuffer:4*1024*1024,windowsHide:true});}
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
      const source=preview.stdout+"\nfnc main() -> int { return 42; }\n";
      writeFileSync(file,source);
      fixtures.push({id,file,hash:sha(source),negative:false});
    }
    const dir=join(root,"negative");mkdirSync(dir);
    const file=join(dir,"invalid.atto"),source="fnc main() -> int { return true; }\n";
    writeFileSync(file,source);
    fixtures.push({id:"type_mismatch",file,hash:sha(source),negative:true});
    for(const backend of BACKENDS){
      const compiler=compilers.get(backend);
      if(!compiler){reports.push({backend,status:"NOT_EXECUTED",reason:"no compiler supplied"});continue;}
      const compilerHash=sha(readFileSync(compiler));
      const checks=fixtures.map(f=>{
        const result=run(["check","--format=json","--compiler",compiler,f.file],root);
        return {fixture:f.id,source_sha256:f.hash,status:checkVerdict(result,f.negative),exit_code:result.status};
      });
      const unchanged=compilerHash===sha(readFileSync(compiler))&&launcherHash===sha(readFileSync(launcher));
      const status=!unchanged?"FAILED":checks.every(c=>c.status==="PASSED")?"PASSED":checks.some(c=>c.status==="FAILED")?"FAILED":"NOT_EXECUTED";
      reports.push({backend,status,compiler_sha256:compilerHash,checks});
    }
    console.log(JSON.stringify({version:1,scope:"check-only; not native guest execution or release evidence",launcher_sha256:launcherHash,backends:reports},null,2));
    return reports.filter(r=>compilers.has(r.backend)).every(r=>r.status==="PASSED")?0:1;
  }finally{rmSync(root,{recursive:true,force:true});}
}
try{process.exitCode=main(process.argv.slice(2));}catch(e){console.error("qualification:",e.message);process.exitCode=2;}
