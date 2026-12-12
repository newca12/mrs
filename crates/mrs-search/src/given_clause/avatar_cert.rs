//! AVATAR branch refutation and SAT-certificate construction (extracted from given_clause.rs; semantics unchanged).

use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum AvatarBranchResult {
    Sat,
    Unsat,
    Unknown,
}

/// Add the negation of an AVATAR clause's assumptions to the SAT solver and
/// check satisfiability.
pub(super) fn avatar_refute_branch(
    state: &mut SearchState,
    cid: mrs_core::clause::ClauseId,
    avatar: &[u32],
    ordering: &crate::TermOrdering,
) -> AvatarBranchResult {
    if state.search_deadline.is_some_and(|d| Instant::now() >= d)
        || state
            .stop_flag
            .as_ref()
            .is_some_and(|f| f.load(Ordering::Relaxed))
    {
        return AvatarBranchResult::Unknown;
    }
    let sat_clause: Vec<i32> = avatar.iter().map(|&a| -(a as i32)).collect();
    state.avatar.add_sat_clause(sat_clause);

    if state.branch_empty_ids.iter().any(|existing| {
        state
            .clause_store
            .get(existing)
            .and_then(|clause| clause.certificate.as_ref())
            .is_some_and(|certificate| {
                matches!(
                    certificate,
                    ClauseCertificate::AvatarBranchRefutation { context }
                        if context == avatar
                )
            })
    }) {
        return match solve_avatar_with_budget(state) {
            mrs_cadical::SolveResult::Sat => {
                update_model(state);
                sync_active_dormant(state, ordering);
                if crate::lpo_budget_expired() {
                    return AvatarBranchResult::Unknown;
                }
                AvatarBranchResult::Sat
            }
            mrs_cadical::SolveResult::Unsat => AvatarBranchResult::Unsat,
            mrs_cadical::SolveResult::Unknown => AvatarBranchResult::Unknown,
        };
    }

    // The first-order empty clause is a branch refutation even when the SAT
    // solver still has another model.  Record every such branch; the final
    // SAT roll-up needs the complete set of excluded contexts, not only the
    // call that happened to make CaDiCaL return UNSAT.
    let mut branch_root = IdClause::new(
        state.id_gen.next(),
        Vec::<IdLiteral>::new(),
        ClauseSource::Inference {
            rule: "avatar_branch_refutation",
            parents: vec![cid].into(),
        },
    );
    branch_root.certificate = Some(ClauseCertificate::AvatarBranchRefutation {
        context: avatar.to_vec(),
    });
    state.register_clause(&branch_root);
    state.branch_empty_ids.push(branch_root.id);

    match solve_avatar_with_budget(state) {
        mrs_cadical::SolveResult::Sat => {
            update_model(state);
            sync_active_dormant(state, ordering);
            if crate::lpo_budget_expired() {
                return AvatarBranchResult::Unknown;
            }
            AvatarBranchResult::Sat
        }
        mrs_cadical::SolveResult::Unsat => AvatarBranchResult::Unsat,
        mrs_cadical::SolveResult::Unknown => AvatarBranchResult::Unknown,
    }
}

pub(super) fn avatar_certificate_parents(state: &crate::state::SearchState) -> Vec<ClauseId> {
    let mut relevant = HashSet::default();
    for &id in &state.avatar.sat_split_ids {
        if state.clause_store.contains_key(&id) {
            relevant.insert(id);
        }
    }
    for branch_root in &state.branch_empty_ids {
        for ancestor in extract_proof_ids(*branch_root, &state.clause_store) {
            if matches!(
                state.clause_store.get(&ancestor).map(|clause| &clause.source),
                Some(ClauseSource::Inference { rule, .. }) if *rule == "avatar_split_clause"
            ) {
                relevant.insert(ancestor);
            }
        }
    }
    let mut parents: Vec<_> = relevant.into_iter().collect();
    parents.sort_unstable_by_key(|id| id.0);
    parents.extend(state.branch_empty_ids.iter().copied());
    parents.dedup();
    parents
}

pub(super) fn avatar_certificate_split_ids(state: &crate::state::SearchState) -> Vec<ClauseId> {
    avatar_certificate_parents(state)
        .into_iter()
        .filter(|id| {
            matches!(
                state.clause_store.get(id).map(|clause| &clause.source),
                Some(ClauseSource::Inference { rule, .. }) if *rule == "avatar_split_clause"
            )
        })
        .collect()
}

pub(super) fn avatar_certificate_branch_ids(state: &crate::state::SearchState) -> Vec<ClauseId> {
    state.branch_empty_ids.clone()
}

pub(super) fn avatar_sat_trace(
    state: &crate::state::SearchState,
    split_nodes: &[ClauseId],
    branch_roots: &[ClauseId],
    enabled: bool,
) -> Option<AvatarSatTrace> {
    if !enabled {
        return None;
    }
    let cited_clauses = avatar_certificate_manifest(state, split_nodes, branch_roots)?;
    let clauses = state.avatar.sat_manifest.clone();
    if clauses.is_empty() {
        return None;
    }
    let mut used = vec![false; clauses.len()];
    let mut cited_indices = Vec::with_capacity(cited_clauses.len());
    for cited_clause in cited_clauses {
        let (index, _) = clauses
            .iter()
            .enumerate()
            .find(|(index, clause)| !used[*index] && **clause == cited_clause)?;
        used[index] = true;
        cited_indices.push(index);
    }
    let max_variable = clauses
        .iter()
        .flat_map(|clause| clause.iter())
        .map(|literal| literal.unsigned_abs())
        .max()
        .unwrap_or(0);
    let trace = mrs_cadical::trace_manifest(&clauses, max_variable).ok()?;
    let parsed = mrs_cadical::parse_frat_ascii(std::str::from_utf8(&trace).ok()?).ok()?;
    let original_ids = parsed
        .events
        .iter()
        .filter_map(|event| match event {
            mrs_cadical::ProofEvent::OriginalClause { id, .. } => Some(*id),
            _ => None,
        })
        .collect::<Vec<_>>();
    if original_ids.len() != clauses.len() {
        return None;
    }
    let digest = avatar_sat_trace_digest(
        "frat-lrat",
        max_variable,
        &original_ids,
        &cited_indices,
        &clauses,
        &trace,
    );
    Some(AvatarSatTrace {
        format: "frat-lrat",
        variables: max_variable,
        original_ids,
        cited_indices,
        clauses,
        trace,
        digest,
    })
}

pub(super) fn avatar_certificate_manifest(
    state: &crate::state::SearchState,
    split_nodes: &[ClauseId],
    branch_roots: &[ClauseId],
) -> Option<Vec<Vec<i32>>> {
    let mut manifest = Vec::with_capacity(split_nodes.len() + branch_roots.len());
    for split_id in split_nodes {
        let clause = state.clause_store.get(split_id)?;
        let ClauseCertificate::AvatarSplit {
            inherited,
            components,
        } = clause.certificate.as_ref()?
        else {
            return None;
        };
        let mut sat_clause = components
            .iter()
            .map(|component| component.sat_var as i32)
            .collect::<Vec<_>>();
        sat_clause.extend(inherited.iter().map(|var| -(*var as i32)));
        manifest.push(sat_clause);
    }
    for branch_id in branch_roots {
        let clause = state.clause_store.get(branch_id)?;
        let ClauseCertificate::AvatarBranchRefutation { context } = clause.certificate.as_ref()?
        else {
            return None;
        };
        manifest.push(context.iter().map(|var| -(*var as i32)).collect());
    }
    Some(manifest)
}
