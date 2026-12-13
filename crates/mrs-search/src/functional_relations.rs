//! Bounded normalization of total functional predicates.
//!
//! Many TPTP encodings retain a relational presentation for a term-valued
//! operation even when the input provides explicit totality and uniqueness
//! axioms:
//!
//! ```text
//! p(X1, ..., Xn, f(X1, ..., Xn))
//! ~p(X1, ..., Xn, Y) | ~p(X1, ..., Xn, Z) | Y = Z
//! ```
//!
//! Under exactly those two premises, each `p(xs, y)` occurrence can be
//! replaced by `f(xs) = y`.  Normalizing this presentation can remove a large
//! predicate-equality detour from superposition (the TPTP HEN domain is the
//! motivating case), without treating equality as an ad-hoc rewrite rule.
//!
//! Every emitted clause is justified by ordinary resolution or
//! superposition. The original clauses and all intermediate proof nodes are
//! retained (anchors stay active; transformed roots and intermediates become
//! provenance) so strict checking replays the normalization and model paths
//! keep an equisatisfiable presentation rather than trusting this pass.

use mrs_calculus::ordering::TermOrdering;
use mrs_calculus::{resolution, superposition};
use mrs_core::clause::{Clause, ClauseIdGen, ClauseSource};
use mrs_core::term::Term;
use mrs_core::{Atom, Literal, SymbolId};
use smallvec::SmallVec;

#[derive(Clone, Debug)]
struct FunctionalRelation {
    predicate: SymbolId,
    function: SymbolId,
    arity: usize,
    closure: Clause,
    uniqueness: Clause,
    uniqueness_literals: [usize; 2],
}

#[derive(Clone, Debug)]
pub(crate) struct NormalizationResult {
    pub(crate) clauses: Vec<Clause>,
    pub(crate) provenance: Vec<Clause>,
    pub(crate) transformed: bool,
    pub(crate) relations: usize,
    pub(crate) normalized_clauses: usize,
}

/// Normalizes every syntactically total, uniquely-valued predicate found in
/// `clauses`.  Detection is deliberately narrow: distinct-variable input
/// positions, a direct closure term, and an exact three-literal uniqueness
/// clause.  Anything else is left untouched.
pub(crate) fn normalize_functional_relations(
    clauses: &[Clause],
    id_gen: &mut ClauseIdGen,
) -> NormalizationResult {
    let relations = find_functional_relations(clauses);
    if relations.is_empty() {
        return NormalizationResult {
            clauses: clauses.to_vec(),
            provenance: Vec::new(),
            transformed: false,
            relations: 0,
            normalized_clauses: 0,
        };
    }

    let mut active = Vec::with_capacity(clauses.len());
    let mut provenance = Vec::new();
    let mut normalized_clauses = 0;

    for clause in clauses {
        if is_relation_anchor(clause, &relations) {
            // Keep totality and uniqueness active as well as the normalized
            // consequences.  The two presentations together are
            // equisatisfiable with the original theory, which is required by
            // any certified SAT/model path; a consequence-only clause set
            // would be sufficient for refutation soundness but too weak for
            // model claims.
            active.push(clause.clone());
            continue;
        }
        let mut current = clause.clone();
        let mut chain = Vec::new();
        let mut normalized = false;
        let mut failed = false;

        while let Some((relation_index, literal_index)) =
            next_relation_literal(&current, &relations)
        {
            let relation = &relations[relation_index];
            let positive = current.literals[literal_index].is_positive();
            let before_relations = relation_literal_count(&current, relation.predicate);
            let steps = if positive {
                normalize_positive(&current, literal_index, relation, id_gen)
            } else {
                normalize_negative(&current, literal_index, relation, id_gen)
            };
            let Some(steps) = steps else {
                failed = true;
                break;
            };
            let final_clause = steps.last().expect("normalization has a final clause");
            if relation_literal_count(final_clause, relation.predicate) + 1 != before_relations {
                failed = true;
                break;
            }
            current = final_clause.clone();
            chain.extend(steps);
            normalized = true;
        }

        if failed {
            active.push(clause.clone());
            continue;
        }

        if normalized {
            // The final node remains active. Every preceding node is needed by
            // its witness; the original clause is a provenance-only root.
            provenance.push(clause.clone());
            if chain.len() > 1 {
                provenance.extend_from_slice(&chain[..chain.len() - 1]);
            }
            active.push(chain.pop().unwrap_or(current));
            normalized_clauses += 1;
        } else {
            active.push(clause.clone());
        }
    }

    // It is possible to detect a relation but see no eligible occurrence (for
    // example, a discarded uniqueness-only fragment). Keep active inputs in
    // that case rather than silently weakening the worker's premise set.
    let transformed = normalized_clauses > 0;
    if !transformed {
        return NormalizationResult {
            clauses: clauses.to_vec(),
            provenance: Vec::new(),
            transformed: false,
            relations: relations.len(),
            normalized_clauses: 0,
        };
    }

    NormalizationResult {
        clauses: active,
        provenance,
        transformed,
        relations: relations.len(),
        normalized_clauses,
    }
}

