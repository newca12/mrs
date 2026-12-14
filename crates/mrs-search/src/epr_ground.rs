//! Sound refutation of EPR problems by grounding, for the EPU division.
//!
//! An EPR clause set is one whose every term is a variable or a constant
//! ([`crate::instgen::is_epr`]). Its Herbrand universe is therefore the finite
//! set of constants that occur in it, and a refutation over it is propositional
//! in substance: every clause in the derivation is a ground instance, so
//! propositional resolution between two ground clauses *is* a legal first-order
//! resolution step. That is what makes grounding the right tool here and what
//! makes the resulting proof lift without an abstraction step.
//!
//! The pre-existing [`crate::instgen`] loop instead abstracts every variable
//! onto one placeholder `⊥` and searches that relaxation. Its proofs lift only
//! because the abstraction is a relaxation, and as a *search space* it is
//! degenerate: generating an MGU of two model-satisfied complementary literals
//! yields a clause whose abstraction is the atom it came from, so a round
//! produces nothing new. On a survey of the CASC-30 EPU division that is what
//! happens on 51 of the 100 problems — the loop burns its round budget emitting a
//! few hundred instances and gives up.
//!
//! This module works on ground instances throughout:
//!
//! 1. **Bootstrap** — instantiate every clause under the all-`⊥` substitution.
//!    One genuine ground instance per clause, so the set stays a relaxation of
//!    the input and a refutation over it refutes the input, while the SAT solver
//!    gets a model to work from.
//! 2. **Model-driven grounding** — read a model of the current instance set and
//!    build, for every input clause, the ground instance that model most
//!    falsifies. An instance the model falsifies entirely cannot be satisfied by
//!    the model that produced it, so adding it forces the model to change: the
//!    loop cannot stall the way the MGU loop does.
//! 3. **Decide** — CaDiCaL decides the ground instance set. On `UNSAT` a bounded
//!    CaDiCaL's LRAT trace is reconstructed into binary resolution when it is
//!    compact enough; otherwise a bounded propositional BFS over ground atoms
//!    is lifted clause by clause into a first-order resolution proof.
//!
//! Equality needs no special case in *instance generation*. `⊥ = c` is as
//! much a ground instance as `p(⊥)` is, and ground instances carry real
//! `d = c` atoms, so the `epr_equality` profile — which [`crate::instgen`]
//! refuses outright with `unsupported_epr_profile` — on 43 of the 100 CASC-30
//! EPU problems at an 8 s budget, and 40 at 3 s, because the recorded route
//! depends on how far the pre-pass gets before its own budget runs out. Quote
//! the census with the budget it was taken at; the point of it is that the
//! profile is a large share of the division, not that it is exactly `n`. What the SAT abstraction
//! does *not* do is equality reasoning: ground equality atoms are
//! propositionally atomic and uninterpreted there (ordered canonically, with
//! reflexive equalities simplified away, but with no transitivity or
//! congruence axioms). A refutation that needs the equality theory must come
//! from the given-clause fallback, which runs superposition over the ground
//! instances and reasons about equality properly.
//!
//! Every instance emitted here is fully ground. Rungs narrower than the
//! clause complete the substitution with `⊥` (see [`complete_with_bot`]):
//! a partial instance would be dropped by the ground-set abstraction, so
//! emitting one counts search that did not happen.
//!
//! Soundness rests on two facts, both true of every instance set built here:
//! every clause in it is an instance of an input clause, and the SAT problem is
//! stated over ground atoms only. So any refutation of the abstraction refutes
//! the input, and it lifts.
//!
//! # What this route cannot do
//!
//! Turning the SAT solver's `Unsat` into a derivation is the hard half, and it is
//! bounded. `lrat_refute` first tries CaDiCaL's bounded RUP trace; if it is
//! missing, unsupported or too large, `prop_bfs_refute` tries unit-free
//! resolution over the whole image, capped at [`PROP_BFS_CLAUSE_CAP`] clauses
//! plus a share of the clock, before the ground given-clause loop takes over.
//! A whole-set grounding can therefore be decided by CaDiCaL in milliseconds and
//! still produce no proof.
//!
//! On CASC-30 EPU `MSC024-1`, the bounded LRAT route reconstructs a compact
//! 26,189-node refutation from the 385,830-clause ground image. The dependency
//! cone and trace event caps keep reconstruction bounded; unsupported or larger
//! traces fail closed and continue through the BFS and given-clause fallbacks.
//! UI-5 in `docs/policies/unresolved-issues.md` records the measurement and
//! division-level limitations.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use smallvec::SmallVec;

use mrs_cadical::{ProofEvent, ProofTrace, SolveResult, Solver, TraceConfig};
use mrs_core::clause::{Clause, ClauseId, ClauseIdGen, ClauseSource, Literal};
use mrs_core::formula::Atom;
use mrs_core::model::{EqualitySemantics, ModelCertificate, PredicateTable};
use mrs_core::subst::Substitution;
use mrs_core::symbol::{SymbolId, SymbolTable};
use mrs_core::term::{Term, VarId};
use mrs_proof::tstp::format_tstp_with_limit;

use crate::{HashMap, HashSet, SearchResult};

/// A ground atom: a predicate application over constants, or an equality
/// between two constants. Both are propositionally atomic, which is what makes a
/// propositional refutation over them a first-order one.
///
/// Equality pairs are stored in sorted order, so `a = b` and `b = a` abstract
/// to the same variable instead of two independent propositions.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum GAtom {
    Pred(SymbolId, SmallVec<[SymbolId; 4]>),
    Eq(SymbolId, SymbolId),
}

impl GAtom {
    /// Ground equality with a canonical argument order, so `a = b` and
    /// `b = a` intern to the same SAT variable.
    fn eq(a: SymbolId, b: SymbolId) -> Self {
        GAtom::Eq(a.min(b), a.max(b))
    }

    /// The ground atom a literal denotes, or `None` if the literal is not a
    /// usable ground atom: it has a variable in it, or it is a reflexive
    /// equality (`c = c`), which is decided by simplification instead (see
    /// [`GroundAbstraction::abstract_clause`]).
    fn of_literal(lit: &Literal) -> Option<Self> {
        match &lit.atom {
            Atom::Pred(sym, args) => {
                let mut out = SmallVec::new();
                for arg in args {
                    match arg {
                        Term::App(sym, args) if args.is_empty() => out.push(*sym),
                        _ => return None,
                    }
                }
                Some(GAtom::Pred(*sym, out))
            }
            Atom::Eq(l, r) => {
                let const_side = |t: &Term| match t {
                    Term::App(sym, args) if args.is_empty() => Some(*sym),
                    _ => None,
                };
                match (const_side(l), const_side(r)) {
                    (Some(a), Some(b)) if a != b => Some(GAtom::eq(a, b)),
                    _ => None,
                }
            }
        }
    }

    /// A literal that holds in every model: a positive reflexive equality
    /// (`c = c`, or `t = t` generally by reflexivity). Its clause is a
    /// tautology and carries no constraint.
    fn is_valid(lit: &Literal) -> bool {
        lit.positive && matches!(&lit.atom, Atom::Eq(l, r) if l == r)
    }

    /// A literal that holds in no model: a negative reflexive equality
    /// (`c != c`). It constrains nothing and is dropped from its clause
    /// during abstraction; a clause of nothing but such literals is the
    /// empty clause.
    fn is_false(lit: &Literal) -> bool {
        !lit.positive && matches!(&lit.atom, Atom::Eq(l, r) if l == r)
    }

    /// The first-order literal this atom came from.
    fn to_literal(&self, positive: bool) -> Literal {
        let atom = match self {
            GAtom::Pred(sym, args) => {
                Atom::Pred(*sym, args.iter().map(|a| Term::constant(*a)).collect())
            }
            GAtom::Eq(l, r) => Atom::eq(Term::constant(*l), Term::constant(*r)),
        };
        Literal { positive, atom }
    }
}

type Pl = i32;
type Pc = Vec<Pl>;

/// Bijection between ground atoms and DIMACS variables.
#[derive(Clone, Default)]
struct GroundAbstraction {
    atom_to_var: HashMap<GAtom, i32>,
    var_to_atom: Vec<GAtom>,
}

impl GroundAbstraction {
    fn intern(&mut self, atom: &GAtom) -> i32 {
        if let Some(&v) = self.atom_to_var.get(atom) {
            return v;
        }
        let v = (self.var_to_atom.len() + 1) as i32;
        self.var_to_atom.push(atom.clone());
        self.atom_to_var.insert(atom.clone(), v);
        v
    }

    /// Abstracts a ground instance for the SAT solver.
    ///
    /// Reflexive equalities are simplified first: a literal true in every
    /// model (`c = c`) makes the whole clause vacuous, a literal false in
    /// every model (`c != c`) is dropped. Anything with a variable in it
    /// still keeps the clause out entirely — reasoning over a
    /// partially-grounded abstraction would not lift.
    ///
    /// An empty image is a genuine contradiction (every literal simplified
    /// to `c != c`), not a tautology: the caller records it and the next
    /// solve reports `Unsat`.
    fn abstract_clause(&mut self, clause: &Clause) -> Abstracted {
        let mut pc = Vec::with_capacity(clause.literals.len());
        for lit in &clause.literals {
            if GAtom::is_valid(lit) {
                return Abstracted::Skip;
            }
            if GAtom::is_false(lit) {
                continue;
            }
            let Some(atom) = GAtom::of_literal(lit) else {
                return Abstracted::Skip;
            };
            let v = self.intern(&atom);
            pc.push(if lit.positive { v } else { -v });
        }
        pc.sort_unstable();
        pc.dedup();
        Abstracted::Clause(pc)
    }
}

/// What abstraction decided for one instance.
enum Abstracted {
    /// Carries no constraint (tautology) or is not ground: keep it out of
    /// the SAT solver.
    Skip,
    /// Propositional image. Empty means contradiction — every literal
    /// simplified to `c != c` — and the solver will report `Unsat`.
    Clause(Pc),
}

/// One ground instance together with its propositional image. The instance's
/// own [`ClauseSource`] already names the input clause it came from, so no
/// separate parent field is needed.
struct GroundClause {
    clause: Clause,
    pc: Pc,
}

/// The ground instance set, its SAT abstraction, and the cap both obey.
struct GroundSet {
    abs: GroundAbstraction,
    solver: Solver,
    clauses: Vec<GroundClause>,
    seen: HashSet<Pc>,
    cap: usize,
    /// The clause set the pre-pass was handed. Instantiation steps name these as
    /// their parents, so proof lifting needs them in the clause store alongside
    /// the instances — the original provenance is not enough, because
    /// preprocessing may have replaced it.
    inputs: Vec<Clause>,
    /// The caller's original provenance, which proof lifting prints as inputs.
    provenance: Vec<Clause>,
    /// Symbol table for diagnostics; the search itself is name-free.
    symbols: SymbolTable,
    /// Proof trace captured when CaDiCaL settles the instance set unsatisfiable.
    trace: Option<ProofTrace>,
}

impl GroundSet {
    fn new(cap: usize, inputs: &[Clause], provenance: &[Clause], symbols: &SymbolTable) -> Self {
        let mut solver = Solver::new();
        let _ = solver.connect_trace(TraceConfig {
            antecedents: true,
            finalize_clauses: true,
            max_events: 1_000_000,
        });
        Self {
            abs: GroundAbstraction::default(),
            solver,
            clauses: Vec::new(),
            seen: HashSet::default(),
            cap,
            inputs: inputs.to_vec(),
            provenance: provenance.to_vec(),
            symbols: symbols.clone(),
            trace: None,
        }
    }

    /// Adds a ground instance. Returns whether it was new and fits.
    ///
    /// An empty propositional image (a clause of nothing but `c != c`) is an
    /// immediate contradiction: it is recorded as the empty clause and the
    /// next solve reports `Unsat`.
    fn add(&mut self, clause: Clause) -> bool {
        if self.clauses.len() >= self.cap {
            return false;
        }
        let Abstracted::Clause(pc) = self.abs.abstract_clause(&clause) else {
            return false;
        };
        if !self.seen.insert(pc.clone()) {
            return false;
        }
        self.solver.add_clause(&pc);
        self.clauses.push(GroundClause { clause, pc });
        true
    }

    fn has_room(&self) -> bool {
        self.clauses.len() < self.cap
    }
}

/// Turn the current SAT assignment into a finite model only when it satisfies
/// every original EPR clause over the entire finite domain. The grounder may
/// have asserted only a small, model-guided subset of instances, so SAT alone
/// is never enough to claim satisfiability.
fn verified_finite_model(
    ground: &GroundSet,
    originals: &[Clause],
    bot: SymbolId,
    deadline: Instant,
) -> Option<(ModelCertificate, u64)> {
    const MAX_VALIDATION_WORK: u64 = 100_000_000;

    let mut named_constants = crate::instgen::collect_constants(originals);
    let mut domain_constants = named_constants.clone();
    domain_constants.extend(crate::instgen::collect_constants(&ground.inputs));
    if domain_constants.is_empty() {
        domain_constants.push(bot);
    }
    domain_constants
        .sort_unstable_by(|a, b| ground.symbols.resolve(*a).cmp(ground.symbols.resolve(*b)));
    domain_constants.dedup();
    named_constants
        .sort_unstable_by(|a, b| ground.symbols.resolve(*a).cmp(ground.symbols.resolve(*b)));

    if domain_constants.is_empty() {
        return None;
    }

    // Equality atoms are SAT variables during search. The candidate-model SAT
    // copy below adds a bounded equality theory before any model is interpreted.
    let has_equality = ground.clauses.iter().any(|item| {
        item.clause
            .literals
            .iter()
            .any(|lit| matches!(lit.atom, Atom::Eq(..)))
    });
    if has_equality {
        // Refuse instead of interpreting propositional equality variables as
        // identity. The ordinary superposition portfolio remains available.
        return None;
    }
    let domain_size = domain_constants.len();
    let positions: HashMap<SymbolId, usize> = domain_constants
        .iter()
        .enumerate()
        .map(|(index, &constant)| (constant, index))
        .collect();
    let certificate_positions = &positions;
    let solver = &ground.solver;
    let mut predicates = BTreeMap::<String, usize>::new();
    for clause in originals.iter().chain(&ground.inputs) {
        for literal in &clause.literals {
            if let Atom::Pred(predicate, args) = &literal.atom {
                let name = ground.symbols.resolve(*predicate).to_string();
                if predicates
                    .insert(name, args.len())
                    .is_some_and(|arity| arity != args.len())
                {
                    return None;
                }
            }
        }
    }
    for atom in &ground.abs.var_to_atom {
        if let GAtom::Pred(predicate, args) = atom {
            let name = ground.symbols.resolve(*predicate).to_string();
            if predicates
                .insert(name, args.len())
                .is_some_and(|arity| arity != args.len())
            {
                return None;
            }
        }
    }

    let mut table_entries = 0usize;
    let mut tables = BTreeMap::new();
    for (name, arity) in predicates {
        let length = if arity == 0 {
            1
        } else {
            domain_size.checked_pow(u32::try_from(arity).ok()?)?
        };
        table_entries = table_entries.checked_add(length)?;
        if table_entries > mrs_core::model::MAX_MODEL_TABLE_ENTRIES {
            return None;
        }
        tables.insert(
            name,
            PredicateTable {
                arity,
                table: vec![false; length],
            },
        );
    }

    // Unmentioned ground atoms default to false. Copy the SAT assignment into
    // the finite interpretation; the full original-clause check below is the
    // acceptance gate, independent of the grounding relaxation.
    for (atom, &variable) in &ground.abs.atom_to_var {
        let GAtom::Pred(predicate, args) = atom else {
            // Equality atoms in the search abstraction are deliberately not
            // trusted as an interpretation of identity equality. The full
            // clause re-check below evaluates equality semantically.
            continue;
        };
        let value = solver.value(variable)?;
        let name = ground.symbols.resolve(*predicate);
        let table = tables.get_mut(name)?;
        let tuple: Vec<usize> = args
            .iter()
            .map(|arg| {
                positions
                    .get(arg)
                    .copied()
                    .or_else(|| (arg == &bot).then_some(0))
            })
            .collect::<Option<_>>()?;
        let index = table_index(domain_size, &tuple)?;
        *table.table.get_mut(index)? = value;
    }

    let mut validation_work = 0u64;
    let mut assignments_checked = 0u64;
    for clause in originals {
        let vars = clause_vars_ordered(clause);
        let assignments = (0..vars.len()).try_fold(1u64, |count, _| {
            count.checked_mul(u64::try_from(domain_size).ok()?)
        })?;
        validation_work = validation_work
            .checked_add(assignments.saturating_mul(clause.literals.len().max(1) as u64))?;
        if validation_work > MAX_VALIDATION_WORK {
            return None;
        }
        let mut assignment = HashMap::default();
        let mut checked = 0u64;
        let clause_satisfied = verify_clause_over_domain(
            clause,
            &vars,
            0,
            &domain_constants,
            &positions,
            &tables,
            &ground.symbols,
            domain_size,
            &mut assignment,
            &mut checked,
            deadline,
        )?;
        if !clause_satisfied {
            return None;
        }
        assignments_checked = assignments_checked.checked_add(checked)?;
        if Instant::now() >= deadline {
            return None;
        }
    }

    let mut certificate = ModelCertificate {
        domain_size,
        constants: named_constants
            .iter()
            .map(|constant| {
                (
                    ground.symbols.resolve(*constant).to_string(),
                    certificate_positions[constant],
                )
            })
            .collect(),
        functions: BTreeMap::new(),
        predicates: tables,
        equality: EqualitySemantics::StrictIdentity,
        digest: String::new(),
    };
    certificate.digest = certificate.compute_digest();
    if std::env::var("TRACE_EPR_MODEL").is_ok() {
        eprintln!(
            "[EPR model] domain={} predicates={} validation_work={validation_work} rss_mb={}",
            certificate.domain_size,
            certificate.predicates.len(),
            crate::resource::current_memory_mb().unwrap_or(0),
        );
    }
    Some((certificate, assignments_checked))
}

