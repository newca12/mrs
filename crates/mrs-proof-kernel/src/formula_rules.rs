//! Formula-level inference replay (copy/equivalence, instantiation, definitions, propositional and equality rules) (extracted from lib.rs; semantics unchanged).

use super::*;

pub(super) fn verify_alpha_identity(parents: &[Formula], conclusion: &Formula) -> KernelVerdict {
    if parents.is_empty() {
        return KernelVerdict::Rejected("identity rule must have at least one parent".into());
    }
    if parents.iter().all(|p| alpha_equiv(p, conclusion)) {
        KernelVerdict::Certified
    } else {
        KernelVerdict::Rejected("conclusion is not alpha-equivalent to parent".into())
    }
}

pub(super) fn verify_copy(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    // Prover9 uses `copy` for both identity and literal contraction. Accept
    // contraction only when the independent, bounded condensation checker
    // supplies a valid certificate; do not treat arbitrary changes as copies.
    match verify_alpha_identity(parents, conclusion) {
        KernelVerdict::Certified => KernelVerdict::Certified,
        identity_verdict => match verify_condensation(parents, conclusion, limits) {
            KernelVerdict::Certified => KernelVerdict::Certified,
            KernelVerdict::Inconclusive(reason) => KernelVerdict::Inconclusive(reason),
            KernelVerdict::Rejected(_) => identity_verdict,
        },
    }
}

pub(super) fn verify_formula_equivalence(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Rejected("formula equivalence must have one parent".into());
    }
    if formula_size(&parents[0]) > limits.max_formula_nodes
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive(
            "formula equivalence exceeded strict formula-size limit".into(),
        );
    }
    let mut steps = 0;
    let (Some(parent_nnf), Some(conclusion_nnf)) = (
        to_nnf_checked(&parents[0], limits),
        to_nnf_checked(conclusion, limits),
    ) else {
        return KernelVerdict::Inconclusive(
            "formula equivalence exceeded strict formula-size limit".into(),
        );
    };
    let left = match canonicalize_equivalence(&parent_nnf, &mut steps, limits) {
        Some(formula) => formula,
        None => {
            return KernelVerdict::Inconclusive(
                "formula equivalence exceeded strict matching-step limit".into(),
            );
        }
    };
    let right = match canonicalize_equivalence(&conclusion_nnf, &mut steps, limits) {
        Some(formula) => formula,
        None => {
            return KernelVerdict::Inconclusive(
                "formula equivalence exceeded strict matching-step limit".into(),
            );
        }
    };
    if alpha_equiv(&left, &right) {
        KernelVerdict::Certified
    } else {
        KernelVerdict::Rejected("conclusion is not equivalent to its parent".into())
    }
}

pub(super) fn apply_subst_term_non_chaining(term: &Term, map: &HashMap<VarId, Term>) -> Term {
    match term {
        Term::Var(v) => map.get(v).cloned().unwrap_or(Term::Var(*v)),
        Term::App(sym, args) => Term::App(
            *sym,
            args.iter()
                .map(|arg| apply_subst_term_non_chaining(arg, map))
                .collect(),
        ),
    }
}

pub(super) fn apply_subst_atom_non_chaining(atom: &Atom, map: &HashMap<VarId, Term>) -> Atom {
    match atom {
        Atom::Pred(sym, args) => Atom::Pred(
            *sym,
            args.iter()
                .map(|arg| apply_subst_term_non_chaining(arg, map))
                .collect(),
        ),
        Atom::Eq(l, r) => Atom::Eq(
            apply_subst_term_non_chaining(l, map),
            apply_subst_term_non_chaining(r, map),
        ),
    }
}

pub(super) fn apply_subst_formula_non_chaining(
    formula: &Formula,
    map: &HashMap<VarId, Term>,
) -> Formula {
    match formula {
        Formula::Atom(a) => Formula::Atom(apply_subst_atom_non_chaining(a, map)),
        Formula::Neg(f) => Formula::Neg(Box::new(apply_subst_formula_non_chaining(f, map))),
        Formula::And(fs) => Formula::And(
            fs.iter()
                .map(|f| apply_subst_formula_non_chaining(f, map))
                .collect(),
        ),
        Formula::Or(fs) => Formula::Or(
            fs.iter()
                .map(|f| apply_subst_formula_non_chaining(f, map))
                .collect(),
        ),
        Formula::Implies(a, b) => Formula::Implies(
            Box::new(apply_subst_formula_non_chaining(a, map)),
            Box::new(apply_subst_formula_non_chaining(b, map)),
        ),
        Formula::Iff(a, b) => Formula::Iff(
            Box::new(apply_subst_formula_non_chaining(a, map)),
            Box::new(apply_subst_formula_non_chaining(b, map)),
        ),
        Formula::Forall(v, body) => {
            if map.contains_key(v) {
                Formula::Forall(*v, body.clone())
            } else {
                Formula::Forall(*v, Box::new(apply_subst_formula_non_chaining(body, map)))
            }
        }
        Formula::Exists(v, body) => {
            if map.contains_key(v) {
                Formula::Exists(*v, body.clone())
            } else {
                Formula::Exists(*v, Box::new(apply_subst_formula_non_chaining(body, map)))
            }
        }
        Formula::True => Formula::True,
        Formula::False => Formula::False,
    }
}

pub(super) fn verify_instantiation(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Rejected("instantiate must have one parent".into());
    }
    if formula_size(&parents[0]) > limits.max_formula_nodes
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive(
            "instantiate exceeded strict formula-size limit".into(),
        );
    }
    // Clausal multiset matching: if both parent and conclusion are clauses of the same length,
    // verify that conclusion is a substitution instance of parent modulo literal permutation.
    if let (Some(parent_clause), Some(conclusion_clause)) = (
        clause_from_formula(&parents[0], limits),
        clause_from_formula(conclusion, limits),
    ) && parent_clause.len() == conclusion_clause.len()
    {
        let mut steps = 0;
        match clause_subsumes(
            &parent_clause,
            &conclusion_clause,
            &mut steps,
            limits.max_subsumption_steps,
        ) {
            Ok(true) => return KernelVerdict::Certified,
            Ok(false) => {}
            Err(()) => {
                return KernelVerdict::Inconclusive(
                    "instantiate exceeded strict matching-step limit".into(),
                );
            }
        }
    }
    let (_, parent_body) = leading_forall_core(&parents[0]);
    let (_, target_body) = leading_forall_core(conclusion);
    let mut substitution = HashMap::new();
    let mut bound = HashMap::new();
    let mut steps = 0;
    if !match_universal_instance(
        parent_body,
        target_body,
        &mut substitution,
        &mut bound,
        &mut steps,
        limits,
    ) {
        if steps >= limits.max_equivalence_steps {
            return KernelVerdict::Inconclusive(
                "instantiate exceeded strict matching-step limit".into(),
            );
        }
        return KernelVerdict::Rejected("instantiate conclusion is not a parent instance".into());
    }
    let instantiated_parent = apply_subst_formula_non_chaining(parent_body, &substitution);
    if alpha_equiv(&instantiated_parent, target_body) {
        KernelVerdict::Certified
    } else {
        KernelVerdict::Rejected("instantiate conclusion is not a parent instance".into())
    }
}

pub(super) fn substitute_definition_rhs(
    body: &Formula,
    params: &[VarId],
    args: &[Term],
    fresh: &Cell<VarId>,
) -> Option<Formula> {
    let mut map = HashMap::new();
    for (param, arg) in params.iter().copied().zip(args.iter()) {
        if let Some(previous) = map.get(&param) {
            if previous != arg {
                return None;
            }
        } else {
            map.insert(param, arg.clone());
        }
    }
    fn sub_term(term: &Term, map: &HashMap<VarId, Term>) -> Term {
        match term {
            Term::Var(v) => map.get(v).cloned().unwrap_or(Term::Var(*v)),
            Term::App(sym, args) => {
                Term::App(*sym, args.iter().map(|arg| sub_term(arg, map)).collect())
            }
        }
    }
    fn sub_atom(atom: &Atom, map: &HashMap<VarId, Term>) -> Atom {
        match atom {
            Atom::Pred(sym, args) => {
                Atom::Pred(*sym, args.iter().map(|arg| sub_term(arg, map)).collect())
            }
            Atom::Eq(l, r) => Atom::Eq(sub_term(l, map), sub_term(r, map)),
        }
    }
    fn sub_form(f: &Formula, map: &mut HashMap<VarId, Term>, fresh: &Cell<VarId>) -> Formula {
        match f {
            Formula::Atom(atom) => Formula::Atom(sub_atom(atom, map)),
            Formula::Neg(inner) => Formula::neg(sub_form(inner, map, fresh)),
            Formula::And(parts) => {
                Formula::And(parts.iter().map(|p| sub_form(p, map, fresh)).collect())
            }
            Formula::Or(parts) => {
                Formula::Or(parts.iter().map(|p| sub_form(p, map, fresh)).collect())
            }
            Formula::Implies(l, r) => {
                Formula::implies(sub_form(l, map, fresh), sub_form(r, map, fresh))
            }
            Formula::Iff(l, r) => Formula::iff(sub_form(l, map, fresh), sub_form(r, map, fresh)),
            Formula::Forall(v, inner) => {
                let nv = fresh.get();
                fresh.set(nv.saturating_add(1));
                let prev = map.insert(*v, Term::Var(nv));
                let sub_inner = sub_form(inner, map, fresh);
                match prev {
                    Some(old) => {
                        map.insert(*v, old);
                    }
                    None => {
                        map.remove(v);
                    }
                }
                Formula::forall(nv, sub_inner)
            }
            Formula::Exists(v, inner) => {
                let nv = fresh.get();
                fresh.set(nv.saturating_add(1));
                let prev = map.insert(*v, Term::Var(nv));
                let sub_inner = sub_form(inner, map, fresh);
                match prev {
                    Some(old) => {
                        map.insert(*v, old);
                    }
                    None => {
                        map.remove(v);
                    }
                }
                Formula::exists(nv, sub_inner)
            }
            Formula::True | Formula::False => f.clone(),
        }
    }
    Some(sub_form(body, &mut map, fresh))
}

