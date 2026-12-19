//! Skolemisation step verification and axiom matching (extracted from lib.rs; semantics unchanged).

use super::*;

pub(super) fn verify_skolemisation(
    node: &Node<'_>,
    dag: &Dag<'_>,
    parent_indices: &[usize],
    parents: &[Formula],
    conclusion: &Formula,
    context: SkolemVerificationContext<'_>,
) -> KernelVerdict {
    let SkolemVerificationContext {
        symbols,
        declared_function_symbols,
        skolem_axioms,
        certified_skolemisations,
        limits,
    } = context;
    let declared_symbols = node
        .formula
        .annotations()
        .map(|annotations| annotations.new_symbols())
        .unwrap_or_default();
    let is_e_skolemize = node.rule == Some("skolemize");
    if is_e_skolemize && parent_indices.len() > 1 {
        return KernelVerdict::Inconclusive(
            "strict `skolemize` verification currently supports one parent".into(),
        );
    }
    if parent_indices.len() > 1 && parents.len() > 1 {
        return verify_multi_parent_skolemisation(
            node,
            parent_indices,
            parents,
            conclusion,
            symbols,
            skolem_axioms,
            limits,
        );
    }
    let annotation = if is_e_skolemize {
        let Some(annotations) = node.formula.annotations() else {
            return KernelVerdict::Inconclusive("`skolemize` node has no annotations".into());
        };
        let Some(info) = annotations.skolemize_info() else {
            return KernelVerdict::Inconclusive(
                "strict `skolemize` verification requires skolemize(...) metadata".into(),
            );
        };
        if declared_symbols.len() != 1 || declared_symbols[0] != info.skolem_symbol {
            return KernelVerdict::Rejected(
                "`skolemize` metadata must declare exactly its witness symbol".into(),
            );
        }
        Some(SkolemAnnotation {
            variable: info.var.to_string(),
            symbol: info.skolem_symbol.to_string(),
            arguments: info.args.iter().map(|arg| (*arg).to_string()).collect(),
        })
    } else {
        None
    };
    if !declared_symbols.is_empty() && !is_e_skolemize {
        return KernelVerdict::Rejected(
            "Skolemization with declared new symbols must cite its Skolem axioms".into(),
        );
    }
    if parent_indices.len() != 1 || parents.len() != 1 {
        return KernelVerdict::Inconclusive(
            "strict kernel currently supports single-parent Skolemization".into(),
        );
    }
    let parent_ast = dag.nodes[parent_indices[0]].formula;
    let Some(parent_fof) = parent_ast.as_fof() else {
        return KernelVerdict::Inconclusive("Skolemization parent is not FOF".into());
    };
    let Some(node_fof) = node.formula.as_fof() else {
        return KernelVerdict::Inconclusive("Skolemization conclusion is not FOF".into());
    };
    let (FOFStatement::Logical(parent_formula), FOFStatement::Logical(step_formula)) =
        (&parent_fof.formula, &node_fof.formula)
    else {
        return KernelVerdict::Inconclusive("Skolemization sequents are unsupported".into());
    };
    let mut parent_symbols = HashSet::new();
    collect_function_symbols_formula(parent_formula, &mut parent_symbols);
    let mut step_symbols = HashSet::new();
    collect_function_symbols_formula(step_formula, &mut step_symbols);
    // Freshness is relative to the problem and previously declared symbols,
    // not every symbol that happened to occur in an earlier proof node. An
    // independent instantiation may legally use an arbitrary constant before
    // a separate Skolemization node introduces that same symbol.
    let fresh: HashSet<String> = step_symbols
        .difference(&parent_symbols)
        .filter(|symbol| !declared_function_symbols.contains(*symbol))
        .cloned()
        .collect();
    if fresh.is_empty() {
        if is_e_skolemize {
            return KernelVerdict::Inconclusive(
                "`skolemize` conclusion introduces no fresh witness symbol".into(),
            );
        }
        // The Skolem symbols were introduced by an earlier step in this
        // proof (duplicate skolemisation of one source along two
        // clausification paths). Re-certify only the exact already
        // established (parent, conclusion) pair: identical premises
        // re-derived identically create no new witness roles, while a
        // reused symbol for a different existential still falls through
        // to the fail-closed path below.
        let pair = (
            format!("{}", parent_fof.formula),
            format!("{}", node_fof.formula),
        );
        if certified_skolemisations.contains(&pair) {
            return KernelVerdict::Certified;
        }
        // A vacuous existential (one whose binder variable does not occur in
        // its matrix) can be eliminated without introducing a fresh symbol:
        // `?[X] : c` is logically equivalent to `c`. Reuse the exact Skolem
        // matcher so only genuinely vacuous binders are accepted; any
        // non-vacuous existential still requires a fresh symbol and fails
        // closed below.
        if contains_skolemizable_existential(parent_formula, true) {
            let mut state = SkolemMatch::new(fresh.clone(), limits.max_skolem_steps);
            if match_skolem_formula(parent_formula, step_formula, &mut state) {
                if state.exhausted.get() {
                    return KernelVerdict::Inconclusive(
                        "Skolemization exceeded strict matching-step limit".into(),
                    );
                }
                if state.used_symbols == fresh {
                    certified_skolemisations.insert(pair);
                    return KernelVerdict::Certified;
                }
            } else if state.exhausted.get() {
                return KernelVerdict::Inconclusive(
                    "Skolemization exceeded strict matching-step limit".into(),
                );
            }
        }
        return verify_existential_free_identity(parents, conclusion);
    }
    if is_e_skolemize && !contains_skolemizable_existential(parent_formula, true) {
        return KernelVerdict::Inconclusive(
            "`skolemize` metadata names no eliminable existential".into(),
        );
    }
    if is_e_skolemize
        && (fresh.len() != 1 || !fresh.contains(&annotation.as_ref().expect("E metadata").symbol))
    {
        return KernelVerdict::Rejected(
            "`skolemize` metadata must describe the sole fresh witness".into(),
        );
    }
    if !contains_skolemizable_existential(parent_formula, true) {
        return KernelVerdict::Inconclusive(
            "Skolemization introduced symbols without an existential parent".into(),
        );
    }
    let mut state = SkolemMatch::new(fresh.clone(), limits.max_skolem_steps);
    state.annotation = annotation;
    if !match_skolem_formula(parent_formula, step_formula, &mut state) {
        if state.exhausted.get() {
            return KernelVerdict::Inconclusive(
                "Skolemization exceeded strict matching-step limit".into(),
            );
        }
        return KernelVerdict::Rejected(format!(
            "node `{}` is not an exact Skolemization of its parent",
            node.name
        ));
    }
    if let Some(annotation) = &state.annotation
        && !validate_skolem_annotation(annotation, &state)
    {
        return KernelVerdict::Rejected(format!(
            "node `{}` has inconsistent skolemize(...) metadata",
            node.name
        ));
    }
    if state.used_symbols != fresh {
        return KernelVerdict::Rejected(format!(
            "node `{}` does not use exactly its fresh Skolem symbols",
            node.name
        ));
    }
    certified_skolemisations.insert((
        format!("{}", parent_fof.formula),
        format!("{}", node_fof.formula),
    ));
    KernelVerdict::Certified
}