#[allow(clippy::too_many_arguments)]
fn verify_clause_over_domain(
    clause: &Clause,
    vars: &[VarId],
    depth: usize,
    domain: &[SymbolId],
    positions: &HashMap<SymbolId, usize>,
    tables: &BTreeMap<String, PredicateTable>,
    symbols: &SymbolTable,
    model_domain_size: usize,
    assignment: &mut HashMap<VarId, SymbolId>,
    checked: &mut u64,
    deadline: Instant,
) -> Option<bool> {
    if depth < vars.len() {
        for &constant in domain {
            assignment.insert(vars[depth], constant);
            if !verify_clause_over_domain(
                clause,
                vars,
                depth + 1,
                domain,
                positions,
                tables,
                symbols,
                model_domain_size,
                assignment,
                checked,
                deadline,
            )? {
                return Some(false);
            }
        }
        assignment.remove(&vars[depth]);
        return Some(true);
    }

    *checked += 1;
    if checked.is_multiple_of(1024) && Instant::now() >= deadline {
        return None;
    }
    for literal in &clause.literals {
        let truth = match &literal.atom {
            Atom::Pred(predicate, args) => {
                let mut tuple = Vec::with_capacity(args.len());
                for arg in args {
                    tuple.push(match arg {
                        Term::Var(var) => positions.get(assignment.get(var)?).copied()?,
                        Term::App(constant, inner) if inner.is_empty() => {
                            // `$bot` occurs only in generated search instances,
                            // never in `model_clauses`; unknown constants are
                            // therefore a malformed model-check input.
                            positions.get(constant).copied()?
                        }
                        _ => return None,
                    });
                }
                let table = tables.get(symbols.resolve(*predicate))?;
                *table.table.get(table_index(model_domain_size, &tuple)?)?
            }
            Atom::Eq(left, right) => {
                let value = |term: &Term| match term {
                    Term::Var(var) => assignment.get(var).copied(),
                    Term::App(constant, inner) if inner.is_empty() => Some(*constant),
                    _ => None,
                };
                let left = positions.get(&value(left)?)?;
                let right = positions.get(&value(right)?)?;
                left == right
            }
        };
        if truth == literal.positive {
            return Some(true);
        }
    }
    Some(false)
}

fn table_index(domain_size: usize, tuple: &[usize]) -> Option<usize> {
    tuple.iter().try_fold(0usize, |index, value| {
        index.checked_mul(domain_size)?.checked_add(*value)
    })
}

/// What the pre-pass did, and why it stopped. Reported verbatim in the
/// `% SZS detail` line so a run's outcome is attributable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EprTelemetry {
    /// Whether the EPR pre-pass was entered at all.
    pub attempted: bool,
    /// EPR profile, from [`crate::instgen::classify_epr_profile`].
    pub route: &'static str,
    /// Distinct constants in the Herbrand universe.
    pub domain: usize,
    /// `sum_c |consts|^|vars_c|` saturating: the size of the full Herbrand
    /// expansion, which is what decides whole-set grounding versus lazy
    /// grounding.
    pub est_instances: u64,
    /// Whether the full expansion fitted the instance cap and was taken whole.
    pub full_grounding: bool,
    /// Ground instances added after the already-ground input clauses.
    pub generated: usize,
    /// Clauses the SAT solver is deciding.
    pub sat_clauses: usize,
    /// Final propositional variable count.
    pub sat_vars: usize,
    /// Model → instance rounds executed.
    pub rounds: usize,
    /// Instances that a model falsified in every literal. The loop's progress
    /// signal: each one forces the model to change.
    pub falsifying: usize,
    /// Wall-clock milliseconds spent in the pre-pass.
    pub elapsed_ms: u64,
    /// Elapsed time around entered `solve_until` calls in this pre-pass,
    /// including wrapper overhead but excluding pre-entry deadline skips.
    pub solve_ms: u64,
    /// Number of solve attempts, including attempts short-circuited before
    /// entering CaDiCaL.
    pub solves: u32,
    /// Number of solve attempts that entered CaDiCaL.
    pub solve_entries: u32,
    /// Wall-clock milliseconds spent turning an `Unsat` verdict into a
    /// derivation. Zero unless the SAT solver answered `Unsat`.
    ///
    /// `elapsed_ms` stops at the SAT verdict on purpose, so the two numbers stay
    /// comparable with runs taken before this field existed; the pre-pass's true
    /// cost is their sum. Reporting only `elapsed_ms` under-reported the pass by
    /// the whole extraction phase — 3.2 s recorded against 106 s spent on
    /// `MSC024-1`.
    pub extraction_ms: u64,
    /// Which bounded extractor ran last. One of `none`, `bfs_lift`,
    /// `bfs_lift_incomplete`, `bfs_clause_cap`, `bfs_deadline`,
    /// `derivation_loop`.
    ///
    /// `proof_extraction_failed` names the *outcome*; this names the route that
    /// produced it. They were one string until `MSC024-1` had to be diagnosed
    /// with an instrumented build to separate "the BFS ran out of clause room"
    /// from "the ground derivation loop ran out of clock".
    pub extraction: &'static str,
    /// Whether a first-order proof was emitted.
    pub proof_extracted: bool,
    /// Proof size in nodes.
    pub proof_nodes: usize,
    /// Initial ground instances seeded by matching input literals against
    /// complementary unit clauses. Non-zero only with `MRS_EPR_EMATCH=1`.
    pub ematch_instances: usize,
    /// Pivot constants the instance generator is seeded from.
    pub pivots: usize,
    /// Whether equality splitting was on for this run.
    pub splitting: bool,
    /// Input clauses with a non-empty split support, i.e. clauses splitting
    /// actually applies to. On CASC-30 EPU this is non-zero for 20 of the 100
    /// problems, and those are the largest ones.
    pub split_clauses: usize,
    /// Terminal outcome: `"refutation"`, `"fallback"` or `"none"`.
    pub result: &'static str,
    /// Whether the optional model-search path verified a finite model against
    /// the supplied original clauses.
    pub model_verified: bool,
    /// Candidate first-order assignments checked by that model search.
    pub model_assignments: u64,
    /// Why the pre-pass yielded without a refutation.
    pub fallback: Option<&'static str>,
}

impl Default for EprTelemetry {
    fn default() -> Self {
        Self {
            attempted: false,
            route: "none",
            domain: 0,
            est_instances: 0,
            full_grounding: false,
            generated: 0,
            sat_clauses: 0,
            sat_vars: 0,
            rounds: 0,
            falsifying: 0,
            elapsed_ms: 0,
            solve_ms: 0,
            solves: 0,
            solve_entries: 0,
            proof_extracted: false,
            proof_nodes: 0,
            extraction_ms: 0,
            extraction: "none",
            ematch_instances: 0,
            pivots: 0,
            splitting: false,
            split_clauses: 0,
            result: "none",
            model_verified: false,
            model_assignments: 0,
            fallback: None,
        }
    }
}

/// Resource envelope for the EPR grounding pre-pass.
#[derive(Clone, Copy, Debug)]
pub struct EprBudget {
    /// The process's own memory ceiling, in MB, when it has one. The instance cap
    /// is a model of this; the real figure is watched as well, because a model of
    /// memory is wrong in the direction that costs a run its wall clock.
    pub memory_ceiling_mb: Option<u64>,
    /// Wall-clock ceiling for the whole pre-pass.
    pub timeout: Duration,
    /// Ceiling on ground instances held in memory *by the lazy search*. Whole-set
    /// grounding is bounded by [`Self::byte_budget`] instead, which is sized from
    /// the clause shapes rather than from a flat per-instance figure.
    pub max_instances: usize,
    /// Ceiling on the bytes the whole Herbrand expansion may occupy.
    pub byte_budget: u64,
    /// Ceiling on model → instance rounds.
    pub max_rounds: usize,
}

/// Wall-clock and instance budget derived from the problem shape and the
/// process's own memory allowance.
///
/// The instance cap is the number that matters. An EPR problem whose full
/// Herbrand expansion fits is decided outright by one CaDiCaL call, so it earns a
/// large cap; one whose expansion is astronomically larger has to be searched
/// lazily, and a cap it can never reach is pure overhead. Instances dominate
/// memory, so the cap is derived from the memory ceiling the process is actually
/// held to rather than from a constant.
pub fn epr_budget(memory_budget_mb: Option<u64>, time_limit: Duration) -> EprBudget {
    // Deliberately pessimistic: a ground clause costs a `Clause` (id, boxed
    // literal vector, provenance source) plus a propositional image and two
    // hash-set entries. 4 KB per instance means the cap under-promises, and if
    // the estimate is still wrong the process memory ceiling is what stops us.
    const FALLBACK_MEMORY_MB: u64 = 4 * 1024;
    // A third of the allowance: the portfolio still needs room, the clause store
    // keeps every input clause alive besides, and the SAT solver holds its own
    // copy of the instance set on top of the clause set itself.
    let mem_bytes = memory_budget_mb
        .unwrap_or(FALLBACK_MEMORY_MB)
        .saturating_mul(1024 * 1024)
        / 3;

    EprBudget {
        memory_ceiling_mb: memory_budget_mb,
        // Grounding is this division's natural mode, so it gets a real share of
        // the run rather than the 750 ms fail-fast slice the MGU loop takes. It
        // still leaves the portfolio room to run, because grounding can
        // legitimately give up — on a non-EPR problem, or one whose instances
        // never contradict.
        timeout: time_limit
            .checked_mul(3)
            .map_or(Duration::from_secs(30), |d| d / 4)
            .clamp(Duration::from_millis(500), Duration::from_secs(120)),
        max_instances: usize::try_from(mem_bytes / INSTANCE_COST_BYTES)
            .unwrap_or(400_000)
            .clamp(50_000, 4_000_000),
        byte_budget: mem_bytes,
        max_rounds: 200,
    }
}

/// Largest Herbrand expansion grounds in one shot.
///
/// Above this the lazy search is the better bet: it decides far larger problems
/// than a complete expansion of this size does, because it never materialises the
/// instances it does not need. `mrs` solved 9 of the 15-problem EPU subset with
/// expansions up to 1.5 M instances rejected here, against 2 of 15 with them
/// taken whole.
const FULL_GROUNDING_INSTANCE_CEILING: u64 = 500_000;

/// Per-instance allowance for [`epr_budget`]'s cap.
///
/// The cap exists to stop the lazy search before memory does, and the lazy search
/// only ever adds instances of a *few* shapes — the `⊥` image and one-variable
/// pivot images — so a flat conservative figure is right for it. It is not the
/// figure used to decide whole-set grounding, which is sized per clause by
/// [`estimate_grounding_bytes`].
const INSTANCE_COST_BYTES: u64 = 8 * 1024;

/// How many constants to seed instances from. Small on purpose: the seed exists
/// to give the falsification rule somewhere to move, not to enumerate the domain.
const PIVOT_LIMIT: usize = 8;

/// Maximum extra instances admitted by the opt-in complementary-unit matcher.
const EMATCH_INSTANCE_LIMIT: usize = 20_000;

/// The constants a refutation is most likely to turn on, best first.
///
/// A ground refutation is anchored somewhere: the Skolem constants the goal
/// negation introduced, and the constants that appear on their own in a unit
/// clause. Those are the elements a contradiction has to involve, so instances
/// that mention them are worth generating before instances that mention any other
/// constant. The count is a relevance proxy — a constant in more unit clauses
/// and more goal literals is one more of the refutation's load-bearing pieces —
/// not a proof of anything.
fn pivot_constants(clauses: &[Clause], limit: usize) -> Vec<SymbolId> {
    let mut weight: HashMap<SymbolId, usize> = HashMap::default();
    for clause in clauses {
        let is_goal = matches!(&clause.source, ClauseSource::Input { role, .. } if role == "negated_conjecture");
        // Units and goal clauses carry the anchoring facts. A long disjunction
        // mentions many constants, none of which is thereby more likely to be
        // the one a refutation turns on.
        let informative = is_goal || clause.literals.len() <= 2;
        if !informative {
            continue;
        }
        for lit in &clause.literals {
            for c in literal_constants(lit) {
                *weight.entry(c).or_default() += if is_goal { 4 } else { 1 };
            }
        }
    }
    let mut ranked: Vec<(SymbolId, usize)> = weight.into_iter().collect();
    // Sort by weight, then by symbol id, so the seed is the same on every run
    // and a sweep difference is a change in the code rather than in hash order.
    ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.into_iter().take(limit).map(|(c, _)| c).collect()
}

fn literal_constants(lit: &Literal) -> Vec<SymbolId> {
    let mut out = Vec::new();
    let mut seen = HashSet::default();
    match &lit.atom {
        Atom::Pred(_, args) => {
            for t in args {
                if let Some(c) = constant_of(t)
                    && seen.insert(c)
                {
                    out.push(c);
                }
            }
        }
        Atom::Eq(l, r) => {
            for t in [l, r] {
                if let Some(c) = constant_of(t)
                    && seen.insert(c)
                {
                    out.push(c);
                }
            }
        }
    }
    out
}

/// Time held back from instance generation so that an `UNSAT` answer from the SAT
/// solver still has room to become a proof. A refutation nobody can exhibit is
/// not a result the certification gate will accept, so the reserve is not
/// negotiable against search progress.
const PROOF_RESERVE: Duration = Duration::from_millis(500);

