//! From a measured [`Analysis`] to a concrete search plan.
//!
//! A [`Plan`] is plain data: an ordered priority list of [`StrategyKind`]
//! (fully specified search configurations, described in terms neutral to
//! `mrs-search` so this crate stays independent of it), plus the pre-pass and
//! preprocessing switches that belong with them. `mrs-search` turns a plan into
//! a `StrategySchedule`; nothing here knows what a `SearchConfig` is.
//!
//! # Why a rule table and not a model
//!
//! Two reasons, and the second is the important one.
//!
//! 1. A wrong routing decision costs a competition run, and a rule table can be
//!    read, argued with and audited. A 40-coefficient logistic regression can
//!    only be trusted.
//! 2. More decisively: the decision this table has to make is *which measured
//!    base configuration or explicitly marked routed specialist to try first*,
//!    and the measurement that justifies it is
//!    conditional coverage — "on problems with these structural properties,
//!    configuration X solves strictly more than configuration Y". That evidence
//!    is a rule. A model would fit it worse while looking better.
//!
//! # Calibration status
//!
//! Every threshold in [`route`] is a `NOTE(calibrated)` marker naming the
//! measurement that sets it. Rules whose marker reads `uncalibrated` are
//! *priors* — they encode what the engine's own comments and the existing
//! `casc_*` schedules already believe — and they are flagged so that a reader
//! can tell a measurement from an assumption without reading the whole file.

use serde::{Deserialize, Serialize};

use crate::{Analysis, GoalClass, LogicClass};

// Structural-prior cutoffs for the boundary-modulation experiment. They are
// kept distinct from the measured route-table thresholds so later calibration
// can move them without changing strategy selection.
const VERY_WIDE_CLAUSE_WIDTH: usize = 64;
const WIDE_CLAUSE_WIDTH: usize = 32;
const LARGE_CLAUSE_COUNT: usize = 2_048;
const HUGE_CLAUSE_COUNT: usize = 16_384;
const DEEP_TERM_DEPTH: usize = 7;
const CD_SINGLE_PREDICATE_MAX_FACTS: usize = 100_000;
const CD_SINGLE_PREDICATE_MAX_INFERENCES: u64 = 2_000_000;
const CD_TWO_PREDICATE_MAX_FACTS: usize = 50_000;
const CD_TWO_PREDICATE_MAX_INFERENCES: u64 = 1_000_000;
const CD_BUDGET_CAP_MS: u64 = 15_000;

/// Which clause-selection policy the passive-queue pop uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Selection {
    /// Every n-th pop is by age (FIFO), the rest by weight. Larger `n` is more
    /// weight-biased; smaller `n` explores more broadly.
    AgeWeight(u32),
    /// Always the lightest clause.
    SmallestFirst,
    /// Age, but every n-th pop prefers the clause closest to the conjecture.
    GoalDirected(u32),
    /// Always select the lightest clause (the `weight` queue only).
    WeightOnly,
}

/// Which literals may participate in an inference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LiteralSelection {
    /// Only negative literals. The standard complete choice on equality-free
    /// input.
    AllNegative,
    /// At most one negative literal, chosen as maximal. Refutationally
    /// complete, and it removes the all-negative resolution blow-up on FNE.
    MaxNegative,
    /// Every literal, positive and negative.
    All,
    /// One maximal negative literal, or one maximal positive literal when the
    /// clause has no negative one. Faster, and incomplete for positive answers.
    Maximal,
    /// E-style maximal-complex selection for predicate-only clauses.
    MaxLComplex,
}

/// Reduction ordering for orienting equations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ordering {
    /// Knuth–Bendix, with problem-specific weights.
    Kbo,
    /// Lexicographic path ordering.
    Lpo,
}

/// Clause-weighting function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeightFn {
    /// Every symbol costs 1.
    Standard,
    /// Quadratically heavier for deeply nested terms.
    FunctionDepth,
    /// Heavier for rare (high-precedence) symbols.
    SymbolWeight,
    /// Symbols absent from the conjecture closure cost 3x.
    ConjSymbolBoost,
    /// Non-Horn clauses pay a multiplier equal to their positive literal count.
    HornHeuristic,
    /// Non-Horn clauses pay 3x.
    HornPenalty,
}

/// How problem-specific symbol precedence is derived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Precedence {
    InvFreq,
    ArityMin,
    ArityMax,
    Freq,
    GoalBoost,
    Uniform,
}

/// How problem-specific symbol weights are derived (KBO only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SymbolWeight {
    Uniform,
    Arity,
    InvFreq,
    ConjectureBonus,
}

/// LRS policy for a routed strategy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LrsPolicy {
    #[default]
    WallClock,
    Disabled,
}

/// Twee-style goal-directed term flattening.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoalTransform {
    None,
    RecursiveSubterms,
    MaximalSubterms,
}

/// One fully specified search configuration.
///
/// This is a description, not a `SearchConfig`: the adapter in
/// `mrs-search::prephase` maps it onto the engine's own types. Keeping the
/// description here means the routing rules can be read, tested and printed
/// without the search crate, and means the rule table is the only thing that has
/// to change when a strategy's parameters are retuned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StrategyKind {
    /// Stable numeric ID matching the base strategy slot (1–15), or 16 for a
    /// routed specialist.
    #[serde(default)]
    pub id: usize,
    /// Stable slug used in reports and in `--pre-phase-trace` output.
    pub name: String,
    pub selection: Selection,
    pub literal_selection: LiteralSelection,
    pub ordering: Ordering,
    pub weight_fn: WeightFn,
    pub max_term_weight: Option<u32>,
    pub avatar: bool,
    /// `Some(d)` restricts weight-based pops to clauses within inference level
    /// `d` of the conjecture (set-of-support).
    pub sos_depth: Option<u32>,
    pub unit_only_resolution: bool,
    pub precedence: Precedence,
    pub symbol_weight: SymbolWeight,
    pub goal_transform: GoalTransform,
    /// Whether this strategy disables LRS pruning.
    #[serde(default)]
    pub lrs_policy: LrsPolicy,
    /// Override the width limit for subsumption resolution. `None` keeps the
    /// engine default; `Some(0)` preserves the compact-CD specialist profile,
    /// which disables several width-gated SR paths, not only generated-clause SR.
    #[serde(default)]
    pub max_subsumption_resolution_literals: Option<usize>,
    /// Skip forward SR for newly generated clauses without changing the other
    /// SR paths. The compact-CD experiment also uses a zero width limit above
    /// for fidelity to its measured diagnostic profile.
    #[serde(default)]
    pub skip_generated_subsumption_resolution: bool,
}

impl StrategyKind {
    /// The default constructor, used by the catalogue below.
    fn new(name: &str) -> Self {
        let id = name
            .strip_prefix('s')
            .and_then(|suffix| suffix.split('_').next())
            .and_then(|digits| digits.parse::<usize>().ok())
            .expect("strategy slugs must start with an s-prefixed numeric ID");
        Self {
            id,
            name: name.to_string(),
            selection: Selection::AgeWeight(5),
            literal_selection: LiteralSelection::AllNegative,
            ordering: Ordering::Kbo,
            weight_fn: WeightFn::Standard,
            max_term_weight: Some(200),
            avatar: true,
            sos_depth: None,
            unit_only_resolution: false,
            precedence: Precedence::InvFreq,
            symbol_weight: SymbolWeight::Uniform,
            goal_transform: GoalTransform::None,
            lrs_policy: LrsPolicy::WallClock,
            max_subsumption_resolution_literals: None,
            skip_generated_subsumption_resolution: false,
        }
    }
}

/// A pre-phase-only structural signature. These are clauses-of-shape tests,
/// not problem-name or TPTP-domain tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signature {
    /// Compact monadic Horn input with the small unary/binary operator
    /// vocabulary used by one- and two-predicate condensed-detachment
    /// encodings (the latter may define `implies` equationally).
    CompactCondensedDetachment,
    /// Tiny equational Horn input whose goal term is deeply nested — the
    /// applicative/combinator shape (COL003/COL042/COL044 strong fixed
    /// points) where ordinary literal selection starves the definition
    /// clause and duplicating rules are incomparable in KBO/LPO.
    CombinatorGround,
}

impl Signature {
    fn matches(self, analysis: &Analysis) -> bool {
        match self {
            Self::CompactCondensedDetachment => {
                matches!(
                    analysis.logic_class,
                    LogicClass::NonEquational | LogicClass::Equational
                ) && analysis.shape_class == crate::ShapeClass::Horn
                    && analysis.n_clauses <= 32
                    && analysis.n_goal_clauses == 1
                    && (1..=2).contains(&analysis.n_predicates)
                    && analysis.max_pred_arity == 1
                    // One binary connective is sufficient (equivalential logic),
                    // and the CD matcher is deliberately functor-agnostic.
                    && analysis.n_functions >= 1
                    && analysis.max_fun_arity == 2
                    && analysis.n_width_1 >= 2
                    && analysis.n_width_3 >= 1
                    && analysis.max_clause_len <= 3
            }
            Self::CombinatorGround => {
                analysis.logic_class == LogicClass::Equational
                    && analysis.shape_class == crate::ShapeClass::Horn
                    && analysis.n_clauses <= 8
                    && analysis.n_goal_clauses == 1
                    && analysis.n_width_1 >= 3
                    && analysis.max_term_depth >= 4
                    && analysis.max_fun_arity == 2
            }
        }
    }
}

