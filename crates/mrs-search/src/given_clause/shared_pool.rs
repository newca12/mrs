//! Cross-strategy shared-pool chain building, symbol/ID remapping and publication (extracted from given_clause.rs; semantics unchanged).

use super::*;

/// Builds a topologically-ordered ancestor chain for `head_id` (input
/// clauses first, `head_id` last), converting each clause to its portable
/// "legacy" representation for the cross-strategy shared pool.
///
/// Pushing the full chain (rather than just the head clause) lets a
/// receiving thread splice the entire justification into its own
/// `clause_store` with remapped IDs, so a shared clause never ends up in
/// the final extracted proof with an empty/unjustified parent list.
pub(super) fn build_shared_chain(state: &SearchState, head_id: ClauseId) -> Vec<LegacyClause> {
    let ids = extract_proof_ids(head_id, &state.clause_store);
    let proof = ids
        .iter()
        .filter_map(|id| state.clause_store.get(id))
        .map(|clause| state.term_bank.clause_to_legacy(clause))
        .collect::<Vec<_>>();
    mrs_proof::elaborate::topological_sort(&proof).unwrap_or_default()
}

pub(super) fn shared_chain_key(chain: &[LegacyClause], symbols: &mrs_core::SymbolTable) -> String {
    chain
        .iter()
        .map(|clause| format!("{}", clause.display(symbols)))
        .collect::<Vec<_>>()
        .join(" -> ")
}

pub(super) fn remap_symbol(symbol: &mut SymbolId, mapping: &[SymbolId]) -> bool {
    let Some(mapped) = mapping.get(symbol.index() as usize) else {
        return false;
    };
    *symbol = *mapped;
    true
}

pub(super) fn remap_term(term: &mut Term, mapping: &[SymbolId]) -> bool {
    match term {
        Term::Var(_) => true,
        Term::App(symbol, args) => {
            let mut valid = remap_symbol(symbol, mapping);
            for arg in args {
                valid &= remap_term(arg, mapping);
            }
            valid
        }
    }
}

pub(super) fn remap_atom(atom: &mut Atom, mapping: &[SymbolId]) -> bool {
    match atom {
        Atom::Pred(symbol, args) => {
            let mut valid = remap_symbol(symbol, mapping);
            for arg in args {
                valid &= remap_term(arg, mapping);
            }
            valid
        }
        Atom::Eq(left, right) => remap_term(left, mapping) & remap_term(right, mapping),
    }
}

pub(super) fn remap_formula(formula: &mut Formula, mapping: &[SymbolId]) -> bool {
    match formula {
        Formula::Atom(atom) => remap_atom(atom, mapping),
        Formula::Neg(inner) => remap_formula(inner, mapping),
        Formula::And(formulas) | Formula::Or(formulas) => formulas
            .iter_mut()
            .all(|formula| remap_formula(formula, mapping)),
        Formula::Implies(left, right) | Formula::Iff(left, right) => {
            remap_formula(left, mapping) & remap_formula(right, mapping)
        }
        Formula::Forall(_, body) | Formula::Exists(_, body) => remap_formula(body, mapping),
        Formula::True | Formula::False => true,
    }
}

