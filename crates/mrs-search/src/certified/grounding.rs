//! EPR grounding over the finite constant domain (extracted from certified.rs; semantics unchanged).

use super::*;

pub(super) struct GroundedInputs {
    pub(super) clauses: Vec<Clause>,
    pub(super) originals: Vec<Clause>,
    /// Constant -> class representative, as computed by the equality
    /// expansion. Empty for a predicate-only input. Carried to the SAT tier
    /// so its model certificate interprets merged constants as one element.
    pub(super) class_representatives: Vec<(Term, Term)>,
}

/// Collect the finite constant domain of EPR clauses: fragment checks plus
/// the sorted distinct constants (or one fresh domain constant when the
/// input has none). Tier 3 reuses this to enumerate constant subsets.
pub(super) fn collect_grounding_constants(
    clauses: &[Clause],
    symbols: &mut SymbolTable,
) -> Result<Vec<SymbolId>, CertificationFailure> {
    let mut constants = Vec::new();
    let mut seen_constants = HashSet::default();
    for clause in clauses {
        if clause.formula.is_some() || !clause.avatar.is_empty() {
            return Err(CertificationFailure::Unsupported(
                "formula-level or AVATAR clause in ground certification",
            ));
        }
        for literal in &clause.literals {
            match &literal.atom {
                Atom::Pred(_, args) => {
                    for arg in args {
                        collect_epr_constants(arg, &mut constants, &mut seen_constants)?;
                    }
                }
                // Equality sides contribute constants like predicate
                // arguments; function terms inside are still rejected by
                // `collect_epr_constants`, variables contribute nothing.
                Atom::Eq(left, right) => {
                    collect_epr_constants(left, &mut constants, &mut seen_constants)?;
                    collect_epr_constants(right, &mut constants, &mut seen_constants)?;
                }
            }
        }
    }
    if constants.is_empty() {
        constants.push(symbols.fresh_symbol("$cert_domain"));
    }
    constants.sort_unstable();
    Ok(constants)
}

