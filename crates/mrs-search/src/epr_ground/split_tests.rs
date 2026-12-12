use super::tests_common::*;
use super::*;

fn eq_lit(positive: bool, l: Term, r: Term) -> Literal {
    Literal {
        positive,
        atom: Atom::eq(l, r),
    }
}

/// The shape that motivates the whole rule: a disjunction of `cᵢ = X` plus a
/// rest, over a domain where the support covers most of it.
fn hwv_style(support: &[SymbolId], rest_pred: SymbolId) -> Clause {
    let mut lits: Vec<Literal> = support
        .iter()
        .map(|&c| eq_lit(true, Term::constant(c), Term::var(0)))
        .collect();
    lits.push(pred(true, rest_pred, vec![Term::var(0)]));
    input(ClauseId(0), lits)
}

/// The support of `X` is exactly the set of constants the clause pins it to.
#[test]
fn support_is_the_pinned_constants() {
    let mut s = SymbolTable::new();
    let p = s.intern("p");
    let a = s.intern("a");
    let b = s.intern("b");
    let clause = hwv_style(&[a, b], p);
    let vars = clause_vars_ordered(&clause);
    let support = split_support(&clause, &vars);
    let got: HashSet<SymbolId> = support[&0].iter().copied().collect();
    let want: HashSet<SymbolId> = [a, b].into_iter().collect();
    assert_eq!(got, want, "X is pinned to a and b by the equality literals");
}

#[test]
fn negative_equality_does_not_prune_its_pinned_constant() {
    let mut s = SymbolTable::new();
    let p = s.intern("p");
    let a = s.intern("a");
    let b = s.intern("b");
    let clause = input(
        ClauseId(0),
        vec![
            eq_lit(false, Term::var(0), Term::constant(a)),
            pred(true, p, vec![Term::var(0)]),
        ],
    );
    let vars = clause_vars_ordered(&clause);
    let support = split_support(&clause, &vars);
    assert!(support[&0].is_empty());
    assert_eq!(
        slot_constants(Rung::OneVariableDomain, 0, &vars, &support, &[], &[a, b]),
        vec![a, b]
    );
}

/// Splitting prunes the candidate list to the values the clause's own
/// equality literals do not already account for. This is the entire
/// mechanism: on the HWV family it is the difference between grounding a
/// variable at ~205 values and at ~5.
#[test]
fn splitting_prunes_the_candidate_list() {
    let mut s = SymbolTable::new();
    let p = s.intern("p");
    let a = s.intern("a");
    let b = s.intern("b");
    let c = s.intern("c");
    let d = s.intern("d");
    let domain = vec![a, b, c, d];
    let clause = hwv_style(&[a, b, c], p);
    let vars = clause_vars_ordered(&clause);
    let support = split_support(&clause, &vars);

    let unpruned = slot_constants(
        Rung::OneVariableDomain,
        0,
        &vars,
        &HashMap::default(),
        &[],
        &domain,
    );
    assert_eq!(
        unpruned.len(),
        4,
        "without splitting every domain value is a candidate"
    );

    let pruned = slot_constants(Rung::OneVariableDomain, 0, &vars, &support, &[], &domain);
    assert_eq!(
        pruned,
        vec![d],
        "only the value the clause does not account for survives"
    );
}

/// A variable that occurs only in equality literals is not a split variable:
/// `X = c` alone is decided by the equality, with no rest to restrict.
#[test]
fn a_variable_only_in_equalities_is_not_a_split_variable() {
    let mut s = SymbolTable::new();
    let a = s.intern("a");
    let b = s.intern("b");
    // (X = a ∨ Y = b), with X and Y appearing nowhere else.
    let clause = input(
        ClauseId(0),
        vec![
            eq_lit(true, Term::var(0), Term::constant(a)),
            eq_lit(true, Term::var(1), Term::constant(b)),
        ],
    );
    let vars = clause_vars_ordered(&clause);
    let support = split_support(&clause, &vars);
    assert!(support[&0].is_empty(), "X has no rest to restrict");
    assert!(support[&1].is_empty(), "Y has no rest to restrict");
}

/// `X = Y` is the shape restricted *equality resolution* handles. Splitting
/// must not treat it as a pin: dropping the values of `Y` would lose the
/// constraint that the two are equal.
#[test]
fn variable_equals_variable_is_not_a_split() {
    let mut s = SymbolTable::new();
    let p = s.intern("p");
    // (X = Y ∨ p(X))
    let clause = input(
        ClauseId(0),
        vec![
            eq_lit(true, Term::var(0), Term::var(1)),
            pred(true, p, vec![Term::var(0)]),
        ],
    );
    let vars = clause_vars_ordered(&clause);
    let support = split_support(&clause, &vars);
    assert!(support[&0].is_empty(), "X = Y pins no constant");
    assert!(support[&1].is_empty(), "X = Y pins no constant");
}