pub(super) fn validate_skolem_annotation(
    annotation: &SkolemAnnotation,
    state: &SkolemMatch,
) -> bool {
    let Some((symbol, arguments)) = state.existential_witnesses.get(&annotation.variable) else {
        return false;
    };
    if symbol != &annotation.symbol {
        return false;
    }
    if arguments == &annotation.arguments {
        return true;
    }
    let mapped_args: Vec<_> = annotation
        .arguments
        .iter()
        .map(|arg| state.universal_history.get(arg).unwrap_or(arg).clone())
        .collect();
    arguments == &mapped_args
}

pub(super) struct SkolemVerificationContext<'a> {
    pub(super) symbols: &'a SymbolTable,
    pub(super) declared_function_symbols: &'a HashSet<String>,
    pub(super) skolem_axioms: &'a HashMap<usize, OwnedSkolemAxiom>,
    pub(super) certified_skolemisations: &'a mut HashSet<(String, String)>,
    pub(super) limits: VerificationLimits,
}

#[derive(Clone)]
pub(super) struct OwnedSkolemAxiom {
    universals: Vec<VarId>,
    existentials: Vec<VarId>,
    antecedent: Formula,
    consequent: Formula,
    pub(super) fresh_symbols: HashSet<mrs_core::SymbolId>,
}

pub(super) fn extract_skolem_axiom(
    formula: &Formula,
    symbols: &SymbolTable,
    declared_function_symbols: &HashSet<String>,
    limits: VerificationLimits,
) -> Result<OwnedSkolemAxiom, KernelVerdict> {
    if formula_size(formula) > limits.max_formula_nodes {
        return Err(KernelVerdict::Inconclusive(
            "Skolem axiom exceeds strict formula-size limit".into(),
        ));
    }
    let (universals, body) = leading_foralls_owned(formula);
    let Formula::Implies(left, right) = body else {
        return Err(KernelVerdict::Inconclusive(
            "Skolem axiom must be an implication".into(),
        ));
    };
    let (existentials, antecedent) = leading_exists_owned(&left);
    if existentials.is_empty() {
        return Err(KernelVerdict::Inconclusive(
            "Skolem axiom has no existential antecedent".into(),
        ));
    }

    let allowed_antecedent_vars = universals
        .iter()
        .chain(&existentials)
        .copied()
        .collect::<std::collections::HashSet<_>>();
    let allowed_consequent_vars = universals
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    if !antecedent
        .free_vars()
        .iter()
        .all(|var| allowed_antecedent_vars.contains(var))
        || !right
            .free_vars()
            .iter()
            .all(|var| allowed_consequent_vars.contains(var))
    {
        return Err(KernelVerdict::Rejected(
            "Skolem axiom contains variables outside its declared scope".into(),
        ));
    }

    let antecedent_symbols = formula_function_symbols(&antecedent);
    let consequent_symbols = formula_function_symbols(&right);
    let fresh_symbols: HashSet<_> = consequent_symbols
        .difference(&antecedent_symbols)
        .copied()
        .collect();
    if fresh_symbols.len() != existentials.len() || fresh_symbols.is_empty() {
        return Err(KernelVerdict::Rejected(
            "Skolem axiom must introduce one fresh function per existential".into(),
        ));
    }
    if fresh_symbols
        .iter()
        .any(|symbol| declared_function_symbols.contains(symbols.resolve(*symbol)))
    {
        return Err(KernelVerdict::Rejected(
            "Skolem axiom reuses an already-declared function symbol".into(),
        ));
    }

    let universals_set = universals.iter().copied().collect::<HashSet<_>>();
    let existentials_set = existentials.iter().copied().collect::<HashSet<_>>();
    let mut state = AxiomMatch::default();
    let mut universal_map = universals
        .iter()
        .copied()
        .map(|var| (var, var))
        .collect::<HashMap<_, _>>();
    if !match_axiom_formula(
        &antecedent,
        &right,
        &universals_set,
        &existentials_set,
        &mut universal_map,
        &mut state,
    ) {
        return Err(KernelVerdict::Rejected(
            "Skolem axiom consequent does not preserve its matrix".into(),
        ));
    }
    if state
        .universal_terms
        .iter()
        .any(|(var, term)| term != &Term::Var(*universal_map.get(var).unwrap_or(var)))
    {
        return Err(KernelVerdict::Rejected(
            "Skolem axiom consequent changes its universal matrix variables".into(),
        ));
    }
    if state.existential_terms.len() != existentials.len()
        || state.existential_terms.values().any(|term| {
            let Some((symbol, args)) = function_application(term) else {
                return true;
            };
            if !fresh_symbols.contains(&symbol) || args.len() != universals.len() {
                return true;
            }
            args.iter()
                .zip(&universals)
                .any(|(arg, universal)| !matches!(arg, Term::Var(var) if var == universal))
        })
    {
        return Err(KernelVerdict::Rejected(
            "Skolem axiom witness has invalid symbol, arity, or scope".into(),
        ));
    }
    Ok(OwnedSkolemAxiom {
        universals,
        existentials,
        antecedent,
        consequent: *right,
        fresh_symbols,
    })
}

pub(super) fn verify_multi_parent_skolemisation(
    node: &Node<'_>,
    parent_indices: &[usize],
    parents: &[Formula],
    conclusion: &Formula,
    symbols: &SymbolTable,
    skolem_axioms: &HashMap<usize, OwnedSkolemAxiom>,
    limits: VerificationLimits,
) -> KernelVerdict {
    let Some(annotations) = node.formula.annotations() else {
        return KernelVerdict::Inconclusive("multi-parent Skolemization has no annotations".into());
    };
    let declared = annotations
        .new_symbols()
        .into_iter()
        .filter_map(|symbol| symbols.resolve_name(symbol))
        .collect::<HashSet<_>>();
    if declared.is_empty() {
        return KernelVerdict::Inconclusive(
            "multi-parent Skolemization must declare new Skolem symbols".into(),
        );
    }
    let sources = parent_indices
        .iter()
        .enumerate()
        .filter_map(|(position, index)| (!skolem_axioms.contains_key(index)).then_some(position))
        .collect::<Vec<_>>();
    if sources.len() != 1 {
        return KernelVerdict::Inconclusive(
            "multi-parent Skolemization requires exactly one source parent".into(),
        );
    }
    let source_position = sources[0];
    let mut axiom_ids = parent_indices
        .iter()
        .enumerate()
        .filter_map(|(position, index)| (position != source_position).then_some(*index))
        .collect::<Vec<_>>();
    if axiom_ids.is_empty() {
        return KernelVerdict::Inconclusive(
            "multi-parent Skolemization requires at least one Skolem axiom".into(),
        );
    }
    let mut union = HashSet::new();
    for id in &axiom_ids {
        let Some(axiom) = skolem_axioms.get(id) else {
            return KernelVerdict::Inconclusive("Skolem axiom parent was not validated".into());
        };
        union.extend(axiom.fresh_symbols.iter().copied());
    }
    if union != declared {
        return KernelVerdict::Rejected(
            "multi-parent Skolemization declaration does not match axiom symbols".into(),
        );
    }

    let mut current = parents[source_position].clone();
    let mut steps = 0;
    let mut exhausted = false;
    while !axiom_ids.is_empty() {
        let mut progressed = false;
        let mut remaining = Vec::new();
        for id in axiom_ids {
            let axiom = skolem_axioms.get(&id).expect("validated axiom parent");
            if let Some(rewritten) =
                apply_owned_skolem_axiom(&current, axiom, limits, &mut steps, &mut exhausted)
            {
                current = rewritten;
                progressed = true;
            } else {
                remaining.push(id);
            }
        }
        if !progressed {
            if exhausted {
                return KernelVerdict::Inconclusive(
                    "multi-parent Skolemization exceeded strict matching-step limit".into(),
                );
            }
            return KernelVerdict::Rejected(format!(
                "multi-parent Skolemization node `{}` cannot apply all cited axioms",
                node.name
            ));
        }
        axiom_ids = remaining;
    }
    if alpha_equiv(&current, conclusion) {
        KernelVerdict::Certified
    } else {
        KernelVerdict::Rejected(format!(
            "multi-parent Skolemization node `{}` conclusion mismatch",
            node.name
        ))
    }
}

