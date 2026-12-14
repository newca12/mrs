//! Bounded, proof-producing ground congruence closure for combinator-shaped
//! equality fragments.
//!
//! The archived proofs of problems such as `COL003-2` never normalize the goal
//! term: greedy $B/W$ rewriting of $J f$ diverges by duplication.  Instead,
//! cvc5/Z3-style solvers instantiate unit equations only at ground terms that
//! already occur in the goal/e-graph, and E/Vampire derive a handful of
//! schematic lemmas.  This pre-pass implements the ground route:
//!
//! 1. resolve the negative predicate goal against its definition clause to a
//!    unit disequality (the step every archived proof starts with, and the one
//!    literal selection can starve in the main loop);
//! 2. build an e-graph over ground terms: match every unit equation
//!    (forward, LHS to RHS) against graph terms, add ground instances, union
//!    them, and union congruence-equal applications;
//! 3. when the two goal sides become connected, replay the connecting path as
//!    ordinary demodulation steps on the goal clause, each carrying a
//!    demodulation witness, and close by equality resolution.
//!
//! A successful pass is therefore an ordinary replayable proof.  A timeout,
//! exhausted bound, non-ground goal, or unrecognized input simply falls
//! through to the regular portfolio.  Bounds are time, operation count, and
//! term size; at the defaults they keep this pass well under a gigabyte.

use std::time::{Duration, Instant};

use mrs_calculus::equality::equality_resolve;
use mrs_calculus::resolution::resolve;
use mrs_core::clause::{Clause, ClauseId, ClauseIdGen, ClauseSource, Literal};
use mrs_core::display::DisplayWithSymbols;
use mrs_core::formula::Atom;
use mrs_core::symbol::SymbolId;
use mrs_core::term::Term;
use mrs_core::witness::{DemodStepWitness, ProofNodeId, ProofWitness};
use mrs_proof::tstp::format_tstp_with_limit;
use mrs_unify::matching::match_term;

use crate::{HashMap, HashSet, SearchResult};

pub const DEFAULT_BUDGET_MS: u64 = 500;
pub const DEFAULT_MAX_STEPS: usize = 20_000;
pub const DEFAULT_MAX_TERM_SIZE: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StopReason {
    #[default]
    NotRun,
    Refutation,
    NoFragment,
    NoGoals,
    Deadline,
    MaxSteps,
    Exhausted,
}

impl StopReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotRun => "not_run",
            Self::Refutation => "refutation",
            Self::NoFragment => "no_fragment",
            Self::NoGoals => "no_goals",
            Self::Deadline => "deadline",
            Self::MaxSteps => "max_steps",
            Self::Exhausted => "exhausted",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Limits {
    /// Bound on e-graph operations (new terms plus unions), not wall steps.
    pub max_steps: usize,
    pub max_term_size: usize,
}

