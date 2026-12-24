# Break the code on purpose, and write the tests that were missing

The tests of a kernel are worth as much as the faults they notice. Your message names the files that are yours, the branch to start from, and the branch to push. You change no code of the kernel for good. You only add new test files.

1. Read your files and list every decision in them: each comparison, each bound, each early return, each constant, each sign, each case of a `match`, each check that leads to an error.
2. Put one fault at a time into the code, the way a person makes a mistake: the wrong sign, `<` for `<=`, a bound ten times too large or too small, a forgotten case, two arguments swapped, a check that always says yes or never does, a cache that is not cleared, the first of two solutions instead of the nearer one. Start with those whose fault gives a wrong solid without an error. Do at least 150 of them. Write a script that applies a fault, builds with `--profile quick`, runs the tests that could notice it with a limit on the time, and takes the fault out again. Keep the script and the list of faults out of the commits, but describe them in the report.
3. For each fault that no test notices, find out which of the three it is:
   - A test is missing. Write it, as small as it can be, with an answer from a closed form or from a judge that shares no code with the kernel. It has to fail with the fault and pass without it. Check both.
   - Another check catches the same inputs. Say which one, so that one of the two can go. Prove it with an argument, not with the absence of a counterexample.
   - The code cannot be reached. Say why.
4. While you look for an input that shows a fault, you will find inputs that fail without any fault. Those are the most valuable results. Reduce each one to a few plain numbers, mark the test `#[ignore = "what is wrong"]`, and name the function and the line.
5. Keep the tests fast: all of your new files together may take 20 seconds with the quick profile on 4 cores.

Put the tests into new files, crates/<crate>/tests/<name of your message>.rs or a few of them by topic. Your report is docs/research/break-<name>.md: how many faults, how many were noticed before and after, the table of those that no test noticed with what each one was, the checks that can go, and the inputs that fail, in the order of the damage they do.
