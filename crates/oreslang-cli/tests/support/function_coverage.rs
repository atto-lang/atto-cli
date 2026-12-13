// A trapping main and a zero-returning getter. A build must publish this
// instrumented module without ever executing its guest code.
pub fn function_coverage_wasm() -> Vec<u8> {
    let mut bytes = b"\0asm\x01\0\0\0".to_vec();
    bytes.extend([1, 5, 1, 0x60, 0, 1, 0x7f, 3, 3, 2, 0, 0]);
    let mut exports = vec![2, 4];
    exports.extend(b"main");
    exports.extend([0, 0, 15]);
    exports.extend(b"__atto_cov_fn_0");
    exports.extend([0, 1]);
    bytes.extend([7, exports.len() as u8]);
    bytes.extend(exports);
    bytes.extend([10, 10, 2, 3, 0, 0, 0x0b, 4, 0, 0x41, 0, 0x0b]);
    let key = b"atto.coverage.functions.v1";
    let mut metadata = vec![key.len() as u8];
    metadata.extend(key);
    metadata.extend([1, 4]);
    metadata.extend(b"main");
    bytes.extend([0, metadata.len() as u8]);
    bytes.extend(metadata);
    return bytes;
}
