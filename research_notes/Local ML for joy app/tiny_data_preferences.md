# Preference/taste learning from tiny data for a two-person date-idea recommender: non-deep methods vs deep ML

Source quality note: only search-result summaries were read (no full-paper fetches), so paper details beyond abstracts are unverified. Specific numeric thresholds for "n needed to beat a heuristic" were NOT found in any source; they are flagged as gaps or judgment.

## 1. Bandits / Thompson sampling / Bayesian logistic regression / shrinkage / time decay: how much data before they beat heuristics?

### Takeaway

Beta-Bernoulli or Bayesian-logistic Thompson sampling (TS) over tag features, with partner-level shrinkage and discounting, is the established, well-matched family for this scale; it is cheap, deterministic under a seeded RNG, and gives exploration for free. No source gave a concrete "n at which it beats popularity"; the literature only says gains are larger when data is scarcer.

### Cited Findings

- Russo et al.'s tutorial covers TS for Bernoulli bandits, recommendation and other settings, and discusses when TS is or is not effective — [A Tutorial on Thompson Sampling](https://arxiv.org/abs/1707.02038v3)
- Chapelle & Li (NIPS 2011) found TS achieves state-of-the-art results on display ads and news recommendation, lower regret than UCB in simulation, and argue it should be a standard baseline because it is easy to implement — [An Empirical Evaluation of Thompson Sampling](https://papers.nips.cc/paper/2011/hash/e53a0a2978c28872a4505bdb51db06dc-Abstract.html)
- LinUCB (Li, Chu, Langford, Schapire, WWW 2010) treats recommendation as a contextual bandit using user/article features; 12.5% click lift over a context-free bandit on 33M Yahoo events, with the gain larger when data was scarcer. It also notes classic collaborative filtering is inapplicable with dynamically changing content pools — [Contextual-Bandit Approach to News Recommendation](https://arxiv.org/pdf/1003.0146)
- Discounted TS (Raj & Kalyani 2017): Beta posteriors with success/failure counts decayed by a discount factor; outperformed plain TS in their non-stationary experiments; no regret bound given there. SMPyBandits default discount gamma=0.95, flagged experimental — [Taming Non-stationary Bandits](https://arxiv.org/abs/1707.09727); [SMPyBandits DiscountedThompson](https://smpybandits.readthedocs.io/en/stable/docs/Policies.DiscountedThompson.html); regret bounds for Gaussian-prior variant in [Qi, Wang, Zhu](https://arxiv.org/pdf/2305.10718)
- Hierarchical (multilevel) Bayesian models do partial pooling: small groups are shrunk hardest toward the overall mean; the amount of pooling is learned from the data via the between-group variance — secondary sources only: [Hierarchical Bayes explainer](https://notes.osteele.com/math/hierarchical-bayes/), [MetricGate](https://metricgate.com/blogs/bayesian-hierarchical-models-explained/). Authoritative texts (Gelman & Hill; BDA) not retrieved.

### Inferences (judgment)

- Suggested structure: per-tag Beta(a,b) (or a small Bayesian logistic regression over tag/cost/effort one-hots with a strong N(0, sigma^2) ridge prior) as a "household" level, plus per-partner offsets with shrinkage toward the household level. With 2 partners the between-partner variance is poorly identified, so fix it as a hyperparameter (strong shrinkage) rather than learn it.
- Treat events as graded evidence: kept/did_it = strong positive; cancelled = weak negative or neutral (cancellation is often logistics, not taste); peek with not_my_thing = negative on tags; peek without reason = near-zero (CLAUDE.md already says only not_my_thing teaches taste, consistent); wants levels = prior pseudo-counts. Fractional pseudo-counts keep it conjugate.
- Decay: exponential on pseudo-counts (e.g. half-life of months, since tastes drift slowly relative to interaction rate); at tens-to-hundreds of events, a half-life under ~1 month would discard most of the data. Half-life value is a judgment, tune by sensitivity, not by fit.
- Because the draw is already a weighted random pick, sampling weights from posterior draws (TS) is a drop-in; also keeps determinism under a seeded RNG.
- Expectation: TS/Bayesian tag model will beat popularity only mildly at n<50 and mostly equals "prior-driven heuristics"; the practical value early is the prior (wants marks), later the tag posterior.

### Gaps

- No source quantified the sample size at which contextual TS beats popularity/heuristics; no study found on household-scale (n~100) bandits.
- No source verified for decay half-life choice in slow-drift taste.

## 2. Content-based vs collaborative filtering vs embeddings at tiny n; when do text embeddings add value?

### Takeaway

With one household, collaborative filtering has nothing to collaborate on (2 users); content-based on existing tags is the right core. Sentence embeddings of titles add value mainly for cold-start of new ideas, tag suggestion, dedup and semantic search, not for learning taste.

### Cited Findings

- A 2025 survey splits cold start into data-incomplete (no interactions) and data-efficient (few interactions) learning, organizing methods by external knowledge: content features, graph relations, domain info, LLM world knowledge — [Cold-Start Recommendation towards the Era of LLMs](https://www.alphaxiv.org/overview/2501.01945) (arXiv 2501.01945; survey itself not read in full)
- Common pattern: neural text embeddings let cold items be placed via description similarity; hybrid CF for warm items plus content-based for cold items (vendor FAQ, secondary) — [Recombee FAQ](https://www.recombee.com/faq/how-do-neural-text-embeddings-help-with-cold-start-recommendations)
- Sentence-BERT fine-tunes BERT with siamese networks so embeddings compare by cosine; plain BERT [CLS]/mean embeddings are poor for similarity, often worse than averaged GloVe; makes most-similar-pair search among 10,000 sentences ~5 s vs 65 h — [Sentence-BERT](https://arxiv.org/abs/1908.10084)
- LinUCB paper: CF inapplicable when content pool changes dynamically, motivating feature-based methods — [arXiv 1003.0146](https://arxiv.org/pdf/1003.0146)

### Inferences (judgment)

- Collaborative filtering: skip. Two users cannot form a neighborhood. Partner-vs-partner "similarity" is the aggregation problem, not CF.
- Embeddings are useful as (a) a new-slip prior: initialize a new idea's tag/score from nearest existing slips' posteriors (kNN smoothing), (b) auto tag suggestion by nearest-neighbour tag voting, (c) near-duplicate detection when users add ideas, (d) semantic search. Each is a retrieval use, robust with no training.
- Learning taste directly in a 384-768 dim embedding space with <300 labels would overfit unless heavily regularized (e.g. low-rank projection or strong ridge); better to use embeddings only to _smooth_ tag-based estimates.
- Privacy/ops: a local small sentence model (e.g. MiniLM-class, ~tens of MB) runs offline; calling a hosted embedding API sends slip titles externally — conflicts with a private-app posture; deployment cost on a small Fly VM is a real consideration (judgment, no source).

### Gaps

- No benchmark found comparing embeddings vs tag-based methods at n<500 interactions.
- Model size/latency of small embedding models not sourced.

## 3. Overfitting, explore-exploit at tiny n, offline evaluation, and avoiding filter bubbles

### Takeaway

Offline evaluation at this size cannot be statistically decisive; use leave-one-out/sequential replay on the app's own log as a sanity check and rely on structural safeguards (strong priors, exploration floor) rather than tuning. Replay evaluation is unbiased only for uniformly random logging, which this app partly lacks.

### Cited Findings

- Replay method for offline bandit evaluation: provably unbiased when logged data come from a uniformly random policy; keep only events whose logged action matches the evaluated policy; shown to match live bucket tests on Yahoo data; becomes data-inefficient with larger arm sets because it uses only a fraction of the log — [Unbiased Offline Evaluation (Li, Chu, Langford, Wang)](https://arxiv.org/pdf/1003.5956)
- Reproducibility study: of 18 neural recommendation papers from KDD/SIGIR/WWW/RecSys, only 7 were reproducible; 6 of those 7 were beaten by simple tuned heuristics (nearest-neighbor, graph-based), the 7th did not consistently beat a tuned non-neural linear method — attributed to weak baselines and flawed evaluation — [Ferrari Dacrema et al.](https://arxiv.org/abs/1907.06902) (summary via [DeepAI](https://deepai.org/publication/are-we-really-making-much-progress-a-worrying-analysis-of-recent-neural-recommendation-approaches); a blog quoting 46% conflicts, paper's 7/18 used)
- Filter bubbles: a systematic review states the main remedy is incorporating diverse content, with temporal diversity considering short- and long-term preferences — [Filter Bubbles: Fact or Fallacy](https://arxiv.org/pdf/2307.01221)
- Diversity increases can reduce accuracy; effect on serendipity depends on the size of the diversity increase — [serendipity-oriented greedy algorithm](https://jyx.jyu.fi/jyx/Record/jyx_123456789_67800)
- Serendipity = surprise combined with value (Bayesian-surprise content-based measure) — [Topic-Level Bayesian Surprise and Serendipity](https://arxiv.org/pdf/2308.06368)
- TS explores in proportion to posterior uncertainty, so exploration decays as evidence accumulates (Russo et al. tutorial above).

### Inferences (judgment)

- Evaluation: with ~100 events, test only coarse hypotheses. Use chronological prequential ("test-then-train") scoring: for each event, score the item the user actually kept/rejected against the model fit on prior events (rank of the kept item among eligible slips; log-loss on peek outcomes). Leave-one-out is a fine alternative but leaks future-to-past drift. Expect wide intervals; use paired comparison against baselines (uniform, recency-only, tag-popularity) and report bootstrap intervals, not a single point.
- Replay caveat: the existing log is from a weighted (non-uniform) draw plus user filters; unbiased replay needs logged propensities. Recommendation: log the draw probability for each shown slip from now on (inverse-propensity scoring becomes possible later). Hypothesis, no source for this app.
- Filter-bubble guards in a "joy/surprise" product: (1) mix: reserve a fixed share of draws (e.g. 15-25%) from tags with high posterior uncertainty or low exposure; (2) cap any tag's weight multiplier (e.g. within 0.3x-3x of neutral); (3) never take weights to zero (also required for future off-policy evaluation); (4) recency/novelty bonus for not-recently-drawn categories. Numeric values are judgment.

### Gaps

- No source on how much explore share is optimal for "surprise" products; no household-scale evaluation studies found.
- epsilon-greedy-in-recommenders evidence not found in searches.

## 4. Fair, privacy-preserving aggregation between two partners

### Takeaway

Classic group-recommender aggregation (average, least misery, average-without-misery, multiplicative) is simple, and for two people can be done server-side so only the combined weight is used; the real privacy risk is leakage through outputs, not through the formula.

### Cited Findings

- Masthoff's strategies: average (additive utilitarian), least misery, average without misery, multiplicative, plurality voting, Borda, Copeland — [Masthoff/Delic tutorial](https://www.ec.tuwien.ac.at/sites/ec.tuwien.ac.at/files/news-attachments/Tutorial%20GRSs.pdf)
- Masthoff's TV study: people use average, average-without-misery and least misery and care about fairness and avoiding individual misery — [UMUAI 2004](https://abdn.elsevierpure.com/files/4013726/UMUAI04.pdf); [Group Modeling record](https://abdn.elsevierpure.com/en/publications/group-modeling-selecting-a-sequence-of-television-items-to-suit-a/)
- Survey view: average works well when preferences are similar and worse when diverse; least misery uses the least satisfied member's score — [Recent Developments in Recommender Systems](https://arxiv.org/pdf/2306.12680)
- One empirical comparison on categorical group preferences found Copeland, Borda and AVG_MISERY+ best, and pure MISERY and PLEASURE worst — [arXiv 1509.08937](https://arxiv.org/pdf/1509.08937) (single study, different setting)
- Fairness perception varies; some work proposes adaptively choosing the aggregation strategy per group — [Barile et al., UMUAI](https://link.springer.com/content/pdf/10.1007/s11257-023-09363-0.pdf)
- Privacy-preserving group rec literature exists: peer mixing before upload (anonymity-set measure), local differential privacy for intra-group aggregation, cooperative perturbation — [Shang et al.](https://arxiv.org/pdf/1305.0540); [LDP + random transmission](https://www.aminer.org/pub/5ff68510d4150a363cbfc236/achieving-privacy-preserving-group-recommendation-with-local-differential-privacy-and-random-transmission). These target untrusted servers; here the server is trusted and the threat is the partner.

### Inferences (judgment)

- Nash/product aggregation: score_group = sqrt(u_a * u_b) (or the multiplicative strategy) naturally penalizes one partner's low utility and is close to least misery but smoother; a blend like "average without misery" (drop slips where either posterior mean is below a floor, then average/Nash) is easy to explain. Nash with a floor is my suggested default; Masthoff-type evidence supports misery-avoidance being valued but there is no direct evidence for this exact app.
- Leakage risk: a two-person group means the combined score plus one's own score reveals the other's (for sum/product, partner utility is solvable). Mitigations: only expose a weighted _draw_, never scores; add the sampling noise (TS and the random draw already do this); do not display "why" explanations that cite partner-specific tags; do not expose per-partner posteriors in API/export (consistent with CLAUDE.md "never return or export the partner's level"). Repeated draws with low-noise weights can still let a partner infer vetoes (a slip never drawn). Keep a floor probability and noise to limit this. Differential-privacy-style noise is possible but quantitative guarantees at n=2 are weak (judgment).
- Estimates must be learned per partner then combined at draw time inside the pure module, so no cross-reading.

### Gaps

- No source on privacy leakage from group-recommender outputs between exactly two members; the inference-attack point above is my reasoning, not cited.
- Nash bargaining-specific group-recommendation literature was not retrieved.

## 5. Verdict: do simple methods beat ML here, and what would justify a neural model?

### Takeaway

Yes: for one household with tens to hundreds of interactions, a hierarchical Bayesian tag model with Thompson-style sampling and decayed counts, plus a fair aggregation rule and an exploration floor, is the appropriate choice; neural models have no data to learn from. Text embeddings are a useful retrieval add-on (cold-start priors, tag suggestions, dedup, search), not the taste learner.

### Cited Findings

- Neural recommenders frequently fail to beat well-tuned simple baselines — [Ferrari Dacrema et al.](https://arxiv.org/abs/1907.06902)
- TS is easy to implement and a strong baseline — [Chapelle & Li](https://papers.nips.cc/paper/2011/hash/e53a0a2978c28872a4505bdb51db06dc-Abstract.html)
- Feature-based bandits help most when data is scarce — [LinUCB paper](https://arxiv.org/pdf/1003.0146)

### Inferences (judgment)

- Recommended build order: (1) tag Beta posteriors per partner with pseudo-counts from event types and decay, shrunk to household; (2) group aggregation (Nash with misery floor) producing draw weights, plus explore floor and weight caps; (3) log draw propensities and run prequential evaluation; (4) optional local sentence-embedding model for new-slip priors/tag suggestion/dedup.
- What would justify a neural model: many households sharing data (thousands of users, enabling real CF/embedding learning), large idea catalogue with free text and photos (multimodal), a measurable gap between the simple model and a held-out oracle shown by propensity-logged evaluation, and enough ops budget to host and privacy-review it. None applies to a single private household; pretrained embeddings used frozen are the only neural component that pays off, and even that is optional.
- Risk to flag: simple models can also overfit tiny data (a tag with 2 observations); counter with priors, shrinkage, caps.

### Gaps

- No direct empirical study of simple-vs-neural at household scale found; verdict rests on general literature plus reasoning.
