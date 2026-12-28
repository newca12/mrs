//! Proof search engine with the given-clause loop.
//!
//! This crate implements the Otter-style given-clause algorithm:
//!
//! 1. Select a clause from the unprocessed set
//! 2. Generate all inferences with the processed set
//! 3. Add the clause to the processed set
//! 4. Add new clauses to the unprocessed set
//! 5. Repeat until empty clause found, saturated, or resource limit hit
//!
//! # Example
//!
//! ```
//! use std::sync::Arc;
//! use mrs_core::clause::ClauseIdGen;
//! use mrs_calculus::ordering::SymbolConfig;
//! use mrs_core::SymbolTable;
//! use mrs_search::{SearchConfig, SearchResult, SelectionStrategy};
//! use mrs_search::state::SearchState;
//! use mrs_search::given_clause::search;
//!
//! let id_gen = ClauseIdGen::new();
//! let config_arc = Arc::new(SymbolConfig::default());
//! let symbols_arc = Arc::new(SymbolTable::new());
//! let mut state = SearchState::new(vec![], id_gen, config_arc, symbols_arc, true);
//! let config = SearchConfig::default();
//! let result = search(&mut state, &config);
//! assert!(matches!(result, SearchResult::GaveUp));
//! ```

pub(crate) use rustc_hash::FxHashMap as HashMap;
pub(crate) use rustc_hash::FxHashSet as HashSet;

pub mod avatar;
pub(crate) mod certified;
pub(crate) mod certified_eq;
pub(crate) mod certified_sat;
pub mod combinator_reduction;
pub mod condensed_detachment;
pub mod cwa;
pub mod der;
pub mod epr_ground;
pub(crate) mod functional_relations;
pub mod fvo;
pub mod given_clause;
pub mod goal_distance;
pub mod instgen;
pub mod online;
pub mod prephase;

pub use mrs_prephase::preprocessing;
pub use mrs_prephase::{Analysis, MetaInput};
pub mod resource;
pub(crate) mod sat_subsumption;
pub mod select;
pub mod sine;
pub mod state;
pub mod strategy;
pub mod symbol_config;
pub mod unprocessed;
pub mod weight;

use std::time::Duration;

use mrs_core::clause::{Clause, ClauseId};

pub use goal_distance::GoalDistanceMap;

pub use epr_ground::{EprBudget, EprTelemetry, epr_budget, try_epr_ground_refutation};
pub use instgen::{
    InstGenTelemetry, classify_epr_profile, has_equality, is_epr, is_pure_relational_epr,
    try_instgen_epr, try_instgen_epr_with_telemetry,
};
pub use mrs_calculus::literal_selection::LiteralSelection;
pub use mrs_calculus::ordering::{LpoBudgetGuard, TermOrdering, lpo_budget_expired};
pub use online::{
    OnlineAction, OnlineControlConfig, OnlineControlMode, OnlineEvent, OnlineMetrics, OnlineRegime,
};

/// Default step budget for one LPO comparison.
///
/// The memo in `mrs_calculus::ordering` bounds an LPO comparison by the number
/// of distinct `(s, t)` pairs, which is finite but not related to the wall
/// clock: `|subterms(s)| x |subterms(t)|` can still be large enough that one
/// comparison overruns the search's deadline, and every deadline check in the
/// given-clause loop sits at the *top* of an iteration, so none of them can fire
/// once a comparison is running. This caps the work per comparison as a
/// backstop against a term shape larger than any seen so far.
///
/// Set well above what real comparisons need. A deliberately pathological
/// wide-against-narrow pair costs 280 steps at depth 4, 172 016 at depth 12 and
/// 3 538 924 at depth 16 — all completed in milliseconds once memoized, and all
/// far below this limit. The backstop is therefore meant to bite only on a shape
/// whose pair count is orders of magnitude larger still, where a single
/// comparison would otherwise run for minutes.
///
/// On expiry the comparison returns no answer and the search returns `Timeout`.
/// LPO orients superposition inferences, so it must never invent an answer to
/// stay inside a budget.
pub const LPO_STEP_BUDGET: u64 = 64_000_000;
pub use mrs_cnf::goal_transform::GoalTransformMode;
pub use preprocessing::{PreprocessingConfig, PreprocessingStats, preprocess_clauses};
pub use resource::{
    AddressSpaceLimit, CASC_MEMORY_MB, CASC_PHYSICAL_CORES, CpuPinning, HardwareMode,
    HardwareProfile, RAM_PER_WORKER_MB, ResourceLimits, current_memory_mb, default_worker_count,
    limit_address_space_mb, memory_budget_mb, pin_to_physical_cores, resolve_profile,
    usable_physical_cores,
};
pub use select::{QueueType, SelectionStrategy};
pub use strategy::{CandidateReceiver, CandidateRefutation, run_schedule_with_candidate_receiver};
pub use symbol_config::{PrecedenceScheme, SymbolWeightScheme, compute_symbol_config};

/// Per-strategy counters for failure diagnosis and throughput analysis.
///
/// All counters are for the **single** strategy that ran; `ScheduleReport`
/// aggregates them across the whole portfolio run.
#[derive(Clone, Debug, Default)]
pub struct SearchStats {
    /// Whether this strategy used the opt-in combined SAT simplifier.
    pub sat_simplification_enabled: bool,
    /// Wide clause pairs considered by the combined SAT simplifier.
    pub sat_simplification_attempts: u64,
    /// Total microseconds spent building/solving combined SAT simplifications.
    pub sat_simplification_elapsed_us: u64,
    /// Ordinary-subsumption queries that entered CaDiCaL.
    pub sat_subsumption_solver_entries: u64,
    /// Validated ordinary subsumption models.
    pub sat_subsumption_sat: u64,
    /// CaDiCaL UNSAT results for ordinary subsumption.
    pub sat_subsumption_unsat: u64,
    /// Ordinary-subsumption pairs rejected before SAT due to no literal match.
    pub sat_subsumption_no_match: u64,
    /// Ordinary-subsumption queries stopped by deadline or cancellation.
    pub sat_subsumption_unknown: u64,
    /// Ordinary-subsumption encodings refused at a declared limit.
    pub sat_subsumption_limited: u64,
    /// Ordinary-subsumption SAT models rejected by witness reconstruction.
    pub sat_subsumption_invalid: u64,
    /// Targets deleted by SAT-based ordinary subsumption.
    pub sat_subsumption_deleted: u64,
    /// SR stages reached after ordinary subsumption did not apply.
    pub sat_sr_attempts: u64,
    /// SR queries that entered CaDiCaL.
    pub sat_sr_solver_entries: u64,
    /// Validated SR SAT models.
    pub sat_sr_sat: u64,
    /// CaDiCaL UNSAT results for SR.
    pub sat_sr_unsat: u64,
    /// SR pairs rejected before SAT due to no pivot/match options.
    pub sat_sr_no_match: u64,
    /// SR queries stopped by deadline or cancellation.
    pub sat_sr_unknown: u64,
    /// SR encodings refused at a declared limit.
    pub sat_sr_limited: u64,
    /// SR SAT models rejected by witness reconstruction.
    pub sat_sr_invalid: u64,
    /// Validated target-literal removals by SAT-based SR.
    pub sat_sr_simplified: u64,
    pub queue_tombstones_removed: u64,
    /// Final storage counts, not memory-byte estimates.
    pub retained_terms: u64,
    pub retained_proof_clauses: u64,
    /// Retained passive queue entries at shutdown (including tombstones).
    pub passive_queue_entries: u64,
    /// Opt-in SHA-256 of selected clauses before simplification, in order.
    /// Diagnostic evidence of selection trajectory, not a proof certificate or
    /// a guarantee that every inference/pruning decision was identical.
    pub trajectory_sha256: Option<String>,
    /// Explicit audit reason when completeness could not be established.
    pub incompleteness_reason: Option<IncompletenessReason>,
    /// Total given-clause loop iterations (includes skips).
    pub iterations: u64,
    /// Clauses added to the processed set.
    pub processed: u64,
    /// New clauses enqueued into the unprocessed set.
    pub generated: u64,
    /// Clauses rejected by the `max_term_weight` filter.
    pub weight_discarded: u64,
    /// Clauses deleted by forward subsumption.
    pub forward_subsumed: u64,
    /// Clauses remaining in the passive (unprocessed) queue when search ended.
    pub passive_size: u64,
    /// Clauses deleted by backward subsumption/demodulation.
    pub backward_deleted: u64,
    /// Clauses discarded by the Limited Resource Strategy (LRS) passive pruning.
    pub lrs_discarded: u64,
    /// Online controller mode requested for this strategy.
    pub online_mode: Option<OnlineControlMode>,
    /// Fixed-work trajectory windows classified by the online controller.
    pub online_observations: u64,
    /// Number of online runtime transitions actually applied (zero in observe mode).
    pub online_redirects: u64,
    /// Most recently classified live-search regime.
    pub online_last_regime: Option<OnlineRegime>,
    /// Bounded audit trail of applied online transitions.
    pub online_events: Vec<OnlineEvent>,
    /// Shared unit-equality chains published by this strategy.
    pub shared_published: u64,
    /// Shared unit-equality chains imported by this strategy.
    pub shared_imported: u64,
    /// Inference parent pairs omitted by experimental guidance.
    pub parent_guidance_pruned: u64,
    /// Parent pairs sampled for offline training.
    pub parent_guidance_sampled: u64,
    /// Times the demodulation memo was asked whether a term is irreducible.
    ///
    /// The pair with [`SearchStats::demod_memo_hits`] reads as a hit rate, which
    /// is the only way to tell a working memo from one that is invalidated as
    /// fast as it is filled.
    pub demod_memo_lookups: u64,
    /// Terms the demodulation memo already knew to be irreducible.
    pub demod_memo_hits: u64,
    /// Times the demodulation memo hit its entry cap and was cleared.
    pub demod_memo_evictions: u64,
    /// Where the run stood when it crossed the CASC reference wall clock.
    /// Recorded only in `casc-sim`, which searches past that point on purpose:
    /// without it a later resource stop and a plain timeout are indistinguishable
    /// in the report, and only one of them says anything about the hardware.
    pub casc_limit_state: Option<CascLimitState>,
}

