# Plan: Guard (C1) for spec v1.5

1. Translate the v1.3 Guard to the v1.5 English names (Appendix C): `check`, `check_mail`, `Discard`.
2. Use the `SeaMap` already on `main` (`index`, `is_rock`, `is_open`, `islands_beside`, `me`, `roster`, `params`).
3. Write the contract types the Guard needs and others own (`Memory`, `ShipWelcome`, `State`,
   `Beliefs::contains`, `Tuning::rocks_forbidden`) as stubs that follow spec v1.5 §4, only to
   compile and test; they are handed to their owners, not committed by C1.
4. Tests of spec §5.9: one per table row, order Rock before AgainstWind, Hold when sunk, mail limits, proptest.
