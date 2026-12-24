//! The `mrs-search` side of the pre-phase: turn a routing [`Plan`] into the
//! engine's own types.
//!
//! The plan is produced by `mrs_prephase::route`, which knows nothing about
//! `SearchConfig`. This module is the only place the two vocabularies meet, so a
//! parameter is added in exactly one place and the rule table stays readable.
//!
//! It also owns the *dynamic* half of the pre-phase: [`Probe`], a bounded
//! search-behaviour measurement the static analysis cannot make. The static
//! vector says what a problem looks like; the probe says what the search is
//! actually doing on it. Both are needed, because the strongest predictor of
//! "this portfolio will not finish" is not a syntactic property of the input but
//! the shape of the search's own growth on it.

use std::time::Duration;

use crate::{
    GoalTransformMode, LiteralSelection, LrsPolicy, LrsTuning, PrecedenceScheme, QueueType,
    SearchConfig, SearchResult, SelectionStrategy, SymbolWeightScheme, TermOrdering,
};
use mrs_core::SymbolTable;
use mrs_core::clause::Clause;
use mrs_prephase::plan::{
    Algorithm, BoundaryModulation, LrsModulation, ModulationSource, Plan, PrePass, Selection,
    StrategyKind, WeightFn, WidthLimit, route,
};
use mrs_prephase::{Analysis, MetaInput};

/// What the pre-phase decided, plus the evidence it decided from.
///
/// Kept as a struct so `main.rs` can print the whole decision — analysis
/// highlights, routing, and probe outcome — from one place, and so a run's log
/// line is the complete audit trail of why it searched the way it did.
#[derive(Debug, Clone)]
pub struct Decision {
    pub analysis: Analysis,
    pub plan: Plan,
    pub probe: Option<Probe>,
}

/// Analyse a clausified problem and route it.
///
/// Cheap: `Analysis::extract` is one pass over the clause set plus the engine's
/// own redundancy reduction, and no search runs here.
pub fn decide(name: &str, meta: &MetaInput, clauses: &[Clause], symbols: &SymbolTable) -> Decision {
    let analysis = mrs_prephase::analyze(name, meta, clauses, symbols);
    let plan = route(&analysis);
    Decision {
        analysis,
        plan,
        probe: None,
    }
}

/// Build a schedule from a plan with historical search boundaries.
///
/// `workers` strategies are laid out, one per worker, taking the plan's priority
/// order cyclically: slot `i` runs entry `i % order.len()`. Each gets an equal
/// share of `budget`, and the last slot absorbs the rounding remainder so the
/// shares sum to the budget exactly.
///
/// A plan shorter than the worker count is legal and means "any of these
/// configurations, in this order, is acceptable" — the slots past its end start
/// again from the beginning rather than leaving workers idle. Experimental
/// boundary modulation remains disabled unless a caller explicitly selects the
/// corresponding `with_modulation` adapter.
pub fn schedule_from_plan(plan: &Plan, budget: Duration, workers: usize) -> Vec<SearchConfig> {
    schedule_from_plan_with_modulation(plan, budget, workers, false)
}

/// How a probe-refined profile is spread across portfolio slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProbeSpread {
    /// Every slot receives the refined profile (current behavior).
    #[default]
    Uniform,
    /// Only the first slot receives the refinement; all others retain the
    /// structural profile.
    Single,
    /// Even-numbered slots receive the refinement; odd slots retain the
    /// structural profile.
    Alternating,
}

impl ProbeSpread {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "uniform" | "all" => Ok(Self::Uniform),
            "single" | "one" | "first" => Ok(Self::Single),
            "alternating" | "alternate" | "half" => Ok(Self::Alternating),
            other => Err(format!(
                "unknown MRS_PREPHASE_PROBE_SPREAD {other:?}; expected uniform, single, or alternating"
            )),
        }
    }

    fn refines_slot(self, slot: usize) -> bool {
        match self {
            Self::Uniform => true,
            Self::Single => slot == 0,
            Self::Alternating => slot.is_multiple_of(2),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Uniform => "uniform",
            Self::Single => "single",
            Self::Alternating => "alternating",
        }
    }
}

/// Build a schedule with an explicit boundary-modulation switch.
///
/// Production callers resolve the policy switch before using this adapter. The
/// CLI enables modulation for active pre-phase routes by default and accepts an
/// explicit `MRS_PREPHASE_MODULATION=0` control. The switch also lets a paired
/// benchmark isolate modulation with the same route, pre-passes, and executable.
pub fn schedule_from_plan_with_modulation(
    plan: &Plan,
    budget: Duration,
    workers: usize,
    modulation_enabled: bool,
) -> Vec<SearchConfig> {
    schedule_from_plan_with_modulation_spread(
        plan,
        budget,
        workers,
        modulation_enabled,
        ProbeSpread::Uniform,
    )
}

/// Build a schedule while controlling how a probe refinement is distributed
/// across portfolio slots. Structural modulation is always applied to every
/// slot; only the difference between the structural and probe-refined LRS
/// profile is spread selectively.
pub fn schedule_from_plan_with_modulation_spread(
    plan: &Plan,
    budget: Duration,
    workers: usize,
    modulation_enabled: bool,
    spread: ProbeSpread,
) -> Vec<SearchConfig> {
    let order = &plan.strategy_order;
    assert!(
        !order.is_empty(),
        "a plan with no strategy cannot be scheduled"
    );
    let workers = workers.max(1);
    let millis = budget.as_millis() as u64;
    let slice = Duration::from_millis(millis / workers as u64);
    (0..workers)
        .map(|slot| {
            let kind = &order[slot % order.len()];
            let remaining = budget.saturating_sub(slice * slot as u32);
            let time = if slot + 1 == workers {
                remaining
            } else {
                slice
            };
            let mut config = config_from(kind);
            if modulation_enabled {
                apply_boundary_modulation(
                    &mut config,
                    modulation_for_slot(plan.modulation, slot, spread),
                    budget,
                );
            }
            config.time_limit = time;
            config
        })
        .collect()
}

