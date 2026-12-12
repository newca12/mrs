//! Ground ordered/unrestricted closure computation for the bounded certifier (extracted from certified.rs; semantics unchanged).

use super::*;

/// Linear all-pairs closure. Retained as the independent reference for the
/// indexed-vs-linear equivalence unit tests; the certification path uses
/// [`closure_indexed`] for both closures.
#[cfg(test)]
pub(super) fn closure_linear(
    input: &[Clause],
    ordering: &TermOrdering,
    ordered: bool,
    id_gen: &mut ClauseIdGen,
    deadline: Instant,
) -> Result<Closure, CertificationFailure> {
    let mut clauses = Vec::new();
    let mut seen = HashSet::default();
    let mut highest_input_id = None;
    for clause in input {
        // The input normalization pass is linear but unbounded in the input
        // size, so it honors the same deadline as the pair loop below.
        if Instant::now() >= deadline {
            trace_certify(format!(
                "refuse=closure_time ordered={ordered} clauses={} inferences=0",
                clauses.len()
            ));
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        highest_input_id =
            Some(highest_input_id.map_or(clause.id, |highest: ClauseId| highest.max(clause.id)));
        let Some(normalized) = normalize_clause(clause.clone()) else {
            continue;
        };
        let key = clause_key(&normalized);
        if seen.insert(key) {
            if normalized.is_empty() {
                clauses.push(normalized);
                return Ok(Closure {
                    clauses,
                    status: ClosureStatus::Refuted,
                    inferences: 0,
                });
            }
            clauses.push(normalized);
        }
    }
    if let Some(highest) = highest_input_id
        && !id_gen.reserve_at_least(highest)
    {
        return Err(CertificationFailure::Limit("clause ID space exhausted"));
    }

    // Pin down the exact pair-generation semantics for the optimizations
    // below: pairs are (current, previous) with previous_index < index, the
    // current selection is fixed per outer iteration, and clauses derived
    // mid-iteration are appended but never revisited within the same outer
    // iteration. Borrowing `previous` instead of cloning it, hoisting the
    // current selection out of the inner loop, and checking the deadline
    // at bounded pair batches preserve this order exactly while removing one
    // full clause clone per pair.
    let mut inferences = 0;
    let mut index = 0;
    while index < clauses.len() {
        if Instant::now() >= deadline {
            trace_certify(format!(
                "refuse=closure_time ordered={ordered} clauses={} inferences={inferences}",
                clauses.len()
            ));
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        let current = clauses[index].clone();
        let current_selection = if ordered {
            selected_literals(&current, ordering)
        } else {
            all_literal_indices(&current)
        };
        for previous_index in 0..index {
            // Same per-pair deadline discipline as `closure_wave_range`: the
            // outer check bounds one position, not the `0..index` scan inside
            // it. The two closures are compared against each other, so they
            // have to give up at the same granularity.
            if Instant::now() >= deadline {
                trace_certify(format!(
                    "refuse=closure_time ordered={ordered} clauses={} inferences={inferences} pos={index}",
                    clauses.len()
                ));
                return Err(CertificationFailure::Limit(
                    "certification time limit exceeded",
                ));
            }
            // Scope the borrow so it ends before any push below.
            let derived_batch = {
                let mut derived_batch = Vec::new();
                let previous = &clauses[previous_index];
                let previous_selection = if ordered {
                    selected_literals(previous, ordering)
                } else {
                    all_literal_indices(previous)
                };
                let result = resolve_ground_pair_with(
                    &current,
                    previous,
                    &current_selection,
                    &previous_selection,
                    id_gen,
                    deadline,
                    |derived| {
                        derived_batch.push(derived);
                        ControlFlow::Continue(())
                    },
                );
                if result.is_break() && Instant::now() >= deadline {
                    return Err(CertificationFailure::Limit(
                        "certification time limit exceeded",
                    ));
                }
                derived_batch
            };
            for derived in derived_batch {
                inferences += 1;
                if inferences > MAX_INFERENCES {
                    trace_certify(format!(
                        "refuse=inference_limit ordered={ordered} inferences={inferences}"
                    ));
                    return Err(CertificationFailure::Limit(
                        "ground inference limit exceeded",
                    ));
                }
                let Some(derived) = normalize_clause(derived) else {
                    continue;
                };
                if derived.is_empty() {
                    clauses.push(derived);
                    return Ok(Closure {
                        clauses,
                        status: ClosureStatus::Refuted,
                        inferences,
                    });
                }
                if seen.insert(clause_key(&derived)) {
                    clauses.push(derived);
                    if clauses.len() > MAX_CLAUSES {
                        trace_certify(format!(
                            "refuse=clause_limit ordered={ordered} clauses={} inferences={inferences}",
                            clauses.len()
                        ));
                        return Err(CertificationFailure::Limit("ground clause limit exceeded"));
                    }
                }
            }
        }
        index += 1;
    }
    Ok(Closure {
        clauses,
        status: ClosureStatus::Saturated,
        inferences,
    })
}

/// Indexed closure: same fixpoint as [`closure_linear`], but inference
/// partners come from a [`LiteralIndex`] over hash-consed clause twins
/// instead of an all-pairs scan. Retrieval is a superset of the exact
/// partners (recall is pinned by `tests/index_equivalence.rs`), and
/// [`resolve_ground_pair_with`] still applies the exact ground-atom check, so the
/// derived clause set is identical; only the pair-visit order may differ.
/// Partner positions are restricted to already-processed clauses via
/// `id_to_pos`, mirroring the linear `previous_index < index` scan exactly
/// (derivation order, and hence fresh id assignment, can still differ from
/// the linear run when the index over-approximates — the agreement check
/// compares statuses, and proof parents are tracked by id either way).
///
/// Equality literals bypass the [`LiteralIndex`] (whose resolution-partner
/// retrieval is predicate-only; the general engine handles equalities by
/// superposition instead) through a local exact-match map. All certified
/// inputs are ground and all `Eq` literals canonically oriented, so exact
/// matching on the legacy [`Atom`] is recall-complete here by construction.
///
/// Both the ordered and the reference closure use this implementation: the
/// linear scan provably cannot close mid-size groundings on practical
/// budgets (see the cap-sizing experiment in
/// `docs/ORDERED_INFERENCE_CERTIFICATION.md`), so keeping one side linear
/// would cap coverage at the linear side. Correlated index misses would
/// surface as agreeing false saturations and are guarded empirically by the
/// EPU canary gate (any saturation on EPU fails loudly).
pub(super) fn closure_indexed(
    input: &[Clause],
    ordering: &TermOrdering,
    ordered: bool,
    id_gen: &mut ClauseIdGen,
    deadline: Instant,
    workers: usize,
) -> Result<Closure, CertificationFailure> {
    closure_indexed_with_budget(
        input,
        ordering,
        ordered,
        id_gen,
        deadline,
        workers,
        MAX_INFERENCES,
    )
}

/// [`closure_indexed`] with an explicit inference budget.
///
/// The budget is a parameter so the "a wave cannot exceed it" invariant can be
/// tested against a closure small enough to run in a unit test; production always
/// passes [`MAX_INFERENCES`].
pub(super) fn closure_indexed_with_budget(
    input: &[Clause],
    ordering: &TermOrdering,
    ordered: bool,
    id_gen: &mut ClauseIdGen,
    deadline: Instant,
    workers: usize,
    inference_budget: u64,
) -> Result<Closure, CertificationFailure> {
    // Derived clause IDs must not collide with the input's. Two structures are
    // keyed by clause ID: `id_to_pos` here, and `LiteralIndex`'s own clause map
    // behind `get_unifiable_resolution_partners`. A collision makes a partner
    // lookup resolve to an unrelated clause instead of missing, so the closure
    // silently stops deriving partners while still reporting `Saturated`.
    //
    // The production caller happens to pass a generator that already advanced
    // past the input IDs; that is an invariant three frames away with nothing
    // enforcing it, so enforce it here instead. Comparing the ordered run
    // against the reference cannot catch this either: both production closures
    // are this function, and neither is checked against a fixpoint.
    let mut bank = TermBank::new();
    let mut index = LiteralIndex::new();
    let mut id_to_pos: StdHashMap<ClauseId, usize> = StdHashMap::new();
    // Exact-match partners for ground equality literals: (atom, polarity)
    // maps to the positions of clauses containing that literal. Keyed on
    // the legacy atom — the same value `resolve_ground_pair` compares —
    // so recall is exact for the ground canonically-oriented inputs here.
    let mut eq_index: StdHashMap<(Atom, bool), Vec<usize>> = StdHashMap::new();
    let mut clauses = Vec::new();
    let mut seen = HashSet::default();
    let mut highest_input_id = None;
    for clause in input {
        // The input normalization pass is linear but unbounded in the input
        // size, so it honors the same deadline as the pair loop below.
        if Instant::now() >= deadline {
            trace_certify(format!(
                "refuse=closure_time ordered={ordered} clauses={} inferences=0",
                clauses.len()
            ));
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        highest_input_id =
            Some(highest_input_id.map_or(clause.id, |highest: ClauseId| highest.max(clause.id)));
        let Some(normalized) = normalize_clause(clause.clone()) else {
            continue;
        };
        let key = clause_key(&normalized);
        if seen.insert(key) {
            if normalized.is_empty() {
                clauses.push(normalized);
                return Ok(Closure {
                    clauses,
                    status: ClosureStatus::Refuted,
                    inferences: 0,
                });
            }
            id_to_pos.insert(normalized.id, clauses.len());
            let twin = bank.clause_from_legacy(&normalized);
            index.insert(twin, &bank);
            for literal in &normalized.literals {
                if matches!(literal.atom, Atom::Eq(..)) {
                    eq_index
                        .entry((literal.atom.clone(), literal.positive))
                        .or_default()
                        .push(clauses.len());
                }
            }
            clauses.push(normalized);
        }
    }
    if let Some(highest) = highest_input_id
        && !id_gen.reserve_at_least(highest)
    {
        return Err(CertificationFailure::Limit("clause ID space exhausted"));
    }

    let mut inferences = 0u64;
    let mut closure_literals: usize = 0;
    for clause in &clauses {
        closure_literals = closure_literals.saturating_add(clause.literals.len());
    }
    // Wave-structured saturation. A position's partner set is fixed by the
    // clauses that existed *before* it (`partner_pos` keeps only `p < pos`),
    // and every clause derived while processing a position is appended, so it
    // lands at an index greater than any position still to be processed and can
    // never be a partner for one of them. A wave over the positions known at
    // its start therefore derives exactly what the sequential scan derives,
    // which is what makes the fan-out below a scheduling change rather than a
    // semantic one.
    let mut next_pos = 0usize;
    while next_pos < clauses.len() {
        if Instant::now() >= deadline {
            trace_certify(format!(
                "refuse=closure_time ordered={ordered} clauses={} inferences={inferences}",
                clauses.len()
            ));
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        let wave_end = clauses.len();
        let wave = run_closure_wave(
            &clauses,
            &index,
            &eq_index,
            &id_to_pos,
            ordering,
            ordered,
            next_pos,
            wave_end,
            id_gen,
            deadline,
            workers,
            inference_budget.saturating_sub(inferences),
            MAX_CLAUSE_LITERALS.saturating_sub(closure_literals),
        )?;
        inferences = inferences.saturating_add(wave.inferences);
        if inferences > inference_budget {
            trace_certify(format!(
                "refuse=inference_limit ordered={ordered} inferences={inferences}"
            ));
            return Err(CertificationFailure::Limit(
                "ground inference limit exceeded",
            ));
        }
        if let Some(empty) = wave.refuted {
            // Same shape as the sequential scan: the empty clause goes into
            // `clauses` so the proof store still contains it.
            clauses.extend(wave.derived);
            clauses.push(empty);
            return Ok(Closure {
                clauses,
                status: ClosureStatus::Refuted,
                inferences,
            });
        }
        // Merge in chunk order so the resulting clause sequence is a
        // deterministic function of the input, independent of scheduling.
        //
        // Interning a derived clause is proportional to its literals times
        // their arity, so on wide clauses this loop is the most expensive step
        // in the tier by a wide margin. It carries the literal cap and its own
        // deadline check for that reason: a wave that finishes in seconds can
        // still take minutes to fold in.
        for (merged, derived) in wave.derived.iter().enumerate() {
            if merged & 0xFF == 0 && Instant::now() >= deadline {
                trace_certify(format!(
                    "refuse=closure_time ordered={ordered} clauses={} inferences={inferences}",
                    clauses.len()
                ));
                return Err(CertificationFailure::Limit(
                    "certification time limit exceeded",
                ));
            }
            let derived_literals = derived.literals.len();
            if seen.insert(clause_key(derived)) {
                closure_literals = closure_literals.saturating_add(derived_literals);
                if closure_literals > MAX_CLAUSE_LITERALS {
                    trace_certify(format!(
                        "refuse=literal_limit ordered={ordered} literals={closure_literals} \
                         clauses={} inferences={inferences}",
                        clauses.len()
                    ));
                    return Err(CertificationFailure::Limit("ground literal limit exceeded"));
                }
                id_to_pos.insert(derived.id, clauses.len());
                let twin = bank.clause_from_legacy(derived);
                index.insert(twin, &bank);
                for literal in &derived.literals {
                    if matches!(literal.atom, Atom::Eq(..)) {
                        eq_index
                            .entry((literal.atom.clone(), literal.positive))
                            .or_default()
                            .push(clauses.len());
                    }
                }
                clauses.push(derived.clone());
                if clauses.len() > MAX_CLAUSES {
                    trace_certify(format!(
                        "refuse=clause_limit ordered={ordered} clauses={} inferences={inferences}",
                        clauses.len()
                    ));
                    return Err(CertificationFailure::Limit("ground clause limit exceeded"));
                }
            }
        }
        next_pos = wave_end;
    }

    Ok(Closure {
        clauses,
        status: ClosureStatus::Saturated,
        inferences,
    })
}

/// What one pass over a range of clause positions produced: the derived
/// clauses (already normalized, not yet deduplicated) plus whether an empty
/// clause turned up. Deduplication is deliberately left to the caller so that
/// the index and the seen-set are only ever mutated on the thread that owns
/// them.
#[derive(Debug)]
pub(super) struct ClosureWave {
    derived: Vec<Clause>,
    inferences: u64,
    /// The empty clause, when a worker derived one. It travels back to the
    /// owner of `clauses` because the refutation proof is rebuilt from it.
    refuted: Option<Clause>,
}

/// Run one wave over `range`, fanning contiguous chunks of positions across
/// `workers` scoped threads.
///
/// Every worker sees the same immutable snapshot: the clause array, the
/// literal index, the equality partner map and the id-to-position map are all
/// read-only here, and derived clauses are buffered rather than inserted, so no
/// worker can observe another's inferences. `id_gen` is shared through its
/// `Arc<AtomicU64>` counter, which is what keeps derived clause ids unique
/// across threads, and each worker interns into a term bank of its own.
#[allow(clippy::too_many_arguments)]
pub(super) fn run_closure_wave(
    clauses: &[Clause],
    index: &LiteralIndex,
    eq_index: &StdHashMap<(Atom, bool), Vec<usize>>,
    id_to_pos: &StdHashMap<ClauseId, usize>,
    ordering: &TermOrdering,
    ordered: bool,
    range_start: usize,
    range_end: usize,
    id_gen: &mut ClauseIdGen,
    deadline: Instant,
    workers: usize,
    inference_budget: u64,
    literal_budget: usize,
) -> Result<ClosureWave, CertificationFailure> {
    let span = range_end.saturating_sub(range_start);
    let chunks = workers.clamp(1, span.max(1)).min(span.max(1));
    let remaining_inferences = AtomicU64::new(inference_budget);
    // The budget is in literals, not clauses or inferences. Each inference can
    // derive a clause, and folding a derived clause into the index costs its
    // literals times their arity, so on the high-arity half of this division
    // (86-ary atoms, 171-literal resolvents) a clause-count cap is off by
    // three orders of magnitude. Counting literals as they are produced makes
    // the cap enforceable while the memory is being allocated.
    let remaining_literals = AtomicUsize::new(literal_budget);
    if chunks <= 1 {
        return closure_wave_range(
            clauses,
            index,
            eq_index,
            id_to_pos,
            ordering,
            ordered,
            range_start,
            range_end,
            id_gen,
            deadline,
            &remaining_inferences,
            &remaining_literals,
        );
    }

    let chunk_size = span.div_ceil(chunks);
    let bounds: Vec<(usize, usize)> = (0..chunks)
        .map(|chunk| {
            let lo = range_start + chunk * chunk_size;
            let hi = (lo + chunk_size).min(range_end);
            (lo, hi)
        })
        .filter(|(lo, hi)| lo < hi)
        .collect();

    let mut results: Vec<Result<ClosureWave, CertificationFailure>> = Vec::new();
    std::thread::scope(|scope| {
        // One result slot per chunk, in chunk order, because `derived` is
        // accumulated in this order and the certification output must not
        // depend on which worker finished first.
        let mut handles = Vec::with_capacity(bounds.len());
        for (lo, hi) in bounds {
            let mut worker_id_gen = id_gen.clone();
            let worker_budget = &remaining_inferences;
            let worker_literals = &remaining_literals;
            handles.push(
                std::thread::Builder::new()
                    .name(format!("mrs-cert-wave-{lo}"))
                    .stack_size(mrs_core::RECURSION_STACK_BYTES)
                    .spawn_scoped(scope, move || {
                        closure_wave_range(
                            clauses,
                            index,
                            eq_index,
                            id_to_pos,
                            ordering,
                            ordered,
                            lo,
                            hi,
                            &mut worker_id_gen,
                            deadline,
                            worker_budget,
                            worker_literals,
                        )
                    }),
            );
        }
        for handle in handles {
            results.push(match handle {
                Ok(handle) => handle.join().unwrap_or_else(|_| {
                    Err(CertificationFailure::Limit(
                        "certification worker thread panicked",
                    ))
                }),
                Err(error) => {
                    eprintln!(
                        "Warning: could not spawn a certification worker ({error}); \
                         certifying with fewer workers."
                    );
                    Err(CertificationFailure::Limit(
                        "could not spawn certification worker",
                    ))
                }
            });
        }
    });

    let mut derived = Vec::new();
    let mut inferences = 0u64;
    for result in results {
        let wave = result?;
        inferences = inferences.saturating_add(wave.inferences);
        derived.extend(wave.derived);
        if let Some(empty) = wave.refuted {
            return Ok(ClosureWave {
                derived,
                inferences,
                refuted: Some(empty),
            });
        }
    }
    Ok(ClosureWave {
        derived,
        inferences,
        refuted: None,
    })
}

/// Process `range_start..range_end` sequentially, appending derived clauses to a
/// local buffer.
#[allow(clippy::too_many_arguments)]
pub(super) fn closure_wave_range(
    clauses: &[Clause],
    index: &LiteralIndex,
    eq_index: &StdHashMap<(Atom, bool), Vec<usize>>,
    id_to_pos: &StdHashMap<ClauseId, usize>,
    ordering: &TermOrdering,
    ordered: bool,
    range_start: usize,
    range_end: usize,
    id_gen: &mut ClauseIdGen,
    deadline: Instant,
    remaining_inferences: &AtomicU64,
    remaining_literals: &AtomicUsize,
) -> Result<ClosureWave, CertificationFailure> {
    let mut derived: Vec<Clause> = Vec::new();
    let mut inferences = 0u64;
    // Each range owns a term bank. `clause_from_legacy` interns the terms of
    // the clauses it converts, and the index queries only *read* the bank to
    // flatten an id-term into cells, so a per-range bank yields exactly the
    // same cells as a shared one without needing interior mutability.
    let mut bank = TermBank::new();
    for pos in range_start..range_end {
        if Instant::now() >= deadline {
            trace_certify(format!(
                "refuse=closure_time ordered={ordered} clauses={} inferences={inferences}",
                clauses.len()
            ));
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        let current = &clauses[pos];
        let current_twin = bank.clause_from_legacy(current);
        let current_selection = if ordered {
            selected_literals(current, ordering)
        } else {
            all_literal_indices(current)
        };
        let mut partner_pos = Vec::new();
        for &lit_idx in &current_selection {
            // One index query per selected literal, and a high-arity atom
            // makes each of those expensive. Without a check here a single
            // position can run far past the budget: on HWV053-1 a 30 s budget
            // overran to 165 s inside this loop before the partner-level check
            // could run at all.
            if Instant::now() >= deadline {
                trace_certify(format!(
                    "refuse=closure_time ordered={ordered} clauses={} inferences={inferences}",
                    clauses.len()
                ));
                return Err(CertificationFailure::Limit(
                    "certification time limit exceeded",
                ));
            }
            if matches!(current.literals[lit_idx].atom, Atom::Eq(..)) {
                let key = (
                    current.literals[lit_idx].atom.clone(),
                    !current.literals[lit_idx].positive,
                );
                if let Some(positions) = eq_index.get(&key) {
                    partner_pos.extend(positions.iter().filter(|&&p| p < pos));
                }
                continue;
            }
            let query = &current_twin.literals[lit_idx];
            for hit in index.get_unifiable_resolution_partners(&query.atom, query.positive, &bank) {
                if let Some(&p) = id_to_pos.get(&hit.id)
                    && p < pos
                {
                    partner_pos.push(p);
                }
            }
        }
        partner_pos.sort_unstable();
        partner_pos.dedup();
        for previous_index in partner_pos {
            // The position-level deadline check above cannot bound this loop:
            // `partner_pos` holds every earlier clause that shares a selected
            // literal, so on a wide grounding a single position can own
            // thousands of pairs, and the run overshoots its budget by however
            // long the remainder takes. That is not a cosmetic overshoot — a
            // competition wall clock is enforced from outside, so the prover
            // gets killed mid-loop and reports no SZS status at all. Checking
            // per pair bounds the overshoot to one `resolve_ground_pair_with`,
            // which is itself bounded by the two selections. The inference
            // budget is a work bound rather than a time bound, so it does not
            // stand in for this.
            if Instant::now() >= deadline {
                trace_certify(format!(
                    "refuse=closure_time ordered={ordered} clauses={} inferences={inferences} pos={pos}",
                    clauses.len()
                ));
                return Err(CertificationFailure::Limit(
                    "certification time limit exceeded",
                ));
            }
            let previous = &clauses[previous_index];
            let previous_selection = if ordered {
                selected_literals(previous, ordering)
            } else {
                all_literal_indices(previous)
            };
            let mut budget_exceeded = false;
            let mut refuted = None;
            let _ = resolve_ground_pair_with(
                current,
                previous,
                &current_selection,
                &previous_selection,
                id_gen,
                deadline,
                |candidate| {
                    inferences += 1;
                    if remaining_inferences
                        .try_update(Ordering::Relaxed, Ordering::Relaxed, |remaining| {
                            remaining.checked_sub(1)
                        })
                        .is_err()
                    {
                        // The resolver visits candidates incrementally, so an
                        // over-budget batch is never materialized.
                        trace_certify(format!(
                            "refuse=inference_limit ordered={ordered} chunk={range_start}..{range_end} \
                             inferences={inferences}"
                        ));
                        budget_exceeded = true;
                        return ControlFlow::Break(());
                    }
                    let Some(derived_clause) = normalize_clause(candidate) else {
                        return ControlFlow::Continue(());
                    };
                    if derived_clause.is_empty() {
                        refuted = Some(derived_clause);
                        return ControlFlow::Break(());
                    }
                    if remaining_literals
                        .try_update(Ordering::Relaxed, Ordering::Relaxed, |remaining| {
                            remaining.checked_sub(derived_clause.literals.len())
                        })
                        .is_err()
                    {
                        trace_certify(format!(
                            "refuse=literal_limit ordered={ordered} chunk={range_start}..{range_end} \
                             derived={} clauses={}",
                            derived.len(),
                            clauses.len()
                        ));
                        budget_exceeded = true;
                        return ControlFlow::Break(());
                    }
                    derived.push(derived_clause);
                    ControlFlow::Continue(())
                },
            );
            if budget_exceeded {
                return Err(CertificationFailure::Limit(
                    "ground inference limit exceeded",
                ));
            }
            if let Some(refuted) = refuted {
                return Ok(ClosureWave {
                    derived,
                    inferences,
                    refuted: Some(refuted),
                });
            }
        }
    }
    Ok(ClosureWave {
        derived,
        inferences,
        refuted: None,
    })
}

pub(super) fn all_literal_indices(clause: &Clause) -> Vec<usize> {
    (0..clause.literals.len()).collect()
}

pub(super) fn selected_literals(clause: &Clause, ordering: &TermOrdering) -> Vec<usize> {
    let terms: Vec<_> = clause
        .literals
        .iter()
        .map(|literal| atom_term(&literal.atom))
        .collect();
    (0..terms.len())
        .filter(|&index| {
            !(0..terms.len()).any(|other| {
                other != index
                    && ordering.compare(&terms[other], &terms[index]) == TermComparison::Greater
            })
        })
        .collect()
}

pub(super) fn resolve_ground_pair_with(
    left: &Clause,
    right: &Clause,
    left_selection: &[usize],
    right_selection: &[usize],
    id_gen: &mut ClauseIdGen,
    deadline: Instant,
    mut visit: impl FnMut(Clause) -> ControlFlow<()>,
) -> ControlFlow<()> {
    let mut pairs_examined = 0usize;
    for &left_index in left_selection {
        for &right_index in right_selection {
            pairs_examined += 1;
            // Amortize clock reads while bounding deadline overrun even when
            // the literal selections have no complementary atom in common.
            if pairs_examined.is_multiple_of(256) && Instant::now() >= deadline {
                return ControlFlow::Break(());
            }
            let left_literal = &left.literals[left_index];
            let right_literal = &right.literals[right_index];
            if left_literal.positive == right_literal.positive
                || left_literal.atom != right_literal.atom
            {
                continue;
            }
            let literals = left
                .literals
                .iter()
                .enumerate()
                .filter_map(|(index, literal)| (index != left_index).then_some(literal.clone()))
                .chain(
                    right
                        .literals
                        .iter()
                        .enumerate()
                        .filter_map(|(index, literal)| {
                            (index != right_index).then_some(literal.clone())
                        }),
                )
                .collect::<Vec<_>>();
            let clause = Clause::new(
                id_gen.next(),
                literals,
                ClauseSource::Inference {
                    rule: "resolution",
                    parents: vec![left.id, right.id].into(),
                },
            );
            if let ControlFlow::Break(()) = visit(clause) {
                return ControlFlow::Break(());
            }
        }
    }
    ControlFlow::Continue(())
}

pub(super) fn normalize_clause(mut clause: Clause) -> Option<Clause> {
    clause.deduplicate();
    if clause.is_tautology() {
        return None;
    }
    clause
        .literals
        .sort_by_key(|literal| format!("{literal:?}"));
    Some(clause)
}

pub(super) fn clause_key(clause: &Clause) -> Vec<String> {
    clause
        .literals
        .iter()
        .map(|literal| format!("{literal:?}"))
        .collect()
}
