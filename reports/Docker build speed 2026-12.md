# Faster Docker builds for joy (2026-12-05)

Scope: the full source `Dockerfile` (about 25 min) and the `bun run release` fast path (about 4 min).
Numbers come from `logs/deploys/` and this Mac (Apple silicon arm64, 12 cores; Docker Desktop with 12 CPUs, 8 GB, Rosetta on).
Nothing has been changed yet.

## Where the time goes today

### Full `Dockerfile` (fallback when cargo-zigbuild is missing, and what a fresh machine would use)

From `2026-11-25_16-19-21-foreground.log`:

| Step | Time |
| --- | --- |
| `cargo chef cook` (dependencies) | 8 min |
| `cargo build --profile deploy --bin joy` | **25 min** |
| bun installs, apt, copies | about 1.5 min |

Fly's machines are amd64, so Docker builds every stage as `linux/amd64`. On this arm64 Mac, rustc and LLVM then run
under Rosetta emulation, which is several times slower than native. The same compile done natively with
cargo-zigbuild takes **45 s** (release logs, warm deps) and about 1.5 min with cold deps. Emulation is the cause.
The Dockerfile's layout is not.

### Release fast path (prebuilt image)

From the release on 2026-11-27 19:11 (a typical run) and the one on 2026-12-04:

| Step | Typical | 2026-12-04 |
| --- | --- | --- |
| checks (cargo test, clippy, typecheck, lint, web and mcp tests) | **3.5 min** | skipped |
| web build + `cargo zigbuild` | 50–70 s | 70 s |
| Docker build (copy-only image) | about 3 s | 35 s (Dockerfile changed, so the apt layer re-ran under emulation) |
| push + Fly rollout | about 75 s | about 2 min (8 layers pushed, not 3) |

Docker is about 80 s of a typical release. **The checks are the largest single cost** (about 3.5 min), and they are not Docker.
In a normal release only 3 layers are pushed (the binary at 27 MB, `dist` at 12 MB, `mcp`). Bun and the base layers
already exist on Fly's registry and are skipped.

## Options

### Full Dockerfile

**F1. Cross-compile inside Docker on the native platform (recommended). 25 min → about 1.5–2 min cold.**
Run the Rust and web stages as `FROM --platform=$BUILDPLATFORM ...` so they run as arm64 here, and build
`--target x86_64-unknown-linux-gnu` with cargo-zigbuild. That is the same tool and target the fast path already uses.
Only the final runtime stage stays `linux/amd64`, and it only copies files and runs apt.
- Install zig and cargo-zigbuild in the chef stage, or start from `ghcr.io/rust-cross/cargo-zigbuild` (pinned).
- `cargo chef cook --target x86_64-unknown-linux-gnu --zigbuild` (cargo-chef supports `--zigbuild`) keeps the deps layer.
- The bun binary copied into the runtime must still be the amd64 build, so that stage keeps `--platform=$TARGETPLATFORM`.
  Its `bun install` takes about 1 s, so emulating it costs nothing.
- Works the same on an amd64 CI runner: there `$BUILDPLATFORM` is already amd64.
- Risk: low. The binary is byte-for-byte the kind already shipping today (zigbuild, `deploy` profile).

**F2. Add a cache mount for `target/`** (`--mount=type=cache,target=/app/target`, then `cp` the binary out).
With cargo-chef already caching deps, this mostly saves time when `Cargo.lock` changes. Worth adding with F1, small on its own.

**F3. Make one Dockerfile.** Once F1 makes the source build fast, `Dockerfile.prebuilt` and `scripts/build-prebuilt.sh`
could go, removing the "keep the two in step" duplication. The cost: a Docker cache mount is slower to keep warm than the
host's `target/`, and BuildKit cache can be wiped by `docker builder prune`. This is a maintenance win, not a speed win.
Decide after F1.

Not worth it: OrbStack instead of Docker Desktop (faster VM and file sharing, but emulation is still the cause),
sccache (one crate, one machine), and remote builders (ADR-0001 rejects them on cost).

### Release fast path

**R1. Run checks and the build at the same time (recommended). About −1 to −1.5 min.**
`cargo zigbuild` and the web build don't depend on the test results. Start them in the background while the checks run,
and deploy only if both succeed. A release with checks would drop from about 5.5 min to about 4 min.
(Both compete for CPU, so the saving is less than the full minute of build time.)

**R2. Skip checks CI has already passed for the exact commit. About −3.5 min when it applies.**
`gh run list --commit <sha> --workflow ci.yml --json conclusion` before the checks step. If CI is green for that
develop SHA, skip the local checks. This is the same idea as `--skip-checks`, but automatic and safe.

**R3. Put stable web assets in their own layer. About −7 MB per push.**
`dist/keepsakes` (4.4 MB), fonts (1.2 MB), `pdf-worker.mjs` (1.3 MB) and `og-image.png` rarely change, but they are
re-pushed with every `dist` change. COPY them first and the rest of `dist` after, and the registry then skips them.
At typical upload speeds this saves a few seconds to about 10 s.

**R4. Order runtime layers stable-first.** Move `COPY --from=mcp` (bun, 90 MB) above `COPY joy` and `COPY dist`.
Today the registry already dedupes bun when its bytes are identical, so this is insurance: if a layer's bytes ever change,
nothing after it is re-pushed for nothing.

**R5. Smaller Fly-side items:** `fly deploy --dns-checks=false` saves a few seconds (DNS for joy.fly.dev doesn't change).
The rollout itself (Fly pulling the image and waiting for `/healthz`) is about 30–40 s. That is the floor for one machine.

## Recommendation

1. **F1** first. This is the only change that touches the 25-minute problem, and it makes the from-source path safe to fall back to.
2. **R1 + R2**. These are the biggest wins for an everyday release. They are not Docker changes, but they are where the minutes are.
3. **R3 + R4** together in `Dockerfile.prebuilt` (and the main Dockerfile's runtime stage). Cheap, and seconds per release.
4. Revisit **F3** once F1 has run a few times.

Before/after timing should be measured with Docker running (it wasn't today): a cold `docker build --platform linux/amd64 .`,
then a warm rebuild after touching one `src/` file.
