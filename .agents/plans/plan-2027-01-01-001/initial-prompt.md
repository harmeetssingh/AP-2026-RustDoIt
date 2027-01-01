improve the comments in ship/src/crew/gunner.rs and write the tests.
before read in detail gunner.rs lookout.rs memory/state.rs and the tests in navigator.rs

for the comments do
a doc comment on propose that says when it shoots
dont change the code only the comments

the tests:
in a mod tests at the bottom like the other files
use test_utils for the map and the memory
small map radius 4 one island we are moored next to it and waiting

it shoots a still rival with hull <= bombard_damage
no shot if hull unknown or too high
no shot if we see the rival for the first time
no shot if we are not waiting
no shot if the rival is out of range
more targets it picks lowest hull then lowest id

call propose 2 times when it needs last round

cargo fmt and clippy pedantic must pass

do not commit the changes