pub(super) fn unfold_definitions_once(
    formula: &Formula,
    defs: &HashMap<mrs_core::SymbolId, (Vec<VarId>, Formula)>,
    fresh: &Cell<VarId>,
    limits: VerificationLimits,
    steps: &mut usize,
) -> Option<(Formula, bool)> {
    if *steps >= limits.max_unfold_steps {
        return None;
    }
    *steps += 1;
    match formula {
        Formula::Atom(Atom::Pred(sym, args)) => {
            if let Some((params, body)) = defs.get(sym) {
                if params.len() != args.len() {
                    return None;
                }
                let Some(expanded) = substitute_definition_rhs(body, params, args, fresh) else {
                    return Some((formula.clone(), false));
                };
                Some((expanded, true))
            } else {
                Some((formula.clone(), false))
            }
        }
        Formula::Atom(Atom::Eq(..)) | Formula::True | Formula::False => {
            Some((formula.clone(), false))
        }
        Formula::Neg(inner) => {
            let (sub, changed) = unfold_definitions_once(inner, defs, fresh, limits, steps)?;
            Some((Formula::neg(sub), changed))
        }
        Formula::And(parts) => {
            let mut changed = false;
            let mut sub_parts = Vec::with_capacity(parts.len());
            for part in parts {
                let (sub, c) = unfold_definitions_once(part, defs, fresh, limits, steps)?;
                changed |= c;
                sub_parts.push(sub);
            }
            Some((Formula::And(sub_parts), changed))
        }
        Formula::Or(parts) => {
            let mut changed = false;
            let mut sub_parts = Vec::with_capacity(parts.len());
            for part in parts {
                let (sub, c) = unfold_definitions_once(part, defs, fresh, limits, steps)?;
                changed |= c;
                sub_parts.push(sub);
            }
            Some((Formula::Or(sub_parts), changed))
        }
        Formula::Implies(l, r) => {
            let (sl, cl) = unfold_definitions_once(l, defs, fresh, limits, steps)?;
            let (sr, cr) = unfold_definitions_once(r, defs, fresh, limits, steps)?;
            Some((Formula::implies(sl, sr), cl || cr))
        }
        Formula::Iff(l, r) => {
            let (sl, cl) = unfold_definitions_once(l, defs, fresh, limits, steps)?;
            let (sr, cr) = unfold_definitions_once(r, defs, fresh, limits, steps)?;
            Some((Formula::iff(sl, sr), cl || cr))
        }
        Formula::Forall(v, inner) => {
            let (sub, changed) = unfold_definitions_once(inner, defs, fresh, limits, steps)?;
            Some((Formula::forall(*v, sub), changed))
        }
        Formula::Exists(v, inner) => {
            let (sub, changed) = unfold_definitions_once(inner, defs, fresh, limits, steps)?;
            Some((Formula::exists(*v, sub), changed))
        }
    }
}

pub(super) fn unfold_definitions_all(
    formula: &Formula,
    defs: &HashMap<mrs_core::SymbolId, (Vec<VarId>, Formula)>,
    fresh: &Cell<VarId>,
    limits: VerificationLimits,
) -> Option<(Formula, bool)> {
    let mut current = formula.clone();
    let mut changed_any = false;
    let mut steps = 0;
    for _ in 0..=defs.len().saturating_add(1) {
        if formula_size(&current) > limits.max_formula_nodes {
            return None;
        }
        let (next, changed) = unfold_definitions_once(&current, defs, fresh, limits, &mut steps)?;
        current = next;
        changed_any |= changed;
        if !changed {
            return Some((current, changed_any));
        }
    }
    None
}

pub(super) fn verify_definition_renaming(
    parents: &[Formula],
    conclusion: &Formula,
    dag: &Dag<'_>,
    parent_indices: &[usize],
    proof_var_names: &HashMap<usize, HashMap<VarId, String>>,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() < 2 {
        return KernelVerdict::Rejected(
            "definition_renaming requires the source and definition parents".into(),
        );
    }
    if parents
        .iter()
        .any(|formula| formula_size(formula) > limits.max_formula_nodes)
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive(
            "definition_renaming exceeded strict formula-size limit".into(),
        );
    }

    let source = &parents[0];
    let source_var_names = parent_indices
        .first()
        .and_then(|idx| proof_var_names.get(idx))
        .cloned()
        .unwrap_or_default();
    let mut definitions = Vec::with_capacity(parents.len() - 1);
    for (definition, parent_idx) in parents[1..].iter().zip(&parent_indices[1..]) {
        if !dag.nodes[*parent_idx]
            .formula
            .annotations()
            .is_some_and(is_introduced_definition)
        {
            return KernelVerdict::Rejected(
                "definition_renaming parents must be introduced definitions".into(),
            );
        }
        let def_var_names = proof_var_names.get(parent_idx).cloned().unwrap_or_default();
        let Some(definition) = core_definition(definition, def_var_names) else {
            return KernelVerdict::Inconclusive(
                "definition_renaming parent is not a supported definition".into(),
            );
        };
        definitions.push(definition);
    }

    // 1. Fast path: forward replacement (exact substitution of definition RHS in source)
    let mut preferred_definitions = Vec::new();
    collect_core_predicate_symbols_ordered(
        conclusion,
        &mut preferred_definitions,
        &mut HashSet::new(),
    );
    let forward_res = replace_definition_subformulas(
        source,
        &source_var_names,
        &definitions,
        &preferred_definitions,
        limits,
    );
    if let Some((expected, _matched)) = &forward_res
        && !alpha_equiv(expected, source)
        && alpha_equiv(expected, conclusion)
    {
        return KernelVerdict::Certified;
    }

    // 2. Unfolding fallback: unfold introduced definitions in the conclusion
    // to handle cases where multiple definitions have structurally identical
    // bodies. A valid renaming must actually use at least one fresh definition;
    // otherwise an unchanged source would be accepted as a forged no-op.
    let mut defs_by_symbol = HashMap::new();
    for def in &definitions {
        if let Atom::Pred(sym, args) = &def.head {
            let mut params = Vec::with_capacity(args.len());
            for arg in args {
                let Term::Var(v) = arg else {
                    return KernelVerdict::Inconclusive(
                        "definition_renaming head contains non-variable argument".into(),
                    );
                };
                params.push(*v);
            }
            defs_by_symbol.insert(*sym, (params, def.rhs.clone()));
        }
    }

    let mut conclusion_symbols = HashSet::new();
    collect_core_predicate_symbols(conclusion, &mut conclusion_symbols);
    let uses_definition = defs_by_symbol
        .keys()
        .any(|symbol| conclusion_symbols.contains(symbol));
    if !uses_definition {
        return if forward_res.is_none() {
            KernelVerdict::Inconclusive(
                "definition_renaming exceeded strict matching-step limit".into(),
            )
        } else {
            KernelVerdict::Rejected(
                "definition_renaming conclusion does not use a cited definition".into(),
            )
        };
    }

    let mut max_var = max_formula_var(source).max(max_formula_var(conclusion));
    for def in &definitions {
        max_var = max_var.max(max_formula_var(&def.rhs));
    }
    let fresh = Cell::new(max_var.saturating_add(1));

    let unfolded_conclusion_res =
        unfold_definitions_all(conclusion, &defs_by_symbol, &fresh, limits);

    if let Some((unfolded_conclusion, changed)) = &unfolded_conclusion_res
        && *changed
        && alpha_equiv(source, unfolded_conclusion)
    {
        return KernelVerdict::Certified;
    }

    if forward_res.is_none() || unfolded_conclusion_res.is_none() {
        return KernelVerdict::Inconclusive(
            "definition_renaming exceeded strict matching-step limit".into(),
        );
    }

    KernelVerdict::Rejected(
        "definition_renaming conclusion is not the source with definitions replaced".into(),
    )
}