pub(super) fn apply_owned_skolem_axiom(
    formula: &Formula,
    axiom: &OwnedSkolemAxiom,
    limits: VerificationLimits,
    steps: &mut usize,
    exhausted: &mut bool,
) -> Option<Formula> {
    let shift = max_formula_var(formula)
        .max(max_formula_var(&axiom.consequent))
        .max(max_formula_var(&axiom.antecedent))
        .saturating_add(1);
    let axiom = shift_owned_axiom(axiom, shift);
    apply_owned_skolem_axiom_walk(formula, &axiom, steps, limits.max_skolem_steps, exhausted)
}

pub(super) fn apply_owned_skolem_axiom_walk(
    formula: &Formula,
    axiom: &OwnedSkolemAxiom,
    steps: &mut usize,
    limit: usize,
    exhausted: &mut bool,
) -> Option<Formula> {
    *steps += 1;
    if *steps > limit {
        *exhausted = true;
        return None;
    }
    let (target_existentials, target_body) = leading_exists_owned(formula);
    if target_existentials.len() == axiom.existentials.len() {
        let mut existential_map = HashMap::new();
        for (pattern, target) in axiom.existentials.iter().zip(&target_existentials) {
            existential_map.insert(*pattern, *target);
        }
        let mut state = AxiomMatch::default();
        let universals = axiom.universals.iter().copied().collect::<HashSet<_>>();
        let existentials = axiom.existentials.iter().copied().collect::<HashSet<_>>();
        if match_axiom_formula(
            &axiom.antecedent,
            &target_body,
            &universals,
            &existentials,
            &mut existential_map,
            &mut state,
        ) && state.universal_terms.len() == axiom.universals.len()
            && state
                .existential_terms
                .iter()
                .all(|(pattern, term)| matches!(term, Term::Var(var) if existential_map.get(pattern) == Some(var)))
        {
            let mut substitution = Substitution::new();
            for (var, term) in state.universal_terms {
                substitution.bind(var, term);
            }
            return Some(substitution.apply_formula(&axiom.consequent));
        }
    }

    match formula {
        Formula::Neg(inner) => Some(Formula::neg(apply_owned_skolem_axiom_walk(
            inner, axiom, steps, limit, exhausted,
        )?)),
        Formula::And(parts) => rewrite_owned_children(parts, axiom, steps, limit, exhausted, true),
        Formula::Or(parts) => rewrite_owned_children(parts, axiom, steps, limit, exhausted, false),
        Formula::Implies(left, right) => {
            if let Some(left) = apply_owned_skolem_axiom_walk(left, axiom, steps, limit, exhausted)
            {
                Some(Formula::implies(left, (**right).clone()))
            } else {
                Some(Formula::implies(
                    (**left).clone(),
                    apply_owned_skolem_axiom_walk(right, axiom, steps, limit, exhausted)?,
                ))
            }
        }
        Formula::Iff(left, right) => {
            if let Some(left) = apply_owned_skolem_axiom_walk(left, axiom, steps, limit, exhausted)
            {
                Some(Formula::iff(left, (**right).clone()))
            } else {
                Some(Formula::iff(
                    (**left).clone(),
                    apply_owned_skolem_axiom_walk(right, axiom, steps, limit, exhausted)?,
                ))
            }
        }
        Formula::Forall(var, body) => Some(Formula::forall(
            *var,
            apply_owned_skolem_axiom_walk(body, axiom, steps, limit, exhausted)?,
        )),
        Formula::Exists(var, body) => Some(Formula::exists(
            *var,
            apply_owned_skolem_axiom_walk(body, axiom, steps, limit, exhausted)?,
        )),
        Formula::Atom(_) | Formula::True | Formula::False => None,
    }
}

pub(super) fn rewrite_owned_children(
    parts: &[Formula],
    axiom: &OwnedSkolemAxiom,
    steps: &mut usize,
    limit: usize,
    exhausted: &mut bool,
    conjunction: bool,
) -> Option<Formula> {
    for index in 0..parts.len() {
        if let Some(rewritten) =
            apply_owned_skolem_axiom_walk(&parts[index], axiom, steps, limit, exhausted)
        {
            let mut next = parts.to_vec();
            next[index] = rewritten;
            return Some(if conjunction {
                Formula::And(next)
            } else {
                Formula::Or(next)
            });
        }
    }
    None
}

pub(super) fn leading_foralls_owned(formula: &Formula) -> (Vec<VarId>, Formula) {
    let mut vars = Vec::new();
    let mut current = formula.clone();
    while let Formula::Forall(var, body) = current {
        vars.push(var);
        current = *body;
    }
    (vars, current)
}

pub(super) fn leading_exists_owned(formula: &Formula) -> (Vec<VarId>, Formula) {
    let mut vars = Vec::new();
    let mut current = formula.clone();
    while let Formula::Exists(var, body) = current {
        vars.push(var);
        current = *body;
    }
    (vars, current)
}

pub(super) fn max_formula_var(formula: &Formula) -> VarId {
    fn visit_term(term: &Term, max: &mut VarId) {
        match term {
            Term::Var(var) => *max = (*max).max(*var),
            Term::App(_, args) => args.iter().for_each(|arg| visit_term(arg, max)),
        }
    }
    fn visit(formula: &Formula, max: &mut VarId) {
        match formula {
            Formula::Atom(Atom::Pred(_, args)) => args.iter().for_each(|arg| visit_term(arg, max)),
            Formula::Atom(Atom::Eq(left, right)) => {
                visit_term(left, max);
                visit_term(right, max);
            }
            Formula::Neg(inner) | Formula::Forall(_, inner) | Formula::Exists(_, inner) => {
                visit(inner, max)
            }
            Formula::And(parts) | Formula::Or(parts) => {
                parts.iter().for_each(|part| visit(part, max))
            }
            Formula::Implies(left, right) | Formula::Iff(left, right) => {
                visit(left, max);
                visit(right, max);
            }
            Formula::True | Formula::False => {}
        }
    }
    let mut max = 0;
    visit(formula, &mut max);
    max
}

pub(super) fn shift_owned_axiom(axiom: &OwnedSkolemAxiom, shift: VarId) -> OwnedSkolemAxiom {
    OwnedSkolemAxiom {
        universals: axiom
            .universals
            .iter()
            .map(|var| var.saturating_add(shift))
            .collect(),
        existentials: axiom
            .existentials
            .iter()
            .map(|var| var.saturating_add(shift))
            .collect(),
        antecedent: shift_formula(&axiom.antecedent, shift),
        consequent: shift_formula(&axiom.consequent, shift),
        fresh_symbols: axiom.fresh_symbols.clone(),
    }
}

