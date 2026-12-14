use super::*;
use mrs_tptp::parse_tptp;

/// Leaf `c237` of `SWV453+1` against `axiom_53` of casc-j13
/// `Axioms/SWV011+0.ax`: equivalent under the AC laws of `&` with the
/// biconditional mirrored, reported `VerifiedBad` in
/// `campaign-cascj13-feq-W8C8J1-20261002` (16 rows, all `%include`
/// problems). Each of the 16 was independently re-checked against its
/// cited axiom by a separate canonicaliser before the comparison was
/// widened.
///
/// Both formulas must be lowered into ONE `SymbolTable`: the comparison
/// resolves `SymbolId`s directly, so per-formula tables make identical
/// names compare unequal.
const PAIR: &str = concat!(
    "fof(leaf, axiom, ![X0]: (![X1]: ((ordered(cons(X0, X1)) <=> (ordered(X1) & ![X2]: ",
    "(((  (elem(X2, X1) & pidElem(X0)) & pidElem(X2)) & host(pidMsg(X2)) = host(pidMsg(X0))) ",
    "=> leq(pidMsg(X0), pidMsg(X2)))))))).\n",
    "fof(axiom_53, axiom, ! [X,Q] : ( ( ordered(Q) & ! [Y] : ",
    "( leq(pidMsg(X),pidMsg(Y)) <= ( pidElem(Y) & host(pidMsg(X)) = host(pidMsg(Y)) ",
    "& pidElem(X) & elem(Y,Q) ) ) ) <=> ordered(cons(X,Q)) ) ).\n",
);

fn load_pair() -> (Formula, Formula) {
    let problem = mrs_tptp::parse_tptp(PAIR).expect("parse");
    let mut symbols = SymbolTable::new();
    let limits = VerificationLimits::default();
    let mut loaded = Vec::new();
    for annotated in problem.formulas.iter() {
        loaded.push(lower_annotated(&mut symbols, annotated, limits).expect("lower"));
    }
    assert_eq!(loaded.len(), 2);
    let second = loaded.pop().expect("second");
    let first = loaded.pop().expect("first");
    (first, second)
}

/// Lower a pair of formulas written either as bare formula text
/// (`![X]: (p(X) & q(X)).`) or as complete annotated statements
/// (`fof(a, axiom, ...).`).
fn lowered_pair(a: &str, b: &str) -> (Formula, Formula) {
    // A bare formula is terminated by `.`, but an annotated formula is
    // closed by `)` *before* that `.`. Wrapping the text verbatim would
    // emit `fof(a, axiom, F.)` and fail to parse.
    let statement = |text: &str, name: &str| {
        let trimmed = text.trim();
        if trimmed.starts_with("fof(") || trimmed.starts_with("cnf(") {
            trimmed.to_string()
        } else {
            format!("fof({name}, axiom, {}).", trimmed.trim_end_matches('.'))
        }
    };
    let text = format!("{}\n{}\n", statement(a, "ac_a"), statement(b, "ac_b"));
    let problem = mrs_tptp::parse_tptp(&text)
        .unwrap_or_else(|error| panic!("pair does not parse: {error}\ninput was {text:?}"));
    let mut symbols = SymbolTable::new();
    let limits = VerificationLimits::default();
    let mut loaded: Vec<Formula> = problem
        .formulas
        .iter()
        .map(|f| lower_annotated(&mut symbols, f, limits).expect("lower"))
        .collect();
    assert_eq!(loaded.len(), 2, "pair must lower to exactly two formulas");
    let second = loaded.pop().expect("second");
    let first = loaded.pop().expect("first");
    (first, second)
}

fn pair(a: &str, b: &str) -> bool {
    let (first, second) = lowered_pair(a, b);
    alpha_equiv(&first, &second)
}

fn ac_pair(a: &str, b: &str) -> MatchOutcome {
    let (first, second) = lowered_pair(a, b);
    ac_alpha_equiv(&first, &second, VerificationLimits::default())
}

fn cnf_pair(a: &str, b: &str) -> MatchOutcome {
    let statement = |text: &str, name: &str| {
        let trimmed = text.trim();
        if trimmed.starts_with("cnf(") {
            trimmed.to_string()
        } else {
            format!("cnf({name},axiom,{trimmed})")
        }
    };
    let text = format!("{}.\n{}.\n", statement(a, "cnf_a"), statement(b, "cnf_b"));
    let problem = parse_tptp(&text)
        .unwrap_or_else(|error| panic!("CNF pair does not parse: {error}\ninput was {text:?}"));
    let mut symbols = SymbolTable::new();
    let limits = VerificationLimits::default();
    let mut formulas = problem
        .formulas
        .iter()
        .map(|formula| lower_annotated(&mut symbols, formula, limits).expect("lower"));
    let first = formulas.next().expect("first CNF formula");
    let second = formulas.next().expect("second CNF formula");
    assert!(formulas.next().is_none());
    leaf_formula_equiv(
        &problem.formulas[0],
        &problem.formulas[1],
        &first,
        &second,
        limits,
    )
}