/// Rebind every symbol in a shared legacy clause to the receiving worker's
/// symbol table. Worker-local symbol IDs cannot cross the shared-pool boundary
/// without this name-based remapping.
pub(super) fn remap_shared_clause_symbols(clause: &mut LegacyClause, mapping: &[SymbolId]) -> bool {
    let mut valid = true;
    for literal in &mut clause.literals {
        valid &= remap_atom(&mut literal.atom, mapping);
    }
    if let ClauseSource::Introduced { symbol, .. } = &mut clause.source {
        valid &= remap_symbol(symbol, mapping);
    }
    if let Some(formula) = &mut clause.formula {
        valid &= remap_formula(formula, mapping);
    }
    if let Some(witness) = &mut clause.witness {
        use mrs_core::ProofWitness;
        let mut substitution = |subst: &mut Option<mrs_core::Substitution>| {
            if let Some(subst) = subst {
                let bindings = subst
                    .iter()
                    .map(|(&var, term)| (var, term.clone()))
                    .collect::<Vec<_>>();
                for (var, mut term) in bindings {
                    valid &= remap_term(&mut term, mapping);
                    subst.bind(var, term);
                }
            }
        };
        match witness {
            ProofWitness::Resolution { unifier, .. }
            | ProofWitness::Factoring { unifier, .. }
            | ProofWitness::EqualityResolution { unifier, .. }
            | ProofWitness::EqualityFactoring { unifier, .. } => substitution(unifier),
            ProofWitness::Superposition {
                unifier, ac_match, ..
            } => {
                substitution(unifier);
                if let Some(ac_match) = ac_match {
                    let bindings = ac_match
                        .substitution
                        .iter()
                        .map(|(&var, term)| (var, term.clone()))
                        .collect::<Vec<_>>();
                    for (var, mut term) in bindings {
                        valid &= remap_term(&mut term, mapping);
                        ac_match.substitution.bind(var, term);
                    }
                }
            }
            ProofWitness::Demodulation { steps, .. } => {
                for step in steps {
                    substitution(&mut step.substitution);
                }
            }
            ProofWitness::AcNormalization { ac_symbols, .. } => {
                for symbol in ac_symbols {
                    valid &= remap_symbol(symbol, mapping);
                }
            }
            ProofWitness::Cnf {
                source_formula: Some(formula),
                ..
            } => {
                valid &= remap_formula(formula, mapping);
            }
            ProofWitness::Definition {
                symbol,
                defining_formula,
            } => {
                valid &= remap_symbol(symbol, mapping);
                if let Some(formula) = defining_formula {
                    valid &= remap_formula(formula, mapping);
                }
            }
            ProofWitness::Skolemization { symbol, .. } => valid &= remap_symbol(symbol, mapping),
            ProofWitness::SharedLemma { symbol_mapping, .. } => {
                for symbol in symbol_mapping {
                    valid &= remap_symbol(symbol, mapping);
                }
            }
            _ => {}
        }
    }
    valid
}

/// Rebind parent clause IDs when a shared proof chain is imported into a
/// receiving worker. All IDs are assigned before this runs, so forward parent
/// references are remapped just like ordinary backward references.
pub(super) fn remap_shared_clause_ids(
    clause: &mut LegacyClause,
    mapping: &HashMap<ClauseId, ClauseId>,
) {
    let remap_proof_id = |id: mrs_core::ProofNodeId| {
        mapping
            .get(&ClauseId(id.0))
            .map_or(id, |mapped| mrs_core::ProofNodeId(mapped.0))
    };
    if let Some(id) = &mut clause.proof_id {
        *id = remap_proof_id(*id);
    }
    if let Some(witness) = &mut clause.witness {
        witness.map_parent_ids(remap_proof_id);
    }
    match &mut clause.source {
        ClauseSource::Inference { parents, .. } | ClauseSource::Introduced { parents, .. } => {
            for parent in parents {
                if let Some(&mapped) = mapping.get(parent) {
                    *parent = mapped;
                }
            }
        }
        ClauseSource::Input { .. } => {}
    }
    if let Some(certificate) = &mut clause.certificate {
        match certificate {
            ClauseCertificate::AvatarComponent { split_parent, .. } => {
                if let Some(&mapped) = mapping.get(split_parent) {
                    *split_parent = mapped;
                }
            }
            ClauseCertificate::AvatarSatRefutation {
                split_nodes,
                branch_roots,
                ..
            } => {
                for id in split_nodes.iter_mut().chain(branch_roots.iter_mut()) {
                    if let Some(&mapped) = mapping.get(id) {
                        *id = mapped;
                    }
                }
            }
            ClauseCertificate::SatBackedRefutation { inputs, .. } => {
                for id in inputs.iter_mut() {
                    if let Some(&mapped) = mapping.get(id) {
                        *id = mapped;
                    }
                }
            }
            ClauseCertificate::AvatarSplit { .. }
            | ClauseCertificate::AvatarBranchRefutation { .. } => {}
        }
    }
}