/// Where a run stood when it passed the CASC reference wall clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CascLimitState {
    /// Milliseconds since the search started.
    pub elapsed_ms: u64,
    pub iterations: u64,
    pub processed: u64,
    pub generated: u64,
    pub passive: u64,
}

/// Summary for one strategy in the portfolio run.
#[derive(Clone, Debug)]
pub struct StrategyReport {
    /// Zero-based strategy index within the schedule.
    pub strategy_idx: usize,
    /// Base strategy ID (1-based) when this schedule came from the named CASC
    /// portfolio; zero for ad-hoc schedules that do not assign one.
    pub strategy_id: usize,
    /// The result of this strategy's search.
    pub result: SearchResult,
    /// Counters collected during the search.
    pub stats: SearchStats,
    /// Wall-clock time this strategy ran (milliseconds).
    pub elapsed_ms: u64,
}

/// Aggregate report returned by [`strategy::run_schedule`] alongside
/// the winning `SearchResult`.
///
/// Contains one entry per strategy that actually ran (strategies that were
/// never launched because a winner was found first are absent).
#[derive(Clone, Debug, Default)]
pub struct ScheduleReport {
    /// Number of search workers actually spawned for the schedule.
    pub workers: usize,
    /// Wall-clock duration of the schedule run in milliseconds.
    pub elapsed_ms: u64,
    pub strategies: Vec<StrategyReport>,
    /// Telemetry collected from the InstGen pre-pass, if run.
    pub instgen: Option<InstGenTelemetry>,
    /// Telemetry collected from the EPR grounding pre-pass, if run. This is the
    /// pre-pass that searches `epr_equality` problems, which InstGen refuses.
    pub epr: Option<EprTelemetry>,
    /// Certification tier that produced this schedule's result (`1`, `2`,
    /// or `3`), set only by the `--certify-ordered` path on success.
    /// Lets benchmark harnesses attribute coverage without TRACE output.
    pub cert_tier: Option<String>,
    /// Ordering the certifier ran under (`kbo`, `lpo`, or `ac-kbo`),
    /// recorded whenever the `--certify-ordered` path runs — including
    /// fail-closed runs, so remote analysis can tabulate attempts.
    pub cert_ordering: Option<String>,
}