pub(super) fn verify_existential_generation(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Rejected("existential_gen must have one parent".into());
    }
    if formula_size(&parents[0]) > limits.max_formula_nodes
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive(
            "existential_gen exceeded strict formula-size limit".into(),
        );
    }
    let mut steps = 0;
    let mut state = ExistentialGenerationState::default();
    if match_existential_generation(&parents[0], conclusion, &mut state, &mut steps, limits)
        && state.introduced > 0
    {
        KernelVerdict::Certified
    } else if steps >= limits.max_equivalence_steps {
        KernelVerdict::Inconclusive("existential_gen exceeded strict matching-step limit".into())
    } else {
        KernelVerdict::Rejected("existential_gen conclusion is not a parent generalization".into())
    }
}

pub(super) fn verify_conjunction(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() < 2 {
        return KernelVerdict::Rejected("conjunction must have at least two parents".into());
    }
    if parents
        .iter()
        .any(|parent| formula_size(parent) > limits.max_formula_nodes)
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive(
            "conjunction exceeded strict formula-size limit".into(),
        );
    }
    let mut conclusion_parts = Vec::new();
    flatten_conjunction(conclusion, &mut conclusion_parts);
    if conclusion_parts.len() != parents.len() {
        return KernelVerdict::Rejected(
            "conjunction conclusion does not contain exactly one part per parent".into(),
        );
    }
    let mut used = vec![false; conclusion_parts.len()];
    let mut steps = 0;
    if match_conjunction_parts(parents, &conclusion_parts, &mut used, 0, &mut steps, limits) {
        KernelVerdict::Certified
    } else if steps >= limits.max_equivalence_steps {
        KernelVerdict::Inconclusive("conjunction exceeded strict matching-step limit".into())
    } else {
        KernelVerdict::Rejected("conjunction conclusion does not match its parents".into())
    }
}

pub(super) fn verify_split_conjunct(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Rejected("split_conjunct must have one parent".into());
    }
    if formula_size(&parents[0]) > limits.max_formula_nodes
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive(
            "split_conjunct exceeded strict formula-size limit".into(),
        );
    }
    let mut direct_parts = Vec::new();
    flatten_conjunction(&parents[0], &mut direct_parts);
    for (steps, part) in direct_parts.iter().enumerate() {
        if steps >= limits.max_equivalence_steps {
            return KernelVerdict::Inconclusive(
                "split_conjunct exceeded strict matching-step limit".into(),
            );
        }
        if alpha_equiv(part, conclusion) {
            return KernelVerdict::Certified;
        }
    }
    let mut parent_binders = Vec::new();
    let parent_body = strip_leading_foralls(&parents[0], &mut parent_binders);
    let mut conclusion_binders = Vec::new();
    let conclusion_body = strip_leading_foralls(conclusion, &mut conclusion_binders);
    if parent_binders.len() != conclusion_binders.len() {
        return KernelVerdict::Rejected(
            "split_conjunct conclusion changes the universal prefix".into(),
        );
    }
    let mut parts = Vec::new();
    flatten_conjunction(parent_body, &mut parts);
    for (steps, part) in parts.into_iter().enumerate() {
        if steps >= limits.max_equivalence_steps {
            return KernelVerdict::Inconclusive(
                "split_conjunct exceeded strict matching-step limit".into(),
            );
        }
        let mut parent_wrapped = part.clone();
        for binder in parent_binders.iter().rev() {
            parent_wrapped = Formula::forall(*binder, parent_wrapped);
        }
        if alpha_equiv(&parent_wrapped, conclusion)
            || (parent_binders.is_empty() && alpha_equiv(part, conclusion_body))
        {
            return KernelVerdict::Certified;
        }
    }
    KernelVerdict::Rejected("split_conjunct conclusion is not a parent conjunct".into())
}

pub(super) fn verify_excluded_middle(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() > 1 {
        return KernelVerdict::Rejected("excluded_middle accepts at most one parent".into());
    }
    if parents
        .iter()
        .any(|parent| formula_size(parent) > limits.max_formula_nodes)
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive(
            "excluded_middle exceeded strict formula-size limit".into(),
        );
    }
    if parents.is_empty() {
        let Some(parts) = clause_from_formula(conclusion, limits) else {
            return KernelVerdict::Inconclusive(
                "excluded_middle conclusion is not a supported clause".into(),
            );
        };
        if parts.len() == 2
            && parts[0].positive != parts[1].positive
            && parts[0].atom == parts[1].atom
        {
            return KernelVerdict::Certified;
        }
        return KernelVerdict::Rejected("excluded_middle conclusion is not A | ~A".into());
    }
    let expected = Formula::or(vec![parents[0].clone(), Formula::neg(parents[0].clone())]);
    if formula_equivalent_with_limit(&expected, conclusion, limits) {
        return KernelVerdict::Certified;
    }
    let mut parts = Vec::new();
    flatten_disjunction(conclusion, &mut parts);
    let parent_negation = Formula::neg(parents[0].clone());
    if parts.len() == 2
        && ((formula_equivalent_with_limit(&parents[0], parts[0], limits)
            && formula_equivalent_with_limit(&parent_negation, parts[1], limits))
            || (formula_equivalent_with_limit(&parents[0], parts[1], limits)
                && formula_equivalent_with_limit(&parent_negation, parts[0], limits)))
    {
        KernelVerdict::Certified
    } else {
        KernelVerdict::Rejected("excluded_middle conclusion is not A | ~A".into())
    }
}

pub(super) fn verify_tautology(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() > 1 {
        return KernelVerdict::Rejected("tautology accepts at most one parent".into());
    }
    if parents
        .iter()
        .any(|parent| formula_size(parent) > limits.max_formula_nodes)
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive("tautology exceeded strict formula-size limit".into());
    }
    let Some(clause) = clause_from_formula(conclusion, limits) else {
        return KernelVerdict::Inconclusive(
            "tautology conclusion is not a supported clause".into(),
        );
    };
    for (i, lit) in clause.iter().enumerate() {
        if lit.positive && matches!(&lit.atom, Atom::Eq(s, t) if s == t) {
            return KernelVerdict::Certified;
        }
        for other in &clause[(i + 1)..] {
            if lit.positive != other.positive && lit.atom == other.atom {
                return KernelVerdict::Certified;
            }
        }
    }
    KernelVerdict::Rejected(
        "tautology conclusion has neither reflexive equality nor complementary literals".into(),
    )
}

pub(super) fn verify_modus_ponens(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 2 {
        return KernelVerdict::Rejected("modus_ponens must have two parents".into());
    }
    if parents
        .iter()
        .any(|parent| formula_size(parent) > limits.max_formula_nodes)
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive(
            "modus_ponens exceeded strict formula-size limit".into(),
        );
    }

    let mut exhausted = false;
    for (implication_index, premise_index) in [(0, 1), (1, 0)] {
        let (_, implication) = leading_forall_core(&parents[implication_index]);
        if !matches!(implication, Formula::Implies(_, _)) {
            continue;
        }
        let target = Formula::implies(parents[premise_index].clone(), conclusion.clone());
        let mut substitution = HashMap::new();
        let mut bound = HashMap::new();
        let mut steps = 0;
        if !match_universal_instance(
            implication,
            &target,
            &mut substitution,
            &mut bound,
            &mut steps,
            limits,
        ) {
            exhausted |= steps >= limits.max_equivalence_steps;
            continue;
        }
        let mut core_substitution = Substitution::new();
        for (var, term) in substitution {
            core_substitution.bind(var, term);
        }
        if alpha_equiv(&core_substitution.apply_formula(implication), &target) {
            return KernelVerdict::Certified;
        }
    }
    if exhausted {
        KernelVerdict::Inconclusive("modus_ponens exceeded strict matching-step limit".into())
    } else {
        KernelVerdict::Rejected("modus_ponens conclusion does not follow from its parents".into())
    }
}