/// `sum_c |consts|^|vars_c|`, saturating at `u64::MAX`. The instance *count*,
/// which is what the search reports and what bounds the SAT solver.
pub fn estimate_grounding_size(clauses: &[Clause], n_constants: usize) -> u64 {
    let mut total: u64 = 0;
    for clause in clauses {
        let n_vars = clause.free_vars().len() as u32;
        total = total.saturating_add((n_constants as u64).saturating_pow(n_vars));
    }
    total
}

/// Bytes the full Herbrand expansion of `clauses` would occupy, saturating.
///
/// A flat per-instance constant is the wrong model and the wrong decision: an
/// instance of a 22-ary predicate over 22 constants costs about a kilobyte, while
/// an instance of a binary clause costs about two hundred. Sizing by clause shape
/// is what lets a problem that is wide but cheap — a 2-element domain over 21
/// variables is four million instances of two literals — be grounded whole,
/// instead of being written off by a cost model meant for something else.
fn estimate_grounding_bytes(clauses: &[Clause], n_constants: usize) -> u64 {
    /// Per instance: the `Clause` header, its provenance `SmallVec`, the
    /// propositional image, and the two hash-set entries that keep it unique.
    const PER_INSTANCE: u64 = 1024;
    /// Per literal: a `Literal`, an `Atom`, and its argument vector.
    const PER_LITERAL: u64 = 128;
    /// Per distinct ground atom: the entry in both directions of the atom
    /// bijection, plus the argument vector behind it.
    const PER_ATOM: u64 = 256;

    let mut instances = 0u64;
    for clause in clauses {
        let n_vars = clause.free_vars().len() as u32;
        let bytes =
            PER_INSTANCE.saturating_add(PER_LITERAL.saturating_mul(clause.literals.len() as u64));
        instances = instances.saturating_add(
            (n_constants as u64)
                .saturating_pow(n_vars)
                .saturating_mul(bytes),
        );
    }

    // The atom table is a second cost that does not scale with the instance
    // count: two instances of the same ground clause share every atom. Bounding
    // it separately is what keeps a narrow-domain problem with very wide
    // predicates — where the instance count alone looks affordable — from
    // interning millions of atoms nobody can afford.
    let mut arities: HashSet<(SymbolId, usize)> = HashSet::default();
    let mut has_equality = false;
    for clause in clauses {
        for lit in &clause.literals {
            match &lit.atom {
                Atom::Pred(sym, args) => {
                    arities.insert((*sym, args.len()));
                }
                // Equality between two constants ranges over the same square a
                // binary predicate does.
                Atom::Eq(..) => has_equality = true,
            }
        }
    }
    let mut atoms = 0u64;
    for (_, arity) in arities {
        atoms = atoms.saturating_add((n_constants as u64).saturating_pow(arity as u32));
    }
    if has_equality {
        atoms = atoms.saturating_add(
            (n_constants as u64)
                .saturating_mul(n_constants as u64)
                .saturating_mul(2),
        );
    }

    instances.saturating_add(atoms.saturating_mul(PER_ATOM))
}

/// The clause's free variables in order of first appearance in its literals.
///
/// Order matters: the rungs bind "the first `depth` variables", so a
/// `HashSet`-derived order would make the restriction depend on hash iteration
/// order — the same problem would ground different variables on different runs,
/// and the benchmark's reproducibility notes already warn that per-run telemetry
/// is sensitive to exactly this kind of thing.
fn clause_vars_ordered(clause: &Clause) -> Vec<VarId> {
    let mut ordered: Vec<VarId> = Vec::new();
    let mut seen: HashSet<VarId> = HashSet::default();
    for lit in &clause.literals {
        match &lit.atom {
            Atom::Pred(_, args) => {
                for t in args {
                    collect_var_in_order(t, &mut ordered, &mut seen);
                }
            }
            Atom::Eq(l, r) => {
                collect_var_in_order(l, &mut ordered, &mut seen);
                collect_var_in_order(r, &mut ordered, &mut seen);
            }
        }
    }
    ordered
}

fn collect_var_in_order(t: &Term, ordered: &mut Vec<VarId>, seen: &mut HashSet<VarId>) {
    match t {
        Term::Var(v) => {
            if seen.insert(*v) {
                ordered.push(*v);
            }
        }
        Term::App(_, args) => {
            for a in args {
                collect_var_in_order(a, ordered, seen);
            }
        }
    }
}

fn constant_of(t: &Term) -> Option<SymbolId> {
    match t {
        Term::App(sym, args) if args.is_empty() => Some(*sym),
        _ => None,
    }
}

fn map_term<F: FnMut(&Term) -> Term>(atom: &Atom, f: &mut F) -> Atom {
    match atom {
        Atom::Pred(sym, args) => Atom::Pred(*sym, args.iter().map(&mut *f).collect()),
        Atom::Eq(l, r) => Atom::eq(f(l), f(r)),
    }
}

fn is_tautology(lits: &[Literal]) -> bool {
    lits.iter().enumerate().any(|(i, a)| {
        lits[i + 1..]
            .iter()
            .any(|b| a.positive != b.positive && a.atom == b.atom)
    })
}

fn instantiation(id_gen: &mut ClauseIdGen, source: ClauseId, lits: Vec<Literal>) -> Clause {
    Clause::new(
        id_gen.next(),
        lits,
        ClauseSource::Inference {
            rule: "instantiation",
            parents: vec![source].into(),
        },
    )
}

/// The all-`⊥` instance of `clause`: every free variable replaced by one shared
/// placeholder constant. A genuine instance, so sound to reason about, and its
/// atom pattern is exactly what a `⊥` relaxation would use — now as ground facts
/// the SAT solver can falsify.
fn bot_instance(clause: &Clause, bot: SymbolId, id_gen: &mut ClauseIdGen) -> Option<Clause> {
    let lits: Vec<Literal> = clause
        .literals
        .iter()
        .map(|lit| Literal {
            positive: lit.positive,
            // Variables only. Replacing the *constants* as well would emit
            // `m_cell_v_token($bot,$bot)` from `m_cell_v_token(c_e_h_3,X0)`, which
            // is not an instance of anything: the instance is
            // `m_cell_v_token(c_e_h_3,$bot)`. That produced refutations the
            // proof checker rejects, and it made the SAT abstraction
            // unsatisfiable for a reason that had nothing to do with the problem.
            atom: map_term(&lit.atom, &mut |t| match t {
                Term::Var(_) => Term::constant(bot),
                other => other.clone(),
            }),
        })
        .collect();
    if lits.is_empty() || is_tautology(&lits) {
        return None;
    }
    Some(instantiation(id_gen, clause.id, lits))
}