/// Give imported definition symbols a fresh receiver-local name when the
/// publisher used a name already present in the receiver's symbol table and
/// the definition is incompatible with the receiver's existing definition.
///
/// Goal transformation currently emits names such as `goal_d0` independently
/// in each strategy. The ordinary symbol remapping below intentionally interns
/// names by text, so importing such a chain would otherwise merge unrelated
/// definitions. Compatible definitions retain the existing symbol to preserve
/// the search behavior; conflicting definitions get a fresh name. Updating the
/// source-index mapping before remapping the chain keeps every occurrence,
/// including `ClauseSource::Introduced`, consistent.
pub(super) fn isolate_shared_introduced_symbols(
    chain: &[LegacyClause],
    symbol_names: &[String],
    existing_names: &HashSet<String>,
    existing_definitions: &[(ClauseId, SymbolId, LegacyClause)],
    symbols: &mut mrs_core::SymbolTable,
    mapping: &mut [SymbolId],
) -> Vec<String> {
    let mut fresh_counter = 0usize;
    let mut fresh_names = Vec::new();
    loop {
        let mut renamed = false;
        for clause in chain.iter() {
            let ClauseSource::Introduced { symbol, .. } = clause.source else {
                continue;
            };
            let index = symbol.index() as usize;
            let Some(name) = symbol_names.get(index) else {
                continue;
            };
            let mapped_is_original = mapping.get(index).copied() == symbols.resolve_name(name);
            let collides = mapped_is_original
                && existing_names.contains(name)
                && !definition_matches_existing(
                    clause,
                    mapping.get(index).copied(),
                    existing_definitions,
                    mapping,
                );
            if !collides {
                continue;
            }
            let fresh_name = loop {
                let candidate = format!("{name}__shared_{fresh_counter}");
                fresh_counter += 1;
                if symbols.resolve_name(&candidate).is_none() {
                    break candidate;
                }
            };
            if let Some(mapped) = mapping.get_mut(index) {
                *mapped = symbols.intern(&fresh_name);
                fresh_names.push(fresh_name);
                renamed = true;
            }
        }
        if !renamed {
            break;
        }
    }
    fresh_names
}

pub(super) fn definition_matches_existing(
    clause: &LegacyClause,
    mapped_symbol: Option<SymbolId>,
    existing_definitions: &[(ClauseId, SymbolId, LegacyClause)],
    mapping: &[SymbolId],
) -> bool {
    let Some(mapped_symbol) = mapped_symbol else {
        return false;
    };
    let mut candidate = clause.clone();
    if !remap_shared_clause_symbols(&mut candidate, mapping) {
        return false;
    }
    existing_definitions.iter().any(|(_, symbol, existing)| {
        *symbol == mapped_symbol && definitions_equivalent(&candidate, existing)
    })
}

pub(super) fn definitions_equivalent(left: &LegacyClause, right: &LegacyClause) -> bool {
    if left.literals.len() != 1 || right.literals.len() != 1 {
        return false;
    }
    if !left.literals[0].positive || !right.literals[0].positive {
        return false;
    }
    match (&left.literals[0].atom, &right.literals[0].atom) {
        (Atom::Eq(left_l, left_r), Atom::Eq(right_l, right_r)) => {
            (left_l == right_l && left_r == right_r) || (left_l == right_r && left_r == right_l)
        }
        _ => false,
    }
}

pub(super) fn find_compatible_definition_id(
    clause: &LegacyClause,
    symbol: SymbolId,
    definitions: &[(ClauseId, SymbolId, LegacyClause)],
) -> Option<ClauseId> {
    definitions
        .iter()
        .find(|(_, known_symbol, known_clause)| {
            *known_symbol == symbol && definitions_equivalent(clause, known_clause)
        })
        .map(|(id, _, _)| *id)
}