impl ScheduleReport {
    /// Return stable machine-readable telemetry for one completed schedule.
    pub fn telemetry_detail(&self, result: &str) -> String {
        let total_processed: u64 = self.strategies.iter().map(|s| s.stats.processed).sum();
        let total_generated: u64 = self.strategies.iter().map(|s| s.stats.generated).sum();
        let total_passive: u64 = self.strategies.iter().map(|s| s.stats.passive_size).sum();
        let total_weight_discarded: u64 = self
            .strategies
            .iter()
            .map(|s| s.stats.weight_discarded)
            .sum();
        let total_lrs_discarded: u64 = self.strategies.iter().map(|s| s.stats.lrs_discarded).sum();
        let total_forward_subsumed: u64 = self
            .strategies
            .iter()
            .map(|s| s.stats.forward_subsumed)
            .sum();
        let total_shared_published: u64 = self
            .strategies
            .iter()
            .map(|s| s.stats.shared_published)
            .sum();
        let total_shared_imported: u64 = self
            .strategies
            .iter()
            .map(|s| s.stats.shared_imported)
            .sum();
        let parent_guidance_pruned: u64 = self
            .strategies
            .iter()
            .map(|s| s.stats.parent_guidance_pruned)
            .sum();
        let demod_memo_lookups: u64 = self
            .strategies
            .iter()
            .map(|s| s.stats.demod_memo_lookups)
            .sum();
        let demod_memo_hits: u64 = self
            .strategies
            .iter()
            .map(|s| s.stats.demod_memo_hits)
            .sum();
        let demod_memo_evictions: u64 = self
            .strategies
            .iter()
            .map(|s| s.stats.demod_memo_evictions)
            .sum();
        let parent_guidance_sampled: u64 = self
            .strategies
            .iter()
            .map(|s| s.stats.parent_guidance_sampled)
            .sum();
        let timeout = self
            .strategies
            .iter()
            .filter(|s| matches!(s.result, SearchResult::Timeout))
            .count();
        let saturated = self
            .strategies
            .iter()
            .filter(|s| matches!(s.result, SearchResult::Saturated(_)))
            .count();

        let mut detail = format!(
            "strategies={} workers={} strategy_ids={} result={} elapsed_ms={} timeout={} saturated={} \
             processed={} generated={} passive={} weight_discarded={} lrs_discarded={} \
             fwd_subsumed={} shared_published={} shared_imported={} parent_guidance_pruned={} parent_guidance_sampled={} \
             demod_memo_lookups={} demod_memo_hits={} demod_memo_evictions={}",
            self.strategies.len(),
            self.workers,
            {
                let mut strategy_ids = self
                    .strategies
                    .iter()
                    .map(|s| (s.strategy_idx, s.strategy_id))
                    .collect::<Vec<_>>();
                strategy_ids.sort_unstable_by_key(|(slot, _)| *slot);
                strategy_ids
                    .into_iter()
                    .map(|(slot, id)| format!("{slot}:{id}"))
                    .collect::<Vec<_>>()
                    .join(";")
            },
            result,
            self.elapsed_ms,
            timeout,
            saturated,
            total_processed,
            total_generated,
            total_passive,
            total_weight_discarded,
            total_lrs_discarded,
            total_forward_subsumed,
            total_shared_published,
            total_shared_imported,
            parent_guidance_pruned,
            parent_guidance_sampled,
            demod_memo_lookups,
            demod_memo_hits,
            demod_memo_evictions,
        );

        let trajectories = self
            .strategies
            .iter()
            .filter_map(|strategy| {
                strategy
                    .stats
                    .trajectory_sha256
                    .as_ref()
                    .map(|digest| (strategy.strategy_idx, digest))
            })
            .collect::<std::collections::BTreeMap<_, _>>();
        detail.push_str(&format!(
            " passive_queue_entries={}",
            self.strategies
                .iter()
                .map(|strategy| strategy.stats.passive_queue_entries)
                .sum::<u64>()
        ));
        detail.push_str(&format!(
            " queue_tombstones_removed={} retained_terms={} retained_proof_clauses={}",
            self.strategies
                .iter()
                .map(|s| s.stats.queue_tombstones_removed)
                .sum::<u64>(),
            self.strategies
                .iter()
                .map(|s| s.stats.retained_terms)
                .sum::<u64>(),
            self.strategies
                .iter()
                .map(|s| s.stats.retained_proof_clauses)
                .sum::<u64>()
        ));
        if !trajectories.is_empty() {
            detail.push_str(" trajectory_sha256=");
            detail.push_str(
                &trajectories
                    .into_iter()
                    .map(|(slot, digest)| format!("{slot}:{digest}"))
                    .collect::<Vec<_>>()
                    .join(";"),
            );
        }

        if let Some(ig) = &self.instgen {
            detail.push_str(&format!(
                " instgen_attempted={} instgen_route={} instgen_rounds={} instgen_instances={} instgen_vars={} instgen_clauses={} instgen_ms={} instgen_est={} instgen_budget_ms={} instgen_budget_rounds={} instgen_budget_instances={}",
                ig.attempted, ig.route, ig.rounds, ig.generated_instances, ig.sat_vars, ig.sat_clauses, ig.elapsed_ms,
                ig.est_instances, ig.budget_ms, ig.budget_rounds, ig.budget_instances
            ));
            if let Some(result) = ig.return_reason {
                detail.push_str(&format!(" instgen_result={}", result));
            }
            if let Some(reason) = ig.fallback_reason {
                detail.push_str(&format!(" instgen_fallback={}", reason));
            }
        }

        if let Some(epr) = &self.epr {
            detail.push_str(&format!(
                " epr_attempted={} epr_route={} epr_domain={} epr_est={} epr_full_grounding={} \
                 epr_generated={} epr_vars={} epr_clauses={} epr_rounds={} epr_falsifying={} \
                 epr_ms={} epr_proof_nodes={} epr_ematch_instances={} epr_pivots={} epr_splitting={} epr_split_clauses={} \
                 epr_solves={} epr_solver_entries={} epr_solve_ms={} \
                 epr_model_verified={} epr_model_assignments={} epr_extraction_ms={} epr_extraction={}",
                epr.attempted,
                epr.route,
                epr.domain,
                epr.est_instances,
                epr.full_grounding,
                epr.generated,
                epr.sat_vars,
                epr.sat_clauses,
                epr.rounds,
                epr.falsifying,
                epr.elapsed_ms,
                epr.proof_nodes,
                epr.ematch_instances,
                epr.pivots,
                epr.splitting,
                epr.split_clauses,
                epr.solves,
                epr.solve_entries,
                epr.solve_ms,
                epr.model_verified,
                epr.model_assignments,
                epr.extraction_ms,
                epr.extraction
            ));
            if epr.result != "none" {
                detail.push_str(&format!(" epr_result={}", epr.result));
            }
            if let Some(reason) = epr.fallback {
                detail.push_str(&format!(" epr_fallback={}", reason));
            }
        }

        if let Some(state) = self
            .strategies
            .iter()
            .filter_map(|s| s.stats.casc_limit_state)
            .min_by_key(|state| state.elapsed_ms)
        {
            detail.push_str(&format!(
                " casc_limit_passed_ms={} state_at_casc_limit=iterations:{},processed:{},generated:{},passive:{}",
                state.elapsed_ms,
                state.iterations,
                state.processed,
                state.generated,
                state.passive
            ));
        }

        let online_modes = self
            .strategies
            .iter()
            .filter_map(|strategy| {
                strategy
                    .stats
                    .online_mode
                    .map(|mode| (strategy.strategy_idx, mode.as_str()))
            })
            .collect::<std::collections::BTreeMap<_, _>>()
            .into_iter()
            .map(|(slot, mode)| format!("{slot}:{mode}"))
            .collect::<Vec<_>>()
            .join(";");
        if !online_modes.is_empty() {
            detail.push_str(" online_mode=");
            detail.push_str(&online_modes);
        }

        let online_observations = self
            .strategies
            .iter()
            .map(|strategy| strategy.stats.online_observations)
            .sum::<u64>();
        if online_observations > 0 {
            let regimes = self
                .strategies
                .iter()
                .filter_map(|strategy| {
                    strategy
                        .stats
                        .online_last_regime
                        .map(|regime| (strategy.strategy_idx, regime.as_str()))
                })
                .collect::<std::collections::BTreeMap<_, _>>()
                .into_iter()
                .map(|(slot, regime)| format!("{slot}:{regime}"))
                .collect::<Vec<_>>()
                .join(";");
            detail.push_str(&format!(
                " online_observations={} online_redirects={} online_regimes={}",
                online_observations,
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.online_redirects)
                    .sum::<u64>(),
                regimes,
            ));
            let mut events = self
                .strategies
                .iter()
                .flat_map(|strategy| {
                    strategy.stats.online_events.iter().map(move |event| {
                        (
                            strategy.strategy_idx,
                            event.iteration,
                            format!(
                                "{}:{}:{}/{}:p{}/g{}/s{}/w{}/q{}>{}",
                                strategy.strategy_idx,
                                event.iteration,
                                event.regime.as_str(),
                                event.action.as_str(),
                                event.metrics.processed,
                                event.metrics.generated,
                                event.metrics.forward_subsumed,
                                event.metrics.weight_discarded,
                                event.metrics.passive_before,
                                event.metrics.passive_after,
                            ),
                        )
                    })
                })
                .collect::<Vec<_>>();
            events.sort_unstable_by_key(|(slot, iteration, _)| (*slot, *iteration));
            let events = events
                .into_iter()
                .map(|(_, _, event)| event)
                .collect::<Vec<_>>()
                .join(";");
            if !events.is_empty() {
                detail.push_str(" online_events=");
                detail.push_str(&events);
            }
        }