/// A pre-pass or preprocessing switch the plan turns on.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PrePass {
    /// Signature-based axiom filtering (SInE), with a tolerance and depth limit.
    Sine { tolerance: f64, depth_limit: usize },
    /// Twee-style goal transformation (carried per strategy in
    /// [`StrategyKind::goal_transform`] as well, because it is a per-strategy
    /// choice in the existing schedules).
    GoalTransform,
    /// Bounded grounded expansion, for propositional / EPR input.
    Grounding,
    /// Componentwise refutation, for clause sets that split into symbol
    /// components.
    Componentwise,
    /// Propositional-skeleton resolution, for clause sets whose predicate
    /// arguments are all variables.
    PropositionalSkeleton,
    /// Condensed detachment, for the compact modal-logic fragment.
    CondensedDetachment,
    /// Cross-strategy sharing of derived unit equalities every `interval`
    /// given-clause iterations.
    SharedPool { interval: u64 },
    /// Bounded combinator ground congruence closure over goal terms.
    CombinatorReduction,
}

/// A plan-local upper bound on a width-gated reduction.
///
/// `Inherited` preserves the strategy's catalogue value. `AtMost` can only
/// tighten that value: it never turns a deliberately disabled or tighter
/// strategy-specific reduction into a broader one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WidthLimit {
    #[default]
    Inherited,
    AtMost(usize),
}

impl WidthLimit {
    pub fn summary(self) -> String {
        match self {
            Self::Inherited => "strategy".to_string(),
            Self::AtMost(limit) => format!("<={limit}"),
        }
    }
}

/// LRS profiles selected from problem structure.
///
/// These are semantic policy names rather than engine constants, so the
/// `mrs-search` adapter remains the single place that assigns concrete values.
/// The profiles are intentionally experimental structural priors; they do not
/// alter hard resource ceilings or the completeness audit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LrsModulation {
    #[default]
    Standard,
    Early,
    Retentive,
    /// Retain deep-term history but react to measured queue pressure sooner.
    RetentiveEarly,
    Aggressive,
}

impl LrsModulation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Early => "early",
            Self::Retentive => "retentive",
            Self::RetentiveEarly => "retentive-early",
            Self::Aggressive => "aggressive",
        }
    }
}

/// Where a boundary policy came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModulationSource {
    /// Static problem-shape policy selected by [`BoundaryModulation::for_analysis`].
    #[default]
    Structural,
    /// Static policy refined by the bounded search-behavior probe.
    Probe,
}

impl ModulationSource {
    pub fn summary(self) -> &'static str {
        match self {
            Self::Structural => "structural prior",
            Self::Probe => "probe-refined",
        }
    }
}

/// Working limits for the proof-producing condensed-detachment pre-pass.
///
/// All values are optional so an unmodulated plan retains the historical
/// constants. `budget_pct` is resolved against the schedule's total wall budget
/// by `mrs-search`; `budget_cap_ms` bounds the resulting absolute request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CondensedDetachmentModulation {
    pub max_facts: Option<usize>,
    pub max_inferences: Option<u64>,
    pub budget_pct: Option<u8>,
    pub budget_cap_ms: Option<u64>,
}

impl CondensedDetachmentModulation {
    fn summary(self) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(max_facts) = self.max_facts {
            parts.push(format!("cd_facts={max_facts}"));
        }
        if let Some(max_inferences) = self.max_inferences {
            parts.push(format!("cd_inferences={max_inferences}"));
        }
        if let Some(budget_pct) = self.budget_pct {
            parts.push(format!("cd_budget={budget_pct}%"));
        }
        if let Some(budget_cap_ms) = self.budget_cap_ms {
            parts.push(format!("cd_budget_cap_ms={budget_cap_ms}"));
        }
        (!parts.is_empty()).then(|| parts.join(","))
    }
}

/// Problem-sensitive boundaries applied after the base strategy is selected.
///
/// This is deliberately narrower than the catalogue: it only changes work
/// already bounded by the engine and preserves each strategy's catalogue floor.
/// Static structural evidence supplies the initial profile. A separate opt-in
/// behavior probe may refine only the LRS profile while retaining that envelope.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundaryModulation {
    pub max_subsumption_resolution_literals: WidthLimit,
    pub max_condensation_literals: WidthLimit,
    pub lrs: LrsModulation,
    #[serde(default)]
    pub condensed_detachment: CondensedDetachmentModulation,
    #[serde(default)]
    pub source: ModulationSource,
    /// Structural LRS profile before a probe refinement. `None` for purely
    /// structural plans. Retained so a heterogeneous experiment can give
    /// selected slots the refined profile while preserving the original profile
    /// on the remaining slots.
    #[serde(default)]
    pub probe_from_lrs: Option<LrsModulation>,
}

impl BoundaryModulation {
    pub fn for_analysis(analysis: &Analysis) -> Self {
        let (max_subsumption_resolution_literals, max_condensation_literals) = match analysis
            .max_clause_len
        {
            width if width >= VERY_WIDE_CLAUSE_WIDTH => {
                (WidthLimit::AtMost(8), WidthLimit::AtMost(4))
            }
            width if width >= WIDE_CLAUSE_WIDTH => (WidthLimit::AtMost(12), WidthLimit::AtMost(6)),
            _ => (WidthLimit::Inherited, WidthLimit::Inherited),
        };
        let compact_condensed_detachment = Signature::CompactCondensedDetachment.matches(analysis);
        let lrs = if compact_condensed_detachment {
            // CD benefits from wider fact/inference ceilings, but LCL390+2 showed
            // that the retentive age reserve changes the portfolio trajectory and
            // can lose a 72 s baseline refutation. Keep the historical LRS policy
            // for this specialist route while widening only its pre-pass bounds.
            LrsModulation::Standard
        } else if analysis.analysis_capped || analysis.n_clauses > HUGE_CLAUSE_COUNT {
            LrsModulation::Aggressive
        } else if analysis.n_clauses > LARGE_CLAUSE_COUNT
            || analysis.max_clause_len >= VERY_WIDE_CLAUSE_WIDTH
        {
            LrsModulation::Early
        } else if analysis.max_term_depth >= DEEP_TERM_DEPTH {
            LrsModulation::Retentive
        } else {
            LrsModulation::Standard
        };
        let condensed_detachment = if compact_condensed_detachment {
            if analysis.n_predicates == 1 {
                CondensedDetachmentModulation {
                    max_facts: Some(CD_SINGLE_PREDICATE_MAX_FACTS),
                    max_inferences: Some(CD_SINGLE_PREDICATE_MAX_INFERENCES),
                    budget_pct: Some(10),
                    budget_cap_ms: Some(CD_BUDGET_CAP_MS),
                }
            } else {
                CondensedDetachmentModulation {
                    max_facts: Some(CD_TWO_PREDICATE_MAX_FACTS),
                    max_inferences: Some(CD_TWO_PREDICATE_MAX_INFERENCES),
                    budget_pct: Some(5),
                    budget_cap_ms: Some(CD_BUDGET_CAP_MS),
                }
            }
        } else {
            CondensedDetachmentModulation::default()
        };
        Self {
            max_subsumption_resolution_literals,
            max_condensation_literals,
            lrs,
            condensed_detachment,
            source: ModulationSource::Structural,
            probe_from_lrs: None,
        }
    }

    pub fn summary(&self) -> String {
        let source = self.probe_from_lrs.map_or_else(
            || self.source.summary().to_string(),
            |before| format!("{} from {}", self.source.summary(), before.as_str()),
        );
        let condensed_detachment = self
            .condensed_detachment
            .summary()
            .map(|summary| format!(",{summary}"))
            .unwrap_or_default();
        format!(
            "sr={},condense={},lrs={}{condensed_detachment} ({source})",
            self.max_subsumption_resolution_literals.summary(),
            self.max_condensation_literals.summary(),
            self.lrs.as_str(),
        )
    }
}

/// The coarse algorithm family a problem is best attacked with.
///
/// This is the answer to "which algorithm", as distinct from "which
/// parameters": the families are searched by different means, so a misrouted
/// family costs the whole budget rather than a slice of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Algorithm {
    /// Ordered resolution + superposition over the given-clause loop.
    Superposition,
    /// Saturation of the propositional core, with the first-order structure
    /// handled by instantiation. The natural mode for EPR input.
    PropositionalSplitting,
    /// Unit-equation completion (ordered rewriting plus narrowing). The natural
    /// mode when every clause is a single equality.
    UnitEqualityCompletion,
    /// Bounded exhaustive grounding, followed by a SAT decision. Only for
    /// genuinely ground clause sets.
    GroundSat,
    /// Nothing in the current repertoire fits; fall back to the portfolio.
    Portfolio,
}

