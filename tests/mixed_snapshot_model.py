#!/usr/bin/env python3
"""Bounded synthetic build snapshot model; not a compiler or deployment implementation."""
from collections import deque
from dataclasses import dataclass, replace
import unittest

MAX_REVISION = 2

@dataclass(frozen=True)
class State:
    static: int = 0
    shared: int = 0
    linked_static: int = 0
    plan: tuple | None = None


def transitions(s, mutant=None):
    if s.static < MAX_REVISION:
        yield 'update_static', replace(s, static=s.static+1)
    if s.shared < MAX_REVISION:
        yield 'update_shared', replace(s, shared=s.shared+1)
    if s.plan is None:
        yield 'prepare', replace(s, plan=(s.static,s.shared))
    else:
        yield 'cancel', replace(s, plan=None)
        yield 'relink', replace(s, linked_static=s.plan[0])
        snapshot_current = s.plan == (s.static,s.shared)
        static_current = s.linked_static == s.plan[0]
        if (snapshot_current or mutant=='ignore_snapshot') and (static_current or mutant=='ignore_static'):
            yield 'publish', replace(s, plan=None)


def explore(mutant=None):
    start=State()
    seen={start}
    queue=deque([(start,())])
    counts={'states':0,'transitions':0,'publications':0}
    while queue:
        s,trace=queue.popleft()
        counts['states']+=1
        for event,t in transitions(s,mutant):
            counts['transitions']+=1
            path=trace+(event,)
            if event=='publish':
                counts['publications']+=1
                # Independent observable oracle: the proposed release must target
                # the current snapshot, and the embedded static revision must match it.
                # The shared revision is assumed immutable for a fresh execution.
                if s.plan!=(s.static,s.shared) or s.linked_static!=s.static:
                    return counts,path
            if t not in seen:
                seen.add(t)
                queue.append((t,path))
    return counts,None


class Tests(unittest.TestCase):
    def test_complete_reachable_model(self):
        counts,violation=explore()
        self.assertIsNone(violation)
        self.assertGreater(counts['publications'],0)
        print('MIXED_SNAPSHOT_MODEL_PASS',counts)

    def test_stale_snapshot_control(self):
        _,violation=explore('ignore_snapshot')
        self.assertIsNotNone(violation)
        self.assertEqual(violation[-1],'publish')
        print('STALE_SNAPSHOT_CONTROL',violation)

    def test_static_relink_control(self):
        _,violation=explore('ignore_static')
        self.assertIsNotNone(violation)
        self.assertEqual(violation[-1],'publish')
        print('STALE_STATIC_CONTROL',violation)

    def test_shared_update_does_not_require_static_relink(self):
        s=State(shared=1,plan=(0,1))
        self.assertIn('publish',dict(transitions(s)))
        s=State(static=1,plan=(1,0))
        self.assertNotIn('publish',dict(transitions(s)))
        s=dict(transitions(s))['relink']
        self.assertIn('publish',dict(transitions(s)))


if __name__=='__main__':
    unittest.main(verbosity=2)