        let sat_simplification_strategies = self
            .strategies
            .iter()
            .filter(|strategy| strategy.stats.sat_simplification_enabled)
            .map(|strategy| (strategy.strategy_idx, strategy.strategy_id))
            .collect::<Vec<_>>();
        if !sat_simplification_strategies.is_empty() {
            detail.push_str(&format!(
                " sat_simplify_strategy_ids={} sat_simplify_pairs={} sat_simplify_elapsed_us={} \
                 sat_subsumption_solver_entries={} sat_subsumption_sat={} sat_subsumption_unsat={} \
                 sat_subsumption_no_match={} sat_subsumption_unknown={} sat_subsumption_limited={} \
                 sat_subsumption_invalid={} sat_subsumption_deleted={} \
                 sat_sr_attempts={} sat_sr_solver_entries={} sat_sr_sat={} sat_sr_unsat={} \
                 sat_sr_no_match={} sat_sr_unknown={} sat_sr_limited={} sat_sr_invalid={} \
                 sat_sr_simplified={}",
                sat_simplification_strategies
                    .iter()
                    .map(|(slot, id)| format!("{slot}:{id}"))
                    .collect::<Vec<_>>()
                    .join(";"),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_simplification_attempts)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_simplification_elapsed_us)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_subsumption_solver_entries)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_subsumption_sat)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_subsumption_unsat)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_subsumption_no_match)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_subsumption_unknown)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_subsumption_limited)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_subsumption_invalid)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_subsumption_deleted)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_sr_attempts)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_sr_solver_entries)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_sr_sat)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_sr_unsat)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_sr_no_match)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_sr_unknown)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_sr_limited)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_sr_invalid)
                    .sum::<u64>(),
                self.strategies
                    .iter()
                    .map(|strategy| strategy.stats.sat_sr_simplified)
                    .sum::<u64>(),
            ));
        }

        if let Some(tier) = &self.cert_tier {
            detail.push_str(&format!(" cert_tier={tier}"));
        }
        if let Some(ordering) = &self.cert_ordering {
            detail.push_str(&format!(" cert_ordering={ordering}"));
        }

        detail
    }

    /// Human-readable one-line summary of the failure mode seen across all
    /// strategies.  Returns `None` when the search succeeded (Refutation).
    ///
    /// Used by `main.rs` to emit a `% SZS detail` line on stderr.
    pub fn failure_reason(&self) -> Option<String> {
        if self.strategies.is_empty() {
            return None;
        }
        // If any strategy found a refutation, there is no failure.
        if self
            .strategies
            .iter()
            .any(|s| matches!(s.result, SearchResult::Refutation(..)))
        {
            return None;
        }

        let total_processed: u64 = self.strategies.iter().map(|s| s.stats.processed).sum();
        let total_generated: u64 = self.strategies.iter().map(|s| s.stats.generated).sum();
        let total_passive: u64 = self.strategies.iter().map(|s| s.stats.passive_size).sum();
        let total_wt_disc: u64 = self
            .strategies
            .iter()
            .map(|s| s.stats.weight_discarded)
            .sum();
        let total_lrs_disc: u64 = self.strategies.iter().map(|s| s.stats.lrs_discarded).sum();
        let total_fwd_sub: u64 = self
            .strategies
            .iter()
            .map(|s| s.stats.forward_subsumed)
            .sum();

        // Count how many strategies reached each final state.
        let n_timeout = self
            .strategies
            .iter()
            .filter(|s| matches!(s.result, SearchResult::Timeout))
            .count();
        let n_resource_out = self
            .strategies
            .iter()
            .filter(|s| matches!(s.result, SearchResult::ResourceOut(_)))
            .count();
        let n_saturated = self
            .strategies
            .iter()
            .filter(|s| matches!(s.result, SearchResult::Saturated(_)))
            .count();

        // Which limit fired, aggregated across strategies. `memory` is reported
        // separately from the clause-shaped ceilings because a memory-bound run
        // is a statement about the hardware, not about the search.
        let mut out_reasons: std::collections::BTreeMap<&'static str, usize> =
            std::collections::BTreeMap::new();
        for strategy in &self.strategies {
            if let SearchResult::ResourceOut(reason) = strategy.result {
                *out_reasons.entry(reason.as_str()).or_default() += 1;
            }
        }
        let reason_detail = out_reasons
            .iter()
            .map(|(name, count)| format!("{name}={count}"))
            .collect::<Vec<_>>()
            .join(",");

        let inc_reason = self
            .strategies
            .iter()
            .find_map(|s| s.stats.incompleteness_reason.as_ref())
            .map(|r| format!(" incompleteness_reason={r:?}"))
            .unwrap_or_default();

        Some(format!(
            "strategies={} timeout={} resource_out={} saturated={} \
             processed={} generated={} passive={} weight_discarded={} lrs_discarded={} fwd_subsumed={} \
             resource_reasons={reason_detail}{inc_reason}",
            self.strategies.len(),
            n_timeout,
            n_resource_out,
            n_saturated,
            total_processed,
            total_generated,
            total_passive,
            total_wt_disc,
            total_lrs_disc,
            total_fwd_sub,
        ))
    }

    /// Returns the raw search result seen across all strategies in the schedule,
    /// before any post-search certification filtering.
    pub fn raw_search_result(&self) -> SearchResult {
        for s in &self.strategies {
            if matches!(s.result, SearchResult::Refutation(..)) {
                return s.result.clone();
            }
        }
        for s in &self.strategies {
            if matches!(s.result, SearchResult::Saturated(_)) {
                return s.result.clone();
            }
        }
        for s in &self.strategies {
            if matches!(s.result, SearchResult::ResourceOut(_)) {
                return s.result.clone();
            }
        }
        for s in &self.strategies {
            if matches!(s.result, SearchResult::GaveUp) {
                return s.result.clone();
            }
        }
        SearchResult::Timeout
    }
}

/// Detailed reason why a search configuration cannot soundly claim saturation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IncompletenessReason {
    /// Generated clauses were discarded by a maximum term-weight cap.
    MaxTermWeightDiscarded {
        /// Configured maximum clause weight.
        cap: u32,
        /// Number of discarded generated clauses.
        discarded: u64,
    },
    /// Set-of-Support restricts inference generation.
    SosRestricted(u32),
    /// Only unit-resolution inferences are generated.
    UnitOnlyResolution,
    /// SInE removed input axioms.
    SineFiltered,
    /// ML premise pruning removed input axioms.
    MlPremisePruned,
    /// Experimental parent guidance omitted candidate inferences.
    ParentGuidancePruned,
    /// A non-standard clause weight changes the simplification/search order.
    NonStandardWeightFn,
    /// Literal selection does not preserve complete inference generation.
    IncompleteLiteralSelection,
    /// LRS discarded passive clauses.
    LrsDiscarded(u64),
    /// Ordered maximal-literal restriction is not certified for this engine.
    OrderedInferenceRestriction,
}

/// Category of completeness evidence carried by a saturation result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaturationReason {
    /// A purely ground clause set was checked by the exact ground model path.
    Ground,
    /// A finite ground ordered-resolution closure agreed with its unrestricted reference closure.
    GroundOrderedResolution,
    /// A large EPR grounding was decided satisfiable by CaDiCaL and the
    /// model was independently re-verified clause by clause (Tier 2,
    /// SAT-direction only; unsatisfiable outcomes fail closed).
    SatBackedGrounding,
}

/// Evidence that a saturation result was produced by a complete search path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletenessWitness {
    reason: SaturationReason,
    /// A complete finite model of the input, when the certifying tier produced
    /// one. CASC credits a satisfiability result only when the system also
    /// outputs a model, so the model travels with the verdict instead of
    /// being verified and dropped. `None` means the claim rests on the
    /// completeness argument alone, which is sound but earns no model credit.
    model: Option<mrs_core::model::ModelCertificate>,
}

impl CompletenessWitness {
    /// Create evidence for the exact ground model path.
    pub(crate) fn ground() -> Self {
        Self {
            reason: SaturationReason::Ground,
            model: None,
        }
    }

    /// Create evidence for the bounded ground ordered-resolution certificate.
    pub(crate) fn ground_ordered_resolution() -> Self {
        Self {
            reason: SaturationReason::GroundOrderedResolution,
            model: None,
        }
    }