pub(super) fn verify_contrapositive(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 2 {
        if parents.len() > 2 {
            return verify_consequence(parents, conclusion, limits);
        }
        return KernelVerdict::Rejected("contrapositive must have two parents".into());
    }
    if parents
        .iter()
        .any(|parent| formula_size(parent) > limits.max_formula_nodes)
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive(
            "contrapositive exceeded strict formula-size limit".into(),
        );
    }
    let Formula::Neg(conclusion_inner) = conclusion else {
        return KernelVerdict::Rejected("contrapositive conclusion is not negated".into());
    };
    let mut exhausted = false;
    for (implication_index, premise_index) in [(0, 1), (1, 0)] {
        let (_, implication) = leading_forall_core(&parents[implication_index]);
        if !matches!(implication, Formula::Implies(_, _)) {
            continue;
        }
        let Formula::Neg(premise_inner) = &parents[premise_index] else {
            continue;
        };
        let target = Formula::implies((**conclusion_inner).clone(), (**premise_inner).clone());
        let mut substitution = HashMap::new();
        let mut bound = HashMap::new();
        let mut steps = 0;
        if !match_universal_instance(
            implication,
            &target,
            &mut substitution,
            &mut bound,
            &mut steps,
            limits,
        ) {
            exhausted |= steps >= limits.max_equivalence_steps;
            continue;
        }
        let mut core_substitution = Substitution::new();
        for (variable, term) in substitution {
            core_substitution.bind(variable, term);
        }
        if alpha_equiv(&core_substitution.apply_formula(implication), &target) {
            return KernelVerdict::Certified;
        }
    }
    let res_outcome = verify_resolution(parents, conclusion, limits);
    if matches!(res_outcome, KernelVerdict::Certified) {
        return KernelVerdict::Certified;
    }
    if exhausted {
        KernelVerdict::Inconclusive("contrapositive exceeded strict matching-step limit".into())
    } else {
        KernelVerdict::Rejected("contrapositive conclusion does not follow from its parents".into())
    }
}

pub(super) fn verify_disjunctive_syllogism(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 2 {
        return KernelVerdict::Rejected("disjunctive_syllogism must have two parents".into());
    }
    if parents
        .iter()
        .any(|parent| formula_size(parent) > limits.max_formula_nodes)
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive(
            "disjunctive_syllogism exceeded strict formula-size limit".into(),
        );
    }
    let mut steps = 0;
    let (Some(disjunction_nnf), Some(negative_nnf), Some(conclusion_nnf)) = (
        to_nnf_checked(&parents[0], limits),
        to_nnf_checked(&parents[1], limits),
        to_nnf_checked(conclusion, limits),
    ) else {
        return KernelVerdict::Inconclusive(
            "disjunctive_syllogism exceeded strict formula-size limit".into(),
        );
    };
    let Some(disjunction) = canonicalize_equivalence(&disjunction_nnf, &mut steps, limits) else {
        return KernelVerdict::Inconclusive(
            "disjunctive_syllogism exceeded strict matching-step limit".into(),
        );
    };
    let Some(negative) = canonicalize_equivalence(&negative_nnf, &mut steps, limits) else {
        return KernelVerdict::Inconclusive(
            "disjunctive_syllogism exceeded strict matching-step limit".into(),
        );
    };
    let Formula::Neg(removed) = negative else {
        return KernelVerdict::Rejected(
            "disjunctive_syllogism second parent is not negated".into(),
        );
    };
    let mut disjuncts = Vec::new();
    flatten_disjunction(&disjunction, &mut disjuncts);
    if disjuncts.len() < 2 {
        return KernelVerdict::Rejected(
            "disjunctive_syllogism first parent is not a disjunction".into(),
        );
    }
    let Some(conclusion) = canonicalize_equivalence(&conclusion_nnf, &mut steps, limits) else {
        return KernelVerdict::Inconclusive(
            "disjunctive_syllogism exceeded strict matching-step limit".into(),
        );
    };
    for removed_index in 0..disjuncts.len() {
        if steps >= limits.max_equivalence_steps {
            return KernelVerdict::Inconclusive(
                "disjunctive_syllogism exceeded strict matching-step limit".into(),
            );
        }
        steps += 1;
        if !alpha_equiv(disjuncts[removed_index], &removed) {
            continue;
        }
        let remaining = disjuncts
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != removed_index)
            .map(|(_, part)| (*part).clone())
            .collect();
        let expected = Formula::or(remaining);
        if alpha_equiv(&expected, &conclusion) {
            return KernelVerdict::Certified;
        }
    }
    KernelVerdict::Rejected(
        "disjunctive_syllogism conclusion is not the remaining disjunction".into(),
    )
}

pub(super) fn verify_horn(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() < 2 {
        return KernelVerdict::Rejected("horn must have at least two parents".into());
    }
    if parents
        .iter()
        .any(|parent| formula_size(parent) > limits.max_formula_nodes)
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive("horn exceeded strict formula-size limit".into());
    }

    let mut rules = Vec::new();
    let mut derived = Vec::new();
    for parent in parents {
        let (_, body) = leading_forall_core(parent);
        if matches!(body, Formula::Implies(_, _)) {
            rules.push(body.clone());
        } else if let Some(clause) = clause_from_formula(body, limits) {
            let mut neg_atoms = Vec::new();
            let mut pos_atoms = Vec::new();
            for lit in clause {
                if lit.positive {
                    pos_atoms.push(Formula::Atom(lit.atom));
                } else {
                    neg_atoms.push(Formula::Atom(lit.atom));
                }
            }
            if !neg_atoms.is_empty() && pos_atoms.len() <= 1 {
                let mut rule_formula = pos_atoms.pop().unwrap_or(Formula::False);
                for neg in neg_atoms {
                    rule_formula = Formula::implies(neg, rule_formula);
                }
                rules.push(rule_formula);
            } else {
                derived.push(body.clone());
            }
        } else {
            derived.push(body.clone());
        }
    }
    if rules.is_empty() || derived.is_empty() {
        return KernelVerdict::Rejected(
            "horn needs at least one implication and one fact parent".into(),
        );
    }

    let mut steps = 0;
    let mut changed = true;
    while changed {
        changed = false;
        let snapshot = derived.clone();
        let mut new_rules = Vec::new();
        for rule in &rules {
            for fact in &snapshot {
                let Some(candidate) = instantiate_horn_rule(rule, fact, &mut steps, limits) else {
                    if steps >= limits.max_equivalence_steps {
                        return KernelVerdict::Inconclusive(
                            "horn exceeded strict matching-step limit".into(),
                        );
                    }
                    continue;
                };
                if formula_size(&candidate) > limits.max_formula_nodes {
                    return KernelVerdict::Inconclusive(
                        "horn derived formula exceeded strict formula-size limit".into(),
                    );
                }
                if alpha_equiv_universally_closed(&candidate, conclusion) {
                    return KernelVerdict::Certified;
                }
                if matches!(candidate, Formula::Implies(_, _)) {
                    if rules
                        .iter()
                        .chain(&new_rules)
                        .any(|known| alpha_equiv_universally_closed(known, &candidate))
                    {
                        continue;
                    }
                    if rules.len() + new_rules.len() >= limits.max_equivalence_steps {
                        return KernelVerdict::Inconclusive(
                            "horn exceeded strict derived-formula limit".into(),
                        );
                    }
                    new_rules.push(candidate);
                    changed = true;
                } else {
                    if derived
                        .iter()
                        .any(|known| alpha_equiv_universally_closed(known, &candidate))
                    {
                        continue;
                    }
                    if derived.len() >= limits.max_equivalence_steps {
                        return KernelVerdict::Inconclusive(
                            "horn exceeded strict derived-formula limit".into(),
                        );
                    }
                    derived.push(candidate);
                    changed = true;
                }
            }
        }
        rules.extend(new_rules);
    }
    KernelVerdict::Rejected("horn conclusion is not reachable from its parents".into())
}

pub(super) fn verify_ex_falso(parents: &[Formula], limits: VerificationLimits) -> KernelVerdict {
    if parents.len() == 1 && matches!(parents[0], Formula::False) {
        return KernelVerdict::Certified;
    }
    if parents.len() != 2 {
        return KernelVerdict::Rejected(
            "ex_falso must have one `$false` parent or two contradiction parents".into(),
        );
    }
    if parents
        .iter()
        .any(|parent| formula_size(parent) > limits.max_formula_nodes)
    {
        return KernelVerdict::Inconclusive("ex_falso exceeded strict formula-size limit".into());
    }
    let verdict = verify_resolution(&parents[..2], &Formula::False, limits);
    if matches!(verdict, KernelVerdict::Certified) {
        KernelVerdict::Certified
    } else {
        verdict
    }
}

