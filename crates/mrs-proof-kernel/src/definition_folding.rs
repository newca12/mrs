//! Definition introduction/renaming verification and definitional CNF folding (extracted from lib.rs; semantics unchanged).

use super::*;

pub(super) fn verify_definition(
    node: &Node<'_>,
    annotations: &mrs_tptp::Annotations<'_>,
    known_symbols: &HashSet<String>,
    defined_symbols: &mut HashSet<String>,
) -> KernelVerdict {
    if node.role != FormulaRole::Definition {
        return KernelVerdict::Rejected(format!(
            "definition `{}` must have role `definition`",
            node.name
        ));
    }
    let Some(declared) = declared_definition_symbol(annotations) else {
        return KernelVerdict::Inconclusive(format!(
            "definition `{}` lacks a single new_symbols declaration",
            node.name
        ));
    };
    if known_symbols.contains(declared) || !defined_symbols.insert(declared.to_string()) {
        return KernelVerdict::Rejected(format!(
            "definition `{}` reuses existing symbol `{declared}`",
            node.name
        ));
    }
    if let Some(fof) = node.formula.as_fof() {
        let FOFStatement::Logical(formula) = &fof.formula else {
            return KernelVerdict::Inconclusive("definition sequent is unsupported".into());
        };
        let body = strip_forall_fof(formula);
        match body {
            FOFFormula::Binary {
                left,
                connective: BinaryConnective::Iff,
                right,
            } => {
                let (head, rhs) = if let Some(head) = definition_head(left, declared) {
                    (head, right.as_ref())
                } else if let Some(head) = definition_head(right, declared) {
                    (head, left.as_ref())
                } else {
                    return KernelVerdict::Rejected(format!(
                        "definition `{}` does not define `{declared}`",
                        node.name
                    ));
                };
                if formula_contains_predicate(rhs, declared) {
                    return KernelVerdict::Rejected(format!(
                        "definition `{}` is recursive",
                        node.name
                    ));
                }
                if head
                    .iter()
                    .any(|term| !matches!(term, FOFTerm::Variable(_)))
                {
                    return KernelVerdict::Rejected(format!(
                        "definition `{}` has a non-variable predicate head",
                        node.name
                    ));
                }
                let mut free = HashSet::new();
                collect_free_variable_names(rhs, &mut free);
                let mut head_vars = HashSet::new();
                for term in head {
                    collect_term_variable_names(term, &mut head_vars);
                }
                if !free.is_subset(&head_vars) {
                    return KernelVerdict::Rejected(format!(
                        "definition `{}` leaves free variables outside its head",
                        node.name
                    ));
                }
                KernelVerdict::Certified
            }
            FOFFormula::Equality(left, right) => {
                verify_equational_definition(node.name, left, right, declared)
            }
            _ => KernelVerdict::Rejected(format!(
                "definition `{}` is not a biconditional or equality",
                node.name
            )),
        }
    } else if let Some(cnf) = node.formula.as_cnf() {
        let CNFStatement::Logical(cnf_formula) = &cnf.formula;
        let literals = match cnf_formula {
            CNFFormula::Disjunction(lits) => lits.as_slice(),
            CNFFormula::Parens(inner) => match inner.as_ref() {
                CNFFormula::Disjunction(lits) => lits.as_slice(),
                _ => return KernelVerdict::Inconclusive("unsupported CNF definition shape".into()),
            },
        };
        if literals.len() != 1 {
            return KernelVerdict::Rejected(format!(
                "CNF definition `{}` must be a unit clause",
                node.name
            ));
        }
        match &literals[0] {
            CNFLiteral::Equality(left, right) => {
                verify_equational_definition(node.name, left, right, declared)
            }
            _ => KernelVerdict::Rejected(format!(
                "CNF definition `{}` must be a positive equality",
                node.name
            )),
        }
    } else {
        KernelVerdict::Inconclusive("definition is neither FOF nor CNF".into())
    }
}

pub(super) fn verify_equational_definition(
    node_name: &str,
    left: &FOFTerm<'_>,
    right: &FOFTerm<'_>,
    declared: &str,
) -> KernelVerdict {
    let (head_args, rhs) = if let Some(args) = fof_term_args_for_symbol(left, declared) {
        (args, right)
    } else if let Some(args) = fof_term_args_for_symbol(right, declared) {
        (args, left)
    } else {
        return KernelVerdict::Rejected(format!(
            "definition `{node_name}` does not define `{declared}`"
        ));
    };

    if term_contains_symbol(rhs, declared) {
        return KernelVerdict::Rejected(format!("definition `{node_name}` is recursive"));
    }

    let mut head_vars = HashSet::new();
    for term in head_args {
        match term {
            FOFTerm::Variable(v) => {
                if !head_vars.insert((*v).to_string()) {
                    return KernelVerdict::Rejected(format!(
                        "definition `{node_name}` has duplicate variable `{v}` in head"
                    ));
                }
            }
            _ => {
                return KernelVerdict::Rejected(format!(
                    "definition `{node_name}` has a non-variable function argument in head"
                ));
            }
        }
    }

    let mut rhs_vars = HashSet::new();
    collect_term_variable_names(rhs, &mut rhs_vars);
    if !rhs_vars.is_subset(&head_vars) {
        return KernelVerdict::Rejected(format!(
            "definition `{node_name}` leaves free variables outside its head"
        ));
    }

    KernelVerdict::Certified
}

pub(super) fn term_contains_symbol(term: &FOFTerm<'_>, symbol: &str) -> bool {
    match term {
        FOFTerm::Function(name, args) => {
            name.as_str() == symbol || args.iter().any(|arg| term_contains_symbol(arg, symbol))
        }
        FOFTerm::DefinedFunction(name, args) => {
            format!("${}", name.0) == symbol
                || args.iter().any(|arg| term_contains_symbol(arg, symbol))
        }
        FOFTerm::SystemFunction(name, args) => {
            format!("$${}", name.0) == symbol
                || args.iter().any(|arg| term_contains_symbol(arg, symbol))
        }
        FOFTerm::Variable(_) | FOFTerm::Number(_) | FOFTerm::DistinctObject(_) => false,
    }
}

pub(super) fn fof_term_args_for_symbol<'a>(
    term: &'a FOFTerm<'a>,
    symbol: &str,
) -> Option<&'a [FOFTerm<'a>]> {
    match term {
        FOFTerm::Function(name, args) if name.as_str() == symbol => Some(args.as_slice()),
        _ => None,
    }
}

pub(super) fn formula_contains_predicate(formula: &FOFFormula<'_>, symbol: &str) -> bool {
    match formula {
        FOFFormula::Atomic(FOFAtomicFormula::Plain(name, _)) => name.as_str() == symbol,
        FOFFormula::Atomic(FOFAtomicFormula::Defined(name, _)) => format!("${}", name.0) == symbol,
        FOFFormula::Atomic(FOFAtomicFormula::System(name, _)) => format!("$${}", name.0) == symbol,
        FOFFormula::Atomic(FOFAtomicFormula::True | FOFAtomicFormula::False) => false,
        FOFFormula::Negation(inner) | FOFFormula::Parens(inner) => {
            formula_contains_predicate(inner, symbol)
        }
        FOFFormula::Quantified { formula, .. } => formula_contains_predicate(formula, symbol),
        FOFFormula::Binary { left, right, .. } => {
            formula_contains_predicate(left, symbol) || formula_contains_predicate(right, symbol)
        }
        FOFFormula::Equality(_, _) | FOFFormula::Inequality(_, _) => false,
    }
}

pub(super) struct CnfVerificationCache {
    limits: VerificationLimits,
    definition_directions: HashMap<usize, Option<Vec<Vec<Literal>>>>,
}

