//! The captain: applies the Code and puts proposals in line

use crate::crew::{Proposal, Rule};
use crate::memory::Memory;
use common::geometry::Map;

/// Puts the crew's proposals in the order of the Code, so that the Brain
/// can try them one by one with the Guard.
#[derive(Debug, Default)]
pub struct Captain {
    /// The rule of the first proposal of the last [`Captain::order`]: `None` before the
    /// first call, `Some(Rule::SafeMove)` when there was nothing but `Hold`.
    pub last: Option<Rule>,
}

impl Captain {
    /// A captain that has not ordered anything yet (`last` is `None`).
    #[must_use]
    pub fn new() -> Self {
        Self { last: None }
    }

    /// Returns `proposals` in the order the Brain tries them:
    ///
    /// 1. `nav` is the lowest cost among the `AtIsland` and `IslandTour` proposals;
    /// 2. every `Dig` that costs `nav` or more is dropped: if the island costs no more, we go
    ///    to the island;
    /// 3. a stable sort by `(rule, cost)`: on a tie the arrival order stays, so it is
    ///    deterministic;
    /// 4. [`Proposal::hold`] is always added last, and `last` records the first rule.
    ///
    /// The result is never empty. Never panics. Takes the whole `Memory`,
    /// it: no rule of the Code reads it yet, but a new one can without changing the Brain.
    pub fn order<T: Map>(&mut self, _mem: &Memory<T>, proposals: Vec<Proposal>) -> Vec<Proposal> {
        //min cost
        let mut nav_min: Option<u32> = None;
        for prop in &proposals {
            if prop.rule == Rule::AtIsland || prop.rule == Rule::IslandTour {
                nav_min = match nav_min {
                    //new prop
                    None => Some(prop.cost),
                    //take the min between the new and the old
                    Some(curr_min) => Some(curr_min.min(prop.cost)),
                }
            }
        }

        //filter the prop (discard the Dig with cost >= nav_min)
        let mut filtered = Vec::new();
        for prop in proposals {
            let drop = match nav_min {
                Some(nav) => prop.rule == Rule::Dig && prop.cost >= nav,
                None => false,
            };

            if !drop {
                filtered.push(prop);
            }
        }
        //order by rule and cost
        filtered.sort_by_key(|p| (p.rule, p.cost));

        //add hold and save in last the first rule
        filtered.push(Proposal::hold());

        if let Some(first) = filtered.first() {
            self.last = Some(first.rule);
        }

        filtered
    }
}

#[cfg(test)]
mod tests {
    //! The tests of spe: emergencies first, dig against island both ways, `Hold`
    //! always last, same proposals same order.

    use super::*;
    use crate::crew::Reason;
    use crate::test_utils;
    use common::messages::harness_prelude::Action;
    use common::shared::{IslandId, ShipId};

    fn make_proposal(action: Action, rule: Rule, cost: u32, reason: Reason) -> Proposal {
        Proposal {
            action,
            rule,
            cost,
            reason,
        }
    }

    #[test]
    fn empty_proposals_returns_only_hold() {
        let mem = test_utils::memory(test_utils::map(2, &[]), 7);
        let mut captain = Captain::new();

        let ordered = captain.order(&mem, Vec::new());

        assert_eq!(ordered.len(), 1);
        assert_eq!(ordered.first(), Some(&Proposal::hold()));
        assert_eq!(captain.last, Some(Rule::SafeMove));
    }

