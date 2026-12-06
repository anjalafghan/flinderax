# ML vs rules for transaction categorization and Indian bank SMS parsing (single household, tiny data)

Research depth note: about 10 tool calls. Web search coverage of this niche is thin; several claims below are engineering judgement and are flagged as such. Two arXiv PDFs (2305.18430, 2506.09234) could only be read at abstract level.

## Categorization approaches with little data (lookup, TF-IDF/char n-gram + LR/NB, fastText, embeddings+kNN, small LLM zero-shot)

### Takeaway

I found no published benchmark of any of these methods at the "few thousand transactions, one household" scale, so accuracy ranges for that regime cannot be cited. Published work in the field is about large-scale merchant-ID resolution, where accuracy is limited by noisy descriptions, and where rules cover a head of merchants while ML handles the tail.

### Cited Findings

- Large-scale merchant-resolution study: a legacy rules system covers about 1,000 merchants. Fine-tuned models (Llama3-8B QLoRA 72.9%, Flan-T5 68.3%, a proprietary 1.7M-param decoder 72.1%, SBERT embeddings 54.6%) were evaluated on mapping noisy POS text to merchant IDs among 7.8M merchants. The small proprietary decoder matched the 8B LLM at about 1/10 the inference cost, and the frozen-ish SBERT encoder was clearly worst. Fine-tuning SBERT reduced accuracy by 4% in their setup. Deployment raised coverage from 80% to 94%. Different task (merchant ID, not category) and scale (hundreds of thousands of training rows) from yours — [Better with Less (arXiv 2509.25803)](https://arxiv.org/html/2509.25803v1)
- Same paper: rules and ML are complementary in production: rules cover a known merchant head; learned models handle what rules miss — [arXiv 2509.25803](https://arxiv.org/html/2509.25803v1)
- Intuit QuickBooks: maintaining a separate logistic-regression classifier per company introduced "significant overhead and risks of overfitting"; they moved to a shared graph model (Rel-Cat) that they claim helps cold start. Abstract only; no numbers retrieved — [arXiv 2506.09234](https://arxiv.org/abs/2506.09234) (search-result snippet of the body text: [search listing](https://arxiv.org/pdf/2506.09234))
- QuickBooks pipeline extracts the business name via rule-based normalization (case folding, digit folding) before modelling — [arXiv 2506.09234](https://arxiv.org/pdf/2506.09234) (from search snippet, not verified in full text)
- Flowcast weak-supervision paper: uses heuristics and domain knowledge (not manual labels) to generate training labels for a neural classifier; abstract claims it beats market-leading solutions but gives no metrics on the abstract page — [arXiv 2305.18430](https://arxiv.org/abs/2305.18430)
- A small open-source banking classifier project reported logistic regression and passive-aggressive performing similarly well and naive Bayes substantially worse, on word features (not character n-grams); anecdotal, small project — [nikpy/banking-class](https://github.com/nikpy/banking-class)
- SetFit (contrastive fine-tune of a sentence transformer, then a logistic-regression head) is the documented few-shot method; its authors say it was not designed to be a general solution — [HF SetFit docs](https://huggingface.co/docs/setfit/conceptual_guides/setfit)
- A practitioner write-up with about 10 examples per class across 200+ classes reported TF-IDF and several transformer baselines performing poorly (anecdotal, not controlled) — [Towards Data Science](https://towardsdatascience.com/small-training-dataset-you-need-setfit-61d43c7d92f2/)
- Search found no head-to-head of kNN-on-frozen-embeddings vs TF-IDF+LR vs fastText at small N, and no benchmark of user-corrections-as-rules.

### Inferences

- (Judgement, no source) For one household, the merchant distribution is extremely head-heavy: a few hundred distinct payees cover most transactions. A normalized-merchant lookup (strip UPI handle noise, digits, prefixes like "UPI-", "POS", VPA domain) keyed to a category, populated by user corrections, will resolve most repeat spend deterministically and is explainable ("because you filed SWIGGY as Food").
- (Judgement) A learned model only matters for first-seen merchants. Character n-gram TF-IDF + logistic regression (scikit-learn) is the cheap, trainable-in-seconds option and generalizes across spelling variants (AMZN PAY / AMAZON PAY); it needs maybe tens of examples per category to be useful, but I have no cited number. Naive Bayes is not better per the one anecdotal source.
- The evidence that per-user models overfit (QuickBooks) argues for either a shared prior (ship a pre-trained generic merchant-token->category weight table, trained on public/synthetic merchant names, never on this household's data) or just using the model as a suggester with confirm.
- Embedding+kNN or a zero-shot LLM adds a heavy dependency for little expected gain at this scale; the one published datapoint shows frozen-style SBERT underperforming.

### Gaps

- No reported accuracy for user-correction-driven rules; no accuracy/data-need curves for TF-IDF/char-ngram LR, fastText, or kNN at a few thousand rows; no India/UPI-specific categorization benchmark found.
- Could not read the full text of the Flowcast and QuickBooks PDFs (binary extraction failed).

## Indian bank SMS parsing: regex/templates vs ML, existing open-source parsers, handling new templates

### Takeaway

Open-source Indian SMS parsers are regex-based, per-bank, and break when banks change templates. No credible evidence found that ML NER/seq2seq beats maintained templates for this closed-set, highly regular message family; the better pattern is rules plus a review queue.

### Cited Findings

- transaction-sms-parser (JS): "a naive implementation using mostly regular expressions"; tested against Axis, ICICI, Kotak, HDFC, Standard Chartered, IDFC, Niyo; cards HSBC, Citi, Sodexo, ICICI, Uni, IndusInd, Slice; wallets Paytm, Amazon Pay, Lazypay, Simpl. Extracts account, amount, debit/credit, balance. License and maintenance status not stated on the page — [docs](https://saurabhgupta050890.github.io/transaction-sms-parser)
- A DEV.to Python script uses separate regexes for HDFC, Axis, SBI, ICICI UPI alerts; the author says banks change templates and regexes break, adding new patterns every 6-8 months (anecdotal) — [DEV Community](https://dev.to/automate-archit/automate-your-upi-transaction-tracking-60-lines-of-python-free-works-offline-5gcm)
- Dart package bank_upi_sms_parser supports only PNB and ICICI (version 0.1.0) — [pub.dev](https://pub.dev/documentation/bank_upi_sms_parser/0.1.0/)
- A write-up on an Android tracker says the SMS sender ID (e.g. JM-SBICRD, AD-HDFCBK) routes a message to the right bank-specific regex — [rohitraj.tech](https://rohitraj.tech/notes/build-android-finance-tracker-kotlin-jetpack-compose)
- A Trenziq blog estimates (no data shown) that regex alone catches maybe 80% of transactions cleanly and suggests checking the SMS's reported running balance against the transaction sequence as a validity check — [trenziq](https://trenziq.web.app/blogs/from-sms-to-financial-clarity.html)
- Hugging Face dataset "flashflow-bank-sms": instruction/SMS/JSON-output rows covering ICICI, HDFC, SBI, BoB, Federal, PNB, Paytm Payments Bank, Axis, Kotak, Canara, IndusInd, Fino (preview); fields include transaction_type, amount, date, counterparty_name, reference_id, balance_after. No dataset card, license or size stated; some rows look synthetic/malformed (e.g. amount "666.00.00"). Do not treat as ground truth or assume a license — [HF dataset](https://huggingface.co/datasets/4-alokk/flashflow-bank-sms)
- Patent literature describes template induction from bulk SMS (generic patterns with labels) and human-in-the-loop rule creation where a user validates matches and marks positive/negative examples — [US 10896290](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/10896290), [US 7343604](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/7343604). Patents, not evidence of effectiveness; not legal advice on freedom to operate.
- Analogous log-parsing work: cluster unmatched lines, ask an LLM to propose a template and regexes, validate before accepting. DeepParse (preprint, not peer reviewed) uses an LLM offline once to synthesize regex masks, then a deterministic parser online; reports 97.6% parsing accuracy on 16 LogHub datasets and about 100x faster than per-line LLM — [arXiv 2604.20553](https://arxiv.org/pdf/2604.20553); approach summary in [arXiv 2506.17512](https://arxiv.org/pdf/2506.17512)

### Inferences

- (Judgement) Bank alert messages are machine-generated from fixed templates with slot values; the problem is "closed set of templates drifting slowly", which suits template/regex matching with a per-sender dispatcher far better than open-domain NER.
- Practical hardening ideas drawn from the sources: dispatch on sender ID; require amount parsed into integer paise via the app's existing validator; cross-check balance continuity when present; dedupe against bank-statement/UPI reference IDs.
- New-template workflow that fits the existing 30-day `unrecognized_alerts` table: (1) mask variable tokens (amounts, dates, account tails, refs, VPAs) and cluster by masked skeleton; (2) show the user top clusters by frequency; (3) a candidate regex (hand-written or LLM-drafted offline) is tested against all stored samples in the cluster plus the existing golden set; (4) once approved, it is added to the versioned rule set and the cluster is re-parsed. Rules are code/data reviewed by a human.
- Be wary of sample retention: if golden test fixtures are kept longer than 30 days, the private-data retention promise changes; anonymize fixtures (replace names, account tails, amounts).

### Gaps

- No published coverage figures for any Indian SMS parser against a real corpus; coverage claims above are tested-bank lists only. No benchmark of ML NER/seq2seq vs regex on Indian bank SMS found. No source on RBI/TRAI template-registration (DLT) constraints making senders' templates stable (plausibly true because DLT requires registered templates, but unverified here).

## Local LLM (MLX on M2 Pro) as offline batch labeler / template suggester

### Takeaway

Feasible and fits the "LLM drafts, human reviews, compile to deterministic rules" pattern; speed on an M2 Pro is adequate for batch jobs on a few hundred or thousand items. No evidence found on how accurate small local models are at Indian SMS regex drafting, so every suggestion must be validated by tests.

### Cited Findings

- A guide site gives about 32-38 tokens/s for a 7B 4-bit model under MLX on M2 Pro 16GB, but states it tested M3 Pro and M2 Max, so the M2 Pro row is an estimate. Treat as rough — [markaicode](https://www.markaicode.com/run-fine-tune-llms-mac-mlx-lm/)
- Community report: Qwen2.5-7B-Instruct 4-bit at about 39 tokens/s on M1 Pro 32GB in LM Studio (MLX) vs 26 tokens/s GGUF — [r/LocalLLaMA thread](https://redlib.hbubli.cc/r/LocalLLaMA/comments/1j0c53c/inference_speed_comparisons_between_m1_pro_and)
- Pattern precedent: DeepParse and the log-parser work above run the LLM offline to emit regexes, then validate and run deterministically — [arXiv 2604.20553](https://arxiv.org/pdf/2604.20553)
- Small fine-tuned models can match large LLMs on transaction-text understanding at far lower cost (1.7M-param model vs 8B), suggesting no need for a big model in production — [arXiv 2509.25803](https://arxiv.org/html/2509.25803v1)
- MLX-LM supports fine-tuning (LoRA) on Mac per guide sites — [markaicode](https://www.markaicode.com/run-fine-tune-llms-mac-mlx-lm/) (secondary source; I did not read the official ml-explore docs)

### Inferences

- (Judgement) Good uses: (a) propose a regex/template + field mapping for a cluster of masked unrecognized SMS; (b) bulk-suggest categories for a backlog of unseen merchants, shown as unconfirmed suggestions; (c) generate synthetic anonymized test SMS. Bad use: any step where output goes live without a test harness.
- Acceptance gate for LLM-drafted regexes (suggested): must match all cluster samples, must not match samples from other templates or previously-parsed messages differently, must yield integer paise via the app's parser, reviewed by a human.
- Running locally keeps data on-device, satisfying the "no third-party APIs by default" constraint; hosted LLMs should be opt-in only.
- Verify the speed claims yourself with `mlx_lm.generate` on the actual machine.

### Gaps

- No M2 Pro-specific mlx-lm benchmark from an authoritative source; no data on which small model (Qwen/Llama/Phi sizes) is best at regex synthesis for Indian SMS; no evaluation of local-LLM zero-shot merchant categorization accuracy.

## Verdict, recommended architecture, privacy

### Takeaway

At a few thousand rows, rules plus a user-corrections memory beat a learned model on accuracy, explainability and ops cost; use a small char-n-gram model only as a ranked suggester for first-seen merchants, and use a local LLM only offline to draft rules that humans approve. This conclusion is mostly engineering judgement supported indirectly by the sources, not by a direct small-data benchmark.

### Cited Findings

- Industry practice combines rules for the known head with ML for the tail (rule system ~1,000 merchants; ML raised coverage 80% to 94%) — [arXiv 2509.25803](https://arxiv.org/html/2509.25803v1)
- Per-customer models carry overfitting and overhead risk; shared models help cold start — [arXiv 2506.09234](https://arxiv.org/pdf/2506.09234)
- Rule-based normalization (case/digit folding) is used as a preprocessing step even in ML pipelines — [arXiv 2506.09234](https://arxiv.org/pdf/2506.09234)
- Offline-LLM-writes-rules, deterministic-runtime pattern with reported near-100x speedup over per-line LLM inference (log parsing, preprint) — [arXiv 2604.20553](https://arxiv.org/pdf/2604.20553)
- Regex parsers for Indian SMS break on template changes and need periodic updates — [DEV Community](https://dev.to/automate-archit/automate-your-upi-transaction-tracking-60-lines-of-python-free-works-offline-5gcm)

### Inferences (recommended design; judgement)

1. SMS parsing: sender-ID dispatch to versioned per-bank template set (regexes with named groups) -> amount to integer paise via the existing validator -> sanity checks (balance continuity, reference-ID dedupe). Unmatched -> `unrecognized_alerts` (30-day retention, kept).
2. Template learning loop: mask-and-cluster unrecognized alerts; admin screen lists clusters; candidate rule (manual or local-LLM-drafted offline) must pass a replay harness over anonymized fixtures before it is merged as a code/data change and shipped; re-parse the cluster afterwards.
3. Categorization, in priority order: (a) exact user-correction memory on normalized merchant key (VPA handle or cleaned name) — highest precedence, per household; (b) shipped static seed table of well-known Indian merchants (Swiggy, Zomato, Amazon, IRCTC, etc.) as default; (c) optional tiny char n-gram TF-IDF + LR (or just token-overlap fuzzy match against known keys) producing a ranked suggestion with confidence, never auto-applied below a threshold; (d) otherwise "Uncategorized" for the user to label. Each correction updates (a); retrain (c) in batch locally (seconds).
4. Local LLM batch (MLX): offline helper for rule drafting and backlog suggestions; output reviewed; nothing from it in the request path.
5. Privacy: train/retrain on the household server or laptop; what ships is code, regex rules and (optionally) generic weights learned from public/synthetic merchant lists, never raw transactions or household SMS. Fixtures committed to git must be anonymized (names, account tails, amounts, VPAs). Hosted LLMs/APIs off by default. Keep the transaction text out of logs (consistent with the project's existing route-template-only log rule).
6. Evaluation: keep a labeled holdout of the user's own confirmed corrections; track "auto-categorized then corrected" rate as the metric to decide whether the ML suggester earns its keep.

### Gaps

- Whether the optional ML suggester gives measurable lift over normalization + fuzzy match for this household can only be answered empirically on the real data; no external number exists.
- Legal/ToS status of the Hugging Face SMS dataset and patent-described methods not assessed.