pub(super) fn shift_formula(formula: &Formula, shift: VarId) -> Formula {
    match formula {
        Formula::Atom(Atom::Pred(symbol, args)) => Formula::atom(Atom::Pred(
            *symbol,
            args.iter()
                .map(|arg| shift_owned_term(arg, shift))
                .collect(),
        )),
        Formula::Atom(Atom::Eq(left, right)) => Formula::atom(Atom::Eq(
            shift_owned_term(left, shift),
            shift_owned_term(right, shift),
        )),
        Formula::Neg(inner) => Formula::neg(shift_formula(inner, shift)),
        Formula::And(parts) => Formula::And(
            parts
                .iter()
                .map(|part| shift_formula(part, shift))
                .collect(),
        ),
        Formula::Or(parts) => Formula::Or(
            parts
                .iter()
                .map(|part| shift_formula(part, shift))
                .collect(),
        ),
        Formula::Implies(left, right) => {
            Formula::implies(shift_formula(left, shift), shift_formula(right, shift))
        }
        Formula::Iff(left, right) => {
            Formula::iff(shift_formula(left, shift), shift_formula(right, shift))
        }
        Formula::Forall(var, body) => {
            Formula::forall(var.saturating_add(shift), shift_formula(body, shift))
        }
        Formula::Exists(var, body) => {
            Formula::exists(var.saturating_add(shift), shift_formula(body, shift))
        }
        Formula::True => Formula::True,
        Formula::False => Formula::False,
    }
}

pub(super) fn shift_owned_term(term: &Term, shift: VarId) -> Term {
    match term {
        Term::Var(var) => Term::Var(var.saturating_add(shift)),
        Term::App(symbol, args) => Term::App(
            *symbol,
            args.iter()
                .map(|arg| shift_owned_term(arg, shift))
                .collect(),
        ),
    }
}

pub(super) fn formula_function_symbols(formula: &Formula) -> HashSet<mrs_core::SymbolId> {
    fn visit_term(value: &Term, symbols: &mut HashSet<mrs_core::SymbolId>) {
        if let Term::App(symbol, args) = value {
            symbols.insert(*symbol);
            for arg in args {
                visit_term(arg, symbols);
            }
        }
    }
    fn visit(formula: &Formula, symbols: &mut HashSet<mrs_core::SymbolId>) {
        match formula {
            Formula::Atom(Atom::Pred(_, args)) => {
                for arg in args {
                    visit_term(arg, symbols);
                }
            }
            Formula::Atom(Atom::Eq(left, right)) => {
                visit_term(left, symbols);
                visit_term(right, symbols);
            }
            Formula::Neg(inner) | Formula::Forall(_, inner) | Formula::Exists(_, inner) => {
                visit(inner, symbols)
            }
            Formula::And(parts) | Formula::Or(parts) => {
                for part in parts {
                    visit(part, symbols);
                }
            }
            Formula::Implies(left, right) | Formula::Iff(left, right) => {
                visit(left, symbols);
                visit(right, symbols);
            }
            Formula::True | Formula::False => {}
        }
    }
    let mut symbols = HashSet::new();
    visit(formula, &mut symbols);
    symbols
}

pub(super) fn function_application(term: &Term) -> Option<(mrs_core::SymbolId, &[Term])> {
    match term {
        Term::App(symbol, args) => Some((*symbol, args)),
        Term::Var(_) => None,
    }
}

#[derive(Clone, Default)]
pub(super) struct AxiomMatch {
    existential_terms: HashMap<VarId, Term>,
    universal_terms: HashMap<VarId, Term>,
}

pub(super) fn match_axiom_formula(
    pattern: &Formula,
    target: &Formula,
    universals: &HashSet<VarId>,
    existentials: &HashSet<VarId>,
    universal_map: &mut HashMap<VarId, VarId>,
    state: &mut AxiomMatch,
) -> bool {
    match (pattern, target) {
        (Formula::Atom(left), Formula::Atom(right)) => {
            match_axiom_atom(left, right, universals, existentials, universal_map, state)
        }
        (Formula::Neg(left), Formula::Neg(right)) => {
            match_axiom_formula(left, right, universals, existentials, universal_map, state)
        }
        (Formula::And(left), Formula::And(right)) | (Formula::Or(left), Formula::Or(right)) => {
            left.len() == right.len()
                && left.iter().zip(right).all(|(left, right)| {
                    match_axiom_formula(left, right, universals, existentials, universal_map, state)
                })
        }
        (Formula::Implies(left_a, left_b), Formula::Implies(right_a, right_b))
        | (Formula::Iff(left_a, left_b), Formula::Iff(right_a, right_b)) => {
            match_axiom_formula(
                left_a,
                right_a,
                universals,
                existentials,
                universal_map,
                state,
            ) && match_axiom_formula(
                left_b,
                right_b,
                universals,
                existentials,
                universal_map,
                state,
            )
        }
        (Formula::Forall(..), Formula::Forall(..)) | (Formula::Exists(..), Formula::Exists(..)) => {
            let (left_forall, left_vars, left_body) = quantifier_block(pattern);
            let (right_forall, right_vars, right_body) = quantifier_block(target);
            let mut context = AxiomMatchContext {
                universals,
                existentials,
                universal_map: universal_map.clone(),
                state: state.clone(),
            };
            left_forall == right_forall
                && left_vars.len() == right_vars.len()
                && match_axiom_quantifier_binders(
                    &left_vars,
                    &right_vars,
                    left_body,
                    right_body,
                    &mut context,
                )
                && {
                    *universal_map = context.universal_map;
                    *state = context.state;
                    true
                }
        }
        (Formula::True, Formula::True) | (Formula::False, Formula::False) => true,
        _ => false,
    }
}

pub(super) struct AxiomMatchContext<'a> {
    universals: &'a HashSet<VarId>,
    existentials: &'a HashSet<VarId>,
    universal_map: HashMap<VarId, VarId>,
    state: AxiomMatch,
}

pub(super) fn quantifier_block(formula: &Formula) -> (bool, Vec<VarId>, &Formula) {
    let mut current = formula;
    let forall = matches!(current, Formula::Forall(_, _));
    let mut vars = Vec::new();
    loop {
        match (forall, current) {
            (true, Formula::Forall(var, body)) | (false, Formula::Exists(var, body)) => {
                vars.push(*var);
                current = body;
            }
            _ => return (forall, vars, current),
        }
    }
}

pub(super) fn match_axiom_quantifier_binders(
    left_vars: &[VarId],
    right_vars: &[VarId],
    left_body: &Formula,
    right_body: &Formula,
    context: &mut AxiomMatchContext<'_>,
) -> bool {
    fn visit(
        index: usize,
        left_vars: &[VarId],
        right_vars: &[VarId],
        left_body: &Formula,
        right_body: &Formula,
        context: &mut AxiomMatchContext<'_>,
        used: &mut [bool],
    ) -> bool {
        if index == left_vars.len() {
            return match_axiom_formula(
                left_body,
                right_body,
                context.universals,
                context.existentials,
                &mut context.universal_map,
                &mut context.state,
            );
        }
        for target_index in 0..right_vars.len() {
            if used[target_index] {
                continue;
            }
            used[target_index] = true;
            let mut candidate = AxiomMatchContext {
                universals: context.universals,
                existentials: context.existentials,
                universal_map: context.universal_map.clone(),
                state: context.state.clone(),
            };
            candidate
                .universal_map
                .insert(left_vars[index], right_vars[target_index]);
            if visit(
                index + 1,
                left_vars,
                right_vars,
                left_body,
                right_body,
                &mut candidate,
                used,
            ) {
                *context = candidate;
                return true;
            }
            used[target_index] = false;
        }
        false
    }

    let mut used = vec![false; right_vars.len()];
    visit(
        0, left_vars, right_vars, left_body, right_body, context, &mut used,
    )
}

