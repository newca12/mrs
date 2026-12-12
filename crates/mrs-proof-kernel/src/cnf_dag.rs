//! CNF expansion outcomes and the proof DAG (build, topological order, parents) (extracted from lib.rs; semantics unchanged).

use super::*;

/// Why a CNF expansion stopped.
///
/// The two reasons are different in kind and must not be reported alike: a
/// budget that ran out is the checker giving up, while an unsupported shape is
/// a fact about the input. The caller needs to tell them apart to decide
/// between `Inconclusive` and a rule-shaped refusal, and the difference is also
/// what tells a maintainer which one to fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CnfExpansion {
    Complete,
    /// A ceiling was reached.
    Budget,
    /// The matrix contains a shape this expander does not produce.
    Unsupported,
}

impl CnfExpansion {
    pub(super) fn is_complete(self) -> bool {
        self == CnfExpansion::Complete
    }
}

pub(super) fn cnf_expand(
    formula: &Formula,
    output: &mut Vec<Vec<Literal>>,
    limits: VerificationLimits,
) -> CnfExpansion {
    match formula {
        Formula::And(parts) => {
            for part in parts {
                let outcome = cnf_expand(part, output, limits);
                if !outcome.is_complete() {
                    return outcome;
                }
                if output.len() > limits.max_expansion_clauses {
                    return CnfExpansion::Budget;
                }
            }
            CnfExpansion::Complete
        }
        Formula::Or(parts) => {
            let mut clauses = vec![Vec::<Literal>::new()];
            for part in parts {
                let mut child = Vec::new();
                let outcome = cnf_expand(part, &mut child, limits);
                if !outcome.is_complete() {
                    return outcome;
                }
                let mut next = Vec::new();
                for left in &clauses {
                    for right in &child {
                        let mut merged = left.clone();
                        merged.extend(right.clone());
                        if merged.len() > limits.max_clause_literals {
                            return CnfExpansion::Budget;
                        }
                        next.push(merged);
                        if next.len() > limits.max_expansion_clauses {
                            return CnfExpansion::Budget;
                        }
                    }
                }
                clauses = next;
            }
            if output.len().saturating_add(clauses.len()) > limits.max_expansion_clauses {
                return CnfExpansion::Budget;
            }
            output.extend(clauses);
            CnfExpansion::Complete
        }
        Formula::Atom(atom) => {
            if output.len() >= limits.max_expansion_clauses {
                return CnfExpansion::Budget;
            }
            output.push(vec![Literal {
                positive: true,
                atom: atom.clone(),
            }]);
            CnfExpansion::Complete
        }
        Formula::Neg(inner) => match inner.as_ref() {
            Formula::Atom(atom) => {
                if output.len() >= limits.max_expansion_clauses {
                    return CnfExpansion::Budget;
                }
                output.push(vec![Literal {
                    positive: false,
                    atom: atom.clone(),
                }]);
                CnfExpansion::Complete
            }
            // A negation of anything but an atom means the matrix is not in the
            // shape the normalizer is supposed to produce.
            _ => CnfExpansion::Unsupported,
        },
        Formula::False => {
            if output.len() >= limits.max_expansion_clauses {
                return CnfExpansion::Budget;
            }
            output.push(Vec::new());
            CnfExpansion::Complete
        }
        Formula::True => CnfExpansion::Complete,
        Formula::Forall(_, inner) => cnf_expand(inner, output, limits),
        Formula::Implies(_, _) | Formula::Iff(_, _) | Formula::Exists(_, _) => {
            CnfExpansion::Unsupported
        }
    }
}

pub(super) fn definition_head<'a>(
    formula: &'a FOFFormula<'a>,
    symbol: &str,
) -> Option<&'a [FOFTerm<'a>]> {
    match formula {
        FOFFormula::Atomic(FOFAtomicFormula::Plain(name, args)) if name.as_str() == symbol => {
            Some(args)
        }
        _ => None,
    }
}

pub(super) fn strip_forall_fof<'a>(formula: &'a FOFFormula<'a>) -> &'a FOFFormula<'a> {
    match formula {
        FOFFormula::Parens(inner) => strip_forall_fof(inner),
        FOFFormula::Quantified {
            quantifier: Quantifier::Forall,
            formula,
            ..
        } => strip_forall_fof(formula),
        _ => formula,
    }
}

