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

Use the toolchain pinned in `rust-toolchain.toml`. Install Bun packages with `just setup`. See [testing](docs/reference/testing.md) for the CI platform rules. Run preflight before pushing code. For release builds, see [packaging and release](docs/reference/tech-stack.md#packaging-and-release).

## Conventions

- Use Diesel for database operations. Put migrations in `engine/migrations/`.
- Use the engine's `ids` helpers at integer boundaries.
- Define theme colors in `app/src/palettes.rs`. Use palette roles in UI code.
- Reuse existing components and layout patterns for buttons, settings rows, toolbars, and dialogs. Match the spacing and alignment used by neighboring controls. Put new reusable controls or styles in the shared component that owns them, such as `ChromeButton` in `app/src/chrome.rs`.
- Use the shared library, analysis, waveform, and playback services in `engine/`. In the UI, call user-added collections libraries or folders. Use short labels and plain wording.
- Use a disposable library for desktop verification. On macOS, the installed app uses `~/Library/Application Support/dev.jfk.Sift/library.sqlite3`.

## Changelog and release

Follow the [PR and release workflow](docs/reference/commits-and-pull-requests.md#workflow). Keep individual PR changes in `CHANGELOG.md`. Before drafting public release notes, [read previous releases for style](docs/reference/commits-and-pull-requests.md#workflow). A developer reviews and approves the draft before an agent runs `just prepare-release` or publishes a release. A local release build uses the current Cargo version and can be installed without publishing or tagging anything.

Commit and push only when requested. Use no AI-tool credit in commits, PRs, or docs.