pub(super) fn match_axiom_atom(
    pattern: &Atom,
    target: &Atom,
    universals: &HashSet<VarId>,
    existentials: &HashSet<VarId>,
    universal_map: &mut HashMap<VarId, VarId>,
    state: &mut AxiomMatch,
) -> bool {
    match (pattern, target) {
        (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args)) => {
            left_symbol == right_symbol
                && left_args.len() == right_args.len()
                && left_args.iter().zip(right_args).all(|(left, right)| {
                    match_axiom_term(left, right, universals, existentials, universal_map, state)
                })
        }
        (Atom::Eq(left_a, left_b), Atom::Eq(right_a, right_b)) => {
            match_axiom_term(
                left_a,
                right_a,
                universals,
                existentials,
                universal_map,
                state,
            ) && match_axiom_term(
                left_b,
                right_b,
                universals,
                existentials,
                universal_map,
                state,
            )
        }
        _ => false,
    }
}

pub(super) fn match_axiom_term(
    pattern: &Term,
    target: &Term,
    universals: &HashSet<VarId>,
    existentials: &HashSet<VarId>,
    universal_map: &mut HashMap<VarId, VarId>,
    state: &mut AxiomMatch,
) -> bool {
    match pattern {
        Term::Var(var) if existentials.contains(var) => {
            if let Some(previous) = state.existential_terms.get(var) {
                previous == target
            } else {
                state.existential_terms.insert(*var, target.clone());
                true
            }
        }
        Term::Var(var) if universals.contains(var) => {
            if let Some(previous) = state.universal_terms.get(var) {
                previous == target
            } else {
                state.universal_terms.insert(*var, target.clone());
                true
            }
        }
        Term::Var(var) => target == &Term::Var(*universal_map.get(var).unwrap_or(var)),
        Term::App(symbol, args) => match target {
            Term::App(target_symbol, target_args) => {
                symbol == target_symbol
                    && args.len() == target_args.len()
                    && args.iter().zip(target_args).all(|(left, right)| {
                        match_axiom_term(
                            left,
                            right,
                            universals,
                            existentials,
                            universal_map,
                            state,
                        )
                    })
            }
            Term::Var(_) => false,
        },
    }
}

pub(super) fn collect_function_symbols(
    formula: &AnnotatedFormula<'_>,
    symbols: &mut HashSet<String>,
) {
    match formula {
        AnnotatedFormula::FOF(formula) => match &formula.formula {
            FOFStatement::Logical(formula) => collect_function_symbols_formula(formula, symbols),
            FOFStatement::Sequent(left, right) => {
                for formula in left.iter().chain(right) {
                    collect_function_symbols_formula(formula, symbols);
                }
            }
        },
        AnnotatedFormula::CNF(formula) => match &formula.formula {
            CNFStatement::Logical(formula) => collect_function_symbols_cnf(formula, symbols),
        },
        _ => {}
    }
}

pub(super) fn collect_function_symbols_formula(
    formula: &FOFFormula<'_>,
    symbols: &mut HashSet<String>,
) {
    match formula {
        FOFFormula::Atomic(atom) => match atom {
            FOFAtomicFormula::Plain(_, terms)
            | FOFAtomicFormula::Defined(_, terms)
            | FOFAtomicFormula::System(_, terms) => {
                for term in terms {
                    collect_function_symbols_term(term, symbols);
                }
            }
            FOFAtomicFormula::True | FOFAtomicFormula::False => {}
        },
        FOFFormula::Negation(inner) | FOFFormula::Parens(inner) => {
            collect_function_symbols_formula(inner, symbols)
        }
        FOFFormula::Quantified { formula, .. } => {
            collect_function_symbols_formula(formula, symbols)
        }
        FOFFormula::Binary { left, right, .. } => {
            collect_function_symbols_formula(left, symbols);
            collect_function_symbols_formula(right, symbols);
        }
        FOFFormula::Equality(left, right) | FOFFormula::Inequality(left, right) => {
            collect_function_symbols_term(left, symbols);
            collect_function_symbols_term(right, symbols);
        }
    }
}

pub(super) fn collect_function_symbols_cnf(
    formula: &CNFFormula<'_>,
    symbols: &mut HashSet<String>,
) {
    match formula {
        CNFFormula::Parens(inner) => collect_function_symbols_cnf(inner, symbols),
        CNFFormula::Disjunction(literals) => {
            for literal in literals {
                match literal {
                    CNFLiteral::Positive(atom) | CNFLiteral::Negative(atom) => match atom {
                        mrs_tptp::CNFAtomicFormula::Plain(_, terms)
                        | mrs_tptp::CNFAtomicFormula::Defined(_, terms)
                        | mrs_tptp::CNFAtomicFormula::System(_, terms) => {
                            for term in terms {
                                collect_function_symbols_term(term, symbols);
                            }
                        }
                        mrs_tptp::CNFAtomicFormula::True | mrs_tptp::CNFAtomicFormula::False => {}
                    },
                    CNFLiteral::Equality(left, right) | CNFLiteral::Inequality(left, right) => {
                        collect_function_symbols_term(left, symbols);
                        collect_function_symbols_term(right, symbols);
                    }
                }
            }
        }
    }
}

pub(super) fn collect_function_symbols_term(term: &FOFTerm<'_>, symbols: &mut HashSet<String>) {
    match term {
        FOFTerm::Function(name, args) => {
            symbols.insert(name.as_str().to_string());
            for arg in args {
                collect_function_symbols_term(arg, symbols);
            }
        }
        FOFTerm::DefinedFunction(name, args) => {
            symbols.insert(format!("${}", name.0));
            for arg in args {
                collect_function_symbols_term(arg, symbols);
            }
        }
        FOFTerm::SystemFunction(name, args) => {
            symbols.insert(format!("$${}", name.0));
            for arg in args {
                collect_function_symbols_term(arg, symbols);
            }
        }
        FOFTerm::Variable(_) | FOFTerm::Number(_) | FOFTerm::DistinctObject(_) => {}
    }
}

pub(super) fn collect_all_symbols(formula: &AnnotatedFormula<'_>, symbols: &mut HashSet<String>) {
    match formula {
        AnnotatedFormula::FOF(formula) => {
            if let FOFStatement::Logical(formula) = &formula.formula {
                collect_all_formula_symbols(formula, symbols);
            }
        }
        AnnotatedFormula::CNF(formula) => {
            let CNFStatement::Logical(formula) = &formula.formula;
            collect_all_cnf_symbols(formula, symbols);
        }
        _ => {}
    }
}

pub(super) fn collect_all_formula_symbols(formula: &FOFFormula<'_>, symbols: &mut HashSet<String>) {
    match formula {
        FOFFormula::Atomic(atom) => match atom {
            FOFAtomicFormula::Plain(name, terms) => {
                symbols.insert(name.as_str().to_string());
                for term in terms {
                    collect_all_term_symbols(term, symbols);
                }
            }
            FOFAtomicFormula::Defined(name, terms) => {
                symbols.insert(format!("${}", name.0));
                for term in terms {
                    collect_all_term_symbols(term, symbols);
                }
            }
            FOFAtomicFormula::System(name, terms) => {
                symbols.insert(format!("$${}", name.0));
                for term in terms {
                    collect_all_term_symbols(term, symbols);
                }
            }
            FOFAtomicFormula::True | FOFAtomicFormula::False => {}
        },
        FOFFormula::Negation(inner) | FOFFormula::Parens(inner) => {
            collect_all_formula_symbols(inner, symbols)
        }
        FOFFormula::Quantified { formula, .. } => collect_all_formula_symbols(formula, symbols),
        FOFFormula::Binary { left, right, .. } => {
            collect_all_formula_symbols(left, symbols);
            collect_all_formula_symbols(right, symbols);
        }
        FOFFormula::Equality(left, right) | FOFFormula::Inequality(left, right) => {
            collect_all_term_symbols(left, symbols);
            collect_all_term_symbols(right, symbols);
        }
    }
}

