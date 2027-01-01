#!/usr/bin/env python3
"""Synthetic stage identity projection, not a resolver, cache or admission implementation."""
from dataclasses import dataclass, replace
from itertools import product
import hashlib
import unittest


@dataclass(frozen=True)
class Inputs:
    # Synthetic identities; none of these values constitutes a verified receipt.
    source: bytes
    membership: bytes
    semantic: bytes
    abi: bytes
    embedded: bytes
    compiler: bytes
    target: bytes
    link_inputs: bytes
    import_contract: bytes
    provider: bytes
    resolved_closure: bytes


def token(n):
    return bytes([n]) * 32


BASE = Inputs(*(token(i) for i in range(1, 12)))


def key(stage, *parts):
    # Test-only projection envelope, deliberately not recipe-v1 serialization.
    assert stage in (b"object", b"link-static", b"link-shared", b"deployment")
    if any(type(p) is not bytes or len(p) != 32 for p in parts):
        raise ValueError("incomplete or malformed witness")
    return hashlib.sha256(b"atto/test/stage-witness/v1\0" + stage + b"\0" + b"".join(parts)).digest()


def identities(w, mode):
    if mode not in ("static", "shared"):
        raise ValueError("unsupported linkage mode")
    # Require complete synthetic witness set even for unused fields.
    if any(type(x) is not bytes or len(x) != 32 for x in vars(w).values()):
        raise ValueError("incomplete witness")
    obj = key(b"object", w.source, w.membership, w.semantic, w.abi,
              w.embedded, w.compiler, w.target)
    if mode == "static":
        exe = key(b"link-static", obj, w.link_inputs, w.provider)
    else:
        exe = key(b"link-shared", obj, w.link_inputs, w.import_contract)
    deployment = key(b"deployment", exe, w.provider, w.resolved_closure)
    return obj, exe, deployment


class Tests(unittest.TestCase):
    def test_exhaustive_stage_invalidation(self):
        fields = tuple(vars(BASE))
        object_fields = set(fields[:7])
        count = 0
        for mode in ("static", "shared"):
            original = identities(BASE, mode)
            link_fields = {"link_inputs", "provider" if mode == "static" else "import_contract"}
            for mask in product((False, True), repeat=len(fields)):
                changed = {name for name, bit in zip(fields, mask) if bit}
                # Model only consistent closure witnesses: changed provider changes closure.
                if "provider" in changed and "resolved_closure" not in changed:
                    continue
                current = replace(BASE, **{name: token(100+i) for i, name in enumerate(fields) if name in changed})
                observed = tuple(a != b for a, b in zip(original, identities(current, mode)))
                compile_changed = bool(changed & object_fields)
                link_changed = compile_changed or bool(changed & link_fields)
                deployment_changed = link_changed or bool(changed & {"provider", "resolved_closure"})
                self.assertEqual(observed, (compile_changed, link_changed, deployment_changed), (mode, changed))
                count += 1
        self.assertEqual(count, 3072)
        print("STAGE_WITNESS_REFERENCE_PASS cases=3072")

    def test_implementation_only_update(self):
        current = replace(BASE, provider=token(80), resolved_closure=token(81))
        self.assertEqual(tuple(a != b for a,b in zip(identities(BASE,"shared"), identities(current,"shared"))),
                         (False,False,True))
        self.assertEqual(tuple(a != b for a,b in zip(identities(BASE,"static"), identities(current,"static"))),
                         (False,True,True))

    def test_incomplete_inputs(self):
        for field in vars(BASE):
            for bad in (None, b"", b"x"*31, b"x"*33):
                for mode in ("static", "shared"):
                    with self.assertRaises(ValueError):
                        identities(replace(BASE, **{field:bad}), mode)
        with self.assertRaises(ValueError):
            identities(BASE, "ambient")

    def test_domain_and_order(self):
        self.assertNotEqual(key(b"object",token(1),token(2)),key(b"object",token(2),token(1)))
        self.assertNotEqual(key(b"link-static",token(1)),key(b"link-shared",token(1)))


if __name__ == "__main__":
    unittest.main(verbosity=2)