/// Map one plan entry onto a `SearchConfig`.
pub fn config_from(kind: &StrategyKind) -> SearchConfig {
    let mut config = SearchConfig {
        strategy_id: kind.id,
        selection: match kind.selection {
            Selection::AgeWeight(n) => SelectionStrategy::AgeWeight(n),
            Selection::SmallestFirst => SelectionStrategy::SmallestFirst,
            Selection::GoalDirected(n) => SelectionStrategy::GoalDirected(n),
            Selection::WeightOnly => SelectionStrategy::MultiQueue(vec![(QueueType::Weight, 1)]),
        },
        literal_selection: match kind.literal_selection {
            mrs_prephase::plan::LiteralSelection::AllNegative => LiteralSelection::AllNegative,
            mrs_prephase::plan::LiteralSelection::MaxNegative => LiteralSelection::MaxNegative,
            mrs_prephase::plan::LiteralSelection::All => LiteralSelection::All,
            mrs_prephase::plan::LiteralSelection::Maximal => {
                LiteralSelection::MaxNegativeOrMaxPositive
            }
            mrs_prephase::plan::LiteralSelection::MaxLComplex => LiteralSelection::MaxLComplex,
        },
        ordering: match kind.ordering {
            mrs_prephase::plan::Ordering::Kbo => TermOrdering::KBO,
            mrs_prephase::plan::Ordering::Lpo => TermOrdering::LPO,
        },
        weight_fn: match kind.weight_fn {
            WeightFn::Standard => crate::ClauseWeightFn::Standard,
            WeightFn::FunctionDepth => crate::ClauseWeightFn::FunctionWeightPenalty,
            WeightFn::SymbolWeight => crate::ClauseWeightFn::SymbolWeight,
            WeightFn::ConjSymbolBoost => crate::ClauseWeightFn::ConjSymbolBoost,
            WeightFn::HornHeuristic => crate::ClauseWeightFn::HornHeuristic,
            WeightFn::HornPenalty => crate::ClauseWeightFn::HornPenalty,
        },
        max_term_weight: kind.max_term_weight,
        use_avatar: kind.avatar,
        sos_depth: kind.sos_depth.unwrap_or(u32::MAX),
        unit_only_resolution: kind.unit_only_resolution,
        precedence_scheme: match kind.precedence {
            mrs_prephase::plan::Precedence::InvFreq => PrecedenceScheme::InvFreq,
            mrs_prephase::plan::Precedence::ArityMin => PrecedenceScheme::ArityMin,
            mrs_prephase::plan::Precedence::ArityMax => PrecedenceScheme::ArityMax,
            mrs_prephase::plan::Precedence::Freq => PrecedenceScheme::Freq,
            mrs_prephase::plan::Precedence::GoalBoost => PrecedenceScheme::GoalBoost,
            // `PrecedenceScheme` has no `Uniform` variant: an all-equal
            // precedence is exactly `ArityMin` over a single-arity vocabulary,
            // and the catalogue never asks for a genuinely uniform precedence.
            mrs_prephase::plan::Precedence::Uniform => PrecedenceScheme::ArityMin,
        },
        symbol_weight_scheme: match kind.symbol_weight {
            mrs_prephase::plan::SymbolWeight::Uniform => SymbolWeightScheme::Uniform,
            mrs_prephase::plan::SymbolWeight::Arity => SymbolWeightScheme::Arity,
            mrs_prephase::plan::SymbolWeight::InvFreq => SymbolWeightScheme::InvFreq,
            mrs_prephase::plan::SymbolWeight::ConjectureBonus => {
                SymbolWeightScheme::ConjectureBonus
            }
        },
        goal_transformation: match kind.goal_transform {
            mrs_prephase::plan::GoalTransform::None => None,
            mrs_prephase::plan::GoalTransform::RecursiveSubterms => {
                Some(GoalTransformMode::RecursiveSubterms)
            }
            mrs_prephase::plan::GoalTransform::MaximalSubterms => {
                Some(GoalTransformMode::MaximalSubterms)
            }
        },
        lrs_policy: match kind.lrs_policy {
            mrs_prephase::plan::LrsPolicy::WallClock => LrsPolicy::WallClock,
            mrs_prephase::plan::LrsPolicy::Disabled => LrsPolicy::Disabled,
        },
        ..SearchConfig::default()
    };
    if let Some(limit) = kind.max_subsumption_resolution_literals {
        config.max_subsumption_resolution_literals = Some(limit);
    }
    config.skip_generated_subsumption_resolution = kind.skip_generated_subsumption_resolution;
    config
}

fn tighten_width_limit(current: Option<usize>, requested: WidthLimit) -> Option<usize> {
    match requested {
        WidthLimit::Inherited => current,
        WidthLimit::AtMost(limit) => Some(current.map_or(limit, |current| current.min(limit))),
    }
}

fn lrs_tuning_for(profile: LrsModulation) -> LrsTuning {
    match profile {
        LrsModulation::Standard => LrsTuning::default(),
        LrsModulation::Early => LrsTuning {
            maintenance_interval: 50,
            target_floor: 2_000,
            active_threshold: 5_000,
            prune_margin: 500,
            memory_pressure_percent: 75,
            unbounded_memory_threshold_mb: 1_024,
            age_reserve_percent: 10,
        },
        LrsModulation::Retentive => LrsTuning {
            maintenance_interval: 200,
            target_floor: 4_000,
            active_threshold: 20_000,
            prune_margin: 2_000,
            memory_pressure_percent: 85,
            unbounded_memory_threshold_mb: 1_024,
            age_reserve_percent: 25,
        },
        LrsModulation::RetentiveEarly => LrsTuning {
            maintenance_interval: 100,
            target_floor: 4_000,
            active_threshold: 10_000,
            prune_margin: 1_000,
            memory_pressure_percent: 80,
            unbounded_memory_threshold_mb: 1_024,
            age_reserve_percent: 25,
        },
        LrsModulation::Aggressive => LrsTuning {
            maintenance_interval: 25,
            target_floor: 1_000,
            active_threshold: 2_500,
            prune_margin: 250,
            memory_pressure_percent: 60,
            unbounded_memory_threshold_mb: 768,
            age_reserve_percent: 10,
        },
    }
}

fn modulation_for_slot(
    mut modulation: BoundaryModulation,
    slot: usize,
    spread: ProbeSpread,
) -> BoundaryModulation {
    if modulation.source == ModulationSource::Probe
        && !spread.refines_slot(slot)
        && let Some(structural_lrs) = modulation.probe_from_lrs
    {
        modulation.lrs = structural_lrs;
        modulation.source = ModulationSource::Structural;
        modulation.probe_from_lrs = None;
    }
    modulation
}

fn condensed_detachment_budget_ms(
    total_budget: Duration,
    modulation: mrs_prephase::plan::CondensedDetachmentModulation,
) -> Option<u64> {
    let pct = u128::from(modulation.budget_pct?.min(100));
    if pct == 0 || total_budget.is_zero() {
        return None;
    }
    let calculated = total_budget.as_millis().saturating_mul(pct) / 100;
    let capped = match modulation.budget_cap_ms {
        Some(0) => return None,
        Some(cap) => calculated.min(u128::from(cap)),
        None => calculated,
    };
    Some(u64::try_from(capped).unwrap_or(u64::MAX).max(1))
}

fn apply_boundary_modulation(
    config: &mut SearchConfig,
    modulation: BoundaryModulation,
    total_budget: Duration,
) {
    config.max_subsumption_resolution_literals = tighten_width_limit(
        config.max_subsumption_resolution_literals,
        modulation.max_subsumption_resolution_literals,
    );
    config.max_condensation_literals = tighten_width_limit(
        config.max_condensation_literals,
        modulation.max_condensation_literals,
    );
    config.lrs_tuning = lrs_tuning_for(modulation.lrs);
    config.cd_max_facts = modulation.condensed_detachment.max_facts;
    config.cd_max_inferences = modulation.condensed_detachment.max_inferences;
    config.cd_budget_ms =
        condensed_detachment_budget_ms(total_budget, modulation.condensed_detachment);
}