pub(super) fn collect_all_cnf_symbols(formula: &CNFFormula<'_>, symbols: &mut HashSet<String>) {
    match formula {
        CNFFormula::Parens(inner) => collect_all_cnf_symbols(inner, symbols),
        CNFFormula::Disjunction(literals) => {
            for literal in literals {
                match literal {
                    CNFLiteral::Positive(atom) | CNFLiteral::Negative(atom) => match atom {
                        mrs_tptp::CNFAtomicFormula::Plain(name, terms) => {
                            symbols.insert(name.as_str().to_string());
                            for term in terms {
                                collect_all_term_symbols(term, symbols);
                            }
                        }
                        mrs_tptp::CNFAtomicFormula::Defined(name, terms) => {
                            symbols.insert(format!("${}", name.0));
                            for term in terms {
                                collect_all_term_symbols(term, symbols);
                            }
                        }
                        mrs_tptp::CNFAtomicFormula::System(name, terms) => {
                            symbols.insert(format!("$${}", name.0));
                            for term in terms {
                                collect_all_term_symbols(term, symbols);
                            }
                        }
                        mrs_tptp::CNFAtomicFormula::True | mrs_tptp::CNFAtomicFormula::False => {}
                    },
                    CNFLiteral::Equality(left, right) | CNFLiteral::Inequality(left, right) => {
                        collect_all_term_symbols(left, symbols);
                        collect_all_term_symbols(right, symbols);
                    }
                }
            }
        }
    }
}

pub(super) fn collect_all_term_symbols(term: &FOFTerm<'_>, symbols: &mut HashSet<String>) {
    collect_function_symbols_term(term, symbols);
}

#[derive(Clone)]
pub(super) struct SkolemScope {
    allowed: HashSet<String>,
    required: HashSet<String>,
}

#[derive(Clone)]
pub(super) struct SkolemMatch {
    fresh_symbols: HashSet<String>,
    used_symbols: HashSet<String>,
    universal_map: HashMap<String, String>,
    universal_history: HashMap<String, String>,
    existential_terms: HashMap<String, String>,
    witness_owners: HashMap<String, String>,
    active_existentials: HashMap<String, SkolemScope>,
    active_universals: Vec<String>,
    steps: Rc<Cell<usize>>,
    step_limit: usize,
    exhausted: Rc<Cell<bool>>,
    annotation: Option<SkolemAnnotation>,
    existential_witnesses: HashMap<String, (String, Vec<String>)>,
}

#[derive(Clone)]
pub(super) struct SkolemAnnotation {
    variable: String,
    symbol: String,
    arguments: Vec<String>,
}

impl SkolemMatch {
    fn new(fresh_symbols: HashSet<String>, step_limit: usize) -> Self {
        Self {
            fresh_symbols,
            used_symbols: HashSet::new(),
            universal_map: HashMap::new(),
            universal_history: HashMap::new(),
            existential_terms: HashMap::new(),
            witness_owners: HashMap::new(),
            active_existentials: HashMap::new(),
            active_universals: Vec::new(),
            steps: Rc::new(Cell::new(0)),
            step_limit,
            exhausted: Rc::new(Cell::new(false)),
            annotation: None,
            existential_witnesses: HashMap::new(),
        }
    }

    fn charge(&self) -> bool {
        let steps = self.steps.get();
        if steps >= self.step_limit {
            self.exhausted.set(true);
            false
        } else {
            self.steps.set(steps + 1);
            true
        }
    }
}

pub(super) fn match_skolem_formula(
    parent: &FOFFormula<'_>,
    step: &FOFFormula<'_>,
    state: &mut SkolemMatch,
) -> bool {
    match_skolem_formula_with_polarity(parent, step, state, true)
}

pub(super) fn match_skolem_formula_with_polarity(
    parent: &FOFFormula<'_>,
    step: &FOFFormula<'_>,
    state: &mut SkolemMatch,
    polarity: bool,
) -> bool {
    if !state.charge() {
        return false;
    }
    let mut candidate = state.clone();
    if match_skolem_formula_inner(parent, step, &mut candidate, polarity) {
        *state = candidate;
        true
    } else {
        false
    }
}

