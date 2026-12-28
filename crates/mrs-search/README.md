# mrs-search

Proof search engine with given-clause loop and strategy portfolio.

## Given-clause loop

The Otter-style loop maintains two sets of clauses — *processed* (already used for inference) and *unprocessed* (waiting) — and iterates:

1. Select the best clause from *unprocessed* according to `SelectionStrategy`.
2. Generate all inferences with *processed* clauses.
3. Simplify and filter new clauses (demodulation, subsumption).
4. Move the selected clause to *processed*; add new clauses to *unprocessed*.
5. Stop on empty clause (refutation), saturation, timeout, or resource limit.

## Strategy portfolio

`StrategySchedule::default_schedule(total_time)` runs 15 strategies in parallel, division-tuned using greedy set-cover, each with a fresh `SearchState`. Strategies vary clause selection, literal selection, SInE tolerance, and term ordering. The first refutation found wins.

## Online search control

Live control is opt-in and complements the static pre-phase:

- `--online-control-observe` / `MRS_ONLINE_CONTROL=observe` classifies fixed-work trajectory windows without changing the search.
- `--online-control` / `MRS_ONLINE_CONTROL=active` additionally permits bounded adaptations; temporary LRS and selection changes are restored automatically.
- `--no-online-control` overrides an environment-enabled run for paired controls.
- `TRACE_ONLINE=1` prints each observation, including the classified regime and applied action.

The current controller can tighten or restore LRS boundaries, temporarily bias selection toward older clauses after repeated stalling, and relax a counterproductive set-of-support restriction. It never changes term ordering, calculus rules, symbol IDs, or the active proof state. Each strategy records observations, redirects, and an audit trail in `ScheduleReport` telemetry.

## Key API

```rust
// Run a single strategy
search(state: &mut SearchState, config: SearchConfig) -> SearchResult

enum SearchResult {
    Refutation(ClauseId),
    Saturated(CompletenessWitness),
    Timeout,
    GaveUp,
    ResourceOut,
}

// Positive saturation is returned only with completeness evidence. Ordinary
// search, ordered or otherwise, is refutation-only; the explicit certified
// ground fragment is the only current positive-saturation path.

// Portfolio
StrategySchedule::default_schedule(total_time: Duration) -> StrategySchedule

// Configuration
SearchConfig {
    time_limit: Duration,
    max_clauses: usize,          // default 50 000
    selection: SelectionStrategy, // AgeWeight(n), SmallestFirst, Fifo, …
    literal_selection: LiteralSelection,
    ordering: TermOrdering,
    sine_tolerance: Option<f64>,
    sine_depth_limit: Option<usize>,
}
```

## Dependencies

`mrs-core`, `mrs-calculus`, `mrs-index`