fn describe_limit(limit: Option<usize>) -> String {
    limit.map_or_else(|| "none".to_string(), |limit| limit.to_string())
}

/// Resolve the concrete per-slot boundaries for run telemetry.
///
/// The plan carries semantic profiles; this summary records the numbers that
/// actually reached [`SearchConfig`]. That keeps an archived run auditable if a
/// profile is later recalibrated.
pub fn boundary_summary(schedule: &[SearchConfig]) -> String {
    if schedule.is_empty() {
        return "empty".to_string();
    }
    let first = &schedule[0];
    let lrs = first.lrs_tuning;
    let cd_facts = first
        .cd_max_facts
        .map_or_else(|| "default".to_string(), |value| value.to_string());
    let cd_inferences = first
        .cd_max_inferences
        .map_or_else(|| "default".to_string(), |value| value.to_string());
    let cd_budget_ms = first
        .cd_budget_ms
        .map_or_else(|| "default".to_string(), |value| value.to_string());
    let slots = schedule
        .iter()
        .enumerate()
        .map(|(slot, config)| {
            format!(
                "{slot}:sr={},condense={}",
                describe_limit(config.max_subsumption_resolution_literals),
                describe_limit(config.max_condensation_literals),
            )
        })
        .collect::<Vec<_>>()
        .join(";");
    let lrs_slots = schedule
        .iter()
        .enumerate()
        .map(|(slot, config)| {
            let tuning = config.lrs_tuning;
            format!(
                "{slot}:interval={},floor={},active={},margin={},mem_pct={},fallback_mb={},age_pct={}",
                tuning.maintenance_interval,
                tuning.target_floor,
                tuning.active_threshold,
                tuning.prune_margin,
                tuning.memory_pressure_percent,
                tuning.unbounded_memory_threshold_mb,
                tuning.age_reserve_percent,
            )
        })
        .collect::<Vec<_>>()
        .join(";");
    format!(
        "lrs{{interval={},floor={},active={},margin={},mem_pct={},fallback_mb={},age_pct={}}} \
         cd{{facts={cd_facts},inferences={cd_inferences},budget_ms={cd_budget_ms}}} \
         slots[{}] lrs_slots[{}]",
        lrs.maintenance_interval,
        lrs.target_floor,
        lrs.active_threshold,
        lrs.prune_margin,
        lrs.memory_pressure_percent,
        lrs.unbounded_memory_threshold_mb,
        lrs.age_reserve_percent,
        slots,
        lrs_slots,
    )
}

/// Apply the plan's preprocessing switches to a schedule.
///
/// This is deliberately separate from [`schedule_from_plan`]: whether a pre-pass
/// runs is an experimental question with its own A/B, whereas the strategy order
/// is the routing decision. Splitting them keeps a pre-pass measurement from
/// silently changing which strategies run.
pub fn apply_pre_passes(schedule: &mut [SearchConfig], plan: &Plan) {
    let sine = plan.pre_passes.iter().find_map(|p| match p {
        PrePass::Sine {
            tolerance,
            depth_limit,
        } => Some((*tolerance, *depth_limit)),
        _ => None,
    });
    let algorithm = plan.algorithm;
    let condensed_detachment = plan.pre_passes.contains(&PrePass::CondensedDetachment);
    let combinator_reduction = plan.pre_passes.contains(&PrePass::CombinatorReduction);
    let shared_pool_interval = plan.pre_passes.iter().find_map(|p| match p {
        PrePass::SharedPool { interval } => Some(*interval),
        _ => None,
    });
    for (slot, config) in schedule.iter_mut().enumerate() {
        config.enable_condensed_detachment_prepass = condensed_detachment;
        config.enable_combinator_reduction_prepass = combinator_reduction;
        if let Some(interval) = shared_pool_interval {
            config.shared_pool_poll_interval = interval;
        }
        match sine {
            Some((tolerance, depth_limit)) => {
                // Signature-based axiom filtering removes premises the
                // conjecture cannot reach. It is a *soundness-preserving
                // restriction for refutation* only while the conjecture's own
                // clause is retained, which SInE guarantees by construction, so
                // this is safe to enable from the plan. It does make any positive
                // (satisfiability) answer unreportable, which the search's
                // completeness audit already refuses.
                config.sine_tolerance = Some(tolerance);
                config.sine_depth_limit = Some(depth_limit);
            }
            None => {
                // The plan says nothing about premise filtering, so the default
                // stands: the same per-slot tuning the named schedules use.
                // Clearing it here instead cost five CASC-30/UEQ problems --
                // SInE reduces those 8,000-clause unit-equality sets by two
                // orders of magnitude and the portfolio then refutes them in
                // 40 ms. A routing decision must not silently disable a
                // preprocessing step whose value was established elsewhere.
                let (tolerance, depth_limit) = crate::strategy::sine_threshold_tuning(slot);
                config.sine_tolerance = tolerance;
                config.sine_depth_limit = depth_limit;
            }
        }
        // AVATAR's SAT instance grows without bound on a purely propositional
        // clause set, and the plan is what knows the input is propositional. The
        // engine forces this off for EPR input regardless; doing it here too
        // makes the decision the plan's rather than a side effect of an
        // unrelated guard.
        if algorithm == Algorithm::PropositionalSplitting
            && plan.pre_passes.contains(&PrePass::Grounding)
        {
            config.use_avatar = false;
        }
    }
}

/// A bounded measurement of what the search is doing on this problem.
///
/// The static analysis describes the input. This describes the *search*: how
/// fast clauses accumulate, how much of them survives redundancy elimination,
/// and whether the passive queue is still moving. Those three numbers are what
/// separate "hard but progressing" from "not going to finish", and no syntactic
/// feature can tell them apart — they are properties of the search's trajectory.
///
/// The probe runs the *reference* configuration (the same one for every problem,
/// so the numbers are comparable across problems) under a small iteration
/// budget, and is discarded afterwards: it produces telemetry, never a verdict.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Probe {
    /// Given-clause iterations executed.
    pub iterations: u64,
    /// New clauses enqueued.
    pub generated: u64,
    /// Clauses moved to the processed set.
    pub processed: u64,
    /// Clauses deleted by forward subsumption.
    pub forward_subsumed: u64,
    /// Clauses discarded by the weight cap.
    pub weight_discarded: u64,
    /// Passive queue size at the end of the probe.
    pub passive: u64,
    /// The reference search reached its fixed processed-clause ceiling. A wall
    /// timeout or terminal trajectory is deliberately not treated as fixed-work
    /// evidence, because its stopping point depends on the host.
    pub work_limit_reached: bool,
    /// Wall-clock milliseconds the probe took.
    pub elapsed_ms: u64,
}