/// `alpha_equiv` decides some shapes and refuses others. Its refusals of
/// conjunction reordering and reassociation are recorded here so that
/// widening the *leaf* comparison cannot be mistaken for a change to the
/// global alpha-equivalence contract, which is unchanged.
#[test]
fn alpha_equiv_shape_characterization() {
    let cases: &[(&str, &str, &str, bool)] = &[
        (
            "and reordered, atomic",
            "fof(a,axiom,p & q).",
            "fof(b,axiom,q & p).",
            true,
        ),
        (
            "and reordered under binder",
            "fof(a,axiom,![X]:(p(X) & q)).",
            "fof(b,axiom,![Y]:(q & p(Y))).",
            true,
        ),
        (
            "iff mirrored, atomic",
            "fof(a,axiom,p <=> q).",
            "fof(b,axiom,q <=> p).",
            true,
        ),
        (
            "iff mirrored over atoms",
            "fof(a,axiom,(p & r) <=> s).",
            "fof(b,axiom,s <=> (r & p)).",
            true,
        ),
        (
            "multi-var vs nested forall",
            "fof(a,axiom,![X,Y]:(p(X,Y))).",
            "fof(b,axiom,![X]:![Y]:(p(X,Y))).",
            true,
        ),
        (
            "mirrored iff, 1 var each side",
            "fof(a,axiom,![X]:(p(X) <=> q)).",
            "fof(b,axiom,![Y]:(q <=> p(Y))).",
            true,
        ),
        (
            "reverse-imp <= vs =>",
            "fof(a,axiom,![X]:(leq(X) <= p(X))).",
            "fof(b,axiom,![X]:(p(X) => leq(X))).",
            true,
        ),
        (
            "<= keeps direction?",
            "fof(a,axiom,leq(x) <= p(x)).",
            "fof(b,axiom,p(x) => leq(x)).",
            true,
        ),
        (
            "and REASSOCIATED (3 atoms)",
            "fof(a,axiom,![X]:((p(X) & q(X)) & r(X))).",
            "fof(b,axiom,![X]:(p(X) & (q(X) & r(X)))).",
            false,
        ),
        (
            "and REORDERED only (3 atoms)",
            "fof(a,axiom,![X]:(p(X) & q(X) & r(X))).",
            "fof(b,axiom,![X]:(r(X) & q(X) & p(X))).",
            false,
        ),
        (
            "and same grouping (3 atoms)",
            "fof(a,axiom,![X]:((p(X) & q(X)) & r(X))).",
            "fof(b,axiom,![X]:((p(X) & q(X)) & r(X))).",
            true,
        ),
        (
            "or REASSOCIATED (3 atoms)",
            "fof(a,axiom,![X]:((p(X) | q(X)) | r(X))).",
            "fof(b,axiom,![X]:(p(X) | (q(X) | r(X)))).",
            false,
        ),
        (
            "or REORDERED only (3 atoms)",
            "fof(a,axiom,![X]:(p(X) | q(X) | r(X))).",
            "fof(b,axiom,![X]:(r(X) | q(X) | p(X))).",
            false,
        ),
    ];
    for (name, a, b, expected) in cases {
        assert_eq!(
            pair(a, b),
            *expected,
            "unexpected alpha-equivalence behavior for {name}"
        );
    }
}

#[test]
fn included_leaf_and_axiom_are_not_structurally_alpha_equivalent() {
    // The archived `VerifiedBad`, kept as a characterisation:
    // `alpha_equiv` still refuses this pair, and always will.
    let (leaf, axiom) = load_pair();
    assert!(!alpha_equiv(&leaf, &axiom));
}

#[test]
fn the_archived_leaf_now_matches_its_axiom_modulo_ac() {
    // The same pair under the comparison the leaf checker uses. This is
    // the 16-row `VerifiedBad` class from UI-4.
    let (leaf, axiom) = load_pair();
    assert_eq!(
        ac_alpha_equiv(&leaf, &axiom, VerificationLimits::default()),
        MatchOutcome::Match
    );
}