pub(super) fn verify_weakening(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Rejected("weaken must have one parent".into());
    }
    if formula_size(&parents[0]) > limits.max_formula_nodes
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive("weaken exceeded strict formula-size limit".into());
    }
    let mut steps = 0;
    let (Some(parent_nnf), Some(conclusion_nnf)) = (
        to_nnf_checked(&parents[0], limits),
        to_nnf_checked(conclusion, limits),
    ) else {
        return KernelVerdict::Inconclusive("weaken exceeded strict formula-size limit".into());
    };
    let Some(parent) = canonicalize_equivalence(&parent_nnf, &mut steps, limits) else {
        return KernelVerdict::Inconclusive("weaken exceeded strict matching-step limit".into());
    };
    let Some(conclusion) = canonicalize_equivalence(&conclusion_nnf, &mut steps, limits) else {
        return KernelVerdict::Inconclusive("weaken exceeded strict matching-step limit".into());
    };
    let mut parent_parts = Vec::new();
    flatten_disjunction(&parent, &mut parent_parts);
    let mut conclusion_parts = Vec::new();
    flatten_disjunction(&conclusion, &mut conclusion_parts);
    let mut used = vec![false; conclusion_parts.len()];
    if match_disjunction_parts(
        &parent_parts,
        &conclusion_parts,
        &mut used,
        0,
        &mut steps,
        limits,
    ) {
        KernelVerdict::Certified
    } else if steps >= limits.max_equivalence_steps {
        KernelVerdict::Inconclusive("weaken exceeded strict matching-step limit".into())
    } else {
        KernelVerdict::Rejected("weaken conclusion does not contain the parent disjuncts".into())
    }
}

pub(super) fn verify_reflexivity(parents: &[Formula], conclusion: &Formula) -> KernelVerdict {
    if parents.len() > 1 {
        return KernelVerdict::Rejected("reflexivity accepts at most one parent".into());
    }
    if matches!(conclusion, Formula::Atom(Atom::Eq(left, right)) if left == right) {
        KernelVerdict::Certified
    } else {
        KernelVerdict::Rejected("reflexivity conclusion is not t = t".into())
    }
}

pub(super) fn equality_parts(formula: &Formula) -> Option<(bool, &Term, &Term)> {
    match formula {
        Formula::Atom(Atom::Eq(s, t)) => Some((true, s, t)),
        Formula::Neg(inner) => match inner.as_ref() {
            Formula::Atom(Atom::Eq(s, t)) => Some((false, s, t)),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn verify_symmetry(parents: &[Formula], conclusion: &Formula) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Rejected("symmetry must have one parent".into());
    }
    if let (Some((parent_pos, parent_s, parent_t)), Some((concl_pos, concl_u, concl_v))) =
        (equality_parts(&parents[0]), equality_parts(conclusion))
    {
        if parent_pos != concl_pos {
            return KernelVerdict::Rejected(
                "symmetry conclusion polarity does not match parent".into(),
            );
        }
        if (concl_u == parent_t && concl_v == parent_s)
            || (concl_u == parent_s && concl_v == parent_t)
        {
            KernelVerdict::Certified
        } else {
            KernelVerdict::Rejected("symmetry conclusion is not commuted parent equality".into())
        }
    } else if let (Some(parent_clause), Some(concl_clause)) = (
        clause_from_formula(&parents[0], VerificationLimits::default()),
        clause_from_formula(conclusion, VerificationLimits::default()),
    ) {
        if parent_clause.len() != concl_clause.len() || parent_clause.is_empty() {
            return KernelVerdict::Rejected("symmetry requires matching non-empty clauses".into());
        }
        let mut commuted = false;
        for k in 0..parent_clause.len() {
            if parent_clause[k].positive == concl_clause[k].positive
                && let (Atom::Eq(s, t), Atom::Eq(u, v)) =
                    (&parent_clause[k].atom, &concl_clause[k].atom)
                && ((u == t && v == s) || (u == s && v == t))
                && parent_clause
                    .iter()
                    .enumerate()
                    .all(|(j, l)| j == k || *l == concl_clause[j])
            {
                commuted = true;
                break;
            }
        }
        if commuted {
            KernelVerdict::Certified
        } else {
            KernelVerdict::Rejected(
                "symmetry conclusion does not match commuted parent equality".into(),
            )
        }
    } else {
        KernelVerdict::Rejected("symmetry parent is not an equality".into())
    }
}

/// Match a nonempty single-hole function context around either orientation of
/// the parent equality. All siblings along the selected path remain exact.
pub(super) fn congruent_term_context(s: &Term, t: &Term, u: &Term, v: &Term) -> bool {
    match (u, v) {
        (Term::App(f, left), Term::App(g, right))
            if f == g && left.len() == right.len() && matches!(left.len(), 1 | 2) =>
        {
            left.iter().zip(right).enumerate().any(|(i, (a, b))| {
                (((a == s && b == t) || (a == t && b == s)) || congruent_term_context(s, t, a, b))
                    && left
                        .iter()
                        .zip(right)
                        .enumerate()
                        .all(|(j, (x, y))| i == j || x == y)
            })
        }
        _ => false,
    }
}

pub(super) fn verify_congruence(parents: &[Formula], conclusion: &Formula) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Rejected("congruence must have one parent".into());
    }
    if let (Some((parent_pos, parent_s, parent_t)), Some((concl_pos, concl_u, concl_v))) = (
        equality_parts(strip_forall_core(&parents[0])),
        equality_parts(strip_forall_core(conclusion)),
    ) {
        if !parent_pos || !concl_pos {
            return KernelVerdict::Rejected("congruence requires positive equalities".into());
        }
        if congruent_term_context(parent_s, parent_t, concl_u, concl_v) {
            KernelVerdict::Certified
        } else {
            KernelVerdict::Rejected(
                "congruence conclusion is not congruent to parent equality".into(),
            )
        }
    } else if let (Some(parent_clause), Some(concl_clause)) = (
        clause_from_formula(&parents[0], VerificationLimits::default()),
        clause_from_formula(conclusion, VerificationLimits::default()),
    ) {
        if parent_clause.len() != concl_clause.len() || parent_clause.is_empty() {
            return KernelVerdict::Rejected(
                "congruence requires matching non-empty clauses".into(),
            );
        }
        let mut congruent = false;
        for k in 0..parent_clause.len() {
            if parent_clause[k].positive
                && concl_clause[k].positive
                && let (Atom::Eq(s, t), Atom::Eq(u, v)) =
                    (&parent_clause[k].atom, &concl_clause[k].atom)
                && congruent_term_context(s, t, u, v)
                && parent_clause
                    .iter()
                    .enumerate()
                    .all(|(j, l)| j == k || *l == concl_clause[j])
            {
                congruent = true;
                break;
            }
        }
        if congruent {
            KernelVerdict::Certified
        } else {
            KernelVerdict::Rejected(
                "congruence conclusion is not congruent to parent equality".into(),
            )
        }
    } else {
        KernelVerdict::Rejected(
            "congruence parent or conclusion is not an equality or clause".into(),
        )
    }
}

/// Verify the ground unit-equality normalization emitted by the certified
/// EPR+Eq path. One parent is the clause being normalized (the target);
/// the remaining parents are positive ground unit equalities that justify
/// congruence replacement. The target is identified by shape — the parent
/// that is not a positive ground unit equality — rather than by position,
/// and both the target and the conclusion are normalized with the same
/// classes before comparison, so the verdict does not depend on which
/// class representative either side happened to pick (the search-side
/// union-find is rank-based while this checker is left-biased; both agree
/// on connectivity but may elect different representatives). This
/// deliberately excludes non-ground and non-unit equality rewriting until
/// the broader superposition certificate is implemented.
pub(super) fn verify_equality_normalization(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() < 2 {
        return KernelVerdict::Rejected(
            "equality_normalization requires a target and equality parents".into(),
        );
    }
    if parents
        .iter()
        .any(|parent| formula_size(parent) > limits.max_formula_nodes)
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive(
            "equality_normalization exceeded strict formula-size limit".into(),
        );
    }
    let Some(goal) = clause_from_formula(conclusion, limits) else {
        return KernelVerdict::Inconclusive(
            "equality_normalization conclusion is not a supported clause".into(),
        );
    };
    let mut parsed = Vec::with_capacity(parents.len());
    for parent in parents {
        let Some(clause) = clause_from_formula(parent, limits) else {
            return KernelVerdict::Inconclusive(
                "equality_normalization parent is not a supported clause".into(),
            );
        };
        parsed.push(clause);
    }
    let mut saw_inconclusive = false;
    for target_idx in 0..parsed.len() {
        let mut classes = GroundEqualityClasses::default();
        let mut others_valid = true;
        for (idx, clause) in parsed.iter().enumerate() {
            if idx == target_idx {
                continue;
            }
            if clause.len() != 1 || !clause[0].positive {
                others_valid = false;
                break;
            }
            let Atom::Eq(left, right) = &clause[0].atom else {
                others_valid = false;
                break;
            };
            if term_var_set(left).is_empty()
                && term_var_set(right).is_empty()
                && is_ground_constant_term(left)
                && is_ground_constant_term(right)
            {
                classes.union(left, right);
            } else {
                // A non-ground equality parent is outside the strict
                // fragment: fail open so the candidate is discarded without
                // claiming unsoundness.
                saw_inconclusive = true;
                others_valid = false;
                break;
            }
        }
        if !others_valid {
            continue;
        }
        let Ok(normalized_target) = normalize_eq_clause(&parsed[target_idx], &mut classes) else {
            // A positive reflexive target is a dropped tautology, never an
            // emitted normalization step.
            continue;
        };
        let Ok(normalized_goal) = normalize_eq_clause(&goal, &mut classes) else {
            continue;
        };
        if clause_alpha_equiv(&normalized_target, &normalized_goal) {
            return KernelVerdict::Certified;
        }
    }
    if saw_inconclusive {
        return KernelVerdict::Inconclusive(
            "equality_normalization requires ground constant equalities".into(),
        );
    }
    KernelVerdict::Rejected("equality_normalization conclusion is not the normalized target".into())
}

