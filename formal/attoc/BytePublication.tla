---- MODULE BytePublication ----
EXTENDS Naturals
VARIABLES phase, bytes, staged, synced, dest, external
vars == <<phase, bytes, staged, synced, dest, external>>
Expected == 1
Init ==
    /\ phase = "pending"
    /\ bytes = 0 /\ staged = 0 /\ synced = FALSE
    /\ dest = 0 /\ external = FALSE
Supply(b) ==
    /\ phase = "pending" /\ staged = 0 /\ b \in {1, 2}
    /\ bytes' = b
    /\ UNCHANGED <<phase, staged, synced, dest, external>>
Stage ==
    /\ phase = "pending" /\ staged = 0 /\ bytes = Expected
    /\ staged' = bytes
    /\ UNCHANGED <<phase, bytes, synced, dest, external>>
Sync ==
    /\ phase = "pending" /\ staged # 0 /\ ~synced
    /\ synced' = TRUE
    /\ UNCHANGED <<phase, bytes, staged, dest, external>>
External ==
    /\ phase = "pending" /\ dest = 0
    /\ dest' = 3 /\ external' = TRUE
    /\ UNCHANGED <<phase, bytes, staged, synced>>
Cancel ==
    /\ phase = "pending" /\ phase' = "cancelled"
    /\ UNCHANGED <<bytes, staged, synced, dest, external>>
Publish ==
    /\ phase = "pending" /\ staged # 0 /\ synced /\ dest = 0
    /\ phase' = "published" /\ dest' = staged
    /\ UNCHANGED <<bytes, staged, synced, external>>
Next == (\E b \in {1,2}: Supply(b)) \/ Stage \/ Sync \/ External \/ Cancel \/ Publish
Spec == Init /\ [][Next]_vars
TypeOK ==
    /\ phase \in {"pending","cancelled","published"}
    /\ bytes \in 0..2 /\ staged \in 0..2
    /\ synced \in BOOLEAN /\ external \in BOOLEAN /\ dest \in 0..3
PreserveExternal == external => dest = 3
VerifiedPublication == phase = "published" => (dest = Expected /\ staged = Expected /\ synced)
CancellationSafety == (phase = "cancelled" /\ ~external) => dest = 0
====