#[test]
fn cnf_leaf_matching_handles_reversed_equations_and_implicit_variable_order() {
    // The proof leaf has a different first-occurrence order because its
    // equality sides are reversed. These are the two shapes responsible
    // for the six CASC-J13 UEQ false rejections.
    assert_eq!(
        cnf_pair(
            "greatest_lower_bound(multiply(Y,X),multiply(Z,X)) = multiply(greatest_lower_bound(Y,Z),X)",
            "multiply(greatest_lower_bound(X0,X1),X2) = greatest_lower_bound(multiply(X0,X2),multiply(X1,X2))",
        ),
        MatchOutcome::Match,
        "monotony_glb2 must match modulo equation symmetry and variable renaming"
    );
    assert_eq!(
        cnf_pair(
            "composition(meet(A,composition(C,converse(B))),meet(B,composition(converse(A),C))) = join(meet(composition(A,B),C),composition(meet(A,composition(C,converse(B))),meet(B,composition(converse(A),C))))",
            "join(meet(composition(X0,X1),X2),composition(meet(X0,composition(X2,converse(X1))),meet(X1,composition(converse(X0),X2)))) = composition(meet(X0,composition(X2,converse(X1))),meet(X1,composition(converse(X0),X2)))",
        ),
        MatchOutcome::Match,
        "dedekind_law_14 must match modulo equation symmetry and variable renaming"
    );
}

#[test]
fn cnf_leaf_matching_keeps_one_variable_bijection_for_the_whole_clause() {
    assert_eq!(
        cnf_pair("p(X) | q(X)", "q(B) | p(A)"),
        MatchOutcome::Differ,
        "one source variable cannot map to two distinct target variables"
    );
    assert_eq!(
        cnf_pair("f(X) = g(Y)", "f(A) = h(B)"),
        MatchOutcome::Differ,
        "equality symmetry must not make different function symbols equivalent"
    );
}

#[test]
fn cnf_leaf_matching_budget_exhaustion_is_inconclusive() {
    let text = "cnf(a,axiom,p(X) | q(Y) | r(Z)).\n\
                    cnf(b,axiom,r(C) | q(B) | p(A)).\n";
    let problem = parse_tptp(text).expect("CNF formulas parse");
    let mut symbols = SymbolTable::new();
    let limits = VerificationLimits {
        max_comparison_steps: 1,
        ..VerificationLimits::default()
    };
    let mut formulas = problem
        .formulas
        .iter()
        .map(|formula| lower_annotated(&mut symbols, formula, limits).expect("lower"));
    let first = formulas.next().expect("first CNF formula");
    let second = formulas.next().expect("second CNF formula");
    assert_eq!(
        cnf_alpha_equiv(&first, &second, limits),
        MatchOutcome::Undecided
    );
}

#[test]
fn ac_comparison_accepts_reordering_and_reassociation() {
    for (name, a, b) in [
        (
            "and reordered",
            "![X]:((p(X) & q(X)) & r(X)).",
            "![X]:(r(X) & (q(X) & p(X))).",
        ),
        (
            "and reassociated",
            "![X]:((p(X) & q(X)) & r(X)).",
            "![X]:(p(X) & (q(X) & r(X))).",
        ),
        (
            "or reordered",
            "![X]:((p(X) | q(X)) | r(X)).",
            "![X]:(r(X) | (p(X) | q(X))).",
        ),
        (
            "or reassociated",
            "![X]:((p(X) | q(X)) | r(X)).",
            "![X]:(p(X) | (q(X) | r(X))).",
        ),
        (
            "conjuncts under binders",
            "![X]:(p(X) & q).",
            "![X]:(q & p(X)).",
        ),
    ] {
        assert_eq!(ac_pair(a, b), MatchOutcome::Match, "expected match: {name}");
    }
}

#[test]
fn large_clause_alpha_equivalence_is_complete_under_literal_permutation() {
    let mut symbols = SymbolTable::new();
    let left = (0..12)
        .map(|index| Literal {
            positive: index % 2 == 0,
            atom: Atom::Pred(symbols.intern(&format!("p{index}")), vec![Term::var(index)]),
        })
        .collect::<Vec<_>>();
    let right = (0..12)
        .rev()
        .map(|index| Literal {
            positive: index % 2 == 0,
            atom: Atom::Pred(
                symbols.intern(&format!("p{index}")),
                vec![Term::var(index + 100)],
            ),
        })
        .collect::<Vec<_>>();

    assert!(clause_alpha_equiv(&left, &right));

    let mut different = right;
    different[0].positive.toggle();
    assert!(!clause_alpha_equiv(&left, &different));
}