/// Normalize a clause by class representatives, recursing into nested
/// function arguments so congruence under function symbols is honored.
/// Negative reflexive equalities are deleted (false disjuncts); a positive
/// reflexive equality signals a tautology (`Err(())`), which the search
/// side drops silently instead of emitting as a step.
pub(super) fn normalize_eq_clause(
    clause: &[Literal],
    classes: &mut GroundEqualityClasses,
) -> Result<Vec<Literal>, ()> {
    let mut normalized = Vec::with_capacity(clause.len());
    for literal in clause {
        let atom = match &literal.atom {
            Atom::Pred(predicate, args) => Atom::Pred(
                *predicate,
                args.iter()
                    .map(|term| normalize_eq_term(term, classes))
                    .collect(),
            ),
            Atom::Eq(left, right) => {
                let left = normalize_eq_term(left, classes);
                let right = normalize_eq_term(right, classes);
                if left == right {
                    if literal.positive {
                        return Err(());
                    }
                    continue;
                }
                Atom::Eq(left, right)
            }
        };
        normalized.push(Literal {
            positive: literal.positive,
            atom,
        });
    }
    Ok(normalized)
}

pub(super) fn normalize_eq_term(term: &Term, classes: &mut GroundEqualityClasses) -> Term {
    match term {
        Term::Var(_) => term.clone(),
        Term::App(symbol, args) if args.is_empty() => classes.representative(term),
        Term::App(symbol, args) => Term::App(
            *symbol,
            args.iter()
                .map(|arg| normalize_eq_term(arg, classes))
                .collect(),
        ),
    }
}

#[derive(Default)]
pub(super) struct GroundEqualityClasses {
    parent: HashMap<Term, Term>,
}

impl GroundEqualityClasses {
    fn find(&mut self, term: &Term) -> Term {
        let Some(parent) = self.parent.get(term).cloned() else {
            return term.clone();
        };
        if parent == *term {
            return parent;
        }
        let root = self.find(&parent);
        self.parent.insert(term.clone(), root.clone());
        root
    }

    fn union(&mut self, left: &Term, right: &Term) {
        let left_root = self.find(left);
        let right_root = self.find(right);
        self.parent
            .entry(left_root.clone())
            .or_insert(left_root.clone());
        self.parent
            .entry(right_root.clone())
            .or_insert(right_root.clone());
        if left_root != right_root {
            self.parent.insert(right_root, left_root);
        }
    }

    fn representative(&mut self, term: &Term) -> Term {
        self.find(term)
    }
}

pub(super) fn is_ground_constant_term(term: &Term) -> bool {
    matches!(term, Term::App(_, args) if args.is_empty())
}

pub(super) fn is_valid_transitivity_step(
    s1: &Term,
    s2: &Term,
    t1: &Term,
    t2: &Term,
    u1: &Term,
    u2: &Term,
) -> bool {
    let s2_t1 = s2 == t1;
    let s2_t2 = s2 == t2;
    let s1_t1 = s1 == t1;
    let s1_t2 = s1 == t2;
    let u_s1_t2 = (u1 == s1 && u2 == t2) || (u1 == t2 && u2 == s1);
    let u_s1_t1 = (u1 == s1 && u2 == t1) || (u1 == t1 && u2 == s1);
    let u_s2_t2 = (u1 == s2 && u2 == t2) || (u1 == t2 && u2 == s2);
    let u_s2_t1 = (u1 == s2 && u2 == t1) || (u1 == t1 && u2 == s2);
    (s2_t1 && u_s1_t2) || (s2_t2 && u_s1_t1) || (s1_t1 && u_s2_t2) || (s1_t2 && u_s2_t1)
}

pub(super) fn verify_transitivity<'a>(
    parents: &'a [Formula],
    conclusion: &'a Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() < 2 {
        return KernelVerdict::Rejected("transitivity requires at least two parents".into());
    }
    if parents
        .iter()
        .any(|parent| formula_size(parent) > limits.max_formula_nodes)
        || formula_size(conclusion) > limits.max_formula_nodes
    {
        return KernelVerdict::Inconclusive(
            "transitivity exceeded strict formula-size limit".into(),
        );
    }
    if parents.len() > 2 {
        let Some((goal_left, goal_right)) = positive_equality(conclusion) else {
            return KernelVerdict::Rejected(
                "multi-parent transitivity conclusion is not a positive equality".into(),
            );
        };
        let mut adjacency: HashMap<&'a Term, Vec<&'a Term>> = HashMap::new();
        for p in parents {
            if let Some((a, b)) = positive_equality(p) {
                adjacency.entry(a).or_default().push(b);
                adjacency.entry(b).or_default().push(a);
            } else {
                return KernelVerdict::Rejected(
                    "multi-parent transitivity requires unit equality parents".into(),
                );
            }
        }
        let mut queue = std::collections::VecDeque::new();
        let mut visited = HashSet::new();
        queue.push_back(goal_left);
        visited.insert(goal_left);
        while let Some(curr) = queue.pop_front() {
            if curr == goal_right {
                return KernelVerdict::Certified;
            }
            if let Some(neighbors) = adjacency.get(curr) {
                for &next in neighbors {
                    if visited.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
        }
        return KernelVerdict::Rejected(
            "multi-parent transitivity conclusion is not a connected equality chain".into(),
        );
    }
    if let (Some(c0), Some(c1), Some(concl)) = (
        clause_from_formula(&parents[0], limits),
        clause_from_formula(&parents[1], limits),
        clause_from_formula(conclusion, limits),
    ) {
        if c1.len() == 1
            && c1[0].positive
            && c0.len() == concl.len()
            && let Atom::Eq(t1, t2) = &c1[0].atom
        {
            for k in 0..c0.len() {
                if c0[k].positive
                    && concl[k].positive
                    && let (Atom::Eq(s1, s2), Atom::Eq(u1, u2)) = (&c0[k].atom, &concl[k].atom)
                    && is_valid_transitivity_step(s1, s2, t1, t2, u1, u2)
                    && c0.iter().enumerate().all(|(j, l)| j == k || *l == concl[j])
                {
                    return KernelVerdict::Certified;
                }
            }
        }
        if c0.len() == 1
            && c0[0].positive
            && c1.len() == concl.len()
            && let Atom::Eq(t1, t2) = &c0[0].atom
        {
            for k in 0..c1.len() {
                if c1[k].positive
                    && concl[k].positive
                    && let (Atom::Eq(s1, s2), Atom::Eq(u1, u2)) = (&c1[k].atom, &concl[k].atom)
                    && is_valid_transitivity_step(s1, s2, t1, t2, u1, u2)
                    && c1.iter().enumerate().all(|(j, l)| j == k || *l == concl[j])
                {
                    return KernelVerdict::Certified;
                }
            }
        }
    }
    let Some((left_a, left_b)) = positive_equality(&parents[0]) else {
        return KernelVerdict::Rejected("transitivity parent is not a positive equality".into());
    };
    let Some((right_a, right_b)) = positive_equality(&parents[1]) else {
        return KernelVerdict::Rejected("transitivity parent is not a positive equality".into());
    };
    let Some((goal_left, goal_right)) = positive_equality(conclusion) else {
        return KernelVerdict::Rejected(
            "transitivity conclusion is not a positive equality".into(),
        );
    };

    if is_valid_transitivity_step(left_a, left_b, right_a, right_b, goal_left, goal_right) {
        return KernelVerdict::Certified;
    }
    KernelVerdict::Rejected("transitivity conclusion is not a parent equality chain".into())
}

pub(super) fn positive_equality(formula: &Formula) -> Option<(&Term, &Term)> {
    match formula {
        Formula::Atom(Atom::Eq(left, right)) => Some((left, right)),
        _ => None,
    }
}

pub(super) fn instantiate_horn_rule(
    rule: &Formula,
    fact: &Formula,
    steps: &mut usize,
    limits: VerificationLimits,
) -> Option<Formula> {
    let Formula::Implies(antecedent, consequent) = rule else {
        return None;
    };
    let mut substitution = HashMap::new();
    let mut bound = HashMap::new();
    if !match_universal_instance(
        antecedent,
        fact,
        &mut substitution,
        &mut bound,
        steps,
        limits,
    ) {
        return None;
    }
    if consequent
        .free_vars()
        .iter()
        .any(|variable| !substitution.contains_key(variable))
    {
        return None;
    }
    let mut core_substitution = Substitution::new();
    for (variable, term) in substitution {
        core_substitution.bind(variable, term);
    }
    Some(core_substitution.apply_formula(consequent))
}

pub(super) fn formula_equivalent_with_limit(
    left: &Formula,
    right: &Formula,
    limits: VerificationLimits,
) -> bool {
    let mut steps = 0;
    let (Some(left_nnf), Some(right_nnf)) =
        (to_nnf_checked(left, limits), to_nnf_checked(right, limits))
    else {
        return false;
    };
    let Some(left) = canonicalize_equivalence(&left_nnf, &mut steps, limits) else {
        return false;
    };
    let Some(right) = canonicalize_equivalence(&right_nnf, &mut steps, limits) else {
        return false;
    };
    alpha_equiv(&left, &right)
}

pub(super) fn strip_leading_foralls<'a>(
    formula: &'a Formula,
    binders: &mut Vec<VarId>,
) -> &'a Formula {
    let mut current = formula;
    while let Formula::Forall(variable, body) = current {
        binders.push(*variable);
        current = body;
    }
    current
}

