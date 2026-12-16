//! Digging: in which order to try the last candidate cells

///Compute the best visiting order for `k` candidate cells (`k<=3`) given travel times
///`from_here` (`from_here[j]`=rounds from current cell to `j`) and pairwise travel
///times `between` (`between[i][j]`=rounds from `i` to `j`).
#[must_use]
pub fn best_order(from_here: &[u32], between: &[Vec<u32>]) -> (Vec<usize>, u32) {
    let k = from_here.len();
    //Base case
    if k == 0 {
        return (Vec::new(), 0);
    }

    //List of all the possible orders
    let mut all_orders: Vec<Vec<usize>> = Vec::new();
    match k {
        //Only 1 cell so only 1 order
        1 => all_orders.push(vec![0]),
        //Two possible orders
        2 => {
            all_orders.push(vec![0, 1]);
            all_orders.push(vec![1, 0]);
        }
        //6 possible orders
        3 => {
            //Generated in lexicographical order
            for a in 0..3 {
                for b in 0..3 {
                    for c in 0..3 {
                        if a != b && b != c && a != c {
                            all_orders.push(vec![a, b, c]);
                        }
                    }
                }
            }
        }
        _ => {
            //Iterative fallback for k>3
            all_orders.push(Vec::new());
            for _step in 0..k {
                let mut next_orders = Vec::new();
                //for every prefix add the index we did't used
                for prefix in &all_orders {
                    for i in 0..k {
                        if !prefix.contains(&i) {
                            let mut extended = prefix.clone();
                            extended.push(i);
                            next_orders.push(extended);
                        }
                    }
                }
                all_orders = next_orders;
            }
        }
    }
    //Best order
    let mut best_perm = all_orders.first().cloned().unwrap_or_default();
    let mut best_score = (u32::MAX, u32::MAX);

    //Calculate which is the best order
    for x in all_orders {
        let score = evaluate_order(&x, from_here, between);
        if score < best_score || (score == best_score && x < best_perm) {
            best_score = score;
            best_perm = x;
        }
    }

    (best_perm, best_score.1)
}

///Evaluate every single order
fn evaluate_order(order: &[usize], from_here: &[u32], between: &[Vec<u32>]) -> (u32, u32) {
    //how many cells are unreachable
    let mut unreachable_steps = 0_u32;
    //T_1+...+T_k of rounds where a cell is discovered
    let mut total_sum = 0_u32;
    //time gone
    let mut elapsed = 0_u32;
    //index of the prev cell
    let mut prev_cell: Option<usize> = None;

    for &curr in order {
        //calculate the number of round to reach that cell
        let travel = match prev_cell {
            //first step
            None => from_here.get(curr).copied().unwrap_or(u32::MAX),
            Some(prev) => {
                //next step
                if let Some(row) = between.get(prev) {
                    row.get(curr).copied().unwrap_or(u32::MAX)
                } else {
                    u32::MAX
                }
            }
        };
        //if the cell is not reachable increment the counter
        if travel == u32::MAX || elapsed == u32::MAX {
            unreachable_steps = unreachable_steps.saturating_add(1);
        }

        //time
        elapsed = elapsed.saturating_add(travel).saturating_add(1);
        //add the round T_j of this cell
        total_sum = total_sum.saturating_add(elapsed);
        prev_cell = Some(curr);
    }

    (unreachable_steps, total_sum)
}

///Test generati dall'IA. Prompt "generami i test"
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn empty_and_single_candidate() {
        assert_eq!(best_order(&[], &[]), (Vec::new(), 0));
        assert_eq!(best_order(&[4], &[vec![0]]), (vec![0], 5));
    }

    #[test]
    fn unreachable_candidate_goes_last_without_overflow() {
        let from_here = [2, u32::MAX, 1];
        let between = vec![vec![0, u32::MAX, 3], vec![u32::MAX, 0, u32::MAX], vec![2, u32::MAX, 0]];
        let (order, sum) = best_order(&from_here, &between);
        // Candidate 1 (u32::MAX) goes last; between [0, 2, 1] and [2, 0, 1],
        // both saturate to u32::MAX so lexicographical tie-break picks [0, 2, 1].
        assert_eq!(order, vec![0, 2, 1]);
        assert_eq!(sum, u32::MAX);
    }

    #[test]
    fn tie_breaks_lexicographically() {
        let from_here = [1, 1];
        let between = vec![vec![0, 2], vec![2, 0]];
        let (order, sum) = best_order(&from_here, &between);
        assert_eq!(order, vec![0, 1]);
        assert_eq!(sum, 7);
    }

    fn brute_force(from_here: &[u32], between: &[Vec<u32>]) -> (Vec<usize>, u32) {
        let k = from_here.len();
        if k == 0 {
            return (Vec::new(), 0);
        }
        let mut all = Vec::new();
        match k {
            1 => all.push(vec![0]),
            2 => {
                all.push(vec![0, 1]);
                all.push(vec![1, 0]);
            }
            3 => {
                for a in 0..3 {
                    for b in 0..3 {
                        for c in 0..3 {
                            if a != b && b != c && a != c {
                                all.push(vec![a, b, c]);
                            }
                        }
                    }
                }
            }
            _ => unreachable!(),
        }
        all.sort();
        let mut best_p = Vec::new();
        let mut best_s = (u32::MAX, u32::MAX);
        for p in all {
            let s = evaluate_order(&p, from_here, between);
            if s < best_s || best_p.is_empty() {
                best_s = s;
                best_p = p;
            }
        }
        (best_p, best_s.1)
    }

    proptest! {
        #[test]
        fn matches_brute_force_up_to_three(
            k in 0_usize..=3,
            f0 in 0_u32..50,
            f1 in 0_u32..50,
            f2 in 0_u32..50,
            b01 in 0_u32..50,
            b02 in 0_u32..50,
            b10 in 0_u32..50,
            b12 in 0_u32..50,
            b20 in 0_u32..50,
            b21 in 0_u32..50,
        ) {
            let full_from = [f0, f1, f2];
            let full_between = [
                [0, b01, b02],
                [b10, 0, b12],
                [b20, b21, 0],
            ];
            let from_here = &full_from[..k];
            let between: Vec<Vec<u32>> = (0..k)
                .map(|i| full_between[i][..k].to_vec())
                .collect();

            prop_assert_eq!(best_order(from_here, &between), brute_force(from_here, &between));
        }
    }
}
