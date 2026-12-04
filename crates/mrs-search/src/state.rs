//! Search state: processed and unprocessed clause sets.

use crate::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// TEMP-DUMP: one line per clause pushed to the queue (measurement only).
pub(crate) fn dump_clause(
    clause: &IdClause,
    bank: &mrs_core::term_bank::TermBank,
    symbols: &mrs_core::SymbolTable,
) -> String {
    use mrs_core::term_bank::{IdAtom, TermNode};
    fn term(
        t: mrs_core::term_bank::TermId,
        bank: &mrs_core::term_bank::TermBank,
        symbols: &mrs_core::SymbolTable,
        out: &mut String,
    ) {
        match bank.get(t) {
            TermNode::Var(v) => out.push_str(&format!("X{v}")),
            TermNode::App(f, args) => {
                out.push_str(symbols.resolve(*f));
                if !args.is_empty() {
                    out.push('(');
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        term(*a, bank, symbols, out);
                    }
                    out.push(')');
                }
            }
        }
    }
    let mut out = String::new();
    for (i, lit) in clause.literals.iter().enumerate() {
        if i > 0 {
            out.push_str(" | ");
        }
        if !lit.positive {
            out.push('~');
        }
        match &lit.atom {
            IdAtom::Pred(p, args) => {
                out.push_str(symbols.resolve(*p));
                if !args.is_empty() {
                    out.push('(');
                    for (j, a) in args.iter().enumerate() {
                        if j > 0 {
                            out.push(',');
                        }
                        term(*a, bank, symbols, &mut out);
                    }
                    out.push(')');
                }
            }
            IdAtom::Eq(l, r) => {
                term(*l, bank, symbols, &mut out);
                out.push('=');
                term(*r, bank, symbols, &mut out);
            }
        }
    }
    format!("{}\t{}", clause.id.0, out)
}
use std::time::Instant;

use mrs_calculus::demodulation::DemodMemo;
use mrs_calculus::ordering::SymbolConfig;
use mrs_core::SymbolId;
use mrs_core::clause::{Clause, ClauseId, ClauseIdGen};
use mrs_core::term_bank::{IdAtom, IdClause, IdLiteral, TermBank, TermId};
use mrs_core::witness::{ProofArena, ProofNodeId, ProofWitness};
use mrs_index::literal_index::LiteralIndex;
use mrs_index::stree::STreeId;

use crate::avatar::AvatarContext;
use crate::unprocessed::UnprocessedSet;

#[cfg(feature = "parent-guidance")]
fn sample_hash(
    given: ClauseId,
    partner: ClauseId,
    kind: mrs_core::ml::parent_guidance::InferenceKind,
) -> f32 {
    use std::hash::{Hash, Hasher};
    let mut ids = [given.0, partner.0];
    ids.sort_unstable();
    let mut hasher = rustc_hash::FxHasher::default();
    ids.hash(&mut hasher);
    kind.hash(&mut hasher);
    (hasher.finish() >> 40) as f32 / (1u32 << 24) as f32
}

