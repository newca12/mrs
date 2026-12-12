//! AVATAR split/component, SAT-backed (FRAT/LRAT) and case-split replay (extracted from lib.rs; semantics unchanged).

use super::*;

pub(super) fn verify_split_component(
    parents: &[Formula],
    conclusion: &Formula,
    split_parent: Option<usize>,
    limits: VerificationLimits,
) -> Result<BranchContext, KernelVerdict> {
    if parents.len() != 1 {
        return Err(KernelVerdict::Rejected(
            "split_component must have one parent".into(),
        ));
    }
    let Some(parent_clause) = clause_from_formula(&parents[0], limits) else {
        return Err(KernelVerdict::Inconclusive(
            "split_component parent is not a supported clause".into(),
        ));
    };
    let Some(conclusion_clause) = clause_from_formula(conclusion, limits) else {
        return Err(KernelVerdict::Inconclusive(
            "split_component conclusion is not a supported clause".into(),
        ));
    };
    if conclusion_clause.len() != 1 {
        return Err(KernelVerdict::Rejected(
            "split_component conclusion must be a unit literal".into(),
        ));
    }
    let literal = conclusion_clause[0].clone();
    let branch_index = parent_clause
        .iter()
        .position(|parent_literal| {
            clause_alpha_equiv(
                std::slice::from_ref(parent_literal),
                std::slice::from_ref(&literal),
            )
        })
        .ok_or_else(|| {
            KernelVerdict::Rejected(
                "split_component conclusion is not a literal of its parent".into(),
            )
        })?;
    Ok(BranchContext {
        assumptions: vec![BranchAssumption {
            split_parent: split_parent.ok_or_else(|| {
                KernelVerdict::Rejected("split_component has no parent index".into())
            })?,
            branch_index,
            literal,
            sat_var: None,
        }],
        sat_context: Vec::new(),
    })
}