    #[test]
    fn emergencies_always_come_first() {
        let mem = test_utils::memory(test_utils::map(2, &[]), 7);
        let mut captain = Captain::new();

        let proposals = vec![
            make_proposal(
                Action::Hold,
                Rule::IslandTour,
                1,
                Reason::ToIsland {
                    island: IslandId(1),
                    round: 1,
                },
            ),
            make_proposal(Action::Hold, Rule::Sprint, 1, Reason::ToTreasure { round: 1 }),
            make_proposal(Action::Hold, Rule::Escape, 5, Reason::Escape { from: Some(ShipId(1)) }),
            make_proposal(
                Action::Hold,
                Rule::MooringDefence,
                4,
                Reason::MooringDefence { rival: ShipId(1) },
            ),
            make_proposal(Action::Declare, Rule::Declare, 0, Reason::TreasureCertain),
        ];

        let ordered = captain.order(&mem, proposals);
        let rules: Vec<Rule> = ordered.iter().map(|p| p.rule).collect();

        assert_eq!(
            rules,
            vec![
                Rule::Declare,
                Rule::MooringDefence,
                Rule::Escape,
                Rule::Sprint,
                Rule::IslandTour,
                Rule::SafeMove,
            ]
        );
        assert_eq!(captain.last, Some(Rule::Declare));
    }

    #[test]
    fn dig_vs_island_keeps_cheaper_dig_and_drops_more_expensive_dig() {
        let mem = test_utils::memory(test_utils::map(2, &[]), 7);
        let mut captain = Captain::new();

        // Case 1: Dig (cost 3) < IslandTour (cost 5) -> Dig is kept and comes first
        let dig = make_proposal(Action::Hold, Rule::Dig, 3, Reason::ToDig { candidates: 2 });
        let island_far = make_proposal(
            Action::Hold,
            Rule::IslandTour,
            5,
            Reason::ToIsland {
                island: IslandId(1),
                round: 5,
            },
        );

        let ordered_keep = captain.order(&mem, vec![island_far, dig]);
        let rules_keep: Vec<Rule> = ordered_keep.iter().map(|p| p.rule).collect();
        assert_eq!(rules_keep, vec![Rule::Dig, Rule::IslandTour, Rule::SafeMove]);
        assert_eq!(captain.last, Some(Rule::Dig));

        // Case 2: Dig (cost 3) >= AtIsland (cost 3) -> Dig is dropped
        let island_near = make_proposal(
            Action::Hold,
            Rule::AtIsland,
            3,
            Reason::Waiting {
                island: IslandId(1),
                left: 2,
            },
        );

        let ordered_drop = captain.order(&mem, vec![dig, island_near]);
        let rules_drop: Vec<Rule> = ordered_drop.iter().map(|p| p.rule).collect();
        assert_eq!(rules_drop, vec![Rule::AtIsland, Rule::SafeMove]);
        assert_eq!(captain.last, Some(Rule::AtIsland));
    }

    #[test]
    fn deterministic_tie_breaking_preserves_arrival_order() {
        let mem = test_utils::memory(test_utils::map(2, &[]), 7);
        let mut captain = Captain::new();

        let first = make_proposal(
            Action::Hold,
            Rule::IslandTour,
            4,
            Reason::ToIsland {
                island: IslandId(1),
                round: 4,
            },
        );
        let second = make_proposal(
            Action::Hold,
            Rule::IslandTour,
            4,
            Reason::ToIsland {
                island: IslandId(2),
                round: 4,
            },
        );

        let run_a = captain.order(&mem, vec![first, second]);
        let run_b = captain.order(&mem, vec![first, second]);

        assert_eq!(run_a, run_b);
        assert_eq!(run_a.first(), Some(&first));
        assert_eq!(run_a.get(1), Some(&second));
        assert_eq!(run_a.last(), Some(&Proposal::hold()));
        assert_eq!(captain.last, Some(Rule::IslandTour), "last is the rule of the first");
    }

    #[test]
    fn dig_is_kept_when_the_navigator_has_nothing() {
        let mem = test_utils::memory(test_utils::map(2, &[]), 7);
        let mut captain = Captain::new();
        let dig = make_proposal(Action::Hold, Rule::Dig, 9, Reason::ToDig { candidates: 3 });

        let ordered = captain.order(&mem, vec![dig]);

        assert_eq!(ordered, vec![dig, Proposal::hold()]);
        assert_eq!(captain.last, Some(Rule::Dig));
    }
}
