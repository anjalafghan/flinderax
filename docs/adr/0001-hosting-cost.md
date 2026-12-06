# ADR-0001: Cut what joy costs to run

**Status:** Accepted
**Date:** 2026-12-04
**Deciders:** Anjal

## Context

joy is one Fly app (`joy`, region `sin`) serving two people. Read from `fly` on 2026-12-04:

| What                                         | State                                                    | Rough monthly cost (Fly list price) |
| -------------------------------------------- | -------------------------------------------------------- | ----------------------------------- |
| Machine `joy`, shared-cpu-1x / 256 MB        | `auto_stop_machines = 'suspend'`; suspends between uses  | under $2 (about $1.94 if never asleep) |
| Volume `joy_data`, 1 GB                      | attached, encrypted                                      | about $0.15                         |
| IPs: dedicated IPv6 + shared IPv4            | no dedicated IPv4                                        | $0                                  |
| **App `fly-builder-little-breeze-5333`**     | Fly's remote builder, stopped, **50 GB volume** kept     | **about $7.50**                     |
| Builder machine, shared-cpu-8x / 8 GB        | billed per second only while compiling (~35 min a build) | a few cents per build               |
| GitHub Actions (CI, Notify, Dependabot)      | public repo                                              | $0                                  |
| Open-Meteo weather, Web Push                 | free APIs                                                | $0                                  |

The app itself is already lean: it sleeps, it is the smallest size, and it has no paid outside APIs.
**About 75–80% of the bill is the remote builder's leftover 50 GB disk**, which the normal release
does not use: `bun run release` cross-compiles on the Mac with cargo-zigbuild and builds a copy-only
image with local Docker (`--local-only`; the latest log confirms it). The builder was last used on
2026-11-27, either from a manual `fly deploy --depot=false` from source or from a release while
Docker was not running. In that case `release.sh` falls back to `--remote-only`. Docker is not running
right now, so the next release would wake the builder again.

`joy-jar` (the redirect app) no longer exists on Fly. Comments in `fly.toml` and
`deploy/redirect/` still describe it as live.

## Decision

Stop paying for a build machine we don't need. Delete the builder app, and make the release
never fall back to it silently. Leave the running app as it is.

## Options considered

### A: Delete the builder app and make release require local Docker (recommended)

| Dimension   | Assessment                                                    |
| ----------- | ------------------------------------------------------------- |
| Complexity  | Low: one `fly apps destroy`, and change a few lines in `release.sh` |
| Cost        | Saves about $7.50/month, about 80% of the bill                |
| Scalability | No effect                                                     |
| Familiarity | Already the normal path                                       |

**Pros:** Biggest saving for the least work. Deploys stay fast (minutes, not about 35).
**Cons:** Releasing needs Docker Desktop (or OrbStack/colima) running on the Mac. A manual
`fly deploy` from source recreates the builder and its 50 GB disk, so delete it again afterwards.

### B: Keep remote builds, but use Depot (`fly deploy --depot`)

| Dimension   | Assessment                                                     |
| ----------- | -------------------------------------------------------------- |
| Complexity  | Low                                                            |
| Cost        | No 50 GB disk on our account; check Depot's current pricing on Fly |
| Familiarity | `--depot=false` was chosen on purpose; the reason isn't written down |

**Pros:** Works without local Docker.
**Cons:** It undoes a choice someone made deliberately. Find out why first.

### C: Shrink the running app further

Options include dropping the Bun MCP sidecar, using `stop` instead of `suspend`, or making the volume smaller.

**Cons:** Saves cents at most. 1 GB is already the smallest volume. `stop` means cold starts.
The machine already sleeps. **Not worth it.**

### D: Move off Fly (Cloudflare, a home server, an Oracle free tier)

**Cons:** A full migration of a SQLite-on-volume app with signed links, push and backups, all to
save about $2/month once A is done. **Not worth it.**

## Trade-off analysis

Once the builder is gone, joy costs about $2/month, and almost all of that is a machine that is
already sleeping. Everything else on the list trades real effort or user-facing latency for cents.
The only ongoing risk is the builder coming back by accident, so the release script should fail
loudly instead of falling back to a remote build.

## Consequences

- The bill drops from about $9–10/month to about $2/month (check the next Fly invoice).
- `bun run release` stops with a clear message when Docker isn't running, rather than deploying through a remote build.
- Any manual from-source `fly deploy` recreates the builder. Run `fly apps list` afterwards.

## Action items

1. [x] `fly apps destroy fly-builder-little-breeze-5333`. This drops only build cache and Fly recreates the app on demand.
2. [x] In `scripts/release.sh`, replace the `--remote-only` fallback with an error ("start Docker, then rerun").
3. [x] Remove the stale `joy-jar` wording from `fly.toml` and `deploy/redirect/fly.toml`. Delete `deploy/redirect/` if the redirect is gone for good.
4. [ ] Optional: delete or fix `.github/workflows/fly-deploy.yml`. It has run 32 times this month, and it does not deploy (finding O2 in `findings_s_tier.md`). It is free, but it is noise.
5. [ ] Check the December invoice against these figures.