pub(super) fn match_skolem_formula_inner(
    parent: &FOFFormula<'_>,
    step: &FOFFormula<'_>,
    state: &mut SkolemMatch,
    polarity: bool,
) -> bool {
    let (parent_prefix, parent_matrix) = leading_quantifiers(parent);
    let (step_prefix, step_matrix) = leading_quantifiers(step);
    let step_universals: Vec<String> = step_prefix
        .iter()
        .filter(|(quantifier, _)| is_effective_universal(*quantifier, polarity))
        .flat_map(|(_, variables)| variables.iter().cloned())
        .collect();
    let step_existentials: HashSet<String> = step_prefix
        .iter()
        .filter(|(quantifier, _)| !is_effective_universal(*quantifier, polarity))
        .flat_map(|(_, variables)| variables.iter().cloned())
        .collect();
    let step_existential_count = step_prefix
        .iter()
        .filter(|(quantifier, _)| !is_effective_universal(*quantifier, polarity))
        .map(|(_, variables)| variables.len())
        .sum::<usize>();

    // A Skolem step may remove effective existential binders, but it must not
    // reorder the binders that remain. In particular, moving a preserved
    // existential in front of a universal changes the quantifier scope and is
    // not a Skolemization of the parent. Preserved existential names are kept
    // as-is here; rejecting alpha-renamed variants is conservative, while
    // accepting a reordered scope would be unsound.
    let parent_prefix_vars = parent_prefix
        .iter()
        .flat_map(|(_, variables)| variables.iter())
        .collect::<HashSet<_>>();
    if step_existentials
        .iter()
        .any(|variable| !parent_prefix_vars.contains(variable))
    {
        return false;
    }
    let expected_prefix = parent_prefix
        .iter()
        .flat_map(|(quantifier, variables)| {
            variables
                .iter()
                .map(move |variable| (*quantifier, variable))
        })
        .filter(|(quantifier, variable)| {
            is_effective_universal(*quantifier, polarity) || step_existentials.contains(*variable)
        })
        .collect::<Vec<_>>();
    let step_prefix_vars = step_prefix
        .iter()
        .flat_map(|(quantifier, variables)| {
            variables
                .iter()
                .map(move |variable| (*quantifier, variable))
        })
        .collect::<Vec<_>>();
    if expected_prefix.len() != step_prefix_vars.len()
        || expected_prefix.iter().zip(&step_prefix_vars).any(
            |((parent_quantifier, parent_variable), (step_quantifier, step_variable))| {
                is_effective_universal(*parent_quantifier, polarity)
                    != is_effective_universal(*step_quantifier, polarity)
                    || (!is_effective_universal(*parent_quantifier, polarity)
                        && parent_variable != step_variable)
            },
        )
    {
        return false;
    }

    let parent_universal_count = parent_prefix
        .iter()
        .filter(|(quantifier, _)| is_effective_universal(*quantifier, polarity))
        .map(|(_, variables)| variables.len())
        .sum::<usize>();
    if parent_universal_count != step_universals.len() {
        return false;
    }

    let mut free_in_parent_matrix = HashSet::new();
    collect_free_variable_names(parent_matrix, &mut free_in_parent_matrix);

    let mut step_universal_idx = 0;
    let mut local_universals = Vec::new();
    let mut local_preserved = Vec::new();
    let mut local_existentials = Vec::new();
    for (quantifier, variables) in &parent_prefix {
        if is_effective_universal(*quantifier, polarity) {
            for parent_var in variables {
                let Some(step_var) = step_universals.get(step_universal_idx) else {
                    return false;
                };
                if state.universal_map.contains_key(parent_var)
                    || state.active_existentials.contains_key(parent_var)
                    || state.active_universals.contains(step_var)
                {
                    return false;
                }
                state
                    .universal_map
                    .insert(parent_var.clone(), step_var.clone());
                state
                    .universal_history
                    .insert(parent_var.clone(), step_var.clone());
                state.active_universals.push(step_var.clone());
                local_universals.push(parent_var.clone());
                step_universal_idx += 1;
            }
        } else {
            for parent_var in variables {
                if state.universal_map.contains_key(parent_var)
                    || state.active_existentials.contains_key(parent_var)
                {
                    return false;
                }
                if step_existentials.contains(parent_var) {
                    state
                        .universal_map
                        .insert(parent_var.clone(), parent_var.clone());
                    state
                        .universal_history
                        .insert(parent_var.clone(), parent_var.clone());
                    local_preserved.push(parent_var.clone());
                } else {
                    let allowed: HashSet<String> =
                        state.active_universals.iter().cloned().collect();
                    let required: HashSet<String> = state
                        .active_universals
                        .iter()
                        .filter(|s_var| {
                            state.universal_map.iter().any(|(p_var, s)| {
                                s == *s_var && free_in_parent_matrix.contains(p_var)
                            })
                        })
                        .cloned()
                        .collect();
                    state
                        .active_existentials
                        .insert(parent_var.clone(), SkolemScope { allowed, required });
                    local_existentials.push(parent_var.clone());
                }
            }
        }
    }

    if local_preserved.len() != step_existential_count {
        for parent_var in local_existentials.into_iter().rev() {
            state.active_existentials.remove(&parent_var);
        }
        for parent_var in local_preserved.into_iter().rev() {
            state.universal_map.remove(&parent_var);
        }
        for parent_var in local_universals.into_iter().rev() {
            state.universal_map.remove(&parent_var);
            state.active_universals.pop();
        }
        return false;
    }

    let matched = match_skolem_matrix(parent_matrix, step_matrix, state, polarity);
    for parent_var in local_existentials.into_iter().rev() {
        state.active_existentials.remove(&parent_var);
    }
    for parent_var in local_preserved.into_iter().rev() {
        state.universal_map.remove(&parent_var);
    }
    for parent_var in local_universals.into_iter().rev() {
        state.universal_map.remove(&parent_var);
        state.active_universals.pop();
    }
    matched
}

pub(super) fn is_effective_universal(quantifier: Quantifier, polarity: bool) -> bool {
    matches!(
        (quantifier, polarity),
        (Quantifier::Forall, true) | (Quantifier::Exists, false)
    )
}

pub(super) fn contains_skolemizable_existential(formula: &FOFFormula<'_>, polarity: bool) -> bool {
    let formula = strip_skolem_parens(formula);
    match formula {
        FOFFormula::Negation(inner) => contains_skolemizable_existential(inner, !polarity),
        FOFFormula::Quantified {
            quantifier,
            formula,
            ..
        } => {
            if !is_effective_universal(*quantifier, polarity) {
                true
            } else {
                contains_skolemizable_existential(formula, polarity)
            }
        }
        FOFFormula::Binary { left, right, .. } => {
            contains_skolemizable_existential(left, polarity)
                || contains_skolemizable_existential(right, polarity)
        }
        FOFFormula::Equality(_, _) | FOFFormula::Inequality(_, _) => false,
        FOFFormula::Atomic(_) => false,
        FOFFormula::Parens(_) => unreachable!("parentheses are stripped above"),
    }
}

pub(super) fn leading_quantifiers<'a, 'p>(
    formula: &'a FOFFormula<'p>,
) -> (Vec<(Quantifier, Vec<String>)>, &'a FOFFormula<'p>) {
    let mut current = formula;
    let mut prefix = Vec::new();
    loop {
        while let FOFFormula::Parens(inner) = current {
            current = inner;
        }
        let FOFFormula::Quantified {
            quantifier,
            variables,
            formula,
        } = current
        else {
            break;
        };
        prefix.push((
            *quantifier,
            variables
                .iter()
                .map(|variable| (*variable).to_string())
                .collect(),
        ));
        current = formula;
    }
    (prefix, current)
}

pub(super) fn match_skolem_matrix(
    parent: &FOFFormula<'_>,
    step: &FOFFormula<'_>,
    state: &mut SkolemMatch,
    polarity: bool,
) -> bool {
    let parent = strip_skolem_parens(parent);
    let step = strip_skolem_parens(step);
    if matches!(parent, FOFFormula::Quantified { .. })
        || matches!(step, FOFFormula::Quantified { .. })
    {
        return match_skolem_formula_with_polarity(parent, step, state, polarity);
    }
    match (parent, step) {
        (FOFFormula::Atomic(parent), FOFFormula::Atomic(step)) => {
            match_skolem_atom(parent, step, state)
        }
        (FOFFormula::Negation(parent), FOFFormula::Negation(step)) => {
            match_skolem_formula_with_polarity(parent, step, state, !polarity)
        }
        (
            FOFFormula::Binary {
                left: parent_left,
                connective: parent_connective,
                right: parent_right,
            },
            FOFFormula::Binary {
                left: step_left,
                connective: step_connective,
                right: step_right,
            },
        ) if parent_connective == step_connective => {
            if matches!(
                parent_connective,
                BinaryConnective::And | BinaryConnective::Or
            ) {
                let parent_parts = flatten_skolem_associative(parent, *parent_connective);
                let step_parts = flatten_skolem_associative(step, *step_connective);
                let mut candidate_state = state.clone();
                if match_skolem_multiset(&parent_parts, &step_parts, &mut candidate_state, polarity)
                {
                    *state = candidate_state;
                    true
                } else {
                    let mut fallback_state = state.clone();
                    if match_skolem_formula_with_polarity(
                        parent_left,
                        step_left,
                        &mut fallback_state,
                        polarity,
                    ) && match_skolem_formula_with_polarity(
                        parent_right,
                        step_right,
                        &mut fallback_state,
                        polarity,
                    ) {
                        *state = fallback_state;
                        true
                    } else {
                        false
                    }
                }
            } else {
                match_skolem_formula_with_polarity(parent_left, step_left, state, polarity)
                    && match_skolem_formula_with_polarity(parent_right, step_right, state, polarity)
            }
        }
        (
            FOFFormula::Equality(parent_left, parent_right),
            FOFFormula::Equality(step_left, step_right),
        )
        | (
            FOFFormula::Inequality(parent_left, parent_right),
            FOFFormula::Inequality(step_left, step_right),
        ) => {
            match_skolem_term(parent_left, step_left, state)
                && match_skolem_term(parent_right, step_right, state)
        }
        _ => false,
    }
}

pub(super) fn strip_skolem_parens<'a, 'p>(formula: &'a FOFFormula<'p>) -> &'a FOFFormula<'p> {
    let mut current = formula;
    while let FOFFormula::Parens(inner) = current {
        current = inner;
    }
    current
}