/// The mutable state of a proof search.
///
/// Tracks processed (active) clauses, unprocessed (passive) clauses,
/// and a clause store mapping IDs to `IdClause` for proof reconstruction.
/// A shared `TermBank` owns all interned terms; conversion to legacy `Clause`
/// is deferred to proof-extraction time only.
pub struct SearchState {
    /// Clauses that have been selected and had all inferences generated.
    /// Indexed by predicate symbol for fast resolution partner lookup.
    pub processed: LiteralIndex,
    /// STree indexing the LHS of oriented unit equalities for fast demodulation.
    /// The value is (from_id, to_id, unit_clause_id).
    pub demod_index: STreeId<(TermId, TermId, ClauseId)>,
    /// Memo of terms `demod_index` has already been shown not to rewrite.
    ///
    /// Valid only for `demod_index`; every insert into or removal from it must
    /// call [`DemodMemo::invalidate`]. Per worker, so no sharing and no locking.
    /// See `mrs-calculus::demodulation`.
    pub demod_memo: DemodMemo,
    /// Clauses waiting to be selected.
    pub unprocessed: UnprocessedSet,
    /// Maps clause IDs to `IdClause` (for proof extraction).
    pub clause_store: HashMap<ClauseId, IdClause>,
    /// Dedicated owning storage for formula-provenance steps (FOF/NNF/Skolemization).
    /// Kept separate from live search clauses at the type boundary.
    pub formula_store: HashMap<ClauseId, mrs_core::term_bank::IdFormulaStep>,
    /// Append-only proof arena preserving exact derivation steps.
    pub proof_arena: ProofArena,
    /// Generator for fresh clause IDs.
    pub id_gen: ClauseIdGen,
    /// Configuration for symbol precedence and weights.
    pub config: Arc<SymbolConfig>,
    /// AVATAR context for clause splitting.
    pub avatar: AvatarContext,
    /// Derived empty clause IDs for each refuted branch.
    pub branch_empty_ids: Vec<ClauseId>,
    /// Dormant processed clauses (inactive under current AVATAR model).
    pub dormant_processed: HashMap<ClauseId, IdClause>,
    /// Clauses that were in `unprocessed` but are currently inactive.
    pub dormant_unprocessed: HashMap<ClauseId, IdClause>,
    /// Binary function symbols detected as commutative (from `f(X,Y)=f(Y,X)` axioms).
    pub comm_symbols: HashSet<SymbolId>,
    /// Binary function symbols detected as associative.
    pub assoc_symbols: HashSet<SymbolId>,
    /// Problem-clause IDs that justify the detected AC symbols.
    pub ac_axiom_ids: Vec<ClauseId>,
    /// Wall-clock deadline for the current search.
    pub search_deadline: Option<Instant>,
    /// Symbol table for mapping SymbolId to strings (used by ML features and TSTP output).
    pub symbols: Arc<mrs_core::SymbolTable>,
    /// Interned-term arena shared by all clauses in this search.
    pub term_bank: TermBank,
    /// Maps a clause ID to the IDs of all clauses generated from it (its children).
    pub children: HashMap<ClauseId, Vec<ClauseId>>,
    /// Clauses whose orphan-elimination edges have already been registered.
    dependency_registered: HashSet<ClauseId>,
    /// Optional stop-flag shared across parallel strategy threads.
    ///
    /// When set to `true` by another thread (e.g. because it found a
    /// refutation), the search loop treats it as an additional timeout and
    /// returns `SearchResult::Timeout` at the next time-check iteration.
    pub stop_flag: Option<Arc<AtomicBool>>,
    /// Shared pool of globally discovered unit equalities.
    ///
    /// Each entry is a full, topologically-sorted ancestor chain (input
    /// clauses first, the shared unit-equality clause last) rather than a
    /// single bare clause, so that a receiving thread can splice the entire
    /// justification into its own `clause_store` with remapped IDs. This
    /// preserves proof reconstructability: a shared clause must never end
    /// up in the final extracted proof with an empty/unjustified parent
    /// list (previously stamped `inference(shared, [status(thm)], [])`,
    /// which fails GDV-style structural leaf/parent checks).
    pub shared_pool: Option<Arc<std::sync::RwLock<Vec<crate::SharedClauseChain>>>>,
    /// Stable keys already imported from the shared pool.
    pub shared_pool_seen: HashSet<String>,
    /// Directory to log ML feature vectors and labels to.
    pub log_ml_data: Option<String>,
    /// Whether to log in CSV format instead of wincode.
    pub ml_log_csv: bool,
    /// Sampled parent-pair vectors, parent ids, operation kind, and whether
    /// the full inference routine produced a non-tautological result.
    #[cfg(feature = "parent-guidance")]
    pub parent_pairs: Vec<mrs_core::ml::parent_guidance::ParentPairSample>,
    #[cfg(feature = "parent-guidance")]
    pub parent_guidance_enabled: bool,
    #[cfg(feature = "parent-guidance")]
    pub parent_guidance_sample_probability: f32,
    #[cfg(feature = "parent-guidance")]
    pub parent_guidance_threshold: Option<f32>,
    #[cfg(feature = "parent-guidance")]
    pub parent_guidance_model: Option<Arc<mrs_core::ml::parent_guidance::ParentGuidanceModel>>,
    /// Loaded ML model for clause scoring.
    #[cfg(feature = "ml-guidance")]
    pub ml_model: Option<Arc<mrs_core::ml::model::ClauseClassifier>>,
    /// Cached scores for clauses
    #[cfg(feature = "ml-guidance")]
    pub scores: HashMap<ClauseId, f32>,
    /// Per-strategy performance counters (incremented by `given_clause::search`).
    pub stats: crate::SearchStats,
    /// Weight function used for passive-queue priority.  Copied from `SearchConfig`
    /// at `new_with_ml` time so every call site can access it cheaply.
    pub weight_fn: crate::ClauseWeightFn,
    /// Relational goal distance map for multi-hop conjecture guidance.
    pub goal_map: Arc<crate::goal_distance::GoalDistanceMap>,
    /// Symbols that appear in any goal-connected clause (distance < 100).
    /// Kept for backwards compatibility and fast membership lookup.
    pub goal_symbols: rustc_hash::FxHashSet<mrs_core::SymbolId>,
}

