// Bounded scalar fixture gate, not a general Wasm validator or AOT proof.
const eq=(a,b)=>a.equals(Buffer.from(b));
const reject=reason=>({status:'DENIED',reason,execution_authorized:false,qualification_verified:false});
function u32(b,p){
 let v=0;
 for(let i=0;i<5;i++){
  if(p+i>=b.length)throw Error('leb');
  const x=b[p+i];v+=(x&127)*2**(7*i);
  if(!(x&128)){
   if(v>0xffffffff||(i>0&&(x&127)===0))throw Error('leb');
   return [v,p+i+1];
  }
 }
 throw Error('leb');
}
function signed(b,bits){
 let v=0n,shift=0n;
 for(let i=0;i<b.length&&i<Math.ceil(bits/7);i++){
  const x=b[i];v|=BigInt(x&127)<<shift;shift+=7n;
  if(!(x&128)){
   if(x&64)v-=1n<<shift;
   if(i!==b.length-1||BigInt.asIntN(bits,v)!==v)throw Error('signed');
   let n=v;const canonical=[];
   for(;;){const byte=Number(n&127n);n>>=7n;const done=(n===0n&&!(byte&64))||(n===-1n&&!!(byte&64));canonical.push(byte|(done?0:128));if(done)break;}
   if(!eq(b,canonical))throw Error('signed');
   return v;
  }
 }
 throw Error('signed');
}
export function inspectScalarWasm(input){
 try{
  if(!Buffer.isBuffer(input)||input.buffer instanceof SharedArrayBuffer||input.length<8||input.length>65536)return reject('input');
  const b=Buffer.from(input);
  if(!eq(b.subarray(0,8),[0,97,115,109,1,0,0,0]))return reject('header');
  const sections=new Map();let p=8,last=0;
  while(p<b.length){const id=b[p++];if(![1,3,4,5,6,7,10].includes(id)||id<=last)return reject('section');last=id;const [size,start]=u32(b,p);p=start+size;if(p>b.length)return reject('extent');sections.set(id,b.subarray(start,p));}
  for(const id of [1,3,5,7,10])if(!sections.has(id))return reject('missing');
  if(!eq(sections.get(1),[1,96,0,1,126])||!eq(sections.get(3),[1,0]))return reject('signature');
  if(!eq(sections.get(5),[1,1,2,2]))return reject('memory');
  // Optional inert linker-generated table/global. No elements or code access.
  if(sections.has(4)&&!eq(sections.get(4),[1,112,1,1,1]))return reject('table');
  if(sections.has(6)){const g=sections.get(6);if(g.length<6||!eq(g.subarray(0,4),[1,127,1,65])||g.at(-1)!==11)return reject('global');signed(g.subarray(4,-1),32);}
  const memory=[6,109,101,109,111,114,121,2,0],main=[4,109,97,105,110,0,0];
  if(!eq(sections.get(7),[2,...memory,...main])&&!eq(sections.get(7),[2,...main,...memory]))return reject('exports');
  const code=sections.get(10);if(code[0]!==1)return reject('code');
  const [len,start]=u32(code,1);const body=code.subarray(start);
  if(len!==body.length||body.length<4||body[0]!==0||body[1]!==66||body.at(-1)!==11)return reject('code');
  const value=signed(body.subarray(2,-1),64);
  // Engine validation is an additional independent check, not an execution step.
  if(!WebAssembly.validate(b))return reject('engine');
  return {status:'LOCAL_SCALAR_WASM_MATCH',value:value.toString(),memory_pages:2,execution_authorized:false,qualification_verified:false};
 }catch{return reject('invalid');}
}