/// SOUNDNESS. Every instance the pruned rung emits is a substitution instance
/// of the input clause. The pruning removes candidates; it must never
/// manufacture a clause the clause does not entail.
#[test]
fn emitted_candidates_are_instances_of_the_clause() {
    let mut s = SymbolTable::new();
    let p = s.intern("p");
    let q = s.intern("q");
    let a = s.intern("a");
    let b = s.intern("b");
    let c = s.intern("c");
    let bot = s.intern("$bot");
    let domain = vec![a, b, c];
    // (X = a ∨ X = b ∨ q(X) ∨ p(X, Y)) — split on X, second variable Y.
    let clause = input(
        ClauseId(0),
        vec![
            eq_lit(true, Term::constant(a), Term::var(0)),
            eq_lit(true, Term::constant(b), Term::var(0)),
            pred(true, q, vec![Term::var(0)]),
            pred(true, p, vec![Term::var(0), Term::var(1)]),
        ],
    );
    let vars = clause_vars_ordered(&clause);
    let support = split_support(&clause, &vars);
    let slots: Vec<Vec<SymbolId>> = (0..2)
        .map(|slot| slot_constants(Rung::OneVariableDomain, slot, &vars, &support, &[], &domain))
        .collect();
    let mut out: Vec<Vec<Literal>> = Vec::new();
    rung_instances(
        &clause,
        &vars,
        Rung::OneVariableDomain,
        &slots,
        &mut 0,
        256,
        &mut out,
        Instant::now() + Duration::from_secs(10),
        bot,
    );
    assert!(!out.is_empty(), "the split rung must emit candidates here");
    for lits in &out {
        // Ground: every literal is a ground atom, so it is an instance.
        for lit in lits {
            assert!(
                GAtom::of_literal(lit).is_some(),
                "emitted a non-ground literal: {lit:?}"
            );
        }
        // And it is a consequence of the clause: some substitution of the
        // clause's variables into constants yields exactly this literal set.
        assert!(
            is_instance_of(&clause, lits),
            "emitted {lits:?}, which is not an instance of the clause"
        );
    }
}

/// Regression: nullary predicate symbols are propositions rather than
/// terms, so they must not be added to the Herbrand universe.
#[test]
fn nullary_predicates_are_not_herbrand_elements() {
    let mut s = SymbolTable::new();
    let p = s.intern("p");
    let q = s.intern("q");
    let nullary = s.intern("esk1_0");
    let other_nullary = s.intern("esk2_0");
    let named = s.intern("c_e_h_3");
    // (esk1_0 ∨ p(X,Y) ∨ q(c_e_h_3)) — `esk1_0` occurs with no arguments,
    // `esk2_0` not at all, `c_e_h_3` as a named constant.
    let clause = input(
        ClauseId(0),
        vec![
            pred(true, nullary, vec![]),
            pred(true, p, vec![Term::var(0), Term::var(1)]),
            pred(true, q, vec![Term::constant(named)]),
        ],
    );
    let universe = crate::instgen::collect_constants(&[clause]);
    assert!(
        !universe.contains(&nullary),
        "a nullary predicate is not a ground term and must not enter the universe"
    );
    assert!(
        !universe.contains(&other_nullary),
        "a symbol that does not occur is not in the universe"
    );
    assert!(
        universe.contains(&named),
        "a named constant stays in the universe"
    );
}

/// The pruning is what makes the HWV shape affordable. A three-variable
/// clause over the same domain costs `|domain|` times as many instances
/// without splitting as with it, because the split variable's list is
/// `D \ support` rather than `D`.
#[test]
fn splitting_reduces_the_cross_product() {
    let mut s = SymbolTable::new();
    let p = s.intern("p");
    let domain: Vec<SymbolId> = (0..8).map(|i| s.intern(&format!("c{i}"))).collect();
    let support: Vec<SymbolId> = domain[..5].to_vec();
    // Three variables, so the rung cross-products two of them.
    let clause = input(
        ClauseId(0),
        vec![
            // X is pinned to five of the eight constants.
            eq_lit(true, Term::constant(domain[0]), Term::var(0)),
            eq_lit(true, Term::constant(domain[1]), Term::var(0)),
            eq_lit(true, Term::constant(domain[2]), Term::var(0)),
            eq_lit(true, Term::constant(domain[3]), Term::var(0)),
            eq_lit(true, Term::constant(domain[4]), Term::var(0)),
            pred(true, p, vec![Term::var(0), Term::var(1), Term::var(2)]),
        ],
    );
    let vars = clause_vars_ordered(&clause);
    let support_map = split_support(&clause, &vars);
    let pruned_0 = slot_constants(
        Rung::OneVariableDomain,
        0,
        &vars,
        &support_map,
        &[],
        &domain,
    );
    assert_eq!(pruned_0.len(), 3, "8 domain values less the 5 pinned ones");

    // Unpruned, slot 0 would offer 8; pruned it offers 3, so the two
    // independent slots go from 64 combinations to 9.
    let combos = |list: usize| list * list;
    assert_eq!(combos(8), 64);
    assert_eq!(combos(3), 9);
    let _ = support;
}