fn next_relation_literal(
    clause: &Clause,
    relations: &[FunctionalRelation],
) -> Option<(usize, usize)> {
    for (relation_index, relation) in relations.iter().enumerate() {
        if let Some(literal_index) = clause.literals.iter().position(|literal| {
            matches!(&literal.atom, Atom::Pred(predicate, args)
                if *predicate == relation.predicate && args.len() == relation.arity)
        }) {
            return Some((relation_index, literal_index));
        }
    }
    None
}

fn relation_literal_count(clause: &Clause, predicate: SymbolId) -> usize {
    clause
        .literals
        .iter()
        .filter(|literal| matches!(&literal.atom, Atom::Pred(symbol, _) if *symbol == predicate))
        .count()
}

fn is_relation_anchor(clause: &Clause, relations: &[FunctionalRelation]) -> bool {
    relations
        .iter()
        .any(|relation| relation.closure.id == clause.id || relation.uniqueness.id == clause.id)
}

fn normalize_positive(
    current: &Clause,
    literal_index: usize,
    relation: &FunctionalRelation,
    id_gen: &mut ClauseIdGen,
) -> Option<Vec<Clause>> {
    let current_selection_value = [literal_index];
    let current_selection = Some(current_selection_value.as_slice());
    for uniqueness_index in relation.uniqueness_literals {
        let first = resolution::resolve_selected(
            current,
            &relation.uniqueness,
            id_gen,
            current_selection,
            Some(&[uniqueness_index]),
            &Default::default(),
        );
        for intermediate in first {
            for (negative_index, literal) in intermediate.literals.iter().enumerate() {
                if !literal.is_negative()
                    || !matches!(&literal.atom, Atom::Pred(symbol, args)
                        if *symbol == relation.predicate && args.len() == relation.arity)
                {
                    continue;
                }
                let finals = resolution::resolve_selected(
                    &intermediate,
                    &relation.closure,
                    id_gen,
                    Some(&[negative_index]),
                    Some(&[0]),
                    &Default::default(),
                );
                if let Some(final_clause) = finals.into_iter().find(|candidate| {
                    relation_literal_count(candidate, relation.predicate) + 1
                        == relation_literal_count(current, relation.predicate)
                        && equality_literal_count(candidate) > equality_literal_count(current)
                }) {
                    let mut final_clause = final_clause;
                    final_clause.distance = current.distance;
                    return Some(vec![intermediate, final_clause]);
                }
            }
        }
    }
    None
}