    /// Create evidence for the SAT-backed Tier-2 satisfiability certificate.
    pub(crate) fn sat_backed_grounding() -> Self {
        Self {
            reason: SaturationReason::SatBackedGrounding,
            model: None,
        }
    }

    /// Attach a finite model certificate produced by the certifying tier.
    pub(crate) fn with_model(mut self, model: Option<mrs_core::model::ModelCertificate>) -> Self {
        self.model = model;
        self
    }

    /// Return the evidence category.
    pub fn reason(&self) -> SaturationReason {
        self.reason
    }

    /// The finite model certificate, when the certifying tier produced one.
    pub fn model(&self) -> Option<&mrs_core::model::ModelCertificate> {
        self.model.as_ref()
    }
}

/// Result of a proof search.
#[derive(Clone, Debug)]
pub enum SearchResult {
    /// A refutation was found. Contains the ID of the empty clause and the proof TSTP string.
    Refutation(ClauseId, String),
    /// All clauses were processed without finding a contradiction and the
    /// search path supplied completeness evidence.
    Saturated(CompletenessWitness),
    /// The time limit was exceeded.
    Timeout,
    /// The search gave up (e.g. saturated with an incomplete strategy).
    GaveUp,
    /// The search exceeded a resource limit. The reason travels with the result
    /// because "hit a limit" and "ran out of memory" call for different
    /// responses: one is a tuning question, the other decides whether the
    /// problem is reachable on the target hardware at all.
    ResourceOut(ResourceReason),
}

/// Which resource limit stopped the search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceReason {
    /// The memory watchdog: resident set size reached the configured ceiling.
    Memory { limit_mb: u64, rss_mb: u64 },
    /// The term bank exceeded its ceiling.
    TermBank { limit: usize, len: usize },
    /// Too many clauses were processed.
    MaxProcessed { limit: u64, processed: u64 },
    /// The passive queue exceeded its ceiling.
    MaxPassive { limit: u64, passive: u64 },
    /// A limit was reached whose origin was not recorded.
    Unknown,
}

impl ResourceReason {
    /// A stable slug, for telemetry keys and report bucketing.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Memory { .. } => "memory",
            Self::TermBank { .. } => "term_bank",
            Self::MaxProcessed { .. } => "max_processed",
            Self::MaxPassive { .. } => "max_passive",
            Self::Unknown => "unknown",
        }
    }

    /// One-line explanation, with the numbers that fired it.
    pub fn describe(self) -> String {
        match self {
            Self::Memory { limit_mb, rss_mb } => {
                format!("memory limit {limit_mb} MB reached (rss {rss_mb} MB)")
            }
            Self::TermBank { limit, len } => {
                format!("term bank limit {limit} reached ({len} interned terms)")
            }
            Self::MaxProcessed { limit, processed } => {
                format!("processed-clause limit {limit} reached ({processed} processed)")
            }
            Self::MaxPassive { limit, passive } => {
                format!("passive-queue limit {limit} reached ({passive} queued)")
            }
            Self::Unknown => "resource limit reached (origin unrecorded)".to_string(),
        }
    }
}

/// Policy used by the Limited Resource Strategy (LRS) passive-queue pruner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LrsPolicy {
    /// Estimate remaining iterations from wall-clock throughput.
    #[default]
    WallClock,
    /// Use a fixed logical iteration budget, independent of CPU scheduling.
    FixedIterations {
        /// Total logical iterations available to the search.
        budget: u64,
    },
    /// Disable LRS passive queue pruning completely.
    Disabled,
}

/// Tunable boundaries used by the LRS passive-queue controller.
///
/// These values preserve the historical behavior under [`Default`]. Keeping
/// them in [`SearchConfig`] lets a bounded pre-phase policy select an earlier or
/// more conservative controller without replacing the hard resource ceilings or
/// changing the meaning of [`LrsPolicy`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LrsTuning {
    /// Given-clause iterations between two LRS decisions.
    pub maintenance_interval: u64,
    /// Minimum estimated remaining iterations retained in the passive target.
    pub target_floor: usize,
    /// Queue size at which projected pruning is attempted without memory pressure.
    pub active_threshold: usize,
    /// Hysteresis added to the projected target before pruning.
    pub prune_margin: usize,
    /// Fraction of a finite memory ceiling that activates pressure-based pruning.
    pub memory_pressure_percent: u64,
    /// RSS threshold used for pressure-based pruning when no memory ceiling exists.
    pub unbounded_memory_threshold_mb: u64,
    /// Percentage of the target reserved for the oldest passive clauses.
    pub age_reserve_percent: usize,
}

impl Default for LrsTuning {
    fn default() -> Self {
        Self {
            maintenance_interval: 100,
            target_floor: 2_000,
            active_threshold: 10_000,
            prune_margin: 1_000,
            memory_pressure_percent: 80,
            unbounded_memory_threshold_mb: 1_024,
            age_reserve_percent: 0,
        }
    }
}

/// A proof-preserving unit-equality chain shared between portfolio workers.
#[derive(Clone, Debug)]
pub struct SharedClauseChain {
    /// Logical epoch in which the chain was published.
    pub epoch: u64,
    /// Stable content key used for deterministic ordering and deduplication.
    pub key: String,
    /// Publisher symbol names in `SymbolId` index order.  Workers own private
    /// symbol tables, so raw symbol IDs cannot be shared without this mapping.
    pub symbol_names: Vec<String>,
    /// Ancestor chain, with the shared unit equality last.
    pub chain: Vec<Clause>,
}

/// How clause weights are computed for the passive-queue priority heaps.
///
/// All variants are sums over all symbol occurrences in all literals; they
/// differ in how individual occurrences are weighted:
///
/// * `Standard`     — every symbol costs 1, every variable costs `w0`.
///   This is the default and reproduces the historical behaviour.
///
/// * `FunctionDepth` — terms are weighted by `symbol_weight * (depth + 1)`.
///   Deeply nested terms become heavier, discouraging the prover from
///   building tall term towers during superposition chains.
///
/// * `HornPenalty`  — same as Standard, but clauses with more than one
///   positive literal pay a 3× multiplier penalty.  Horn clauses (≤1
///   positive literal) are preferred, which helps on FNE / mixed problems.
///
/// * `ConjSymbolBoost` — counts symbols that *also appear in a
///   goal-connected clause* (distance < 100) as weight 1; symbols that
///   do not appear in any goal clause are penalised (weight 3).
///   This approximates E's "prefer clauses that share symbols with the
///   conjecture" heuristic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ClauseWeightFn {
    /// Every symbol costs 1, variable costs `w0`.  (default)
    #[default]
    Standard,
    /// Depth-weighted: heavier for deeply nested terms.
    FunctionDepth,
    /// Quadratic depth-weighted: heavier for deeply nested terms with quadratic scaling.
    FunctionWeightPenalty,
    /// Exponential depth-weighted: extremely heavy for deeply nested terms with exponential scaling.
    FunctionWeightPenaltyExp,
    /// Horn preference: non-Horn clauses pay a 3× multiplier.
    HornPenalty,
    /// Horn progressive multiplier: non-Horn clauses pay a multiplier equal to positive literals.
    HornHeuristic,
    /// Horn exponential multiplier: non-Horn clauses pay a 2^(pos_count - 1) multiplier.
    HornHeuristicExp,
    /// Goal-symbol boost: symbols not in the conjecture closure are 3×.
    ConjSymbolBoost,
    /// Precedence-based symbol weight: each symbol's cost equals its KBO/LPO
    /// precedence rank.  Rare symbols have higher precedence and therefore cost
    /// more, so clauses that contain many rare symbols are treated as heavier
    /// and processed later.  This nudges the prover toward clauses whose
    /// vocabulary is dominated by common (low-precedence) symbols, which tend
    /// to interact well with the rewrite rules already in the active set.
    ///
    /// Note: the effect is complementary to `ConjSymbolBoost`.  Whereas
    /// `ConjSymbolBoost` rewards goal-symbol overlap, `SymbolWeight` penalises
    /// rare symbols regardless of whether they appear in the conjecture.
    SymbolWeight,
    /// Goal distance: scales the clause weight by its distance from the conjecture
    /// in the symbol reachability graph and derivation DAG.
    GoalDistance,
}