pub(super) fn collect_free_variable_names(formula: &FOFFormula<'_>, out: &mut HashSet<String>) {
    fn walk(formula: &FOFFormula<'_>, bound: &mut HashSet<String>, out: &mut HashSet<String>) {
        match formula {
            FOFFormula::Atomic(atom) => match atom {
                FOFAtomicFormula::Plain(_, terms)
                | FOFAtomicFormula::Defined(_, terms)
                | FOFAtomicFormula::System(_, terms) => {
                    for term in terms {
                        collect_free_term_names(term, bound, out);
                    }
                }
                FOFAtomicFormula::True | FOFAtomicFormula::False => {}
            },
            FOFFormula::Negation(inner) | FOFFormula::Parens(inner) => walk(inner, bound, out),
            FOFFormula::Binary { left, right, .. } => {
                walk(left, bound, out);
                walk(right, bound, out);
            }
            FOFFormula::Equality(left, right) | FOFFormula::Inequality(left, right) => {
                collect_free_term_names(left, bound, out);
                collect_free_term_names(right, bound, out);
            }
            FOFFormula::Quantified {
                variables, formula, ..
            } => {
                let mut inserted = Vec::new();
                for variable in variables {
                    if bound.insert((*variable).to_string()) {
                        inserted.push(*variable);
                    }
                }
                walk(formula, bound, out);
                for variable in inserted {
                    bound.remove(variable);
                }
            }
        }
    }
    walk(formula, &mut HashSet::new(), out);
}

pub(super) fn collect_free_term_names(
    term: &FOFTerm<'_>,
    bound: &HashSet<String>,
    out: &mut HashSet<String>,
) {
    match term {
        FOFTerm::Variable(variable) => {
            if !bound.contains(*variable) {
                out.insert((*variable).to_string());
            }
        }
        FOFTerm::Function(_, args)
        | FOFTerm::DefinedFunction(_, args)
        | FOFTerm::SystemFunction(_, args) => {
            for arg in args {
                collect_free_term_names(arg, bound, out);
            }
        }
        FOFTerm::Number(_) | FOFTerm::DistinctObject(_) => {}
    }
}

pub(super) fn collect_term_variable_names(term: &FOFTerm<'_>, out: &mut HashSet<String>) {
    match term {
        FOFTerm::Variable(variable) => {
            out.insert((*variable).to_string());
        }
        FOFTerm::Function(_, args)
        | FOFTerm::DefinedFunction(_, args)
        | FOFTerm::SystemFunction(_, args) => {
            for arg in args {
                collect_term_variable_names(arg, out);
            }
        }
        FOFTerm::Number(_) | FOFTerm::DistinctObject(_) => {}
    }
}

pub(super) struct Node<'a> {
    pub(super) name: &'a str,
    pub(super) role: FormulaRole,
    pub(super) parents: Vec<ParentRef<'a>>,
    pub(super) rule: Option<&'a str>,
    pub(super) formula: &'a AnnotatedFormula<'a>,
    pub(super) is_false: bool,
}

pub(super) struct Dag<'a> {
    pub(super) nodes: Vec<Node<'a>>,
    pub(super) by_name: HashMap<&'a str, usize>,
    pub(super) topo: Vec<usize>,
    pub(super) roots: Vec<usize>,
}