impl CnfVerificationCache {
    pub(super) fn new(limits: VerificationLimits) -> Self {
        Self {
            limits,
            definition_directions: HashMap::new(),
        }
    }
}

pub(super) fn verify_cnf_transformation(
    node_name: &str,
    parents: &[Formula],
    conclusion: &Formula,
    dag: &Dag<'_>,
    parent_indices: &[usize],
    proof_var_names: &HashMap<usize, HashMap<VarId, String>>,
    cache: &mut CnfVerificationCache,
) -> KernelVerdict {
    let limits = cache.limits;
    if parents.is_empty() {
        return KernelVerdict::Inconclusive(
            "strict CNF transformation requires a formula parent".into(),
        );
    }
    if parents.len() != parent_indices.len() {
        return KernelVerdict::Rejected(
            "CNF transformation parent metadata is inconsistent".into(),
        );
    }
    let source_origin_position = 0;
    let mut source_position = source_origin_position;
    if contains_exists(&parents[0]) {
        let candidates = parents
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, parent)| !contains_exists(parent))
            .filter(|(position, _)| {
                let parent_idx = parent_indices[*position];
                matches!(
                    dag.nodes[parent_idx].rule,
                    Some("skolemisation" | "skolemize")
                )
            })
            .collect::<Vec<_>>();
        if candidates.len() != 1 {
            return KernelVerdict::Inconclusive(
                "existential CNF transformation requires one cited Skolemization parent".into(),
            );
        }
        let (position, _) = candidates[0];
        let skolem_idx = parent_indices[position];
        if !dag_has_ancestor(dag, skolem_idx, parent_indices[source_origin_position]) {
            return KernelVerdict::Rejected(
                "CNF Skolemization parent does not cite the existential source".into(),
            );
        }
        source_position = position;
    }
    let source = &parents[source_position];
    let Some(goal) = clause_from_formula(conclusion, limits) else {
        return KernelVerdict::Inconclusive("CNF conclusion is not a supported clause".into());
    };
    let preferred_definitions = goal
        .iter()
        .filter_map(|literal| match &literal.atom {
            Atom::Pred(symbol, _) => Some(*symbol),
            Atom::Eq(_, _) => None,
        })
        .collect::<Vec<_>>();

    let source_var_names = proof_var_names
        .get(&parent_indices[source_position])
        .cloned()
        .unwrap_or_default();

    let mut definitions = Vec::with_capacity(parents.len().saturating_sub(1));
    let mut definition_parent_indices = Vec::with_capacity(definitions.capacity());
    for (position, (parent, parent_idx)) in parents.iter().zip(parent_indices).enumerate() {
        if position == source_origin_position || position == source_position {
            continue;
        }
        if !dag.nodes[*parent_idx]
            .formula
            .annotations()
            .is_some_and(is_introduced_definition)
        {
            return KernelVerdict::Inconclusive(
                "CNF transformation extra parents must be introduced definitions".into(),
            );
        }
        let def_var_names = proof_var_names.get(parent_idx).cloned().unwrap_or_default();
        let Some(definition) = core_definition(parent, def_var_names) else {
            return KernelVerdict::Inconclusive(
                "CNF transformation definition parent has an unsupported shape".into(),
            );
        };
        definitions.push(definition);
        definition_parent_indices.push(*parent_idx);
    }
    if let Err(verdict) = validate_definition_dependencies(source, &definitions) {
        return verdict;
    }

    // Definitions may be *nested*: the prover introduces `def_k` for a
    // subformula and then a later `def_j` whose body is stated in terms of
    // `def_k` rather than over the source's own symbols (c66/c67 of
    // LCL660+1.020 cite `def_main_58`/`def_main_59`, whose bodies mention
    // `def_main_45`..`def_main_57`). The matching below looks for a
    // definition's body as a subformula of the source, and the source
    // mentions none of these fresh symbols, so a nested body never matches
    // and every definition is left unreplaced -- the expansion then cannot
    // contain the goal clause and the step is rejected even though the
    // prover's step is sound.
    //

    // Fast path: the goal may already be a definition direction clause
    // (e.g. `~def | C` for one conjunct `C` of a conjunctive body).
    // Checking these before the source expansion certifies
    // definition-heavy steps such as ALG102+1 c103 without expanding a
    // huge source that would exceed strict limits; such steps previously
    // died in the expansion below even though the answer needs no
    // source reasoning at all. Definitions whose direction clauses
    // cannot be computed are skipped here: the full path below reports
    // them exactly as before, so previously certified steps are
    // unaffected.
    {
        let condensed_goal = condense_clause(&goal);
        for (definition, parent_idx) in definitions.iter().zip(&definition_parent_indices) {
            // Direction clauses depend only on this exact introduced
            // definition and fixed strict limits, not on the CNF node's
            // source or goal. Large LCL chains emit the same direction
            // family into hundreds of clauses; retain the exact computed
            // family instead of rebuilding and re-expanding it per node.
            let direction = cache
                .definition_directions
                .entry(*parent_idx)
                .or_insert_with(|| definition_direction_clauses(definition, limits));
            if direction.as_ref().is_some_and(|clauses| {
                clauses
                    .iter()
                    .any(|clause| clause_alpha_equiv(&condense_clause(clause), &condensed_goal))
            }) {
                return KernelVerdict::Certified;
            }
        }
    }

    // Second fast path: the goal may be placeable into the source's clause set
    // without expanding it at all. `goal_directed_cnf_entailment` distributes
    // the goal over the source's conjunctions and disjunctions instead of
    // expanding the source into clauses, which decides two families the
    // expansion below cannot reach:
    //
    // * definitions over structurally identical source blocks, where the fold
    //   only has to reproduce the head arguments the goal names (GEO331+1
    //   c355, GEO343+1 c286, GEO299+1 c522, GEO300+1 c285, ITP019+5 c700);
    // * sources whose expansion is combinatorial -- ALG102+1 c391, ALG104+1
    //   c281 and ALG127+1 c199 need 5^7 clauses at one disjunction -- where no
    //   ceiling on `max_expansion_clauses` converges.
    //
    // It is additive: a `Some(false)` or an exhausted search falls through to
    // the expansion path unchanged, so nothing the kernel certified before is
    // certified differently now.
    if goal_directed_cnf_entailment(source, &condense_clause(&goal), &definitions, limits)
        == Some(true)
    {
        return KernelVerdict::Certified;
    }

    let expansion_budget = limits.max_expansion_clauses;
    let mut all_definitions_matched = true;
    let named_source = if definitions.is_empty() {
        // No definitions cited: quantifier hoisting below only reorders
        // quantifiers to help definition bodies match across quantifier
        // boundaries, and the normalizer re-prenexes anyway, so running
        // the shared fixpoint loop would burn the rewrite budget (up to
        // 64 full traversals) on huge definition-free sources such as
        // LCL642+1.010 c3 before failing. Skip it outright.
        source.clone()
    } else {
        match replace_definition_subformulas(
            source,
            &source_var_names,
            &definitions,
            &preferred_definitions,
            limits,
        ) {
            Some((rewritten, matched)) => {
                all_definitions_matched = matched.iter().all(|hit| *hit);
                rewritten
            }
            None => {
                return KernelVerdict::Inconclusive(
                    "CNF definition replacement exceeded strict limits".into(),
                );
            }
        }
    };
    let normalized = match normalize_quantified_cnf(&named_source, limits) {
        Ok(formula) => formula,
        Err(verdict) => return verdict,
    };
    let normalized_matrix = strip_forall_core(&normalized);

    let condensed_goal = condense_clause(&goal);
    let conjuncts = flatten_core_parts(normalized_matrix, CoreConnective::And);

    let mut expanded = Vec::new();
    let mut expanded_clause_count = 0usize;
    let mut any_budget = false;
    let mut any_unsupported = false;
    for conjunct in conjuncts {
        let mut conjunct_clauses = Vec::new();
        match cnf_expand(conjunct, &mut conjunct_clauses, limits) {
            CnfExpansion::Complete => {
                if conjunct_clauses
                    .iter()
                    .any(|clause| clause_alpha_equiv(&condense_clause(clause), &condensed_goal))
                {
                    return if all_definitions_matched {
                        KernelVerdict::Certified
                    } else {
                        KernelVerdict::Inconclusive(format!(
                            "CNF node `{node_name}` cites definitions whose bodies could not be \
                             matched against the source, so the step could not be checked"
                        ))
                    };
                }
                expanded_clause_count =
                    expanded_clause_count.saturating_add(conjunct_clauses.len());
                if expanded_clause_count > expansion_budget {
                    any_budget = true;
                    expanded.clear();
                } else if !any_budget {
                    expanded.extend(conjunct_clauses);
                }
            }
            CnfExpansion::Budget => {
                any_budget = true;
                expanded_clause_count =
                    expanded_clause_count.saturating_add(conjunct_clauses.len());
            }
            CnfExpansion::Unsupported => any_unsupported = true,
        }
    }

    if any_budget {
        return KernelVerdict::Inconclusive(format!(
            "CNF expansion exceeded the strict limits of {expansion_budget} clauses \
             and {} literals per clause, after observing at least {} clauses",
            limits.max_clause_literals, expanded_clause_count
        ));
    }
    if any_unsupported {
        return KernelVerdict::Inconclusive(
            "CNF normalization left a matrix shape this expander does not produce".into(),
        );
    }

    if !all_definitions_matched {
        return KernelVerdict::Inconclusive(format!(
            "CNF node `{node_name}` cites definitions whose bodies could not be \
             matched against the source, so the step could not be checked"
        ));
    }

    KernelVerdict::Rejected(format!(
        "CNF node `{node_name}` is not a clause of the cited parents"
    ))
}

