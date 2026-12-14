Read and analyze the code before anything in the folder "/chart"

Improve the comments and local names in chart/src/generation.rs and chart/src/generation/tests.rs
Follow the KISS pylosophy . Dont change the logic of the code or the signatures of public things.

For the comments:
- doc comments (///) on every fn, say what the function does shortly, also add "# Errors" or "# Panics" where needed.
- add a //! comment at the top (both in generation.rs and tests.rs) , saying what this code does and who made it ( TommasoCattelan)
- fix errors or written typos
- for the tests in tests.rs add comments for each one to explain what it does

change the names of the variables where needed to make thing clearer ( longer names if needed), keep the way they are the public names (World, IslandSpec, generate, their fields).