pub(super) fn verify_avatar_split_clause(
    parents: &[Formula],
    conclusion: &Formula,
    split_parent: Option<usize>,
    inherited_context: Option<&BranchContext>,
    annotation: Option<AvatarSplitInfo<'_>>,
    symbols: &SymbolTable,
    limits: VerificationLimits,
) -> Result<AvatarSplitContext, KernelVerdict> {
    if parents.len() != 1 {
        return Err(KernelVerdict::Rejected(
            "avatar_split_clause must have one parent".into(),
        ));
    }
    let split_parent = split_parent
        .ok_or_else(|| KernelVerdict::Rejected("avatar_split_clause has no parent index".into()))?;
    let Some(parent_formula) = clause_from_formula(&parents[0], limits) else {
        return Err(KernelVerdict::Inconclusive(
            "avatar_split_clause parent is not a supported clause".into(),
        ));
    };
    let Some(split_formula) = clause_from_formula(conclusion, limits) else {
        return Err(KernelVerdict::Inconclusive(
            "avatar_split_clause conclusion is not a supported clause".into(),
        ));
    };
    let (parent, parent_context, parent_positive) = split_avatar_markers(parent_formula, symbols)?;
    let (split, split_context, split_positive) = split_avatar_markers(split_formula, symbols)?;
    if !parent_positive.is_empty()
        || parent.len() < 2
        || !split.is_empty()
        || split_positive.len() < 2
        || split_context != parent_context
    {
        return Err(KernelVerdict::Rejected(
            "avatar_split_clause has invalid parent or split marker clauses".into(),
        ));
    }
    let Some(annotation) = annotation else {
        return Err(KernelVerdict::Inconclusive(
            "avatar_split_clause lacks explicit branch metadata".into(),
        ));
    };
    if annotation.components.len() != split_positive.len()
        || annotation.inherited.iter().any(|name| {
            let Some(var) = parse_avatar_var(name) else {
                return true;
            };
            var == 0
        })
    {
        return Err(KernelVerdict::Rejected(
            "avatar_split_clause metadata does not cover the parent clause".into(),
        ));
    }
    let mut branch_vars = vec![0; split_positive.len()];
    let mut component_literal_indices = vec![Vec::new(); split_positive.len()];
    let mut seen_indices = HashSet::new();
    for component in &annotation.components {
        if component.branch_index >= split_positive.len()
            || !seen_indices.insert(component.branch_index)
            || component.literal_indices.is_empty()
        {
            return Err(KernelVerdict::Rejected(
                "avatar_split_clause has invalid branch indices".into(),
            ));
        }
        let Some(var) = parse_avatar_var(component.sat_var) else {
            return Err(KernelVerdict::Rejected(
                "avatar_split_clause has an invalid SAT variable".into(),
            ));
        };
        if split_positive[component.branch_index] != var {
            return Err(KernelVerdict::Rejected(
                "avatar_split_clause metadata does not match its split literal".into(),
            ));
        }
        if component
            .literal_indices
            .iter()
            .any(|index| *index >= parent.len())
        {
            return Err(KernelVerdict::Rejected(
                "avatar_split_clause references an out-of-range literal".into(),
            ));
        }
        branch_vars[component.branch_index] = var;
        component_literal_indices[component.branch_index] = component.literal_indices.clone();
    }
    if branch_vars.contains(&0) {
        return Err(KernelVerdict::Rejected(
            "avatar_split_clause contains duplicate or missing branches".into(),
        ));
    }
    let mut covered = HashSet::new();
    for component in &annotation.components {
        for index in &component.literal_indices {
            if !covered.insert(*index) {
                return Err(KernelVerdict::Rejected(
                    "avatar_split_clause assigns a literal to multiple components".into(),
                ));
            }
        }
    }
    if covered.len() != parent.len() {
        return Err(KernelVerdict::Rejected(
            "avatar_split_clause does not cover every parent literal".into(),
        ));
    }
    require_disjoint_avatar_components(&parent, &component_literal_indices)?;
    let inherited_vars = annotation
        .inherited
        .iter()
        .map(|name| {
            parse_avatar_var(name).ok_or_else(|| {
                KernelVerdict::Rejected("avatar_split_clause has invalid inherited context".into())
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let inherited_assumptions = inherited_context
        .map(|context| context.assumptions.clone())
        .unwrap_or_default();
    if let Some(context) = inherited_context {
        let mut expected = context.sat_context.clone();
        normalize_avatar_vars(&mut expected);
        let mut actual = inherited_vars.clone();
        normalize_avatar_vars(&mut actual);
        if expected != actual {
            return Err(KernelVerdict::Rejected(
                "avatar_split_clause inherited context does not match its parent".into(),
            ));
        }
    } else if !inherited_vars.is_empty() {
        return Err(KernelVerdict::Rejected(
            "avatar_split_clause has inherited context without a branch parent".into(),
        ));
    }
    Ok(AvatarSplitContext {
        split_parent,
        parent_literals: parent,
        branch_vars,
        component_literal_indices,
        inherited_vars,
        inherited_assumptions,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn verify_avatar_component_clause(
    parents: &[Formula],
    conclusion: &Formula,
    split_parent: Option<usize>,
    splits: &HashMap<usize, AvatarSplitContext>,
    inherited_context: Option<&BranchContext>,
    split_parent_name: Option<&str>,
    annotation: Option<AvatarComponentInfo<'_>>,
    symbols: &SymbolTable,
    limits: VerificationLimits,
) -> Result<BranchContext, KernelVerdict> {
    if parents.len() != 1 {
        return Err(KernelVerdict::Rejected(
            "avatar_component_clause must have one parent".into(),
        ));
    }
    let split_id = split_parent.ok_or_else(|| {
        KernelVerdict::Rejected("avatar_component_clause has no parent index".into())
    })?;
    let Some(split) = splits.get(&split_id) else {
        return Err(KernelVerdict::Rejected(
            "avatar_component_clause parent is not a validated split".into(),
        ));
    };
    let Some(annotation) = annotation else {
        return Err(KernelVerdict::Inconclusive(
            "avatar_component_clause lacks explicit branch metadata".into(),
        ));
    };
    if Some(annotation.split_parent) != split_parent_name {
        return Err(KernelVerdict::Rejected(
            "avatar_component_clause cites the wrong split parent".into(),
        ));
    }
    let Some(goal_formula) = clause_from_formula(conclusion, limits) else {
        return Err(KernelVerdict::Inconclusive(
            "avatar_component_clause conclusion is not a supported clause".into(),
        ));
    };
    let (goal, goal_context, goal_positive) = split_avatar_markers(goal_formula, symbols)?;
    if !goal_positive.is_empty() {
        return Err(KernelVerdict::Rejected(
            "avatar_component_clause contains a positive SAT marker".into(),
        ));
    }
    let branch_index = annotation.branch_index;
    let Some(branch_var) = split.branch_vars.get(branch_index).copied() else {
        return Err(KernelVerdict::Rejected(
            "avatar_component_clause references an unknown branch".into(),
        ));
    };
    let mut expected_context = split.inherited_vars.clone();
    expected_context.push(branch_var);
    normalize_avatar_vars(&mut expected_context);
    // The prover condenses duplicate literals, so a component derived
    // from duplicated parent literals (e.g. COM133+1's split of
    // `[visFreeVar, visFreeVar, vtcheck]` yields a one-literal
    // `visFreeVar` component) must compare modulo condensation.
    let expected_indices = &split.component_literal_indices[branch_index];
    let expected_component = expected_indices
        .iter()
        .map(|index| split.parent_literals[*index].clone())
        .collect::<Vec<_>>();
    if split.branch_vars.get(branch_index).copied() != parse_avatar_var(annotation.sat_var)
        || normalize_avatar_vars_copy(goal_context) != expected_context
        || !clause_alpha_equiv(
            &condense_clause(&expected_component),
            &condense_clause(&goal),
        )
    {
        return Err(KernelVerdict::Rejected(
            "avatar_component_clause metadata does not match its branch".into(),
        ));
    }
    let Some(literal) = goal.first().cloned() else {
        return Err(KernelVerdict::Rejected(
            "avatar_component_clause has an empty component".into(),
        ));
    };
    if !clause_alpha_equiv(
        &condense_clause(&expected_component),
        &condense_clause(&goal),
    ) {
        return Err(KernelVerdict::Rejected(
            "avatar_component_clause does not contain its declared component".into(),
        ));
    }
    let mut assumptions = inherited_context
        .map(|context| context.assumptions.clone())
        .unwrap_or_default();
    assumptions.push(BranchAssumption {
        split_parent: split_id,
        branch_index,
        literal,
        sat_var: Some(split.branch_vars[branch_index]),
    });
    let mut sat_context = inherited_context
        .map(|context| context.sat_context.clone())
        .unwrap_or_else(|| split.inherited_vars.clone());
    sat_context.push(split.branch_vars[branch_index]);
    sat_context.sort_unstable();
    sat_context.dedup();
    Ok(BranchContext {
        assumptions,
        sat_context,
    })
}

pub(super) fn verify_avatar_branch_refutation(
    parents: &[Formula],
    conclusion: &Formula,
    parent_index: Option<usize>,
    contexts: &HashMap<usize, BranchContext>,
    annotation: Option<AvatarBranchInfo<'_>>,
    symbols: &SymbolTable,
    limits: VerificationLimits,
) -> Result<BranchContext, KernelVerdict> {
    if parents.len() != 1 || !matches!(conclusion, Formula::False) {
        return Err(KernelVerdict::Rejected(
            "avatar_branch_refutation must derive `$false` from one branch root".into(),
        ));
    }
    let parent_index = parent_index.ok_or_else(|| {
        KernelVerdict::Rejected("avatar_branch_refutation has no branch parent".into())
    })?;
    let Some(context) = contexts.get(&parent_index) else {
        return Err(KernelVerdict::Rejected(
            "avatar_branch_refutation parent has no branch context".into(),
        ));
    };
    let Some(annotation) = annotation else {
        return Err(KernelVerdict::Inconclusive(
            "avatar_branch_refutation lacks explicit SAT context".into(),
        ));
    };
    let annotated_context = annotation
        .context
        .iter()
        .map(|name| {
            parse_avatar_var(name).ok_or_else(|| {
                KernelVerdict::Rejected("avatar_branch_refutation has invalid SAT context".into())
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if normalize_avatar_vars_copy(annotated_context) != context.sat_context {
        return Err(KernelVerdict::Rejected(
            "avatar_branch_refutation SAT context does not match its branch".into(),
        ));
    }
    if formula_size(&parents[0]) > limits.max_formula_nodes {
        return Err(KernelVerdict::Inconclusive(
            "avatar_branch_refutation exceeded strict formula-size limit".into(),
        ));
    }
    let Some(parent_clause) = clause_from_formula(&parents[0], limits) else {
        return Err(KernelVerdict::Inconclusive(
            "avatar_branch_refutation parent is not a supported clause".into(),
        ));
    };
    let (ordinary, negative, positive) =
        split_avatar_markers(parent_clause, symbols).map_err(|_| {
            KernelVerdict::Rejected("avatar_branch_refutation parent has invalid markers".into())
        })?;
    if !ordinary.is_empty() || !positive.is_empty() || negative != context.sat_context {
        return Err(KernelVerdict::Rejected(
            "avatar_branch_refutation parent is not false under its SAT context".into(),
        ));
    }
    Ok(context.clone())
}

/// Tier-2 proof-size bounds for `sat_backed_refutation` (raised kernel
/// limits, scoped to this rule so the shared defaults stay conservative).
/// Sized against the small-PHP measurement (615k manifest entries, ~1.2M
/// trace events): the manifest bound covers Tier-2 grounding scale with
/// headroom, the trace-byte bound covers hex-doubled FRAT payloads, and the
/// event bound covers deletions-heavy proofs at similar scale.
pub(super) const SAT_BACKED_MAX_MANIFEST: usize = 4_000_000;
pub(super) const SAT_BACKED_MAX_TRACE_BYTES: usize = 512 * 1024 * 1024;
pub(super) const SAT_BACKED_MAX_TRACE_EVENTS: usize = 64_000_000;

/// One recomputed parent literal: polarity plus the canonical atom key.
type SatBackedLiteral = (bool, (String, Vec<String>));

/// Canonical sort key for a ground atom, mirroring the producer
/// (`certified_sat::atom_sort_key`): predicate name plus argument constant
/// names. The two implementations must agree exactly — cross-tested by the
/// end-to-end accept tests below, which fail loudly on any drift.
pub(super) fn sat_backed_atom_key(
    atom: &Atom,
    symbols: &SymbolTable,
) -> Option<(String, Vec<String>)> {
    match atom {
        Atom::Pred(predicate, args) => {
            let mut arg_names = Vec::with_capacity(args.len());
            for arg in args {
                let Term::App(symbol, inner) = arg else {
                    return None;
                };
                if !inner.is_empty() {
                    return None;
                }
                arg_names.push(symbols.resolve(*symbol).to_string());
            }
            Some((symbols.resolve(*predicate).to_string(), arg_names))
        }
        Atom::Eq(_, _) => None,
    }
}

pub(super) fn verify_sat_backed_refutation(
    node: &Node<'_>,
    dag: &Dag<'_>,
    parent_indices: &[usize],
    parents: &[Formula],
    annotation: Option<SatBackedInfo<'_>>,
    symbols: &SymbolTable,
    limits: VerificationLimits,
) -> KernelVerdict {
    if !node.is_false {
        return KernelVerdict::Rejected("sat_backed_refutation must conclude `$false`".into());
    }
    let Some(annotation) = annotation else {
        return KernelVerdict::Inconclusive("sat_backed_refutation lacks SAT metadata".into());
    };
    let Some(format) = annotation.trace_format else {
        return KernelVerdict::Inconclusive("sat_backed_refutation lacks a trace format".into());
    };
    if format != "frat-lrat" && format != "lrat" {
        return KernelVerdict::Inconclusive(format!(
            "unsupported sat-backed trace format `{format}`"
        ));
    }
    // Every cited parent must be a plain input or a kernel-validated
    // instantiation thereof (the main loop verifies each node's own rule;
    // this only restricts the shapes allowed here — no equality, no
    // rewriting, no AVATAR contexts).
    if parent_indices.is_empty() {
        return KernelVerdict::Rejected("sat_backed_refutation cites no parents".into());
    }
    for &parent_index in parent_indices {
        match dag.nodes[parent_index].rule {
            // The parents of a `sat_backed_refutation` are the ground input
            // clauses of the SAT instance. Depending on the problem those are
            // input leaves, grounding instances, equality-normalization
            // rewrites, or — for a problem with a FOF conjecture or axiom — the
            // clause the clausifier produced. Each of those nodes is verified
            // by its own verifier elsewhere in this pass (or is a leaf), so
            // accepting them here does not skip a check: what this function
            // verifies is that the FRAT trace is bound to exactly these
            // clauses. A rule that is *not* in this set would mean the cited
            // clause is not a plain input of the encoding, which is a real
            // problem worth rejecting.
            None
            | Some("instantiate")
            | Some("instantiation")
            | Some("equality_normalization")
            | Some("cnf_transformation") => {}
            Some(other) => {
                return KernelVerdict::Rejected(format!(
                    "sat_backed_refutation parent `{}` uses unsupported rule `{other}`",
                    dag.nodes[parent_index].name
                ));
            }
        }
    }
    // The annotation's input list must name exactly the cited parents:
    // otherwise the trace binding below could be checked against a
    // different clause set than the proof actually depends on.
    let parent_names: HashSet<&str> = parent_indices
        .iter()
        .map(|&parent_index| dag.nodes[parent_index].name)
        .collect();
    let input_names: HashSet<&str> = annotation.inputs.iter().copied().collect();
    if parent_names != input_names {
        return KernelVerdict::Rejected(
            "sat_backed_refutation inputs do not match its parent list".into(),
        );
    }
    // Recompute the propositional encoding from the cited parents with the
    // producer's ordering, then require set-equality with the manifest.
    let mut atom_keys: HashSet<(String, Vec<String>)> = HashSet::new();
    let mut parent_clauses: Vec<Vec<SatBackedLiteral>> = Vec::new();
    for parent in parents {
        let Some(clause) = clause_from_formula(parent, limits) else {
            return KernelVerdict::Rejected(
                "sat_backed_refutation parent is not a supported clause".into(),
            );
        };
        if clause.is_empty() {
            return KernelVerdict::Rejected(
                "sat_backed_refutation parent is an empty clause".into(),
            );
        }
        let mut encoded = Vec::with_capacity(clause.len());
        for literal in &clause {
            let Some(key) = sat_backed_atom_key(&literal.atom, symbols) else {
                return KernelVerdict::Rejected(
                    "sat_backed_refutation supports ground atoms only".into(),
                );
            };
            atom_keys.insert(key.clone());
            encoded.push((literal.positive, key));
        }
        parent_clauses.push(encoded);
    }
    let mut sorted_keys: Vec<(String, Vec<String>)> = atom_keys.into_iter().collect();
    sorted_keys.sort();
    let var_of: HashMap<&(String, Vec<String>), i32> = sorted_keys
        .iter()
        .enumerate()
        .map(|(index, key)| (key, index as i32 + 1))
        .collect();
    let mut parent_set = HashSet::new();
    for clause in &parent_clauses {
        let mut lits: Vec<i32> = clause
            .iter()
            .map(|(positive, key)| {
                let var = var_of[key];
                if *positive { var } else { -var }
            })
            .collect();
        lits.sort_unstable();
        parent_set.insert(lits);
    }
    // Manifest binding: cited positions must be exactly all entries, and
    // the manifest set must equal the recomputed parent set.
    if annotation.trace_clauses.len() > SAT_BACKED_MAX_MANIFEST {
        return KernelVerdict::Inconclusive(
            "sat-backed manifest exceeds the Tier-2 entry limit".into(),
        );
    }
    let expected_cited: Vec<usize> = (0..annotation.trace_clauses.len()).collect();
    if annotation.trace_cited_indices != expected_cited {
        return KernelVerdict::Rejected(
            "sat_backed_refutation must cite every manifest entry in order".into(),
        );
    }
    let mut manifest_set = HashSet::new();
    for clause in &annotation.trace_clauses {
        let mut normalized = clause.clone();
        normalized.sort_unstable();
        manifest_set.insert(normalized);
    }
    if parent_set != manifest_set {
        return KernelVerdict::Rejected(
            "sat_backed_refutation manifest does not match its parents".into(),
        );
    }
    let Some(variables) = annotation.trace_variables else {
        return KernelVerdict::Inconclusive(
            "sat_backed_refutation omits its variable bound".into(),
        );
    };
    if variables != sorted_keys.len() {
        return KernelVerdict::Rejected(
            "sat_backed_refutation variable bound does not match its atoms".into(),
        );
    }
    if variables > u32::MAX as usize {
        return KernelVerdict::Inconclusive(
            "sat_backed_refutation variable bound exceeds the supported integer range".into(),
        );
    }
    let Some(digest_text) = annotation.trace_digest else {
        return KernelVerdict::Inconclusive("sat_backed_refutation omits its digest".into());
    };
    let Some(expected_digest) = decode_hex_digest(digest_text) else {
        return KernelVerdict::Rejected(
            "sat_backed_refutation has an invalid SHA-256 digest".into(),
        );
    };
    let Some(trace_hex) = annotation.trace_bytes else {
        return KernelVerdict::Inconclusive("sat_backed_refutation omits its proof bytes".into());
    };
    if trace_hex.len() > SAT_BACKED_MAX_TRACE_BYTES.saturating_mul(2) {
        return KernelVerdict::Inconclusive(
            "sat-backed trace exceeds the Tier-2 byte limit".into(),
        );
    }
    let Some(trace) = decode_hex(trace_hex) else {
        return KernelVerdict::Rejected(
            "sat_backed_refutation has invalid hexadecimal proof bytes".into(),
        );
    };
    if annotation.trace_original_ids.is_empty() {
        return KernelVerdict::Rejected("sat_backed_refutation has no original clause IDs".into());
    }
    let actual_digest = avatar_sat_trace_digest(
        format,
        variables as u32,
        &annotation.trace_original_ids,
        &annotation.trace_cited_indices,
        &annotation.trace_clauses,
        &trace,
    );
    if actual_digest != expected_digest {
        return KernelVerdict::Rejected(
            "sat_backed_refutation digest does not match its payload".into(),
        );
    }
    let tier2_limits = VerificationLimits {
        max_nodes: SAT_BACKED_MAX_MANIFEST,
        max_avatar_steps: SAT_BACKED_MAX_TRACE_EVENTS,
        ..limits
    };
    // The replay functions return Result with the verdict as the error
    // payload; a clean replay is the only path to Certified.
    let replayed = match format {
        "frat-lrat" => replay_frat_lrat(
            &annotation.trace_clauses,
            &annotation.trace_original_ids,
            &trace,
            variables,
            tier2_limits,
        ),
        "lrat" => replay_lrat(
            &annotation.trace_clauses,
            &annotation.trace_original_ids,
            &trace,
            variables,
            tier2_limits,
        ),
        _ => Err(KernelVerdict::Inconclusive(format!(
            "unsupported sat-backed trace format `{format}`"
        ))),
    };
    match replayed {
        Ok(()) => KernelVerdict::Certified,
        Err(verdict) => verdict,
    }
}

pub(super) fn verify_avatar_sat_refutation(
    node: &Node<'_>,
    dag: &Dag<'_>,
    parent_indices: &[usize],
    contexts: &HashMap<usize, BranchContext>,
    splits: &HashMap<usize, AvatarSplitContext>,
    annotation: Option<AvatarSatInfo<'_>>,
    limits: VerificationLimits,
) -> KernelVerdict {
    if !node.is_false || parent_indices.len() < 2 {
        return KernelVerdict::Rejected(
            "avatar_sat_refutation must conclude `$false` from a split and branches".into(),
        );
    }
    let Some(annotation) = annotation else {
        return KernelVerdict::Inconclusive(
            "avatar_sat_refutation lacks explicit SAT metadata".into(),
        );
    };
    let has_trace_payload = annotation.trace_format.is_some()
        || annotation.trace_variables.is_some()
        || annotation.trace_digest.is_some()
        || !annotation.trace_original_ids.is_empty()
        || !annotation.trace_cited_indices.is_empty()
        || !annotation.trace_clauses.is_empty()
        || annotation.trace_bytes.is_some();
    let Some(split_indices) = annotation
        .split_nodes
        .iter()
        .map(|name| dag.by_name.get(name).copied())
        .collect::<Option<Vec<_>>>()
    else {
        return KernelVerdict::Rejected(
            "avatar_sat_refutation references an unknown split node".into(),
        );
    };
    let Some(branch_indices) = annotation
        .branch_roots
        .iter()
        .map(|name| dag.by_name.get(name).copied())
        .collect::<Option<Vec<_>>>()
    else {
        return KernelVerdict::Rejected(
            "avatar_sat_refutation references an unknown branch root".into(),
        );
    };
    if split_indices.is_empty() || branch_indices.is_empty() {
        return KernelVerdict::Rejected(
            "avatar_sat_refutation must cite split nodes and branch roots".into(),
        );
    }
    let parent_set: HashSet<_> = parent_indices.iter().copied().collect();
    let metadata_set: HashSet<_> = split_indices
        .iter()
        .chain(&branch_indices)
        .copied()
        .collect();
    if parent_indices.len() != metadata_set.len() || parent_set != metadata_set {
        return KernelVerdict::Rejected(
            "avatar_sat_refutation metadata does not match its parent list".into(),
        );
    }

    let mut split_contexts: Vec<&AvatarSplitContext> = Vec::new();
    for split_index in &split_indices {
        if dag.nodes[*split_index].rule != Some("avatar_split_clause") {
            return KernelVerdict::Rejected("avatar_sat_refutation cites a non-split node".into());
        }
        let Some(split) = splits.get(split_index) else {
            return KernelVerdict::Rejected(
                "avatar_sat_refutation cites an unvalidated split".into(),
            );
        };
        split_contexts.push(split);
    }

    let split_index_set: HashSet<_> = split_indices.iter().copied().collect();
    let mut branch_context_list = Vec::new();
    let mut seen_contexts = HashSet::new();
    for branch_root in &branch_indices {
        let Some(context) = contexts.get(branch_root) else {
            return KernelVerdict::Rejected(format!(
                "avatar_sat_refutation branch `{}` has no context",
                dag.nodes[*branch_root].name
            ));
        };
        if !dag.nodes[*branch_root].is_false {
            return KernelVerdict::Rejected(
                "avatar_sat_refutation branch root is not `$false`".into(),
            );
        }
        if dag.nodes[*branch_root].rule != Some("avatar_branch_refutation") {
            return KernelVerdict::Rejected(
                "avatar_sat_refutation branch root is not an AVATAR branch refutation".into(),
            );
        }
        if context
            .assumptions
            .iter()
            .any(|assumption| !split_index_set.contains(&assumption.split_parent))
        {
            return KernelVerdict::Rejected(
                "avatar_sat_refutation branch descends from an uncited split".into(),
            );
        }
        for assumption in &context.assumptions {
            let Some(split) = splits.get(&assumption.split_parent) else {
                return KernelVerdict::Rejected(
                    "avatar_sat_refutation branch cites an unknown split context".into(),
                );
            };
            if assumption.branch_index >= split.branch_vars.len()
                || assumption.sat_var != Some(split.branch_vars[assumption.branch_index])
            {
                return KernelVerdict::Rejected(
                    "avatar_sat_refutation branch has an invalid SAT assumption".into(),
                );
            }
        }
        let mut normalized_context = context.sat_context.clone();
        normalize_avatar_vars(&mut normalized_context);
        if !seen_contexts.insert(normalized_context.clone()) {
            return KernelVerdict::Rejected(
                "avatar_sat_refutation contains a duplicate branch context".into(),
            );
        }
        branch_context_list.push(normalized_context);
    }
    if has_trace_payload
        && let Err(verdict) = verify_avatar_sat_manifest_binding(
            &annotation,
            &split_indices,
            &branch_indices,
            splits,
            contexts,
        )
    {
        return verdict;
    }
    // With a verified LRAT trace bound to this certificate's manifest, the
    // SAT instance is already proved unsatisfiable; enumeration would only
    // re-check the same fact.
    if has_trace_payload {
        if let Err(verdict) = verify_avatar_sat_trace(&annotation, limits) {
            return verdict;
        }
        return KernelVerdict::Certified;
    }
    // No stored trace: reconstruct the SAT instance from the validated
    // splits/branch contexts and check unsatisfiability with CaDiCaL.
    // Structure validation above still binds every variable to a real split
    // component, so a forged certificate cannot invent free variables.
    let mut variables = HashSet::new();
    for split in &split_contexts {
        variables.extend(split.branch_vars.iter().copied());
        variables.extend(split.inherited_vars.iter().copied());
    }
    for context in &branch_context_list {
        variables.extend(context.iter().copied());
    }
    if variables.len() > limits.max_avatar_steps {
        return KernelVerdict::Inconclusive(
            "avatar_sat_refutation exceeded strict SAT-variable limit".into(),
        );
    }
    // CaDiCaL allocates by the largest variable number, not by the number of
    // distinct names. Densify sparse certificate names before solver entry.
    let mut names: Vec<_> = variables.into_iter().collect();
    names.sort_unstable();
    let dense: HashMap<_, _> = names
        .into_iter()
        .enumerate()
        .map(|(index, name)| (name, (index + 1) as i32))
        .collect();
    let mut solver = mrs_cadical::Solver::new();
    for split in &split_contexts {
        let mut clause = Vec::with_capacity(split.branch_vars.len() + split.inherited_vars.len());
        for &var in &split.branch_vars {
            clause.push(dense[&var]);
        }
        for &var in &split.inherited_vars {
            clause.push(-dense[&var]);
        }
        solver.add_clause(&clause);
    }
    for context in &branch_context_list {
        let mut clause = Vec::with_capacity(context.len());
        for &var in context {
            clause.push(-dense[&var]);
        }
        solver.add_clause(&clause);
    }
    let result = match limits.deadline {
        Some(deadline) => solver.solve_until(deadline),
        None => solver.solve(),
    };
    match result {
        SolveResult::Unsat => KernelVerdict::Certified,
        SolveResult::Unknown => KernelVerdict::Inconclusive(
            "avatar_sat_refutation SAT verification inconclusive".into(),
        ),
        SolveResult::Sat => KernelVerdict::Rejected(
            "avatar_sat_refutation leaves a satisfiable SAT assignment unrefuted".into(),
        ),
    }
}

pub(super) fn verify_avatar_sat_manifest_binding(
    annotation: &AvatarSatInfo<'_>,
    split_indices: &[usize],
    branch_indices: &[usize],
    splits: &HashMap<usize, AvatarSplitContext>,
    contexts: &HashMap<usize, BranchContext>,
) -> Result<(), KernelVerdict> {
    let mut expected = Vec::with_capacity(split_indices.len() + branch_indices.len());
    for split_index in split_indices {
        let split = splits.get(split_index).ok_or_else(|| {
            KernelVerdict::Rejected("avatar SAT trace references an unvalidated split".into())
        })?;
        let mut clause = split
            .branch_vars
            .iter()
            .map(|variable| *variable as i32)
            .collect::<Vec<_>>();
        clause.extend(
            split
                .inherited_vars
                .iter()
                .map(|variable| -(*variable as i32)),
        );
        expected.push(clause);
    }
    for branch_index in branch_indices {
        let context = contexts.get(branch_index).ok_or_else(|| {
            KernelVerdict::Rejected("avatar SAT trace references an unknown branch".into())
        })?;
        expected.push(
            context
                .sat_context
                .iter()
                .map(|variable| -(*variable as i32))
                .collect(),
        );
    }
    if expected.len() != annotation.trace_cited_indices.len() {
        return Err(KernelVerdict::Rejected(
            "avatar SAT trace citation indices do not match cited split and branch count".into(),
        ));
    }
    let mut seen = HashSet::new();
    for (expected_clause, index) in expected.iter().zip(&annotation.trace_cited_indices) {
        if !seen.insert(*index) {
            return Err(KernelVerdict::Rejected(
                "avatar SAT trace cites one manifest clause more than once".into(),
            ));
        }
        if annotation.trace_clauses.get(*index) != Some(expected_clause) {
            return Err(KernelVerdict::Rejected(
                "avatar SAT trace citation does not match its AVATAR certificate".into(),
            ));
        }
    }
    // Uncited originals cannot become additional SAT premises. Duplicates of
    // justified clauses (and propositional tautologies) are harmless, so keep
    // compatibility with insertion-order manifests containing duplicate events.
    let normalize = |clause: &[i32]| {
        let mut clause = clause.to_vec();
        clause.sort_unstable();
        clause.dedup();
        clause
    };
    let justified: HashSet<_> = expected.iter().map(|clause| normalize(clause)).collect();
    if annotation
        .trace_clauses
        .iter()
        .any(|clause| !is_tautology_kernel(clause) && !justified.contains(&normalize(clause)))
    {
        return Err(KernelVerdict::Rejected(
            "avatar SAT trace has an unjustified original manifest clause".into(),
        ));
    }
    Ok(())
}

pub(super) fn verify_avatar_sat_trace(
    annotation: &AvatarSatInfo<'_>,
    limits: VerificationLimits,
) -> Result<(), KernelVerdict> {
    let format = annotation.trace_format.ok_or_else(|| {
        KernelVerdict::Inconclusive("avatar SAT trace metadata is incomplete".into())
    })?;
    if format != "frat-lrat" && format != "lrat" {
        return Err(KernelVerdict::Inconclusive(format!(
            "unsupported AVATAR SAT trace format `{format}`"
        )));
    }
    let variables = annotation.trace_variables.ok_or_else(|| {
        KernelVerdict::Inconclusive("avatar SAT trace omits its variable bound".into())
    })?;
    if variables > u32::MAX as usize {
        return Err(KernelVerdict::Inconclusive(
            "avatar SAT trace variable bound exceeds the supported integer range".into(),
        ));
    }
    if variables > limits.max_avatar_steps {
        return Err(KernelVerdict::Inconclusive(
            "avatar SAT trace declares too many variables".into(),
        ));
    }
    let digest_text = annotation
        .trace_digest
        .ok_or_else(|| KernelVerdict::Inconclusive("avatar SAT trace omits its digest".into()))?;
    let expected_digest = decode_hex_digest(digest_text).ok_or_else(|| {
        KernelVerdict::Rejected("avatar SAT trace has an invalid SHA-256 digest".into())
    })?;
    let trace_hex = annotation.trace_bytes.ok_or_else(|| {
        KernelVerdict::Inconclusive("avatar SAT trace omits its proof bytes".into())
    })?;
    let trace = decode_hex(trace_hex).ok_or_else(|| {
        KernelVerdict::Rejected("avatar SAT trace has invalid hexadecimal proof bytes".into())
    })?;
    if trace.len() > limits.max_clause_literals.saturating_mul(1024) {
        return Err(KernelVerdict::Inconclusive(
            "avatar SAT trace exceeds the strict byte limit".into(),
        ));
    }
    if annotation.trace_original_ids.len() != annotation.trace_clauses.len()
        || annotation.trace_original_ids.is_empty()
        || annotation.trace_cited_indices.is_empty()
    {
        return Err(KernelVerdict::Rejected(
            "avatar SAT trace clause IDs do not match its manifest".into(),
        ));
    }
    if annotation.trace_clauses.len() > limits.max_nodes {
        return Err(KernelVerdict::Inconclusive(
            "avatar SAT trace manifest exceeds the strict node limit".into(),
        ));
    }
    if annotation
        .trace_cited_indices
        .iter()
        .any(|index| *index >= annotation.trace_clauses.len())
    {
        return Err(KernelVerdict::Rejected(
            "avatar SAT trace cites an out-of-range manifest index".into(),
        ));
    }
    if annotation
        .trace_clauses
        .iter()
        .flatten()
        .any(|literal| literal == &0 || literal.unsigned_abs() as usize > variables)
    {
        return Err(KernelVerdict::Rejected(
            "avatar SAT trace manifest contains an invalid literal".into(),
        ));
    }
    let actual_digest = avatar_sat_trace_digest(
        format,
        variables as u32,
        &annotation.trace_original_ids,
        &annotation.trace_cited_indices,
        &annotation.trace_clauses,
        &trace,
    );
    if actual_digest != expected_digest {
        return Err(KernelVerdict::Rejected(
            "avatar SAT trace digest does not match its payload".into(),
        ));
    }
    match format {
        "frat-lrat" => replay_frat_lrat(
            &annotation.trace_clauses,
            &annotation.trace_original_ids,
            &trace,
            variables,
            limits,
        ),
        "lrat" => replay_lrat(
            &annotation.trace_clauses,
            &annotation.trace_original_ids,
            &trace,
            variables,
            limits,
        ),
        _ => Err(KernelVerdict::Inconclusive(format!(
            "unsupported AVATAR SAT trace format `{format}`"
        ))),
    }
}

pub(super) fn decode_hex_digest(value: &str) -> Option<[u8; 32]> {
    let bytes = decode_hex(value)?;
    bytes.try_into().ok()
}

pub(super) fn decode_hex(value: &str) -> Option<Vec<u8>> {
    if !value.len().is_multiple_of(2) {
        return None;
    }
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len() / 2);
    let (chunks, _) = bytes.as_chunks::<2>();
    for pair in chunks {
        let high = hex_digit(pair[0])?;
        let low = hex_digit(pair[1])?;
        output.push((high << 4) | low);
    }
    Some(output)
}

pub(super) fn hex_digit(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

pub(super) fn replay_frat_lrat(
    manifest: &[Vec<i32>],
    original_ids: &[i64],
    trace: &[u8],
    variables: usize,
    limits: VerificationLimits,
) -> Result<(), KernelVerdict> {
    let text = std::str::from_utf8(trace)
        .map_err(|_| KernelVerdict::Rejected("avatar SAT trace is not valid UTF-8 FRAT".into()))?;
    let mut clauses = HashMap::<i64, Vec<i32>>::new();
    let mut original_index = 0usize;
    let mut finalized_empty = false;
    let mut events = 0usize;
    let mut total_literals = 0usize;
    for (line_number, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('c') {
            continue;
        }
        events += 1;
        if events > limits.max_nodes.saturating_mul(32) {
            return Err(KernelVerdict::Inconclusive(
                "avatar SAT trace exceeds the strict event limit".into(),
            ));
        }
        let mut tokens = line.split_whitespace();
        let kind = tokens
            .next()
            .ok_or_else(|| trace_error(line_number, "missing record kind"))?;
        let id = tokens
            .next()
            .ok_or_else(|| trace_error(line_number, "missing clause ID"))?
            .parse::<i64>()
            .map_err(|_| trace_error(line_number, "invalid clause ID"))?;
        let clause = parse_trace_clause(&mut tokens, line_number, limits.max_clause_literals)?;
        total_literals = total_literals.saturating_add(clause.len());
        if total_literals > limits.max_clause_literals.saturating_mul(limits.max_nodes) {
            return Err(KernelVerdict::Inconclusive(
                "avatar SAT trace exceeds the strict literal limit".into(),
            ));
        }
        if clause
            .iter()
            .any(|literal| literal.unsigned_abs() as usize > variables)
        {
            return Err(trace_error(
                line_number,
                "trace clause uses a literal outside the declared variable bound",
            ));
        }
        match kind {
            "o" => {
                if tokens.next().is_some() {
                    return Err(trace_error(line_number, "unexpected original record data"));
                }
                let expected_id = original_ids.get(original_index).ok_or_else(|| {
                    trace_error(
                        line_number,
                        "trace has more original clauses than its manifest",
                    )
                })?;
                let expected_clause = manifest.get(original_index).ok_or_else(|| {
                    trace_error(line_number, "trace original clause index exceeds manifest")
                })?;
                if id != *expected_id || clause != *expected_clause {
                    return Err(trace_error(
                        line_number,
                        "trace original clause does not match its manifest entry",
                    ));
                }
                if id <= 0 || clauses.insert(id, clause).is_some() {
                    return Err(trace_error(line_number, "duplicate original clause ID"));
                }
                original_index += 1;
            }
            "a" => {
                let mut antecedents = Vec::new();
                if let Some(marker) = tokens.next() {
                    if marker != "l" {
                        return Err(trace_error(line_number, "expected LRAT antecedent marker"));
                    }
                    loop {
                        let token = tokens.next().ok_or_else(|| {
                            trace_error(line_number, "unterminated antecedent list")
                        })?;
                        if token == "0" {
                            break;
                        }
                        antecedents.push(token.parse::<i64>().map_err(|_| {
                            trace_error(line_number, "invalid antecedent clause ID")
                        })?);
                    }
                }
                if tokens.next().is_some()
                    || id <= 0
                    || clauses.contains_key(&id)
                    || (antecedents.is_empty() && !is_tautology_kernel(&clause))
                    || (!antecedents.is_empty()
                        && !rup_check_kernel(&clauses, &clause, &antecedents))
                {
                    return Err(trace_error(line_number, "invalid LRAT/RUP clause addition"));
                }
                clauses.insert(id, clause);
            }
            "d" => {
                if tokens.next().is_some() {
                    return Err(trace_error(line_number, "unexpected deletion record data"));
                }
                let Some(existing) = clauses.remove(&id) else {
                    return Err(trace_error(
                        line_number,
                        "deletion references an unknown clause",
                    ));
                };
                // Multiset comparison (not order-sensitive): deletion
                // records, like finalizations, may list literals in
                // CaDiCaL's internal order rather than insertion order.
                let mut expected = existing;
                let mut actual = clause;
                expected.sort_unstable();
                actual.sort_unstable();
                if expected != actual {
                    return Err(trace_error(line_number, "deletion clause does not match"));
                }
            }
            "f" => {
                // Multiset comparison (not order-sensitive): CaDiCaL
                // reports finalized clauses in internal literal order,
                // which may differ from the manifest order.
                let same = clauses.get(&id).is_some_and(|tracked| {
                    let mut expected = tracked.clone();
                    let mut actual = clause.clone();
                    expected.sort_unstable();
                    actual.sort_unstable();
                    expected == actual
                });
                if tokens.next().is_some() || !same {
                    return Err(trace_error(line_number, "invalid clause finalization"));
                }
                finalized_empty |= clause.is_empty();
            }
            _ => return Err(trace_error(line_number, "unsupported FRAT record")),
        }
    }
    if original_index != manifest.len() {
        return Err(KernelVerdict::Rejected(
            "SAT trace does not contain every manifest clause".into(),
        ));
    }
    if finalized_empty {
        Ok(())
    } else {
        Err(KernelVerdict::Rejected(
            "SAT trace does not finalize the empty clause".into(),
        ))
    }
}

pub(super) fn replay_lrat(
    manifest: &[Vec<i32>],
    original_ids: &[i64],
    trace: &[u8],
    variables: usize,
    limits: VerificationLimits,
) -> Result<(), KernelVerdict> {
    let text = std::str::from_utf8(trace)
        .map_err(|_| KernelVerdict::Rejected("avatar SAT trace is not valid UTF-8 LRAT".into()))?;
    let mut clauses = HashMap::<i64, Vec<i32>>::new();

    // Seed original clauses from manifest and original_ids
    for (i, clause) in manifest.iter().enumerate() {
        let id = if let Some(&id) = original_ids.get(i) {
            id
        } else {
            (i + 1) as i64
        };
        if id <= 0 || clauses.insert(id, clause.clone()).is_some() {
            return Err(KernelVerdict::Rejected(
                "duplicate or invalid original clause ID in manifest".into(),
            ));
        }
    }

    let mut derived_empty = false;
    let mut events = 0usize;
    let mut total_literals = 0usize;

    for (line_number, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('c') {
            continue;
        }
        events += 1;
        if events > limits.max_nodes.saturating_mul(32) {
            return Err(KernelVerdict::Inconclusive(
                "avatar SAT trace exceeds the strict event limit".into(),
            ));
        }
        let mut tokens = line.split_whitespace();
        let first_token = tokens
            .next()
            .ok_or_else(|| trace_error(line_number, "missing record token"))?;

        if first_token == "d" {
            // Deletion line without step ID: `d del1 del2 ... 0`
            for tok in tokens.by_ref() {
                if tok == "0" {
                    break;
                }
                let del_id = tok
                    .parse::<i64>()
                    .map_err(|_| trace_error(line_number, "invalid deletion ID"))?;
                clauses.remove(&del_id);
            }
        } else {
            let id = first_token
                .parse::<i64>()
                .map_err(|_| trace_error(line_number, "invalid clause ID or step ID"))?;

            // Check if this is a deletion line starting with `<step_id> d ...`
            if let Some(second) = tokens.next() {
                if second == "d" {
                    // Deletion line: `<step_id> d del1 del2 ... 0`
                    for tok in tokens.by_ref() {
                        if tok == "0" {
                            break;
                        }
                        let del_id = tok
                            .parse::<i64>()
                            .map_err(|_| trace_error(line_number, "invalid deletion ID"))?;
                        clauses.remove(&del_id);
                    }
                    continue;
                }

                // Clause addition: `second` is the first literal or "0" if empty clause
                let mut clause = Vec::new();
                if second != "0" {
                    let lit = second
                        .parse::<i32>()
                        .map_err(|_| trace_error(line_number, "invalid clause literal"))?;
                    if lit == 0 {
                        return Err(trace_error(line_number, "zero is not a clause literal"));
                    }
                    clause.push(lit);
                    // Parse rest of clause literals until 0
                    for tok in tokens.by_ref() {
                        if tok == "0" {
                            break;
                        }
                        let lit = tok
                            .parse::<i32>()
                            .map_err(|_| trace_error(line_number, "invalid clause literal"))?;
                        if lit == 0 {
                            return Err(trace_error(line_number, "zero is not a clause literal"));
                        }
                        if clause.len() >= limits.max_clause_literals {
                            return Err(KernelVerdict::Inconclusive(
                                "clause literal limit exceeded".into(),
                            ));
                        }
                        clause.push(lit);
                    }
                }

                total_literals = total_literals.saturating_add(clause.len());
                if total_literals > limits.max_clause_literals.saturating_mul(limits.max_nodes) {
                    return Err(KernelVerdict::Inconclusive(
                        "avatar SAT trace exceeds the strict literal limit".into(),
                    ));
                }
                if clause
                    .iter()
                    .any(|literal| literal.unsigned_abs() as usize > variables)
                {
                    return Err(trace_error(
                        line_number,
                        "trace clause uses a literal outside the declared variable bound",
                    ));
                }

                // Parse antecedents until 0
                let mut antecedents = Vec::new();
                for tok in tokens.by_ref() {
                    if tok == "0" {
                        break;
                    }
                    let ant = tok
                        .parse::<i64>()
                        .map_err(|_| trace_error(line_number, "invalid antecedent ID"))?;
                    antecedents.push(ant.abs());
                }

                if id <= 0
                    || clauses.contains_key(&id)
                    || (antecedents.is_empty() && !is_tautology_kernel(&clause))
                    || (!antecedents.is_empty()
                        && !rup_check_kernel(&clauses, &clause, &antecedents))
                {
                    return Err(trace_error(line_number, "invalid LRAT/RUP clause addition"));
                }

                if clause.is_empty() {
                    derived_empty = true;
                }
                clauses.insert(id, clause);
            } else {
                return Err(trace_error(line_number, "incomplete LRAT line"));
            }
        }
    }

    if derived_empty {
        Ok(())
    } else {
        Err(KernelVerdict::Rejected(
            "LRAT SAT trace does not derive the empty clause".into(),
        ))
    }
}

pub(super) fn parse_trace_clause<'a>(
    tokens: &mut impl Iterator<Item = &'a str>,
    line_number: usize,
    max_literals: usize,
) -> Result<Vec<i32>, KernelVerdict> {
    let mut clause = Vec::new();
    loop {
        let token = tokens
            .next()
            .ok_or_else(|| trace_error(line_number, "unterminated clause"))?;
        if token == "0" {
            return Ok(clause);
        }
        let literal = token
            .parse::<i32>()
            .map_err(|_| trace_error(line_number, "invalid clause literal"))?;
        if literal == 0 {
            return Err(trace_error(line_number, "zero is not a clause literal"));
        }
        if clause.len() >= max_literals {
            return Err(KernelVerdict::Inconclusive(
                "avatar SAT trace clause exceeds the strict literal limit".into(),
            ));
        }
        clause.push(literal);
    }
}

pub(super) fn trace_error(line_number: usize, reason: &str) -> KernelVerdict {
    KernelVerdict::Rejected(format!(
        "malformed AVATAR SAT trace at line {}: {reason}",
        line_number + 1
    ))
}

pub(super) fn rup_check_kernel(
    clauses: &HashMap<i64, Vec<i32>>,
    conclusion: &[i32],
    antecedents: &[i64],
) -> bool {
    if antecedents.iter().any(|id| !clauses.contains_key(id)) {
        return false;
    }
    let mut assignment = HashSet::new();
    for &literal in conclusion {
        assignment.insert(-literal);
    }
    for &id in antecedents {
        let Some(clause) = clauses.get(&id) else {
            return false;
        };
        let mut satisfied = false;
        let mut unit = None;
        let mut multiple = false;
        for &literal in clause {
            if assignment.contains(&literal) {
                satisfied = true;
                break;
            }
            if !assignment.contains(&-literal) && unit.replace(literal).is_some() {
                multiple = true;
            }
        }
        if satisfied {
            continue;
        }
        if clause.is_empty() {
            return true;
        }
        if multiple {
            return false;
        }
        if let Some(unit) = unit {
            assignment.insert(unit);
        } else {
            return true;
        }
    }
    false
}

pub(super) fn is_tautology_kernel(clause: &[i32]) -> bool {
    clause.iter().any(|literal| clause.contains(&-*literal))
}

pub(super) fn parse_avatar_var(name: &str) -> Option<u32> {
    name.strip_prefix("spl0_")
        .or_else(|| name.strip_prefix("spl_"))?
        .parse()
        .ok()
        .filter(|var| *var > 0 && *var <= MAX_CADICAL_VARIABLE)
}

pub(super) fn normalize_avatar_vars(vars: &mut Vec<u32>) {
    vars.sort_unstable();
    vars.dedup();
}

pub(super) fn normalize_avatar_vars_copy(mut vars: Vec<u32>) -> Vec<u32> {
    normalize_avatar_vars(&mut vars);
    vars
}

#[allow(clippy::type_complexity)]
pub(super) fn split_avatar_markers(
    clause: Vec<Literal>,
    symbols: &SymbolTable,
) -> Result<(Vec<Literal>, Vec<u32>, Vec<u32>), KernelVerdict> {
    let mut ordinary = Vec::new();
    let mut negative = Vec::new();
    let mut positive = Vec::new();
    for literal in clause {
        let marker = match &literal.atom {
            Atom::Pred(symbol, args)
                if args.is_empty() && {
                    let name = symbols.resolve(*symbol);
                    name.starts_with("spl0_") || name.starts_with("spl_")
                } =>
            {
                Some(symbols.resolve(match &literal.atom {
                    Atom::Pred(symbol, _) => *symbol,
                    Atom::Eq(_, _) => unreachable!(),
                }))
            }
            _ => None,
        };
        let Some(marker) = marker else {
            ordinary.push(literal);
            continue;
        };
        let Some(var) = parse_avatar_var(marker) else {
            return Err(KernelVerdict::Rejected(
                "AVATAR marker has an invalid SAT variable".into(),
            ));
        };
        if literal.positive {
            positive.push(var);
        } else {
            negative.push(var);
        }
    }
    normalize_avatar_vars(&mut negative);
    Ok((ordinary, negative, positive))
}

pub(super) fn is_avatar_split_literal(literal: &Literal, symbols: &SymbolTable) -> bool {
    match &literal.atom {
        Atom::Pred(symbol, args) => {
            literal.positive && args.is_empty() && {
                let name = symbols.resolve(*symbol);
                name.starts_with("spl0_") || name.starts_with("spl_")
            }
        }
        Atom::Eq(_, _) => false,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn verify_case_split(
    node: &Node<'_>,
    dag: &Dag<'_>,
    parent_indices: &[usize],
    formulas: &HashMap<usize, Formula>,
    branch_contexts: &HashMap<usize, BranchContext>,
    splits: &HashMap<usize, AvatarSplitContext>,
    symbols: &SymbolTable,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parent_indices.len() < 2 {
        return KernelVerdict::Rejected(
            "avatar_sat_refutation requires a split parent and branch roots".into(),
        );
    }
    if !node.is_false {
        return KernelVerdict::Rejected("avatar_sat_refutation must conclude `$false`".into());
    }
    let split_parent = parent_indices[0];
    let split_definition = splits.get(&split_parent);
    let Some(top_clause) = formulas
        .get(&split_parent)
        .and_then(|formula| clause_from_formula(formula, limits))
    else {
        return KernelVerdict::Inconclusive(
            "avatar_sat_refutation split parent is not a supported clause".into(),
        );
    };
    if top_clause.len() < 2 {
        return KernelVerdict::Rejected(
            "avatar_sat_refutation split parent must be a disjunction".into(),
        );
    }
    if split_definition.is_none() {
        let indices = (0..top_clause.len())
            .map(|index| vec![index])
            .collect::<Vec<_>>();
        if let Err(verdict) = require_disjoint_avatar_components(&top_clause, &indices) {
            return verdict;
        }
    }
    let mut seen = HashSet::new();
    for branch_root in &parent_indices[1..] {
        let Some(context) = branch_contexts.get(branch_root) else {
            return KernelVerdict::Rejected(format!(
                "avatar_sat_refutation branch `{}` has no case context",
                dag.nodes[*branch_root].name
            ));
        };
        for assumption in &context.assumptions {
            if assumption.split_parent != split_parent {
                return KernelVerdict::Rejected(format!(
                    "avatar_sat_refutation branch `{}` cites a different split parent",
                    dag.nodes[*branch_root].name
                ));
            }
            if !seen.insert(assumption.branch_index) {
                return KernelVerdict::Rejected(
                    "avatar_sat_refutation contains a duplicate branch".into(),
                );
            }
            let matches_top = top_clause
                .get(assumption.branch_index)
                .is_some_and(|top_literal| {
                    clause_alpha_equiv(
                        std::slice::from_ref(top_literal),
                        std::slice::from_ref(&assumption.literal),
                    )
                });
            if !matches_top {
                return KernelVerdict::Rejected(
                    "avatar_sat_refutation branch literal does not match split parent".into(),
                );
            }
        }
        if !dag.nodes[*branch_root].is_false {
            return KernelVerdict::Rejected(
                "avatar_sat_refutation branch root is not `$false`".into(),
            );
        }
    }
    if seen.len() != top_clause.len() {
        return KernelVerdict::Rejected(format!(
            "avatar_sat_refutation covers {} of {} branches",
            seen.len(),
            top_clause.len()
        ));
    }
    if split_definition.is_none()
        && !top_clause
            .iter()
            .all(|literal| !is_avatar_split_literal(literal, symbols))
    {
        return KernelVerdict::Rejected(
            "avatar_sat_refutation lacks an explicit validated split certificate".into(),
        );
    }
    KernelVerdict::Certified
}
