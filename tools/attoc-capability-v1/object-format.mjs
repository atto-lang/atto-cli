// Coarse header classification only: no execution, full format validation or ABI qualification.
const LIMIT=64*1024*1024;
export function classify(bytes){
 if(!Buffer.isBuffer(bytes)||bytes.buffer instanceof SharedArrayBuffer||bytes.length>LIMIT)return null;
 if(bytes.subarray(0,4).equals(Buffer.from([0,97,115,109])))
  return bytes.subarray(4,8).equals(Buffer.from([1,0,0,0]))?'wasm-v1':null;
 if(bytes.length<16||!bytes.subarray(0,4).equals(Buffer.from([127,69,76,70]))||bytes[5]!==1||bytes[6]!==1)return null;
 const c=bytes[4], dims=c===1?[52,40,32,46,48]:c===2?[64,64,40,58,60]:null;
 if(!dims)return null;
 const [h,s,o,z,n]=dims;
 if(bytes.length<h||bytes.readUInt16LE(16)!==1||bytes.readUInt32LE(20)!==1||bytes.readUInt16LE(z-6)!==h||bytes.readUInt16LE(z)!==s)return null;
 const off=c===1?BigInt(bytes.readUInt32LE(o)):bytes.readBigUInt64LE(o);
 const count=BigInt(bytes.readUInt16LE(n));
 if(count===0n||off<BigInt(h)||off+count*BigInt(s)>BigInt(bytes.length))return null;
 return ({'1:3':'elf32-x86','1:40':'elf32-arm','2:62':'elf64-x86','2:183':'elf64-arm'})[c+':'+bytes.readUInt16LE(18)]??null;
}
export const families=Object.freeze({
 'x86_64-unknown-linux-gnu':'elf64-x86','aarch64-unknown-linux-gnu':'elf64-arm',
 'i686-unknown-linux-gnu':'elf32-x86','armv7-unknown-linux-gnueabihf':'elf32-arm',
 'thumbv7m-none-eabi':'elf32-arm','wasm32-unknown-unknown':'wasm-v1'
});