#[derive(Clone)]
pub(super) struct CoreDefinition {
    pub(super) head: Atom,
    pub(super) rhs: Formula,
    pub(super) var_names: HashMap<VarId, String>,
}

pub(super) fn core_definition(
    formula: &Formula,
    var_names: HashMap<VarId, String>,
) -> Option<CoreDefinition> {
    let body = strip_forall_core(formula);
    let Formula::Iff(left, right) = body else {
        return None;
    };
    let (head, rhs) = if let Some(head) = core_definition_head(left) {
        (head, right.as_ref())
    } else {
        let head = core_definition_head(right)?;
        (head, left.as_ref())
    };
    Some(CoreDefinition {
        head,
        rhs: rhs.clone(),
        var_names,
    })
}

pub(super) fn is_flat_definition_clause(formula: &Formula) -> bool {
    match formula {
        Formula::Atom(Atom::Pred(..)) => true,
        Formula::Neg(inner) => matches!(inner.as_ref(), Formula::Atom(Atom::Pred(..))),
        Formula::Or(parts) => parts.iter().all(is_flat_definition_clause),
        _ => false,
    }
}

pub(super) fn strip_forall_core(formula: &Formula) -> &Formula {
    let mut current = formula;
    while let Formula::Forall(_, body) = current {
        current = body;
    }
    current
}

pub(super) fn dag_has_ancestor(dag: &Dag<'_>, start: usize, target: usize) -> bool {
    let mut stack = vec![start];
    let mut visited = HashSet::new();
    while let Some(index) = stack.pop() {
        if !visited.insert(index) {
            continue;
        }
        if index == target {
            return true;
        }
        for parent in &dag.nodes[index].parents {
            if let Some(parent_index) = dag.by_name.get(parent.name) {
                stack.push(*parent_index);
            }
        }
    }
    false
}

pub(super) fn normalize_quantified_cnf(
    formula: &Formula,
    limits: VerificationLimits,
) -> Result<Formula, KernelVerdict> {
    // NNF can be recognized without constructing it. In particular, a deep
    // conjunction/disjunction that is already NNF must not be rejected just
    // because the NNF converter's recursion-depth guard is lower than the
    // formula's (linear) depth. This is a bounded identity path: if the
    // iterative shape check cannot establish NNF within the input-size limit,
    // retain the existing bounded conversion and its fail-closed behavior.
    let Some(normalized) =
        already_nnf_bounded(formula, limits.max_formula_nodes, limits.max_nnf_depth)
            .or_else(|| to_nnf_checked(formula, limits))
    else {
        return Err(KernelVerdict::Inconclusive(
            "quantified CNF normalization exceeded strict formula-size limit".into(),
        ));
    };
    if formula_size(&normalized) > limits.max_formula_nodes {
        return Err(KernelVerdict::Inconclusive(
            "quantified CNF normalization exceeded strict formula-size limit".into(),
        ));
    }
    let mut next_var = max_formula_var(&normalized).saturating_add(1);
    let mut steps = 0;
    // `normalized` is already in NNF and bounded by `max_formula_nodes`, and
    // prenexing visits each formula node once. Charging those visits against
    // the 5,000-step equivalence-matching budget rejected large but ordinary
    // clausification steps (ALG196+1 c3916 exceeds 5,000 formula nodes) even
    // though their size was already admitted by `max_formula_nodes`.
    let (prefix, matrix) = prenex_quantified_cnf(
        &normalized,
        &mut next_var,
        &mut steps,
        limits.max_formula_nodes,
    )?;
    let mut result = matrix;
    for variable in prefix.into_iter().rev() {
        result = Formula::forall(variable, result);
    }
    Ok(result)
}

/// Return a copy of an already-NNF formula, using an iterative and bounded
/// shape check so deep but linear `And`/`Or` trees do not consume the NNF
/// converter's formula-depth allowance. `None` means either non-NNF or over
/// budget; callers then use their ordinary bounded conversion path.
pub(super) fn already_nnf_bounded(
    formula: &Formula,
    max_nodes: usize,
    max_depth: usize,
) -> Option<Formula> {
    let mut pending = vec![(formula, false, 0usize)];
    let mut visited = 0usize;
    while let Some((current, under_negation, depth)) = pending.pop() {
        visited = visited.checked_add(1)?;
        if visited > max_nodes || depth > max_depth {
            return None;
        }
        match current {
            Formula::Atom(_) => {}
            Formula::True | Formula::False => {
                if under_negation {
                    return None;
                }
            }
            Formula::Neg(inner) => {
                if under_negation || !matches!(inner.as_ref(), Formula::Atom(_)) {
                    return None;
                }
                pending.push((inner, true, depth + 1));
            }
            Formula::And(parts) | Formula::Or(parts) if !under_negation => {
                pending.extend(parts.iter().map(|part| (part, false, depth + 1)));
            }
            Formula::Forall(_, body) if !under_negation => {
                pending.push((body, false, depth + 1));
            }
            Formula::Exists(_, body) if !under_negation => {
                pending.push((body, false, depth + 1));
            }
            Formula::And(_)
            | Formula::Or(_)
            | Formula::Forall(_, _)
            | Formula::Exists(_, _)
            | Formula::Implies(_, _)
            | Formula::Iff(_, _) => return None,
        }
    }
    Some(formula.clone())
}