impl Probe {
    /// Clauses enqueued per iteration. A first-order problem tends to sit well
    /// above 1; a saturated or trivially-easy one sits at or near 0.
    pub fn generation_rate(&self) -> f64 {
        if self.iterations == 0 {
            return 0.0;
        }
        self.generated as f64 / self.iterations as f64
    }

    /// Forward-subsumption events per generated clause. The counter can exceed
    /// the generator count because redundancy work also applies to selected and
    /// newly admitted clauses. A high ratio means substantial repeated work.
    pub fn redundancy_rate(&self) -> f64 {
        if self.generated == 0 {
            return 0.0;
        }
        self.forward_subsumed as f64 / self.generated as f64
    }

    /// Clauses processed per second, normalized against the reference
    /// configuration so the number means "how fast does *this problem* run here"
    /// rather than an absolute rate that moves with the host.
    pub fn throughput_per_ms(&self) -> f64 {
        if self.elapsed_ms == 0 {
            return 0.0;
        }
        self.processed as f64 / self.elapsed_ms as f64
    }

    /// Final live passive clauses per processed clause. A large value says the
    /// reference search is accumulating a backlog faster than it consumes it.
    pub fn passive_growth_rate(&self) -> f64 {
        if self.processed == 0 {
            return 0.0;
        }
        self.passive as f64 / self.processed as f64
    }

    /// Generated clauses rejected by the term-weight cap per generated clause.
    pub fn weight_discard_rate(&self) -> f64 {
        if self.generated == 0 {
            return 0.0;
        }
        self.weight_discarded as f64 / self.generated as f64
    }

    /// One-line summary for the log.
    pub fn summary(&self) -> String {
        format!(
            "iterations={} generated={} processed={} subsumed={} weight_dropped={} \
             passive={} work_limit_reached={} gen_rate={:.2} redundancy={:.2} \
             passive_growth={:.2} weight_discard_rate={:.2} per_ms={:.0}",
            self.iterations,
            self.generated,
            self.processed,
            self.forward_subsumed,
            self.weight_discarded,
            self.passive,
            self.work_limit_reached,
            self.generation_rate(),
            self.redundancy_rate(),
            self.passive_growth_rate(),
            self.weight_discard_rate(),
            self.throughput_per_ms()
        )
    }
}

const PROBE_MIN_PASSIVE_FOR_REFINEMENT: u64 = 2_000;
const PROBE_EXPLOSIVE_BACKLOG_RATIO: f64 = 16.0;
const PROBE_HIGH_GENERATION_RATE: f64 = 10.0;
const PROBE_HIGH_REDUNDANCY_RATE: f64 = 0.5;
const PROBE_EXPLOSIVE_PASSIVE: u64 = 4_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbePressure {
    Backlog,
    Explosive,
}

impl ProbePressure {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Explosive => "explosive",
        }
    }
}

/// The auditable result of replacing a structural LRS profile with a
/// probe-refined one. No strategy, pre-pass, or hard resource ceiling changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProbeRefinement {
    pub pressure: ProbePressure,
    pub from: LrsModulation,
    pub to: LrsModulation,
    pub passive_growth: f64,
    pub generation_rate: f64,
    pub redundancy_rate: f64,
}

impl ProbeRefinement {
    pub fn summary(self) -> String {
        format!(
            "pressure={} lrs={}->{}, passive_growth={:.2} generation={:.2} redundancy={:.2}",
            self.pressure.as_str(),
            self.from.as_str(),
            self.to.as_str(),
            self.passive_growth,
            self.generation_rate,
            self.redundancy_rate,
        )
    }
}

fn refined_lrs_profile(current: LrsModulation, pressure: ProbePressure) -> LrsModulation {
    match (pressure, current) {
        (ProbePressure::Backlog, LrsModulation::Standard) => LrsModulation::Early,
        (ProbePressure::Backlog, LrsModulation::Early) => LrsModulation::Aggressive,
        (ProbePressure::Backlog, LrsModulation::Retentive) => LrsModulation::RetentiveEarly,
        (ProbePressure::Explosive, LrsModulation::Standard) => LrsModulation::Aggressive,
        (ProbePressure::Explosive, LrsModulation::Early) => LrsModulation::Aggressive,
        (ProbePressure::Explosive, LrsModulation::Retentive) => LrsModulation::RetentiveEarly,
        _ => current,
    }
}

/// Refine the plan's LRS profile from an opt-in bounded probe.
///
/// The probe is allowed to react only to a live passive backlog after reaching
/// the fixed-work ceiling. A terminal or wall-time stop is deliberately treated
/// as no evidence, not as permission to claim a routing verdict. Width caps and
/// strategy selection remain structural.
pub fn refine_modulation_from_probe(decision: &mut Decision) -> Option<ProbeRefinement> {
    let probe = decision.probe?;
    if !probe.work_limit_reached || probe.passive < PROBE_MIN_PASSIVE_FOR_REFINEMENT {
        return None;
    }

    let passive_growth = probe.passive_growth_rate();
    let generation_rate = probe.generation_rate();
    let redundancy_rate = probe.redundancy_rate();
    let explosive = probe.passive >= PROBE_EXPLOSIVE_PASSIVE
        && (passive_growth >= PROBE_EXPLOSIVE_BACKLOG_RATIO
            || (generation_rate >= PROBE_HIGH_GENERATION_RATE
                && redundancy_rate >= PROBE_HIGH_REDUNDANCY_RATE));
    let pressure = if explosive {
        ProbePressure::Explosive
    } else {
        ProbePressure::Backlog
    };

    let from = decision.plan.modulation.lrs;
    let to = refined_lrs_profile(from, pressure);
    if to == from {
        return None;
    }
    decision.plan.modulation.lrs = to;
    decision.plan.modulation.source = ModulationSource::Probe;
    decision.plan.modulation.probe_from_lrs = Some(from);
    Some(ProbeRefinement {
        pressure,
        from,
        to,
        passive_growth,
        generation_rate,
        redundancy_rate,
    })
}

/// The probe's CSV columns, in order. The dumper writes exactly these after the
/// static analysis columns, so the header and the row cannot drift.
pub fn probe_columns() -> &'static [&'static str] {
    &[
        "probe_iterations",
        "probe_generated",
        "probe_processed",
        "probe_forward_subsumed",
        "probe_weight_discarded",
        "probe_passive",
        "probe_elapsed_ms",
        "probe_generation_rate",
        "probe_redundancy_rate",
        "probe_throughput_per_ms",
        "probe_work_limit_reached",
    ]
}

/// Clauses the reference probe search is allowed to process.
///
/// A fixed *work* ceiling rather than a fixed clock, for the reason given on
/// [`probe`]: the number has to mean the same thing on a fast host and a slow
/// one, or it cannot be compared across the corpus the study is measured on.
/// 2000 clauses is enough for the growth and redundancy rates to have settled
/// and small enough to cost a few tens of milliseconds.
pub const PROBE_CLAUSES: u64 = 2_000;