#[test]
fn ac_comparison_finds_permutations_greedy_pairing_misses() {
    // `alpha_equiv`'s `And`/`Or` case pairs operands greedily, so a
    // conjunct list whose only perfect matching needs the later operand
    // first is refused. The leaf comparison searches instead.
    assert_eq!(
        ac_pair(
            "![X]:(((p(X) & q(X)) & r(X)) & s(X)).",
            "![X]:(s(X) & (r(X) & (q(X) & p(X))))"
        ),
        MatchOutcome::Match
    );
}

#[test]
fn ac_comparison_rejects_genuinely_different_formulas() {
    // The widening must stop at the AC laws. Everything below is decided
    // `Differ`, and none of it is an instance of associativity,
    // commutativity, mirroring or alpha-renaming.
    for (name, a, b) in [
        (
            "different atom",
            "![X]:((p(X) & q(X)) & r(X)).",
            "![X]:((p(X) & q(X)) & s(X)).",
        ),
        (
            "missing conjunct",
            "![X]:(p(X) & q(X)).",
            "![X]:(p(X) & (q(X) & r(X))).",
        ),
        (
            "and against or",
            "![X]:(p(X) & q(X)).",
            "![X]:(p(X) | q(X)).",
        ),
        (
            "atom against conjunction",
            "![X]:p(X).",
            "![X]:(p(X) & q(X)).",
        ),
        (
            "free variable identity",
            "fof(a,axiom,p(x) & q).",
            "fof(b,axiom,p(y) & q).",
        ),
        (
            "implication direction",
            "![X]:(p(X) => q(X)).",
            "![X]:(q(X) => p(X)).",
        ),
        (
            "bound variable reused across conjuncts",
            "![X]:(p(X) & q(X)).",
            "![X]:(p(X) & q(Y)).",
        ),
        ("quantifier kind", "![X]:(p(X) & q).", "?[X]:(p(X) & q)."),
        (
            "conjunct reordered inside a disjunction",
            "![X]:((p(X) | q(X)) & r(X)).",
            "![X]:((q(X) | p(X)) | r(X)).",
        ),
    ] {
        assert_eq!(
            ac_pair(a, b),
            MatchOutcome::Differ,
            "expected difference: {name}"
        );
    }
}

#[test]
fn a_comparison_over_budget_is_undecided_not_a_difference() {
    // A comparison that runs out of budget has decided nothing. Reporting
    // it as `Differ` would turn "the checker gave up" into "the proof is
    // wrong", which is exactly the confusion UI-4's `VerifiedBad` rows
    // were.
    let (first, second) = lowered_pair(
        "![X]:((p(X) & q(X)) & r(X)).",
        "![X]:(r(X) & (q(X) & p(X))).",
    );
    for steps in [0, 1, 2] {
        let limits = VerificationLimits {
            max_comparison_steps: steps,
            ..VerificationLimits::default()
        };
        assert_eq!(
            ac_alpha_equiv(&first, &second, limits),
            MatchOutcome::Undecided,
            "a budget of {steps} steps cannot decide this pair"
        );
    }
}

#[test]
fn ac_backtracking_shares_one_comparison_budget() {
    // Failed candidate pairings are speculative, but still consume real
    // work. Cloning a fresh budget for each candidate would let this
    // six-way mismatch enumerate every pairing despite the small limit.
    let (first, second) = lowered_pair(
        "p(a) & p(b) & p(c) & p(d) & p(e) & p(f) & p(g) & p(h) & p(i) & p(j).",
        "p(k) & p(l) & p(m) & p(n) & p(o) & p(p) & p(q) & p(r) & p(s) & p(t).",
    );
    let limits = VerificationLimits {
        max_comparison_steps: 20,
        ..VerificationLimits::default()
    };
    assert_eq!(
        ac_alpha_equiv(&first, &second, limits),
        MatchOutcome::Undecided
    );
}

#[test]
fn a_budget_exhausted_leaf_is_inconclusive_not_rejected() {
    // End to end: with no comparison budget the same proof must be
    // reported as unchecked, never as a leaf that does not match.
    let problem = "fof(axiom, axiom, p(a) & q(a) & r(a)).";
    let proof = "% Proof : problem.p\n\
                     fof(axiom, axiom, r(a) & q(a) & p(a), file('problem.p', axiom)).\n\
                     cnf(bot, plain, $false, inference(subsumption_resolution, [status(thm)], [axiom])).";
    let limits = VerificationLimits {
        max_comparison_steps: 1,
        ..VerificationLimits::default()
    };
    let parsed_problem = parse_tptp(problem).expect("problem parses");
    let parsed_proof = parse_tptp(proof).expect("proof parses");
    let verdict =
        verify_strict_with_source(&parsed_problem, &parsed_proof, Some("problem.p"), limits);
    assert!(
        !matches!(&verdict, KernelVerdict::Rejected(reason) if reason.contains("does not match")),
        "a budget-limited comparison must not report a mismatch: {verdict}"
    );
}