pub(super) fn build_dag<'a>(
    proof: &'a mrs_tptp::TPTPProblem<'a>,
    limits: VerificationLimits,
) -> Result<Dag<'a>, KernelVerdict> {
    if proof.formulas.len() > limits.max_proof_nodes {
        return Err(KernelVerdict::Inconclusive(format!(
            "proof has {} formulas, exceeding limit {}",
            proof.formulas.len(),
            limits.max_proof_nodes
        )));
    }

    let mut nodes = Vec::with_capacity(proof.formulas.len());
    let mut by_name = HashMap::with_capacity(proof.formulas.len());
    for formula in &proof.formulas {
        if formula.role().is_type_declaration() {
            continue;
        }
        if !formula.is_fof() && !formula.is_cnf() {
            return Err(KernelVerdict::Inconclusive(format!(
                "proof node `{}` uses an unsupported dialect",
                formula.name()
            )));
        }
        let annotations = formula.annotations();
        let parents = annotations.map(|a| a.parent_refs()).unwrap_or_default();
        let rule = annotations.and_then(|a| a.inference_rule());
        let node = Node {
            name: formula.name(),
            role: formula.role(),
            parents,
            rule,
            formula,
            is_false: is_false_formula(formula),
        };
        if by_name.insert(node.name, nodes.len()).is_some() {
            return Err(KernelVerdict::Rejected(format!(
                "duplicate proof formula name `{}`",
                node.name
            )));
        }
        nodes.push(node);
    }

    if nodes.is_empty() {
        return Err(KernelVerdict::Inconclusive(
            "proof contains no FOF/CNF nodes".into(),
        ));
    }

    for node in &nodes {
        for parent in &node.parents {
            if !by_name.contains_key(parent.name) {
                return Err(KernelVerdict::Rejected(format!(
                    "node `{}` references unknown parent `{}`",
                    node.name, parent.name
                )));
            }
            let parent_node = &nodes[by_name[parent.name]];
            if (parent.negated
                || matches!(node.rule, Some("negated_conjecture" | "assume_negation")))
                && (parent_node.role != FormulaRole::Conjecture
                    || parent_node
                        .formula
                        .annotations()
                        .and_then(|a| a.file_source())
                        .is_none())
            {
                return Err(KernelVerdict::Rejected("assume_negation requires a source-bound conjecture, not an axiom or derived formula".into()));
            }
        }
    }

    let topo = topo_sort(&nodes, &by_name)?;
    let mut used_as_parent = HashSet::new();
    for node in &nodes {
        for parent in &node.parents {
            used_as_parent.insert(parent.name);
        }
    }
    let roots: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.is_false && !used_as_parent.contains(node.name))
        .map(|(idx, _)| idx)
        .collect();
    if roots.is_empty() {
        return Err(KernelVerdict::Rejected(
            "proof has no unparented `$false` root".into(),
        ));
    }

    // Nodes outside the root derivation are still validated individually
    // below, but they no longer invalidate the proof on their own:
    // unreachable nodes cannot affect the validity of the refutation
    // (typical cause: the exporter emits unused input axioms, e.g.
    // GEO127+1's `meet_defn`/`finish_point_defn` leaves). A forged
    // unreachable step is still rejected by its own verification.
    Ok(Dag {
        nodes,
        by_name,
        topo,
        roots,
    })
}

pub(super) fn topo_sort<'a>(
    nodes: &[Node<'a>],
    by_name: &HashMap<&'a str, usize>,
) -> Result<Vec<usize>, KernelVerdict> {
    let mut indegree = vec![0usize; nodes.len()];
    let mut children = vec![Vec::<usize>::new(); nodes.len()];
    for (idx, node) in nodes.iter().enumerate() {
        for parent in &node.parents {
            let parent_idx = *by_name.get(parent.name).expect("validated parent");
            indegree[idx] += 1;
            children[parent_idx].push(idx);
        }
    }
    let mut ready = std::collections::BinaryHeap::new();
    for (idx, &degree) in indegree.iter().enumerate() {
        if degree == 0 {
            ready.push(std::cmp::Reverse(idx));
        }
    }
    let mut order = Vec::with_capacity(nodes.len());
    while let Some(std::cmp::Reverse(idx)) = ready.pop() {
        order.push(idx);
        for &child in &children[idx] {
            indegree[child] -= 1;
            if indegree[child] == 0 {
                ready.push(std::cmp::Reverse(child));
            }
        }
    }
    if order.len() != nodes.len() {
        return Err(KernelVerdict::Rejected(
            "cycle in proof parent graph".into(),
        ));
    }
    Ok(order)
}

pub(super) fn parent_formulas<'a>(
    dag: &Dag<'a>,
    node: &Node<'a>,
    formulas: &HashMap<usize, Formula>,
    apply_pedigree_negation: bool,
) -> Result<Vec<Formula>, KernelVerdict> {
    let mut out = Vec::with_capacity(node.parents.len());
    for parent in &node.parents {
        let idx = *dag.by_name.get(parent.name).expect("validated parent");
        let mut formula = formulas.get(&idx).expect("lowered parent").clone();
        if apply_pedigree_negation && parent.negated {
            formula = Formula::neg(formula);
        }
        out.push(formula);
    }
    Ok(out)
}