impl SearchState {
    /// Cooperative run budget shared by setup and inference helpers.
    pub fn budget_expired(&self) -> bool {
        self.search_deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
            || self
                .stop_flag
                .as_ref()
                .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed))
    }
    /// Creates a new search state from legacy `Clause` inputs.
    ///
    /// All input clauses are interned into a fresh `TermBank` and converted
    /// to `IdClause`. AVATAR splitting is performed if `use_avatar` is true.
    pub fn new(
        initial_clauses: Vec<Clause>,
        id_gen: ClauseIdGen,
        config: Arc<SymbolConfig>,
        symbols: Arc<mrs_core::SymbolTable>,
        use_avatar: bool,
    ) -> Self {
        Self::new_with_ml(
            initial_clauses,
            Vec::new(),
            id_gen,
            config,
            symbols,
            use_avatar,
            None,
            false,
            crate::ClauseWeightFn::Standard,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_with_ml(
        initial_clauses: Vec<Clause>,
        provenance: Vec<Clause>,
        id_gen: ClauseIdGen,
        config: Arc<SymbolConfig>,
        symbols: Arc<mrs_core::SymbolTable>,
        use_avatar: bool,
        log_ml_data: Option<String>,
        ml_log_csv: bool,
        weight_fn: crate::ClauseWeightFn,
    ) -> Self {
        Self::new_with_ml_from_refs(
            &initial_clauses,
            &provenance,
            id_gen,
            config,
            symbols,
            use_avatar,
            log_ml_data,
            ml_log_csv,
            weight_fn,
        )
    }

    /// Build a search state from borrowed immutable problem data.
    ///
    /// Portfolio workers use this entry point so their private term banks and
    /// indexes can be built without first cloning the full legacy clause and
    /// proof-provenance vectors. The borrowed clauses are consumed into the
    /// worker-local term bank before this function returns.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_with_ml_from_refs(
        initial_clauses: &[Clause],
        provenance: &[Clause],
        id_gen: ClauseIdGen,
        config: Arc<SymbolConfig>,
        symbols: Arc<mrs_core::SymbolTable>,
        use_avatar: bool,
        log_ml_data: Option<String>,
        ml_log_csv: bool,
        weight_fn: crate::ClauseWeightFn,
    ) -> Self {
        // AVATAR marker symbols are interned lazily when a split actually
        // allocates the corresponding SAT variable.  Keeping this Arc allows
        // strategy states to share the immutable input table until the first
        // marker is needed; `Arc::make_mut` then gives that state its own copy.
        let mut symbols = symbols;

        let mut term_bank = TermBank::new();
        let mut clause_store: HashMap<ClauseId, IdClause> = HashMap::default();
        let mut unprocessed = UnprocessedSet::new(config.clone());
        let mut avatar = AvatarContext::new();
        let mut id_gen = id_gen;

        // Pre-compute relational goal-distance reachability map from input clauses.
        let goal_map = Arc::new(crate::goal_distance::GoalDistanceMap::compute(
            initial_clauses,
        ));
        let goal_symbols = goal_map.conjecture_symbols().clone();

        for clause in initial_clauses {
            assert!(
                clause.formula.is_none(),
                "formula provenance must be supplied separately from initial search clauses"
            );
            let id_clause = term_bank.clause_from_legacy(clause);
            let goal_dist = goal_map.clause_goal_distance(&id_clause, &term_bank);
            let w = crate::weight::clause_weight_fn(
                &id_clause, &term_bank, &config, &weight_fn, &goal_map,
            );
            if use_avatar {
                if let Some(splits) = avatar.split_clause_id(
                    &id_clause,
                    &mut id_gen,
                    &term_bank,
                    &mut clause_store,
                    Arc::make_mut(&mut symbols),
                ) {
                    for split in splits {
                        let sw = crate::weight::clause_weight_fn(
                            &split, &term_bank, &config, &weight_fn, &goal_map,
                        );
                        let s_goal_dist = goal_map.clause_goal_distance(&split, &term_bank);
                        clause_store.insert(split.id, split.clone());
                        unprocessed.push(&split, &term_bank, sw, Some(s_goal_dist), None);
                    }
                } else {
                    clause_store.insert(id_clause.id, id_clause.clone());
                    unprocessed.push(&id_clause, &term_bank, w, Some(goal_dist), None);
                }
            } else {
                clause_store.insert(id_clause.id, id_clause.clone());
                unprocessed.push(&id_clause, &term_bank, w, Some(goal_dist), None);
            }
        }

        // Provenance-only clauses (non-clausal FOF-level proof steps, e.g.
        // NNF/Skolemization results from `mrs_cnf::clausify_with_provenance`)
        // are registered in `clause_store` for proof-extraction lookup ONLY.
        // They must never touch `unprocessed`/`processed`: their `literals`
        // are empty (real content lives in `formula`), which the given-clause
        // loop would otherwise misread as the empty clause (a refutation).
        let mut formula_store = HashMap::default();
        for clause in provenance {
            debug_assert!(
                clause.formula.is_some() || !clause.literals.is_empty(),
                "provenance clauses must have formula: Some(_) or non-empty literals"
            );
            if let Ok(formula_step) = mrs_core::clause::FormulaStep::try_from(clause.clone()) {
                let id_step = term_bank.formula_step_from_legacy(&formula_step);
                formula_store.insert(id_step.id, id_step);
            }
            let id_clause = term_bank.clause_from_legacy(clause);
            clause_store.insert(id_clause.id, id_clause);
        }

        let mut proof_arena = ProofArena::new();
        for (id, clause) in &clause_store {
            let witness = if let Some(w) = &clause.witness {
                w.clone()
            } else {
                match &clause.source {
                    mrs_core::clause::ClauseSource::Input { name, role } => ProofWitness::Input {
                        name: name.clone(),
                        role: role.clone(),
                    },
                    mrs_core::clause::ClauseSource::Introduced { symbol, .. } => {
                        ProofWitness::Definition {
                            symbol: *symbol,
                            defining_formula: clause.formula.clone(),
                        }
                    }
                    mrs_core::clause::ClauseSource::Inference { rule, parents } => {
                        ProofWitness::Legacy {
                            rule,
                            parents: parents.iter().map(|p| ProofNodeId(p.0)).collect(),
                        }
                    }
                }
            };
            let parents = match &clause.source {
                mrs_core::clause::ClauseSource::Inference { parents, .. }
                | mrs_core::clause::ClauseSource::Introduced { parents, .. } => {
                    parents.iter().map(|p| ProofNodeId(p.0)).collect()
                }
                mrs_core::clause::ClauseSource::Input { .. } => smallvec::SmallVec::new(),
            };
            proof_arena.alloc(*id, witness, parents);
        }

        Self {
            processed: LiteralIndex::new(),
            demod_index: STreeId::new(),
            demod_memo: DemodMemo::new(),
            unprocessed,
            clause_store,
            formula_store,
            proof_arena,
            id_gen,
            config,
            avatar,
            branch_empty_ids: Vec::new(),
            dormant_processed: HashMap::default(),
            dormant_unprocessed: HashMap::default(),
            comm_symbols: HashSet::default(),
            assoc_symbols: HashSet::default(),
            ac_axiom_ids: Vec::new(),
            search_deadline: None,
            symbols,
            term_bank,
            children: HashMap::default(),
            dependency_registered: HashSet::default(),
            stop_flag: None,
            shared_pool: None,
            shared_pool_seen: HashSet::default(),
            log_ml_data,
            ml_log_csv,
            #[cfg(feature = "parent-guidance")]
            parent_pairs: Vec::new(),
            #[cfg(feature = "parent-guidance")]
            parent_guidance_enabled: false,
            #[cfg(feature = "parent-guidance")]
            parent_guidance_sample_probability: 0.0,
            #[cfg(feature = "parent-guidance")]
            parent_guidance_threshold: None,
            #[cfg(feature = "parent-guidance")]
            parent_guidance_model: None,
            #[cfg(feature = "ml-guidance")]
            ml_model: None,
            #[cfg(feature = "ml-guidance")]
            scores: HashMap::default(),
            stats: crate::SearchStats::default(),
            weight_fn,
            goal_map,
            goal_symbols,
        }
    }

    /// Computes the clause weight using the strategy's configured weight function.
    pub fn compute_weight(&self, clause: &IdClause) -> u32 {
        crate::weight::clause_weight_fn(
            clause,
            &self.term_bank,
            &self.config,
            &self.weight_fn,
            &self.goal_map,
        )
    }

    /// Registers a clause in `clause_store` and the append-only `proof_arena`.
    /// The first registered logical representation is retained in both stores.
    pub fn store_clause(&mut self, clause: &IdClause) {
        let clause = self
            .clause_store
            .entry(clause.id)
            .or_insert_with(|| clause.clone());
        if self.proof_arena.node_for_clause(clause.id).is_none() {
            let witness = if let Some(w) = &clause.witness {
                w.clone()
            } else {
                match &clause.source {
                    mrs_core::clause::ClauseSource::Input { name, role } => ProofWitness::Input {
                        name: name.clone(),
                        role: role.clone(),
                    },
                    mrs_core::clause::ClauseSource::Introduced { symbol, .. } => {
                        ProofWitness::Definition {
                            symbol: *symbol,
                            defining_formula: clause.formula.clone(),
                        }
                    }
                    mrs_core::clause::ClauseSource::Inference { rule, parents } => {
                        ProofWitness::Legacy {
                            rule,
                            parents: parents.iter().map(|p| ProofNodeId(p.0)).collect(),
                        }
                    }
                }
            };
            let parents = match &clause.source {
                mrs_core::clause::ClauseSource::Inference { parents, .. }
                | mrs_core::clause::ClauseSource::Introduced { parents, .. } => {
                    parents.iter().map(|p| ProofNodeId(p.0)).collect()
                }
                mrs_core::clause::ClauseSource::Input { .. } => smallvec::SmallVec::new(),
            };
            self.proof_arena.alloc(clause.id, witness, parents);
        }
    }

    /// Registers a formula-provenance step in `formula_store`, `clause_store` and `proof_arena`.
    pub fn store_formula_step(&mut self, step: mrs_core::term_bank::IdFormulaStep) {
        let id = step.id;
        self.formula_store.entry(id).or_insert_with(|| step.clone());
        let id_clause: IdClause = step.into();
        self.store_clause(&id_clause);
    }

    /// Registers a validated `SearchClause` in `clause_store` and `proof_arena`.
    pub fn store_search_clause(&mut self, clause: &mrs_core::term_bank::SearchClause) {
        self.store_clause(clause);
    }

    /// Enqueues a validated `SearchClause` into `unprocessed`.
    pub fn push_unprocessed_search_clause(
        &mut self,
        clause: mrs_core::term_bank::SearchClause,
        weight: u32,
        score: Option<f32>,
    ) {
        let id_clause = clause.into_inner();
        self.push_unprocessed(&id_clause, weight, score);
    }

    /// Enqueues a clause into `unprocessed` using its computed weight and relational goal distance.
    pub fn push_unprocessed(&mut self, clause: &IdClause, weight: u32, score: Option<f32>) {
        let search_clause = mrs_core::term_bank::SearchClauseRef::try_from(clause)
            .expect("formula provenance cannot be enqueued for search");
        self.store_clause(clause);
        let goal_dist = self.goal_map.clause_goal_distance(clause, &self.term_bank);
        if let Some(path) = std::env::var_os("MRS_DUMP_GENERATED")
            && let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
        {
            use std::io::Write;
            let line = dump_clause(clause, &self.term_bank, &self.symbols);
            let _ = writeln!(file, "{weight}\t{goal_dist}\t{line}");
        }
        self.unprocessed
            .push_search_clause(search_clause, weight, Some(goal_dist), score);
    }

    /// Computes and caches the ML score for a clause.
    #[cfg(feature = "ml-guidance")]
    pub fn get_ml_score(&mut self, clause: &IdClause) -> Option<f32> {
        if let Some(model) = &self.ml_model {
            if let Some(&score) = self.scores.get(&clause.id) {
                return Some(score);
            }
            let weight =
                crate::weight::clause_weight_id(clause, &self.term_bank, &self.config) as f32;
            let feats =
                mrs_core::ml::features::extract(clause, &self.term_bank, &self.symbols, weight);

            use burn::tensor::Tensor;
            let tensor = Tensor::<1>::from_floats(feats, &burn::tensor::Device::flex());
            let tensor = tensor.reshape([1, 128]); // batch size 1
            let logit = model.forward(tensor).into_scalar();
            self.scores.insert(clause.id, logit);
            Some(logit)
        } else {
            None
        }
    }

    /// Sample candidate parent pairs, or reject them only when an explicit
    /// model and logit threshold have both been configured.
    #[cfg(feature = "parent-guidance")]
    pub fn reject_parent_pair(
        &mut self,
        given: &IdClause,
        partner: &IdClause,
        kind: mrs_core::ml::parent_guidance::InferenceKind,
        selected_literals: usize,
    ) -> (bool, Option<usize>) {
        if !self.parent_guidance_enabled {
            return (false, None);
        }
        let threshold = self.parent_guidance_threshold;
        let sample = self.log_ml_data.is_some()
            && self
                .parent_guidance_model
                .as_ref()
                .is_none_or(|model| model.inference_kind == kind as u8)
            && sample_hash(given.id, partner.id, kind) < self.parent_guidance_sample_probability;
        let sample_index = if sample && self.parent_pairs.len() < 200_000 {
            let mut parents = [given.id, partner.id];
            parents.sort_unstable();
            let index = self.parent_pairs.len();
            self.parent_pairs.push((
                [0.0; mrs_core::ml::parent_guidance::PARENT_FEATURE_DIM],
                parents,
                kind,
                None,
            ));
            Some(index)
        } else {
            None
        };
        if !sample && threshold.is_none() {
            return (false, None);
        }
        let model = self.parent_guidance_model.as_ref();
        let features = mrs_core::ml::parent_guidance::extract_parent_features(
            given,
            partner,
            kind,
            selected_literals,
            &self.term_bank,
            &self.symbols,
        );
        if let Some(index) = sample_index {
            self.parent_pairs[index].0 = features;
            self.stats.parent_guidance_sampled += 1;
        }
        let rejected = match (model, threshold) {
            (Some(model), Some(threshold)) if model.inference_kind == kind as u8 => {
                let score = model.score(&features);
                score.is_finite() && score < threshold
            }
            _ => false,
        };
        (rejected, (!rejected).then_some(sample_index).flatten())
    }

    #[cfg(feature = "parent-guidance")]
    pub fn record_parent_pair_outcome(
        &mut self,
        sample_index: Option<usize>,
        produced_inference: bool,
    ) {
        if self
            .search_deadline
            .is_some_and(|deadline| std::time::Instant::now() >= deadline)
        {
            return;
        }
        if let Some((_, _, _, label)) =
            sample_index.and_then(|index| self.parent_pairs.get_mut(index))
        {
            *label = Some(produced_inference);
        }
    }

    /// Total number of clauses stored.
    pub fn total_clauses(&self) -> usize {
        self.clause_store.len()
    }

    /// Removes a clause and all its descendants from all active and passive sets.
    /// Startup dependency eviction, not SAT-based global subsumption. Ordinary
    /// backward subsumption deliberately does not erase every derived child:
    /// a descendant is not redundant just because its historical parent was
    /// simplified or removed. Any broader orphan policy needs a separate
    /// fairness/redundancy argument and replay coverage.
    pub fn remove_clause_and_orphans(&mut self, id: ClauseId, ordering: &crate::TermOrdering) {
        let mut stack = vec![id];
        let mut visited = HashSet::default();

        while let Some(current) = stack.pop() {
            if self.budget_expired() {
                return;
            }
            if !visited.insert(current) {
                continue;
            }

            // Remove from processed and demod_index
            if let Some(p) = self.processed.remove(current, &self.term_bank)
                && p.literals.len() == 1
                && p.literals[0].positive
            {
                use mrs_calculus::ordering::TermComparison;
                use mrs_core::term_bank::IdAtom;
                if let IdAtom::Eq(l, r) = &p.literals[0].atom {
                    if ordering.compare_id(*l, *r, &self.term_bank) == TermComparison::Greater {
                        self.demod_index
                            .remove(*l, &self.term_bank, &(*l, *r, p.id));
                        self.demod_memo.invalidate(*l, &self.term_bank);
                    } else if ordering.compare_id(*r, *l, &self.term_bank)
                        == TermComparison::Greater
                    {
                        self.demod_index
                            .remove(*r, &self.term_bank, &(*r, *l, p.id));
                        self.demod_memo.invalidate(*r, &self.term_bank);
                    }
                }
            }

            // Remove from unprocessed
            self.unprocessed.remove(current);

            // Remove from dormant sets
            self.dormant_processed.remove(&current);
            self.dormant_unprocessed.remove(&current);

            // Add children to stack
            if let Some(children) = self.children.get(&current) {
                stack.extend(children.iter().copied());
            }
        }
    }

    /// Checks if a clause is active under the current AVATAR model.
    pub fn is_active(&self, clause: &IdClause) -> bool {
        clause
            .avatar
            .iter()
            .all(|&a| self.avatar.current_model.contains(&a))
    }

    /// Registers a new clause in the store and tracks its dependencies.
    pub fn register_clause(&mut self, clause: &IdClause) {
        // Search may carry an AC-normalized copy of a clause, but the proof
        // store must retain the first form registered for its ID. This keeps
        // both input provenance and derived inference formulas aligned with
        // the actual pre-normalization result that was generated.
        self.store_clause(clause);
        if !self.dependency_registered.insert(clause.id) {
            return;
        }
        // Dependency edges must describe the authoritative first form too,
        // not a later operational copy supplied under the same clause ID.
        let clause = &self.clause_store[&clause.id];
        match &clause.source {
            mrs_core::clause::ClauseSource::Inference { rule, parents } => {
                let is_destructive = *rule == "demodulation" || *rule == "subsumption_resolution";
                for (i, &parent) in parents.iter().enumerate() {
                    // For destructive inference rules, the primary target clause is always
                    // at index 0. Subsequent parents are auxiliary rewrites or subsuming clauses.
                    // We only track the primary target for orphan elimination. If an auxiliary
                    // parent is backward-subsumed, we should NOT delete the derived clause,
                    // otherwise we lose completeness.
                    if is_destructive && i > 0 {
                        continue;
                    }
                    self.children.entry(parent).or_default().push(clause.id);
                }
            }
            mrs_core::clause::ClauseSource::Introduced { parents, .. } => {
                for &parent in parents {
                    self.children.entry(parent).or_default().push(clause.id);
                }
            }
            mrs_core::clause::ClauseSource::Input { .. } => {}
        }
    }

    /// Normalizes a clause's literals/atoms modulo AC symbols using right-association.
    /// Canonicalizes equality literals by placing the smaller TermId argument first.
    pub fn ac_normalize_clause(
        &mut self,
        clause: IdClause,
        ac_syms: &HashSet<SymbolId>,
    ) -> IdClause {
        if ac_syms.is_empty() {
            return clause;
        }
        let mut norm_lits = Vec::with_capacity(clause.literals.len());
        for lit in clause.literals {
            let norm_atom = match lit.atom {
                IdAtom::Pred(sym, args) => {
                    let norm_args = args
                        .iter()
                        .map(|&arg| self.term_bank.ac_normalize(arg, ac_syms))
                        .collect();
                    IdAtom::Pred(sym, norm_args)
                }
                IdAtom::Eq(l, r) => {
                    let norm_l = self.term_bank.ac_normalize(l, ac_syms);
                    let norm_r = self.term_bank.ac_normalize(r, ac_syms);
                    if norm_l.0 <= norm_r.0 {
                        IdAtom::Eq(norm_l, norm_r)
                    } else {
                        IdAtom::Eq(norm_r, norm_l)
                    }
                }
            };
            norm_lits.push(IdLiteral {
                positive: lit.positive,
                atom: norm_atom,
            });
        }
        let mut norm_clause =
            IdClause::new_avatar(clause.id, norm_lits, clause.source, clause.avatar);
        norm_clause.formula = clause.formula;
        norm_clause
    }

    /// Create a proof-visible AC normalization step when the operational
    /// representation differs from the clause already in the store.
    pub fn ac_normalize_for_search(
        &mut self,
        clause: IdClause,
        ac_syms: &HashSet<SymbolId>,
    ) -> IdClause {
        if ac_syms.is_empty() {
            return clause;
        }
        let mut normalized = self.ac_normalize_clause(clause.clone(), ac_syms);
        if normalized.literals == clause.literals {
            return clause;
        }
        self.register_clause(&clause);
        let normalized_id = self.id_gen.next();
        normalized.id = normalized_id;
        let mut parents = vec![clause.id];
        parents.extend(self.ac_axiom_ids.iter().copied());
        normalized.source = mrs_core::clause::ClauseSource::Inference {
            rule: "ac_normalization",
            parents: parents.into(),
        };
        normalized.witness = Some(ProofWitness::AcNormalization {
            parent: ProofNodeId(clause.id.0),
            ac_symbols: ac_syms.iter().copied().collect(),
            source_axioms: self
                .ac_axiom_ids
                .iter()
                .map(|id| ProofNodeId(id.0))
                .collect(),
        });
        self.register_clause(&normalized);
        normalized
    }

    /// Recursively AC-normalizes all active clauses and updates their weights in queues.
    pub fn ac_normalize_all(&mut self, ac_syms: &HashSet<SymbolId>) {
        if ac_syms.is_empty() {
            return;
        }

        // Re-populate the passive queue with the original clauses. Search
        // normalizes each selected copy, while the store remains the exact
        // proof/provenance representation.
        let unprocessed_ids: Vec<_> = self.unprocessed.iter().collect();
        let mut unprocessed_clauses = Vec::new();
        for id in unprocessed_ids {
            if self.budget_expired() {
                return;
            }
            if let Some(clause) = self.clause_store.get(&id) {
                unprocessed_clauses.push(clause.clone());
            }
        }

        // Fix: Restore strict chronological generation order for age_queue (FIFO)
        unprocessed_clauses.sort_unstable_by_key(|c| c.id.0);

        let optional_queues = self.unprocessed.optional_queues();
        self.unprocessed = crate::unprocessed::UnprocessedSet::new(self.config.clone());
        self.unprocessed.set_optional_queues(optional_queues);
        for clause in unprocessed_clauses {
            if self.budget_expired() {
                return;
            }
            let w = self.compute_weight(&clause);
            #[cfg(feature = "ml-guidance")]
            let score = self.get_ml_score(&clause);
            #[cfg(not(feature = "ml-guidance"))]
            let score = None;
            self.push_unprocessed(&clause, w, score);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrs_calculus::ordering::SymbolConfig;
    use mrs_core::SymbolTable;
    #[cfg(feature = "ml-guidance")]
    use mrs_core::clause::{Clause, ClauseSource};
    #[cfg(feature = "ml-guidance")]
    use std::time::Instant;

    #[test]
    fn avatar_symbols_are_not_preinterned() {
        let symbols = Arc::new(SymbolTable::new());
        let state = SearchState::new(
            vec![],
            ClauseIdGen::new(),
            Arc::new(SymbolConfig::default()),
            symbols,
            true,
        );

        assert_eq!(state.symbols.len(), 0);
        assert!(state.symbols.resolve_name("spl0_1").is_none());
    }

    #[test]
    fn ac_normalization_preserves_input_clause_shape() {
        use mrs_core::clause::{Clause, ClauseSource};
        use mrs_core::{Atom, Literal, Term};

        let mut symbols = SymbolTable::new();
        let f = symbols.intern("f");
        let a = symbols.intern("a");
        let b = symbols.intern("b");
        let input = Clause::new(
            ClauseId(0),
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::constant(b), Term::constant(a)]),
                Term::constant(a),
            ))],
            ClauseSource::Input {
                name: "commutative_axiom".into(),
                role: "axiom".into(),
            },
        );
        let mut state = SearchState::new(
            vec![input],
            ClauseIdGen::new(),
            Arc::new(SymbolConfig::default()),
            Arc::new(symbols),
            false,
        );
        let mut ac = HashSet::default();
        ac.insert(f);

        let original = state.clause_store.get(&ClauseId(0)).unwrap().clone();
        state.ac_normalize_all(&ac);
        let normalized = state.clause_store.get(&ClauseId(0)).unwrap();

        assert_eq!(normalized.literals, original.literals);
        assert!(matches!(normalized.source, ClauseSource::Input { .. }));
    }

    #[test]
    fn repeated_registration_retains_one_authoritative_dependency_set() {
        use mrs_core::clause::ClauseSource;
        let mut state = SearchState::new(
            vec![],
            ClauseIdGen::new(),
            Arc::new(SymbolConfig::default()),
            Arc::new(SymbolTable::new()),
            false,
        );
        let clause = IdClause::new(
            ClauseId(9),
            vec![],
            ClauseSource::Inference {
                rule: "resolution",
                parents: vec![ClauseId(100), ClauseId(200)].into(),
            },
        );
        state.register_clause(&clause);
        state.register_clause(&clause);
        let mut changed = clause.clone();
        changed.source = ClauseSource::Inference {
            rule: "copy",
            parents: vec![ClauseId(300)].into(),
        };
        state.store_clause(&changed);
        state.register_clause(&changed);
        assert_eq!(state.children[&ClauseId(100)], vec![ClauseId(9)]);
        assert_eq!(state.children[&ClauseId(200)], vec![ClauseId(9)]);
        assert!(!state.children.contains_key(&ClauseId(300)));
        let node = state.proof_arena.get(ProofNodeId(9)).unwrap();
        assert_eq!(
            node.parents.as_slice(),
            &[ProofNodeId(100), ProofNodeId(200)]
        );
        assert_eq!(state.proof_arena.len(), 1);
    }

    #[test]
    fn formula_provenance_stays_in_proof_storage_only() {
        use mrs_core::clause::ClauseSource;
        let provenance = Clause::new_formula_step(
            ClauseId(91),
            mrs_core::Formula::False,
            ClauseSource::Input {
                name: "formula".into(),
                role: "axiom".into(),
            },
        );
        let state = SearchState::new_with_ml(
            vec![],
            vec![provenance],
            ClauseIdGen::new(),
            Arc::new(SymbolConfig::default()),
            Arc::new(SymbolTable::new()),
            false,
            None,
            false,
            crate::ClauseWeightFn::Standard,
        );
        assert!(state.unprocessed.is_empty());
        assert!(state.processed.is_empty());
        assert!(!state.clause_store[&ClauseId(91)].is_empty());
        assert!(state.formula_store.contains_key(&ClauseId(91)));
        assert_eq!(state.formula_store[&ClauseId(91)].id, ClauseId(91));
        assert!(state.proof_arena.node_for_clause(ClauseId(91)).is_some());
    }

    #[test]
    fn ac_normalization_retains_same_name_unary_terms() {
        use mrs_core::clause::ClauseSource;
        use mrs_core::{Atom, Literal, Term};

        let mut symbols = SymbolTable::new();
        let f = symbols.intern("arity_shared_f");
        let a = symbols.intern("arity_shared_a");
        let b = symbols.intern("arity_shared_b");
        let unary = Term::app(f, vec![Term::constant(a)]);
        let binary = Term::app(f, vec![unary.clone(), Term::constant(b)]);
        let clause = mrs_core::clause::Clause::new(
            ClauseId(0),
            vec![Literal::pos(Atom::eq(binary, Term::constant(a)))],
            ClauseSource::Input {
                name: "arity_shared".into(),
                role: "axiom".into(),
            },
        );
        let mut state = SearchState::new(
            vec![clause],
            ClauseIdGen::new(),
            Arc::new(SymbolConfig::default()),
            Arc::new(symbols),
            false,
        );
        let mut ac = HashSet::default();
        ac.insert(f);

        let original = state.clause_store.get(&ClauseId(0)).unwrap().clone();
        let normalized = state.ac_normalize_clause(original, &ac);
        let legacy = state.term_bank.clause_to_legacy(&normalized);
        let Atom::Eq(left, right) = &legacy.literals[0].atom else {
            panic!("expected equality clause");
        };
        let outer = [left, right]
            .into_iter()
            .find(|term| matches!(term, Term::App(symbol, args) if *symbol == f && args.len() == 2))
            .expect("outer application must be retained");
        let Term::App(symbol, args) = outer else {
            unreachable!()
        };
        assert_eq!(*symbol, f);
        assert_eq!(args.len(), 2);
        assert!(
            matches!(&args[0], Term::App(inner, inner_args) if *inner == f && inner_args.len() == 1)
        );
    }

    #[cfg(feature = "ml-guidance")]
    #[test]
    fn benchmark_scoring_overhead() {
        let mut symbols = SymbolTable::new();
        let mut bank = mrs_core::term_bank::TermBank::new();
        let p = symbols.intern("p");

        let mut clauses = Vec::new();
        for id in 1..=2000 {
            let lits = vec![mrs_core::Literal::pos(mrs_core::Atom::pred(p, vec![]))];
            let clause = Clause::new(
                ClauseId(id),
                lits,
                ClauseSource::Input {
                    name: "test".into(),
                    role: "axiom".into(),
                },
            );
            clauses.push(bank.clause_from_legacy(&clause));
        }

        let mut state = SearchState::new(
            vec![],
            ClauseIdGen::new(),
            std::sync::Arc::new(SymbolConfig::default()),
            std::sync::Arc::new(symbols),
            false,
        );

        let device = Default::default();
        let model = Arc::new(mrs_core::ml::model::ClauseClassifier::new(&device));
        state.ml_model = Some(model);

        // Run warm-up
        let _ = state.get_ml_score(&clauses[0]);

        let start = Instant::now();
        for c in &clauses {
            let _ = state.get_ml_score(c);
        }
        let elapsed = start.elapsed();
        let avg_time = elapsed.as_secs_f64() * 1_000_000.0 / clauses.len() as f64;

        println!(
            "Average ML scoring latency: {:.4} microseconds/clause",
            avg_time
        );

        let limit = if cfg!(debug_assertions) {
            10000.0
        } else {
            100.0
        };
        assert!(
            avg_time < limit,
            "ML scoring latency overhead ({:.4} µs) is too high!",
            avg_time
        );
    }
}