/// Exhaustively instantiate clauses over `constants`, refusing past
/// `instance_cap` before materializing. The estimate is exact: one output
/// per ground input clause plus the canonical instance count per variable
/// clause. The count is exact, and it must stay exact: see
/// [`instances_induce_same_clause`] for why an enumeration that dropped
/// "duplicate" instances would not be a smaller equivalent set.
pub(super) fn ground_with_constants(
    clauses: &[Clause],
    constants: &[SymbolId],
    id_gen: &mut ClauseIdGen,
    instance_cap: usize,
    literal_cap: usize,
    deadline: Instant,
) -> Result<GroundedInputs, CertificationFailure> {
    // Pass 1: arithmetic only, no allocation. Both totals are exact — the
    // instance count is `constants^vars` per clause and the literal count is
    // that times the clause's width — so an oversized grounding is refused
    // before a single clause is materialized, and the decision costs a scan of
    // the input rather than a scan of a grounding.
    //
    // This ordering is what makes the refusal free. Interleaving the check with
    // the materialization meant the run had already built most of the set when
    // it discovered it was too big: `EPS/HWV042-2` peaked at 20.8 GB on a
    // 13.3 GB allowance to report `GaveUp` about a set it should never have
    // started. Two causes, both removed here — the check is now before the work,
    // and pass 2 reserves the exact capacity (below).
    let var_counts: Vec<usize> = clauses
        .iter()
        .map(|clause| {
            let mut vars: Vec<_> = clause.free_vars().into_iter().collect();
            vars.sort_unstable();
            vars.len()
        })
        .collect();
    let mut total_instances = 0usize;
    let mut total_literals = 0usize;
    for (clause, &vars) in clauses.iter().zip(&var_counts) {
        if Instant::now() >= deadline {
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        let instances = if vars == 0 {
            1
        } else {
            let Some(instances) = constants
                .len()
                .checked_pow(u32::try_from(vars).unwrap_or(u32::MAX))
            else {
                trace_certify(format!(
                    "refuse=instance_count_overflow vars={vars} constants={}",
                    constants.len()
                ));
                return Err(CertificationFailure::Limit(
                    "ground instance count overflow",
                ));
            };
            instances
        };
        if total_instances.saturating_add(instances) > instance_cap {
            trace_certify(format!(
                "refuse=instance_limit estimated={} cap={instance_cap} vars={vars} constants={}",
                total_instances.saturating_add(instances),
                constants.len()
            ));
            return Err(CertificationFailure::Limit(
                "ground instance limit exceeded",
            ));
        }
        total_instances = total_instances.saturating_add(instances);
        let Some(added) = instances.checked_mul(clause.literals.len().max(1)) else {
            return Err(CertificationFailure::Limit("ground literal count overflow"));
        };
        if total_literals.saturating_add(added) > literal_cap {
            trace_certify(format!(
                "refuse=literal_limit estimated={} cap={literal_cap} \
                 estimated_bytes={} vars={vars} constants={} lits_per_clause={}",
                total_literals.saturating_add(added),
                (total_literals.saturating_add(added) as u64)
                    .saturating_mul(GROUND_BYTES_PER_LITERAL),
                constants.len(),
                clause.literals.len()
            ));
            return Err(CertificationFailure::Limit("ground literal limit exceeded"));
        }
        total_literals = total_literals.saturating_add(added);
    }
    if Instant::now() >= deadline {
        return Err(CertificationFailure::Limit(
            "certification time limit exceeded",
        ));
    }

    // Pass 2: materialize, with the capacity already known. Amortized growth
    // would double-and-copy a multi-gigabyte `Vec<Clause>` repeatedly, and each
    // reallocation holds the old buffer alive while the new one is built — so the
    // transient peak is a multiple of the final size, which is exactly the
    // quantity the budget above is trying to bound. Reserving makes the peak the
    // size of the result.
    let mut grounded = Vec::with_capacity(total_instances);
    for (clause, &vars) in clauses.iter().zip(&var_counts) {
        if vars == 0 {
            grounded.push(clause.clone());
            continue;
        }
        let mut vars_list: Vec<_> = clause.free_vars().into_iter().collect();
        vars_list.sort_unstable();
        let mut substitution = Substitution::new();
        instantiate_clause(
            clause,
            &vars_list,
            constants,
            0,
            &mut substitution,
            id_gen,
            &mut grounded,
            deadline,
        )?;
    }

    Ok(GroundedInputs {
        clauses: grounded,
        originals: clauses.to_vec(),
        class_representatives: Vec::new(),
    })
}

pub(super) fn collect_epr_constants(
    term: &Term,
    constants: &mut Vec<SymbolId>,
    seen: &mut HashSet<SymbolId>,
) -> Result<(), CertificationFailure> {
    let Term::App(symbol, args) = term else {
        return Ok(());
    };
    if !args.is_empty() {
        return Err(CertificationFailure::Unsupported(
            "function terms are outside the certified EPR fragment",
        ));
    }
    if seen.insert(*symbol) {
        constants.push(*symbol);
    }
    Ok(())
}

/// Do two instances of `clause` induce the same ground clause?
///
/// The grounder must materialize every *distinct induced clause*, not one
/// representative per orbit of the variable-renaming group. Those are
/// different things, and conflating them is a soundness hole rather than a
/// missed optimization: `~g(Y) | p(X,e4,Y) | p(X,e3,Y) | p(X,e2,Y) |
/// p(X,e1,Y) | ~g(X)` over four constants has sixteen distinct induced
/// clauses, but renaming `X` and `Y` shows the clause is not symmetric in
/// them, and the "sorted values" representative of the orbit of `(X,Y) =
/// (0,1)` is a *different* clause. Dropping the other six leaves a ground set
/// with fewer constraints, so a model of it need not satisfy the original —
/// and `audit_casc_proofs` rejected exactly such a model
/// (`model violates axiom clause column_surjectivity`).
///
/// Restricted variable renaming is sound for the *refutation* direction,
/// because a resolution step that uses a renamed clause has a mirror that
/// uses the representative. It is unsound for satisfiability, which is the
/// whole of the EPS division. This predicate is the cheap end of that
/// assertion and `grounding_is_complete` is the test that pins it.
#[cfg(test)]
pub(super) fn instances_induce_same_clause(
    left: &Substitution,
    right: &Substitution,
    clause: &Clause,
) -> bool {
    let mut left_literals: Vec<String> = clause
        .literals
        .iter()
        .map(|literal| format!("{:?}", left.apply_literal(literal)))
        .collect();
    let mut right_literals: Vec<String> = clause
        .literals
        .iter()
        .map(|literal| format!("{:?}", right.apply_literal(literal)))
        .collect();
    left_literals.sort();
    right_literals.sort();
    left_literals == right_literals
}

#[allow(clippy::too_many_arguments)]
pub(super) fn instantiate_clause(
    clause: &Clause,
    vars: &[mrs_core::term::VarId],
    constants: &[SymbolId],
    depth: usize,
    substitution: &mut Substitution,
    id_gen: &mut ClauseIdGen,
    output: &mut Vec<Clause>,
    deadline: Instant,
) -> Result<(), CertificationFailure> {
    if depth == vars.len() {
        // Amortized deadline check: every 4096th materialized instance.
        // Without this, multi-million-instance groundings burn unbounded
        // wall time with no fail-closed trigger (found via gate straggler
        // forensics: workers living 80+s on a 10 s budget).
        if output.len() & 0xFFF == 0 && Instant::now() >= deadline {
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        let literals = clause
            .literals
            .iter()
            .map(|literal| substitution.apply_literal(literal))
            .collect::<Vec<_>>();
        let mut grounded = Clause::new(
            id_gen.next(),
            literals,
            ClauseSource::Inference {
                rule: "instantiation",
                parents: vec![clause.id].into(),
            },
        );
        grounded.distance = clause.distance;
        output.push(grounded);
        return Ok(());
    }

    for &constant in constants {
        substitution.bind(vars[depth], Term::constant(constant));
        instantiate_clause(
            clause,
            vars,
            constants,
            depth + 1,
            substitution,
            id_gen,
            output,
            deadline,
        )?;
    }
    Ok(())
}
