#!/usr/bin/env python3
"""Synthetic ordered two-edge projection; no resolver, cache or artifact admission."""
from dataclasses import dataclass, replace
from itertools import product
import hashlib
import unittest

def token(n):
    return bytes([n]) * 32

def frame(domain, fields):
    if any(type(x) is not bytes or len(x) != 32 for x in fields):
        raise ValueError("invalid witness")
    return hashlib.sha256(b"atto/test/mixed-witness/v1\0"+domain+b"\0"+b"".join(fields)).digest()

@dataclass(frozen=True)
class Edge:
    unit: bytes
    semantic: bytes
    abi: bytes
    embedded: bytes
    artifact: bytes
    import_contract: bytes
    mode: str

@dataclass(frozen=True)
class Build:
    source: bytes
    toolchain: bytes
    resolution: bytes
    edges: tuple

def project(b):
    if len(b.edges)!=2 or len({e.unit for e in b.edges})!=2:
        raise ValueError("require two distinct resolved edges")
    for e in b.edges:
        if e.mode not in ("static","shared"):
            raise ValueError("unknown linkage mode")
        frame(b"validate",[e.unit,e.semantic,e.abi,e.embedded,e.artifact,e.import_contract])
    frame(b"validate",[b.source,b.toolchain,b.resolution])
    obj=frame(b"object",[b.source,b.toolchain]+[
        v for e in b.edges for v in (e.unit,e.semantic,e.abi,e.embedded)])
    link=frame(b"link",[obj]+[
        v for e in b.edges for v in
        (e.unit,token(240 if e.mode=="static" else 241),
         e.artifact if e.mode=="static" else e.import_contract)])
    dep=frame(b"deployment",[link,b.resolution]+[
        v for e in b.edges for v in (e.unit,e.artifact)])
    return obj,link,dep

def baseline(modes):
    return Build(token(1),token(2),token(3),
        tuple(Edge(*(token(10+10*i+j) for j in range(6)),mode)
              for i,mode in enumerate(modes)))

class Tests(unittest.TestCase):
    def test_all_two_edge_changes(self):
        fields=("semantic","abi","embedded","artifact","import_contract")
        count=0
        for modes in product(("static","shared"),repeat=2):
            original=baseline(modes)
            prev=project(original)
            for mask in product((False,True),repeat=13):
                src,tool,res=mask[:3]
                changed=[{f for f,flag in zip(fields,mask[3+5*i:8+5*i]) if flag}
                         for i in range(2)]
                # Treat closure as the artifact-set witness, not the whole lock.
                if any("artifact" in c for c in changed) and not res:
                    continue
                edges=tuple(replace(e,**{f:token(100+10*i+j)
                    for j,f in enumerate(fields) if f in changed[i]})
                    for i,e in enumerate(original.edges))
                current=Build(token(70) if src else original.source,
                    token(71) if tool else original.toolchain,
                    token(72) if res else original.resolution,edges)
                compile_changed=src or tool or any(c & {"semantic","abi","embedded"} for c in changed)
                link_changed=compile_changed or any(
                    ("artifact" if mode=="static" else "import_contract") in c
                    for mode,c in zip(modes,changed))
                deploy_changed=link_changed or res or any("artifact" in c for c in changed)
                self.assertEqual(tuple(a!=b for a,b in zip(prev,project(current))),
                    (compile_changed,link_changed,deploy_changed))
                count+=1
        self.assertEqual(count,20480)
        print("MIXED_LINKAGE_REFERENCE_PASS cases=20480")

    def test_edge_order_mode_and_duplicate(self):
        b=baseline(("static","shared"))
        self.assertEqual(tuple(a!=c for a,c in zip(project(b),project(replace(b,edges=b.edges[::-1])))),(True,True,True))
        switched=replace(b,edges=(replace(b.edges[0],mode="shared"),b.edges[1]))
        self.assertEqual(tuple(a!=c for a,c in zip(project(b),project(switched))),(False,True,True))
        with self.assertRaises(ValueError):
            project(replace(b,edges=(b.edges[0],b.edges[0])))
        with self.assertRaises(ValueError):
            project(replace(b,edges=(replace(b.edges[0],mode="unknown"),b.edges[1])))

    def test_incomplete_witnesses(self):
        b=baseline(("static","shared"))
        for field in ("unit","semantic","abi","embedded","artifact","import_contract"):
            for invalid in (None,b"",b"x"*31,b"x"*33):
                with self.assertRaises(ValueError):
                    project(replace(b,edges=(replace(b.edges[0],**{field:invalid}),b.edges[1])))
        for field in ("source","toolchain","resolution"):
            with self.assertRaises(ValueError):
                project(replace(b,**{field:None}))

if __name__=="__main__":
    unittest.main(verbosity=2)