/// Builds bounded ground instances by matching each literal against a
/// complementary input unit. Variables not bound by the matched atom are
/// completed with `bot`, preserving a genuine instance of the source clause.
fn ematch_instances(
    clauses: &[Clause],
    bot: SymbolId,
    id_gen: &mut ClauseIdGen,
    limit: usize,
    deadline: Instant,
) -> Vec<Clause> {
    if limit == 0 {
        return Vec::new();
    }
    let mut predicate_units: HashMap<(bool, SymbolId, usize), Vec<&Literal>> = HashMap::default();
    let mut equality_units: [Vec<&Literal>; 2] = [Vec::new(), Vec::new()];
    for clause in clauses.iter().filter(|clause| clause.literals.len() == 1) {
        let unit = &clause.literals[0];
        match &unit.atom {
            Atom::Pred(symbol, args) => predicate_units
                .entry((unit.positive, *symbol, args.len()))
                .or_default()
                .push(unit),
            Atom::Eq(..) => equality_units[usize::from(unit.positive)].push(unit),
        }
    }
    let mut out = Vec::new();
    let mut checked = 0usize;
    for clause in clauses {
        let vars = clause_vars_ordered(clause);
        if vars.is_empty() {
            continue;
        }
        for literal in &clause.literals {
            let candidates: &[&Literal] = match &literal.atom {
                Atom::Pred(symbol, args) => predicate_units
                    .get(&(!literal.positive, *symbol, args.len()))
                    .map_or(&[], Vec::as_slice),
                Atom::Eq(..) => &equality_units[usize::from(!literal.positive)],
            };
            for unit in candidates {
                checked += 1;
                if checked.is_multiple_of(64) && Instant::now() >= deadline {
                    return out;
                }
                let Some(bindings) = match_complementary_literal(literal, unit) else {
                    continue;
                };
                let mut subst = Substitution::new();
                for (var, constant) in bindings {
                    subst.bind(var, Term::constant(constant));
                }
                complete_with_bot(&vars, &mut subst, bot);
                let literals = clause
                    .literals
                    .iter()
                    .map(|literal| subst.apply_literal(literal))
                    .collect();
                out.push(instantiation(id_gen, clause.id, literals));
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

/// Matches an EPR literal pattern against a ground literal of opposite
/// polarity. Equality matching tries both argument orientations. Repeated
/// variables must be bound to the same constant.
fn match_complementary_literal(
    pattern: &Literal,
    target: &Literal,
) -> Option<HashMap<VarId, SymbolId>> {
    if pattern.positive == target.positive {
        return None;
    }
    match (&pattern.atom, &target.atom) {
        (Atom::Pred(pattern_sym, pattern_args), Atom::Pred(target_sym, target_args))
            if pattern_sym == target_sym && pattern_args.len() == target_args.len() =>
        {
            let mut bindings = HashMap::default();
            pattern_args
                .iter()
                .zip(target_args)
                .all(|(pattern, target)| match_epr_term(pattern, target, &mut bindings))
                .then_some(bindings)
        }
        (Atom::Eq(pattern_left, pattern_right), Atom::Eq(target_left, target_right)) => {
            let mut forward = HashMap::default();
            if match_epr_term(pattern_left, target_left, &mut forward)
                && match_epr_term(pattern_right, target_right, &mut forward)
            {
                return Some(forward);
            }
            let mut reverse = HashMap::default();
            if match_epr_term(pattern_left, target_right, &mut reverse)
                && match_epr_term(pattern_right, target_left, &mut reverse)
            {
                Some(reverse)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn match_epr_term(pattern: &Term, target: &Term, bindings: &mut HashMap<VarId, SymbolId>) -> bool {
    match (pattern, constant_of(target)) {
        (Term::Var(var), Some(constant)) => match bindings.get(var) {
            Some(bound) => *bound == constant,
            None => {
                bindings.insert(*var, constant);
                true
            }
        },
        (Term::App(pattern_sym, args), Some(target_constant)) if args.is_empty() => {
            *pattern_sym == target_constant
        }
        _ => false,
    }
}

/// Calls `f` with every substitution mapping each variable of `clause` to a
/// constant in `domain`, stopping early when `f` returns `false`.
///
/// Streaming rather than collecting: a clause with two variables over a
/// thousand-constant domain is a million instances, and materialising them as
/// `Substitution` values would cost far more than the instances themselves.
fn for_each_instance(
    clause: &Clause,
    vars: &[VarId],
    domain: &[SymbolId],
    id_gen: &mut ClauseIdGen,
    f: &mut impl FnMut(Clause) -> bool,
) {
    let mut subst = Substitution::new();
    expand(0, clause, vars, domain, &mut subst, id_gen, f);
}

/// Walks the cross product of `domain` over `vars`, calling `f` with each
/// instance. `f` returns `false` to abandon the rest of the enumeration, which
/// is how the instance cap stops a clause with a wide cross product.
#[allow(clippy::too_many_arguments)]
fn expand(
    depth: usize,
    clause: &Clause,
    vars: &[VarId],
    domain: &[SymbolId],
    subst: &mut Substitution,
    id_gen: &mut ClauseIdGen,
    f: &mut impl FnMut(Clause) -> bool,
) -> bool {
    if depth == vars.len() {
        let lits: Vec<Literal> = clause
            .literals
            .iter()
            .map(|l| subst.apply_literal(l))
            .collect();
        if is_tautology(&lits) {
            return true;
        }
        return f(instantiation(id_gen, clause.id, lits));
    }
    for &c in domain {
        subst.bind(vars[depth], Term::constant(c));
        if !expand(depth + 1, clause, vars, domain, subst, id_gen, f) {
            return false;
        }
    }
    true
}

/// Tries to refute an EPR clause set by grounding.
///
/// Returns `Some(Refutation)` with a TSTP proof when the ground instance set is
/// unsatisfiable, and `None` otherwise. `None` is the normal answer on a
/// satisfiable or too-hard problem and never claims anything: the caller falls
/// through to the portfolio.
pub fn try_epr_ground_refutation(
    clauses: &[Clause],
    provenance: &[Clause],
    id_gen: &mut ClauseIdGen,
    symbols: &SymbolTable,
    budget: EprBudget,
) -> (Option<SearchResult>, EprTelemetry) {
    try_epr_ground_with_model(clauses, None, provenance, id_gen, symbols, budget, None)
}

/// As [`try_epr_ground_refutation`], with an optional serialized-proof
/// ceiling: an over-ceiling proof is emitted as empty text instead of a
/// retained proof-sized string.
pub fn try_epr_ground_refutation_with_proof_limit(
    clauses: &[Clause],
    provenance: &[Clause],
    id_gen: &mut ClauseIdGen,
    symbols: &SymbolTable,
    budget: EprBudget,
    proof_bytes_limit: Option<usize>,
) -> (Option<SearchResult>, EprTelemetry) {
    try_epr_ground_with_model(
        clauses,
        None,
        provenance,
        id_gen,
        symbols,
        budget,
        proof_bytes_limit,
    )
}

/// As [`try_epr_ground_refutation`], while checking any candidate model against
/// `model_clauses` rather than only the preprocessed search set. This is
/// required because satisfiability-preserving preprocessing need not preserve
/// the particular finite model chosen by the SAT solver.
pub fn try_epr_ground_with_originals(
    clauses: &[Clause],
    model_clauses: &[Clause],
    provenance: &[Clause],
    id_gen: &mut ClauseIdGen,
    symbols: &SymbolTable,
    budget: EprBudget,
) -> (Option<SearchResult>, EprTelemetry) {
    try_epr_ground_with_originals_and_proof_limit(
        clauses,
        model_clauses,
        provenance,
        id_gen,
        symbols,
        budget,
        None,
    )
}

/// As [`try_epr_ground_with_originals`], with an optional serialized-proof
/// ceiling: an over-ceiling proof is emitted as empty text instead of a
/// retained proof-sized string.
pub fn try_epr_ground_with_originals_and_proof_limit(
    clauses: &[Clause],
    model_clauses: &[Clause],
    provenance: &[Clause],
    id_gen: &mut ClauseIdGen,
    symbols: &SymbolTable,
    budget: EprBudget,
    proof_bytes_limit: Option<usize>,
) -> (Option<SearchResult>, EprTelemetry) {
    try_epr_ground_with_model(
        clauses,
        Some(model_clauses),
        provenance,
        id_gen,
        symbols,
        budget,
        proof_bytes_limit,
    )
}

fn try_epr_ground_with_model(
    clauses: &[Clause],
    model_clauses: Option<&[Clause]>,
    provenance: &[Clause],
    id_gen: &mut ClauseIdGen,
    symbols: &SymbolTable,
    budget: EprBudget,
    proof_bytes_limit: Option<usize>,
) -> (Option<SearchResult>, EprTelemetry) {
    // Count classification and size estimation against the pre-pass wall cap;
    // these run before any SAT or instance-generation work but still consume
    // the caller's shared schedule deadline.
    let start = Instant::now();
    let route = crate::instgen::classify_epr_profile(clauses);
    let mut domain = crate::instgen::collect_constants(clauses);
    let domain_size = domain.len().max(1);
    let est = estimate_grounding_size(clauses, domain_size);
    let est_bytes = estimate_grounding_bytes(clauses, domain_size);
    let mut tele = EprTelemetry {
        route,
        domain: domain_size,
        est_instances: est,
        ..EprTelemetry::default()
    };

    if matches!(route, "non_epr" | "empty") {
        tele.fallback = Some("unsupported_epr_profile");
        return (None, tele);
    }
    tele.attempted = true;

    let deadline = start + budget.timeout;
    if Instant::now() >= deadline {
        tele.elapsed_ms = start.elapsed().as_millis() as u64;
        tele.fallback = Some("grounding_timeout");
        tele.result = "fallback";
        return (None, tele);
    }
    // Diagnostics, off unless asked for.
    //
    // `TRACE_EPR_DUMP=<path>` writes the asserted ground instance set as TPTP,
    // and `MRS_EPR_PROBE=1` runs the ground given-clause loop over it whatever
    // the SAT verdict. Both exist to answer one question the abstraction makes
    // hard to see from inside: the instance set is a *relaxation* of the
    // problem, so a `Sat` verdict says the relaxation is satisfiable, not that
    // the problem is. Dumping the set and re-deciding it as first-order clauses
    // separates "the abstraction is lossy" from "the instances are not enough".
    let dump = std::env::var("TRACE_EPR_DUMP").ok();
    let probe = std::env::var("MRS_EPR_PROBE").is_ok();
    // Grounding is a search, and a search that has used its whole budget has
    // nothing left to decide or prove with. The two phases are therefore split
    // rather than shared: instance generation stops at `grounding_deadline`,
    // leaving the rest for the SAT solver and — the part that was being starved
    // — for turning an UNSAT answer into a derivation.
    let grounding_deadline = start + budget.timeout * 2 / 5;
    let trace = std::env::var("TRACE_EPR").is_ok();

    // A private symbol table so the `⊥` placeholder can never collide with a
    // problem symbol, and the proof is printed in the problem's vocabulary.
    let mut local_symbols = symbols.clone();
    let bot = local_symbols.intern("$bot");
    // A function-free signature may contain no constants. The standard EPR
    // grounding then uses one fresh element as its Herbrand universe.
    if domain.is_empty() {
        domain.push(bot);
    }

    // The instance cap is lifted for whole-set grounding, which is bounded by
    // bytes instead; the lazy search keeps the lower cap.
    let mut ground = GroundSet::new(
        if est_bytes <= budget.byte_budget {
            usize::try_from(est.saturating_add(1024)).unwrap_or(usize::MAX)
        } else {
            budget.max_instances
        },
        clauses,
        provenance,
        &local_symbols,
    );
    let pivots = pivot_constants(clauses, PIVOT_LIMIT);
    tele.pivots = pivots.len();

    // Ground instances are handed the caller's `ClauseIdGen`, so a generator
    // that was not reserved past the clauses it is handed would mint ids those
    // clauses already own. Two clauses answering to one id makes the lift's
    // clause store answer a citation with the wrong one, which is a proof whose
    // parents do not determine its steps. Advancing the shared counter past
    // every id in the handed-over sets costs one `fetch_max` and is a no-op for
    // the pipeline, whose generator is already past the lowered input ids.
    let highest = clauses
        .iter()
        .chain(provenance.iter())
        .map(|c| c.id)
        .max()
        .unwrap_or(ClauseId(0));
    let _ = id_gen.reserve_at_least(highest);

    // Equality splitting, per clause. A clause's split support never changes, so
    // it is computed once here rather than once per clause per round.
    //
    // `MRS_EPR_SPLIT=1` turns it on. It is off by default because it was
    // measured and the measurement is a negative one: on the 20 CASC-30 EPU
    // problems that contain a clause of the split shape it changes the instance
    // count by about 1%, and on `HWV087-1` it is worse, because the count is
    // budget-capped rather than search-capped and the cap is simply reached at a
    // different point. The rule is kept — it is the right shape for this
    // division, it is soundness-tested, and the reason it does not pay here is
    // a property of the problems (see `split_support`) rather than a defect in
    // it — but it does not earn the default path.
    let splitting = std::env::var("MRS_EPR_SPLIT").is_ok_and(|v| v != "0");
    let supports: Vec<HashMap<VarId, HashSet<SymbolId>>> = if splitting {
        clauses
            .iter()
            .map(|c| split_support(c, &clause_vars_ordered(c)))
            .collect()
    } else {
        vec![HashMap::default(); clauses.len()]
    };
    tele.splitting = splitting;
    tele.split_clauses = supports
        .iter()
        .filter(|s| s.values().any(|v| !v.is_empty()))
        .count();

    // The `⊥` bootstrap: one genuine ground instance per clause, so the set is a
    // relaxation of the input and a refutation over it refutes the input.
    for clause in clauses {
        if !ground.has_room() {
            break;
        }
        let inst = if clause.free_vars().is_empty() {
            Some(clause.clone())
        } else {
            bot_instance(clause, bot, id_gen)
        };
        if let Some(inst) = inst
            && ground.add(inst)
        {
            tele.generated += 1;
        }
    }

    // Opt-in E-matching seed: match a clause literal against a complementary
    // input unit, then ground any remaining variables with `bot`. Each result
    // is an ordinary substitution instance; keep the experiment bounded and
    // opt-in until a certified full EPU sweep demonstrates coverage gain.
    if std::env::var("MRS_EPR_EMATCH").is_ok_and(|v| v != "0") {
        let limit = ground
            .cap
            .saturating_sub(ground.clauses.len())
            .min((ground.cap / 16).max(1))
            .min(EMATCH_INSTANCE_LIMIT);
        let seeds = ematch_instances(clauses, bot, id_gen, limit, grounding_deadline);
        for instance in seeds {
            if Instant::now() >= grounding_deadline || !ground.has_room() {
                break;
            }
            if ground.add(instance) {
                tele.ematch_instances += 1;
                tele.generated += 1;
            }
        }
    }

    // If the whole Herbrand expansion is small, take it: one CaDiCaL call then
    // decides the problem and the lazy search has nothing to add.
    //
    // "Small" is deliberately a low bar. Grounding the whole expansion is
    // *complete* for the problem, so it is tempting to ground whenever memory
    // allows — and that is a trap: on HWV039-1 the expansion is 1.5 M instances
    // and the lazy search refutes it with 802, while the expansion spends the
    // whole budget and decides nothing. The lazy search earns its keep on exactly
    // the problems that look groundable, so whole-set grounding is for expansions
    // small enough that being complete is not worth losing the better search.
    if est <= FULL_GROUNDING_INSTANCE_CEILING && est_bytes <= budget.byte_budget {
        tele.full_grounding = true;
        for clause in clauses {
            if Instant::now() >= grounding_deadline {
                break;
            }
            let vars: Vec<VarId> = clause.free_vars().into_iter().collect();
            if vars.is_empty() {
                continue;
            }
            // The deadline is checked per instance, not per clause. A clause with
            // twenty-one variables over a two-element domain is two million
            // instances, so a per-clause check would not fire until the whole
            // enumeration had already run.
            for_each_instance(clause, &vars, &domain, id_gen, &mut |inst| {
                if !ground.has_room() {
                    return false;
                }
                if tele.generated.is_multiple_of(4096) && Instant::now() >= grounding_deadline {
                    return false;
                }
                if ground.add(inst) {
                    tele.generated += 1;
                }
                true
            });
        }
        tele.generated = ground
            .clauses
            .len()
            .saturating_sub(clauses.iter().filter(|c| c.free_vars().is_empty()).count());
        if trace {
            eprintln!(
                "[EPR] full grounding: {} instances over a domain of {}",
                ground.clauses.len(),
                domain.len()
            );
        }
    }

    // Search schedule: a widening ladder over the instance restriction, with the
    // model-driven rule running inside each rung.
    //
    // A rung fixes *how much* of the Herbrand expansion may be instantiated —
    // zero variables (the `⊥` bootstrap), then one variable over the pivot set,
    // then one variable over every constant, then two variables over the pivots
    // — and iterates the model loop until the SAT solver finds nothing new. The
    // ladder matters because the `⊥` bootstrap is nearly vacuous: it gives the
    // solver only `⊥`-shaped atoms, so the model it returns says almost nothing
    // about the problem, and any rule driven by that model alone stalls. Each
    // rung adds real constants, which is what gives the model something to
    // contradict.
    let mut round = 0usize;
    let mut rung = 0usize;
    // One cursor per clause per rung: how far through that rung's constant list
    // this clause has been swept.
    let mut ctx = GroundingContext {
        clauses,
        pivots: &pivots,
        domain: &domain,
        bot,
        deadline: grounding_deadline,
        rung: 0,
        cursors: vec![vec![0; clauses.len()]; MAX_RUNGS],
        supports: &supports,
    };
    loop {
        tele.sat_clauses = ground.clauses.len();
        tele.sat_vars = ground.abs.var_to_atom.len();

        let solve_started = Instant::now();
        let (solve_result, entered_solver) = ground.solver.solve_until_with_entry(deadline);
        tele.solves = tele.solves.saturating_add(1);
        if entered_solver {
            tele.solve_entries = tele.solve_entries.saturating_add(1);
            tele.solve_ms = tele
                .solve_ms
                .saturating_add(solve_started.elapsed().as_millis() as u64);
        }
        match solve_result {
            SolveResult::Unsat => {
                tele.elapsed_ms = start.elapsed().as_millis() as u64;
                tele.rounds = round;
                ground.trace = ground.solver.disconnect_trace().ok();
                if trace {
                    eprintln!(
                        "[EPR] proof trace: events={} present={}",
                        ground.trace.as_ref().map_or(0, |trace| trace.events.len()),
                        ground.trace.is_some()
                    );
                }
                // CaDiCaL knows the instance set is unsatisfiable; all that is
                // left is a derivation. Prefer compact reconstruction from the
                // solver's checked RUP trace; retain bounded BFS and the ground
                // given-clause loop as fail-closed fallbacks.
                let extraction = extract_refutation(
                    &ground,
                    clauses,
                    provenance,
                    id_gen,
                    &local_symbols,
                    start,
                    budget,
                    proof_bytes_limit,
                );
                // The SAT verdict is `elapsed_ms`; the derivation is separate.
                // They used to share one number, which under-reported the
                // pre-pass by the whole extraction phase — 3.2 s recorded against
                // 106 s spent on `MSC024-1`.
                tele.extraction_ms = start.elapsed().as_millis() as u64 - tele.elapsed_ms;
                tele.extraction = extraction.route;
                return match extraction.result {
                    Some(r) => {
                        tele.proof_extracted = true;
                        tele.proof_nodes = extraction.nodes;
                        tele.result = "refutation";
                        (Some(r), tele)
                    }
                    None => {
                        tele.fallback = Some("proof_extraction_failed");
                        tele.result = "fallback";
                        (None, tele)
                    }
                };
            }
            SolveResult::Unknown => {
                tele.elapsed_ms = start.elapsed().as_millis() as u64;
                record_sat_unknown(&mut tele, round, entered_solver);
                return (None, tele);
            }
            SolveResult::Sat => {
                if let Some(model_clauses) = model_clauses
                    && let Some((model, assignments)) =
                        verified_finite_model(&ground, model_clauses, bot, deadline)
                {
                    tele.elapsed_ms = start.elapsed().as_millis() as u64;
                    tele.rounds = round;
                    tele.result = "model";
                    tele.model_verified = true;
                    tele.model_assignments = assignments;
                    return (
                        Some(SearchResult::Saturated(
                            crate::CompletenessWitness::sat_backed_grounding()
                                .with_model(Some(model)),
                        )),
                        tele,
                    );
                }
                if probe {
                    if let Some(path) = &dump {
                        let _ = dump_ground_set(&ground, path);
                    }
                    tele.elapsed_ms = start.elapsed().as_millis() as u64;
                    let (result, _) = ground_refutation_fallback(
                        &ground,
                        clauses,
                        provenance,
                        id_gen,
                        &local_symbols,
                        budget.timeout.saturating_sub(start.elapsed()),
                        proof_bytes_limit,
                    );
                    return match result {
                        Some(r) => {
                            tele.proof_extracted = true;
                            tele.result = "refutation";
                            (Some(r), tele)
                        }
                        None => {
                            tele.fallback = Some("probe_sat");
                            tele.result = "fallback";
                            (None, tele)
                        }
                    };
                }
            }
        }

        round += 1;
        if round > budget.max_rounds || Instant::now() >= grounding_deadline {
            tele.elapsed_ms = start.elapsed().as_millis() as u64;
            tele.rounds = round.saturating_sub(1);
            tele.fallback = Some(if round > budget.max_rounds {
                "max_rounds_reached"
            } else {
                "grounding_timeout"
            });
            tele.result = "fallback";
            return (None, tele);
        }
        // The instance cap is a model of memory, and models of memory are wrong
        // in the direction that hurts: a wide-predicate instance costs several
        // times a flat per-instance figure, and the atom table is a second cost
        // that does not scale with the instance count at all. So the actual RSS
        // is watched too. Without this a run can spend minutes in the allocator
        // and the SAT solver rather than in search — a 421 s run on a 15 s limit
        // before the guard existed, which is not a timeout, it is a hang.
        if let Some(limit) = budget.memory_ceiling_mb
            && crate::resource::current_memory_mb().is_some_and(|rss| rss > limit)
        {
            tele.elapsed_ms = start.elapsed().as_millis() as u64;
            tele.rounds = round.saturating_sub(1);
            tele.fallback = Some("memory_ceiling");
            tele.result = "fallback";
            return (None, tele);
        }
        // An UNSAT answer with no budget left to prove it is not an answer, so
        // give up on generation early enough that the solver and the derivation
        // still have a share.
        if deadline.saturating_duration_since(Instant::now()) < PROOF_RESERVE {
            tele.elapsed_ms = start.elapsed().as_millis() as u64;
            tele.rounds = round.saturating_sub(1);
            tele.fallback = Some("grounding_timeout");
            tele.result = "fallback";
            return (None, tele);
        }

        ctx.rung = rung;
        let (instances, falsifying, rung_done) = generate_from_model(&mut ctx, &ground, id_gen);
        let candidates = instances.len();
        tele.falsifying += falsifying;
        let mut added = 0usize;
        let mut over_budget = false;
        for (n, instance) in instances.into_iter().enumerate() {
            if !ground.has_room() {
                break;
            }
            // Checked inside the add loop, not only between rounds: a round can
            // hold tens of thousands of instances, and a per-round check is too
            // coarse to be a memory guard.
            if n.is_multiple_of(4095)
                && budget.memory_ceiling_mb.is_some_and(|limit| {
                    crate::resource::current_memory_mb().is_some_and(|rss| rss > limit)
                })
            {
                over_budget = true;
                break;
            }
            if ground.add(instance) {
                added += 1;
            }
        }
        if over_budget {
            tele.elapsed_ms = start.elapsed().as_millis() as u64;
            tele.rounds = round.saturating_sub(1);
            tele.fallback = Some("memory_ceiling");
            tele.result = "fallback";
            return (None, tele);
        }
        tele.generated += added;
        if trace {
            eprintln!(
                "[EPR] round {round} (rung {rung}): {candidates} candidates -> \
                 {added} new ({falsifying} falsifying), {} total, {} atoms",
                ground.clauses.len(),
                ground.abs.var_to_atom.len()
            );
        }

        // "Generated" is not "new". A rung whose frontier is spent keeps handing
        // back instances it has already asserted, and counting that as progress
        // is what pinned the loop to rung 0 until it hit the round limit.
        if added == 0 || rung_done {
            // Nothing new at this width. Widen and try again, unless this was
            // already the widest rung — advancing past it would index the cursor
            // table out of bounds, and would claim a wider search that does not
            // exist.
            if rung + 1 >= MAX_RUNGS {
                // Whole-set grounding was taken, so the instance set is the
                // complete Herbrand expansion (within caps).  The SAT
                // abstraction has no equality reasoning, so its `Sat` verdict
                // cannot refute equality-bearing profiles (e.g. SYN072-1).
                // Run the ground given-clause loop over those instances; only
                // an actual refutation is returned.
                if tele.full_grounding {
                    let (result, nodes) = ground_refutation_fallback(
                        &ground,
                        clauses,
                        provenance,
                        id_gen,
                        &local_symbols,
                        budget.timeout.saturating_sub(start.elapsed()),
                        proof_bytes_limit,
                    );
                    if let Some(result) = result {
                        tele.elapsed_ms = start.elapsed().as_millis() as u64;
                        tele.rounds = round;
                        tele.proof_extracted = true;
                        tele.proof_nodes = nodes;
                        tele.result = "refutation";
                        return (Some(result), tele);
                    }
                }
                tele.elapsed_ms = start.elapsed().as_millis() as u64;
                tele.rounds = round;
                tele.fallback = Some(if rung_done {
                    "grounding_exhausted"
                } else {
                    "model_fixpoint"
                });
                tele.result = "fallback";
                return (None, tele);
            }
            // Advancing a rung is the normal path, not a stall: an exhausted rung
            // has said everything it can and the next one is strictly stronger.
            // The loop's real bounds are the round limit, the grounding deadline,
            // the instance cap and the memory guard.
            rung += 1;
            continue;
        }
    }
}

fn record_sat_unknown(tele: &mut EprTelemetry, round: usize, entered_solver: bool) {
    tele.rounds = round;
    tele.fallback = Some(if entered_solver {
        "sat_solver_unknown"
    } else {
        "grounding_timeout"
    });
    tele.result = "fallback";
}

/// Model-driven grounding. For every input clause, build the ground instance
/// the current model most falsifies, preferring one it falsifies in every
/// literal.
///
/// Returns the instances and how many of them were falsified in every literal.
/// The problem facts the widening rungs draw on: the pivot set, the whole
/// domain, and how far each clause has been swept at each width.
struct GroundingContext<'a> {
    clauses: &'a [Clause],
    pivots: &'a [SymbolId],
    domain: &'a [SymbolId],
    /// The `⊥` placeholder: variables no rung binds stay free unless they are
    /// completed with it (see [`complete_with_bot`]), and a free variable
    /// makes the instance unusable to the SAT solver.
    bot: SymbolId,
    deadline: Instant,
    rung: usize,
    /// `cursors[depth][clause]` — how far this clause has been swept at this
    /// width. Per clause, because one shared cursor lets the first clause
    /// consume the whole constant list and leaves every later clause with an
    /// exhausted rung.
    cursors: Vec<Vec<usize>>,
    /// Per input clause, the constants its equality literals already pin each
    /// variable to. Empty (and unused) when splitting is off. See
    /// [`split_support`].
    supports: &'a [HashMap<VarId, HashSet<SymbolId>>],
}

/// Binds every variable in `vars` that `subst` leaves free to `bot`, so the
/// instance the substitution produces is ground.
///
/// Substituting `⊥` for a universally quantified variable is ordinary
/// universal instantiation with a fresh constant, so the completed instance
/// is as genuine as one over problem constants. Without this, rungs narrower
/// than the clause are dead on arrival: `GroundSet::add` drops anything with
/// a variable in it, and the round would report instances it never asserted.
fn complete_with_bot(vars: &[VarId], subst: &mut Substitution, bot: SymbolId) {
    for &v in vars {
        if subst.lookup(v).is_none() {
            subst.bind(v, Term::constant(bot));
        }
    }
}

/// Equality splitting, in the sense of López-Gil, Ordinary and Anzai.
///
/// A clause whose equality literals all pin *one* variable to constants
/// restricts that variable's value, and the restriction is the whole point:
///
/// ```text
/// c₁ = X ∨ c₂ = X ∨ … ∨ cₙ = X ∨ R(X)
/// ```
///
/// says that either `X` is one of the `cᵢ` — in which case the clause is
/// satisfied and asserts nothing — or `R(X)` holds at whatever value `X` takes.
/// So the clause only ever forces `R` at values in `D \ {c₁…cₙ}`, and grounding
/// it at the `cᵢ` is wasted.
///
/// That complement is where the leverage is. In the HWV family the domain is
/// about 205 constants and the split support of a state variable is about 200 of
/// them, so the clause prunes the variable from 205 candidate values to about 5 —
/// and it is the *remaining* variables, the ones a rung then has to cross
/// product, that make grounding expensive. For a three-variable clause that is
/// the difference between 205 · 56 · 56 and 5 · 56 · 56 instances.
///
/// ## Soundness
///
/// The instances emitted are `R[X := d]` completed to ground, and each is an
/// instance of `C` under the substitution that sends the split variable to `d`
/// and the rest to constants. So every emitted clause is entailed by `C`, and a
/// refutation over the instance set is a refutation of the problem. The
/// instances at `d ∈ {cᵢ}` are not emitted, but that only *removes* constraints
/// from a set that is already a relaxation — it cannot turn an unsatisfiable
/// instance set into a satisfiable one, and the proof is lifted from the
/// instances that were kept.
///
/// The rule is deliberately a *pruning* of each rung's candidate list rather
/// than a rewrite of the clause set. A clause-level rewrite that drops the
/// equality disjuncts would assert `⋀_d R[d]`, which is strictly stronger than
/// `C` and can therefore prove something `C` does not — that is the unsound
/// direction, and this module does not take it.
fn split_support(clause: &Clause, vars: &[VarId]) -> HashMap<VarId, HashSet<SymbolId>> {
    let mut support: HashMap<VarId, HashSet<SymbolId>> = HashMap::default();
    // A variable is a candidate split only if it occurs somewhere other than in
    // an equality literal. Otherwise pinning it to `d` loses the clause entirely:
    // `X = c` with `X` nowhere else is satisfied or violated by the equality
    // alone, and there is no `R(X)` left to restrict.
    let mut in_rest: HashSet<VarId> = HashSet::default();
    let mut eligible: HashSet<VarId> = HashSet::default();

    for lit in &clause.literals {
        match &lit.atom {
            Atom::Eq(l, r) => {
                // Only `X = c` with a constant on one side and no variable on
                // the other side of that side is a split; `X = Y` is the shape
                // restricted *equality resolution* handles, and pinning it to a
                // domain value would lose the constraint that the two are equal.
                if !lit.positive {
                    // A negative equality is false at its pinned constant, so
                    // that value is exactly where the rest of the clause may
                    // need to be enforced. Only positive equalities provide
                    // values on which the clause is already satisfied.
                    continue;
                }
                match (l, r) {
                    (Term::Var(v), other) | (other, Term::Var(v)) => {
                        if let Some(c) = constant_of(other) {
                            eligible.insert(*v);
                            support.entry(*v).or_default().insert(c);
                        }
                    }
                    _ => {
                        for v in clause_vars_in(&lit.atom) {
                            in_rest.insert(v);
                        }
                    }
                }
            }
            Atom::Pred(..) => {
                for v in clause_vars_in(&lit.atom) {
                    in_rest.insert(v);
                }
            }
        }
    }

    support.retain(|v, _| in_rest.contains(v) && eligible.contains(v));
    for v in vars {
        support.entry(*v).or_default();
    }
    support
}

fn clause_vars_in(atom: &Atom) -> HashSet<VarId> {
    let mut out = HashSet::default();
    match atom {
        Atom::Pred(_, args) => {
            for t in args {
                collect_var_set(t, &mut out);
            }
        }
        Atom::Eq(l, r) => {
            collect_var_set(l, &mut out);
            collect_var_set(r, &mut out);
        }
    }
    out
}

fn collect_var_set(t: &Term, out: &mut HashSet<VarId>) {
    match t {
        Term::Var(v) => {
            out.insert(*v);
        }
        Term::App(_, args) => {
            for a in args {
                collect_var_set(a, out);
            }
        }
    }
}

/// The constant list a rung may use for `slot` of `clause`: the rung's own list,
/// minus the split support of the variable occupying that slot.
///
/// Empty when the support covers the whole list — every value is already
/// accounted for, so this rung has nothing to contribute for that variable.
fn slot_constants(
    rung: Rung,
    slot: usize,
    vars: &[VarId],
    support: &HashMap<VarId, HashSet<SymbolId>>,
    pivots: &[SymbolId],
    domain: &[SymbolId],
) -> Vec<SymbolId> {
    let base = rung.constants(pivots, domain);
    let Some(&var) = vars.get(slot) else {
        return Vec::new();
    };
    let Some(support) = support.get(&var) else {
        return base.to_vec();
    };
    if support.is_empty() {
        return base.to_vec();
    }
    base.iter()
        .copied()
        .filter(|c| !support.contains(c))
        .collect()
}

fn generate_from_model(
    ctx: &mut GroundingContext<'_>,
    ground: &GroundSet,
    id_gen: &mut ClauseIdGen,
) -> (Vec<Clause>, usize, bool) {
    let GroundingContext {
        clauses,
        pivots,
        domain,
        bot,
        deadline,
        rung,
        cursors,
        supports,
    } = ctx;
    let mut out = Vec::new();
    let mut instances: Vec<Vec<Literal>> = Vec::new();
    let mut falsifying = 0usize;
    if !ground.has_room() {
        return (out, falsifying, true);
    }
    let index = TemplateIndex::build(&ground.abs);

    // Seeding is quadratic in the domain in the limit (variables × constants per
    // clause), so a round is capped. Reaching the cap is not a failure: the next
    // round's solver has a full set of real atoms and the falsification rule
    // takes over, which is the cheaper route from there.
    let headroom = ground.cap - ground.clauses.len();
    // A small slice per round, not a large one. The memory guard is checked once
    // per round, so the round's cap is also the most the process can allocate
    // between two checks: a cap of `cap/8` let one round take a 15 s run to
    // 13 GB and 395 s, all of it after the guard had already been passed.
    let round_cap = headroom.min(ground.cap / 64).max(1);

    let mut checked = 0usize;
    let rung_enum = Rung::from(*rung);
    let totals: Vec<usize> = clauses
        .iter()
        .enumerate()
        .map(|(i, clause)| {
            let vars = clause_vars_ordered(clause);
            let slot_lists: Vec<Vec<SymbolId>> = (0..vars.len())
                .map(|slot| slot_constants(rung_enum, slot, &vars, &supports[i], pivots, domain))
                .collect();
            rung_instance_count(rung_enum, &vars, &slot_lists)
        })
        .collect();
    for (i, clause) in clauses.iter().enumerate() {
        if !ground.has_room() {
            break;
        }
        // Time is checked every so often rather than per clause: `Instant::now`
        // is a syscall on some hosts and this is the hot loop.
        checked += 1;
        if checked.is_multiple_of(64) && Instant::now() >= *deadline {
            break;
        }
        let vars = clause_vars_ordered(clause);
        if vars.is_empty() {
            continue;
        }
        let support = &supports[i];

        // The falsification rule: bind variables so every literal is false under
        // the current model. An instance the model cannot satisfy is a strict
        // shrink of the model space, so it is the one move guaranteed to move.
        // Variables the rule leaves alone are completed with `⊥`, so the
        // instance is ground and can reach the solver.
        if let Some((mut subst, all_false)) =
            falsifying_substitution(clause, &ground.abs, &ground.solver, &index)
        {
            complete_with_bot(&vars, &mut subst, *bot);
            let lits: Vec<Literal> = clause
                .literals
                .iter()
                .map(|l| subst.apply_literal(l))
                .collect();
            // A tautological instance asserts nothing. A clause whose `⊥` image
            // is a tautology — `p(X,Y) ∨ ~p(Y,X)` collapses to exactly that — is
            // one the rule can never make progress on, and skipping it every
            // round is how the loop used to report a fixpoint.
            if !is_tautology(&lits) {
                if all_false {
                    falsifying += 1;
                }
                out.push(instantiation(id_gen, clause.id, lits));
            }
        }

        // Widen: bind the variables the current rung allows, using constants the
        // rung has not reached yet so no round repeats the last one's work.
        // Variables past the rung's depth are completed with `⊥` inside, so
        // every candidate below is a genuine ground instance.
        //
        // The candidate list per slot is the rung's own list pruned by the
        // clause's split support (see [`split_support`]): values the clause's
        // own equality literals already account for are not worth grounding the
        // rest of it at.
        let slot_lists: Vec<Vec<SymbolId>> = (0..vars.len())
            .map(|slot| slot_constants(rung_enum, slot, &vars, support, pivots, domain))
            .collect();
        rung_instances(
            clause,
            &vars,
            rung_enum,
            &slot_lists,
            &mut cursors[*rung][i],
            round_cap.saturating_sub(out.len()),
            &mut instances,
            *deadline,
            *bot,
        );
        for lits in instances.drain(..) {
            out.push(instantiation(id_gen, clause.id, lits));
        }
        if out.len() >= round_cap {
            break;
        }
    }
    // The rung is done when every clause's cursor has reached the end of its
    // constant list. A clause the loop never reached has a cursor that has not
    // moved, so the comparison is "did it move past everything" and not "is it
    // zero".
    let done = cursors[rung_enum.ordinal()]
        .iter()
        .zip(totals)
        .all(|(cursor, total)| *cursor >= total)
        || !ground.has_room();
    (out, falsifying, done)
}

fn rung_instance_count(rung: Rung, vars: &[VarId], slot_lists: &[Vec<SymbolId>]) -> usize {
    match rung {
        Rung::OneVariablePivots | Rung::OneVariableDomain => {
            slot_lists.iter().take(vars.len()).map(Vec::len).sum()
        }
        Rung::TwoVariablePivots => vars
            .iter()
            .enumerate()
            .map(|(i, _)| {
                vars.iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(j, _)| {
                        slot_lists
                            .get(i)
                            .map_or(0, Vec::len)
                            .saturating_mul(slot_lists.get(j).map_or(0, Vec::len))
                    })
                    .sum::<usize>()
            })
            .sum(),
        Rung::UniformPivots => slot_lists.first().map_or(0, |first| {
            first
                .iter()
                .filter(|constant| {
                    slot_lists
                        .iter()
                        .take(vars.len())
                        .all(|list| list.contains(constant))
                })
                .count()
        }),
        Rung::AllPivots => {
            if vars.is_empty() || slot_lists.len() < vars.len() {
                return 0;
            }
            slot_lists[..vars.len()]
                .iter()
                .fold(1usize, |total, choices| total.saturating_mul(choices.len()))
        }
    }
}

/// How much of the Herbrand expansion a rung may instantiate.
///
/// Rung 0 binds one variable to the pivot set; rung 1 binds one variable to
/// every constant in the domain; rung 2 binds two variables to the pivots, which
/// is what a transitivity or reachability step needs. Wider rungs are strictly
/// stronger, and each is only reached once the previous one has stopped finding
/// new instances, so a problem rung 0 settles never pays for rung 2.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Rung {
    OneVariablePivots,
    OneVariableDomain,
    TwoVariablePivots,
    UniformPivots,
    AllPivots,
}

const MAX_RUNGS: usize = 5;

impl Rung {
    fn constants<'a>(self, pivots: &'a [SymbolId], domain: &'a [SymbolId]) -> &'a [SymbolId] {
        match self {
            Rung::OneVariableDomain => domain,
            _ => pivots,
        }
    }
}

impl Rung {
    /// Stable ordinal, matching [`Rung::from`].
    const fn ordinal(self) -> usize {
        match self {
            Rung::OneVariablePivots => 0,
            Rung::OneVariableDomain => 1,
            Rung::TwoVariablePivots => 2,
            Rung::UniformPivots => 3,
            Rung::AllPivots => 4,
        }
    }
}

impl From<usize> for Rung {
    fn from(n: usize) -> Self {
        match n {
            0 => Rung::OneVariablePivots,
            1 => Rung::OneVariableDomain,
            2 => Rung::TwoVariablePivots,
            3 => Rung::UniformPivots,
            _ => Rung::AllPivots,
        }
    }
}

/// The instances rung `r` still owes `clause`, binding `r`'s depth of its
/// variables to constants from the rung's list at or after `cursor`.
///
/// Variables past the rung's depth are completed with `bot`, so every emitted
/// instance is ground: a rung narrower than the clause still searches a real
/// (if restricted) slice of the Herbrand expansion instead of emitting
/// partial instances the SAT solver must drop.
///
/// The cursor is per clause and per rung. A single shared cursor is wrong: the
/// first clause would consume the whole constant list and every later clause
/// would see an exhausted rung, which is what made a 56-constant domain produce
/// 72 candidates instead of thousands. `cursor` is advanced only as far as this
/// call actually got, so a round that runs out of budget resumes where it
/// stopped rather than restarting at the beginning.
#[allow(clippy::too_many_arguments)]
fn rung_instances(
    clause: &Clause,
    vars: &[VarId],
    rung: Rung,
    slot_lists: &[Vec<SymbolId>],
    cursor: &mut usize,
    budget: usize,
    out: &mut Vec<Vec<Literal>>,
    deadline: Instant,
    bot: SymbolId,
) {
    if budget == 0 {
        return;
    }
    let start = *cursor;
    let mut rank = 0usize;

    match rung {
        Rung::OneVariablePivots | Rung::OneVariableDomain => {
            for (slot, &var) in vars.iter().enumerate() {
                let Some(constants) = slot_lists.get(slot) else {
                    *cursor = 0;
                    return;
                };
                for &constant in constants {
                    if !emit_rung_assignment(
                        clause,
                        vars,
                        bot,
                        &[(var, constant)],
                        cursor,
                        &mut rank,
                        budget,
                        out,
                        deadline,
                    ) {
                        *cursor = rank;
                        return;
                    }
                }
            }
        }
        Rung::TwoVariablePivots => {
            if vars.len() < 2 || slot_lists.len() < vars.len() {
                *cursor = 0;
                return;
            }
            for (slot1, &var1) in vars.iter().enumerate() {
                for (slot2, &var2) in vars.iter().enumerate() {
                    if slot1 == slot2 {
                        continue;
                    }
                    for &c1 in &slot_lists[slot1] {
                        for &c2 in &slot_lists[slot2] {
                            if !emit_rung_assignment(
                                clause,
                                vars,
                                bot,
                                &[(var1, c1), (var2, c2)],
                                cursor,
                                &mut rank,
                                budget,
                                out,
                                deadline,
                            ) {
                                *cursor = rank;
                                return;
                            }
                        }
                    }
                }
            }
        }
        Rung::UniformPivots => {
            let Some(constants) = slot_lists.first() else {
                *cursor = 0;
                return;
            };
            for &constant in constants {
                if slot_lists.len() < vars.len()
                    || slot_lists[..vars.len()]
                        .iter()
                        .any(|list| !list.contains(&constant))
                {
                    continue;
                }
                let bindings: Vec<_> = vars.iter().map(|&var| (var, constant)).collect();
                if !emit_rung_assignment(
                    clause, vars, bot, &bindings, cursor, &mut rank, budget, out, deadline,
                ) {
                    *cursor = rank;
                    return;
                }
            }
        }
        Rung::AllPivots => {
            if slot_lists.len() < vars.len() || slot_lists.iter().any(Vec::is_empty) {
                *cursor = 0;
                return;
            }
            let total = slot_lists[..vars.len()]
                .iter()
                .fold(1usize, |n, choices| n.saturating_mul(choices.len()));
            rank = start;
            while rank < total {
                if rank.is_multiple_of(256) && Instant::now() >= deadline {
                    *cursor = rank;
                    return;
                }
                let mut remaining = rank;
                let mut bindings = Vec::with_capacity(vars.len());
                for (var, choices) in vars.iter().zip(&slot_lists[..vars.len()]).rev() {
                    let choice = remaining % choices.len();
                    remaining /= choices.len();
                    bindings.push((*var, choices[choice]));
                }
                bindings.reverse();
                if !emit_rung_assignment(
                    clause, vars, bot, &bindings, cursor, &mut rank, budget, out, deadline,
                ) {
                    *cursor = rank;
                    return;
                }
            }
        }
    }
    *cursor = rank;
}

#[allow(clippy::too_many_arguments)]
fn emit_rung_assignment(
    clause: &Clause,
    vars: &[VarId],
    bot: SymbolId,
    bindings: &[(VarId, SymbolId)],
    cursor: &usize,
    rank: &mut usize,
    budget: usize,
    out: &mut Vec<Vec<Literal>>,
    deadline: Instant,
) -> bool {
    if rank.is_multiple_of(256) && Instant::now() >= deadline {
        return false;
    }
    let current = *rank;
    *rank = rank.saturating_add(1);
    if current < *cursor {
        return true;
    }
    let mut subst = Substitution::new();
    for &(var, constant) in bindings {
        subst.bind(var, Term::constant(constant));
    }
    complete_with_bot(vars, &mut subst, bot);
    push_instance(clause, subst, budget, out);
    out.len() < budget
}

fn push_instance(clause: &Clause, subst: Substitution, budget: usize, out: &mut Vec<Vec<Literal>>) {
    if out.len() >= budget {
        return;
    }
    let lits: Vec<Literal> = clause
        .literals
        .iter()
        .map(|l| subst.apply_literal(l))
        .collect();
    if is_tautology(&lits) {
        return;
    }
    out.push(lits);
}

/// A literal with every variable but one already bound to a constant.
enum Template {
    Pred {
        sym: SymbolId,
        args: Vec<Option<SymbolId>>,
        free: usize,
    },
    /// An equality with one side a constant and the other a free variable.
    /// Which side is which does not matter past construction: atoms are
    /// stored with sorted arguments, so the lookup key is canonical either
    /// way.
    Eq { other: SymbolId },
}

impl Template {
    /// Builds the template for `atom` under `sigma`, provided exactly one
    /// variable remains free. Returns it with that variable.
    fn build(atom: &Atom, sigma: &HashMap<VarId, SymbolId>) -> Option<(Self, VarId)> {
        match atom {
            Atom::Pred(sym, args) => {
                let mut out = Vec::with_capacity(args.len());
                let mut free = None;
                for (i, t) in args.iter().enumerate() {
                    match t {
                        Term::App(_, cargs) if cargs.is_empty() => out.push(constant_of(t)),
                        Term::Var(v) => match sigma.get(v) {
                            Some(c) => out.push(Some(*c)),
                            None => {
                                if free.is_some() {
                                    return None;
                                }
                                free = Some((i, *v));
                                out.push(None);
                            }
                        },
                        _ => return None,
                    }
                }
                let (free, var) = free?;
                Some((
                    Template::Pred {
                        sym: *sym,
                        args: out,
                        free,
                    },
                    var,
                ))
            }
            Atom::Eq(l, r) => {
                // A variable already bound by `sigma` stands for its constant;
                // only a still-free variable is a position the rule can move.
                // A side that is neither is not EPR-shaped and ends the
                // template: a literal with no single free variable to move is
                // one the rule cannot turn off from here.
                let side = |t: &Term| -> Option<Result<SymbolId, VarId>> {
                    match t {
                        Term::Var(v) => Some(match sigma.get(v) {
                            Some(c) => Ok(*c),
                            None => Err(*v),
                        }),
                        _ => constant_of(t).map(Ok),
                    }
                };
                match (side(l), side(r)) {
                    (Some(Err(var)), Some(Ok(other))) => Some((Template::Eq { other }, var)),
                    (Some(Ok(other)), Some(Err(var))) => Some((Template::Eq { other }, var)),
                    _ => None,
                }
            }
        }
    }
}

/// Groups the known ground atoms by shape, so choosing a constant for a
/// template's one free position costs the size of the matching bucket instead
/// of a scan of the whole atom table.
struct TemplateIndex {
    by_pred: HashMap<SymbolId, Vec<Vec<Option<SymbolId>>>>,
    eq_by_right: HashMap<SymbolId, Vec<SymbolId>>,
    eq_by_left: HashMap<SymbolId, Vec<SymbolId>>,
}

impl TemplateIndex {
    fn build(abs: &GroundAbstraction) -> Self {
        let mut by_pred: HashMap<SymbolId, Vec<Vec<Option<SymbolId>>>> = HashMap::default();
        let mut eq_by_right: HashMap<SymbolId, Vec<SymbolId>> = HashMap::default();
        let mut eq_by_left: HashMap<SymbolId, Vec<SymbolId>> = HashMap::default();
        for atom in &abs.var_to_atom {
            match atom {
                GAtom::Pred(sym, args) => {
                    by_pred
                        .entry(*sym)
                        .or_default()
                        .push(args.iter().map(|a| Some(*a)).collect());
                }
                GAtom::Eq(l, r) => {
                    eq_by_right.entry(*r).or_default().push(*l);
                    eq_by_left.entry(*l).or_default().push(*r);
                }
            }
        }
        Self {
            by_pred,
            eq_by_right,
            eq_by_left,
        }
    }

    /// Constants that, substituted into `template`'s free position, give a
    /// known atom that is *false* under the current model. Those are the values
    /// that turn a satisfied literal off.
    ///
    /// A constant whose atom the solver has never seen is deliberately absent:
    /// an unconstrained atom is not a false one, and treating it as false would
    /// hand back an instance that is merely unknown, not a counterexample.
    fn falsifying(
        &self,
        template: &Template,
        abs: &GroundAbstraction,
        solver: &Solver,
    ) -> Vec<SymbolId> {
        let mut out = Vec::new();
        match template {
            Template::Pred { sym, args, free } => {
                let Some(bucket) = self.by_pred.get(sym) else {
                    return out;
                };
                for concrete in bucket {
                    if !matches_at(concrete, args, *free) {
                        continue;
                    }
                    let Some(c) = concrete[*free] else {
                        continue;
                    };
                    let key = GAtom::Pred(*sym, concrete.iter().flatten().copied().collect());
                    if let Some(&v) = abs.atom_to_var.get(&key)
                        && solver.value(v) == Some(false)
                    {
                        out.push(c);
                    }
                }
            }
            Template::Eq { other, .. } => {
                // Atoms are stored with sorted arguments, so `other` may sit
                // on either side: partners come from both buckets. The two
                // buckets are disjoint (`c = c` is never interned), so no
                // constant is proposed twice. Which side of the *template* is
                // free does not matter for the lookup — the atom key is
                // canonical either way.
                let mut partners: Vec<SymbolId> = Vec::new();
                if let Some(bucket) = self.eq_by_right.get(other) {
                    partners.extend(bucket.iter().copied());
                }
                if let Some(bucket) = self.eq_by_left.get(other) {
                    partners.extend(bucket.iter().copied());
                }
                for c in partners {
                    let key = GAtom::eq(c, *other);
                    if let Some(&v) = abs.atom_to_var.get(&key)
                        && solver.value(v) == Some(false)
                    {
                        out.push(c);
                    }
                }
            }
        }
        out
    }
}

/// Whether a concrete argument vector matches a template whose position `free`
/// is still unconstrained.
fn matches_at(concrete: &[Option<SymbolId>], template: &[Option<SymbolId>], free: usize) -> bool {
    if concrete.len() != template.len() {
        return false;
    }
    concrete
        .iter()
        .zip(template.iter())
        .enumerate()
        .all(|(i, (c, t))| i == free || *c == *t)
}

/// Builds a substitution under which as many of `clause`'s literals as possible
/// are false in the current model.
///
/// Greedy with a bounded fixpoint: walk the literals and, whenever one is not
/// already false, bind its remaining variable to a constant that falsifies it.
/// The walk repeats while bindings still change, because binding a variable for
/// one literal can re-satisfy an earlier one.
///
/// The flag reports whether *every* literal ended up false. Such an instance is
/// the progress signal: the model that produced it cannot satisfy it, so adding
/// it forces the model to change.
fn falsifying_substitution(
    clause: &Clause,
    abs: &GroundAbstraction,
    solver: &Solver,
    index: &TemplateIndex,
) -> Option<(Substitution, bool)> {
    let mut sigma: HashMap<VarId, SymbolId> = HashMap::default();

    for _ in 0..4 {
        let mut changed = false;
        for lit in &clause.literals {
            if literal_value(lit, &sigma, abs, solver) == Some(false) {
                continue;
            }
            let Some((template, var)) = Template::build(&lit.atom, &sigma) else {
                // No single free variable to move, so this literal cannot be
                // turned off from here.
                continue;
            };
            let Some(c) = index.falsifying(&template, abs, solver).into_iter().next() else {
                continue;
            };
            sigma.insert(var, c);
            changed = true;
        }
        if !changed {
            break;
        }
    }

    // Re-verify rather than tracking it during the walk: the last pass binds
    // variables, and a binding made for a later literal can re-satisfy an
    // earlier one.
    let all_false = clause
        .literals
        .iter()
        .all(|lit| literal_value(lit, &sigma, abs, solver) == Some(false));

    if sigma.is_empty() {
        return None;
    }
    let mut subst = Substitution::new();
    for (v, c) in &sigma {
        subst.bind(*v, Term::constant(*c));
    }
    Some((subst, all_false))
}

/// Truth value of `lit` under `sigma` and the current model, or `None` if the
/// literal is not ground under `sigma` or its atom is one the solver has never
/// seen. Unknown is not false: it is reported as unknown so grounding goes on
/// looking for a constant that makes the atom genuinely false.
fn literal_value(
    lit: &Literal,
    sigma: &HashMap<VarId, SymbolId>,
    abs: &GroundAbstraction,
    solver: &Solver,
) -> Option<bool> {
    let mapped = Literal {
        positive: lit.positive,
        atom: map_term(&lit.atom, &mut |t| match t {
            Term::App(_, cargs) if cargs.is_empty() => match constant_of(t) {
                Some(c) => Term::constant(c),
                None => t.clone(),
            },
            Term::Var(v) => match sigma.get(v) {
                Some(c) => Term::constant(*c),
                None => Term::Var(*v),
            },
            other => other.clone(),
        }),
    };
    if let Atom::Eq(a, b) = &mapped.atom
        && a == b
    {
        // `c = c` holds in every model: a positive literal is true, a
        // negative one (`c != c`) is false.
        return Some(lit.positive);
    }
    let atom = GAtom::of_literal(&mapped)?;
    let &v = abs.atom_to_var.get(&atom)?;
    let val = solver.value(v)?;
    Some(if lit.positive { val } else { !val })
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum PSrc {
    Input(usize),
    Resolvent { left: usize, right: usize },
}

/// The binary propositional resolvent of two ground clauses on `lit`.
///
/// The pivot is removed from **each side separately**: `lit` from `c1` and `-lit`
/// from `c2`, and nothing else. Removing the pivot from both parents would, if
/// either parent were propositionally tautological, emit a clause that is not the
/// first-order resolvent of the two parents the citation names — with
/// `c1 = {v,-v,x}`, `c2 = {v,y}` and pivot `v` it would emit `{x,y}`, which the
/// two cited parents do not entail. The correct resolvent is
/// `(c1 \ {v}) ∪ (c2 \ {-v}) = {-v,x,y}`, a tautology, which the caller then
/// refuses. See `resolution_step_matches_its_cited_ground_parents`.
fn resolve_prop(c1: &[Pl], c2: &[Pl], lit: Pl) -> Option<Pc> {
    let mut result: Vec<Pl> = c1
        .iter()
        .copied()
        .filter(|&l| l != lit)
        .chain(c2.iter().copied().filter(|&l| l != -lit))
        .collect::<HashSet<Pl>>()
        .into_iter()
        .collect();
    result.sort_unstable();
    for &l in &result {
        if l > 0 && result.binary_search(&-l).is_ok() {
            return None;
        }
    }
    Some(result)
}

/// Why the bounded propositional BFS stopped without the empty clause.
///
/// None of the variants says anything about the problem: the extractor ran out
/// of room, ran out of clock, or the set is satisfiable and there is nothing to
/// extract. Recording *which* is what lets a diagnosis tell an
/// under-provisioned extractor from a search that is simply too slow.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BfsExhaustion {
    /// The clause cap was reached before the empty clause appeared.
    ClauseCap,
    /// The deadline was reached before the empty clause appeared.
    Deadline,
    /// Resolution reached its fixpoint without the empty clause, so the set is
    /// satisfiable and there is no refutation to extract.
    Satisfiable,
}

impl BfsExhaustion {
    fn route(self) -> &'static str {
        match self {
            BfsExhaustion::ClauseCap => "bfs_clause_cap",
            BfsExhaustion::Deadline => "bfs_deadline",
            BfsExhaustion::Satisfiable => "bfs_satisfiable",
        }
    }
}

/// Clause ceiling for [`prop_bfs_refute`]. Unit-free resolution over a large
/// ground set grows rapidly, so the BFS is capped rather than allowed to exhaust
/// memory. LRAT reconstruction is attempted first; this path remains a fallback
/// for traces it cannot handle.
const PROP_BFS_CLAUSE_CAP: usize = 400_000;

/// Bounded propositional BFS: grow the clause set by unit-free resolution until
/// the empty clause appears, recording each resolvent's parents so the result
/// lifts to first order.
///
/// [`BfsExhaustion`] on failure, so the caller can report which bound fired
/// rather than a single undifferentiated "did not find it".
fn prop_bfs_refute(
    input: &[Pc],
    cap: usize,
    deadline: Instant,
) -> Result<(Vec<Pc>, Vec<PSrc>, usize), BfsExhaustion> {
    let mut clauses: Vec<Pc> = Vec::new();
    let mut sources: Vec<PSrc> = Vec::new();
    let mut seen: HashSet<Pc> = HashSet::default();

    for (i, c) in input.iter().enumerate() {
        if seen.insert(c.clone()) {
            let is_empty = c.is_empty();
            clauses.push(c.clone());
            sources.push(PSrc::Input(i));
            if is_empty {
                let idx = clauses.len() - 1;
                return Ok((clauses, sources, idx));
            }
        }
    }

    let mut head = 0;
    let mut since_check = 0usize;
    while head < clauses.len() {
        let c_head = clauses[head].clone();
        for j in 0..head {
            let c_j = clauses[j].clone();
            for &lit in &c_head {
                if c_j.binary_search(&-lit).is_err() {
                    continue;
                }
                // Resolution is quadratic in the clause set, so the BFS is
                // bounded by a clause cap *and* the pre-pass deadline. Without
                // the deadline a large ground set that is unsatisfiable can spend
                // the whole run here, long past the point where the answer is
                // still wanted.
                since_check += 1;
                if since_check >= 4096 {
                    since_check = 0;
                    if Instant::now() >= deadline {
                        return Err(BfsExhaustion::Deadline);
                    }
                }
                let Some(resolvent) = resolve_prop(&c_head, &c_j, lit) else {
                    continue;
                };
                if seen.insert(resolvent.clone()) {
                    let is_empty = resolvent.is_empty();
                    clauses.push(resolvent);
                    sources.push(PSrc::Resolvent {
                        left: head,
                        right: j,
                    });
                    if is_empty {
                        let idx = clauses.len() - 1;
                        return Ok((clauses, sources, idx));
                    }
                    if clauses.len() > cap {
                        return Err(BfsExhaustion::ClauseCap);
                    }
                }
            }
        }
        head += 1;
    }
    Err(BfsExhaustion::Satisfiable)
}

/// Writes the asserted ground instance set to `path` as a TPTP CNF file, so it
/// can be re-decided by an independent tool. Diagnostic only
/// ([`try_epr_ground_refutation`]).
fn dump_ground_set(ground: &GroundSet, path: &str) -> std::io::Result<()> {
    use std::io::Write;
    let symbols = &ground.symbols;
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    writeln!(
        out,
        "% asserted ground instance set, {} clauses",
        ground.clauses.len()
    )?;
    for (n, g) in ground.clauses.iter().enumerate() {
        let lits: Vec<String> = g
            .clause
            .literals
            .iter()
            .map(|lit| match &lit.atom {
                mrs_core::formula::Atom::Pred(sym, args) => {
                    let a: Vec<String> = args
                        .iter()
                        .map(|t| {
                            symbols
                                .resolve(constant_of(t).expect("ground arg"))
                                .to_string()
                        })
                        .collect();
                    // TPTP spells a nullary predicate as `p`, not `p()`.
                    if a.is_empty() {
                        format!(
                            "{}{}",
                            if lit.positive { "" } else { "~" },
                            symbols.resolve(*sym)
                        )
                    } else {
                        format!(
                            "{}{}({})",
                            if lit.positive { "" } else { "~" },
                            symbols.resolve(*sym),
                            a.join(",")
                        )
                    }
                }
                mrs_core::formula::Atom::Eq(l, r) => {
                    // `~a = b` is not TPTP: `~` binds tighter than `=`, so it
                    // would parse as a term application. A negated equality is
                    // `a != b`.
                    let l = symbols.resolve(constant_of(l).expect("ground eq side"));
                    let r = symbols.resolve(constant_of(r).expect("ground eq side"));
                    if lit.positive {
                        format!("{l} = {r}")
                    } else {
                        format!("{l} != {r}")
                    }
                }
            })
            .collect();
        writeln!(
            out,
            "cnf(g{n}, plain, ({}), file('dump', 'g{n}')).",
            lits.join(" | ")
        )?;
    }
    Ok(())
}

/// Lifts a propositional refutation over ground atoms into a first-order
/// resolution proof.
///
/// Every clause in `ground` is an instance of an input clause, so a resolvent of
/// two ground clauses is a legal first-order resolvent and the parent chain
/// names a complete derivation. `None` means the bounded BFS did not reach the
/// empty clause, which says nothing about the problem — only that this proof
/// route did not produce one.
/// What the bounded extractors did, so the telemetry can say which one ran last.
///
/// The two routes fail for different reasons — one runs out of clause room, the
/// other out of clock — and a single `proof_extraction_failed` string hid that
/// from every diagnosis until now.
struct Extraction {
    result: Option<SearchResult>,
    nodes: usize,
    /// The deepest extractor that ran.
    route: &'static str,
}

/// Lifts a propositional refutation over ground atoms into a first-order
/// resolution proof.
///
/// Every clause in `ground` is an instance of an input clause, so a resolvent of
/// two ground clauses is a legal first-order resolvent and the parent chain
/// names a complete derivation. A `None` result means the bounded routes did not
/// reach the empty clause, which says nothing about the problem — only that this
/// proof route did not produce one.
/// Expand one CaDiCaL RUP step into binary resolution steps. Every generated
/// resolvent is recomputed by `resolve_prop`; unsupported propagation chains
/// fail closed.
fn expand_rup_step(
    conclusion: &[i32],
    antecedents: &[usize],
    clauses: &mut Vec<Pc>,
    sources: &mut Vec<PSrc>,
) -> Option<usize> {
    let conclusion_set: HashSet<i32> = conclusion.iter().copied().collect();
    let mut assignment: HashSet<i32> = conclusion.iter().map(|&lit| -lit).collect();
    let mut unit_clause_idx: HashMap<i32, usize> = HashMap::default();
    let mut processed = HashSet::default();
    let conflict_idx = loop {
        let mut progressed = false;
        let mut conflict = None;
        for &antecedent_idx in antecedents {
            if processed.contains(&antecedent_idx) {
                continue;
            }
            let antecedent = clauses.get(antecedent_idx)?;
            let mut satisfied = false;
            let mut unit = None;
            let mut multiple_unassigned = false;
            for &lit in antecedent {
                if assignment.contains(&lit) {
                    satisfied = true;
                    break;
                }
                if !assignment.contains(&-lit) && unit.replace(lit).is_some() {
                    multiple_unassigned = true;
                    break;
                }
            }
            if satisfied {
                processed.insert(antecedent_idx);
                continue;
            }
            if multiple_unassigned {
                continue;
            }
            let Some(unit) = unit else {
                conflict = Some(antecedent_idx);
                break;
            };

            let mut current_idx = antecedent_idx;
            let mut current = antecedent.clone();
            loop {
                let mut next = None;
                for &lit in &current {
                    if lit == unit || conclusion_set.contains(&lit) {
                        continue;
                    }
                    if let Some(&unit_idx) = unit_clause_idx.get(&-lit)
                        && let Some(resolvent) = resolve_prop(&current, &clauses[unit_idx], lit)
                    {
                        next = Some((unit_idx, resolvent));
                        break;
                    }
                }
                let Some((unit_idx, resolvent)) = next else {
                    break;
                };
                let idx = clauses.len();
                clauses.push(resolvent.clone());
                sources.push(PSrc::Resolvent {
                    left: current_idx,
                    right: unit_idx,
                });
                current_idx = idx;
                current = resolvent;
            }
            if !current
                .iter()
                .all(|&lit| lit == unit || conclusion_set.contains(&lit))
            {
                return None;
            }
            unit_clause_idx.insert(unit, current_idx);
            assignment.insert(unit);
            processed.insert(antecedent_idx);
            progressed = true;
        }
        if let Some(conflict) = conflict {
            break conflict;
        }
        if !progressed {
            return None;
        }
    };

    let mut current_idx = conflict_idx;
    let mut current = clauses.get(current_idx)?.clone();
    loop {
        let mut next = None;
        for &lit in &current {
            if conclusion_set.contains(&lit) {
                continue;
            }
            if let Some(&unit_idx) = unit_clause_idx.get(&-lit)
                && let Some(resolvent) = resolve_prop(&current, &clauses[unit_idx], lit)
            {
                next = Some((unit_idx, resolvent));
                break;
            }
        }
        let Some((unit_idx, resolvent)) = next else {
            break;
        };
        let idx = clauses.len();
        clauses.push(resolvent.clone());
        sources.push(PSrc::Resolvent {
            left: current_idx,
            right: unit_idx,
        });
        current_idx = idx;
        current = resolvent;
    }
    current
        .iter()
        .all(|lit| conclusion_set.contains(lit))
        .then_some(current_idx)
}

const MAX_LRAT_DERIVED_CLAUSES: usize = 10_000;
const MAX_LRAT_TOTAL_CLAUSES: usize = 100_000;

/// Reconstruct the bounded dependency cone of a CaDiCaL RUP trace as binary
/// resolution. Original clauses are matched position-by-position against the
/// exact ground clauses fed to the solver, so trace ids cannot miscite inputs.
fn lrat_refute(ground: &GroundSet, trace: &ProofTrace) -> Option<(Vec<Pc>, Vec<PSrc>, usize)> {
    let empty_id = trace.events.iter().find_map(|event| match event {
        ProofEvent::DerivedClause { id, clause, .. } if clause.is_empty() => Some(*id),
        _ => None,
    });
    let empty_id = empty_id?;
    let derived: HashMap<i64, (&Vec<i32>, &Vec<i64>)> = trace
        .events
        .iter()
        .filter_map(|event| match event {
            ProofEvent::DerivedClause {
                id,
                clause,
                antecedents,
                ..
            } => Some((*id, (clause, antecedents))),
            _ => None,
        })
        .collect();
    let mut needed = HashSet::default();
    let mut stack = vec![empty_id];
    needed.insert(empty_id);
    while let Some(id) = stack.pop() {
        let (_, antecedents) = derived.get(&id)?;
        for &antecedent in *antecedents {
            if derived.contains_key(&antecedent) && needed.insert(antecedent) {
                stack.push(antecedent);
            }
        }
        if needed.len() > MAX_LRAT_DERIVED_CLAUSES {
            if std::env::var("TRACE_EPR").is_ok() {
                eprintln!("[EPR] LRAT dependency cone exceeds cap: {}", needed.len());
            }
            return None;
        }
    }

    let mut clauses: Vec<Pc> = ground.clauses.iter().map(|g| g.pc.clone()).collect();
    let mut sources: Vec<PSrc> = (0..ground.clauses.len()).map(PSrc::Input).collect();
    let mut ground_by_pc: HashMap<Pc, usize> = HashMap::default();
    for (idx, clause) in clauses.iter().enumerate() {
        ground_by_pc.insert(clause.clone(), idx);
    }
    let mut id_to_idx = HashMap::default();
    for event in &trace.events {
        if let ProofEvent::OriginalClause { id, clause, .. } = event {
            let mut traced = clause.clone();
            traced.sort_unstable();
            let Some(idx) = ground_by_pc.get(&traced).copied() else {
                if std::env::var("TRACE_EPR").is_ok() {
                    eprintln!(
                        "[EPR] LRAT original mapping mismatch id={id} literals={}",
                        traced.len()
                    );
                }
                return None;
            };
            if id_to_idx.insert(*id, idx).is_some() {
                return None;
            }
        }
    }

    let mut empty_idx = None;
    for event in &trace.events {
        let ProofEvent::DerivedClause {
            id,
            clause,
            antecedents,
            witness,
            ..
        } = event
        else {
            continue;
        };
        if !needed.contains(id) {
            continue;
        }
        if *witness != 0 {
            if std::env::var("TRACE_EPR").is_ok() {
                eprintln!("[EPR] LRAT unsupported RAT witness id={id}");
            }
            return None;
        }
        let antecedent_indices: Vec<usize> = antecedents
            .iter()
            .map(|antecedent| id_to_idx.get(antecedent).copied())
            .collect::<Option<_>>()?;
        let Some(derived_idx) =
            expand_rup_step(clause, &antecedent_indices, &mut clauses, &mut sources)
        else {
            if std::env::var("TRACE_EPR").is_ok() {
                eprintln!(
                    "[EPR] LRAT RUP expansion failed id={id} antecedents={}",
                    antecedents.len()
                );
            }
            return None;
        };
        if clauses.len() > ground.clauses.len() + MAX_LRAT_TOTAL_CLAUSES
            || id_to_idx.insert(*id, derived_idx).is_some()
        {
            return None;
        }
        if *id == empty_id {
            if !clauses[derived_idx].is_empty() {
                return None;
            }
            empty_idx = Some(derived_idx);
            break;
        }
    }
    Some((clauses, sources, empty_idx?))
}

#[allow(clippy::too_many_arguments)]
fn extract_refutation(
    ground: &GroundSet,
    inputs: &[Clause],
    provenance: &[Clause],
    id_gen: &mut ClauseIdGen,
    symbols: &SymbolTable,
    start: Instant,
    budget: EprBudget,
    proof_bytes_limit: Option<usize>,
) -> Extraction {
    if let Some(trace) = &ground.trace
        && let Some(found) = lrat_refute(ground, trace)
    {
        if std::env::var("TRACE_EPR").is_ok() {
            eprintln!("[EPR] LRAT dependency cone reconstructed");
        }
        let (result, nodes) =
            lift_bfs_refutation(ground, id_gen, symbols, found, proof_bytes_limit);
        if result.is_some() {
            return Extraction {
                result,
                nodes,
                route: "lrat_lift",
            };
        }
        if std::env::var("TRACE_EPR").is_ok() {
            eprintln!("[EPR] LRAT reconstruction did not lift");
        }
    } else if std::env::var("TRACE_EPR").is_ok() {
        eprintln!("[EPR] LRAT reconstruction unavailable or out of bounds");
    }
    // BFS gets a minority of what is left: it is the fast route and worth trying
    // first, but on a large ground set it is the route that runs out.
    let bfs_budget = budget
        .timeout
        .saturating_sub(start.elapsed())
        .checked_div(3)
        .unwrap_or_default();
    let pcs: Vec<Pc> = ground.clauses.iter().map(|g| g.pc.clone()).collect();
    match prop_bfs_refute(&pcs, PROP_BFS_CLAUSE_CAP, start + bfs_budget) {
        Ok(found) => {
            let (result, nodes) =
                lift_bfs_refutation(ground, id_gen, symbols, found, proof_bytes_limit);
            // A BFS that found the empty clause but could not lift it is not a
            // refutation either, and must not be reported as one.
            let route = if result.is_some() {
                "bfs_lift"
            } else {
                "bfs_lift_incomplete"
            };
            Extraction {
                result,
                nodes,
                route,
            }
        }
        Err(exhausted) => {
            let remaining = budget.timeout.saturating_sub(start.elapsed());
            // With nothing left to give the derivation loop there is no route to
            // report but the one that just ran out.
            let route = if remaining.is_zero() {
                exhausted.route()
            } else {
                "derivation_loop"
            };
            let (result, nodes) = ground_refutation_fallback(
                ground,
                inputs,
                provenance,
                id_gen,
                symbols,
                remaining,
                proof_bytes_limit,
            );
            Extraction {
                result,
                nodes,
                route,
            }
        }
    }
}

/// Turns a propositional refutation over ground atoms into a first-order proof,
/// keeping only the steps the derivation depends on.
///
/// The SAT abstraction is a set of propositional literals: it removes false
/// reflexive disequalities, canonicalizes equality orientation, and deduplicates
/// literals. Those operations must be present in the lifted TSTP proof too;
/// otherwise a later `resolution` cites the original, unsimplified ground
/// instance and is not its exact resolvent. The input-normalization steps below
/// record equality resolution, symmetry, and condensation before that instance
/// enters the propositional derivation.
fn lift_bfs_refutation(
    ground: &GroundSet,
    id_gen: &mut ClauseIdGen,
    symbols: &SymbolTable,
    found: (Vec<Pc>, Vec<PSrc>, usize),
    proof_bytes_limit: Option<usize>,
) -> (Option<SearchResult>, usize) {
    let (clauses, sources, _empty_idx) = found;

    let mut needed_source_nodes = HashSet::default();
    let mut needed_ground_inputs = HashSet::default();
    let mut pending = vec![_empty_idx];
    while let Some(idx) = pending.pop() {
        if !needed_source_nodes.insert(idx) {
            continue;
        }
        match sources.get(idx) {
            Some(PSrc::Input(input_idx)) if *input_idx < ground.clauses.len() => {
                needed_ground_inputs.insert(*input_idx);
            }
            Some(PSrc::Resolvent { left, right })
                if *left < sources.len() && *right < sources.len() =>
            {
                pending.push(*left);
                pending.push(*right);
            }
            _ => return (None, 0),
        }
    }

    // The instantiation steps name their input clause as a parent, so the store
    // needs the clause set the pre-pass was handed — not just the original
    // provenance, which preprocessing may have replaced.
    let mut store: HashMap<ClauseId, Clause> = HashMap::default();
    for g in &ground.clauses {
        store.insert(g.clause.id, g.clause.clone());
    }
    for c in &ground.inputs {
        store.insert(c.id, c.clone());
    }
    for c in &ground.provenance {
        store.insert(c.id, c.clone());
    }

    // Two distinct clauses answering to one id make `store[&id]` resolve a
    // citation to whichever of them was inserted last, so a `resolution` node's
    // parents would not determine the clauses the step was computed from. The
    // entry point reserves the generator above the ids it is handed, so this can
    // only be a caller handing the same id to two different clauses — refuse
    // rather than emit a proof whose citations are ambiguous, and fall through
    // to the portfolio.
    let mut seen_ids: HashMap<ClauseId, &[Literal]> = HashMap::default();
    for source in ground
        .clauses
        .iter()
        .map(|g| (g.clause.id, g.clause.literals.as_slice()))
        .chain(ground.inputs.iter().map(|c| (c.id, c.literals.as_slice())))
        .chain(
            ground
                .provenance
                .iter()
                .map(|c| (c.id, c.literals.as_slice())),
        )
    {
        if let Some(existing) = seen_ids.insert(source.0, source.1)
            && existing != source.1
        {
            return (None, 0);
        }
    }

    // Input clauses first, so a derived clause's id is a fresh one and the
    // printed proof reads inputs-before-conclusions.
    let mut derived: Vec<Clause> = Vec::with_capacity(clauses.len());
    let mut id_of: Vec<Option<ClauseId>> = vec![None; clauses.len()];
    let mut empty_id = None;

    for (idx, pc) in clauses.iter().enumerate() {
        match &sources[idx] {
            PSrc::Input(i) => {
                let Some(input) = ground.clauses.get(*i) else {
                    return (None, 0);
                };
                let id = if needed_ground_inputs.contains(i) {
                    let Some(id) =
                        normalize_ground_input_for_lift(input, ground, id_gen, &mut derived)
                    else {
                        return (None, 0);
                    };
                    id
                } else {
                    input.clause.id
                };
                id_of[idx] = Some(id);
                if idx == _empty_idx && pc.is_empty() {
                    empty_id = Some(id);
                }
            }
            PSrc::Resolvent { left, right } => {
                let (Some(a), Some(b)) = (id_of[*left], id_of[*right]) else {
                    return (None, 0);
                };
                let lits: Vec<Literal> = pc
                    .iter()
                    .map(|&lit| {
                        let atom = &ground.abs.var_to_atom[lit.unsigned_abs() as usize - 1];
                        atom.to_literal(lit > 0)
                    })
                    .collect();
                let id = id_gen.next();
                derived.push(Clause::new(
                    id,
                    lits,
                    ClauseSource::Inference {
                        rule: "resolution",
                        parents: vec![a, b].into(),
                    },
                ));
                id_of[idx] = Some(id);
                if pc.is_empty() {
                    empty_id = Some(id);
                }
            }
        }
    }

    let Some(eid) = empty_id else {
        return (None, 0);
    };
    for c in &derived {
        store.insert(c.id, c.clone());
    }

    // Emit only what the refutation depends on, or a grounding that generated a
    // million instances would print a million steps.
    let mut seen: HashSet<ClauseId> = HashSet::default();
    let mut queue = vec![store[&eid].clone()];
    let mut complete: Vec<Clause> = Vec::new();
    while let Some(c) = queue.pop() {
        if !seen.insert(c.id) {
            continue;
        }
        if let ClauseSource::Inference { parents, .. } = &c.source {
            for p in parents.iter() {
                if !seen.contains(p)
                    && let Some(parent) = store.get(p)
                {
                    queue.push(parent.clone());
                }
            }
        }
        complete.push(c);
    }

    let nodes = complete.len();
    let tstp = format_tstp_with_limit(&complete, symbols, proof_bytes_limit);
    // An empty rendering means the step graph did not topologically sort: the
    // proof exists in memory but is not emittable, and an unemitted proof cannot
    // be certified. Report nothing rather than a blank one.
    if tstp.is_empty() {
        return (None, 0);
    }
    (Some(SearchResult::Refutation(eid, tstp)), nodes)
}

/// Make a ground instance's TSTP node match the set of literals that was given
/// to the SAT solver. Each simplification is a separately checkable inference;
/// if the source cannot be normalized by these supported rules, refuse the
/// LRAT lift and let the existing proof-extraction fallback run.
fn normalize_ground_input_for_lift(
    input: &GroundClause,
    ground: &GroundSet,
    id_gen: &mut ClauseIdGen,
    derived: &mut Vec<Clause>,
) -> Option<ClauseId> {
    let mut current = input.clause.clone();

    // `c != c` is false, so equality resolution removes it from a disjunction.
    // The kernel checks one negative reflexive equality per inference.
    while let Some(index) = current.literals.iter().position(GAtom::is_false) {
        let mut literals = current.literals.clone();
        literals.remove(index);
        current = lifted_normalization_step(
            id_gen,
            literals.into_vec(),
            "equality_resolution",
            current.id,
        );
        derived.push(current.clone());
    }

    // The SAT atom for equality uses a canonical (SymbolId-sorted) pair. Make
    // the same orientation explicit in the first-order proof before literals
    // are compared or factored.
    for index in 0..current.literals.len() {
        let Atom::Eq(left, right) = &current.literals[index].atom else {
            continue;
        };
        let (Some(left_symbol), Some(right_symbol)) = (constant_of(left), constant_of(right))
        else {
            return None;
        };
        if left_symbol > right_symbol {
            let mut literals = current.literals.clone();
            let Atom::Eq(left, right) = &literals[index].atom else {
                unreachable!("equality literal checked above")
            };
            literals[index].atom = Atom::eq(right.clone(), left.clone());
            current =
                lifted_normalization_step(id_gen, literals.into_vec(), "symmetry", current.id);
            derived.push(current.clone());
        }
    }

    let mut propositional_literals: Vec<Literal> = input
        .pc
        .iter()
        .map(|&literal| {
            let atom = ground
                .abs
                .var_to_atom
                .get(literal.unsigned_abs() as usize - 1)?;
            Some(atom.to_literal(literal > 0))
        })
        .collect::<Option<_>>()?;
    let current_set = canonical_ground_literal_set(&current.literals);
    let propositional_set = canonical_ground_literal_set(&propositional_literals);
    if current_set != propositional_set {
        return None;
    }

    // The propositional abstraction drops duplicate literals. `condensation`
    // is the kernel-replayable set-style inference for that operation,
    // including duplicates that arose only after grounding.
    if current.literals.len() > propositional_literals.len() {
        propositional_literals.sort_by_key(|literal| format!("{literal:?}"));
        current =
            lifted_normalization_step(id_gen, propositional_literals, "condensation", current.id);
        derived.push(current.clone());
    }

    Some(current.id)
}

fn lifted_normalization_step(
    id_gen: &mut ClauseIdGen,
    literals: Vec<Literal>,
    rule: &'static str,
    parent: ClauseId,
) -> Clause {
    Clause::new(
        id_gen.next(),
        literals,
        ClauseSource::Inference {
            rule,
            parents: vec![parent].into(),
        },
    )
}

fn canonical_ground_literal_set(literals: &[Literal]) -> Vec<Literal> {
    let mut literals = literals.to_vec();
    literals.sort_by_key(|literal| format!("{literal:?}"));
    literals.dedup();
    literals
}

/// Refutes the ground instance set with the ordinary given-clause loop and
/// returns the proof it emits.
///
/// Every clause here is ground, so this is resolution over propositions.
/// Subsumption and AVATAR splitting reduce the search space the BFS cannot
/// survive; LRS pruning is disabled below because it can discard clauses needed
/// to derive the refutation.
fn ground_refutation_fallback(
    ground: &GroundSet,
    inputs: &[Clause],
    provenance: &[Clause],
    id_gen: &mut ClauseIdGen,
    symbols: &SymbolTable,
    remaining: Duration,
    proof_bytes_limit: Option<usize>,
) -> (Option<SearchResult>, usize) {
    if remaining.is_zero() {
        return (None, 0);
    }
    let _ = PROOF_RESERVE;

    // Search the *instances only*. The input clauses are handed over as
    // provenance so the instantiation steps can name them as parents, which
    // registers them in the clause store without putting them in `unprocessed`.
    // That distinction is the whole point: the first-order inputs carry
    // universally quantified variables, and inferring over them turns a
    // propositional refutation that CaDiCaL has already certified into a search
    // over a much larger space.
    let instances: Vec<Clause> = ground.clauses.iter().map(|g| g.clause.clone()).collect();
    let mut parents: Vec<Clause> = inputs.to_vec();
    parents.extend(provenance.iter().cloned());

    let mut state = crate::state::SearchState::new_with_ml(
        instances,
        parents,
        id_gen.clone(),
        std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
        std::sync::Arc::new(symbols.clone()),
        // Matches `use_avatar: true` below: AVATAR splitting is set up in the
        // state as well as enabled in the config, so the fallback really is
        // the DPLL(T)-shaped search the comment below describes.
        true,
        None,
        false,
        crate::ClauseWeightFn::Standard,
    );
    let config = crate::SearchConfig {
        time_limit: remaining,
        ordering: crate::TermOrdering::KBO,
        literal_selection: crate::LiteralSelection::AllNegative,
        selection: crate::SelectionStrategy::SmallestFirst,
        // AVATAR on a ground clause set is a DPLL(T) search: the split atoms are
        // propositions and the SAT solver replaces the resolution derivation
        // CaDiCaL has just discarded. It is the one configuration that scales
        // with the size of the instance set, so it is the default here.
        use_avatar: true,
        // The one place in the tree where LRS is off by construction rather
        // than by tuning; see `epr_fallback_lrs_policy` for the measurement.
        lrs_policy: epr_fallback_lrs_policy(),
        proof_bytes_limit,
        ..crate::SearchConfig::default()
    };
    match crate::given_clause::search(&mut state, &config) {
        SearchResult::Refutation(id, tstp) => {
            // The derivation is rendered TSTP: one `cnf(`/`fof(` step per
            // line, plus the `% Proof` header. Count the steps so the
            // telemetry's proof-size column is real on this route too.
            let nodes = tstp
                .lines()
                .filter(|l| l.starts_with("cnf(") || l.starts_with("fof("))
                .count();
            (Some(SearchResult::Refutation(id, tstp)), nodes)
        }
        _ => (None, 0),
    }
}

/// LRS policy for the ground-derivation fallback loop. Off by default;
/// `MRS_EPR_LRS=1` restores pruning for A/B against the fix.
///
/// This loop is entered only after CaDiCaL has returned `Unsat` on the instance
/// set, so the soundness of "unsatisfiable" is already settled and the only
/// work left is turning it into a derivation. LRS exists to trade completeness
/// for memory in an *open* search, and it prices that trade in discarded
/// clauses — here the very clauses a refutation needs.
///
/// Measured on CASC-30 EPU `HWV078-1` at `176a9f9`: with LRS on, the loop
/// discarded 184 808 clauses, drained its queue, and returned `GaveUp` after
/// 1.1 s of an 18 s budget, so the pre-pass reported `proof_extraction_failed`
/// on a set it had already proven unsatisfiable. With LRS off the same run
/// refutes in 32.5 s and the strict kernel certifies all 52 857 proof nodes
/// `VerifiedGood`; the portfolio does not solve the problem at 40 s, 120 s or
/// 240 s. Memory is not the reason to prune here either — this loop's ceiling is
/// `config.time_limit = remaining`, the pass is opt-in, and the observed peak
/// for the solved case is 1097 MB.
///
/// The fail-closed shape is unchanged: anything other than a `Refutation`
/// returns `None` and falls through to the portfolio.
fn epr_fallback_lrs_policy() -> crate::LrsPolicy {
    if std::env::var("MRS_EPR_LRS").is_ok_and(|v| v != "0") {
        crate::LrsPolicy::WallClock
    } else {
        crate::LrsPolicy::Disabled
    }
}

/// Helpers shared by the two test modules.
#[cfg(test)]
#[path = "epr_ground/tests_common.rs"]
mod tests_common;

#[cfg(test)]
#[path = "epr_ground/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "epr_ground/split_tests.rs"]
mod split_tests;
