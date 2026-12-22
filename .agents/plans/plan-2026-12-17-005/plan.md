# Plan: Captain::order takes &Memory<T> (D4, spec v1.5 §5.6)
1. `crew/captain.rs`: `order(&mut self, mem: &Memory<T>, proposals)`, as §5.6 writes it; the algorithm does not change.
2. `brain.rs`: the one call becomes `self.captain.order(&self.mem, proposals)`.
3. Captain tests build a `Memory` with `test_utils::memory` instead of a bare map.