/// Configuration for the search engine.
#[derive(Clone, Debug)]
pub struct SearchConfig {
    /// Base strategy identity for benchmark telemetry; zero means ad hoc.
    pub strategy_id: usize,
    /// Maximum wall-clock time for the search.
    pub time_limit: Duration,
    /// Clause selection strategy.
    pub selection: SelectionStrategy,
    /// Literal selection strategy for inference restriction.
    pub literal_selection: LiteralSelection,
    /// Term ordering for orienting equalities.
    pub ordering: TermOrdering,
    /// Maximum total symbol weight of any generated clause.
    ///
    /// Inferred clauses whose total weight (sum of all symbol occurrences
    /// across all literals) exceeds this limit are discarded immediately.
    /// This prevents unbounded term growth during superposition.
    /// `None` means no limit.
    pub max_term_weight: Option<u32>,
    /// Maximum number of literals for which subsumption resolution is attempted.
    ///
    /// `subsumption_resolution_id` builds a modified copy of the target clause
    /// for every literal it tries to remove, so one attempt against a target of
    /// width `w` costs `O(w^2)` literal copies, and a forward pass repeats that
    /// for every candidate in the index. On a wide clause that is quadratic work
    /// to remove a single literal, which is a negligible simplification gain.
    ///
    /// Subsumption resolution is a redundancy criterion, so skipping it on wide
    /// clauses only weakens redundancy elimination: the clause is still
    /// generated and the calculus stays refutationally complete. `None` means no
    /// width limit.
    pub max_subsumption_resolution_literals: Option<usize>,
    /// Bypass subsumption resolution on newly generated clauses only.
    /// Given-side and backward SR retain their independent width settings.
    pub skip_generated_subsumption_resolution: bool,
    /// Maximum number of literals for which condensation is attempted.
    ///
    /// `condense_id` tries every pair of literals and, for each pair, runs a
    /// backtracking subsumption test, so the cost is quadratic in the clause
    /// width with an expensive constant. Condensation is a redundancy
    /// criterion, so skipping it on wide clauses only weakens redundancy
    /// elimination; the clause is still generated and the calculus stays
    /// refutationally complete. `None` means no width limit.
    pub max_condensation_literals: Option<usize>,
    /// Keep AC operators syntactic when they participate in distributivity.
    /// The portfolio alternates this flag across strategy slots so one half
    /// retains canonical AC normalization and the other exposes
    /// distributivity/cancellation positions.  Opt-in diagnostics use
    /// `MRS_NO_AC_NORMALIZE` to force the syntactic side everywhere.
    pub distributed_ac_syntactic: bool,
    /// Whether to enable AVATAR clause splitting via an embedded SAT solver.
    pub use_avatar: bool,
    /// Emit a replayable CaDiCaL SAT trace for the final AVATAR certificate.
    /// Disabled by default because trace generation is a verification cost.
    pub emit_avatar_trace: bool,
    /// If true, only generate resolvents where at least one parent is a unit
    /// (single-literal clause).  This restricts the inference to unit resolution,
    /// which dramatically reduces passive-set growth on FNE-encoded problems whose
    /// proofs consist entirely of unit-chain derivations.  The restriction is
    /// incomplete for general clause sets but correct (sound) everywhere.
    pub unit_only_resolution: bool,
    /// Weight function used when inserting clauses into the passive-queue heaps.
    ///
    /// Defaults to `Standard` (unchanged historical behaviour).
    pub weight_fn: ClauseWeightFn,
    /// Set-of-Support (SOS) restriction.
    ///
    /// When `true`, the weight-based priority queue only offers clauses whose
    /// `distance` is below this threshold for the *weight* pop.  Age picks
    /// (FIFO) are unrestricted.  Setting this to `u32::MAX` disables SOS
    /// (equivalent to `false`).
    ///
    /// Suggested value: `100` — keeps all conjecture descendants (distance 0–99)
    /// in the SOS.  Axiom-only clauses (distance ≥ 100) are still reachable via
    /// the age queue slot of AgeWeight/GoalDirected strategies.
    pub sos_depth: u32,
    /// Enable the ordered-inference maximal-literal restriction. EXPERIMENTAL
    /// and **off by default**: the current implementation is refutationally
    /// INCOMPLETE (it caused false `Satisfiable` verdicts on EPR problems,
    /// e.g. SYN861/862/866), because the predicate-atom ordering it uses is not
    /// a sound literal ordering. Kept behind the flag for future, correct work.
    /// Enable for experiments via the `MRS_ORDERED` env var.
    pub ordered_inferences: bool,
    /// Run the bounded, independently cross-checked ground ordered-resolution
    /// certifier instead of the heuristic given-clause path. Unsupported
    /// non-ground/equality inputs fail closed as `GaveUp`.
    pub certify_ordered_inferences: bool,
    /// SInE tolerance level. `None` means SInE is disabled.
    pub sine_tolerance: Option<f64>,
    /// SInE depth limit.
    pub sine_depth_limit: Option<usize>,
    /// LRS target calculation policy.
    pub lrs_policy: LrsPolicy,
    /// Runtime boundaries used by the LRS controller.
    pub lrs_tuning: LrsTuning,
    /// Opt-in fixed-work observation and reversible redirection during search.
    pub online_control: OnlineControlConfig,
    /// Run the bounded condensed-detachment pre-pass before this schedule.
    /// Normally selected by the pre-phase for a recognized compact-Horn shape;
    /// disabled by default and independent of the legacy environment opt-in.
    pub enable_condensed_detachment_prepass: bool,
    /// Optional pre-phase-modulated fact ceiling for condensed detachment.
    /// `None` preserves the pre-pass's historical default.
    pub cd_max_facts: Option<usize>,
    /// Optional pre-phase-modulated inference ceiling for condensed detachment.
    /// `None` preserves the pre-pass's historical default.
    pub cd_max_inferences: Option<u64>,
    /// Optional pre-phase-resolved total-budget allocation for condensed
    /// detachment. `None` preserves the pre-pass's historical budget.
    pub cd_budget_ms: Option<u64>,
    /// Run the bounded combinator ground-congruence pre-pass before this
    /// schedule. Selected by the pre-phase for tiny applicative shapes;
    /// independent of the legacy environment opt-in.
    pub enable_combinator_reduction_prepass: bool,
    /// Optional Twee-style goal-directed preprocessing transformation.
    pub goal_transformation: Option<GoalTransformMode>,
    /// Number of given-clause iterations between shared-pool polls.
    /// `0` disables cross-strategy clause sharing (the default: every named
    /// `casc_*` schedule inherits this unless it sets an explicit interval).
    /// Set `MRS_SHARED_POOL_INTERVAL=<N>` to re-enable sharing experimentally.
    pub shared_pool_poll_interval: u64,
    /// Scheme used to compute problem-specific symbol precedence for reduction orderings.
    pub precedence_scheme: PrecedenceScheme,
    /// Scheme used to compute symbol weights for reduction orderings (KBO).
    pub symbol_weight_scheme: SymbolWeightScheme,
    /// Resource containment limits (clause ceilings, term bank ceiling, memory watchdog).
    pub resource_limits: ResourceLimits,
    /// Ceiling on serialized TSTP proof bytes for refutations produced by
    /// this strategy. `Some(n)` formats the proof through the bounded
    /// writer, so an over-ceiling proof is omitted (empty text) rather
    /// than retained as a proof-sized string; `None` (default) keeps the
    /// unbounded legacy behaviour for library callers. The CLI sets this
    /// from `--proof-bytes-limit` on every schedule config.
    pub proof_bytes_limit: Option<usize>,
    /// The CASC wall clock, when simulating it. `casc-sim` searches past this
    /// point so a resource-bound failure surfaces instead of being recorded as a
    /// timeout; the search records where it stood here so the two verdicts can
    /// be told apart afterwards. `None` in every other mode.
    pub casc_reference_limit: Option<Duration>,
}

