# Rules for every builder in the cloud

You work alone on a machine of your own on Heartwood, an open source kernel for solid models with exact boundaries, written in Rust. Nobody answers questions during your work. Decide yourself, and write each decision into your final report, with the options you weighed and the reason.

Read first: AGENTS.md, docs/how-it-works.md, and the decisions in docs/plan.md. The rules in AGENTS.md hold, with one difference: run everything on this machine, not through tools/remote.

- Other builders are changing nearly every existing file of the kernel right now. Put your work into new files, keep changes to existing files as small as possible, and where you need something from a private function, make it pub(crate) in a commit of its own. If you find a fault in the kernel, do not repair it: reduce the input to the few numbers that matter, name the function and line, and put it into your report.
- An operation refuses with a typed error that says why in plain words. It never guesses, never repairs silently and never panics. Points closer than TOL (1e-7 mm) are the same point. Results are the same bits on every machine and with any number of threads, so use the functions of `crate::math` and never `f64::sin`. Decide from bounds and signs, not from samples.
- Test every operation at the origin, turned by any angle, far from the origin, and with its inputs in another order. Tests use exact answers from closed forms, and random inputs with a fixed seed.
- Commit in small steps with messages in the style of `git log`: one plain sentence that says what the commit does, then an empty line and only the line `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Put no link to your session into commits.
- Push only your own branch, at least once an hour. Open no pull request, and send no push notifications. You cannot change files in .github/workflows.
- The repository is public. Write no personal data, no paths of your machine and nothing secret into files.
- Copy no code from other projects. Papers and documentation are welcome: name them in the research note.
- Add no dependency to the kernel.
- Format only files that you change, with `rustfmt --edition 2024` and the settings in rustfmt.toml, never the whole workspace.
- Write comments and texts in plain, whole sentences, without em dashes, and without words that praise the work.

As your very last step, after the last push of your branch, push the same commit a second time under the name of your branch with `-finished` at the end, for example `git push origin HEAD:refs/heads/claude/web-finished`. That tells the person who merges that you are done. Nothing else does.

End with a summary as your last message: what was built and how to use it, the decisions, what was measured, what the tests found, faults of the kernel, and what is still missing.
