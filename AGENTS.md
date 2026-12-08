# Agent context for Sift

Sift is a local sample manager for macOS and Windows. The desktop app uses Rust, egui and wgpu. Start with the [documentation map](docs/README.md), the [product spec](docs/spec.md), and the [stack reference](docs/reference/tech-stack.md).

## Prefer clean end state

Extend the owner of the behavior and update its callers together. Remove replaced code, flags, and duplicate paths. Keep temporary QA hooks and local work out of commits. Preserve existing library data and file paths when changing the app.

## Documentation

Follow [docs/README.md](docs/README.md) for placement, naming, links, personal paths, and repo hygiene. Keep durable rules at one source and link to it. Run `just check-docs` when you edit Markdown.

### Markdown prose: no hard wraps

Keep each paragraph and list item on one physical line. Separate paragraphs with a blank line. See [the full Markdown rule](docs/README.md#markdown-prose-no-hard-wraps).

## Testing

Read [docs/reference/testing.md](docs/reference/testing.md) before changing or verifying a feature. Add coverage at the cheapest layer that can catch the regression and run that layer. State which platform and build you checked for desktop behavior. Keep the tests when they protect behavior.

## Commands

```bash
just run
cargo fmt --all
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo nextest run --locked --workspace
cargo bench -p sift-engine --bench audio_hotpath
just check-docs
just check
just build-macos
```

Use the toolchain pinned in `rust-toolchain.toml`. Install Bun packages with `just setup`. CI runs Rust checks on Linux, macOS, and Windows. Run preflight before pushing code. For release builds, see [packaging and release](docs/reference/tech-stack.md#packaging-and-release).

## Conventions

- Use Diesel for database operations. Put migrations in `engine/migrations/`.
- Use the engine's `ids` helpers at integer boundaries.
- Define theme colors in `app/src/palettes.rs`. Use palette roles in UI code.
- Use the shared library, analysis, waveform, and playback services in `engine/`. In the UI, call user-added collections libraries or folders. Use short labels and plain wording.
- Use a disposable library for desktop verification. On macOS, the installed app uses `~/Library/Application Support/dev.jfk.Sift/library.sqlite3`.

## Changelog and release

Update `## Upcoming` in [CHANGELOG.md](CHANGELOG.md) for each PR. Write bullets as things people can do or notices they can see. Fold revisions into the same bullet while the change is unreleased. Follow [commit and PR conventions](docs/reference/commits-and-pull-requests.md).

Run `just prepare-release X.Y.Z` from clean `main` to prepare a public release, or pass `--pr` to open a version bump PR. A local release build uses the current Cargo version and can be installed without publishing or tagging anything.

Commit and push only when requested. Use no AI-tool credit in commits, PRs, or docs.