pub(super) fn prenex_quantified_cnf(
    formula: &Formula,
    next_var: &mut VarId,
    steps: &mut usize,
    step_limit: usize,
) -> Result<(Vec<VarId>, Formula), KernelVerdict> {
    *steps = steps.saturating_add(1);
    if *steps > step_limit {
        return Err(KernelVerdict::Inconclusive(
            "quantified CNF normalization exceeded strict matching-step limit".into(),
        ));
    }
    match formula {
        Formula::Forall(variable, body) => {
            let (mut prefix, matrix) = prenex_quantified_cnf(body, next_var, steps, step_limit)?;
            prefix.insert(0, *variable);
            Ok((prefix, matrix))
        }
        Formula::Exists(_, _) => Err(KernelVerdict::Inconclusive(
            "quantified CNF source contains an uneliminated existential".into(),
        )),
        Formula::And(parts) | Formula::Or(parts) => {
            let is_conjunction = matches!(formula, Formula::And(_));
            let mut prefix = Vec::new();
            let mut matrices = Vec::with_capacity(parts.len());
            for part in parts {
                let (part_prefix, mut matrix) =
                    prenex_quantified_cnf(part, next_var, steps, step_limit)?;
                if part_prefix.is_empty() {
                    matrices.push(matrix);
                    continue;
                }
                // Batch the prefix renames into one traversal of the matrix
                // and charge that traversal against the same work ceiling.
                // Sequential per-variable renames would be quadratic on a
                // matrix below max_formula_nodes with many prefix binders.
                *steps = steps.saturating_add(formula_size(&matrix));
                if *steps > step_limit {
                    return Err(KernelVerdict::Inconclusive(
                        "quantified CNF normalization exceeded strict matching-step limit".into(),
                    ));
                }
                let mut rename = HashMap::with_capacity(part_prefix.len());
                let mut fresh_prefix = Vec::with_capacity(part_prefix.len());
                for variable in part_prefix {
                    let fresh = *next_var;
                    *next_var = next_var.saturating_add(1);
                    rename.insert(variable, fresh);
                    fresh_prefix.push(fresh);
                }
                matrix = rename_formula_variables(&matrix, &rename);
                prefix.extend(fresh_prefix);
                matrices.push(matrix);
            }
            let matrix = if is_conjunction {
                Formula::and(matrices)
            } else {
                Formula::or(matrices)
            };
            Ok((prefix, matrix))
        }
        Formula::Neg(inner) => {
            let (prefix, matrix) = prenex_quantified_cnf(inner, next_var, steps, step_limit)?;
            Ok((prefix, Formula::neg(matrix)))
        }
        Formula::Implies(_, _) | Formula::Iff(_, _) => {
            let Some(normalized) = to_nnf_bounded(formula, NNF_NODE_BUDGET, NNF_DEPTH_BUDGET)
            else {
                *steps = steps.saturating_add(1);
                return Err(KernelVerdict::Inconclusive(
                    "prenex normalization of a nested biconditional exceeded strict limits".into(),
                ));
            };
            prenex_quantified_cnf(&normalized, next_var, steps, step_limit)
        }
        Formula::Atom(_) | Formula::True | Formula::False => Ok((Vec::new(), formula.clone())),
    }
}

pub(super) fn rename_formula_variables(
    formula: &Formula,
    rename: &HashMap<VarId, VarId>,
) -> Formula {
    fn rename_term(term: &Term, rename: &HashMap<VarId, VarId>) -> Term {
        match term {
            Term::Var(variable) => Term::Var(rename.get(variable).copied().unwrap_or(*variable)),
            Term::App(symbol, args) => Term::App(
                *symbol,
                args.iter().map(|arg| rename_term(arg, rename)).collect(),
            ),
        }
    }
    match formula {
        Formula::Atom(Atom::Pred(symbol, args)) => Formula::atom(Atom::Pred(
            *symbol,
            args.iter().map(|arg| rename_term(arg, rename)).collect(),
        )),
        Formula::Atom(Atom::Eq(left, right)) => Formula::atom(Atom::Eq(
            rename_term(left, rename),
            rename_term(right, rename),
        )),
        Formula::Neg(inner) => Formula::neg(rename_formula_variables(inner, rename)),
        Formula::And(parts) => Formula::and(
            parts
                .iter()
                .map(|part| rename_formula_variables(part, rename))
                .collect(),
        ),
        Formula::Or(parts) => Formula::or(
            parts
                .iter()
                .map(|part| rename_formula_variables(part, rename))
                .collect(),
        ),
        Formula::Implies(left, right) => Formula::implies(
            rename_formula_variables(left, rename),
            rename_formula_variables(right, rename),
        ),
        Formula::Iff(left, right) => Formula::iff(
            rename_formula_variables(left, rename),
            rename_formula_variables(right, rename),
        ),
        Formula::Forall(variable, body) => Formula::forall(
            rename.get(variable).copied().unwrap_or(*variable),
            rename_formula_variables(body, rename),
        ),
        Formula::Exists(variable, body) => Formula::exists(
            rename.get(variable).copied().unwrap_or(*variable),
            rename_formula_variables(body, rename),
        ),
        Formula::True => Formula::True,
        Formula::False => Formula::False,
    }
}

pub(super) fn core_definition_head(formula: &Formula) -> Option<Atom> {
    let Formula::Atom(Atom::Pred(symbol, args)) = formula else {
        return None;
    };
    if args.iter().all(|term| matches!(term, Term::Var(_))) {
        Some(Atom::Pred(*symbol, args.clone()))
    } else {
        None
    }
}

pub(super) fn validate_definition_dependencies(
    source: &Formula,
    definitions: &[CoreDefinition],
) -> Result<(), KernelVerdict> {
    let mut source_symbols = HashSet::new();
    collect_core_predicate_symbols(source, &mut source_symbols);
    let mut definition_indices = HashMap::new();
    for (index, definition) in definitions.iter().enumerate() {
        let Atom::Pred(symbol, _) = definition.head else {
            return Err(KernelVerdict::Inconclusive(
                "CNF definition head is not a predicate".into(),
            ));
        };
        if definition_indices.insert(symbol, index).is_some() {
            return Err(KernelVerdict::Rejected(
                "CNF transformation cites duplicate definition symbols".into(),
            ));
        }
        if !matches!(definition.rhs, Formula::And(_)) && !is_flat_definition_clause(&definition.rhs)
        {
            return Err(KernelVerdict::Inconclusive(
                "CNF transformation extra definitions must name conjunctions or flat clauses"
                    .into(),
            ));
        }
    }

    if definitions.iter().any(|definition| {
        let Atom::Pred(symbol, _) = definition.head else {
            return false;
        };
        source_symbols.contains(&symbol)
    }) {
        return Err(KernelVerdict::Rejected(
            "CNF transformation source contains a cited fresh definition symbol".into(),
        ));
    }

    let mut dependencies = vec![Vec::new(); definitions.len()];
    for (index, definition) in definitions.iter().enumerate() {
        let Atom::Pred(head, _) = definition.head else {
            unreachable!("validated definition head")
        };
        let mut rhs_symbols = HashSet::new();
        collect_core_predicate_symbols(&definition.rhs, &mut rhs_symbols);
        for symbol in rhs_symbols {
            if symbol == head || definition_indices.contains_key(&symbol) {
                if symbol == head {
                    continue;
                }
                let dependency = definition_indices
                    .get(&symbol)
                    .copied()
                    .expect("definition dependency exists");
                dependencies[index].push(dependency);
                continue;
            }
            if !source_symbols.contains(&symbol) {
                return Err(KernelVerdict::Inconclusive(
                    "CNF definition references an uncited fresh predicate".into(),
                ));
            };
        }
    }

    fn visit(index: usize, dependencies: &[Vec<usize>], marks: &mut [u8]) -> bool {
        if marks[index] == 1 {
            return false;
        }
        if marks[index] == 2 {
            return true;
        }
        marks[index] = 1;
        if dependencies[index]
            .iter()
            .all(|dependency| visit(*dependency, dependencies, marks))
        {
            marks[index] = 2;
            true
        } else {
            false
        }
    }

    let mut marks = vec![0; definitions.len()];
    if (0..definitions.len()).all(|index| visit(index, &dependencies, &mut marks)) {
        Ok(())
    } else {
        Err(KernelVerdict::Rejected(
            "CNF definition dependency graph contains a cycle".into(),
        ))
    }
}

