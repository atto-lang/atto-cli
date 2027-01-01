# Zed archive-to-build-input binding (draft)

Complements atto-spec #713, atto-common-source #368, zed-interfaces #189 and the existing Zed package path bridge (#543). This is a contract review and local synthetic experiment, not a production adapter or receipt.

## Reuse existing Zed authority

The current Zed registry protocol already defines RegistryArchiveManifestV1 and RegistryArchiveEntryV1 (zed-interfaces/src/rust/registry_protocol_v1.rs). The manifest binds immutable registry ID, organization/name/version, archive SHA-256, total expanded file size and ordered entries. Entries bind relative path, kind, mode, size, optional file SHA-256 and symlink target. Use its actual validators and admitted registry provenance. Do not invent an Atto archive manifest or infer registry identity from package names. DependencyGraphDocument, PackageDependencyClosure and exact raw lock bytes are separate facts; a self-consistent digest is not independent authentication.

Archive identity and materialized tree identity are distinct. A frozen archive pin does not authorize subsequently changed installed bytes, and an extracted tree cannot establish the original archive digest. Require an authenticated expected archive manifest bound to the exact graph node and locked artifact. Verify actual archive bytes and sizes using Zed's qualified store APIs; verify complete materialized entry set, identities, modes and content against the expected manifest. A qualified normalized materialization profile must explicitly define any mode normalization, link/copy behavior or generated outputs and separately bind them. Reject unsupported mappings, ambiguous identities and unexpected changes. Do not assume an installed path is an immutable snapshot.

For an initial restricted regular-file-only profile, reject unsupported entry kinds; preserve license files and exact expected path membership. Full directory/link semantics, platform normalization, filesystem handle validation, resource limits and leases require existing Zed implementation qualification and differential tests. Inputs must be held immutably or through protected handles for the entire build. Archive/entry hashes cannot by themselves prove safe or complete extraction. Do not implement a second extraction engine in Atto.

## Executed local synthetic evidence

On Linux with Node v22.16.0 and system tar, created a private temporary fixture of two constant regular files (library.atto and license.txt), a real tar archive, and a separately copied materialized tree. Captured expected archive SHA-256 and expected sorted file names, sizes, modes and SHA-256 values from the synthetic source. The ad hoc read-only comparison of the materialized tree returned the expected result for all six checks:

- Exact archive and tree admitted.
- Changed archive rejected.
- Changed materialized bytes rejected.
- Changed file mode rejected.
- Missing entry rejected.
- Unexpected entry rejected.

This used a flat, trusted fixture and separate copying, not Zed's actual extraction/materialization path or Rust. No concurrent filesystem race, symlink handling, signed registry manifest, real lock or compiler was exercised. The fixture's expected facts were generated from known local inputs, not a real authenticated registry response. No production receipt or build certification follows.

## Next implementation gate

Confirm the pinned Zed APIs actually expose verified archive manifest and materialization evidence, and which profiles they qualify. Add Rust integration using those APIs rather than a parallel parser, then test a real publish/install/frozen/offline build and negative archive/tree cases using exact source/toolchain pins. Keep dependency acquisition separate from compiler execution. Until closure authentication and immutable materialization are available, do not enable certified frozen build or shared cache admission.