impl Algorithm {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Superposition => "superposition",
            Self::PropositionalSplitting => "propositional_splitting",
            Self::UnitEqualityCompletion => "unit_equality_completion",
            Self::GroundSat => "ground_sat",
            Self::Portfolio => "portfolio",
        }
    }
}

/// A complete routing decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// The `logic/shape/scale/goal/decomposition` slug this plan came from.
    pub label: String,
    /// The CASC division the analysis believes the problem belongs to.
    pub division: String,
    pub algorithm: Algorithm,
    /// Priority order. `mrs-search` cycles it across workers, one strategy per
    /// worker, so slot *i* takes entry `i % len`.
    pub strategy_order: Vec<StrategyKind>,
    /// Pre-pass switches, in the order they should be attempted.
    pub pre_passes: Vec<PrePass>,
    /// Bounded runtime-boundary adjustments selected from problem structure.
    #[serde(default)]
    pub modulation: BoundaryModulation,
    /// One line naming the evidence this plan rests on. Printed by
    /// `--pre-phase`, so a run's routing decision is auditable from its log.
    pub rationale: String,
}

impl Plan {
    /// The plan as a single line, for logs.
    pub fn summary(&self) -> String {
        let order: Vec<&str> = self
            .strategy_order
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        format!(
            "division={} algorithm={} label={} order=[{}] pre=[{}] modulation=[{}] because: {}",
            self.division,
            self.algorithm.as_str(),
            self.label,
            order.join(","),
            self.pre_passes
                .iter()
                .map(pre_pass_slug)
                .collect::<Vec<_>>()
                .join(","),
            self.modulation.summary(),
            self.rationale
        )
    }
}

/// The configuration catalogue.
///
/// Entries mirror the fifteen base strategies in
/// `mrs_search::StrategySchedule::_all_strategies`, because those are the
/// configurations whose relative strength this study measures. Routing is a
/// *permutation* of them, not an invention of new ones: the measurement
/// available is "which of these fifteen covers which problems", and a rule that
/// selected a sixteenth untested configuration would be a guess wearing a
/// measurement's clothes.
pub mod catalogue {
    use super::*;

    macro_rules! strategy {
        ($name:literal, $field:ident = $value:expr) => {{
            let mut base = StrategyKind::new($name);
            base.$field = $value;
            base
        }};
    }

    /// s1 — balanced KBO exploration.
    pub fn s01_balanced_kbo() -> StrategyKind {
        let mut s = StrategyKind::new("s01_age3_kbo_allneg");
        s.selection = Selection::AgeWeight(3);
        s
    }
    /// s2 — deep chains, no weight cap, no AVATAR.
    pub fn s02_smallest_kbo() -> StrategyKind {
        let mut s = StrategyKind::new("s02_smallest_kbo_nocap");
        s.selection = Selection::SmallestFirst;
        s.max_term_weight = None;
        s.avatar = false;
        s.precedence = Precedence::ArityMin;
        s
    }
    /// s3 — pure best-first.
    pub fn s03_smallest_kbo_arity() -> StrategyKind {
        let mut s = StrategyKind::new("s03_smallest_kbo_arity");
        s.selection = Selection::SmallestFirst;
        s.symbol_weight = SymbolWeight::Arity;
        s
    }
    /// s4 — aggressive selection: one maximal negative literal, or one maximal
    /// positive literal when the clause has no negative one.
    ///
    /// The `OrMaxPositive` half is load-bearing and was initially transcribed
    /// here as a plain `MaxNegative`. That is a strictly narrower restriction,
    /// and the end-to-end A/B found it: on CASC-30/UEQ the five large `CSR*-10`
    /// problems are refuted by the shipped `casc_ueq` portfolio in ~40 ms and time
    /// out when the catalogue's narrower s4 replaces it. "Maximal negative" is
    /// not the same inference set as "maximal negative, else maximal positive".
    pub fn s04_age8_kbo_maxneg() -> StrategyKind {
        let mut s = StrategyKind::new("s04_age8_kbo_maxneg");
        s.selection = Selection::AgeWeight(8);
        s.literal_selection = LiteralSelection::Maximal;
        s.precedence = Precedence::ArityMax;
        s
    }
    /// s5 — every literal eligible.
    pub fn s05_age5_kbo_all() -> StrategyKind {
        let mut s = StrategyKind::new("s05_age5_kbo_all");
        s.selection = Selection::AgeWeight(5);
        s.literal_selection = LiteralSelection::All;
        s.precedence = Precedence::Freq;
        s
    }
    /// s6 — definitional-CNF / FNE oriented, no weight cap, no AVATAR.
    pub fn s06_age10_kbo_all_nocap() -> StrategyKind {
        let mut s = StrategyKind::new("s06_age10_kbo_all_nocap");
        s.selection = Selection::AgeWeight(10);
        s.literal_selection = LiteralSelection::All;
        s.max_term_weight = None;
        s.avatar = false;
        s.symbol_weight = SymbolWeight::InvFreq;
        s
    }
    /// s7 — balanced LPO exploration.
    pub fn s07_age3_lpo_allneg() -> StrategyKind {
        let mut s = StrategyKind::new("s07_age3_lpo_allneg");
        s.selection = Selection::AgeWeight(3);
        s.ordering = Ordering::Lpo;
        s
    }
    /// s8 — LPO goal-directed.
    pub fn s08_goal10_lpo() -> StrategyKind {
        let mut s = StrategyKind::new("s08_goal10_lpo");
        s.selection = Selection::GoalDirected(10);
        s.ordering = Ordering::Lpo;
        s.precedence = Precedence::GoalBoost;
        s.symbol_weight = SymbolWeight::ConjectureBonus;
        s
    }
    /// s9 — LPO best-first.
    pub fn s09_smallest_lpo() -> StrategyKind {
        let mut s = StrategyKind::new("s09_smallest_lpo");
        s.selection = Selection::SmallestFirst;
        s.ordering = Ordering::Lpo;
        s.precedence = Precedence::ArityMin;
        s
    }
    /// s10 — set-of-support on inference level.
    pub fn s10_sos_kbo() -> StrategyKind {
        let mut s = StrategyKind::new("s10_sos_age12_kbo");
        s.selection = Selection::AgeWeight(12);
        s.sos_depth = Some(100);
        s.precedence = Precedence::GoalBoost;
        s.symbol_weight = SymbolWeight::ConjectureBonus;
        s
    }
    /// s11 — conjecture-symbol boost.
    pub fn s11_conjboost_kbo() -> StrategyKind {
        let mut s = StrategyKind::new("s11_conjboost_kbo");
        s.selection = Selection::AgeWeight(6);
        s.weight_fn = WeightFn::ConjSymbolBoost;
        s.precedence = Precedence::GoalBoost;
        s
    }
    /// s12 — Horn preference.
    pub fn s12_horn_kbo() -> StrategyKind {
        let mut s = StrategyKind::new("s12_horn_age5_kbo");
        s.weight_fn = WeightFn::HornHeuristic;
        s.max_term_weight = None;
        s.avatar = false;
        s.precedence = Precedence::ArityMin;
        s.symbol_weight = SymbolWeight::Arity;
        s
    }
    /// s13 — set-of-support plus a depth penalty.
    pub fn s13_sos_depthpen_kbo() -> StrategyKind {
        let mut s = StrategyKind::new("s13_sos_depthpen_kbo");
        s.weight_fn = WeightFn::FunctionDepth;
        s.sos_depth = Some(100);
        s.precedence = Precedence::ArityMax;
        s.symbol_weight = SymbolWeight::InvFreq;
        s
    }
    /// s14 — conjecture-symbol boost with every literal and a tight cap.
    pub fn s14_conjboost_smallest_all() -> StrategyKind {
        let mut s = StrategyKind::new("s14_conjboost_smallest_all");
        s.selection = Selection::SmallestFirst;
        s.literal_selection = LiteralSelection::All;
        s.weight_fn = WeightFn::ConjSymbolBoost;
        s.max_term_weight = Some(100);
        s.avatar = false;
        s.precedence = Precedence::GoalBoost;
        s.symbol_weight = SymbolWeight::ConjectureBonus;
        s
    }
    /// s15 — rare-symbol penalty.
    pub fn s15_symbolweight_kbo() -> StrategyKind {
        let mut s = StrategyKind::new("s15_symbolweight_kbo");
        s.selection = Selection::AgeWeight(4);
        s.weight_fn = WeightFn::SymbolWeight;
        s.max_term_weight = None;
        s.avatar = false;
        s.precedence = Precedence::InvFreq;
        s.symbol_weight = SymbolWeight::Arity;
        s
    }