pub(super) fn collect_core_predicate_symbols(
    formula: &Formula,
    symbols: &mut HashSet<mrs_core::SymbolId>,
) {
    match formula {
        Formula::Atom(Atom::Pred(symbol, _)) => {
            symbols.insert(*symbol);
        }
        Formula::Atom(Atom::Eq(_, _)) | Formula::True | Formula::False => {}
        Formula::Neg(inner) | Formula::Forall(_, inner) | Formula::Exists(_, inner) => {
            collect_core_predicate_symbols(inner, symbols)
        }
        Formula::And(parts) | Formula::Or(parts) => {
            for part in parts {
                collect_core_predicate_symbols(part, symbols);
            }
        }
        Formula::Implies(left, right) | Formula::Iff(left, right) => {
            collect_core_predicate_symbols(left, symbols);
            collect_core_predicate_symbols(right, symbols);
        }
    }
}

pub(super) fn definition_direction_clauses(
    definition: &CoreDefinition,
    limits: VerificationLimits,
) -> Option<Vec<Vec<Literal>>> {
    // Direction clauses of `head <=> rhs`, computed in factored form.
    // Expanding the NNF IFF directly cross-products the body conjuncts
    // against the negated body, which explodes on definitions such as
    // the 12-conjunct Coq ring body behind SEV678+1 c14914 (the negated
    // body alone distributes into hundreds of thousands of clauses).
    // Instead each top-level conjunct contributes its own
    // `~head | <conjunct-clauses>` group, and the converse
    // `head | ~C_1 | ... | ~C_n` is attempted best-effort: every emitted
    // clause is a genuine consequence, so a skipped converse only costs
    // coverage (fail-closed), never soundness. Bound the NNF conversion as
    // well as clause expansion: `to_nnf` can itself distribute nested IFFs
    // exponentially before `cnf_expand` enforces its limits.
    if let Formula::And(parts) = &definition.rhs {
        let neg_head = Literal {
            positive: false,
            atom: definition.head.clone(),
        };
        let mut out = Vec::new();
        for part in parts {
            let mut sub = Vec::new();
            if !cnf_expand(part, &mut sub, limits).is_complete() {
                return None;
            }
            for mut clause in sub {
                clause.insert(0, neg_head.clone());
                out.push(clause);
                if out.len() > limits.max_nodes {
                    return None;
                }
            }
        }
        if let Some(converse) = factored_definition_converse(definition, parts, limits)
            && out.len().saturating_add(converse.len()) <= limits.max_nodes
        {
            out.extend(converse);
        }
        return Some(out);
    }
    let definition_formula = Formula::iff(
        Formula::atom(definition.head.clone()),
        definition.rhs.clone(),
    );
    let mut clauses = Vec::new();
    let nnf = to_nnf_bounded(
        &definition_formula,
        limits.max_formula_nodes,
        NNF_DEPTH_BUDGET,
    )?;
    if cnf_expand(&nnf, &mut clauses, limits).is_complete() {
        Some(clauses)
    } else {
        None
    }
}

pub(super) fn factored_definition_converse(
    definition: &CoreDefinition,
    parts: &[Formula],
    limits: VerificationLimits,
) -> Option<Vec<Vec<Literal>>> {
    let mut negated = Vec::with_capacity(parts.len().saturating_add(1));
    negated.push(Formula::atom(definition.head.clone()));
    negated.extend(parts.iter().cloned().map(Formula::neg));
    let nnf = to_nnf_bounded(
        &Formula::or(negated),
        limits.max_formula_nodes,
        NNF_DEPTH_BUDGET,
    )?;
    let mut clauses = Vec::new();
    if cnf_expand(&nnf, &mut clauses, limits).is_complete() {
        Some(clauses)
    } else {
        None
    }
}

/// Convert to NNF while charging each generated formula node before
/// constructing it. Every NNF conversion in the kernel goes through this (via
/// [`to_nnf_checked`]) rather than `mrs_cnf`'s unbounded `to_nnf`, so a new call
/// site cannot reintroduce an exponential expansion.
pub(super) fn to_nnf_bounded(
    formula: &Formula,
    max_nodes: usize,
    max_depth: usize,
) -> Option<Formula> {
    mrs_cnf::nnf::to_nnf_bounded(formula, max_nodes, max_depth)
}

pub(super) fn replace_definition_subformulas(
    source: &Formula,
    source_var_names: &HashMap<VarId, String>,
    definitions: &[CoreDefinition],
    preferred_definitions: &[mrs_core::SymbolId],
    limits: VerificationLimits,
) -> Option<(Formula, Vec<bool>)> {
    let goal_order = definition_fold_order(definitions, preferred_definitions);
    let parent_order = (0..definitions.len()).collect::<Vec<_>>();
    let mut remaining_steps = limits.max_definition_steps;

    let preferred = fold_definitions_in_order(
        source,
        source_var_names,
        definitions,
        &goal_order,
        false,
        &mut remaining_steps,
    )?;
    if preferred.1.iter().all(|hit| *hit) {
        return Some(preferred);
    }

    let mut best = preferred;
    let specificity_order = definition_specificity_fold_order(definitions, preferred_definitions);
    if specificity_order != goal_order && specificity_order != parent_order {
        let specificity = fold_definitions_in_order(
            source,
            source_var_names,
            definitions,
            &specificity_order,
            false,
            &mut remaining_steps,
        )?;
        if specificity.1.iter().all(|hit| *hit) {
            return Some(specificity);
        }
        if specificity.1.iter().filter(|hit| **hit).count()
            > best.1.iter().filter(|hit| **hit).count()
        {
            best = specificity;
        }
    }
    if goal_order != parent_order {
        let parent_ordered = fold_definitions_in_order(
            source,
            source_var_names,
            definitions,
            &parent_order,
            false,
            &mut remaining_steps,
        )?;
        if parent_ordered.1.iter().all(|hit| *hit) {
            return Some(parent_ordered);
        }
        if parent_ordered.1.iter().filter(|hit| **hit).count()
            > best.1.iter().filter(|hit| **hit).count()
        {
            best = parent_ordered;
        }
    }

    // Keep the exact pre-change mode-major citation-order fold as a final
    // bounded fallback. Some older proofs rely on its particular greedy match
    // among ambiguous blocks; the goal-first fold is needed for overlapping
    // bodies such as LCL660+1.005 c162. Certification still requires every
    // cited definition to match in one complete fold.
    let legacy = fold_definitions_in_order(
        source,
        source_var_names,
        definitions,
        &parent_order,
        true,
        &mut remaining_steps,
    )?;
    if legacy.1.iter().all(|hit| *hit) {
        return Some(legacy);
    }
    if legacy.1.iter().filter(|hit| **hit).count() > best.1.iter().filter(|hit| **hit).count() {
        best = legacy;
    }
    Some(best)
}

