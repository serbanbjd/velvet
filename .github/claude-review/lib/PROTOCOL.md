# Code review protocol

Every pull request gets an automated review in two stages, run by
`.github/workflows/claude-review-run.yml`. This file is the general protocol. The project's own
focus is in `.github/claude-review/REVIEW.md` (what to look hardest at, project-specific
severity examples, extra "not findings"); where the two disagree, the project file wins.

1. **Reviewer.** A Claude session reads the PR diff and the code around it and proposes
   *candidate findings*.
2. **Validator.** A second, separate Claude session gets only the candidate findings (not
   the reviewer's reasoning), re-reads the code itself, and gives each one a verdict:
   `confirmed`, `rejected` or `uncertain`.
3. **Post.** A script (not Claude) posts only the `confirmed` findings to the PR, as one
   review with inline comments. Rejected and uncertain findings are listed, collapsed, in
   the review summary so false positives stay visible and the protocol can be tuned.
   Every run posts: a re-run after new commits with nothing new to report posts a short
   "No new findings" review, so the PR shows its latest commit was reviewed.

Neither Claude session can push, approve, request changes or comment. They read code and
return JSON; the posting script is the only thing that writes to the PR, and it only ever
submits a `COMMENT` review. A human still decides whether to merge.

Humans reviewing by hand, or a local Claude asked to "review this PR", follow the same
rules below.

## What counts as a finding

A finding is a **defect the PR introduces or makes worse**, that a reader can check
against the code. Each one needs:

- the file and line in the PR's new code,
- what is wrong, in one sentence,
- a **concrete failure scenario**: the input, user, or state, and the wrong outcome
  (crash or panic, wrong data shown or saved, saved data unreadable, secret leaked, UI
  frozen, request rejected, build or deploy broken, ...),
- the code that shows it (a short quote).

If you cannot write a concrete failure scenario, it is not a finding.

### Not findings

- Formatting, naming, import order, or anything a formatter or linter enforces.
- Taste: "consider extracting", "could be simpler", alternative designs.
- Speculation: "might be a problem if...", without showing the code path that gets there.
- Problems in code the PR does not touch and does not newly depend on. (A changed caller
  that now reaches an old bug *is* in scope.)
- Missing tests on their own. Report the bug the test would have caught, if there is one.
- Praise or summaries of what the PR does.
- Something the PR says it leaves for a later PR (or a later layer of a stack), when its
  description says so. The workflow puts the title and description in
  `.claude-review-tmp/pr.md`. In a stack, review only this layer's diff against its base.

## Severity

| Severity | Meaning | Examples |
|---|---|---|
| `blocker` | Wrong behaviour for real users on a normal path, security or privacy hole, data loss, or the build/deploy breaks. Should not merge as is. | Data saved by the last release no longer loads; an endpoint missing its auth check; panic on an empty list; a migration that fails on existing rows. |
| `major` | Real bug on a less common path, or a regression of existing behaviour, or a broken project rule that has user-visible effect. | A malformed input crashes instead of showing an error; an error swallowed instead of shown; blocking I/O on the UI thread. |
| `minor` | Correct today, but a project rule is broken or a latent bug is likely to bite soon. | `unwrap()` on a value that is currently always `Some`; leftover debug log of a request. |

The project's `REVIEW.md` may give its own examples for each level.

At most 10 findings per review, most severe first. Prefer 3 real findings over 10 weak
ones.

## Reviewer rules

1. Read the project's `.github/claude-review/REVIEW.md`, then `AGENTS.md` or `CLAUDE.md`
   (root and any under changed directories) if they exist, else the README. Project rules
   there count as review criteria.
2. Look at the whole diff (`git diff BASE...HEAD`), then open the changed files and their
   callers. Do not judge a hunk without reading the code around it.
3. For every candidate, trace the failure scenario through the actual code before
   writing it down. If a guard elsewhere prevents it, drop it.
4. Skip anything already raised in an earlier review on this PR (given to you as
   `previous findings`), unless the code changed and the issue is still there.
5. Return JSON matching the schema. `line` is a line number in the **new** version of
   the file.

## Validator rules

The validator assumes each finding is wrong until the code proves it right.

1. Treat each finding independently. Do not take the reviewer's explanation as evidence.
2. Open the file at the given line in the PR head and read enough context: the function,
   its callers, and any guard, type, middleware or constraint that could prevent the
   failure.
3. `confirmed` only if you can follow the failure scenario step by step through the
   code and it really produces the stated wrong outcome. Quote the lines that prove it.
4. `rejected` if any of these hold: the code does not do what the finding says; the
   scenario is prevented elsewhere (name where); the line is not changed by the PR and
   the PR does not newly reach it; it is style, taste or speculation; it duplicates
   another finding (keep the better one).
5. `uncertain` if confirming needs information outside the repo (production data, a
   third-party API's behaviour) or you could not trace it fully. Uncertain findings are
   not posted inline.
6. You may correct `line` (if it points at the wrong line) and `severity` (up or down)
   on a confirmed finding. Say why in `reason`.
7. Return JSON matching the schema, one verdict per finding id.

## Changing this protocol

For project-specific rules, edit `.github/claude-review/REVIEW.md`: both stages read it on every
run. If the validator keeps rejecting a kind of finding there, add it to that file's
"Not findings" rather than relying on the validator to catch it every time. For the
general rules, edit this file.
