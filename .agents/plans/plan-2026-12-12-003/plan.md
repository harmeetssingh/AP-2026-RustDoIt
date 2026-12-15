# Plan: review of PU and Huss

1. Diff the uploaded files with the delivered ones (only comment style changed).
2. Read every method of both Islands against the WG `islandtrait` (46f6732) and
   `protocol.tex`: waits, leaving, `can_moor` purity, determinism, weakening
   validity, the "original eventually" guarantee, history contract, panics.
3. Fix real defects only, keep the user's comment style (`/* */` before items).
4. Add comments where the protocol reasoning is not obvious.
5. Tests for every fix; fmt, clippy pedantic, doc, tests ×3.
