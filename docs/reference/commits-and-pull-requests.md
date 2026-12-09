# Commits and pull requests

How to title commits and pull requests in this repo. Use [CHANGELOG.md](../../CHANGELOG.md) to track individual changes before release. Write the list users see in [RELEASE_NOTES.md](../../RELEASE_NOTES.md) when preparing the release.

## Workflow

Default branch is `main`. Land work by pushing to `main` or opening a pull request against `main`. Topic branches are optional. Use any clear name (`fix/…`, `feat/…`, or a short description).

This repo has no `develop` trunk and no required `feature/` / `release/` / `hotfix/` branch naming.

Before a release, add an `## X.Y.Z` heading to [RELEASE_NOTES.md](../../RELEASE_NOTES.md). Follow it with one or two sentences about the changes users are most likely to care about. Then use `## Features`, `## Changes`, and `## Fixes`, in that order. Leave out sections with no relevant entries. Write each bullet as a short sentence about what users can do, what works differently, or what problem was fixed. Combine related PRs and include any upgrade steps users need. Keep tooling and CI details in the changelog.

Before writing the first draft, read the two most recent published entries in [RELEASE_NOTES.md](../../RELEASE_NOTES.md). Use them as examples for the opening, tone, and level of detail. Follow the developer’s writing rules when available, check each claim against what will ship, and run `/humanize` or its checks. Give the developer the draft to edit.

After the developer edits the notes, fix grammar, spelling, and missing words if needed. Compare the draft with what will ship. Point out inaccurate or misleading claims, any missing features, changes, or fixes that users would notice, and any wording suggestions separately. The developer has the final say on wording and what to include. Wait for their approval before preparing or publishing the release.

After review, run `just prepare-release X.Y.Z` from `main`. The script can commit your edits to `RELEASE_NOTES.md` along with the version bump and the changelog rollover. With `--pr`, the script opens a `chore/release-X.Y.Z` branch and a PR into `main`. See [packaging and release](tech-stack.md#packaging-and-release) for what the release publishes.

## Title shape (commits and PRs)

Same Conventional Commits form for both:

```text
<type>(optional-scope): <imperative summary>
```

- Lowercase after the colon. Keep the summary without a final `.`
- Imperative verb: add, fix, or remove. Not added or adds.
- Add a scope when it helps (see [Scopes](#scopes)).
- Breaking change: `feat(library)!: ...` or a `BREAKING CHANGE:` footer.
- One line. Say what changed. Skip sales language.

## Types

Prefer these (commitizen / semantic PR style). Do not use `build`. `release` is for PR titles only, not commits:

| Type | Use for | Commits | PRs |
| --- | --- | --- | --- |
| `feat` | New feature | yes | yes |
| `fix` | Bug fix | yes | yes |
| `docs` | Docs only | yes | yes |
| `style` | Formatting or whitespace only | yes | yes |
| `refactor` | Neither fix nor feature | yes | yes |
| `perf` | Performance | yes | yes |
| `test` | Tests | yes | yes |
| `ci` | CI config or scripts | yes | yes |
| `chore` | Tooling, deps, other non-src/test | yes | yes |
| `revert` | Revert a prior commit | yes | yes |
| `release` | Version bump / release PR into `main` | no | yes |

Examples: `feat(ui): make Graphite the default theme`, `fix(library): keep tags when folders move outside Sift`, `feat(ci): ship Intel Mac builds alongside Apple Silicon`, `chore: prepare release 0.6.0`, `release: 0.6.0`.

Commit body only when it helps (why or caveats). Short paragraph or bullets.

## Scopes

Optional. Use when one area clearly owns the change. Common scopes in this repo:

| Scope | Area |
| --- | --- |
| `ui` | Chrome, themes, dialogs, menus, toasts, transport chrome |
| `library` | Sample library, folders, index, watch, undo of sample metadata |
| `audio` | Playback, convert, devices |
| `wave` | Waveforms and peakfiles |
| `analyze` | Analysis queue, BPM/key/type detection |
| `search` | Omni search and filters |
| `detail` | Detail pane |
| `sidebar` | Folder sidebar |
| `table` | Sample table / columns |
| `settings` | Preferences |
| `app` | App shell, updates, installers, icons |
| `macos` / `windows` | Platform-specific |
| `i18n` | Locales and terminology |
| `docs` | Documentation |
| `ci` | GitHub Actions and release tooling |

Skip the scope when the change spans several areas and no single one fits (`fix: harden library integrity, playback, and UI`).

## Pull request body

Use the GitHub PR template (`.github/pull_request_template.md`). Shape:

```markdown
## Description

This PR <one clear sentence starting with "This PR">.

### Changes

- <concrete change>
- <concrete change>

### Notes

<Only when reviewers need extra context. Omit the heading when empty.>
```

Rules:

1. Open `## Description` with one or two sentences that start with `This PR`.
2. `### Changes`: verb-first bullets (Add, Fix, Remove, Update, Move). One change per line. State what changed, not why.
3. Do not add a Test plan section unless the author asked for one.
4. `### Notes` only for risks, follow-ups, intentional omissions, or merge caveats. Drop the section when empty.
5. End with a standalone `Closes #N` line when there is a GitHub issue. No punctuation on that line. Omit it when there is no ticket.
6. Do not add AI-tool credit in the title, body, commits, or comments.
7. Run `/humanize` (or match that skill) on the title and body before you open or update the PR.

## Before you open

1. Run `just check` before pushing code, docs, or CI changes.
2. Update `CHANGELOG.md` → `## Upcoming` for each PR. Write one or two lines about what changed. Include tooling and CI work when applicable. When a PR revises an unreleased change, update its existing entry. CI checks that Upcoming changed compared with the PR base (`tool/check_changelog_pr.sh`).
3. Prefer one clear change per PR when practical.

## Voice

Plain and dry. Open with what the PR does. Prefer periods and commas over dashes. Keep nouns concrete and voice active. Leave out hype and contrast runways.