fn normalize_negative(
    current: &Clause,
    literal_index: usize,
    relation: &FunctionalRelation,
    id_gen: &mut ClauseIdGen,
) -> Option<Vec<Clause>> {
    let direct = resolution::resolve_selected(
        current,
        &relation.closure,
        id_gen,
        Some(&[literal_index]),
        Some(&[0]),
        &Default::default(),
    );
    if let Some(mut final_clause) = direct.into_iter().next() {
        final_clause.distance = current.distance;
        return Some(vec![final_clause]);
    }

    let Atom::Pred(_, arguments) = &current.literals[literal_index].atom else {
        return None;
    };
    let output = arguments.last()?.clone();
    let function_value = Term::app(relation.function, arguments[..arguments.len() - 1].to_vec());
    let equality = Atom::eq(function_value.clone(), output);
    let mut excluded_middle = Clause::new(
        id_gen.next(),
        vec![
            Literal {
                positive: false,
                atom: equality.clone(),
            },
            Literal {
                positive: true,
                atom: equality,
            },
        ],
        ClauseSource::Inference {
            rule: "excluded_middle",
            parents: SmallVec::new(),
        },
    );
    excluded_middle.distance = current.distance;

    let bridges = superposition::superpose(
        &excluded_middle,
        &relation.closure,
        &TermOrdering::default(),
        id_gen,
    );
    let mut bridge = bridges.into_iter().find(|candidate| {
        candidate.literals.iter().any(|literal| {
            literal.is_positive()
                && matches!(&literal.atom, Atom::Pred(symbol, args)
                    if *symbol == relation.predicate && args.len() == relation.arity)
        }) && candidate
            .literals
            .iter()
            .any(|literal| literal.is_negative() && matches!(literal.atom, Atom::Eq(_, _)))
    })?;
    bridge.distance = current.distance;
    let bridge_relation_index = bridge.literals.iter().position(|literal| {
        literal.is_positive()
            && matches!(&literal.atom, Atom::Pred(symbol, args)
                if *symbol == relation.predicate && args.len() == relation.arity)
    })?;
    let final_clause = resolution::resolve_selected(
        &bridge,
        current,
        id_gen,
        Some(&[bridge_relation_index]),
        Some(&[literal_index]),
        &Default::default(),
    )
    .into_iter()
    .find(|candidate| {
        relation_literal_count(candidate, relation.predicate) + 1
            == relation_literal_count(current, relation.predicate)
    })?;
    let mut final_clause = final_clause;
    final_clause.distance = current.distance;
    Some(vec![excluded_middle, bridge, final_clause])
}

fn equality_literal_count(clause: &Clause) -> usize {
    clause
        .literals
        .iter()
        .filter(|literal| matches!(literal.atom, Atom::Eq(_, _)))
        .count()
}

fn find_functional_relations(clauses: &[Clause]) -> Vec<FunctionalRelation> {
    let closures = clauses.iter().filter_map(recognize_closure);
    let mut relations = Vec::new();
    for (predicate, function, arity, closure) in closures {
        for clause in clauses {
            let Some(negatives) = recognize_uniqueness(clause, predicate, arity) else {
                continue;
            };
            relations.push(FunctionalRelation {
                predicate,
                function,
                arity,
                closure: closure.clone(),
                uniqueness: clause.clone(),
                uniqueness_literals: negatives,
            });
            break;
        }
    }
    relations
}

fn recognize_closure(clause: &Clause) -> Option<(SymbolId, SymbolId, usize, &Clause)> {
    if clause.literals.len() != 1 || !clause.literals[0].is_positive() {
        return None;
    }
    let Atom::Pred(predicate, args) = &clause.literals[0].atom else {
        return None;
    };
    if args.len() < 2 {
        return None;
    }
    let (inputs, result) = args.split_at(args.len() - 1);
    let Term::App(function, function_args) = &result[0] else {
        return None;
    };
    if function_args.len() != inputs.len()
        || !inputs
            .iter()
            .zip(function_args)
            .all(|(input, function_arg)| input == function_arg)
        || !distinct_variables(inputs)
    {
        return None;
    }
    Some((*predicate, *function, args.len(), clause))
}

fn recognize_uniqueness(clause: &Clause, predicate: SymbolId, arity: usize) -> Option<[usize; 2]> {
    if clause.literals.len() != 3 {
        return None;
    }
    let equality_index = clause
        .literals
        .iter()
        .position(|literal| literal.is_positive() && matches!(literal.atom, Atom::Eq(_, _)))?;
    let Atom::Eq(left_output, right_output) = &clause.literals[equality_index].atom else {
        return None;
    };
    let mut negatives = [None, None];
    let mut shared_inputs: Option<&[Term]> = None;
    let mut negative_count = 0;
    for (index, literal) in clause.literals.iter().enumerate() {
        if literal.is_positive() {
            continue;
        }
        let Atom::Pred(symbol, args) = &literal.atom else {
            return None;
        };
        if *symbol != predicate || args.len() != arity {
            return None;
        }
        let (inputs, output) = args.split_at(arity - 1);
        if !distinct_variables(inputs)
            || !matches!(&output[0], Term::Var(_))
            || output[0] != *left_output && output[0] != *right_output
        {
            return None;
        }
        if let Some(expected) = shared_inputs {
            if expected != inputs {
                return None;
            }
        } else {
            shared_inputs = Some(inputs);
        }
        negatives[negative_count] = Some(index);
        negative_count += 1;
    }
    if negative_count != 2
        || !matches!(left_output, Term::Var(_))
        || !matches!(right_output, Term::Var(_))
        || left_output == right_output
    {
        return None;
    }
    Some([negatives[0]?, negatives[1]?])
}

