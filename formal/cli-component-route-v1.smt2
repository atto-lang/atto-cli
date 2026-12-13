; Reference only: generic extension routing, not an installer or OS proof.
(set-logic QF_LIA)
; override: 0 absent, 1 empty, 2 configured
; route: 0 reject recursion, 1 reject empty, 2 explicit, 3 managed, 4 local
(declare-const active Bool)
(declare-const override Int)
(declare-const catalog Bool)
(assert (and (<= 0 override) (<= override 2)))
(define-fun route () Int
 (ite active 0 (ite (= override 1) 1 (ite (= override 2) 2 (ite catalog 3 4)))))
; local candidate failures: 0 not found, 1 other failure, 2 child completed
(declare-const event Int)
(assert (and (<= 0 event) (<= event 2)))
(define-fun retry () Bool (and (= route 4) (= event 0)))
; normalized nonzero statuses never become successful.
(declare-const has-exit Bool)
(declare-const code Int)
(assert (and (<= (- 2147483648) code) (<= code 2147483647)))
(define-fun normalized () Int
 (ite (not has-exit) 2 (ite (= code 0) 0 (ite (< code 1) 1 (ite (> code 255) 255 code)))))
(push) (assert (and active (not (= route 0)))) (check-sat) (pop)
(push) (assert (and (not active) (= override 1) (not (= route 1)))) (check-sat) (pop)
(push) (assert (and (not active) (= override 2) (not (= route 2)))) (check-sat) (pop)
(push) (assert (and (not active) (= override 0) catalog (not (= route 3)))) (check-sat) (pop)
(push) (assert (and (not active) (= override 0) (not catalog) (not (= route 4)))) (check-sat) (pop)
(push) (assert (and retry (or (not (= route 4)) (not (= event 0))))) (check-sat) (pop)
(push) (assert (and (= route 4) (= event 0) (not retry))) (check-sat) (pop)
(push) (assert (not (= (= normalized 0) (and has-exit (= code 0))))) (check-sat) (pop)
(push) (assert (or (< normalized 0) (> normalized 255))) (check-sat) (pop)
; Reachability and non-vacuity controls.
(push) (assert (= route 2)) (check-sat) (pop)
(push) (assert (= route 3)) (check-sat) (pop)
(push) (assert retry) (check-sat) (pop)
(push) (assert (and (not has-exit) (= normalized 2))) (check-sat) (pop)