impl SearchConfig {
    /// Whether ordered inference is enabled for this search, including the
    /// process-wide diagnostic override.
    pub fn ordered_inferences_enabled(&self) -> bool {
        effective_ordered_inferences(
            self.ordered_inferences,
            std::env::var_os("MRS_ORDERED").is_some(),
        )
    }

    /// Check whether this configuration avoids known incomplete restrictions.
    /// This is only a configuration audit; it is not by itself a completeness
    /// proof for the full given-clause implementation.
    pub fn check_completeness(
        &self,
        weight_discarded: u64,
        lrs_discarded: u64,
        ml_pruned: bool,
        parent_guidance_pruned: u64,
    ) -> Result<(), IncompletenessReason> {
        if let Some(cap) = self.max_term_weight
            && weight_discarded > 0
        {
            return Err(IncompletenessReason::MaxTermWeightDiscarded {
                cap,
                discarded: weight_discarded,
            });
        }
        if self.sos_depth < u32::MAX {
            return Err(IncompletenessReason::SosRestricted(self.sos_depth));
        }
        if self.unit_only_resolution {
            return Err(IncompletenessReason::UnitOnlyResolution);
        }
        if self.sine_tolerance.is_some() {
            return Err(IncompletenessReason::SineFiltered);
        }
        if ml_pruned {
            return Err(IncompletenessReason::MlPremisePruned);
        }
        if parent_guidance_pruned > 0 {
            return Err(IncompletenessReason::ParentGuidancePruned);
        }
        if self.weight_fn != ClauseWeightFn::Standard {
            return Err(IncompletenessReason::NonStandardWeightFn);
        }
        if matches!(
            self.literal_selection,
            LiteralSelection::MaxNegativeOrMaxPositive
        ) {
            return Err(IncompletenessReason::IncompleteLiteralSelection);
        }
        if lrs_discarded > 0 {
            return Err(IncompletenessReason::LrsDiscarded(lrs_discarded));
        }
        if self.ordered_inferences_enabled() {
            return Err(IncompletenessReason::OrderedInferenceRestriction);
        }
        Ok(())
    }
}

fn effective_ordered_inferences(configured: bool, environment_override: bool) -> bool {
    configured || environment_override
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            strategy_id: 0,
            time_limit: Duration::from_secs(5),
            selection: SelectionStrategy::AgeWeight(5),
            literal_selection: LiteralSelection::AllNegative,
            ordering: TermOrdering::KBO,
            max_term_weight: Some(200),
            max_subsumption_resolution_literals: Some(20),
            skip_generated_subsumption_resolution: false,
            max_condensation_literals: Some(10),
            distributed_ac_syntactic: false,
            use_avatar: true,
            emit_avatar_trace: false,
            unit_only_resolution: false,
            weight_fn: ClauseWeightFn::Standard,
            sos_depth: u32::MAX, // disabled
            // Ordered maximal-literal inference remains available for
            // refutation search, but is not certified for positive results.
            ordered_inferences: false,
            certify_ordered_inferences: false,
            sine_tolerance: None,
            sine_depth_limit: None,
            goal_transformation: None,
            lrs_policy: LrsPolicy::WallClock,
            lrs_tuning: LrsTuning::default(),
            online_control: OnlineControlConfig::default(),
            enable_condensed_detachment_prepass: false,
            cd_max_facts: None,
            cd_max_inferences: None,
            cd_budget_ms: None,
            enable_combinator_reduction_prepass: false,
            // Default: no cross-strategy clause sharing. Sharing stays
            // available opt-in via `MRS_SHARED_POOL_INTERVAL=<N>` or an
            // explicit per-schedule `shared_pool_poll_interval`.
            shared_pool_poll_interval: 0,
            precedence_scheme: PrecedenceScheme::InvFreq,
            symbol_weight_scheme: SymbolWeightScheme::Uniform,
            resource_limits: ResourceLimits::default(),
            casc_reference_limit: None,
            proof_bytes_limit: None,
        }
    }
}

#[cfg(test)]
mod tests {

    // ---- resource-limit reasons ----

    #[test]
    fn resource_reasons_name_the_limit_that_fired() {
        // Each reason must be self-describing: a benchmark sweep reads only
        // `failure_detail`, so it has to be able to tell a memory-bound run from
        // a clause-bound one without consulting anything else.
        let cases = [
            (
                ResourceReason::Memory {
                    limit_mb: 131_072,
                    rss_mb: 131_100,
                },
                "memory",
                "131072",
            ),
            (
                ResourceReason::TermBank {
                    limit: 4096,
                    len: 4100,
                },
                "term_bank",
                "4096",
            ),
            (
                ResourceReason::MaxProcessed {
                    limit: 1000,
                    processed: 1001,
                },
                "max_processed",
                "1000",
            ),
            (
                ResourceReason::MaxPassive {
                    limit: 500,
                    passive: 640,
                },
                "max_passive",
                "500",
            ),
        ];
        for (reason, slug, needle) in cases {
            assert_eq!(reason.as_str(), slug);
            let described = reason.describe();
            assert!(
                described.contains(needle),
                "{slug} description must carry its limit: {described}"
            );
        }
        assert_eq!(ResourceReason::Unknown.as_str(), "unknown");
        assert!(ResourceReason::Unknown.describe().contains("unrecorded"));
    }

    #[test]
    fn resource_out_results_compare_by_their_reason() {
        let memory = SearchResult::ResourceOut(ResourceReason::Memory {
            limit_mb: 1,
            rss_mb: 2,
        });
        let clauses = SearchResult::ResourceOut(ResourceReason::MaxProcessed {
            limit: 1,
            processed: 2,
        });
        // `SearchResult` deliberately is not `PartialEq` -- it carries proof
        // text -- so the payload is inspected rather than compared.
        assert!(matches!(
            memory,
            SearchResult::ResourceOut(ResourceReason::Memory { .. })
        ));
        assert!(matches!(
            clauses,
            SearchResult::ResourceOut(ResourceReason::MaxProcessed { .. })
        ));
    }

    use super::*;

    #[test]
    fn completeness_audit_accepts_unpruned_default_configuration() {
        let config = SearchConfig::default();
        config
            .check_completeness(0, 0, false, 0)
            .expect("default configuration should pass the configuration audit");
    }

    #[test]
    fn completeness_audit_rejects_parent_guidance_pruning() {
        assert_eq!(
            SearchConfig::default().check_completeness(0, 0, false, 1),
            Err(IncompletenessReason::ParentGuidancePruned)
        );
    }

    #[test]
    fn default_configuration_disables_cross_strategy_sharing_and_online_control() {
        let config = SearchConfig::default();
        assert_eq!(config.shared_pool_poll_interval, 0);
        assert_eq!(config.online_control, OnlineControlConfig::default());
    }

