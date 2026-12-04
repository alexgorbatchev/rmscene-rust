---
created_on: 2026-10-14 05:45
last_modified: 2026-10-14 05:45
status: current
---

# rmscene

Dependency-free Rust library for reMarkable version 6 scene parsing, construction, stroke dynamics and SVG rendering. Inherited rules are in `../AGENTS.md`.

## Commands

- Build: `just build`.
- Test, including the README example: `just test`.
- Formatting: `just fmt`.
- Clippy: `just lint`.
- Coverage: `just coverage` (requires `cargo-llvm-cov` and `llvm-tools`).
- All checks: `just check`.

## Binary contracts

- Use only the Rust standard library; keep the package free of external dependencies.
- Tag probes must restore the initial position on both mismatches and decoding errors. Every nested reader is bounded by its declared subblock; malformed lengths must never consume a sibling block.
- Preserve unknown blocks, unknown line/group value types and trailing bytes of known blocks and nested values. Retain optional-field absence, LWW timestamps, line timestamps, encoding flags and author record ordering/duplicates.
- A partial block envelope or overflowing LEB128 integer is malformed, not clean EOF. Reader and writer I/O failures must propagate; sinks can accept partial writes, so use `write_all`.
- Point version 1 occupies 24 bytes and converts floating telemetry to the version 2 integer model; other point versions use the supported 14-byte layout. Keep valid telemetry conversion and quantization explicit.
- Keep error classification typed; do not classify malformed inputs by matching error text. Error offsets refer to the original byte stream.

## Rendering contracts

- Render `<g id="highlighters">` before `<g id="pen_strokes">`. Highlighters use square caps, round joins and configurable default opacity 0.45. Shaders belong to the highlighter group.
- Extract Paper Pro colors after LEB128 tag bytes `84 01`: B, G, R, A. Missing/truncated extensions use yellow RGB 255,235,59. Native alpha 1–254 overrides fallback opacity; 0/255 select it.
- Convert hardware coordinates using 72/226 points per unit. Default dimensions are 447.874 by 595.275 points.
- Preserve stroke segmentation, shared boundary points and pressure/speed/tilt curves. Coordinates of `-1` are valid; never use coordinate values as presence sentinels.
- Brush color interpolates between white at zero intensity and its selected palette color at full intensity. Escape caller-supplied SVG attributes.
- Rendering previews stored stroke items; do not claim CRDT resolution, text layout, background reconstruction, tablet editability or live-device verification.

## Verification and boundaries

- For executable behavior changes, add or update meaningful behavioral tests and apply the coverage scope and metrics in the `programming` skill. Develop red/green, temporarily disable the implementation to verify failures, then restore and rerun.
- Keep binary decoding, nested extensions, malformed/truncated inputs, partial I/O, both point versions, palette/pen dynamics and SVG painter order covered. The synthetic Go fixtures and their provenance are in `tests/fixtures/`; do not replace golden output merely to conceal a contract regression.
- Preserve licensing and upstream attribution. Never publish releases, tags, packages or deployments without explicit authorization.
- Persist only standing project rules here, updating them in place; keep task progress and verification logs in `.tmp/`.
