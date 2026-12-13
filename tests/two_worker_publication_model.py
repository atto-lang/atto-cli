#!/usr/bin/env python3
"""Bounded build publication model, not a filesystem or production cache proof."""
from collections import deque
from dataclasses import dataclass, replace
import unittest

@dataclass(frozen=True)
class Plan:
    snapshot: int
    linked_static: int
    checked: bool = False

@dataclass(frozen=True)
class State:
    # revision encodes a monotonically increasing resolved snapshot; static
    # revision changes only on a static dependency edit.
    revision: int = 0
    static: int = 0
    workers: tuple = (None, None)


def transitions(s, mutant=False):
    if s.revision < 3:
        yield 'edit_shared', replace(s, revision=s.revision+1)
        yield 'edit_static', replace(s, revision=s.revision+1, static=s.static+1)
    for i, p in enumerate(s.workers):
        def updated(plan):
            return replace(s, workers=s.workers[:i]+(plan,)+s.workers[i+1:])
        if p is None:
            # Every newly prepared worker may start with an older cached object.
            for old in range(s.static+1):
                yield f'prepare_{i}', updated(Plan(s.revision, old))
            continue
        yield f'cancel_{i}', updated(None)
        if p.snapshot == s.revision:
            yield f'relink_{i}', updated(replace(p, linked_static=s.static, checked=False))
        current = p.snapshot == s.revision and p.linked_static == s.static
        if current:
            yield f'check_{i}', updated(replace(p, checked=True))
        # Real contract requires an atomic comparison at publication. The mutant
        # trusts a previous check even after a dependency edit.
        if (p.checked if mutant else p.checked and current):
            yield f'publish_{i}', updated(None)


def explore(mutant=False):
    initial=State()
    seen={initial}
    queue=deque([(initial,())])
    edges=publishes=0
    while queue:
        s, trace=queue.popleft()
        for event, t in transitions(s, mutant):
            edges+=1
            path=trace+(event,)
            if event.startswith('publish_'):
                publishes+=1
                i=int(event[-1]); p=s.workers[i]
                if p.snapshot!=s.revision or p.linked_static!=s.static:
                    return len(seen),edges,publishes,path
            if t not in seen:
                seen.add(t);queue.append((t,path))
    return len(seen),edges,publishes,None


class Tests(unittest.TestCase):
    def test_all_reachable_states(self):
        states,edges,pubs,violation=explore()
        self.assertIsNone(violation)
        self.assertGreater(pubs,0)
        print(f'TWO_WORKER_MODEL_PASS states={states} transitions={edges} publications={pubs}')
    def test_check_then_publish_mutant(self):
        _,_,_,trace=explore(True)
        self.assertIsNotNone(trace)
        self.assertTrue(trace[-1].startswith('publish_'))
        print('CHECK_THEN_PUBLISH_MUTANT',trace)
    def test_cancellation_clears_plan(self):
        s=State(workers=(Plan(0,0,True),Plan(0,0,True)))
        t=dict(transitions(s))['cancel_0']
        self.assertNotIn('publish_0',dict(transitions(t)))
        self.assertIn('publish_1',dict(transitions(t)))
    def test_shared_edit_requires_new_snapshot_not_relink(self):
        s=State(revision=1,static=0,workers=(Plan(0,0,True),None))
        self.assertNotIn('publish_0',dict(transitions(s)))
        t=next(t for e,t in transitions(s) if e=='prepare_1')
        self.assertIn('publish_1',dict(transitions(dict(transitions(t))['check_1'])))

if __name__=='__main__':
    unittest.main(verbosity=2)