pub(super) fn flatten_conjunction<'a>(formula: &'a Formula, parts: &mut Vec<&'a Formula>) {
    match formula {
        Formula::And(children) => {
            for child in children {
                flatten_conjunction(child, parts);
            }
        }
        _ => parts.push(formula),
    }
}

pub(super) fn flatten_disjunction<'a>(formula: &'a Formula, parts: &mut Vec<&'a Formula>) {
    match formula {
        Formula::Or(children) => {
            for child in children {
                flatten_disjunction(child, parts);
            }
        }
        _ => parts.push(formula),
    }
}

pub(super) fn match_conjunction_parts(
    parents: &[Formula],
    conclusion: &[&Formula],
    used: &mut [bool],
    index: usize,
    steps: &mut usize,
    limits: VerificationLimits,
) -> bool {
    *steps += 1;
    if *steps > limits.max_equivalence_steps {
        return false;
    }
    if index == parents.len() {
        return true;
    }
    for target_index in 0..conclusion.len() {
        if used[target_index] {
            continue;
        }
        if alpha_equiv(&parents[index], conclusion[target_index]) {
            used[target_index] = true;
            if match_conjunction_parts(parents, conclusion, used, index + 1, steps, limits) {
                return true;
            }
            used[target_index] = false;
        }
    }
    false
}

pub(super) fn match_disjunction_parts(
    parents: &[&Formula],
    conclusion: &[&Formula],
    used: &mut [bool],
    index: usize,
    steps: &mut usize,
    limits: VerificationLimits,
) -> bool {
    *steps += 1;
    if *steps > limits.max_equivalence_steps {
        return false;
    }
    if index == parents.len() {
        return true;
    }
    for target_index in 0..conclusion.len() {
        if used[target_index] {
            continue;
        }
        if alpha_equiv(parents[index], conclusion[target_index]) {
            used[target_index] = true;
            if match_disjunction_parts(parents, conclusion, used, index + 1, steps, limits) {
                return true;
            }
            used[target_index] = false;
        }
    }
    false
}

#[derive(Clone, Default)]
pub(super) struct ExistentialGenerationState {
    bound: HashMap<VarId, VarId>,
    witnesses: HashMap<VarId, Term>,
    existential_vars: HashSet<VarId>,
    introduced: usize,
}

pub(super) fn match_existential_generation(
    parent: &Formula,
    conclusion: &Formula,
    state: &mut ExistentialGenerationState,
    steps: &mut usize,
    limits: VerificationLimits,
) -> bool {
    *steps += 1;
    if *steps > limits.max_equivalence_steps {
        return false;
    }
    if let Formula::Exists(target_var, target_body) = conclusion {
        if let Formula::Exists(parent_var, parent_body) = parent {
            let mut preserved = state.clone();
            preserved.bound.insert(*parent_var, *target_var);
            if match_existential_generation(parent_body, target_body, &mut preserved, steps, limits)
            {
                *state = preserved;
                return true;
            }
        }
        let mut introduced = state.clone();
        introduced.existential_vars.insert(*target_var);
        introduced.introduced += 1;
        if match_existential_generation(parent, target_body, &mut introduced, steps, limits) {
            *state = introduced;
            return true;
        }
        return false;
    }

    let mut candidate = state.clone();
    let matched = match (parent, conclusion) {
        (Formula::Forall(parent_var, parent_body), Formula::Forall(target_var, target_body)) => {
            candidate.bound.insert(*parent_var, *target_var);
            match_existential_generation(parent_body, target_body, &mut candidate, steps, limits)
        }
        (Formula::Exists(parent_var, parent_body), Formula::Exists(target_var, target_body)) => {
            candidate.bound.insert(*parent_var, *target_var);
            match_existential_generation(parent_body, target_body, &mut candidate, steps, limits)
        }
        (Formula::Neg(parent_inner), Formula::Neg(target_inner)) => {
            match_existential_generation(parent_inner, target_inner, &mut candidate, steps, limits)
        }
        (Formula::And(parent_parts), Formula::And(target_parts))
        | (Formula::Or(parent_parts), Formula::Or(target_parts)) => {
            parent_parts.len() == target_parts.len()
                && parent_parts
                    .iter()
                    .zip(target_parts)
                    .all(|(parent, target)| {
                        match_existential_generation(parent, target, &mut candidate, steps, limits)
                    })
        }
        (
            Formula::Implies(parent_left, parent_right),
            Formula::Implies(target_left, target_right),
        )
        | (Formula::Iff(parent_left, parent_right), Formula::Iff(target_left, target_right)) => {
            match_existential_generation(parent_left, target_left, &mut candidate, steps, limits)
                && match_existential_generation(
                    parent_right,
                    target_right,
                    &mut candidate,
                    steps,
                    limits,
                )
        }
        (Formula::Atom(parent_atom), Formula::Atom(target_atom)) => {
            match_existential_atom(parent_atom, target_atom, &mut candidate)
        }
        (Formula::True, Formula::True) | (Formula::False, Formula::False) => true,
        _ => false,
    };
    if matched {
        *state = candidate;
    }
    matched
}

pub(super) fn match_existential_atom(
    parent: &Atom,
    conclusion: &Atom,
    state: &mut ExistentialGenerationState,
) -> bool {
    match (parent, conclusion) {
        (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args)) => {
            left_symbol == right_symbol
                && left_args.len() == right_args.len()
                && left_args
                    .iter()
                    .zip(right_args)
                    .all(|(left, right)| match_existential_term(left, right, state))
        }
        (Atom::Eq(left_a, left_b), Atom::Eq(right_a, right_b)) => {
            match_existential_term(left_a, right_a, state)
                && match_existential_term(left_b, right_b, state)
        }
        _ => false,
    }
}

pub(super) fn match_existential_term(
    parent: &Term,
    conclusion: &Term,
    state: &mut ExistentialGenerationState,
) -> bool {
    match (parent, conclusion) {
        (parent, Term::Var(conclusion_var)) if state.existential_vars.contains(conclusion_var) => {
            match state.witnesses.get(conclusion_var) {
                Some(witness) => witness == parent,
                None => {
                    state.witnesses.insert(*conclusion_var, parent.clone());
                    true
                }
            }
        }
        (Term::Var(left), Term::Var(right)) => {
            state.bound.get(left).copied().unwrap_or(*left) == *right
        }
        (Term::App(left_symbol, left_args), Term::App(right_symbol, right_args)) => {
            left_symbol == right_symbol
                && left_args.len() == right_args.len()
                && left_args
                    .iter()
                    .zip(right_args)
                    .all(|(left, right)| match_existential_term(left, right, state))
        }
        _ => false,
    }
}

pub(super) fn leading_forall_core(formula: &Formula) -> (Vec<VarId>, &Formula) {
    let mut variables = Vec::new();
    let mut current = formula;
    while let Formula::Forall(variable, body) = current {
        variables.push(*variable);
        current = body;
    }
    (variables, current)
}

pub(super) fn alpha_equiv_universally_closed(left: &Formula, right: &Formula) -> bool {
    fn close(formula: &Formula) -> Formula {
        let mut variables: Vec<_> = formula.free_vars().into_iter().collect();
        variables.sort_unstable();
        variables
            .into_iter()
            .rev()
            .fold(formula.clone(), |body, variable| {
                Formula::forall(variable, body)
            })
    }
    alpha_equiv(&close(left), &close(right))
}