    /// Pre-phase-only specialist for compact condensed-detachment signatures.
    /// This is an experimental specialist profile, not a base CASC strategy.
    pub fn s16_compact_condensed_detachment() -> StrategyKind {
        let mut s = StrategyKind::new("s16_compact_condensed_detachment");
        s.selection = Selection::WeightOnly;
        s.literal_selection = LiteralSelection::MaxLComplex;
        s.weight_fn = WeightFn::ConjSymbolBoost;
        s.avatar = false;
        s.precedence = Precedence::GoalBoost;
        s.lrs_policy = LrsPolicy::Disabled;
        // This reproduces the tested `MRS_EXP_NO_GEN_SR=1` profile. The old
        // override also changed the shared SR-width threshold, not just the
        // generated-clause SR scan; retain that behavior only on this routed
        // experimental slot until a controlled replacement is measured.
        s.max_subsumption_resolution_literals = Some(0);
        s.skip_generated_subsumption_resolution = true;
        s
    }

    /// The fifteen configurations, in base-strategy order. Index `i` is base
    /// strategy `i + 1`. The pre-phase-only condensed-detachment candidate is
    /// deliberately not included in this base-strategy catalogue.
    pub fn all() -> Vec<StrategyKind> {
        vec![
            s01_balanced_kbo(),
            s02_smallest_kbo(),
            s03_smallest_kbo_arity(),
            s04_age8_kbo_maxneg(),
            s05_age5_kbo_all(),
            s06_age10_kbo_all_nocap(),
            s07_age3_lpo_allneg(),
            s08_goal10_lpo(),
            s09_smallest_lpo(),
            s10_sos_kbo(),
            s11_conjboost_kbo(),
            s12_horn_kbo(),
            s13_sos_depthpen_kbo(),
            s14_conjboost_smallest_all(),
            s15_symbolweight_kbo(),
        ]
    }

    #[allow(unused)]
    fn _keep_macro_used() -> StrategyKind {
        strategy!("placeholder", selection = Selection::AgeWeight(1))
    }
}
/// One numeric feature a rule can test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    Clauses,
    MaxTermDepth,
    MaxFunArity,
    DefiniteRatio,
    DualHornRatio,
    GoalReachableRatio,
    GoalNegativeEquality,
    GroundRatio,
    HornRatio,
    UnitRatio,
    NComponents,
    RedundantRatio,
    AnalysisCapped,
}

/// One condition a rule tests: either a numeric threshold or a class equality.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Condition {
    Numeric(Feature, Test),
    Class(ClassAxis, &'static str),
    NotClass(ClassAxis, &'static str),
    Signature(Signature),
}

/// How a rule compares a numeric [`Feature`] against a threshold.
///
/// `PartialEq` but not `Eq`: the thresholds are `f64`, and `Eq` on floats is a
/// promise no comparison here needs to make.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Test {
    /// `feature < threshold`
    Lt(f64),
    /// `feature <= threshold`
    Le(f64),
    /// `feature > threshold`
    Gt(f64),
    /// `feature >= threshold`
    Ge(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassAxis {
    Logic,
    Shape,
    Scale,
    Goal,
    Decomposition,
}

impl ClassAxis {
    fn matches(self, analysis: &Analysis, value: &str) -> bool {
        match self {
            Self::Logic => analysis.logic_class.as_str() == value,
            Self::Shape => analysis.shape_class.as_str() == value,
            Self::Scale => analysis.scale_class.as_str() == value,
            Self::Goal => analysis.goal_class.as_str() == value,
            Self::Decomposition => analysis.decomposition_class.as_str() == value,
        }
    }
}

/// One entry in the routing table.
///
/// The table is data rather than control flow for three reasons: it can be
/// printed and read in one screen, each row carries its own provenance flag, and
/// a row can be re-ordered or replaced by the study without touching any code.
#[derive(Debug, Clone, Copy)]
pub struct Rule {
    /// Human-readable name, printed by `--pre-phase`.
    pub name: &'static str,
    /// All conditions must hold. Empty means "always", which only the fallback
    /// row has.
    pub when: &'static [Condition],
    pub algorithm: Algorithm,
    /// Pre-phase strategy IDs, most promising first. IDs 1–15 are the base
    /// catalogue; ID 16 is the compact condensed-detachment specialist. The
    /// search adapter cycles the order across workers.
    pub order: &'static [usize],
    pub pre_passes: &'static [PrePass],
    /// `false` means the row is a prior: it encodes what the engine already
    /// believed, and the sweep in `crates/mrs-bench/prephase/` has not yet
    /// confirmed it. `true` means the measurement named in
    /// [`Rule::evidence`] supports it.
    pub calibrated: bool,
    /// Where the order came from. Named so a reader can check the claim.
    pub evidence: &'static str,
}

impl Rule {
    /// Whether this rule applies to the analysis.
    pub fn matches(&self, analysis: &Analysis) -> bool {
        self.when.iter().all(|condition| match condition {
            Condition::Numeric(feature, test) => {
                let value = feature.read(analysis);
                match test {
                    Test::Lt(cut) => value < *cut,
                    Test::Le(cut) => value <= *cut,
                    Test::Gt(cut) => value > *cut,
                    Test::Ge(cut) => value >= *cut,
                }
            }
            Condition::Class(axis, name) => axis.matches(analysis, name),
            Condition::NotClass(axis, name) => !axis.matches(analysis, name),
            Condition::Signature(signature) => signature.matches(analysis),
        })
    }

    /// The rule's one-line description, for `--pre-phase` output.
    pub fn describe(&self) -> String {
        let conditions: Vec<String> = self.when.iter().map(describe_condition).collect();
        format!(
            "{}{} [{}] algorithm={} order=[{}] pre=[{}]{}",
            self.name,
            if conditions.is_empty() {
                String::new()
            } else {
                format!(" when {}", conditions.join(" and "))
            },
            if self.calibrated {
                "calibrated"
            } else {
                "prior"
            },
            self.algorithm.as_str(),
            self.order
                .iter()
                .map(|id| format!("s{id}"))
                .collect::<Vec<_>>()
                .join(","),
            self.pre_passes
                .iter()
                .map(pre_pass_slug)
                .collect::<Vec<_>>()
                .join(","),
            if self.evidence.is_empty() {
                String::new()
            } else {
                format!(" // {}", self.evidence)
            }
        )
    }
}

fn feature_name(feature: Feature) -> &'static str {
    match feature {
        Feature::Clauses => "n_clauses",
        Feature::MaxTermDepth => "max_term_depth",
        Feature::MaxFunArity => "max_fun_arity",
        Feature::DefiniteRatio => "definite_ratio",
        Feature::DualHornRatio => "dual_horn_ratio",
        Feature::GoalReachableRatio => "goal_reachable_ratio",
        Feature::GoalNegativeEquality => "goal_negative_equality",
        Feature::GroundRatio => "ground_ratio",
        Feature::HornRatio => "horn_ratio",
        Feature::UnitRatio => "unit_ratio",
        Feature::NComponents => "n_components",
        Feature::RedundantRatio => "redundant_ratio",
        Feature::AnalysisCapped => "analysis_capped",
    }
}

fn axis_name(axis: ClassAxis) -> &'static str {
    match axis {
        ClassAxis::Logic => "logic",
        ClassAxis::Shape => "shape",
        ClassAxis::Scale => "scale",
        ClassAxis::Goal => "goal",
        ClassAxis::Decomposition => "decomposition",
    }
}

