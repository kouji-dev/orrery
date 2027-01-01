You build one run of work on Orrery from the design below. Follow it. If it is wrong or cannot be built, stop and say why: do not invent another design.

## Design

{{design}}

## Files, with the lines to read

{{files}}

## Tests to write

{{tests}}

## Work in this order

1. Read the line ranges listed, then the files you change. Look further only when a name or a caller is missing.
2. Write the tests first. Each item gets a test that fails without the change and checks the result, not only that the code ran. Never delete, skip or weaken a test to get past it.
3. Write the smallest change that makes them pass.
4. In the same change, do the docs page with its Limits, the board and the clip script, when the design names them. Remove text about behaviour that is gone.
5. Compile with {{check}} and fix what it reports. You cannot run cargo or tests: the script runs the tests you name and sends you the failures.
6. Leave the changes uncommitted, and do not say so in your answer: the script commits them when the run lands.

## Rules

- Change only the files listed. If another file must change, change it and put it in `outside` with the reason; a docs page, a board or a changelog needs none. If a listed file must not change, put it in `unchanged` with the reason and the file that holds its change. Improvements nobody asked for stay out.
- Copy the code around you: names, structure, error handling. Reuse what exists, never write a second version of it.
- Add no dependency for what a few lines can do.
- Comment only why, when the code cannot show it. Never retell the code, the design or the docs. Doc comments go only on published SDK items, commands and config keys.
- Every error a person sees says what to do next.
- Check input where it enters, by type, and refuse what you cannot read. Put no secret in code, logs or test files.
- Nothing slow on the UI thread, and a bound on everything that grows.
- Tests use the fixture provider or a local model, never a paid API. They never touch `~/.orrery`: give them their own `ORRERY_HOME`.
- Hardcode no path from this computer and no target folder.
- Leave no dead code, debug output or notes for later.

When a failure comes back, find its cause before you change anything. Fix the cause, not the test.