    #[test]
    fn schedule_telemetry_preserves_online_decision_evidence() {
        let event = OnlineEvent {
            iteration: 100,
            regime: OnlineRegime::Explosive,
            action: OnlineAction::TightenLrs,
            metrics: OnlineMetrics {
                processed: 100,
                generated: 1_000,
                passive_before: 500,
                passive_after: 5_000,
                ..OnlineMetrics::default()
            },
        };
        let report = ScheduleReport {
            strategies: vec![StrategyReport {
                strategy_idx: 0,
                strategy_id: 1,
                result: SearchResult::Timeout,
                stats: SearchStats {
                    online_mode: Some(OnlineControlMode::Active),
                    online_observations: 1,
                    online_redirects: 1,
                    online_last_regime: Some(OnlineRegime::Explosive),
                    online_events: vec![event],
                    ..SearchStats::default()
                },
                elapsed_ms: 1,
            }],
            ..ScheduleReport::default()
        };

        let detail = report.telemetry_detail("Timeout");
        assert!(detail.contains("online_mode=0:active"));
        assert!(detail.contains("online_observations=1 online_redirects=1"));
        assert!(detail.contains("online_regimes=0:explosive"));
        assert!(detail.contains("online_events=0:100:explosive/tighten_lrs"));
    }

    #[test]
    fn completeness_audit_rejects_ordered_inference() {
        let config = SearchConfig {
            ordered_inferences: true,
            ..SearchConfig::default()
        };
        assert_eq!(
            config.check_completeness(0, 0, false, 0),
            Err(IncompletenessReason::OrderedInferenceRestriction)
        );
    }

    #[test]
    fn effective_ordered_inference_includes_environment_override() {
        assert!(!effective_ordered_inferences(false, false));
        assert!(effective_ordered_inferences(true, false));
        assert!(effective_ordered_inferences(false, true));
        assert!(effective_ordered_inferences(true, true));
    }

    #[test]
    fn completeness_audit_rejects_each_known_pruning_source() {
        let base = SearchConfig {
            max_term_weight: Some(10),
            ..SearchConfig::default()
        };
        assert_eq!(
            base.check_completeness(1, 0, false, 0),
            Err(IncompletenessReason::MaxTermWeightDiscarded {
                cap: 10,
                discarded: 1,
            })
        );

        let sos = SearchConfig {
            sos_depth: 10,
            ..base.clone()
        };
        assert_eq!(
            sos.check_completeness(0, 0, false, 0),
            Err(IncompletenessReason::SosRestricted(10))
        );

        let unit_only = SearchConfig {
            unit_only_resolution: true,
            ..base.clone()
        };
        assert_eq!(
            unit_only.check_completeness(0, 0, false, 0),
            Err(IncompletenessReason::UnitOnlyResolution)
        );

        let sine = SearchConfig {
            sine_tolerance: Some(2.0),
            ..base.clone()
        };
        assert_eq!(
            sine.check_completeness(0, 0, false, 0),
            Err(IncompletenessReason::SineFiltered)
        );

        assert_eq!(
            base.check_completeness(0, 0, true, 0),
            Err(IncompletenessReason::MlPremisePruned)
        );
        assert_eq!(
            base.check_completeness(0, 0, false, 1),
            Err(IncompletenessReason::ParentGuidancePruned)
        );
        assert_eq!(
            base.check_completeness(0, 42, false, 0),
            Err(IncompletenessReason::LrsDiscarded(42))
        );
        assert_eq!(
            SearchConfig {
                weight_fn: ClauseWeightFn::FunctionDepth,
                ..base.clone()
            }
            .check_completeness(0, 0, false, 0),
            Err(IncompletenessReason::NonStandardWeightFn)
        );
        assert_eq!(
            SearchConfig {
                literal_selection: LiteralSelection::MaxNegativeOrMaxPositive,
                ..base
            }
            .check_completeness(0, 0, false, 0),
            Err(IncompletenessReason::IncompleteLiteralSelection)
        );
    }

    #[test]
    fn parent_guidance_telemetry_marks_experimental_run() {
        let mut report = ScheduleReport::default();
        report.strategies.push(StrategyReport {
            strategy_idx: 7,
            strategy_id: 8,
            result: SearchResult::GaveUp,
            stats: SearchStats {
                parent_guidance_pruned: 3,
                parent_guidance_sampled: 40,
                ..SearchStats::default()
            },
            elapsed_ms: 1,
        });
        let detail = report.telemetry_detail("GaveUp");
        assert!(detail.contains("parent_guidance_pruned=3"));
        assert!(detail.contains("parent_guidance_sampled=40"));
    }

    #[test]
    fn epr_solver_entry_counters_are_reported_in_telemetry() {
        let report = ScheduleReport {
            epr: Some(EprTelemetry {
                attempted: true,
                solves: 3,
                solve_entries: 2,
                solve_ms: 17,
                ..EprTelemetry::default()
            }),
            ..ScheduleReport::default()
        };

        let detail = report.telemetry_detail("GaveUp");
        assert!(detail.contains("epr_solves=3"));
        assert!(detail.contains("epr_solver_entries=2"));
        assert!(detail.contains("epr_solve_ms=17"));
    }

    #[test]
    fn combined_sat_simplification_telemetry_identifies_enabled_strategy() {
        let report = ScheduleReport {
            strategies: vec![StrategyReport {
                strategy_idx: 2,
                strategy_id: 14,
                result: SearchResult::GaveUp,
                stats: SearchStats {
                    sat_simplification_enabled: true,
                    sat_simplification_attempts: 4,
                    sat_simplification_elapsed_us: 37_000,
                    sat_subsumption_solver_entries: 3,
                    sat_subsumption_sat: 2,
                    sat_subsumption_deleted: 2,
                    sat_sr_attempts: 2,
                    sat_sr_solver_entries: 1,
                    sat_sr_sat: 1,
                    sat_sr_unsat: 1,
                    sat_sr_simplified: 1,
                    ..SearchStats::default()
                },
                elapsed_ms: 40,
            }],
            ..ScheduleReport::default()
        };

        let detail = report.telemetry_detail("GaveUp");
        assert!(detail.contains("sat_simplify_strategy_ids=2:14"));
        assert!(detail.contains("sat_simplify_pairs=4"));
        assert!(detail.contains("sat_simplify_elapsed_us=37000"));
        assert!(detail.contains("sat_subsumption_solver_entries=3"));
        assert!(detail.contains("sat_subsumption_deleted=2"));
        assert!(detail.contains("sat_sr_attempts=2"));
        assert!(detail.contains("sat_sr_solver_entries=1"));
        assert!(detail.contains("sat_sr_sat=1"));
        assert!(detail.contains("sat_sr_simplified=1"));
    }

    #[test]
    fn failure_reason_includes_incompleteness_reason() {
        let mut report = ScheduleReport::default();
        report.strategies.push(StrategyReport {
            strategy_idx: 0,
            strategy_id: 1,
            result: SearchResult::GaveUp,
            stats: SearchStats {
                incompleteness_reason: Some(IncompletenessReason::LrsDiscarded(12)),
                ..SearchStats::default()
            },
            elapsed_ms: 10,
        });
        let reason = report.failure_reason().unwrap();
        assert!(reason.contains("incompleteness_reason=LrsDiscarded(12)"));
    }

    #[cfg(feature = "parent-guidance")]
    #[test]
    fn parent_guidance_pruned_search_fails_completeness_audit() {
        assert_eq!(
            SearchConfig::default().check_completeness(0, 0, false, 1),
            Err(IncompletenessReason::ParentGuidancePruned)
        );
    }
}