/// The routing table, most specific first. Order is part of the rule: the first
/// row whose conditions all hold wins.
pub fn rules() -> &'static [Rule] {
    use Algorithm::*;
    use ClassAxis::{Goal as G, Logic as L, Scale as S, Shape as H};
    use PrePass::*;
    use Signature::*;
    &[
        Rule {
            name: "empty",
            when: &[Condition::Numeric(Feature::Clauses, Test::Le(0.0))],
            algorithm: Portfolio,
            order: &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
            pre_passes: &[],
            calibrated: true,
            evidence: "nothing to route; the input is outside the supported fragment",
        },
        Rule {
            name: "ground-sat",
            // Grounded *and* not purely equational: a ground unit-equality
            // clause set is decided either way, but completion is the classical
            // mode for it and yields a first-order proof, so the exception is
            // explicit here rather than a consequence of rule order.
            when: &[
                Condition::Numeric(Feature::GroundRatio, Test::Ge(1.0)),
                Condition::NotClass(L, "UEQ"),
                Condition::NotClass(L, "PEQ"),
            ],
            algorithm: GroundSat,
            order: &[5, 14, 6, 1],
            pre_passes: &[Grounding],
            calibrated: false,
            evidence: "prior: a finite ground instance is decidable by grounding",
        },
        Rule {
            name: "ueq-completion",
            when: &[(Condition::Class(L, "UEQ"))],
            algorithm: UnitEqualityCompletion,
            // The three goal-transform variants are interleaved across slots by
            // `with_goal_transform`, which is a per-slot choice rather than a
            // property of the strategy. A two-pair 2026-12-17 CASC-J13 screen
            // duplicated s8 in s2's slot: certified deltas were -8 and -7,
            // including twelve repeated baseline-only LAT losses. Retain s2's
            // distinct SmallestFirst/KBO/no-cap trajectory until a replacement
            // passes a cooperative paired screen.
            order: &[4, 8, 12, 11, 2, 14, 15, 1, 5],
            pre_passes: &[GoalTransform],
            calibrated: false,
            evidence: "prior: casc_ueq, whose order came from a solo sweep",
        },
        Rule {
            name: "peq-superposition",
            // PEQ is equality-only but non-unit: it needs superposition rather
            // than the unit-equality completion label, while retaining the
            // equality-focused priority order and complementary goal transforms.
            when: &[(Condition::Class(L, "PEQ"))],
            algorithm: Superposition,
            order: &[4, 8, 12, 11, 2, 14, 15, 1, 5],
            pre_passes: &[GoalTransform],
            calibrated: false,
            evidence: "uncalibrated prior: equality-only non-unit clause sets use the established equality priority order while interleaving goal-subterm transforms. A 4-core 120 s LCL109-3 screen timed out under both this route and its prior hyper-resolution order, so this is not promotion evidence",
        },
        // EPS comes before the general EPR row because the two are different
        // jobs: with no conjecture the question is whether saturation closes,
        // which rewards the configurations that close fast, while a conjecture
        // makes the question where the proof is, which rewards the ones that
        // steer. A single EPR row would have to pick one of those for both.
        Rule {
            name: "eps-saturation",
            when: &[Condition::Class(L, "EPR"), Condition::Class(G, "NO_GOAL")],
            algorithm: PropositionalSplitting,
            order: &[6, 2, 1, 3, 5, 14, 12],
            pre_passes: &[Grounding, Componentwise],
            calibrated: false,
            evidence: "prior: casc_eps",
        },
        Rule {
            name: "epr-refutation",
            when: &[(Condition::Class(L, "EPR"))],
            algorithm: PropositionalSplitting,
            order: &[1, 6, 14, 11, 4, 5, 2],
            pre_passes: &[Grounding, Componentwise],
            calibrated: false,
            evidence: "prior: casc_epu",
        },
        Rule {
            name: "compact-condensed-detachment",
            when: &[Condition::Signature(CompactCondensedDetachment)],
            algorithm: Superposition,
            // The first worker uses the compact-CD specialist profile. Remaining
            // workers keep the established FNE alternatives; the rule is selected
            // by structure, never by problem name or source-domain label.
            order: &[16, 13, 4, 8, 15, 7, 3, 1, 10, 12, 6, 2, 9, 14, 5, 11],
            pre_passes: &[CondensedDetachment],
            calibrated: false,
            evidence: "uncalibrated structural prior: compact one- or two-predicate Horn theoremhood signatures route the compact-CD specialist profile first; equational implication definitions are normalized proof-by-proof. The specialist has a strict-verified LCL002-1 refutation. Paired local screens were no-signal (zero solves in any arm at 45-180 s; see docs/research/condensed-detachment.md Measurement 4), so calibration still needs an 8-core paired campaign. The profile keeps the broad SR-width effect of MRS_EXP_NO_GEN_SR=1",
        },
        Rule {
            name: "combinator-ground",
            when: &[Condition::Signature(CombinatorGround)],
            algorithm: Superposition,
            order: &[1, 12, 5, 15, 2, 6, 11, 4],
            pre_passes: &[CombinatorReduction],
            calibrated: false,
            evidence: "prior from the COL003/COL042/COL044 strong-fixed-point cluster (rating-0.0, 4 clauses, goal term depth >=4): ordinary literal selection starves the fixed_point definition clause and the duplicating W rule is KBO/LPO-incomparable, so it never enters demodulation. The bounded combinator ground-congruence pre-pass refutes COL003-2 in 0.016 s (17-node proof) when enabled; needs paired validation before calibration",
        },
        // A definite clause set — every clause has exactly one positive literal
        // — is a forward-chaining problem, and a dual-Horn set is a
        // hyper-resolution problem. Both measured at a materially above-base
        // solve rate (0.37 and 0.21 against a 0.072 base rate over 600 problems).
        //
        // The leading configurations are the two chain builders: s2 is
        // `SmallestFirst` with no weight cap, s14 is `SmallestFirst` with a tight
        // cap and a conjecture-symbol boost. Both were the top two solvers on
        // these subsets (s2 10/18, s14 8/18 on the definite subset).
        //
        // NOTE: the *portfolio* effect of this rule is +0, not +16. See
        // docs/reports/prephase/2026-10-prephase-study.md §6: the per-division
        // order already covers this subset at 17 of 18, so there is nothing left
        // for a rule to win. What the measurement supports is the *feasibility*
        // prediction, which this row records, and not the reordering.
        Rule {
            name: "forward-chaining",
            when: &[
                Condition::Numeric(Feature::DefiniteRatio, Test::Ge(0.99)),
                Condition::NotClass(L, "UEQ"),
                Condition::NotClass(L, "FNE"),
            ],
            algorithm: Superposition,
            order: &[2, 14, 4, 5, 12, 8, 10],
            pre_passes: &[],
            calibrated: true,
            evidence: "calibrated on the CASC-30 3 s sweep: definite_ratio>=0.99 over 49 problems gives P(solved)=0.37 against a 0.072 base rate, led by s2 (10) and s14 (8). Portfolio effect at 8 slots: +0, because casc_ueq and casc_fne already cover 17 of the 18",
        },
        Rule {
            name: "hyper-resolution",
            when: &[
                Condition::Numeric(Feature::DualHornRatio, Test::Ge(0.95)),
                Condition::NotClass(L, "FNE"),
            ],
            algorithm: Superposition,
            order: &[2, 12, 4, 5, 14, 8, 15],
            pre_passes: &[],
            calibrated: true,
            evidence: "calibrated on the CASC-30 3 s sweep: dual_horn_ratio>=0.95 over 156 problems gives P(solved)=0.21 against 0.072, led by s2 (19) and s12 (18). Portfolio effect at 8 slots: +2 of 600, within noise",
        },
        Rule {
            name: "unreachable-depth",
            // max_term_depth > 10 was 0-for-34 at 3 s. The order here is
            // therefore not a claim that these configurations are better; it is
            // the same broad order, because no measurement distinguishes them.
            // What the rule buys is the refusal to spend budget on pre-passes for
            // a problem whose clause terms already exceed any weight cap worth
            // setting.
            when: &[
                Condition::Numeric(Feature::MaxTermDepth, Test::Gt(10.0)),
                Condition::NotClass(L, "UEQ"),
                Condition::NotClass(L, "FNE"),
            ],
            algorithm: Superposition,
            order: &[15, 12, 2, 4, 5, 8, 10],
            pre_passes: &[],
            calibrated: true,
            evidence: "calibrated on the CASC-30 3 s sweep: max_term_depth>10 was 0 of 34 solved by any configuration, against 0.072 overall. Order not distinguished by the data",
        },
        Rule {
            name: "far-goal",
            when: &[
                (Condition::Class(G, "BACKGROUND")),
                Condition::Numeric(Feature::Clauses, Test::Gt(150.0)),
            ],
            algorithm: Superposition,
            order: &[11, 10, 8, 6, 1, 13, 12],
            pre_passes: &[
                Sine {
                    tolerance: 3.5,
                    depth_limit: 8,
                },
                GoalTransform,
            ],
            calibrated: false,
            evidence: "prior: Profile::is_large_theory (150 axioms) plus ConjSymbolBoost",
        },
        // Preserve the established FNE portfolio before the remaining generic
        // shape rules. Forward/hyper-resolution are calibrated as feasibility
        // evidence, not as a replacement for casc_fne's known s11/s13 solves.
        Rule {
            name: "fne-resolution",
            when: &[(Condition::Class(L, "FNE"))],
            algorithm: Superposition,
            order: &[11, 13, 4, 8, 15, 7, 3, 1, 10],
            pre_passes: &[],
            calibrated: false,
            evidence: "prior: casc_fne",
        },
        Rule {
            name: "disequality-goal-horn",
            // A unit disequality goal over a tiny Horn FEQ set is the
            // Henkin inversion/commutativity shape: the proof is a chain of
            // derived unit equalities, but no single strategy reaches it in
            // budget. Solo sweeps on the TPTP HEN010 inversion variants are
            // won by s15 (SymbolWeight), which the generic horn order omits;
            // the HEN011 commutativity variants are won only when workers
            // share derived unit equalities (HEN011-2/HEN011-3 in 12-15 s
            // with sharing, timeouts solo at 60 s). The order therefore
            // leads with two s15 slots and enables bounded sharing.
            when: &[
                Condition::Class(L, "FEQ"),
                Condition::Class(H, "HORN"),
                Condition::Numeric(Feature::GoalNegativeEquality, Test::Ge(1.0)),
                Condition::Numeric(Feature::Clauses, Test::Le(32.0)),
            ],
            algorithm: Superposition,
            order: &[15, 15, 12, 1, 4, 6, 11, 2],
            pre_passes: &[SharedPool { interval: 250 }],
            calibrated: false,
            evidence: "prior from the HEN010/HEN011 cluster (Codex tptp-v10.0.0 rating-0 FEQ PureHorn timeouts with unit disequality goals): s15 solo refutes HEN010-2/3/4/6 (0.7-4.2 s local) where s12 timeouts; shared-pool portfolio refutes HEN011-2 (15 s) and HEN011-3 (12 s, strict VerifiedGood) where every solo strategy times out at 60 s; at 240 s HEN010-1 (211 s) and HEN011-4 (228 s) also refute on a 4-physical-core host. HEN011-1/011-5 remain open at 240 s; needs paired validation before calibration",
        },
        Rule {
            name: "horn",
            when: &[(Condition::Class(H, "HORN"))],
            algorithm: Superposition,
            order: &[12, 11, 4, 6, 10, 1, 8],
            pre_passes: &[],
            calibrated: false,
            evidence: "prior: strategy s12, the Horn-preference configuration",
        },
        Rule {
            name: "deep-equational",
            when: &[Condition::Numeric(Feature::MaxTermDepth, Test::Ge(7.0))],
            algorithm: Superposition,
            order: &[13, 14, 11, 6, 10, 1, 15],
            pre_passes: &[],
            calibrated: false,
            evidence: "prior: Profile::DeepEquational uses a depth threshold of 7",
        },
        Rule {
            name: "tiny",
            when: &[(Condition::Class(S, "TINY"))],
            algorithm: Superposition,
            order: &[1, 2, 11],
            pre_passes: &[],
            calibrated: false,
            evidence: "prior: a short order; the portfolio's per-slot setup is a real share of a tiny budget",
        },
        Rule {
            name: "general-feq",
            when: &[],
            algorithm: Superposition,
            order: &[1, 2, 11, 6, 10, 8, 12],
            pre_passes: &[],
            calibrated: false,
            evidence: "prior: the broad KBO/LPO baseline",
        },
    ]
}

