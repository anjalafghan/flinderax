# Rust inference options and deploy workflow for a small Fly.io axum/SQLite server (as of 2026-11-16)

## Q1: Compare ort, candle, tract, burn, linfa, smartcore, and plain-Rust scoring

### Takeaway

For tiny models (logistic/GBDT/linear taste scoring) plain Rust over exported weights is the best fit: zero deps, deterministic, tiny. If a sentence-embedding model is wanted, ort (ONNX Runtime) is the fastest CPU option by a wide margin but is still a 2.0 release candidate and ships a native C++ library; candle is pure Rust but measured far slower on MiniLM. tract is a credible pure-Rust ONNX middle path but has no published MiniLM benchmark.

### Cited Findings

- ort: latest is 2.0.0-rc.15 (2026-10-19); rc.14 2026-10-12, rc.13 2026-07-28, rc.12 2026-03-05, rc.11 2026-01-07, rc.10 2025-06-01. Still no stable 2.0.0 — [crates.io API](https://crates.io/api/v1/crates/ort). Docs.rs describes rc.13 as wrapping ONNX Runtime 1.28 — [docs.rs](https://docs.rs/crate/ort/latest). Repo shows few open issues (3) and 2.6k stars — [GitHub](https://github.com/pykeio/ort). A March 2026 blog calls rc.12 "stable/production-ready", which conflicts with the rc labelling (low-quality source) — [dasroot](https://dasroot.net/posts/2026/03/onnx-runtime-rust-ml-inference-optimization/).
- fastembed (wraps ort + HF tokenizers, sync, no Tokio dependency): v7.7.0 on 2026-11-09, very active (7.6.0 on 11-05, 7.6.1 on 11-06) — [crates.io API](https://crates.io/api/v1/crates/fastembed); [docs.rs](https://docs.rs/fastembed). Models are downloaded from the HF Hub by default — [docs.rs](https://docs.rs/crate/fastembed/latest/).
- candle: candle-core 0.11.1 (2026-10-31, ~11.9M downloads) — [crates.io API](https://crates.io/api/v1/crates/candle-core); candle-transformers 0.11.1, previous 0.11.0 on 2026-06-26 — [crates.io API](https://crates.io/api/v1/crates/candle-transformers). 21.3k stars; supports BERT/JinaBert for sentence embeddings, llama.cpp-style quantized types, WASM; claims "lightweight binaries" but publishes no measured size or cold-start numbers — [GitHub](https://github.com/huggingface/candle).
- tract: tract-onnx 0.23.10 (2026-11-05), multiple parallel 0.21/0.22/0.23 patch lines released 2026-10-15 — [crates.io API](https://crates.io/api/v1/crates/tract-onnx). Used in production at Sonos, nightly benchmarks, needs rustc >= 1.91; recommended flow is convert to NNEF at build time and ship only runtime crates; NNEF-compat promise across 0.x.y but not enforced; BERT not mentioned in README; no published op coverage list or binary size — [GitHub](https://github.com/sonos/tract). tract 0.21 reportedly covers ops needed for most embedding/classification models (secondhand, Erlang NIF README) — [onyx](https://readme.hex.pm/onyx/0.1.0).
- burn: 0.23.0-pre.2 (2026-11-09), 0.22.1 (2026-10-20), 0.22.0 (2026-10-06): fast release cadence, still 0.x with breaking changes — [crates.io API](https://crates.io/api/v1/crates/burn). Primarily a training+inference framework; I did not verify its ONNX import maturity (see Gaps).
- linfa: last release 0.8.1 on 2025-12-23 (0.8.0 2025-09-30, 0.7.1 2025-01-14, 0.7.0 2023-10-16): slow cadence — [crates.io API](https://crates.io/api/v1/crates/linfa).
- smartcore: 0.7.0 on 2026-10-26, 0.6.14-0.6.16 Aug-Oct 2026: active again — [crates.io API](https://crates.io/api/v1/crates/smartcore).
- Benchmark (all-MiniLM-L6-v2, Apple M4 Max, not x86 and not a small VM): b=1 short text p50: ort fp32 1.10 ms, fastembed 1.71 ms, candle (8 threads) 8.15 ms. b=32 short: ort 3052, fastembed 2849, candle 603 embeddings/s; b=32 long: ort 261, fastembed 315, candle 31. All reach cosine >= 0.999 vs Python except dynamic int8 (0.961) — [rust-embedding-bench](https://github.com/jerrythomas/rust-embedding-bench). No memory/binary size there.
- Manticore (16c/32t server, all-MiniLM-L12-v2, 1000 docs): candle path 5-11 docs/s flat regardless of threads/batch; ONNX Runtime 70-233 docs/s (about 14x); 1 thread batch 1 = 72 docs/s (~14 ms single-insert latency). Authors: candle "great for correctness and easy to ship", not fastest; attribute to lock contention/padding — [Manticore](https://manticoresearch.com/blog/onnx-embeddings-speedup).
- Qdrant: on MiniLM cross-encoder, all ort-based libs hand work to same onnxruntime; p99 36-51 ms/request; ONNX session creation ~34-38 ms (model load only) — [Qdrant](https://qdrant.tech/blog/oxidizing-cross-encoders/). Another source claims the three libraries stay within 1.5x; the page itself did not show candle/tract numbers.
- ONNX Runtime size: a MinSizeRel 1.18.0 aarch64 build is ~3.98 MB zip; a full Linux x64 libonnxruntime.so 1.23.2 is ~23.9 MB (GPU package, upper bound). Minimal builds require ORT-format models, not .onnx — [ORT custom build docs](https://onnxruntime.ai/docs/build/custom.html); [HF csukuangfj/onnxruntime-libs](https://huggingface.co/csukuangfj/onnxruntime-libs/blob/1b2e8efab1348225a1874f028d17fff774017167/onnxruntime-linux-aarch64-glibc2_17-MinSizeRel-1.18.0.zip). Size-oriented ort setup (default-features off, strip, panic=abort, opt-level="z") described in [Lambda write-up](https://sobolev.substack.com/p/embeddinggemma-inference-on-aws-lambda).
- A custom from-scratch Rust BERT engine (EdgeBERT) reports 1.76 ms/sentence single thread vs 5.02 ms for sentence-transformers (single author claim) — [dev.to](https://dev.to/olafur_aron/edgebert-i-built-my-own-neural-network-inference-engine-in-rust-3l29).

### Inferences

- Candle's weak numbers come from the specific MiniLM code path in two independent tests; expect ort/fastembed to be 5-15x faster on CPU, which matters on a shared-cpu-1x.
- ort's "rc" label has persisted >18 months with regular releases and few open issues; pin an exact version (`=2.0.0-rc.15`), treat upgrades as deliberate.
- Binary size and RSS for each option are unmeasured in sources; expect ort = binary plus ~20-30 MB native lib (if dynamically loaded or statically linked), pure-Rust options smaller. Measure with a release build.
- Plain-Rust scoring (dot product, tree walk, logistic) has no dependency footprint and is the only option guaranteed to satisfy the "pure, seeded, deterministic" picker rule trivially.
- For the joy app, a precomputed-embedding strategy (embed slips off-box or at write time, store f32 vectors in SQLite) avoids loading a transformer on the small VM at all.

### Gaps

- No measured binary size, RSS, or cold-start for ort, candle, tract on x86_64 Linux musl/glibc; no tract-vs-ort MiniLM benchmark found.
- burn ONNX import maturity and CPU (ndarray/NdArray backend) embedding speed not researched.
- ort linking docs (ort.pyke.io/setup/linking) returned 403; download-binaries/static/load-dynamic and glibc requirements unverified.
- linfa/smartcore model serialization (serde) stability across versions not checked.

## Q2: Fly.io constraints and whether a 100 MB model fits

### Takeaway

Yes. A 100 MB model is comfortable on a 512MB-1GB shared-cpu-1x; on 256MB it is risky once the runtime and activations are added. RAM is cheap (about $6/GB-month beyond the preset).

### Cited Findings

- shared-cpu-1x presets (iad/ewr, 30 days continuous): 256MB $2.19, 512MB $3.69, 1GB $6.70/month; extra RAM $6.00/GB/month — [Fly pricing](https://docs.fly.io/about/pricing). A third-party page says these rates took effect Oct 1 (2026 pricing update) — [Fly 2026 pricing update](https://fly.io/pricing-update/) (snippet only; not fetched). Stopped machines cost $0 for compute — [search summary of Fly pricing](https://fly.io/docs/about/pricing/).
- Shared CPU max RAM is 2GB per shared CPU; minimum 256MB per CPU; custom values multiples of 256MB; resize replaces the VM but keeps the Machine ID — [Fly machine sizing](https://docs.fly.io/machines/guides-examples/machine-sizing). So shared-cpu-1x can go up to 2GB.
- Volumes: $0.15/GB/month, billed even detached; snapshots $0.08/GB/month, first 10GB free — [Fly pricing](https://docs.fly.io/about/pricing).
- Volumes: NVMe on same host, one volume per Machine, one Machine per volume, default 1GB, max 500GB, extendable not shrinkable, daily snapshots retained 5 days (1-60 configurable), not accessible during image build or release command, single-machine deploys incur downtime, shared-cpu-1x capped at 4000 IOPS and 16MiB/s — [Fly volumes](https://docs.fly.io/volumes/overview).
- Docker image limit was raised from 2GB to 8GB — [Fly community](https://community.fly.io/t/docker-image-size-limit-raised-from-2gb-to-8gb/14749). Common advice: bake small weights in the image; for >100MB use a volume or object storage download at start — [Tigris guide](https://www.tigrisdata.com/docs/model-storage/fly-io/), [search summary].
- Model sizes: MiniLM-L6 fp32 is about 90 MB, quantized int8 about 23 MB (my background knowledge, not verified by a fetched source).

### Inferences

- Memory budget for a 100 MB ONNX model: weights (mmapped or copied) + ORT arena + tokenizer + activations; plan about 2-3x file size, i.e. 300 MB, plus the existing axum/SQLite process, so 512MB minimum, 1GB comfortable (about $4 extra per month over 256MB).
- Single-machine app with volume: deploys restart the machine (downtime), already true of the existing SQLite setup.
- Baking a <=100 MB model into the image adds seconds to deploys but zero runtime fetch; no volume needed.

### Gaps

- OOM-kill behavior and swap on Fly Machines not documented on the fetched page.
- Fly docs on image pull speed/cold start for large layers not found.

## Q3: Train locally, ship a small artifact: workflow

### Takeaway

For one-household scale, the simplest robust option is a versioned artifact file (JSON or safetensors/onnx plus manifest with sha256 and schema_version) committed or baked into the image, optionally with a volume override loaded via an authenticated admin upload and atomic swap. I found no authoritative "how others do it" source specifically for tiny apps, so the workflow below is mostly inference.

### Cited Findings

- Fly guidance: weights in image for small models; volume or object storage for larger ones, downloading to a mounted volume if missing — [Tigris on Fly](https://www.tigrisdata.com/docs/model-storage/fly-io/); [HF-style discussion summary](https://hackernoon.com/your-12gb-ml-container-is-a-cold-start-tax).
- tract NNEF recommends converting once at build time and shipping runtime crates; check `tract_nnef_ser_version` property yourself — [tract](https://github.com/sonos/tract). This is a concrete example of an artifact schema/version check.
- Volumes are single-host with daily snapshots (5-day default) and cannot be used during release command — [Fly volumes](https://docs.fly.io/volumes/overview).
- ORT minimal builds need the ORT-format model converted offline — [ORT docs](https://onnxruntime.ai/docs/build/custom.html).

### Inferences

- Layout: `models/taste/v{N}/{model.json|onnx, manifest.json}`; manifest = {schema_version, model_version, created, sha256, feature_names/order, trained_on_export_hash}. Server verifies sha256 and schema_version at load and refuses mismatch (fall back to previous or to pure heuristic).
- Option A (committed/baked in image): rollback = git revert + `fly deploy` (matches existing release order in CLAUDE.md); atomic, reviewable, size trivial for JSON weights; weights for embeddings (~25-90MB) should use Git LFS or the volume instead of git history bloat.
- Option B (volume `/data/models/`): admin POST (cookie/Bearer + `X-Joy: 1`, Idempotency-Key) streams to a temp file, verifies sha256 and manifest, `rename()` into place, swaps an `ArcSwap`/`RwLock<Arc<Model>>`; keep last N versions and a `current` pointer row in SQLite for one-call rollback. Fits the existing volume (DB already on it) and no deploy needed. Cost: the artifact is not in git, and volume snapshot is the only backup.
- Hot reload by pointer swap is safe because inference is read-only; requests in flight keep the old Arc.
- Hybrid: ship a default model in the image, volume model overrides it if valid.
- Keep the model optional: personal data (feedback) is exported via `GET /api/export`, trained offline, and the artifact contains only weights (no names/amounts), consistent with privacy rules in CLAUDE.md.

### Gaps

- No primary source documenting tiny-app artifact/rollback patterns; no Fly-specific hot-reload example found.
- Git LFS interaction with Fly remote builders not checked.

## Q4: Determinism and testability

### Takeaway

Plain-Rust scoring is exactly reproducible; ONNX Runtime/candle float results can vary by thread count and CPU instruction set, so test with tolerances and fix thread counts, and keep the picker consuming a trait with a fake scorer in tests.

### Cited Findings

- ORT default intra_op threads = number of physical cores, with thread spinning and affinity on by default; no official bitwise-determinism guarantee found — [ORT threading docs](https://onnxruntime.ai/docs/performance/tune-performance/threading.html).
- A study found identical runs deterministic under the same CPU thread count but nondeterministic when thread count differs (training, other frameworks) — [arXiv 2109.03991](https://arxiv.org/pdf/2109.03991).
- Rust backends were validated against Python references by cosine >= 0.999 (not bitwise) — [rust-embedding-bench](https://github.com/jerrythomas/rust-embedding-bench).

### Inferences

- Design: `trait Scorer { fn score(&self, feats: &[f32]) -> f32 }` injected into the picker; picker tests use a stub scorer plus seeded RNG, so purity is preserved (picker stays free of IO and model loading; inference happens in the HTTP/db layer which hands the picker precomputed scores or weights, matching "the draw only turns marks into weights").
- Golden tests: store input->expected-output fixtures with tolerance (1e-5 abs for f32; cosine >= 0.999 for embeddings); set `intra_threads(1)` in tests; round scores (e.g. to 1e-4 or quantize to integer weights) before ranking to avoid tie flips across CPUs/machines (dev Mac vs Fly x86).
- Scores quantized to integer weights fits the app's integer-paise philosophy and makes picker output stable.
- For plain-Rust linear/logistic models, f32 sums in a fixed order are deterministic on the same target; use f64 or integer fixed-point if cross-platform exactness is wanted.

### Gaps

- No official ORT statement on bitwise determinism; verify empirically on dev Mac and Fly x86.
- Not tested: whether ORT/SIMD kernels differ between aarch64 Mac and x86 Fly (likely yes).