/// Run a bounded probe search and report what the search is doing.
///
/// The probe uses one *reference* configuration for every problem, so its
/// numbers mean "how does this problem behave under the standard configuration"
/// and are comparable across problems. It never returns a verdict: a refutation
/// found here is discarded, because the probe's budget is far too small to
/// decide a competition problem and a premature "solved" would suppress the real
/// search. What survives is the trajectory.
///
/// Runs on its own thread with the prover's recursion stack, for the same reason
/// the search does: unification and subsumption recurse to the depth of the
/// input terms, and a default 2 MiB stack aborts the process on a deeply nested
/// problem rather than returning a number.
pub fn probe(
    clauses: &[Clause],
    id_gen: mrs_core::clause::ClauseIdGen,
    symbols: &SymbolTable,
) -> Probe {
    if clauses.is_empty() {
        return Probe::default();
    }
    let symbols = symbols.clone();
    let clauses = clauses.to_vec();
    let builder = std::thread::Builder::new().stack_size(mrs_core::RECURSION_STACK_BYTES);
    let Ok(handle) = builder.spawn(move || probe_inner(clauses, id_gen, symbols)) else {
        return Probe::default();
    };
    handle.join().unwrap_or_default()
}

fn probe_inner(
    clauses: Vec<Clause>,
    id_gen: mrs_core::clause::ClauseIdGen,
    symbols: SymbolTable,
) -> Probe {
    use std::sync::Arc;
    use std::time::Instant;

    let started = Instant::now();
    let mut config = config_from(&mrs_prephase::plan::catalogue::s01_balanced_kbo());
    // AVATAR off: the probe is measuring the given-clause loop, and a split
    // sends the run into CaDiCaL, where the interesting signal no longer is.
    config.use_avatar = false;
    config.sos_depth = u32::MAX;
    config.sine_tolerance = None;
    config.sine_depth_limit = None;
    config.shared_pool_poll_interval = 0;
    config.lrs_policy = LrsPolicy::Disabled;
    // A work ceiling, not a wall clock: the number has to mean the same thing on
    // a fast host and a slow one, or it is not comparable across the corpus.
    config.resource_limits.max_processed = Some(PROBE_CLAUSES);
    config.resource_limits.max_memory_mb = None;

    let symbol_config = crate::symbol_config::compute_symbol_config(
        &clauses,
        config.precedence_scheme,
        config.symbol_weight_scheme,
    );
    config.ordering = match config.ordering {
        TermOrdering::KBO => TermOrdering::CustomKBO(Arc::clone(&symbol_config)),
        TermOrdering::LPO => TermOrdering::CustomLPO(Arc::clone(&symbol_config)),
        other => other,
    };
    let mut state = crate::state::SearchState::new_with_ml(
        clauses,
        Vec::new(),
        id_gen,
        symbol_config,
        Arc::new(symbols),
        config.use_avatar,
        None,
        false,
        config.weight_fn.clone(),
    );
    // The verdict is discarded on purpose: the probe's job is the trajectory.
    // Retain only whether it exhausted the fixed processed-clause ceiling; this
    // distinguishes a full-work trajectory from a wall-time or terminal stop
    // without publishing a verdict from the diagnostic probe.
    let result = crate::given_clause::search(&mut state, &config);
    let work_limit_reached = matches!(
        result,
        SearchResult::ResourceOut(crate::ResourceReason::MaxProcessed { .. })
    );
    let passive = state.unprocessed.active_count() as u64;
    let stats = state.stats.clone();
    Probe {
        iterations: stats.iterations,
        generated: stats.generated,
        processed: stats.processed,
        forward_subsumed: stats.forward_subsumed,
        weight_discarded: stats.weight_discarded,
        passive,
        work_limit_reached,
        elapsed_ms: started.elapsed().as_millis() as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrs_prephase::plan::catalogue;

    #[test]
    fn plan_schedules_one_strategy_per_worker() {
        let plan = route(&Analysis {
            n_clauses: 900,
            logic_class: mrs_prephase::LogicClass::UnitEquality,
            shape_class: mrs_prephase::ShapeClass::Horn,
            scale_class: mrs_prephase::ScaleClass::Medium,
            goal_class: mrs_prephase::GoalClass::Tight,
            decomposition_class: mrs_prephase::DecompositionClass::Connected,
            label: "UEQ/HORN/MEDIUM/TIGHT/CONNECTED".to_string(),
            ..Analysis::default()
        });
        let budget = Duration::from_secs(30);
        let schedule = schedule_from_plan(&plan, budget, 8);
        assert_eq!(schedule.len(), 8);
        let total: Duration = schedule.iter().map(|c| c.time_limit).sum();
        assert_eq!(total, budget, "strategy slices must partition the budget");
    }

    #[test]
    fn a_short_plan_cycles_rather_than_leaving_workers_idle() {
        let plan = route(&Analysis {
            n_clauses: 10,
            logic_class: mrs_prephase::LogicClass::Equational,
            shape_class: mrs_prephase::ShapeClass::NonHorn,
            scale_class: mrs_prephase::ScaleClass::Tiny,
            goal_class: mrs_prephase::GoalClass::Tight,
            decomposition_class: mrs_prephase::DecompositionClass::Connected,
            label: "FEQ/NON_HORN/TINY/TIGHT/CONNECTED".to_string(),
            ..Analysis::default()
        });
        assert!(plan.strategy_order.len() < 8, "test needs a short plan");
        let schedule = schedule_from_plan(&plan, Duration::from_secs(16), 8);
        assert_eq!(schedule.len(), 8);
        assert!(
            schedule
                .iter()
                .all(|config| config.time_limit > Duration::ZERO)
        );
    }

    /// The catalogue must reproduce the engine's fifteen base strategies exactly.
    ///
    /// The catalogue is a hand transcription of
    /// `StrategySchedule::_all_strategies`, and a hand transcription will drift:
    /// s4's `MaxNegativeOrMaxPositive` was first written as `MaxNegative`, which
    /// is a strictly narrower inference set. The offline sweep could not see it,
    /// because the sweep never consulted the catalogue — only the end-to-end A/B
    /// could, and it cost five UEQ problems. Pinning the two against each other
    /// turns that class of mistake into a test failure instead of a coverage
    /// regression.
    #[test]
    fn catalogue_reproduces_the_engine_base_strategies() {
        let base: Vec<SearchConfig> =
            crate::strategy::StrategySchedule::_all_strategies(Duration::ZERO, 0)
                .strategies
                .into_iter()
                .map(|(config, _)| config)
                .collect();
        // `_all_strategies` ends with the zero-budget diagnostic strategy, which
        // no portfolio may select; the catalogue is the fifteen that may.
        let catalogue = catalogue::all();
        assert_eq!(
            base.len(),
            catalogue.len() + 1,
            "catalogue must cover the 15 selectable base strategies, not the \
             diagnostic 16th"
        );
        let base = &base[..catalogue.len()];
        for (index, (expected, kind)) in base.iter().zip(catalogue.iter()).enumerate() {
            let actual = config_from(kind);
            assert_eq!(
                actual.strategy_id,
                index + 1,
                "s{}: strategy ID differs",
                index + 1
            );
            // `run_schedule` rewrites `ordering` into its problem-specific form,
            // so compare the requested ordering, not the resolved one.
            assert!(
                format!("{:?}", actual.selection) == format!("{:?}", expected.selection),
                "s{}: selection differs: catalogue {:?}, engine {:?}",
                index + 1,
                actual.selection,
                expected.selection
            );
            assert!(
                format!("{:?}", actual.literal_selection)
                    == format!("{:?}", expected.literal_selection),
                "s{}: literal selection differs: catalogue {:?}, engine {:?}",
                index + 1,
                actual.literal_selection,
                expected.literal_selection
            );
            assert_eq!(
                matches!(actual.ordering, TermOrdering::KBO),
                matches!(expected.ordering, crate::TermOrdering::KBO),
                "s{}: ordering differs",
                index + 1
            );
            assert_eq!(
                actual.weight_fn,
                expected.weight_fn,
                "s{}: weight function differs",
                index + 1
            );
            assert_eq!(
                actual.max_term_weight,
                expected.max_term_weight,
                "s{}: weight cap differs",
                index + 1
            );
            assert_eq!(
                actual.use_avatar,
                expected.use_avatar,
                "s{}: avatar differs",
                index + 1
            );
            assert_eq!(
                actual.sos_depth,
                expected.sos_depth,
                "s{}: set-of-support depth differs",
                index + 1
            );
            assert_eq!(
                actual.unit_only_resolution,
                expected.unit_only_resolution,
                "s{}: unit-only resolution differs",
                index + 1
            );
            assert_eq!(
                actual.precedence_scheme,
                expected.precedence_scheme,
                "s{}: precedence scheme differs",
                index + 1
            );
            assert_eq!(
                actual.symbol_weight_scheme,
                expected.symbol_weight_scheme,
                "s{}: symbol weight scheme differs",
                index + 1
            );
        }
        // Spot-check the variant that was wrong once, so a future "simplification"
        // cannot reintroduce it silently.
        assert!(
            matches!(
                catalogue::s04_age8_kbo_maxneg().literal_selection,
                mrs_prephase::plan::LiteralSelection::Maximal
            ),
            "s4 must fall back to a maximal positive literal when a clause has no \
             negative one; MaxNegative alone is a narrower inference set and loses \
             the large CASC-30 UEQ CSR*-10 problems"
        );
    }

    #[test]
    fn boundary_modulation_reaches_the_schedule_without_weakening_caps() {
        use mrs_prephase::plan::{BoundaryModulation, LrsModulation, WidthLimit};

        let plan = Plan {
            label: "TEST/HUGE/WIDE".into(),
            division: "FEQ".into(),
            algorithm: Algorithm::Superposition,
            strategy_order: vec![
                catalogue::s01_balanced_kbo(),
                catalogue::s16_compact_condensed_detachment(),
            ],
            pre_passes: vec![],
            modulation: BoundaryModulation {
                max_subsumption_resolution_literals: WidthLimit::AtMost(8),
                max_condensation_literals: WidthLimit::AtMost(4),
                lrs: LrsModulation::Aggressive,
                condensed_detachment: mrs_prephase::plan::CondensedDetachmentModulation {
                    max_facts: Some(100_000),
                    max_inferences: Some(2_000_000),
                    budget_pct: Some(10),
                    budget_cap_ms: Some(15_000),
                },
                source: ModulationSource::Structural,
                probe_from_lrs: None,
            },
            rationale: "test route".into(),
        };
        let schedule = schedule_from_plan_with_modulation(&plan, Duration::from_secs(8), 2, true);

        assert_eq!(schedule[0].max_subsumption_resolution_literals, Some(8));
        assert_eq!(schedule[0].max_condensation_literals, Some(4));
        assert_eq!(schedule[0].lrs_tuning.maintenance_interval, 25);
        assert_eq!(schedule[0].lrs_tuning.target_floor, 1_000);
        assert_eq!(schedule[0].cd_max_facts, Some(100_000));
        assert_eq!(schedule[0].cd_max_inferences, Some(2_000_000));
        assert_eq!(schedule[0].cd_budget_ms, Some(800));
        // Strategy s16 deliberately disabled generated SR with a zero width cap;
        // route-level tightening must not widen that strategy-specific setting.
        assert_eq!(schedule[1].max_subsumption_resolution_literals, Some(0));
        assert_eq!(schedule[1].max_condensation_literals, Some(4));
        let summary = boundary_summary(&schedule);
        assert!(summary.contains("interval=25,floor=1000"));
        assert!(summary.contains("1:sr=0,condense=4"));
        assert!(summary.contains("cd{facts=100000,inferences=2000000,budget_ms=800}"));
    }

    #[test]
    fn condensed_detachment_budget_tracks_total_schedule_budget() {
        let modulation = mrs_prephase::plan::CondensedDetachmentModulation {
            budget_pct: Some(10),
            budget_cap_ms: Some(15_000),
            ..Default::default()
        };
        assert_eq!(
            condensed_detachment_budget_ms(Duration::from_secs(30), modulation),
            Some(3_000)
        );
        assert_eq!(
            condensed_detachment_budget_ms(Duration::from_secs(60), modulation),
            Some(6_000)
        );
        assert_eq!(
            condensed_detachment_budget_ms(Duration::from_secs(240), modulation),
            Some(15_000)
        );
    }

    #[test]
    fn probe_spread_names_are_bounded_and_stable() {
        assert_eq!(ProbeSpread::parse("uniform"), Ok(ProbeSpread::Uniform));
        assert_eq!(ProbeSpread::parse("single"), Ok(ProbeSpread::Single));
        assert_eq!(
            ProbeSpread::parse("alternating"),
            Ok(ProbeSpread::Alternating)
        );
        assert!(ProbeSpread::parse("everywhere").is_err());
    }

    #[test]
    fn probe_spread_preserves_structural_slots() {
        let plan = Plan {
            label: "TEST/PROBE".into(),
            division: "FEQ".into(),
            algorithm: Algorithm::Superposition,
            strategy_order: catalogue::all(),
            pre_passes: vec![],
            modulation: BoundaryModulation {
                max_subsumption_resolution_literals: WidthLimit::Inherited,
                max_condensation_literals: WidthLimit::Inherited,
                lrs: LrsModulation::RetentiveEarly,
                condensed_detachment: mrs_prephase::plan::CondensedDetachmentModulation::default(),
                source: ModulationSource::Probe,
                probe_from_lrs: Some(LrsModulation::Retentive),
            },
            rationale: "test spread".into(),
        };
        let single = schedule_from_plan_with_modulation_spread(
            &plan,
            Duration::from_secs(16),
            4,
            true,
            ProbeSpread::Single,
        );
        assert_eq!(single[0].lrs_tuning.maintenance_interval, 100);
        assert!(
            single[1..]
                .iter()
                .all(|config| config.lrs_tuning.maintenance_interval == 200)
        );

        let alternating = schedule_from_plan_with_modulation_spread(
            &plan,
            Duration::from_secs(16),
            4,
            true,
            ProbeSpread::Alternating,
        );
        assert_eq!(
            alternating
                .iter()
                .map(|config| config.lrs_tuning.maintenance_interval)
                .collect::<Vec<_>>(),
            vec![100, 200, 100, 200]
        );
        let summary = boundary_summary(&alternating);
        assert!(summary.contains("lrs_slots[0:interval=100"));
        assert!(summary.contains(";1:interval=200"));
    }

    #[test]
    fn standard_modulation_preserves_historical_search_boundaries() {
        let kind = catalogue::s01_balanced_kbo();
        let config = config_from(&kind);
        assert_eq!(config.max_subsumption_resolution_literals, Some(20));
        assert_eq!(config.max_condensation_literals, Some(10));
        assert_eq!(config.lrs_tuning, LrsTuning::default());
        assert_eq!(config.cd_max_facts, None);
        assert_eq!(config.cd_max_inferences, None);
        assert_eq!(config.cd_budget_ms, None);
    }

    #[test]
    fn modulation_can_be_disabled_without_changing_the_route() {
        let plan = Plan {
            label: "TEST/HUGE/WIDE".into(),
            division: "FEQ".into(),
            algorithm: Algorithm::Superposition,
            strategy_order: vec![catalogue::s01_balanced_kbo()],
            pre_passes: vec![],
            modulation: BoundaryModulation {
                max_subsumption_resolution_literals: WidthLimit::AtMost(8),
                max_condensation_literals: WidthLimit::AtMost(4),
                lrs: LrsModulation::Aggressive,
                condensed_detachment: mrs_prephase::plan::CondensedDetachmentModulation::default(),
                source: ModulationSource::Structural,
                probe_from_lrs: None,
            },
            rationale: "test route".into(),
        };
        let control = schedule_from_plan(&plan, Duration::from_secs(8), 1);
        assert_eq!(control[0].strategy_id, plan.strategy_order[0].id);
        assert_eq!(control[0].max_subsumption_resolution_literals, Some(20));
        assert_eq!(control[0].max_condensation_literals, Some(10));
        assert_eq!(control[0].lrs_tuning, LrsTuning::default());
        assert_eq!(control[0].cd_max_facts, None);
        assert_eq!(control[0].cd_max_inferences, None);
        assert_eq!(control[0].cd_budget_ms, None);

        let enabled = schedule_from_plan_with_modulation(&plan, Duration::from_secs(8), 1, true);
        assert_eq!(enabled[0].max_subsumption_resolution_literals, Some(8));
        assert_eq!(enabled[0].max_condensation_literals, Some(4));
        assert_eq!(enabled[0].lrs_tuning.maintenance_interval, 25);
    }

    fn decision_with_probe(lrs: LrsModulation, probe: Probe) -> Decision {
        let analysis = Analysis {
            n_clauses: 1,
            label: "TEST".into(),
            ..Analysis::default()
        };
        let mut plan = route(&analysis);
        plan.modulation.lrs = lrs;
        Decision {
            analysis,
            plan,
            probe: Some(probe),
        }
    }

    #[test]
    fn probe_refines_retentive_lrs_without_erasing_age_diversity() {
        let mut decision = decision_with_probe(
            LrsModulation::Retentive,
            Probe {
                iterations: 500,
                processed: 500,
                generated: 10_000,
                passive: 10_000,
                work_limit_reached: true,
                ..Probe::default()
            },
        );
        let refinement = refine_modulation_from_probe(&mut decision).expect("probe pressure");
        assert_eq!(refinement.pressure, ProbePressure::Explosive);
        assert_eq!(refinement.from, LrsModulation::Retentive);
        assert_eq!(refinement.to, LrsModulation::RetentiveEarly);
        assert_eq!(decision.plan.modulation.lrs, LrsModulation::RetentiveEarly);
        assert_eq!(decision.plan.modulation.source, ModulationSource::Probe);
        assert!(
            decision
                .plan
                .summary()
                .contains("lrs=retentive-early (probe-refined from retentive)")
        );

        let config =
            schedule_from_plan_with_modulation(&decision.plan, Duration::from_secs(8), 1, true)[0]
                .clone();
        assert_eq!(config.lrs_tuning.maintenance_interval, 100);
        assert_eq!(config.lrs_tuning.target_floor, 4_000);
        assert_eq!(config.lrs_tuning.age_reserve_percent, 25);
    }

    #[test]
    fn a_work_limited_live_queue_is_moderate_backlog_evidence() {
        let mut decision = decision_with_probe(
            LrsModulation::Standard,
            Probe {
                iterations: 2_000,
                processed: 2_000,
                generated: 100,
                passive: 2_000,
                work_limit_reached: true,
                ..Probe::default()
            },
        );
        let refinement = refine_modulation_from_probe(&mut decision).expect("probe backlog");
        assert_eq!(refinement.pressure, ProbePressure::Backlog);
        assert_eq!(refinement.to, LrsModulation::Early);
    }

    #[test]
    fn probe_uses_redundancy_to_escalate_a_standard_profile() {
        let mut decision = decision_with_probe(
            LrsModulation::Standard,
            Probe {
                iterations: 500,
                processed: 500,
                generated: 5_000,
                forward_subsumed: 4_000,
                passive: 4_000,
                work_limit_reached: true,
                ..Probe::default()
            },
        );
        let refinement = refine_modulation_from_probe(&mut decision).expect("probe pressure");
        assert_eq!(refinement.pressure, ProbePressure::Explosive);
        assert_eq!(refinement.to, LrsModulation::Aggressive);
    }

    #[test]
    fn an_empty_or_small_probe_queue_is_not_modulation_evidence() {
        for passive in [0, 1_999] {
            let mut decision = decision_with_probe(
                LrsModulation::Retentive,
                Probe {
                    iterations: 500,
                    processed: 500,
                    generated: 100_000,
                    forward_subsumed: 1,
                    passive,
                    work_limit_reached: true,
                    ..Probe::default()
                },
            );
            assert!(refine_modulation_from_probe(&mut decision).is_none());
            assert_eq!(decision.plan.modulation.lrs, LrsModulation::Retentive);
            assert_eq!(
                decision.plan.modulation.source,
                ModulationSource::Structural
            );
        }
    }

    #[test]
    fn a_terminal_probe_does_not_trigger_queue_refinement() {
        let mut decision = decision_with_probe(
            LrsModulation::Standard,
            Probe {
                iterations: 500,
                processed: 500,
                generated: 20_000,
                passive: 10_000,
                work_limit_reached: false,
                ..Probe::default()
            },
        );
        assert!(refine_modulation_from_probe(&mut decision).is_none());
        assert_eq!(decision.plan.modulation.lrs, LrsModulation::Standard);
    }

    #[test]
    fn probe_rates_are_finite_at_the_degenerate_values() {
        let probe = Probe::default();
        assert_eq!(probe.generation_rate(), 0.0);
        assert_eq!(probe.redundancy_rate(), 0.0);
        assert_eq!(probe.passive_growth_rate(), 0.0);
        assert_eq!(probe.weight_discard_rate(), 0.0);
        assert_eq!(probe.throughput_per_ms(), 0.0);
        assert!(probe.summary().contains("gen_rate=0.00"));
    }

    #[test]
    fn compact_cd_candidate_maps_its_search_controls_to_the_engine() {
        use crate::select::QueueType;

        let config = config_from(&catalogue::s16_compact_condensed_detachment());
        assert!(
            matches!(config.selection, SelectionStrategy::MultiQueue(ref queues)
            if queues == &vec![(QueueType::Weight, 1)])
        );
        assert!(matches!(
            config.literal_selection,
            LiteralSelection::MaxLComplex
        ));
        assert!(matches!(config.ordering, TermOrdering::KBO));
        assert_eq!(config.strategy_id, 16);
        assert_eq!(config.weight_fn, crate::ClauseWeightFn::ConjSymbolBoost);
        assert!(!config.use_avatar);
        assert_eq!(config.lrs_policy, LrsPolicy::Disabled);
        assert_eq!(config.max_subsumption_resolution_literals, Some(0));
        assert!(config.skip_generated_subsumption_resolution);
    }

    #[test]
    fn condensed_detachment_prepass_marker_reaches_the_schedule() {
        let plan = Plan {
            label: "FNE/HORN/TINY/TIGHT/CONNECTED".into(),
            division: "FNE".into(),
            algorithm: Algorithm::Superposition,
            strategy_order: vec![catalogue::s16_compact_condensed_detachment()],
            pre_passes: vec![PrePass::CondensedDetachment],
            modulation: mrs_prephase::plan::BoundaryModulation::default(),
            rationale: "test route".into(),
        };
        let mut schedule = schedule_from_plan(&plan, Duration::from_secs(8), 4);
        apply_pre_passes(&mut schedule, &plan);
        assert_eq!(schedule.len(), 4);
        assert!(
            schedule
                .iter()
                .all(|config| config.enable_condensed_detachment_prepass)
        );
    }

    #[test]
    fn combinator_and_shared_pool_markers_reach_the_schedule() {
        let plan = Plan {
            label: "FEQ/HORN/TINY/TIGHT/CONNECTED".into(),
            division: "FEQ".into(),
            algorithm: Algorithm::Superposition,
            strategy_order: vec![catalogue::s15_symbolweight_kbo()],
            pre_passes: vec![
                PrePass::CombinatorReduction,
                PrePass::SharedPool { interval: 250 },
            ],
            modulation: mrs_prephase::plan::BoundaryModulation::default(),
            rationale: "test route".into(),
        };
        let mut schedule = schedule_from_plan(&plan, Duration::from_secs(8), 2);
        apply_pre_passes(&mut schedule, &plan);
        assert!(
            schedule
                .iter()
                .all(|config| config.enable_combinator_reduction_prepass)
        );
        assert!(
            schedule
                .iter()
                .all(|config| config.shared_pool_poll_interval == 250)
        );
    }

    #[test]
    fn every_catalogue_entry_maps_onto_a_distinct_config() {
        let mut seen: Vec<(String, String)> = Vec::new();
        for kind in catalogue::all() {
            let config = config_from(&kind);
            let key = (format!("{:?}", config.selection), kind.name.clone());
            assert!(
                !seen.iter().any(|(_, name)| name == &kind.name),
                "catalogue name reused: {}",
                kind.name
            );
            seen.push(key);
        }
        // Two configurations may share a selection strategy (s1 and s7 differ
        // only in the ordering), but no two may be fully identical, or the
        // portfolio would be spending a slot on a duplicate.
        let mut full: Vec<String> = catalogue::all()
            .iter()
            .map(|kind| {
                let config = config_from(kind);
                format!(
                    "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
                    config.selection,
                    config.literal_selection,
                    config.ordering,
                    config.weight_fn,
                    config.max_term_weight,
                    config.use_avatar,
                    config.sos_depth,
                    config.unit_only_resolution,
                    config.precedence_scheme,
                    config.symbol_weight_scheme,
                    config.goal_transformation
                )
            })
            .collect();
        let before = full.len();
        full.sort();
        full.dedup();
        assert_eq!(
            full.len(),
            before,
            "two catalogue entries are the same configuration"
        );
    }

    #[test]
    fn goal_transformation_survives_the_mapping() {
        let plan = route(&Analysis {
            n_clauses: 900,
            logic_class: mrs_prephase::LogicClass::UnitEquality,
            shape_class: mrs_prephase::ShapeClass::Horn,
            scale_class: mrs_prephase::ScaleClass::Medium,
            goal_class: mrs_prephase::GoalClass::Tight,
            decomposition_class: mrs_prephase::DecompositionClass::Connected,
            label: "UEQ".to_string(),
            ..Analysis::default()
        });
        let schedule = schedule_from_plan(&plan, Duration::from_secs(30), 3);
        assert!(
            schedule
                .iter()
                .any(|config| config.goal_transformation.is_some()),
            "the UEQ plan interleaves goal transformation and it must reach the engine"
        );
    }

    #[test]
    fn sine_is_only_installed_when_the_plan_asks_for_it() {
        let mut plan = route(&Analysis {
            n_clauses: 5000,
            logic_class: mrs_prephase::LogicClass::Equational,
            shape_class: mrs_prephase::ShapeClass::NonHorn,
            scale_class: mrs_prephase::ScaleClass::Large,
            goal_class: mrs_prephase::GoalClass::Background,
            decomposition_class: mrs_prephase::DecompositionClass::Connected,
            label: "FEQ".to_string(),
            ..Analysis::default()
        });
        let mut schedule = schedule_from_plan(&plan, Duration::from_secs(30), 4);
        apply_pre_passes(&mut schedule, &plan);
        assert!(schedule.iter().all(|c| c.sine_tolerance.is_some()));

        // Silence must not mean "off": with no SInE in the plan, the per-slot
        // default tuning applies, and at least one slot has it enabled. The
        // fourth slot is deliberately SInE-free so a portfolio still explores a
        // run without premise filtering.
        plan.pre_passes.clear();
        apply_pre_passes(&mut schedule, &plan);
        assert!(
            schedule.iter().any(|c| c.sine_tolerance.is_some()),
            "a plan that does not mention SInE must leave the default tuning in place"
        );
        assert_eq!(
            schedule
                .iter()
                .filter(|c| c.sine_tolerance.is_none())
                .count(),
            schedule.len() / 4,
            "exactly one slot in four runs without premise filtering"
        );
    }
}
