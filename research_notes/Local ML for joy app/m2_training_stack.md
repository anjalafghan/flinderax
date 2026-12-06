# M2 Pro MacBook Pro: local training and fine-tuning toolchain (as of late 2026)

Note on sourcing: several web results were third-party blogs; I cite primary pages (MLX/PyTorch/Hugging Face/XGBoost docs, GitHub) where I could and flag weak ones. Items I could not source are in Gaps, not stated as fact.

## 1. What each tool is good for, maturity, gotchas (MLX/MLX-LM, PyTorch MPS, Core ML/coremltools, Create ML, sklearn/LightGBM/XGBoost)

### Takeaway

MLX/MLX-LM is the practical path for LLM LoRA on Apple silicon; PyTorch MPS works for small nets and sentence-transformers but has op gaps and a shape-keyed graph cache; Core ML is an inference/deployment target (limited on-device update), not a training stack; boosted trees and linear models run on CPU only, which is fine at small scale.

### Cited Findings

- M2 Pro hardware: 200 GB/s unified memory bandwidth, 16- or 19-core GPU, 16-core Neural Engine; Apple lists 16 GB base, configurable to 32 GB (M2 Pro/Max) — [Apple spec](https://support.apple.com/111340); [Tom's Hardware](https://www.tomshardware.com/news/apple-m2-pro-m2-max-macs)
- MLX is an array framework for Apple silicon: NumPy-like Python API plus C++/C/Swift, autodiff/vmap transforms, lazy evaluation, dynamic graphs (no recompilation on shape change), arrays live in shared (unified) memory; runs on CPU or GPU, also has CUDA and CPU-only Linux installs (`mlx[cuda]`, `mlx[cpu]`) — [ml-explore/mlx](https://github.com/ml-explore/mlx)
- MLX-LM LoRA doc: supports LoRA, DoRA and full fine-tuning (`--fine-tune-type full`); pointing `--model` at a quantized model automatically switches to QLoRA; model families listed include Mistral, Llama, Phi2, Mixtral, Qwen2, Gemma, OLMo, MiniCPM, InternLM2 (list on that page may lag newer families) — [mlx-lm LORA.md](https://github.com/ml-explore/mlx-lm/blob/main/mlx_lm/LORA.md)
- MLX-LM memory levers: lower `--batch-size` (default 4), `--grad-accumulation-steps`, fewer `--num-layers` (default 16), shorter sequences, `--grad-checkpoint` — [mlx-lm LORA.md](https://github.com/ml-explore/mlx-lm/blob/main/mlx_lm/LORA.md)
- PyTorch MPS (2.15 docs, updated Oct 2026): requires macOS 15.0+ per that page; no float64 or complex128 on MPS (Metal has no double), `.to("mps")` on a float64 tensor raises, and the CPU fallback env var does not help for these — [PyTorch MPS notes](https://docs.pytorch.org/docs/2.15/notes/mps.html)
- Hugging Face Transformers on MPS: not all ops supported (tracker pytorch/pytorch#77764), `PYTORCH_ENABLE_MPS_FALLBACK=1` falls back to CPU kernels; whole model must fit in unified memory (no `device_map` offload); fp16 and bf16 supported (bf16 needs macOS 14+); MPS compiles a Metal kernel per unique tensor shape in a graph cache with no eviction, so variable-length/padded batches can grow memory until exhausted — mitigate with `torch_empty_cache_steps` (graph-cache clearing needs PyTorch 2.13+); safetensors 0.8.0 + PyTorch 2.9+ map weights straight into Metal buffers, roughly halving load memory — [HF Apple Silicon doc](https://huggingface.co/docs/transformers/main/perf_train_special.md)
- Core ML Tools (`coremltools`) converts from TensorFlow, PyTorch (1.13+), and also XGBoost and scikit-learn (trees, GLMs, SVMs, pipelines); Core ML supports on-device fine-tuning, with updatable examples limited to neural network, pipeline and nearest-neighbour classifiers — [coremltools overview](https://apple.github.io/coremltools/docs-guides/source/overview-coremltools.html)
- Updatable Core ML (older release notes): updatable neural nets train conv/fully-connected layers, losses limited to categorical cross-entropy and MSE, optimizers SGD/Adam; the PyTorch path needs manual spec editing; forum reports of negative MSE and "Model should be re-compiled" errors — [coremltools changelog](https://pyup.io/packages/pypi/coremltools/changelog?page=5); [Apple forum 742159](https://developer.apple.com/forums/thread/742159); [Apple forum 734863](https://developer.apple.com/forums/thread/734863) (era is Core ML 3 to coremltools 7; may be outdated)
- Float16 conversion can look inaccurate; suggested fix `compute_precision=ct.precision.FLOAT32` — [Apple forum 756475](https://developer.apple.com/forums/thread/756475)
- XGBoost GPU algorithms require CUDA (>= 12.9 on the stable docs); the page does not mention Apple/Metal, so Apple silicon is CPU-only — [XGBoost GPU docs](https://xgboost.readthedocs.io/en/stable/gpu/index.html)
- LightGBM Metal backend PR (#7215) was closed unmerged on 2026-04-18 (labelled invalid); its own numbers showed Metal slower than CPU below ~100K-300K rows (0.22x at 10K rows), and benchmarks were against single-thread CPU only. So no official Apple GPU path for LightGBM — [LightGBM PR 7215](https://github.com/lightgbm-org/LightGBM/pull/7215)
- coremltools GitHub README shows a `9.1.dev1` dev release — [apple/coremltools](https://github.com/apple/coremltools)

### Inferences

- Treat Core ML as "train elsewhere, ship to iOS/macOS", not a trainer. Create ML (Apple's GUI/Swift trainer) is unsourced here; see Gaps.
- For a Rust server (joy), the Apple-specific accelerators (MPS/Core ML/MLX) matter only at training time on the laptop; production on Fly (Linux) cannot use them.
- Fixed-length batches or `torch_empty_cache_steps` are the main MPS stability levers for sentence-transformer style training.

### Gaps

- No primary source on Create ML (tabular classifier/regressor, text classifier) maturity in 2026 was fetched.
- No official MLX release/version number retrieved (GitHub page showed none).
- No authoritative current MPS unsupported-op list reviewed (only the tracker link).

## 2. Realistic sizes on 16/32 GB unified memory

### Takeaway

LoRA/QLoRA on roughly 1B-3B LLMs fits comfortably in 16 GB via MLX; 7-8B needs QLoRA on 16 GB and is feasible on 32 GB. Small embedding models (MiniLM to ~0.6B) are fine-tunable via sentence-transformers on MPS. Tabular models are trivially small.

### Cited Findings

- Only primary throughput datapoint: MLX-LM docs state Mistral-7B-v0.1 LoRA on a 32 GB machine, batch size 1, 4 layers, ran at ~250 tokens/s on an M1 Max (not an M2 Pro) — [mlx-lm LORA.md](https://github.com/ml-explore/mlx-lm/blob/main/mlx_lm/LORA.md)
- Community guides (not official; rough): 16 GB is the practical floor for MLX LoRA; 8B with LoRA wants 32 GB while 16 GB should use 4-bit QLoRA; illustrative 7B figures ~28 GB full precision, ~14 GB LoRA, ~7 GB QLoRA — [InsiderLLM](https://insiderllm.com/guides/fine-tuning-mac-lora-mlx/); [llmcheck](https://llmcheck.net/guides/fine-tune-llm-mac-mlx/); [Markaicode](https://www.markaicode.com/run-fine-tune-llms-mac-mlx-lm/)
- Embedding fine-tuning: sentence-transformers uses the Hugging Face Trainer, auto-detects MPS; candidate models all-MiniLM-L6-v2 and Qwen3-Embedding-0.6B; some loss functions had MPS bugs in v3.0.x (CPU fallback advised); old `fit()` API ended Jan 2025, use `SentenceTransformerTrainer`; small datasets overfit, hold out a split — [LangWatch cookbook](https://langwatch.ai/docs/cookbooks/finetuning-embedding-models); [LanceDB](https://blog.lancedb.com/a-practical-guide-to-fine-tuning-embedding-models) (secondary sources)
- MPS needs the whole model in unified memory; no offload — [HF Apple Silicon doc](https://huggingface.co/docs/transformers/main/perf_train_special.md)

### Inferences

- Rule of thumb from the 7B QLoRA figure: a ~1B model in 4-bit LoRA needs a few GB plus activations, so 16 GB leaves ample headroom; macOS and other apps take part of the pool (general knowledge, unsourced).
- At 200 GB/s bandwidth the M2 Pro will be slower than the M1 Max (400 GB/s) datapoint above; expect training tokens/s well below 250 for 7B (inference, unsourced hardware reasoning).

### Gaps

- No M2 Pro-specific benchmark for LoRA tokens/s or embedding-model epoch time was found.
- No sourced figure for the memory limit macOS gives the GPU (wired limit) on 16 vs 32 GB.

## 3. Export paths to portable formats and ease of consumption from Rust

### Takeaway

safetensors is the easiest bridge (MLX and PyTorch both write it; Rust `candle` loads it, but you must re-implement the architecture). ONNX is the most general runtime route via the `ort` crate (pre-release rc). Classical models can be dumped to plain JSON/weights and scored in pure Rust.

### Cited Findings

- MLX save/load APIs include `save`, `savez`, `savez_compressed`, `save_safetensors`, `save_gguf`; `mx.export_function` writes `.mlxfn` that C++ can import (`mx::import_function`) — [MLX export docs](https://ml-explore.github.io/mlx/build/html/usage/export.html)
- `mlx_lm.fuse` merges LoRA adapters; `--export-gguf` limited to Mistral/Mixtral/Llama-style models in fp16 — [mlx-lm LORA.md](https://github.com/ml-explore/mlx-lm/blob/main/mlx_lm/LORA.md)
- `ort` crate: 2.0.0-rc.15 on docs.rs, wraps ONNX Runtime 1.31, has `load-dynamic` feature and optional `training` feature (`Trainer`); pre-release status — [docs.rs/ort](https://docs.rs/ort); CoreML EP not confirmed on that page
- `burn-onnx` generates Rust source from ONNX, version 0.21.0-pre.1, marked unstable — [lib.rs/burn-onnx](https://lib.rs/crates/burn-onnx)
- Candle's weight format is safetensors (tensors only, architecture must be in code); `ort` can also use candle/tract backends (secondary source) — [dev.to guide](https://dev.to/mayu2008/building-sentence-transformers-in-rust-a-practical-guide-with-burn-onnx-runtime-and-candle-281k)
- Core ML (`.mlpackage`) is Apple-platform only; coremltools converts sklearn/XGBoost into it — [coremltools overview](https://apple.github.io/coremltools/docs-guides/source/overview-coremltools.html). It cannot be consumed by Rust on Linux.

### Inferences

- Ranking for a Rust server on Linux: (1) plain JSON/CSV weights for linear/logistic/small-MLP models, scored in a few lines of Rust, no dependency; (2) safetensors + candle for embeddings (MiniLM-class BERT is a supported architecture in candle examples, unsourced here); (3) ONNX + `ort` (pre-release, native lib dependency); (4) GGUF only if running llama.cpp-style inference; (5) Core ML not usable server-side.
- XGBoost/LightGBM models export to their own JSON/text dump; Rust loaders exist but were not verified here.

### Gaps

- Did not verify sentence-transformers/PyTorch to ONNX export tooling status or Rust crate maturity for XGBoost/LightGBM model loading.
- `ort` execution-provider list (incl. CoreML) not confirmed from primary docs.

## 4. Does an M2 Pro help for tiny tabular/preference problems?

### Takeaway

No: for thousands of rows the CPU is already overkill, GPU adds overhead, and Apple's GPU is not even supported by XGBoost and not by released LightGBM. The M2 Pro helps only for embeddings/LLM-scale work.

### Cited Findings

- LightGBM Metal PR's own numbers: Metal only breaks even at ~500K-1M rows (1.16x at 500K, 0.22x at 10K); ~15 ms per-dispatch overhead; PR closed unmerged — [LightGBM PR 7215](https://github.com/lightgbm-org/LightGBM/pull/7215)
- XGBoost GPU is CUDA-only — [XGBoost GPU docs](https://xgboost.readthedocs.io/en/stable/gpu/index.html)
- General guidance: for small datasets, transfer/setup overhead can exceed training time; tree models and logistic regression often beat neural nets on typical tabular data (Grinsztajn et al., NeurIPS 2022, cited secondhand) — [Towards Data Science benchmark](https://towardsdatascience.com/benchmarking-classical-machine-learning-workloads-on-google-cloud/); [RAPIDS cuML benchmarks](https://docs.rapids.ai/api/cuml/latest/cuml-accel/benchmarks/)
- Informal M1 timing: ~1M-row binary classification, LightGBM ~5.0 s and XGBoost ~6.9 s on CPU (old, single informal test) — [Towards Data Science, M1 install guide](https://towardsdatascience.com/install-xgboost-and-lightgbm-on-apple-m1-macs-cb75180a2dda)

### Inferences

- For a two-person household's preference data (likely hundreds to low thousands of ratings), logistic regression, a Bradley-Terry/Elo-style pairwise model, or a small GBM fits in milliseconds on any CPU, and could even be refit inside the Rust server. The deciding constraints are data volume and overfitting, not compute.
- The laptop's real value is offline, occasional jobs: embedding text of date ideas with a small model, or LoRA experiments.

### Gaps

- No benchmark at "thousands of rows" on Apple silicon specifically was found; the claim of millisecond training is inference from scale.