pub(super) fn fold_definitions_in_order(
    source: &Formula,
    source_var_names: &HashMap<VarId, String>,
    definitions: &[CoreDefinition],
    fold_order: &[usize],
    mode_major: bool,
    remaining_steps: &mut usize,
) -> Option<(Formula, Vec<bool>)> {
    let mut current = source.clone();
    let mut matched = vec![false; definitions.len()];
    // Hoisting is only a matching aid (the normalizer re-prenexes anyway),
    // and stays interleaved with replacement because folding a definition can
    // expose further hoists. The shared definition-step budget bounds the
    // loop; a fixed small pass cap can stop hoisting before a quantifier
    // prefix is clear of a wide conjunction, leaving an outer definition
    // body unmatched (LCL674+1.010 c169).
    loop {
        if *remaining_steps == 0 {
            return None;
        }
        *remaining_steps -= 1;
        let mut changed = false;
        let (moved, moved_changed) = pull_vacuous_quantifiers_once(&current);
        current = moved;
        changed |= moved_changed;
        // Try canonical sites (order-preserving and variable-identity
        // preserving) before the general permuting fallback. The preferred
        // pass tries every mode for one definition before the next; the final
        // compatibility pass preserves the historical mode-major behavior.
        let modes = [
            CoreMatchMode::OrderedIdentity,
            CoreMatchMode::Ordered,
            CoreMatchMode::Identity,
            CoreMatchMode::Permuting,
        ];
        if mode_major {
            for mode in modes {
                for &index in fold_order {
                    let definition = &definitions[index];
                    let (next, replaced) =
                        replace_one_definition(&current, definition, mode, source_var_names);
                    if replaced {
                        matched[index] = true;
                        changed = true;
                    }
                    current = next;
                    if matched.iter().all(|hit| *hit) {
                        return Some((current, matched));
                    }
                }
            }
        } else {
            for &index in fold_order {
                let definition = &definitions[index];
                for mode in modes {
                    let (next, replaced) =
                        replace_one_definition(&current, definition, mode, source_var_names);
                    if replaced {
                        matched[index] = true;
                        changed = true;
                    }
                    current = next;
                    if matched.iter().all(|hit| *hit) {
                        return Some((current, matched));
                    }
                }
            }
        }
        if !changed {
            return Some((current, matched));
        }
    }
}

/// Definitions in TSTP are often listed in clause-generation order rather than
/// in a source-fold order. Start from definitions named in the conclusion,
/// fold their dependencies first, and preserve the order of those dependencies
/// in each body. This keeps a broad definition from being consumed by an
/// overlapping, unrelated subformula definition (LCL660+1.005 c162).
pub(super) fn definition_fold_order(
    definitions: &[CoreDefinition],
    preferred_definitions: &[mrs_core::SymbolId],
) -> Vec<usize> {
    let mut order = Vec::with_capacity(definitions.len());
    let mut heads = HashMap::with_capacity(definitions.len());
    for (index, definition) in definitions.iter().enumerate() {
        if let Atom::Pred(symbol, _) = &definition.head {
            heads.insert(*symbol, index);
        }
    }

    fn visit(
        index: usize,
        definitions: &[CoreDefinition],
        heads: &HashMap<mrs_core::SymbolId, usize>,
        state: &mut [u8],
        order: &mut Vec<usize>,
    ) -> bool {
        match state[index] {
            1 => return false,
            2 => return true,
            _ => {}
        }
        state[index] = 1;

        let mut symbols = Vec::new();
        let mut seen = HashSet::new();
        collect_core_predicate_symbols_ordered(&definitions[index].rhs, &mut symbols, &mut seen);
        for symbol in symbols {
            if let Some(&dependency) = heads.get(&symbol)
                && dependency != index
                && !visit(dependency, definitions, heads, state, order)
            {
                return false;
            }
        }

        state[index] = 2;
        order.push(index);
        true
    }

    let mut state = vec![0; definitions.len()];
    for symbol in preferred_definitions {
        if let Some(&index) = heads.get(symbol)
            && !visit(index, definitions, &heads, &mut state, &mut order)
        {
            return (0..definitions.len()).collect();
        }
    }

    // Definitions not needed by this conclusion still may be useful for other
    // parts of the source clause set. Include them deterministically after the
    // goal's dependency closure, preferring larger bodies before subformula
    // aliases when no dependency orders them.
    let mut remaining = (0..definitions.len())
        .filter(|index| state[*index] == 0)
        .collect::<Vec<_>>();
    remaining.sort_by_key(|index| {
        (
            std::cmp::Reverse(formula_size(&definitions[*index].rhs)),
            *index,
        )
    });
    for index in remaining {
        if !visit(index, definitions, &heads, &mut state, &mut order) {
            return (0..definitions.len()).collect();
        }
    }

    order
}

/// Build an alternative fold order that visits the most constrained bodies
/// before general templates with more free variables. A broad body can
/// otherwise consume a ground/specialized subformula required to establish a
/// distinct introduced definition. Dependency relationships still take
/// precedence because the existing DFS is reused.
fn definition_specificity_fold_order(
    definitions: &[CoreDefinition],
    preferred_definitions: &[mrs_core::SymbolId],
) -> Vec<usize> {
    let mut heads = HashMap::with_capacity(definitions.len());
    for (index, definition) in definitions.iter().enumerate() {
        if let Atom::Pred(symbol, _) = &definition.head {
            heads.insert(*symbol, index);
        }
    }
    let mut indices = preferred_definitions
        .iter()
        .filter_map(|symbol| heads.get(symbol).copied())
        .collect::<Vec<_>>();
    indices.sort_by_key(|index| {
        (
            definitions[*index].rhs.free_vars().len(),
            std::cmp::Reverse(formula_size(&definitions[*index].rhs)),
            *index,
        )
    });
    indices.dedup();
    let symbols = indices
        .into_iter()
        .filter_map(|index| match definitions[index].head {
            Atom::Pred(symbol, _) => Some(symbol),
            Atom::Eq(_, _) => None,
        })
        .collect::<Vec<_>>();
    definition_fold_order(definitions, &symbols)
}

pub(super) fn collect_core_predicate_symbols_ordered(
    formula: &Formula,
    symbols: &mut Vec<mrs_core::SymbolId>,
    seen: &mut HashSet<mrs_core::SymbolId>,
) {
    match formula {
        Formula::Atom(Atom::Pred(symbol, _)) => {
            if seen.insert(*symbol) {
                symbols.push(*symbol);
            }
        }
        Formula::Atom(Atom::Eq(_, _)) | Formula::True | Formula::False => {}
        Formula::Neg(inner) | Formula::Forall(_, inner) | Formula::Exists(_, inner) => {
            collect_core_predicate_symbols_ordered(inner, symbols, seen);
        }
        Formula::And(parts) | Formula::Or(parts) => {
            for part in parts {
                collect_core_predicate_symbols_ordered(part, symbols, seen);
            }
        }
        Formula::Implies(left, right) | Formula::Iff(left, right) => {
            collect_core_predicate_symbols_ordered(left, symbols, seen);
            collect_core_predicate_symbols_ordered(right, symbols, seen);
        }
    }
}