pub(super) fn flatten_skolem_associative<'a, 'p>(
    formula: &'a FOFFormula<'p>,
    connective: BinaryConnective,
) -> Vec<&'a FOFFormula<'p>> {
    let mut result = Vec::new();
    let mut pending = vec![formula];
    while let Some(current) = pending.pop() {
        let current = strip_skolem_parens(current);
        if let FOFFormula::Binary {
            left,
            connective: current_connective,
            right,
        } = current
            && *current_connective == connective
        {
            pending.push(right);
            pending.push(left);
        } else {
            result.push(current);
        }
    }
    result
}

pub(super) fn match_skolem_multiset(
    parent: &[&FOFFormula<'_>],
    step: &[&FOFFormula<'_>],
    state: &mut SkolemMatch,
    polarity: bool,
) -> bool {
    if parent.len() != step.len() {
        return false;
    }
    fn visit(
        parent: &[&FOFFormula<'_>],
        step: &[&FOFFormula<'_>],
        parent_idx: usize,
        used: &mut [bool],
        state: &mut SkolemMatch,
        polarity: bool,
    ) -> bool {
        if !state.charge() {
            return false;
        }
        if parent_idx == parent.len() {
            return true;
        }
        for step_idx in 0..step.len() {
            if used[step_idx] {
                continue;
            }
            let mut candidate = state.clone();
            if match_skolem_formula_with_polarity(
                parent[parent_idx],
                step[step_idx],
                &mut candidate,
                polarity,
            ) {
                used[step_idx] = true;
                if visit(parent, step, parent_idx + 1, used, &mut candidate, polarity) {
                    *state = candidate;
                    return true;
                }
                used[step_idx] = false;
            }
        }
        false
    }

    visit(
        parent,
        step,
        0,
        &mut vec![false; step.len()],
        state,
        polarity,
    )
}

pub(super) fn match_skolem_atom(
    parent: &FOFAtomicFormula<'_>,
    step: &FOFAtomicFormula<'_>,
    state: &mut SkolemMatch,
) -> bool {
    match (parent, step) {
        (
            FOFAtomicFormula::Plain(parent_name, parent_args),
            FOFAtomicFormula::Plain(step_name, step_args),
        ) => {
            parent_name == step_name
                && parent_args.len() == step_args.len()
                && parent_args
                    .iter()
                    .zip(step_args)
                    .all(|(parent, step)| match_skolem_term(parent, step, state))
        }
        (
            FOFAtomicFormula::Defined(parent_name, parent_args),
            FOFAtomicFormula::Defined(step_name, step_args),
        ) => {
            parent_name == step_name
                && parent_args.len() == step_args.len()
                && parent_args
                    .iter()
                    .zip(step_args)
                    .all(|(parent, step)| match_skolem_term(parent, step, state))
        }
        (
            FOFAtomicFormula::System(parent_name, parent_args),
            FOFAtomicFormula::System(step_name, step_args),
        ) => {
            parent_name == step_name
                && parent_args.len() == step_args.len()
                && parent_args
                    .iter()
                    .zip(step_args)
                    .all(|(parent, step)| match_skolem_term(parent, step, state))
        }
        (FOFAtomicFormula::True, FOFAtomicFormula::True)
        | (FOFAtomicFormula::False, FOFAtomicFormula::False) => true,
        _ => false,
    }
}

pub(super) fn match_skolem_term(
    parent: &FOFTerm<'_>,
    step: &FOFTerm<'_>,
    state: &mut SkolemMatch,
) -> bool {
    match parent {
        FOFTerm::Variable(parent_var) => {
            let parent_var = (*parent_var).to_string();
            if let Some(scope) = state.active_existentials.get(&parent_var).cloned() {
                let step_repr = format!("{step:?}");
                if let Some(previous) = state.existential_terms.get(&parent_var) {
                    return previous == &step_repr;
                }
                let Some((symbol, arguments)) = skolem_application(step) else {
                    return false;
                };
                let actual: Option<Vec<&str>> = arguments
                    .iter()
                    .map(|argument| match argument {
                        FOFTerm::Variable(variable) => Some(*variable),
                        _ => None,
                    })
                    .collect();
                let Some(actual) = actual else {
                    return false;
                };
                let actual_set: HashSet<&str> = actual.iter().copied().collect();
                let allowed_refs: HashSet<&str> =
                    scope.allowed.iter().map(String::as_str).collect();
                let required_refs: HashSet<&str> =
                    scope.required.iter().map(String::as_str).collect();
                if actual.len() != actual_set.len()
                    || !actual_set.is_subset(&allowed_refs)
                    || !required_refs.is_subset(&actual_set)
                    || !state.fresh_symbols.contains(&symbol)
                {
                    return false;
                }
                if let Some(owner) = state.witness_owners.get(&symbol)
                    && owner != &parent_var
                {
                    return false;
                }
                let witness_symbol = symbol.clone();
                state
                    .witness_owners
                    .insert(symbol.clone(), parent_var.clone());
                state.used_symbols.insert(symbol);
                state.existential_witnesses.insert(
                    parent_var.clone(),
                    (
                        witness_symbol,
                        actual.iter().map(|arg| (*arg).to_string()).collect(),
                    ),
                );
                state.existential_terms.insert(parent_var, step_repr);
                true
            } else if let Some(mapped) = state.universal_map.get(&parent_var) {
                matches!(step, FOFTerm::Variable(step_var) if *step_var == mapped)
            } else {
                matches!(step, FOFTerm::Variable(step_var) if *step_var == parent_var)
            }
        }
        FOFTerm::Function(parent_name, parent_args) => match step {
            FOFTerm::Function(step_name, step_args) => {
                parent_name == step_name
                    && parent_args.len() == step_args.len()
                    && parent_args
                        .iter()
                        .zip(step_args)
                        .all(|(parent, step)| match_skolem_term(parent, step, state))
            }
            _ => false,
        },
        FOFTerm::DefinedFunction(parent_name, parent_args) => match step {
            FOFTerm::DefinedFunction(step_name, step_args) => {
                parent_name == step_name
                    && parent_args.len() == step_args.len()
                    && parent_args
                        .iter()
                        .zip(step_args)
                        .all(|(parent, step)| match_skolem_term(parent, step, state))
            }
            _ => false,
        },
        FOFTerm::SystemFunction(parent_name, parent_args) => match step {
            FOFTerm::SystemFunction(step_name, step_args) => {
                parent_name == step_name
                    && parent_args.len() == step_args.len()
                    && parent_args
                        .iter()
                        .zip(step_args)
                        .all(|(parent, step)| match_skolem_term(parent, step, state))
            }
            _ => false,
        },
        FOFTerm::Number(parent) => {
            matches!(step, FOFTerm::Number(step) if parent.as_str() == step.as_str())
        }
        FOFTerm::DistinctObject(parent) => {
            matches!(step, FOFTerm::DistinctObject(step) if parent == step)
        }
    }
}

pub(super) fn skolem_application<'a, 'p>(
    term: &'a FOFTerm<'p>,
) -> Option<(String, &'a [FOFTerm<'p>])> {
    match term {
        FOFTerm::Function(symbol, args) => Some((symbol.as_str().to_string(), args)),
        FOFTerm::DefinedFunction(symbol, args) => Some((format!("${}", symbol.0), args)),
        FOFTerm::SystemFunction(symbol, args) => Some((format!("$${}", symbol.0), args)),
        _ => None,
    }
}