#[test]
fn a_leaf_is_still_rejected_when_it_differs_from_its_axiom() {
    // The widening must not have disarmed the check itself.
    let problem = "fof(axiom, axiom, p(a) & q(a) & r(a)).";
    let proof = "% Proof : problem.p\n\
                     fof(axiom, axiom, r(a) & q(a) & s(a), file('problem.p', axiom)).\n\
                     cnf(bot, plain, $false, inference(subsumption_resolution, [status(thm)], [axiom])).";
    let parsed_problem = parse_tptp(problem).expect("problem parses");
    let parsed_proof = parse_tptp(proof).expect("proof parses");
    let verdict = verify_strict_with_source(
        &parsed_problem,
        &parsed_proof,
        Some("problem.p"),
        VerificationLimits::default(),
    );
    assert!(
        matches!(&verdict, KernelVerdict::Rejected(reason) if reason.contains("does not match")),
        "a leaf that is not an AC-permutation of its axiom must be rejected: {verdict}"
    );
}

#[test]
fn symbolic_distinct_matches_its_pairwise_expansion() {
    // The prover lowers `$distinct(t1, …, tn)` to the conjunction of
    // pairwise disequalities and emits that as the leaf citing the
    // problem formula. The kernel must lower the cited formula the
    // same way; otherwise every such leaf is rejected as a mismatch.
    // The 8 FEQ `VerifiedBad` rows of `campaign-casc-j13-20261211`
    // (`MGT077+1` … `MGT090+1`) were exactly this divergence.
    for (name, a, b) in [
        (
            "three arguments, prover order",
            "$distinct(a, b, c).",
            "(~(a = b) & ~(a = c) & ~(b = c)).",
        ),
        (
            "three arguments, conjuncts reordered",
            "$distinct(a, b, c).",
            "(~(b = c) & ~(a = b) & ~(a = c)).",
        ),
        ("two arguments", "$distinct(a, b).", "~(a = b)."),
        (
            "two arguments, equality flipped",
            "$distinct(a, b).",
            "~(b = a).",
        ),
        ("one argument is vacuously true", "$distinct(a).", "$true."),
        (
            "under negation",
            "~$distinct(a, b, c).",
            "~(~(a = b) & ~(a = c) & ~(b = c)).",
        ),
        (
            "under a binder",
            "![X]: $distinct(X, a, b).",
            "![Y]: (~(Y = a) & ~(Y = b) & ~(a = b)).",
        ),
    ] {
        assert_eq!(ac_pair(a, b), MatchOutcome::Match, "expected match: {name}");
    }
    for (name, a, b) in [
        (
            "a dropped pair is not the expansion",
            "$distinct(a, b, c).",
            "(~(a = b) & ~(a = c)).",
        ),
        (
            "an extra pair is not the expansion",
            "$distinct(a, b).",
            "(~(a = b) & ~(a = c)).",
        ),
        (
            "a different argument is not the expansion",
            "$distinct(a, b).",
            "~(a = c).",
        ),
        (
            "one argument is not a disequality",
            "$distinct(a).",
            "~(a = a).",
        ),
    ] {
        assert_eq!(
            ac_pair(a, b),
            MatchOutcome::Differ,
            "expected difference: {name}"
        );
    }
}

#[test]
fn symbolic_distinct_expansion_charges_the_formula_node_budget() {
    // The expansion is quadratic in the argument count, so it must not
    // be able to mint formula nodes past `max_formula_nodes`.
    let problem =
        parse_tptp("fof(d, axiom, $distinct(a, b, c, d, e, f, g, h)).").expect("problem parses");
    let mut symbols = SymbolTable::new();
    let limits = VerificationLimits {
        max_formula_nodes: 10,
        ..VerificationLimits::default()
    };
    let lowered = lower_annotated(&mut symbols, &problem.formulas[0], limits);
    assert!(
        matches!(lowered, Err(KernelVerdict::Inconclusive(_))),
        "an expansion past the node budget must be inconclusive: {lowered:?}"
    );
}