/// Floats vacuously-placed quantifiers outward:
/// `(A & Qx.B(x)) ≡ Qx.(A & B(x))` (likewise `|`) when `x ∉ FV(A)`.
/// Recurses bottom-up so nested placements surface in one pass, hoisting
/// every eligible quantifier at each node; the caller iterates to a
/// fixpoint for placements exposed by deeper hoists. All rewrites are
/// logical equivalences.
pub(super) fn pull_vacuous_quantifiers_once(formula: &Formula) -> (Formula, bool) {
    match formula {
        Formula::And(parts) | Formula::Or(parts) => {
            let is_conjunction = matches!(formula, Formula::And(_));
            let mut rewritten: Vec<Formula> = Vec::with_capacity(parts.len());
            let mut changed = false;
            for part in parts {
                let (part, part_changed) = pull_vacuous_quantifiers_once(part);
                changed |= part_changed;
                rewritten.push(part);
            }
            // Hoist every vacuously-placed quantifier at this node in one
            // pass (outermost-hoisted first, matching sequential
            // application order): hoisting one part does not change the
            // free variables of the others, so batching reaches the same
            // fixpoint in depth-bounded rather than count-bounded passes.
            // The old one-per-pass shape burned the caller's shared
            // 64-step budget on wide sources such as LCL642+1.010 c3
            // before definition replacement ever ran.
            let mut hoistable: Vec<(usize, VarId, Formula, bool)> = Vec::new();
            for (index, part) in rewritten.iter().enumerate() {
                let (variable, body, universal) = match part {
                    Formula::Forall(variable, body) => (*variable, body.as_ref().clone(), true),
                    Formula::Exists(variable, body) => (*variable, body.as_ref().clone(), false),
                    _ => continue,
                };
                let mut others_free = HashSet::new();
                for (other_index, other) in rewritten.iter().enumerate() {
                    if other_index != index {
                        others_free.extend(other.free_vars());
                    }
                }
                if others_free.contains(&variable) {
                    continue;
                }
                hoistable.push((index, variable, body, universal));
            }
            if !hoistable.is_empty() {
                let mut hoisted: Vec<Formula> = Vec::with_capacity(rewritten.len());
                for (index, part) in rewritten.iter().enumerate() {
                    if hoistable.iter().any(|(hoisted, _, _, _)| *hoisted == index) {
                        continue;
                    }
                    hoisted.push(part.clone());
                }
                for (_, _, body, _) in &hoistable {
                    hoisted.push(body.clone());
                }
                let mut combined = if is_conjunction {
                    Formula::And(hoisted)
                } else {
                    Formula::Or(hoisted)
                };
                for (_, variable, _, universal) in hoistable.iter().rev() {
                    combined = if *universal {
                        Formula::forall(*variable, combined)
                    } else {
                        Formula::exists(*variable, combined)
                    };
                }
                return (combined, true);
            }
            let rebuilt = if is_conjunction {
                Formula::And(rewritten)
            } else {
                Formula::Or(rewritten)
            };
            (rebuilt, changed)
        }
        Formula::Neg(inner) => {
            let (inner, changed) = pull_vacuous_quantifiers_once(inner);
            (Formula::neg(inner), changed)
        }
        Formula::Implies(left, right) => {
            let (left, left_changed) = pull_vacuous_quantifiers_once(left);
            let (right, right_changed) = pull_vacuous_quantifiers_once(right);
            (Formula::implies(left, right), left_changed || right_changed)
        }
        Formula::Iff(left, right) => {
            let (left, left_changed) = pull_vacuous_quantifiers_once(left);
            let (right, right_changed) = pull_vacuous_quantifiers_once(right);
            (Formula::iff(left, right), left_changed || right_changed)
        }
        Formula::Forall(variable, body) => {
            let (body, changed) = pull_vacuous_quantifiers_once(body);
            (Formula::forall(*variable, body), changed)
        }
        Formula::Exists(variable, body) => {
            let (body, changed) = pull_vacuous_quantifiers_once(body);
            (Formula::exists(*variable, body), changed)
        }
        _ => (formula.clone(), false),
    }
}

/// How a definition body may be matched against a candidate block.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CoreMatchMode {
    /// `And`/`Or` operands must line up position by position and variable names must match.
    OrderedIdentity,
    /// `And`/`Or` operands must line up position by position.
    Ordered,
    /// Operands may be permuted, but every pattern variable must map to the same variable name.
    Identity,
    /// Operands may be permuted freely.
    Permuting,
}

pub(super) fn replace_one_definition(
    source: &Formula,
    definition: &CoreDefinition,
    mode: CoreMatchMode,
    source_var_names: &HashMap<VarId, String>,
) -> (Formula, bool) {
    let (transformed, replaced) = match source {
        Formula::Atom(_) | Formula::True | Formula::False => (source.clone(), false),
        Formula::Neg(inner) => {
            let (inner, replaced) =
                replace_one_definition(inner, definition, mode, source_var_names);
            (Formula::neg(inner), replaced)
        }
        Formula::And(parts) => {
            let mut replaced = false;
            let parts = parts
                .iter()
                .map(|part| {
                    let (part, part_replaced) =
                        replace_one_definition(part, definition, mode, source_var_names);
                    replaced |= part_replaced;
                    part
                })
                .collect();
            (Formula::And(parts), replaced)
        }
        Formula::Or(parts) => {
            let mut replaced = false;
            let parts = parts
                .iter()
                .map(|part| {
                    let (part, part_replaced) =
                        replace_one_definition(part, definition, mode, source_var_names);
                    replaced |= part_replaced;
                    part
                })
                .collect();
            (Formula::Or(parts), replaced)
        }
        Formula::Implies(left, right) => {
            let (left, left_replaced) =
                replace_one_definition(left, definition, mode, source_var_names);
            let (right, right_replaced) =
                replace_one_definition(right, definition, mode, source_var_names);
            (
                Formula::implies(left, right),
                left_replaced || right_replaced,
            )
        }
        Formula::Iff(left, right) => {
            let (left, left_replaced) =
                replace_one_definition(left, definition, mode, source_var_names);
            let (right, right_replaced) =
                replace_one_definition(right, definition, mode, source_var_names);
            (Formula::iff(left, right), left_replaced || right_replaced)
        }
        Formula::Forall(var, body) => {
            let (body, replaced) = replace_one_definition(body, definition, mode, source_var_names);
            (Formula::forall(*var, body), replaced)
        }
        Formula::Exists(var, body) => {
            let (body, replaced) = replace_one_definition(body, definition, mode, source_var_names);
            (Formula::exists(*var, body), replaced)
        }
    };

    let mut mapping = HashMap::new();
    let matches = match mode {
        CoreMatchMode::OrderedIdentity | CoreMatchMode::Ordered => {
            match_core_ordered(&definition.rhs, &transformed, &mut mapping)
        }
        CoreMatchMode::Identity | CoreMatchMode::Permuting => {
            match_core_formula_mode(&definition.rhs, &transformed, &mut mapping, mode)
        }
    };
    let is_identity = match mode {
        CoreMatchMode::OrderedIdentity | CoreMatchMode::Identity => {
            is_identity_mapping(&mapping, &definition.var_names, source_var_names)
        }
        _ => true,
    };
    if matches
        && is_identity
        && let Some(head) = apply_core_definition_head(&definition.head, &mapping)
    {
        (Formula::atom(head), true)
    } else {
        (transformed, replaced)
    }
}

/// Whether every binding maps a pattern variable to a target variable with the same name.
/// Falling back to VarId identity when variable names are not available.
pub(super) fn is_identity_mapping(
    mapping: &HashMap<VarId, Term>,
    def_var_names: &HashMap<VarId, String>,
    source_var_names: &HashMap<VarId, String>,
) -> bool {
    let mut seen_targets = HashSet::with_capacity(mapping.len());
    mapping.iter().all(|(variable, term)| match term {
        Term::Var(other) => {
            if !seen_targets.insert(*other) {
                return false;
            }
            match (def_var_names.get(variable), source_var_names.get(other)) {
                (Some(def_name), Some(src_name)) => def_name == src_name,
                _ => variable == other,
            }
        }
        _ => false,
    })
}