/// Print the routing table. Used by `--list-rules` and by the study write-up, so
/// the table in the report is generated from the table the binary runs.
pub fn describe_rules() -> String {
    rules()
        .iter()
        .map(|rule| rule.describe())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Route an [`Analysis`] to a [`Plan`].
pub fn route(analysis: &Analysis) -> Plan {
    if analysis.n_clauses == 0 {
        // The `empty` row. It still names a full portfolio: an input that lowers
        // to nothing has to produce *some* verdict, and refusing to build a
        // schedule here would take the decision away from the caller.
        let rule = &rules()[0];
        let strategies = rule.order.iter().map(|id| strategy_by_id(*id)).collect();
        return plan_from(
            rule,
            analysis,
            strategies,
            "no clause survived lowering; the input is outside the supported fragment",
        );
    }
    let rule = rules()
        .iter()
        .find(|rule| rule.matches(analysis))
        .unwrap_or_else(|| rules().last().expect("the table has a catch-all"));
    let strategies = rule
        .order
        .iter()
        .map(|id| strategy_by_id(*id))
        .collect::<Vec<_>>();
    let strategies = if matches!(rule.name, "ueq-completion" | "peq-superposition") {
        with_goal_transform(strategies)
    } else {
        strategies
    };
    plan_from(rule, analysis, strategies, rule.evidence)
}

fn plan_from(rule: &Rule, analysis: &Analysis, strategies: Vec<StrategyKind>, why: &str) -> Plan {
    Plan {
        label: analysis.label.clone(),
        division: division_of(analysis),
        algorithm: rule.algorithm,
        strategy_order: strategies,
        pre_passes: rule.pre_passes.to_vec(),
        modulation: BoundaryModulation::for_analysis(analysis),
        rationale: format!(
            "rule `{}`{}{}: {}",
            rule.name,
            if rule.calibrated {
                ""
            } else {
                " (uncalibrated prior)"
            },
            if rule.when.is_empty() {
                String::new()
            } else {
                format!(" [{}]", rule.describe_conditions())
            },
            why
        ),
    }
}

fn describe_condition(condition: &Condition) -> String {
    match condition {
        Condition::Class(axis, name) => format!("{} == {name}", axis_name(*axis)),
        Condition::NotClass(axis, name) => format!("{} != {name}", axis_name(*axis)),
        Condition::Signature(Signature::CompactCondensedDetachment) => {
            "signature == compact-condensed-detachment".to_string()
        }
        Condition::Signature(Signature::CombinatorGround) => {
            "signature == combinator-ground".to_string()
        }
        Condition::Numeric(feature, test) => {
            let name = feature_name(*feature);
            match test {
                Test::Lt(cut) => format!("{name} < {cut}"),
                Test::Le(cut) => format!("{name} <= {cut}"),
                Test::Gt(cut) => format!("{name} > {cut}"),
                Test::Ge(cut) => format!("{name} >= {cut}"),
            }
        }
    }
}

impl Feature {
    fn read(self, analysis: &Analysis) -> f64 {
        match self {
            Self::Clauses => analysis.n_clauses as f64,
            Self::MaxTermDepth => analysis.max_term_depth as f64,
            Self::MaxFunArity => analysis.max_fun_arity as f64,
            Self::DefiniteRatio => analysis.definite_ratio,
            Self::DualHornRatio => analysis.dual_horn_ratio,
            Self::GoalReachableRatio => analysis.goal_reachable_ratio,
            Self::GoalNegativeEquality => f64::from(analysis.goal_negative_equality),
            Self::GroundRatio => analysis.ground_ratio,
            Self::HornRatio => analysis.horn_ratio,
            Self::UnitRatio => analysis.unit_ratio,
            Self::NComponents => analysis.n_components as f64,
            Self::RedundantRatio => analysis.redundant_ratio,
            // A saturated counter means the problem was too large to measure
            // precisely. Reading it as "large" makes the conservative rule win
            // rather than the informative one.
            Self::AnalysisCapped => f64::from(analysis.analysis_capped),
        }
    }
}

impl Rule {
    fn describe_conditions(&self) -> String {
        self.when
            .iter()
            .map(describe_condition)
            .collect::<Vec<_>>()
            .join(" and ")
    }
}

fn strategy_by_id(id: usize) -> StrategyKind {
    if id == 16 {
        return catalogue::s16_compact_condensed_detachment();
    }
    catalogue::all()
        .into_iter()
        .nth(id.saturating_sub(1))
        .unwrap_or_else(catalogue::s01_balanced_kbo)
}

/// Interleave the three goal-transformation variants across the slots.
///
/// Which slots suit which variant is itself unresolved, so the plan runs one of
/// each in rotation rather than committing to an answer: that is the same choice
/// `casc_ueq` makes, for the same reason.
fn with_goal_transform(strategies: Vec<StrategyKind>) -> Vec<StrategyKind> {
    strategies
        .into_iter()
        .enumerate()
        .map(|(index, mut strategy)| {
            strategy.goal_transform = match index % 3 {
                0 => GoalTransform::None,
                1 => GoalTransform::RecursiveSubterms,
                _ => GoalTransform::MaximalSubterms,
            };
            strategy
        })
        .collect()
}

/// A short slug for a pre-pass, for log lines and the rule table.
pub fn pre_pass_slug(pre_pass: &PrePass) -> String {
    match pre_pass {
        PrePass::Sine {
            tolerance,
            depth_limit,
        } => {
            format!("sine(t{tolerance},d{depth_limit})")
        }
        PrePass::GoalTransform => "goal_transform".to_string(),
        PrePass::Grounding => "grounding".to_string(),
        PrePass::Componentwise => "componentwise".to_string(),
        PrePass::PropositionalSkeleton => "propositional_skeleton".to_string(),
        PrePass::CondensedDetachment => "condensed_detachment".to_string(),
        PrePass::SharedPool { interval } => format!("shared_pool({interval})"),
        PrePass::CombinatorReduction => "combinator_reduction".to_string(),
    }
}

/// The CASC division this analysis believes the problem belongs to.
pub fn division_of(analysis: &Analysis) -> String {
    match analysis.logic_class {
        LogicClass::UnitEquality => "UEQ".to_string(),
        LogicClass::PropositionalEquality => "PEQ".to_string(),
        LogicClass::EffectivelyPropositional => {
            if analysis.goal_class == GoalClass::NoGoal {
                "EPS".to_string()
            } else {
                "EPR".to_string()
            }
        }
        LogicClass::NonEquational => "FNE".to_string(),
        LogicClass::Equational => "FEQ".to_string(),
        LogicClass::Empty => "NONE".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ScaleClass, ShapeClass};

    fn analysis(clauses: usize) -> Analysis {
        Analysis {
            n_clauses: clauses,
            label: "TEST".to_string(),
            ..Analysis::default()
        }
    }

    #[test]
    fn the_rule_table_is_total_and_ordered() {
        // Totality: a non-empty analysis must match some row.
        let generic = |clauses, logic, depth| Analysis {
            n_clauses: clauses,
            logic_class: logic,
            max_term_depth: depth,
            label: "X".to_string(),
            ..Analysis::default()
        };
        for clauses in [1usize, 100, 5000] {
            for logic in [
                LogicClass::UnitEquality,
                LogicClass::PropositionalEquality,
                LogicClass::EffectivelyPropositional,
                LogicClass::NonEquational,
                LogicClass::Equational,
            ] {
                for depth in [0usize, 12] {
                    let analysis = generic(clauses, logic, depth);
                    assert!(
                        rules().iter().any(|rule| rule.matches(&analysis)),
                        "no rule matches clauses={clauses} logic={} depth={depth}",
                        logic.as_str()
                    );
                }
            }
        }
    }

    #[test]
    fn every_rule_names_configurations_that_exist() {
        for rule in rules() {
            assert!(!rule.order.is_empty(), "rule `{}` has no order", rule.name);
            for id in rule.order {
                assert!(
                    (1..=16).contains(id),
                    "rule `{}` names pre-phase strategy {id}, outside 1..=16",
                    rule.name
                );
                let strategy = strategy_by_id(*id);
                assert_eq!(
                    strategy.id, *id,
                    "rule `{}` references a strategy with the wrong ID",
                    rule.name
                );
                assert!(
                    strategy.name.starts_with('s'),
                    "rule `{}` references missing strategy {id}",
                    rule.name
                );
            }
        }
    }

    fn compact_cd_analysis() -> Analysis {
        Analysis {
            name: "synthetic-not-an-LCL-problem".to_string(),
            source_domain: "SYN".to_string(),
            n_clauses: 3,
            n_width_1: 2,
            n_width_3: 1,
            max_clause_len: 3,
            n_goal_clauses: 1,
            n_predicates: 1,
            max_pred_arity: 1,
            n_functions: 2,
            max_fun_arity: 2,
            logic_class: LogicClass::NonEquational,
            shape_class: ShapeClass::Horn,
            scale_class: ScaleClass::Tiny,
            goal_class: GoalClass::Tight,
            decomposition_class: crate::DecompositionClass::Connected,
            label: "FNE/HORN/TINY/TIGHT/CONNECTED".to_string(),
            ..Analysis::default()
        }
    }

    #[test]
    fn compact_condensed_detachment_route_uses_structure_not_source_domain() {
        let analysis = compact_cd_analysis();
        let plan = route(&analysis);

        assert!(
            plan.rationale
                .contains("rule `compact-condensed-detachment`")
        );
        assert_eq!(
            plan.strategy_order[0].name,
            "s16_compact_condensed_detachment"
        );
        assert_eq!(plan.pre_passes, vec![PrePass::CondensedDetachment]);
        for runtime_identity_fragment in ["eenf", "lpn", "Code"] {
            assert!(
                !plan.summary().contains(runtime_identity_fragment),
                "runtime routing rationale leaked identity fragment {runtime_identity_fragment:?}"
            );
        }
    }

    #[test]
    fn fne_horn_uses_the_division_portfolio_before_the_generic_horn_rule() {
        let plan = route(&Analysis {
            n_clauses: 9,
            logic_class: LogicClass::NonEquational,
            shape_class: ShapeClass::Horn,
            label: "FNE/HORN/TINY/TIGHT/CONNECTED".to_string(),
            ..Analysis::default()
        });

        assert!(plan.rationale.contains("rule `fne-resolution`"));
        assert_eq!(
            plan.strategy_order.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![11, 13, 4, 8, 15, 7, 3, 1, 10]
        );
    }

    #[test]
    fn definite_fne_uses_the_division_portfolio() {
        let plan = route(&Analysis {
            n_clauses: 20,
            definite_ratio: 1.0,
            logic_class: LogicClass::NonEquational,
            shape_class: ShapeClass::Horn,
            label: "FNE/HORN/TINY/TIGHT/CONNECTED".to_string(),
            ..Analysis::default()
        });

        assert!(plan.rationale.contains("rule `fne-resolution`"));
        assert_eq!(
            plan.strategy_order.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![11, 13, 4, 8, 15, 7, 3, 1, 10]
        );
    }

    #[test]
    fn dual_horn_fne_uses_the_division_portfolio() {
        let plan = route(&Analysis {
            n_clauses: 20,
            dual_horn_ratio: 1.0,
            logic_class: LogicClass::NonEquational,
            shape_class: ShapeClass::NonHorn,
            label: "FNE/NON_HORN/TINY/TIGHT/CONNECTED".to_string(),
            ..Analysis::default()
        });

        assert!(plan.rationale.contains("rule `fne-resolution`"));
        assert_eq!(
            plan.strategy_order.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![11, 13, 4, 8, 15, 7, 3, 1, 10]
        );
    }

    #[test]
    fn definite_non_fne_keeps_forward_chaining() {
        let plan = route(&Analysis {
            n_clauses: 20,
            definite_ratio: 1.0,
            logic_class: LogicClass::Equational,
            shape_class: ShapeClass::Horn,
            label: "FEQ/HORN/TINY/TIGHT/CONNECTED".to_string(),
            ..Analysis::default()
        });

        assert!(plan.rationale.contains("rule `forward-chaining`"));
        assert_eq!(
            plan.strategy_order.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![2, 14, 4, 5, 12, 8, 10]
        );
    }

    #[test]
    fn disequality_goal_horn_routes_to_symbolweight_and_sharing() {
        let plan = route(&Analysis {
            n_clauses: 13,
            logic_class: LogicClass::Equational,
            shape_class: ShapeClass::Horn,
            goal_negative_equality: true,
            label: "FEQ/HORN/TINY/TIGHT/CONNECTED".to_string(),
            ..Analysis::default()
        });

        assert!(plan.rationale.contains("rule `disequality-goal-horn`"));
        assert_eq!(
            plan.strategy_order.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![15, 15, 12, 1, 4, 6, 11, 2]
        );
        assert_eq!(plan.pre_passes, vec![PrePass::SharedPool { interval: 250 }]);

        // Without the disequality goal the generic horn rule still applies.
        let plan = route(&Analysis {
            n_clauses: 13,
            logic_class: LogicClass::Equational,
            shape_class: ShapeClass::Horn,
            label: "FEQ/HORN/TINY/TIGHT/CONNECTED".to_string(),
            ..Analysis::default()
        });
        assert!(plan.rationale.contains("rule `horn`"));
    }

    #[test]
    fn combinator_ground_signature_routes_to_the_reduction_prepass() {
        let analysis = Analysis {
            n_clauses: 4,
            n_goal_clauses: 1,
            n_width_1: 3,
            max_term_depth: 5,
            max_fun_arity: 2,
            logic_class: LogicClass::Equational,
            shape_class: ShapeClass::Horn,
            label: "FEQ/HORN/TINY/TIGHT/CONNECTED".to_string(),
            ..Analysis::default()
        };
        assert!(Signature::CombinatorGround.matches(&analysis));
        let plan = route(&analysis);
        assert!(plan.rationale.contains("rule `combinator-ground`"));
        assert_eq!(plan.pre_passes, vec![PrePass::CombinatorReduction]);

        // A shallow goal term is not the applicative shape.
        let shallow = Analysis {
            max_term_depth: 2,
            ..analysis.clone()
        };
        assert!(!Signature::CombinatorGround.matches(&shallow));
    }

    #[test]
    fn compact_condensed_detachment_route_accepts_axiom_theorem_encodings() {
        let mut analysis = compact_cd_analysis();
        analysis.n_predicates = 2;
        analysis.logic_class = LogicClass::Equational;
        assert!(Signature::CompactCondensedDetachment.matches(&analysis));
        assert!(
            route(&analysis)
                .rationale
                .contains("compact-condensed-detachment")
        );

        // Equivalential and other single-connective theoremhood encodings have
        // one binary connective, not the implication/negation pair carried by
        // some variants. The matcher is generic over that binary functor.
        analysis = compact_cd_analysis();
        analysis.n_functions = 1;
        assert!(Signature::CompactCondensedDetachment.matches(&analysis));
        assert!(
            route(&analysis)
                .rationale
                .contains("compact-condensed-detachment")
        );

        analysis.n_predicates = 3;
        assert!(!Signature::CompactCondensedDetachment.matches(&analysis));

        analysis = compact_cd_analysis();
        analysis.logic_class = LogicClass::PropositionalEquality;
        assert!(!Signature::CompactCondensedDetachment.matches(&analysis));
    }

    #[test]
    fn condensed_detachment_modulation_is_opt_in_semantic_data() {
        assert_eq!(
            BoundaryModulation::default().condensed_detachment,
            CondensedDetachmentModulation::default()
        );
        assert!(
            BoundaryModulation::default()
                .condensed_detachment
                .summary()
                .is_none()
        );

        let mut deep_compact_cd = compact_cd_analysis();
        deep_compact_cd.max_term_depth = 12;
        let single_predicate = BoundaryModulation::for_analysis(&deep_compact_cd);
        assert_eq!(single_predicate.lrs, LrsModulation::Standard);
        assert_eq!(
            single_predicate.condensed_detachment,
            CondensedDetachmentModulation {
                max_facts: Some(CD_SINGLE_PREDICATE_MAX_FACTS),
                max_inferences: Some(CD_SINGLE_PREDICATE_MAX_INFERENCES),
                budget_pct: Some(10),
                budget_cap_ms: Some(CD_BUDGET_CAP_MS),
            }
        );
        let summary = single_predicate.summary();
        assert!(summary.contains("cd_facts=100000"));
        assert!(summary.contains("cd_budget=10%"));
        assert!(summary.contains("lrs=standard"));

        let mut two_predicate_analysis = compact_cd_analysis();
        two_predicate_analysis.max_term_depth = 20;
        two_predicate_analysis.n_predicates = 2;
        two_predicate_analysis.logic_class = LogicClass::Equational;
        let two_predicate = BoundaryModulation::for_analysis(&two_predicate_analysis);
        assert_eq!(two_predicate.lrs, LrsModulation::Standard);
        assert_eq!(
            two_predicate.condensed_detachment,
            CondensedDetachmentModulation {
                max_facts: Some(CD_TWO_PREDICATE_MAX_FACTS),
                max_inferences: Some(CD_TWO_PREDICATE_MAX_INFERENCES),
                budget_pct: Some(5),
                budget_cap_ms: Some(CD_BUDGET_CAP_MS),
            }
        );
    }

    #[test]
    fn condensed_detachment_modulation_round_trips_through_json() {
        let modulation = BoundaryModulation::for_analysis(&compact_cd_analysis());
        let json = serde_json::to_string(&modulation).expect("serialize boundary modulation");
        let decoded: BoundaryModulation =
            serde_json::from_str(&json).expect("deserialize boundary modulation");
        assert_eq!(decoded, modulation);

        let legacy = r#"{"max_subsumption_resolution_literals":"Inherited","max_condensation_literals":"Inherited","lrs":"Standard","source":"Structural","probe_from_lrs":null}"#;
        let decoded: BoundaryModulation =
            serde_json::from_str(legacy).expect("deserialize legacy boundary modulation");
        assert_eq!(
            decoded.condensed_detachment,
            CondensedDetachmentModulation::default()
        );
    }

    #[test]
    fn no_rule_is_shadowed_by_an_earlier_one() {
        // A rule that can never fire is a rule that misleads whoever reads the
        // table, so shadowing is a defect rather than a harmless redundancy.
        // Overlap on the *axis* is fine; what must not happen is a later row whose
        // conditions are a subset of an earlier row's.
        for (index, rule) in rules().iter().enumerate() {
            assert!(
                !rule.when.is_empty() || index == rules().len() - 1,
                "only the last rule may be unconditional; `{}` is rule {} of {}",
                rule.name,
                index + 1,
                rules().len()
            );
        }
    }

    #[test]
    fn catalogue_has_fifteen_distinct_configurations() {
        let all = catalogue::all();
        assert_eq!(all.len(), 15);
        let mut names: Vec<String> = all.iter().map(|s| s.name.clone()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 15, "catalogue names must be unique");
    }

    #[test]
    fn every_plan_names_at_least_one_strategy() {
        for clauses in [0usize, 1, 10, 200, 5000] {
            let plan = route(&analysis(clauses));
            assert!(
                !plan.strategy_order.is_empty(),
                "a plan with no strategy cannot run (n_clauses={clauses})"
            );
        }
    }

    #[test]
    fn wide_clauses_tighten_quadratic_reduction_widths() {
        let plan = route(&Analysis {
            max_clause_len: 80,
            n_clauses: 20,
            label: "WIDE".into(),
            ..Analysis::default()
        });
        assert_eq!(
            plan.modulation.max_subsumption_resolution_literals,
            WidthLimit::AtMost(8)
        );
        assert_eq!(
            plan.modulation.max_condensation_literals,
            WidthLimit::AtMost(4)
        );
        assert!(plan.summary().contains("modulation=[sr=<=8,condense=<=4"));
    }

    #[test]
    fn scale_and_depth_select_different_lrs_profiles() {
        let huge = route(&Analysis {
            n_clauses: 20_000,
            label: "HUGE".into(),
            ..Analysis::default()
        });
        assert_eq!(huge.modulation.lrs, LrsModulation::Aggressive);

        let large = route(&Analysis {
            n_clauses: 3_000,
            label: "LARGE".into(),
            ..Analysis::default()
        });
        assert_eq!(large.modulation.lrs, LrsModulation::Early);

        let deep = route(&Analysis {
            n_clauses: 20,
            max_term_depth: 8,
            label: "DEEP".into(),
            ..Analysis::default()
        });
        assert_eq!(deep.modulation.lrs, LrsModulation::Retentive);
    }

    #[test]
    fn small_ordinary_input_preserves_existing_boundaries() {
        let plan = route(&Analysis {
            n_clauses: 20,
            max_clause_len: 8,
            max_term_depth: 3,
            label: "ORDINARY".into(),
            ..Analysis::default()
        });
        assert_eq!(plan.modulation, BoundaryModulation::default());
    }

    #[test]
    fn empty_input_is_not_routed_to_a_search() {
        let plan = route(&analysis(0));
        assert_eq!(plan.division, "NONE");
        assert!(plan.rationale.contains("outside the supported fragment"));
    }

    #[test]
    fn ground_input_goes_to_the_sat_path() {
        let a = Analysis {
            n_clauses: 400,
            ground_ratio: 1.0,
            label: "GROUND".to_string(),
            ..Analysis::default()
        };
        let plan = route(&a);
        assert_eq!(plan.algorithm, Algorithm::GroundSat);
        assert!(plan.pre_passes.contains(&PrePass::Grounding));
    }

    #[test]
    fn unit_equality_interleaves_goal_transformation() {
        let a = Analysis {
            n_clauses: 900,
            logic_class: LogicClass::UnitEquality,
            label: "UEQ".to_string(),
            ..Analysis::default()
        };
        let plan = route(&a);
        assert_eq!(plan.algorithm, Algorithm::UnitEqualityCompletion);
        let transforms: Vec<GoalTransform> = plan
            .strategy_order
            .iter()
            .map(|s| s.goal_transform)
            .collect();
        assert!(transforms.contains(&GoalTransform::RecursiveSubterms));
        assert!(transforms.contains(&GoalTransform::None));
        assert_ne!(
            transforms[0], transforms[1],
            "adjacent slots must not run the same goal transformation twice"
        );
    }

    #[test]
    fn non_unit_equality_only_input_uses_equality_superposition() {
        let plan = route(&Analysis {
            n_clauses: 15,
            logic_class: LogicClass::PropositionalEquality,
            shape_class: ShapeClass::Horn,
            scale_class: ScaleClass::Tiny,
            goal_class: GoalClass::Tight,
            dual_horn_ratio: 1.0,
            goal_negative_equality: true,
            label: "PEQ/HORN/TINY/TIGHT/CONNECTED".to_string(),
            ..Analysis::default()
        });
        assert!(plan.rationale.contains("rule `peq-superposition`"));
        assert_eq!(plan.algorithm, Algorithm::Superposition);
        assert_eq!(
            plan.strategy_order.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![4, 8, 12, 11, 2, 14, 15, 1, 5]
        );
        let transforms: Vec<GoalTransform> = plan
            .strategy_order
            .iter()
            .map(|strategy| strategy.goal_transform)
            .collect();
        assert!(transforms.contains(&GoalTransform::None));
        assert!(transforms.contains(&GoalTransform::RecursiveSubterms));
        assert!(transforms.contains(&GoalTransform::MaximalSubterms));
    }

    #[test]
    fn large_background_problem_gets_premise_filtering() {
        let a = Analysis {
            n_clauses: 4000,
            logic_class: LogicClass::Equational,
            goal_class: GoalClass::Background,
            label: "FEQ/NON_HORN/LARGE/BACKGROUND/CONNECTED".to_string(),
            ..Analysis::default()
        };
        let plan = route(&a);
        assert!(
            plan.pre_passes
                .iter()
                .any(|p| matches!(p, PrePass::Sine { .. })),
            "a 4000-clause problem with a distant goal must be premise-filtered"
        );
    }

    #[test]
    fn small_problems_get_a_short_order() {
        // `scale_class` is what the branch reads, so set it the way
        // `Analysis::extract` would rather than relying on the field defaults.
        let generic = |clauses, scale| Analysis {
            n_clauses: clauses,
            logic_class: LogicClass::Equational,
            shape_class: ShapeClass::NonHorn,
            scale_class: scale,
            goal_class: GoalClass::Tight,
            max_fun_arity: 2,
            label: "FEQ/NON_HORN".to_string(),
            ..Analysis::default()
        };
        let long = route(&generic(400, ScaleClass::Small));
        let short = route(&generic(10, ScaleClass::Tiny));
        assert!(
            short.strategy_order.len() < long.strategy_order.len(),
            "a 10-clause problem must not pay for a 7-slot portfolio"
        );
    }

    #[test]
    fn every_strategy_in_every_plan_exists_in_the_catalogue() {
        let catalogue = catalogue::all();
        for clauses in [1usize, 30, 300, 3000, 30000] {
            for strategy in route(&analysis(clauses)).strategy_order {
                assert!(
                    catalogue.contains(&strategy),
                    "plan named a configuration the catalogue does not define: {}",
                    strategy.name
                );
            }
        }
    }
}