pub(super) fn match_universal_instance(
    parent: &Formula,
    target: &Formula,
    substitution: &mut HashMap<VarId, Term>,
    bound: &mut HashMap<VarId, VarId>,
    steps: &mut usize,
    limits: VerificationLimits,
) -> bool {
    *steps += 1;
    if *steps > limits.max_equivalence_steps {
        return false;
    }
    match (parent, target) {
        (Formula::Atom(left), Formula::Atom(right)) => {
            match_instance_atom(left, right, substitution, bound)
        }
        (Formula::Neg(left), Formula::Neg(right)) => {
            match_universal_instance(left, right, substitution, bound, steps, limits)
        }
        (Formula::And(left), Formula::And(right)) | (Formula::Or(left), Formula::Or(right)) => {
            left.len() == right.len()
                && left.iter().zip(right).all(|(left, right)| {
                    match_universal_instance(left, right, substitution, bound, steps, limits)
                })
        }
        (Formula::Implies(left_a, left_b), Formula::Implies(right_a, right_b))
        | (Formula::Iff(left_a, left_b), Formula::Iff(right_a, right_b)) => {
            match_universal_instance(left_a, right_a, substitution, bound, steps, limits)
                && match_universal_instance(left_b, right_b, substitution, bound, steps, limits)
        }
        (Formula::Forall(left_var, left_body), Formula::Forall(right_var, right_body))
        | (Formula::Exists(left_var, left_body), Formula::Exists(right_var, right_body)) => {
            let mut nested = substitution.clone();
            let mut nested_bound = bound.clone();
            nested.remove(left_var);
            nested_bound.insert(*left_var, *right_var);
            let matched = match_universal_instance(
                left_body,
                right_body,
                &mut nested,
                &mut nested_bound,
                steps,
                limits,
            );
            if matched {
                *substitution = nested;
                *bound = nested_bound;
            }
            matched
        }
        (Formula::True, Formula::True) | (Formula::False, Formula::False) => true,
        _ => false,
    }
}

pub(super) fn match_instance_atom(
    parent: &Atom,
    target: &Atom,
    substitution: &mut HashMap<VarId, Term>,
    bound: &HashMap<VarId, VarId>,
) -> bool {
    match (parent, target) {
        (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args)) => {
            left_symbol == right_symbol
                && left_args.len() == right_args.len()
                && left_args
                    .iter()
                    .zip(right_args)
                    .all(|(left, right)| match_instance_term(left, right, substitution, bound))
        }
        (Atom::Eq(left_a, left_b), Atom::Eq(right_a, right_b)) => {
            match_instance_term(left_a, right_a, substitution, bound)
                && match_instance_term(left_b, right_b, substitution, bound)
        }
        _ => false,
    }
}

pub(super) fn match_instance_term(
    parent: &Term,
    target: &Term,
    substitution: &mut HashMap<VarId, Term>,
    bound: &HashMap<VarId, VarId>,
) -> bool {
    match parent {
        Term::Var(var) if bound.contains_key(var) => {
            matches!(target, Term::Var(target_var) if bound.get(var) == Some(target_var))
        }
        Term::Var(var) => match substitution.get(var) {
            Some(existing) => existing == target,
            None => {
                substitution.insert(*var, target.clone());
                true
            }
        },
        Term::App(left_symbol, left_args) => match target {
            Term::App(right_symbol, right_args) => {
                left_symbol == right_symbol
                    && left_args.len() == right_args.len()
                    && left_args
                        .iter()
                        .zip(right_args)
                        .all(|(left, right)| match_instance_term(left, right, substitution, bound))
            }
            Term::Var(_) => false,
        },
    }
}

pub(super) fn formula_size(formula: &Formula) -> usize {
    match formula {
        Formula::Atom(Atom::Pred(_, terms)) => 1 + terms.iter().map(term_size).sum::<usize>(),
        Formula::Atom(Atom::Eq(left, right)) => 1 + term_size(left) + term_size(right),
        Formula::Neg(inner) | Formula::Forall(_, inner) | Formula::Exists(_, inner) => {
            1 + formula_size(inner)
        }
        Formula::And(parts) | Formula::Or(parts) => {
            1 + parts.iter().map(formula_size).sum::<usize>()
        }
        Formula::Implies(left, right) | Formula::Iff(left, right) => {
            1 + formula_size(left) + formula_size(right)
        }
        Formula::True | Formula::False => 1,
    }
}

pub(super) fn lowered_clause_literal_count(formula: &Formula, limits: VerificationLimits) -> usize {
    clause_from_formula(formula, limits).map_or(0, |clause| clause.len())
}

pub(super) fn term_size(term: &Term) -> usize {
    match term {
        Term::Var(_) => 1,
        Term::App(_, args) => 1 + args.iter().map(term_size).sum::<usize>(),
    }
}

pub(super) fn atom_term_size(atom: &Atom) -> usize {
    match atom {
        Atom::Pred(_, args) => args.iter().map(term_size).sum(),
        Atom::Eq(left, right) => term_size(left) + term_size(right),
    }
}

pub(super) fn clause_term_size(clause: &[Literal]) -> usize {
    clause.iter().fold(0usize, |size, literal| {
        size.saturating_add(atom_term_size(&literal.atom))
    })
}

pub(super) fn term_depth(term: &Term) -> usize {
    match term {
        Term::Var(_) => 0,
        Term::App(_, args) => 1 + args.iter().map(term_depth).max().unwrap_or(0),
    }
}

pub(super) fn atom_term_depth(atom: &Atom) -> usize {
    match atom {
        Atom::Pred(_, args) => args.iter().map(term_depth).max().unwrap_or(0),
        Atom::Eq(left, right) => term_depth(left).max(term_depth(right)),
    }
}

pub(super) fn clause_term_depth(clause: &[Literal]) -> usize {
    clause
        .iter()
        .map(|literal| atom_term_depth(&literal.atom))
        .max()
        .unwrap_or(0)
}

pub(super) fn canonicalize_equivalence(
    formula: &Formula,
    steps: &mut usize,
    limits: VerificationLimits,
) -> Option<Formula> {
    *steps += 1;
    if *steps > limits.max_equivalence_steps {
        return None;
    }
    let result = match formula {
        Formula::And(parts) => {
            let mut flattened = Vec::new();
            for part in parts {
                let part = canonicalize_equivalence(part, steps, limits)?;
                match part {
                    Formula::And(nested) => flattened.extend(nested),
                    other => flattened.push(other),
                }
            }
            deduplicate_and_sort_formulas(&mut flattened);
            match flattened.len() {
                0 => Formula::True,
                1 => flattened.pop().expect("one canonical conjunct"),
                _ => Formula::And(flattened),
            }
        }
        Formula::Or(parts) => {
            let mut flattened = Vec::new();
            for part in parts {
                let part = canonicalize_equivalence(part, steps, limits)?;
                match part {
                    Formula::Or(nested) => flattened.extend(nested),
                    other => flattened.push(other),
                }
            }
            deduplicate_and_sort_formulas(&mut flattened);
            match flattened.len() {
                0 => Formula::False,
                1 => flattened.pop().expect("one canonical disjunct"),
                _ => Formula::Or(flattened),
            }
        }
        Formula::Neg(inner) => Formula::neg(canonicalize_equivalence(inner, steps, limits)?),
        Formula::Forall(var, inner) => {
            Formula::forall(*var, canonicalize_equivalence(inner, steps, limits)?)
        }
        Formula::Exists(var, inner) => {
            Formula::exists(*var, canonicalize_equivalence(inner, steps, limits)?)
        }
        Formula::Implies(left, right) => Formula::implies(
            canonicalize_equivalence(left, steps, limits)?,
            canonicalize_equivalence(right, steps, limits)?,
        ),
        Formula::Iff(left, right) => {
            let mut parts = vec![
                Formula::or(vec![Formula::neg((**left).clone()), (**right).clone()]),
                Formula::or(vec![Formula::neg((**right).clone()), (**left).clone()]),
            ];
            for part in &mut parts {
                *part = canonicalize_equivalence(part, steps, limits)?;
            }
            deduplicate_and_sort_formulas(&mut parts);
            Formula::And(parts)
        }
        Formula::Atom(_) | Formula::True | Formula::False => formula.clone(),
    };
    Some(result)
}

pub(super) fn deduplicate_and_sort_formulas(formulas: &mut Vec<Formula>) {
    formulas.sort_by_key(|formula| format!("{formula:?}"));
    formulas.dedup();
}

pub(super) fn verify_existential_free_identity(
    parents: &[Formula],
    conclusion: &Formula,
) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Inconclusive(
            "strict kernel currently supports only single-parent skolemisation".into(),
        );
    }
    if contains_exists(&parents[0]) {
        return KernelVerdict::Inconclusive(
            "existential Skolemization is not yet implemented by the strict kernel".into(),
        );
    }
    verify_alpha_identity(parents, conclusion)
}