impl Limits {
    pub fn defaults() -> Self {
        Self {
            max_steps: DEFAULT_MAX_STEPS,
            max_term_size: DEFAULT_MAX_TERM_SIZE,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Telemetry {
    pub shape_matched: bool,
    pub stop_reason: StopReason,
    pub rules: usize,
    pub candidate_goals: usize,
    /// E-graph operations consumed (new terms plus unions).
    pub rewrites: usize,
    pub terms: usize,
    pub elapsed_ms: u64,
}

#[derive(Clone)]
struct UnitRule {
    clause: Clause,
    lhs: Term,
    rhs: Term,
}

pub fn try_refutation(
    clauses: &[Clause],
    provenance: &[Clause],
    id_gen: &mut ClauseIdGen,
    symbols: &mrs_core::SymbolTable,
    budget: Duration,
    limits: Limits,
    telemetry: &mut Telemetry,
) -> Option<SearchResult> {
    try_refutation_with_proof_limit(
        clauses, provenance, id_gen, symbols, budget, limits, telemetry, None,
    )
}

/// As [`try_refutation`], with an optional serialized-proof ceiling: an
/// over-ceiling proof is emitted as empty text instead of a retained
/// proof-sized string.
#[allow(clippy::too_many_arguments)]
pub fn try_refutation_with_proof_limit(
    clauses: &[Clause],
    provenance: &[Clause],
    id_gen: &mut ClauseIdGen,
    symbols: &mrs_core::SymbolTable,
    budget: Duration,
    limits: Limits,
    telemetry: &mut Telemetry,
    proof_bytes_limit: Option<usize>,
) -> Option<SearchResult> {
    let started = Instant::now();
    let deadline = started + budget;
    if budget.is_zero() {
        telemetry.stop_reason = StopReason::Deadline;
        return None;
    }

    // Fragment gate: at least one binary-applicative unit equation (the
    // combinator shape).  The closure itself uses every unit equation,
    // because ground instances of non-applicative equations are equally
    // replayable and often needed for congruence steps.
    let has_applicative = clauses
        .iter()
        .any(|clause| applicative_rule(clause).is_some());
    let rules: Vec<UnitRule> = clauses.iter().filter_map(unit_rule).collect();
    telemetry.rules = rules.len();
    if !has_applicative || rules.is_empty() {
        telemetry.stop_reason = StopReason::NoFragment;
        telemetry.elapsed_ms = started.elapsed().as_millis() as u64;
        return None;
    }
    telemetry.shape_matched = true;

    let mut by_id: HashMap<ClauseId, Clause> = HashMap::default();
    for clause in clauses.iter().chain(provenance) {
        by_id.entry(clause.id).or_insert_with(|| clause.clone());
    }

    // Goal unit-resolution: resolve negative predicate units against every
    // clause, and keep any clause that is already a unit disequality.
    let mut candidates: Vec<Clause> = Vec::new();
    for clause in clauses.iter().filter(|clause| is_unit_disequality(clause)) {
        candidates.push(clause.clone());
    }
    let negative_units: Vec<_> = clauses
        .iter()
        .filter(|clause| clause.literals.len() == 1 && !clause.literals[0].is_positive())
        .filter(|clause| matches!(clause.literals[0].atom, Atom::Pred(..)))
        .collect();
    for goal in negative_units {
        for clause in clauses {
            if Instant::now() >= deadline {
                return finish(None, started, StopReason::Deadline, telemetry);
            }
            for derived in resolve(goal, clause, id_gen) {
                if is_unit_disequality(&derived) {
                    by_id.insert(derived.id, derived.clone());
                    candidates.push(derived);
                }
            }
        }
    }
    telemetry.candidate_goals = candidates.len();
    if candidates.is_empty() {
        return finish(None, started, StopReason::NoGoals, telemetry);
    }

    for candidate in &candidates {
        if let Some(result) = ground_closure(
            candidate,
            &rules,
            &mut by_id,
            id_gen,
            symbols,
            deadline,
            &limits,
            telemetry,
            proof_bytes_limit,
        ) {
            telemetry.elapsed_ms = started.elapsed().as_millis() as u64;
            telemetry.stop_reason = StopReason::Refutation;
            return Some(result);
        }
        if telemetry.stop_reason == StopReason::Deadline
            || telemetry.stop_reason == StopReason::MaxSteps
        {
            return finish(None, started, telemetry.stop_reason, telemetry);
        }
    }

    finish(None, started, StopReason::Exhausted, telemetry)
}

fn finish(
    result: Option<SearchResult>,
    started: Instant,
    reason: StopReason,
    telemetry: &mut Telemetry,
) -> Option<SearchResult> {
    telemetry.elapsed_ms = started.elapsed().as_millis() as u64;
    telemetry.stop_reason = reason;
    result
}

fn proof_id(clause: &Clause) -> ProofNodeId {
    clause.proof_id.unwrap_or(ProofNodeId(clause.id.0))
}

fn applicative_rule(clause: &Clause) -> Option<UnitRule> {
    let rule = unit_rule(clause)?;
    let Term::App(app, lhs_args) = &rule.lhs else {
        return None;
    };
    if lhs_args.len() != 2
        || !matches!(&rule.rhs, Term::App(rhs_app, rhs_args) if rhs_app == app && rhs_args.len() == 2)
    {
        return None;
    }
    if !left_spine_has_constant(&rule.lhs) || rule.lhs.size() < 4 || rule.rhs.size() < 3 {
        return None;
    }
    let lhs_vars = rule.lhs.free_vars();
    if !rule.rhs.free_vars().is_subset(&lhs_vars) {
        return None;
    }
    Some(rule)
}

fn unit_rule(clause: &Clause) -> Option<UnitRule> {
    if !clause.avatar.is_empty() || clause.literals.len() != 1 {
        return None;
    }
    let literal = &clause.literals[0];
    if !literal.is_positive() {
        return None;
    }
    let Atom::Eq(lhs, rhs) = &literal.atom else {
        return None;
    };
    Some(UnitRule {
        clause: clause.clone(),
        lhs: lhs.clone(),
        rhs: rhs.clone(),
    })
}

fn left_spine_has_constant(term: &Term) -> bool {
    match term {
        Term::Var(_) => false,
        Term::App(_, args) if args.is_empty() => true,
        Term::App(_, args) => args.first().is_some_and(left_spine_has_constant),
    }
}

fn is_unit_disequality(clause: &Clause) -> bool {
    clause.literals.len() == 1
        && !clause.literals[0].is_positive()
        && matches!(clause.literals[0].atom, Atom::Eq(_, _))
}

fn unit_disequality(clause: &Clause) -> Option<(&Term, &Term)> {
    let literal = clause.literals.first()?;
    if clause.literals.len() != 1 || literal.is_positive() {
        return None;
    }
    let Atom::Eq(left, right) = &literal.atom else {
        return None;
    };
    Some((left, right))
}

fn shift_term(term: &Term, offset: u32) -> Term {
    match term {
        Term::Var(var) => Term::Var(var + offset),
        Term::App(symbol, args) => Term::App(
            *symbol,
            args.iter().map(|arg| shift_term(arg, offset)).collect(),
        ),
    }
}

fn max_var(term: &Term) -> Option<u32> {
    term.free_vars().into_iter().max()
}

// ---------------------------------------------------------------------------
// E-graph over ground terms.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum EdgeJust {
    Axiom {
        rule_idx: usize,
        pattern_is_left: bool,
        /// Traversing this edge rewrites by matching `pattern` and replacing
        /// with `template`.  It is replayable as a demodulation step only
        /// when every template variable is bound by the pattern; reverse
        /// traversals such as K-expansion (`x -> (k x) y`) are not, because
        /// verifiers recompute the matching substitution from the pattern.
        replayable: bool,
    },
    Congruence,
}

#[derive(Clone, Copy, Debug)]
struct PathEdge {
    from: usize,
    to: usize,
    just: EdgeJust,
}

struct EGraph {
    terms: Vec<Term>,
    index: HashMap<Term, usize>,
    parent: Vec<usize>,
    rank: Vec<u8>,
    adjacency: Vec<Vec<(usize, EdgeJust)>>,
    /// Congruence-generation depth: goal subterms and axiom-instance terms
    /// are 0; a generated variant has depth parent+1.  Generation only
    /// expands depth-0 terms, which keeps variant-of-variant explosion
    /// bounded while allowing size-increasing unfolding replacements.
    gen_depth: Vec<usize>,
}

impl EGraph {
    fn new() -> Self {
        Self {
            terms: Vec::new(),
            index: HashMap::default(),
            parent: Vec::new(),
            rank: Vec::new(),
            adjacency: Vec::new(),
            gen_depth: Vec::new(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        let mut root = x;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        while self.parent[x] != x {
            let next = self.parent[x];
            self.parent[x] = root;
            x = next;
        }
        root
    }

    fn add_term(&mut self, term: &Term, depth: usize) -> Option<usize> {
        if let Some(&id) = self.index.get(term) {
            return Some(id);
        }
        if let Term::App(_, args) = term {
            for arg in args {
                self.add_term(arg, depth)?;
            }
        }
        let id = self.terms.len();
        self.terms.push(term.clone());
        self.index.insert(term.clone(), id);
        self.parent.push(id);
        self.rank.push(0);
        self.adjacency.push(Vec::new());
        self.gen_depth.push(depth);
        Some(id)
    }

    /// Returns true when two previously separate classes were merged.
    fn union(&mut self, a: usize, b: usize) -> bool {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return false;
        }
        match self.rank[ra].cmp(&self.rank[rb]) {
            std::cmp::Ordering::Less => self.parent[ra] = rb,
            std::cmp::Ordering::Greater => self.parent[rb] = ra,
            std::cmp::Ordering::Equal => {
                self.parent[rb] = ra;
                self.rank[ra] = self.rank[ra].saturating_add(1);
            }
        }
        true
    }

    fn add_edge(&mut self, a: usize, b: usize, just_ab: EdgeJust, just_ba: EdgeJust) {
        self.adjacency[a].push((b, just_ab));
        self.adjacency[b].push((a, just_ba));
    }

    fn find_path(&self, from: usize, to: usize) -> Option<Vec<PathEdge>> {
        if from == to {
            return Some(Vec::new());
        }
        let mut prev: Vec<Option<(usize, EdgeJust)>> = vec![None; self.terms.len()];
        let mut queue = std::collections::VecDeque::new();
        prev[from] = Some((from, EdgeJust::Congruence));
        queue.push_back(from);
        while let Some(x) = queue.pop_front() {
            if x == to {
                break;
            }
            for &(y, just) in &self.adjacency[x] {
                if let EdgeJust::Axiom { replayable, .. } = just
                    && !replayable
                {
                    continue;
                }
                if prev[y].is_none() {
                    prev[y] = Some((x, just));
                    queue.push_back(y);
                }
            }
        }
        prev[to]?;
        let mut path = Vec::new();
        let mut cur = to;
        while cur != from {
            let (p, just) = prev[cur]?;
            path.push(PathEdge {
                from: p,
                to: cur,
                just,
            });
            cur = p;
        }
        path.reverse();
        Some(path)
    }
}

#[allow(clippy::too_many_arguments)]
fn ground_closure(
    candidate: &Clause,
    rules: &[UnitRule],
    by_id: &mut HashMap<ClauseId, Clause>,
    id_gen: &mut ClauseIdGen,
    symbols: &mrs_core::SymbolTable,
    deadline: Instant,
    limits: &Limits,
    telemetry: &mut Telemetry,
    proof_bytes_limit: Option<usize>,
) -> Option<SearchResult> {
    let (left, right) = unit_disequality(candidate)?;
    // Variables in the goal are rigid parameters: they are atoms of the
    // e-graph and are never bound by matching (patterns are shifted apart
    // before matching, and instances introducing other variables are
    // rejected).  This handles goals such as `J(X) f = f (J(X) f)` while
    // remaining sound: every step is an equational derivation under the
    // universal goal clause.
    let cand_vars: HashSet<u32> = left
        .free_vars()
        .union(&right.free_vars())
        .copied()
        .collect();
    let mut eg = EGraph::new();
    let left_id = eg.add_term(left, 0)?;
    let right_id = eg.add_term(right, 0)?;
    telemetry.terms = eg.terms.len();
    if left_id == right_id {
        return emit_refutation(
            candidate,
            &eg,
            left_id,
            right_id,
            rules,
            by_id,
            id_gen,
            symbols,
            deadline,
            telemetry,
            proof_bytes_limit,
        );
    }

    macro_rules! over_budget {
        () => {
            if Instant::now() >= deadline {
                telemetry.stop_reason = StopReason::Deadline;
                return None;
            }
            if telemetry.rewrites >= limits.max_steps {
                telemetry.stop_reason = StopReason::MaxSteps;
                return None;
            }
        };
    }

    loop {
        let mut changed = false;
        let snapshot: Vec<usize> = (0..eg.terms.len()).collect();
        for tid in snapshot {
            let term = eg.terms[tid].clone();
            for (rule_idx, rule) in rules.iter().enumerate() {
                // Forward instantiation only, as in trigger-based E-matching:
                // matching an RHS pattern such as `(X Y) Y` against every
                // application explodes the graph with spurious instances.
                // Edges are stored undirected, so paths may still traverse
                // an instance backwards during proof emission.
                let orientations = [(&rule.lhs, &rule.rhs, true)];
                for (pattern, template, pattern_is_left) in orientations {
                    over_budget!();
                    let offset = max_var(&term).map_or(0, |var| var + 1);
                    let shifted_pattern = shift_term(pattern, offset);
                    let shifted_template = shift_term(template, offset);
                    let Ok(substitution) = match_term(&shifted_pattern, &term) else {
                        continue;
                    };
                    let instance = substitution.apply_term(&shifted_template);
                    if instance.size() > limits.max_term_size
                        || !instance.free_vars().is_subset(&cand_vars)
                    {
                        continue;
                    }
                    let before = eg.terms.len();
                    let Some(inst_id) = eg.add_term(&instance, 0) else {
                        continue;
                    };
                    if std::env::var("MRS_COMBINATOR_TRACE").is_ok_and(|value| value != "0") {
                        eprintln!(
                            "% combinator instance rule={} term={} instance={}",
                            rule.clause.id.0,
                            term.display(symbols),
                            instance.display(symbols),
                        );
                    }
                    if eg.terms.len() > before {
                        telemetry.rewrites += 1;
                        telemetry.terms = eg.terms.len();
                        changed = true;
                    }
                    if eg.union(tid, inst_id) {
                        telemetry.rewrites += 1;
                        changed = true;
                        let forward_replayable =
                            rule.rhs.free_vars().is_subset(&rule.lhs.free_vars());
                        let backward_replayable =
                            rule.lhs.free_vars().is_subset(&rule.rhs.free_vars());
                        eg.add_edge(
                            tid,
                            inst_id,
                            EdgeJust::Axiom {
                                rule_idx,
                                pattern_is_left,
                                replayable: forward_replayable,
                            },
                            EdgeJust::Axiom {
                                rule_idx,
                                pattern_is_left: !pattern_is_left,
                                replayable: backward_replayable,
                            },
                        );
                        if eg.find(left_id) == eg.find(right_id) {
                            return emit_refutation(
                                candidate,
                                &eg,
                                left_id,
                                right_id,
                                rules,
                                by_id,
                                id_gen,
                                symbols,
                                deadline,
                                telemetry,
                                proof_bytes_limit,
                            );
                        }
                    }
                }
            }
        }

        // Congruence pass: applications whose arguments are class-equal.
        let mut signatures: HashMap<(SymbolId, Vec<usize>), usize> = HashMap::default();
        let mut merges: Vec<(usize, usize)> = Vec::new();
        for tid in 0..eg.terms.len() {
            let term = eg.terms[tid].clone();
            let Term::App(symbol, args) = &term else {
                continue;
            };
            let mut key_args = Vec::with_capacity(args.len());
            let mut complete = true;
            for arg in args {
                let Some(&arg_id) = eg.index.get(arg) else {
                    complete = false;
                    break;
                };
                key_args.push(eg.find(arg_id));
            }
            if !complete {
                continue;
            }
            let key = (*symbol, key_args);
            match signatures.get(&key) {
                Some(&other) => {
                    if eg.find(other) != eg.find(tid) {
                        merges.push((other, tid));
                    }
                }
                None => {
                    signatures.insert(key, tid);
                }
            }
        }
        for (a, b) in merges {
            over_budget!();
            if eg.union(a, b) {
                telemetry.rewrites += 1;
                changed = true;
                eg.add_edge(a, b, EdgeJust::Congruence, EdgeJust::Congruence);
                if eg.find(left_id) == eg.find(right_id) {
                    return emit_refutation(
                        candidate,
                        &eg,
                        left_id,
                        right_id,
                        rules,
                        by_id,
                        id_gen,
                        symbols,
                        deadline,
                        telemetry,
                        proof_bytes_limit,
                    );
                }
            }
        }

        // Congruence term generation: if `a ~ a'` and `f(a, ...)` is in the
        // graph, also add `f(a', ...)`.  Without these variants the next
        // axiom instance often has nothing to match against (e.g. `(WC) A`
        // is reached from `(WA) A` through `(W (WC)) A`).
        {
            let mut classes: HashMap<usize, Vec<usize>> = HashMap::default();
            for tid in 0..eg.terms.len() {
                let root = eg.find(tid);
                classes.entry(root).or_default().push(tid);
            }
            let snapshot: Vec<Term> = eg.terms.clone();
            let depths: Vec<usize> = eg.gen_depth.clone();
            for (term, &depth) in snapshot.iter().zip(depths.iter()) {
                // Only depth-0 terms (goal subterms and axiom instances)
                // expand; variants of variants were the explosion source,
                // while size-increasing replacements from depth-0 terms
                // (definition unfolding) remain available.
                if depth > 0 {
                    continue;
                }
                let Term::App(_, args) = term else {
                    continue;
                };
                for (idx, arg) in args.iter().enumerate() {
                    let Some(&arg_id) = eg.index.get(arg) else {
                        continue;
                    };
                    let root = eg.find(arg_id);
                    let Some(mates) = classes.get(&root) else {
                        continue;
                    };
                    for &mate in mates {
                        if mate == arg_id {
                            continue;
                        }
                        over_budget!();
                        let variant = term.replace_at(&[idx], &eg.terms[mate]);
                        if variant.size() > limits.max_term_size || eg.index.contains_key(&variant)
                        {
                            continue;
                        }
                        if eg.add_term(&variant, depth + 1).is_some() {
                            telemetry.rewrites += 1;
                            telemetry.terms = eg.terms.len();
                            changed = true;
                        }
                    }
                }
            }
        }

        if std::env::var("MRS_COMBINATOR_TRACE").is_ok_and(|value| value != "0") {
            let classes: HashSet<usize> = (0..eg.terms.len()).map(|i| eg.find(i)).collect();
            eprintln!(
                "% combinator saturation terms={} classes={} ops={} changed={}",
                eg.terms.len(),
                classes.len(),
                telemetry.rewrites,
                changed,
            );
        }
        if !changed {
            break;
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Proof emission: replay the connecting path as demodulation steps on the
// goal disequality clause.
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn emit_refutation(
    candidate: &Clause,
    eg: &EGraph,
    left_id: usize,
    right_id: usize,
    rules: &[UnitRule],
    by_id: &mut HashMap<ClauseId, Clause>,
    id_gen: &mut ClauseIdGen,
    symbols: &mrs_core::SymbolTable,
    deadline: Instant,
    telemetry: &mut Telemetry,
    proof_bytes_limit: Option<usize>,
) -> Option<SearchResult> {
    let path = eg.find_path(left_id, right_id)?;
    let mut current = candidate.clone();
    current = rewrite_along(
        current,
        0,
        &[],
        &path,
        eg,
        rules,
        by_id,
        id_gen,
        symbols,
        deadline,
        telemetry,
    )?;

    if std::env::var("MRS_COMBINATOR_TRACE").is_ok_and(|value| value != "0") {
        eprintln!("% combinator emission rewrite done");
    }
    // The left side now equals the right side syntactically.
    for empty in equality_resolve(&current, id_gen) {
        if !empty.is_empty() {
            continue;
        }
        by_id.insert(empty.id, empty.clone());
        let proof = collect_proof_dag(&empty, by_id)?;
        if std::env::var("MRS_COMBINATOR_TRACE").is_ok_and(|value| value != "0") {
            eprintln!("% combinator emission dag collected nodes={}", proof.len());
        }
        let tstp = format_tstp_with_limit(&proof, symbols, proof_bytes_limit);
        if std::env::var("MRS_COMBINATOR_TRACE").is_ok_and(|value| value != "0") {
            eprintln!("% combinator emission formatted bytes={}", tstp.len());
        }
        if tstp.is_empty() {
            continue;
        }
        return Some(SearchResult::Refutation(empty.id, tstp));
    }
    None
}

fn clause_side_terms(current: &Clause, side: usize) -> Option<(Term, Term)> {
    let (left, right) = unit_disequality(current)?;
    if side == 0 {
        Some((left.clone(), right.clone()))
    } else {
        Some((right.clone(), left.clone()))
    }
}

#[allow(clippy::too_many_arguments)]
fn rewrite_along(
    mut current: Clause,
    side: usize,
    pos: &[usize],
    path: &[PathEdge],
    eg: &EGraph,
    rules: &[UnitRule],
    by_id: &mut HashMap<ClauseId, Clause>,
    id_gen: &mut ClauseIdGen,
    symbols: &mrs_core::SymbolTable,
    deadline: Instant,
    telemetry: &mut Telemetry,
) -> Option<Clause> {
    // Emission must terminate even when BFS arg-paths route outside the
    // current subterm: bound the position depth and check the deadline.
    // The per-edge subterm guards below make any remaining recursion
    // strictly descend into smaller subterms.
    if pos.len() > 64 || Instant::now() >= deadline {
        return None;
    }
    for edge in path {
        match edge.just {
            EdgeJust::Axiom {
                rule_idx,
                pattern_is_left,
                ..
            } => {
                let rule = &rules[rule_idx];
                let (pattern, _template) = if pattern_is_left {
                    (&rule.lhs, &rule.rhs)
                } else {
                    (&rule.rhs, &rule.lhs)
                };
                let (side_term, other_term) = clause_side_terms(&current, side)?;
                let subterm = side_term.subterm_at(pos)?.clone();
                if subterm != eg.terms[edge.from] {
                    return None;
                }
                let offset = max_var(&subterm).map_or(0, |var| var + 1);
                let substitution = match_term(&shift_term(pattern, offset), &subterm).ok()?;
                // The replacement is the e-graph term at the edge head; it
                // agrees with applying the matching substitution (checked by
                // construction of the edge), and using it directly avoids
                // variable-capture in the substitution application.
                let replacement = eg.terms[edge.to].clone();
                let new_side = side_term.replace_at(pos, &replacement);
                let (new_left, new_right) = if side == 0 {
                    (new_side, other_term)
                } else {
                    (other_term, new_side)
                };
                let mut term_path = vec![side];
                term_path.extend_from_slice(pos);
                let mut derived = Clause::new_avatar(
                    id_gen.next(),
                    vec![Literal::neg(Atom::Eq(new_left, new_right))],
                    ClauseSource::Inference {
                        rule: "demodulation",
                        parents: vec![current.id, rule.clause.id].into(),
                    },
                    Vec::new(),
                );
                derived.witness = Some(ProofWitness::Demodulation {
                    target: proof_id(&current),
                    rule_parents: vec![proof_id(&rule.clause)],
                    steps: vec![DemodStepWitness {
                        rule_parent: proof_id(&rule.clause),
                        lit_idx: 0,
                        term_path,
                        substitution: Some(substitution),
                    }],
                });
                telemetry.rewrites += 1;
                if std::env::var("MRS_COMBINATOR_TRACE").is_ok_and(|value| value != "0") {
                    eprintln!(
                        "% combinator demod step equation={}",
                        derived.literals[0].atom.display(symbols),
                    );
                }
                by_id.insert(derived.id, derived.clone());
                current = derived;
            }
            EdgeJust::Congruence => {
                let from_term = eg.terms[edge.from].clone();
                let (side_term, _) = clause_side_terms(&current, side)?;
                if side_term.subterm_at(pos) != Some(&from_term) {
                    return None;
                }
                let to_term = eg.terms[edge.to].clone();
                let (Term::App(_, from_args), Term::App(_, to_args)) = (&from_term, &to_term)
                else {
                    return None;
                };
                for (idx, (from_arg, to_arg)) in from_args.iter().zip(to_args.iter()).enumerate() {
                    if from_arg == to_arg {
                        continue;
                    }
                    let from_id = *eg.index.get(from_arg)?;
                    let to_id = *eg.index.get(to_arg)?;
                    let subpath = eg.find_path(from_id, to_id)?;
                    let mut sub_pos = pos.to_vec();
                    sub_pos.push(idx);
                    current = rewrite_along(
                        current, side, &sub_pos, &subpath, eg, rules, by_id, id_gen, symbols,
                        deadline, telemetry,
                    )?;
                }
            }
        }
    }
    Some(current)
}

fn collect_proof_dag(root: &Clause, by_id: &HashMap<ClauseId, Clause>) -> Option<Vec<Clause>> {
    let mut stack = vec![root.id];
    let mut seen = HashSet::default();
    let mut proof = Vec::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let clause = by_id.get(&id)?;
        proof.push(clause.clone());
        if let ClauseSource::Inference { parents, .. } = &clause.source {
            stack.extend(parents.iter().copied());
        }
    }
    proof.sort_by_key(|clause| clause.id.0);
    Some(proof)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrs_core::SymbolTable;

    struct Fixture {
        symbols: SymbolTable,
        apply: SymbolId,
        b: SymbolId,
        w: SymbolId,
        fixed_pt: SymbolId,
        fixed_point: SymbolId,
    }

    fn input_clause(
        id_gen: &mut ClauseIdGen,
        literals: Vec<Literal>,
        name: &str,
        role: &str,
    ) -> Clause {
        Clause::new(
            id_gen.next(),
            literals,
            ClauseSource::Input {
                name: name.into(),
                role: role.into(),
            },
        )
    }

    fn app2(apply: SymbolId, x: Term, y: Term) -> Term {
        Term::app(apply, vec![x, y])
    }

    fn fixture() -> Fixture {
        let mut symbols = SymbolTable::new();
        let apply = symbols.intern("apply");
        let b = symbols.intern("b");
        let w = symbols.intern("w");
        let fixed_pt = symbols.intern("fixed_pt");
        let fixed_point = symbols.intern("fixed_point");
        Fixture {
            symbols,
            apply,
            b,
            w,
            fixed_pt,
            fixed_point,
        }
    }

    fn combinator_clauses(fx: &Fixture, id_gen: &mut ClauseIdGen, goal: Term) -> Vec<Clause> {
        let (apply, b, w, fixed_pt, fixed_point) =
            (fx.apply, fx.b, fx.w, fx.fixed_pt, fx.fixed_point);
        let b_rule = input_clause(
            id_gen,
            vec![Literal::pos(Atom::Eq(
                app2(
                    apply,
                    app2(
                        apply,
                        app2(apply, Term::constant(b), Term::var(0)),
                        Term::var(1),
                    ),
                    Term::var(2),
                ),
                app2(apply, Term::var(0), app2(apply, Term::var(1), Term::var(2))),
            ))],
            "b_definition",
            "axiom",
        );
        let w_rule = input_clause(
            id_gen,
            vec![Literal::pos(Atom::Eq(
                app2(
                    apply,
                    app2(apply, Term::constant(w), Term::var(0)),
                    Term::var(1),
                ),
                app2(apply, app2(apply, Term::var(0), Term::var(1)), Term::var(1)),
            ))],
            "w_definition",
            "axiom",
        );
        let strong = input_clause(
            id_gen,
            vec![
                Literal::neg(Atom::Eq(
                    app2(apply, Term::var(0), Term::constant(fixed_pt)),
                    app2(
                        apply,
                        Term::constant(fixed_pt),
                        app2(apply, Term::var(0), Term::constant(fixed_pt)),
                    ),
                )),
                Literal::pos(Atom::Pred(fixed_point, vec![Term::var(0)])),
            ],
            "strong_fixed_point",
            "axiom",
        );
        let neg_goal = input_clause(
            id_gen,
            vec![Literal::neg(Atom::Pred(fixed_point, vec![goal]))],
            "prove_strong_fixed_point",
            "negated_conjecture",
        );
        vec![b_rule, w_rule, strong, neg_goal]
    }

    fn j_term(fx: &Fixture) -> Term {
        let (apply, b, w) = (fx.apply, fx.b, fx.w);
        app2(
            apply,
            app2(
                apply,
                Term::constant(b),
                app2(apply, Term::constant(w), Term::constant(w)),
            ),
            app2(
                apply,
                app2(apply, Term::constant(b), Term::constant(w)),
                app2(
                    apply,
                    app2(apply, Term::constant(b), Term::constant(b)),
                    Term::constant(b),
                ),
            ),
        )
    }

    #[test]
    fn recognizes_applicative_duplicating_rule() {
        let fx = fixture();
        let mut id_gen = ClauseIdGen::new();
        let clauses = combinator_clauses(&fx, &mut id_gen, j_term(&fx));
        let w_clause = &clauses[1];
        assert!(applicative_rule(w_clause).is_some());
    }

    #[test]
    fn ground_closure_refutes_col003_2_shape() {
        let fx = fixture();
        let mut id_gen = ClauseIdGen::new();
        let clauses = combinator_clauses(&fx, &mut id_gen, j_term(&fx));
        let mut telemetry = Telemetry::default();
        let limits = Limits {
            max_steps: 20_000,
            max_term_size: 128,
        };
        let result = try_refutation(
            &clauses,
            &[],
            &mut id_gen,
            &fx.symbols,
            Duration::from_secs(10),
            limits,
            &mut telemetry,
        );
        let Some(SearchResult::Refutation(_, tstp)) = result else {
            panic!("expected refutation, got stop={:?}", telemetry.stop_reason);
        };
        assert!(tstp.contains("$false"), "proof must end in $false:\n{tstp}");
        assert_eq!(telemetry.stop_reason, StopReason::Refutation);
    }

    #[test]
    fn ground_closure_refutes_definition_formulation() {
        // COL003-12 shape: `strong_fixed_point = J` definition equation plus
        // a direct disequality goal over the definition constant.  Closure
        // must unfold the constant by congruence generation.
        let mut fx = fixture();
        let strong_fp = fx.symbols.intern("strong_fixed_point");
        let mut id_gen = ClauseIdGen::new();
        let mut clauses = combinator_clauses(&fx, &mut id_gen, j_term(&fx));
        clauses.retain(|clause| {
            !matches!(&clause.source, ClauseSource::Input { name, .. } if name == "strong_fixed_point" || name == "prove_strong_fixed_point")
        });
        let (apply, fixed_pt) = (fx.apply, fx.fixed_pt);
        clauses.push(input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::Eq(
                Term::constant(strong_fp),
                j_term(&fx),
            ))],
            "strong_fixed_point_definition",
            "axiom",
        ));
        clauses.push(input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::Eq(
                app2(apply, Term::constant(strong_fp), Term::constant(fixed_pt)),
                app2(
                    apply,
                    Term::constant(fixed_pt),
                    app2(apply, Term::constant(strong_fp), Term::constant(fixed_pt)),
                ),
            ))],
            "prove_strong_fixed_point",
            "negated_conjecture",
        ));
        let mut telemetry = Telemetry::default();
        let result = try_refutation(
            &clauses,
            &[],
            &mut id_gen,
            &fx.symbols,
            Duration::from_secs(10),
            Limits {
                max_steps: 20_000,
                max_term_size: 128,
            },
            &mut telemetry,
        );
        assert!(
            matches!(result, Some(SearchResult::Refutation(..))),
            "expected refutation, got stop={:?}",
            telemetry.stop_reason
        );
    }

    #[test]
    fn ground_closure_does_not_refute_unrelated_goal() {
        let mut fx = fixture();
        let mut id_gen = ClauseIdGen::new();
        let unrelated = Term::constant(fx.symbols.intern("unrelated"));
        let clauses = combinator_clauses(&fx, &mut id_gen, unrelated);
        let mut telemetry = Telemetry::default();
        let limits = Limits {
            max_steps: 2_000,
            max_term_size: 128,
        };
        let result = try_refutation(
            &clauses,
            &[],
            &mut id_gen,
            &fx.symbols,
            Duration::from_secs(5),
            limits,
            &mut telemetry,
        );
        assert!(result.is_none(), "unrelated goal must not refute");
    }
}