fn distinct_variables(terms: &[Term]) -> bool {
    let mut seen = std::collections::HashSet::new();
    terms.iter().all(|term| match term {
        Term::Var(variable) => seen.insert(*variable),
        Term::App(_, _) => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrs_core::{
        SymbolTable,
        clause::{ClauseId, ClauseSource},
    };

    fn binary_args(term: &Term, symbol: SymbolId) -> (&Term, &Term) {
        let Term::App(actual, args) = term else {
            panic!("expected function application");
        };
        assert_eq!(*actual, symbol);
        assert_eq!(args.len(), 2);
        (&args[0], &args[1])
    }

    fn axiom(id: u64, literal: Literal) -> Clause {
        Clause::new(
            ClauseId(id),
            vec![literal],
            ClauseSource::Input {
                name: format!("c{id}"),
                role: "axiom".into(),
            },
        )
    }

    #[test]
    fn normalizes_positive_and_negative_functional_relation_atoms() {
        let mut symbols = SymbolTable::new();
        let quotient = symbols.intern("quotient");
        let divide = symbols.intern("divide");
        let zero = symbols.intern("zero");
        let a = symbols.intern("a");
        let p = symbols.intern("p");
        let x = Term::Var(0);
        let y = Term::Var(1);
        let u = Term::Var(2);
        let v = Term::Var(3);
        let closure = axiom(
            0,
            Literal::pos(Atom::pred(
                quotient,
                vec![
                    x.clone(),
                    y.clone(),
                    Term::app(divide, vec![x.clone(), y.clone()]),
                ],
            )),
        );
        let uniqueness = Clause::new(
            ClauseId(1),
            vec![
                Literal::neg(Atom::pred(quotient, vec![x.clone(), y.clone(), u.clone()])),
                Literal::neg(Atom::pred(quotient, vec![x, y, v.clone()])),
                Literal::pos(Atom::eq(u, v)),
            ],
            ClauseSource::Input {
                name: "unique".into(),
                role: "axiom".into(),
            },
        );
        let positive = axiom(
            2,
            Literal::pos(Atom::pred(
                quotient,
                vec![
                    Term::constant(a),
                    Term::constant(zero),
                    Term::constant(zero),
                ],
            )),
        );
        let negative = Clause::new(
            ClauseId(3),
            vec![
                Literal::neg(Atom::pred(
                    quotient,
                    vec![Term::constant(a), Term::constant(zero), Term::constant(a)],
                )),
                Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
            ],
            ClauseSource::Input {
                name: "negative".into(),
                role: "axiom".into(),
            },
        );
        let clauses = vec![closure, uniqueness, positive, negative];
        let mut ids = ClauseIdGen::new();
        assert!(ids.reserve_at_least(ClauseId(3)));
        let result = normalize_functional_relations(&clauses, &mut ids);

        assert!(result.transformed);
        assert_eq!(result.relations, 1);
        assert_eq!(result.normalized_clauses, 2);
        assert_eq!(result.clauses.len(), 4);
        assert!(
            result
                .clauses
                .iter()
                .filter(|clause| clause.id.0 >= 4)
                .all(|clause| relation_literal_count(clause, quotient) == 0)
        );
        assert!(result.clauses.iter().any(
            |clause| clause.id == ClauseId(0) && relation_literal_count(clause, quotient) == 1
        ));
        assert!(result.clauses.iter().any(
            |clause| clause.id == ClauseId(1) && relation_literal_count(clause, quotient) == 2
        ));
        assert!(
            result
                .clauses
                .iter()
                .filter(|clause| clause.id.0 >= 4)
                .any(|clause| {
                    clause.literals.iter().any(|literal| {
                        literal.is_positive() && matches!(literal.atom, Atom::Eq(_, _))
                    })
                })
        );
        assert!(result.provenance.iter().any(|clause| matches!(
            clause.source,
            ClauseSource::Inference {
                rule: "excluded_middle",
                ..
            }
        )));
    }

    #[test]
    fn normalizes_a_wide_horn_relation_clause() {
        let mut symbols = SymbolTable::new();
        let quotient = symbols.intern("quotient");
        let divide = symbols.intern("divide");
        let less_equal = symbols.intern("less_equal");
        let x = Term::Var(0);
        let y = Term::Var(1);
        let z = Term::Var(2);
        let v1 = Term::Var(3);
        let v2 = Term::Var(4);
        let v3 = Term::Var(5);
        let v4 = Term::Var(6);
        let v5 = Term::Var(7);
        let closure = axiom(
            0,
            Literal::pos(Atom::pred(
                quotient,
                vec![
                    x.clone(),
                    y.clone(),
                    Term::app(divide, vec![x.clone(), y.clone()]),
                ],
            )),
        );
        let uniqueness = Clause::new(
            ClauseId(1),
            vec![
                Literal::neg(Atom::pred(quotient, vec![x.clone(), y.clone(), v1.clone()])),
                Literal::neg(Atom::pred(quotient, vec![x.clone(), y.clone(), v2.clone()])),
                Literal::pos(Atom::eq(v1.clone(), v2.clone())),
            ],
            ClauseSource::Input {
                name: "unique".into(),
                role: "axiom".into(),
            },
        );
        let property = Clause::new(
            ClauseId(2),
            vec![
                Literal::neg(Atom::pred(quotient, vec![x.clone(), y.clone(), v1.clone()])),
                Literal::neg(Atom::pred(quotient, vec![y.clone(), z.clone(), v2.clone()])),
                Literal::neg(Atom::pred(quotient, vec![x.clone(), z.clone(), v3.clone()])),
                Literal::neg(Atom::pred(
                    quotient,
                    vec![v3.clone(), v2.clone(), v4.clone()],
                )),
                Literal::neg(Atom::pred(
                    quotient,
                    vec![v1.clone(), z.clone(), v5.clone()],
                )),
                Literal::pos(Atom::pred(less_equal, vec![v4.clone(), v5.clone()])),
            ],
            ClauseSource::Input {
                name: "property".into(),
                role: "axiom".into(),
            },
        );
        let clauses = vec![closure, uniqueness, property];
        let mut ids = ClauseIdGen::new();
        assert!(ids.reserve_at_least(ClauseId(2)));
        let result = normalize_functional_relations(&clauses, &mut ids);

        assert!(result.transformed);
        assert_eq!(result.normalized_clauses, 1);
        assert_eq!(result.clauses.len(), 3);
        let normalized = result
            .clauses
            .iter()
            .find(|clause| clause.id.0 > 2)
            .expect("normalized property clause");
        assert!(normalized.literals.iter().all(|literal| {
            !matches!(&literal.atom, Atom::Pred(symbol, _) if *symbol == quotient)
        }));
        assert_eq!(normalized.literals.len(), 1);
        let Literal {
            positive: true,
            atom: Atom::Pred(symbol, args),
        } = &normalized.literals[0]
        else {
            panic!("expected unit less_equal conclusion");
        };
        assert_eq!(*symbol, less_equal);
        let (left_ac, left_bc) = binary_args(&args[0], divide);
        let (left_ab, c) = binary_args(&args[1], divide);
        let (a, c_from_left) = binary_args(left_ac, divide);
        let (b, c_from_right) = binary_args(left_bc, divide);
        let (a_from_right, b_from_right) = binary_args(left_ab, divide);
        assert_eq!(a, a_from_right);
        assert_eq!(b, b_from_right);
        assert_eq!(c, c_from_left);
        assert_eq!(c, c_from_right);
    }

    #[test]
    fn leaves_near_miss_functionality_anchors_untouched() {
        let mut symbols = SymbolTable::new();
        let q = symbols.intern("q");
        let f = symbols.intern("f");
        let clause = axiom(
            0,
            Literal::pos(Atom::pred(
                q,
                vec![Term::Var(0), Term::app(f, vec![Term::Var(0), Term::Var(1)])],
            )),
        );
        let mut ids = ClauseIdGen::new();
        let result = normalize_functional_relations(std::slice::from_ref(&clause), &mut ids);
        assert!(!result.transformed);
        assert_eq!(result.clauses.len(), 1);
        assert_eq!(result.clauses[0].id, clause.id);
        assert_eq!(result.clauses[0].literals, clause.literals);
    }
}
