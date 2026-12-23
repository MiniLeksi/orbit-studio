# Orbit Studio

Light Windows 10 top bar, floating dock and tray pill in one Rust program

<!-- Only rules that change what an agent does belong here (under 200 lines).
     No file maps, stack tours or framework defaults: the code is read fresh. -->

## Read first
- `HANDOFF.md`: always, at session start. It says where the work stands.
- The active intent's `plan.md` (`intents/I-NNN-*/`): before building.
- `docs/how-to/troubleshooting/` (if present): on any error or failing check, before investigating.
- `GLOSSARY.md`: when naming a domain concept. Use its terms, not the `_Avoid_` ones.
- `docs/adr/` (if present): before changing anything an ADR covers.

## Commands
- `powershell -ExecutionPolicy Bypass -File scripts/check.ps1`: format, lint, test and build.
- `powershell -ExecutionPolicy Bypass -File scripts/install.ps1`: installs the build and starts it. The owner runs it in their own terminal: folders and registry entries made from the Claude app may be visible only to that app.

## Workflow: intent → spec → plan → code
- New work starts as `intents/I-NNN-<kebab>/intent.md`. The owner accepts it before any spec is written.
- `spec.md` (requirements with IDs + design + flagged concerns): the owner approves it before planning.
- `plan.md` (from plan mode; each task names its test and the requirement IDs it covers): the owner approves it before code.
- A PR links its intent and plan. The diff should match `plan.md`; when it can't, update `plan.md` first.

## Write-back rule: nothing concluded in a chat gets lost
Write each conclusion, **in the same turn**, into the one document where that kind of fact lives.
No transcripts and no duplicates: link to the home instead.
**The repository is public.** Never quote the owner's messages or stay close to their wording, in documents, commit messages, issues or PRs. Write the decision or finding in neutral words of your own, and leave out personal details and screenshots.

| Concluded | Home |
|---|---|
| Hard-to-reverse, surprising decision with a real trade-off | new `docs/adr/NNNN-*.md` |
| Decision inside a feature | that intent's `spec.md` or `plan.md` |
| Change to what we build or why | `intent.md`, or a new intent |
| Domain term | `GLOSSARY.md` |
| How the system works now | `docs/reference/*` |
| Why it is designed this way (below the ADR bar) | `docs/explanation/*` |
| Repeatable procedure | `docs/how-to/*` |
| Rule for how agents work here | this file, or `.claude/rules/<scope>.md` if it is path-specific |
| Non-obvious problem and its fix | `docs/how-to/troubleshooting/<area>.md` |
| What shipped | one line in `CHANGELOG.md`: `- **<domain>:** … ([I-NNN](…))` |
| Open question / next action | the intent's Open questions / a task in `plan.md`; otherwise `HANDOFF.md` |
| Unscheduled idea | "Parked" in `intents/README.md` |
| Where we stand | `HANDOFF.md` (rewrite it; don't append) |

New document: copy its template from `docs/_templates/` (index: `docs/README.md` → Templates); create the target folder if it doesn't exist yet.

## Troubleshooting entries are evidence, not recipes
A matching entry is a hypothesis. Run its **Confirm** check and compare **Applies when** with the current versions before you apply its fix.
If the fix is a workaround, say so. Afterwards refresh **Verified**, or mark the entry superseded/obsolete.

## Session end
Rewrite `HANDOFF.md`. Commit the doc edits together with the code they explain. No AI attribution in commits.