pub(super) fn apply_core_definition_head(
    head: &Atom,
    mapping: &HashMap<VarId, Term>,
) -> Option<Atom> {
    fn apply_term(term: &Term, mapping: &HashMap<VarId, Term>) -> Option<Term> {
        match term {
            Term::Var(var) => mapping.get(var).cloned(),
            Term::App(symbol, args) => Some(Term::App(
                *symbol,
                args.iter()
                    .map(|arg| apply_term(arg, mapping))
                    .collect::<Option<Vec<_>>>()?,
            )),
        }
    }
    match head {
        Atom::Pred(symbol, args) => Some(Atom::Pred(
            *symbol,
            args.iter()
                .map(|arg| apply_term(arg, mapping))
                .collect::<Option<Vec<_>>>()?,
        )),
        Atom::Eq(_, _) => None,
    }
}

pub(super) fn match_core_formula(
    pattern: &Formula,
    target: &Formula,
    mapping: &mut HashMap<VarId, Term>,
) -> bool {
    match_core_formula_mode(pattern, target, mapping, CoreMatchMode::Permuting)
}

/// Match a definition body against a candidate block under `mode`.
///
/// [`CoreMatchMode::Ordered`] compares `And`/`Or` operands position by
/// position; the other modes flatten the connective and match the operand
/// multisets. Flattening is what makes a definition written with three
/// conjuncts match a block the prover emitted as a left-associative binary
/// tree, and operand permutation is what lets it match a block whose conjuncts
/// the prover reordered.
pub(super) fn match_core_formula_mode(
    pattern: &Formula,
    target: &Formula,
    mapping: &mut HashMap<VarId, Term>,
    mode: CoreMatchMode,
) -> bool {
    match (pattern, target) {
        (Formula::Atom(pattern), Formula::Atom(target)) => {
            match_core_atom(pattern, target, mapping)
        }
        (Formula::Neg(pattern), Formula::Neg(target)) => {
            match_core_formula_mode(pattern, target, mapping, mode)
        }
        (Formula::And(_), Formula::And(_)) | (Formula::Or(_), Formula::Or(_)) => {
            if mode == CoreMatchMode::Ordered || mode == CoreMatchMode::OrderedIdentity {
                return match_core_ordered(pattern, target, mapping);
            }
            let connective = if matches!(pattern, Formula::And(_)) {
                CoreConnective::And
            } else {
                CoreConnective::Or
            };
            let patterns = flatten_core_parts(pattern, connective);
            let targets = flatten_core_parts(target, connective);
            match_core_multiset(&patterns, &targets, mapping)
        }
        (
            Formula::Implies(pattern_left, pattern_right),
            Formula::Implies(target_left, target_right),
        )
        | (Formula::Iff(pattern_left, pattern_right), Formula::Iff(target_left, target_right)) => {
            match_core_formula_mode(pattern_left, target_left, mapping, mode)
                && match_core_formula_mode(pattern_right, target_right, mapping, mode)
        }
        (Formula::Forall(pattern_var, pattern_body), Formula::Forall(target_var, target_body))
        | (Formula::Exists(pattern_var, pattern_body), Formula::Exists(target_var, target_body)) => {
            // Bound variables are alpha-equivalent, not substitution
            // variables. Temporarily record their correspondence while
            // matching the body and restore any outer mapping afterwards.
            let previous = mapping.insert(*pattern_var, Term::Var(*target_var));
            let matched = match_core_formula_mode(pattern_body, target_body, mapping, mode);
            match previous {
                Some(term) => {
                    mapping.insert(*pattern_var, term);
                }
                None => {
                    mapping.remove(pattern_var);
                }
            }
            matched
        }
        (Formula::True, Formula::True) | (Formula::False, Formula::False) => true,
        _ => false,
    }
}

/// Pairwise operand comparison that keeps `And`/`Or` grouping and order.
///
/// Only the definition's own operand sequence is accepted, which is what makes
/// it able to tell two mirror-image definitions apart; see
/// [`CoreMatchMode::Ordered`].
pub(super) fn match_core_ordered(
    pattern: &Formula,
    target: &Formula,
    mapping: &mut HashMap<VarId, Term>,
) -> bool {
    match (pattern, target) {
        (Formula::And(xs), Formula::And(ys)) | (Formula::Or(xs), Formula::Or(ys)) => {
            xs.len() == ys.len()
                && std::iter::zip(xs, ys)
                    .all(|(x, y)| match_core_formula_mode(x, y, mapping, CoreMatchMode::Ordered))
        }
        _ => match_core_formula_mode(pattern, target, mapping, CoreMatchMode::Ordered),
    }
}

#[derive(Clone, Copy)]
pub(super) enum CoreConnective {
    And,
    Or,
}

pub(super) fn flatten_core_parts(formula: &Formula, connective: CoreConnective) -> Vec<&Formula> {
    let mut output = Vec::new();
    let mut pending = vec![formula];
    while let Some(current) = pending.pop() {
        let matching = match (connective, current) {
            (CoreConnective::And, Formula::And(parts))
            | (CoreConnective::Or, Formula::Or(parts)) => Some(parts),
            _ => None,
        };
        if let Some(parts) = matching {
            pending.extend(parts.iter());
        } else {
            output.push(current);
        }
    }
    output
}

pub(super) fn match_core_multiset(
    patterns: &[&Formula],
    targets: &[&Formula],
    mapping: &mut HashMap<VarId, Term>,
) -> bool {
    if patterns.len() != targets.len() {
        return false;
    }
    fn visit(
        patterns: &[&Formula],
        targets: &[&Formula],
        index: usize,
        used: &mut [bool],
        mapping: &mut HashMap<VarId, Term>,
    ) -> bool {
        if index == patterns.len() {
            return true;
        }
        for target_idx in 0..targets.len() {
            if used[target_idx] {
                continue;
            }
            let mut next_mapping = mapping.clone();
            if match_core_formula(patterns[index], targets[target_idx], &mut next_mapping) {
                used[target_idx] = true;
                if visit(patterns, targets, index + 1, used, &mut next_mapping) {
                    *mapping = next_mapping;
                    return true;
                }
                used[target_idx] = false;
            }
        }
        false
    }
    visit(
        patterns,
        targets,
        0,
        &mut vec![false; targets.len()],
        mapping,
    )
}

pub(super) fn match_core_atom(
    pattern: &Atom,
    target: &Atom,
    mapping: &mut HashMap<VarId, Term>,
) -> bool {
    match (pattern, target) {
        (Atom::Pred(pattern_symbol, pattern_args), Atom::Pred(target_symbol, target_args)) => {
            pattern_symbol == target_symbol
                && pattern_args.len() == target_args.len()
                && pattern_args
                    .iter()
                    .zip(target_args)
                    .all(|(pattern, target)| match_core_term(pattern, target, mapping))
        }
        (Atom::Eq(pattern_left, pattern_right), Atom::Eq(target_left, target_right)) => {
            match_core_term(pattern_left, target_left, mapping)
                && match_core_term(pattern_right, target_right, mapping)
        }
        _ => false,
    }
}

pub(super) fn match_core_term(
    pattern: &Term,
    target: &Term,
    mapping: &mut HashMap<VarId, Term>,
) -> bool {
    match (pattern, target) {
        (Term::Var(pattern), target) => {
            if let Some(mapped) = mapping.get(pattern) {
                mapped == target
            } else {
                mapping.insert(*pattern, target.clone());
                true
            }
        }
        (Term::App(pattern_symbol, pattern_args), Term::App(target_symbol, target_args)) => {
            pattern_symbol == target_symbol
                && pattern_args.len() == target_args.len()
                && pattern_args
                    .iter()
                    .zip(target_args)
                    .all(|(pattern, target)| match_core_term(pattern, target, mapping))
        }
        _ => false,
    }
}
