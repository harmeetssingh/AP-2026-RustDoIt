# Mother-in-law

She gives you the full Clue and the gossip, but don't walk out while she is talking.

- **One ship at a time:** while a ship is still listening, new ships find no berth. Ships that
  already have the full Clue can always come back.
- **Stay till the end:** after `round_cap / 32` rounds you get the full Clue. In the second half of
  the wait she may give a vague one.
- **The gossip:** she tells you who else moored here and when, as long as she isn't angry with you.
- **Leave early and she gets angry:** she bans you for a few rounds, your next wait is longer, and
  you get no gossip. Each walkout makes it worse, up to 3 anger levels.
- **She calms down:** her anger drops one level every `round_cap / 4` rounds.

With the default 200 rounds: the wait is 6 rounds, plus 4 per anger level, the ban is 4, and her
anger drops every 50.

## Tests

```sh
cargo test -p rustdoit-tommasocattelan-mother-in-law
```