pub(super) fn lrs_target_size(
    policy: LrsPolicy,
    iteration: u64,
    elapsed: Duration,
    time_limit: Duration,
    target_floor: usize,
) -> Option<usize> {
    let remaining_iterations = match policy {
        LrsPolicy::Disabled => return None,
        LrsPolicy::WallClock => {
            let avg_nanos = (elapsed.as_nanos() / iteration.max(1) as u128).max(1);
            let remaining_nanos = time_limit.saturating_sub(elapsed).as_nanos();
            (remaining_nanos / avg_nanos) as u64
        }
        LrsPolicy::FixedIterations { budget } => budget.saturating_sub(iteration),
    };
    Some(
        usize::try_from(remaining_iterations)
            .unwrap_or(usize::MAX)
            .max(target_floor),
    )
}

pub(super) fn should_poll_shared_pool(iteration: u64, interval: u64) -> bool {
    interval > 0 && iteration > 0 && iteration.is_multiple_of(interval)
}

pub(super) fn ready_shared_chains(
    pool: &[SharedClauseChain],
    seen: &HashSet<String>,
    epoch: u64,
) -> Vec<SharedClauseChain> {
    let mut ready = pool
        .iter()
        .filter(|entry| entry.epoch <= epoch && !seen.contains(&entry.key))
        .cloned()
        .collect::<Vec<_>>();
    ready.sort_by(|left, right| left.key.cmp(&right.key));
    ready.dedup_by(|left, right| left.key == right.key);
    ready
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SharedPublishOutcome {
    Ignored,
    PoolFull,
    Duplicate,
    Published,
}

pub(super) fn publish_shared_chain(
    state: &SearchState,
    given: &IdClause,
    iteration: u64,
    interval: u64,
) -> SharedPublishOutcome {
    if interval == 0 || !is_unit_positive_equality_id(given) || !given.avatar.is_empty() {
        return SharedPublishOutcome::Ignored;
    }
    let Some(pool_lock) = &state.shared_pool else {
        return SharedPublishOutcome::Ignored;
    };

    // Avoid constructing a full proof chain when the bounded pool is already
    // saturated. The cap is checked again after acquiring the write lock below
    // because sibling workers may publish while this worker builds its chain.
    match pool_lock.read() {
        Ok(pool) if pool.len() >= SHARED_POOL_CAP => return SharedPublishOutcome::PoolFull,
        Ok(_) => {}
        Err(_) => return SharedPublishOutcome::Ignored,
    }

    // Chain extraction, formatting, and symbol-name copying are worker-local
    // work. Keep them outside the shared write lock so other publishers and
    // importers are not blocked by proof reconstruction.
    let chain = build_shared_chain(state, given.id);
    if chain.is_empty() {
        return SharedPublishOutcome::Ignored;
    }
    let key = shared_chain_key(&chain, &state.symbols);
    let symbol_names = state.symbols.iter_names().map(str::to_owned).collect();

    let Ok(mut pool) = pool_lock.write() else {
        return SharedPublishOutcome::Ignored;
    };
    if pool.len() >= SHARED_POOL_CAP {
        return SharedPublishOutcome::PoolFull;
    }
    if pool.iter().any(|entry| entry.key == key) {
        return SharedPublishOutcome::Duplicate;
    }
    pool.push(SharedClauseChain {
        epoch: iteration / interval,
        key,
        symbol_names,
        chain,
    });
    SharedPublishOutcome::Published
}

pub(super) fn publish_shared_chain_counted(
    state: &mut SearchState,
    given: &IdClause,
    iteration: u64,
    interval: u64,
) {
    match publish_shared_chain(state, given, iteration, interval) {
        SharedPublishOutcome::Published => state.stats.shared_published += 1,
        SharedPublishOutcome::PoolFull => state.stats.shared_pool_full += 1,
        SharedPublishOutcome::Duplicate => state.stats.shared_duplicate += 1,
        SharedPublishOutcome::Ignored => {}
    }
}
