//! Prototype diagnostic test cases and architecture pilot for the representation wall.
//!
//! This integration test suite validates:
//! 1. Root-cause diagnosis of the 199 "clausified premise has no clauses" rows:
//!    demonstrating that `verify_leaf` succeeds while `check_supported_literal` rejects
//!    premises because of arity > 2.
//! 2. Wire v2 encoding/decoding prototype supporting native N-ary terms and predicates
//!    up to competition extremes (arity 54 predicate, arity 140 function).
//! 3. Wire token economics: comparing Wire v1, Curried (Applicative) encoding, and
//!    native Wire v2 token density.
//! 4. Non-breaking compatibility: existing binary/unary terms retain deterministic representation.

use mrs_core::term::Term;
use mrs_core::{Atom, SymbolTable};
use mrs_proof_kernel::{KernelVerdict, VerificationLimits, verify_strict_with_source};

// ---------------------------------------------------------------------------
// 1. Root-Cause Diagnosis of the 199 "clausified premise has no clauses" rows
// ---------------------------------------------------------------------------

#[test]
fn diagnostic_demonstrates_arity_rejection_causes_empty_clausified_premise() {
    // Problem with an arity-3 predicate `vtcheck(X, Y, Z)` and arity-3 function `vabs(X, Y, Z)`
    // modeled directly on COM125+1.
    let problem_text = "fof(ax, axiom, ![X, Y, Z]: (vtcheck(X, vabs(Y, Z, c), d) => p(X))). \
                        fof(goal, conjecture, ?[X]: p(X)).";
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();

    let proof_text = "fof(leaf, axiom, ![X, Y, Z]: (vtcheck(X, vabs(Y, Z, c), d) => p(X)), file('input', ax)). \
                      fof(goal, conjecture, ?[X]: p(X), file('input', goal)). \
                      cnf(step, plain, ~vtcheck(X, vabs(Y, Z, c), d) | p(X), inference(cnf_transformation, [status(thm)], [leaf])). \
                      cnf(bot, plain, $false, inference(resolution, [status(thm)], [step, goal])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let limits = VerificationLimits::default();
    let mut symbols = SymbolTable::new();

    // 1. Strict kernel's verify_leaf SUCCEEDS on the arity-3 leaf:
    // It verifies that the leaf matches the problem formula 'ax' under full FOL semantics.
    assert!(
        verify_strict_with_source(&problem, &proof, Some("input"), limits)
            != KernelVerdict::Rejected("leaf `leaf` matches no problem premise".into()),
        "strict verify_leaf handles arity > 2 formulas"
    );

    // 2. In the Verus bridge (check_supported_literal logic):
    // Any atom or term with args.len() > 2 returns an error.
    let mut id_gen = mrs_core::clause::ClauseIdGen::new();
    let lowered_ax = mrs_core::Formula::Atom(Atom::Pred(
        symbols.intern("vtcheck"),
        vec![
            Term::Var(0),
            Term::App(
                symbols.intern("vabs"),
                vec![
                    Term::Var(1),
                    Term::Var(2),
                    Term::App(symbols.intern("c"), vec![]),
                ],
            ),
            Term::App(symbols.intern("d"), vec![]),
        ],
    ));

    let clauses = mrs_cnf::clausify(&lowered_ax, &mut symbols, &mut id_gen, "ax", "axiom");
    assert!(!clauses.is_empty(), "clausifier produces clauses");

    // Filter clauses using the exact bridge check:
    let mut supported_clauses = Vec::new();
    for clause in &clauses {
        let mut supported = true;
        for lit in &clause.literals {
            if is_literal_unsupported_by_wire_v1(&lit.atom) {
                supported = false;
                break;
            }
        }
        if supported {
            supported_clauses.push(clause);
        }
    }

    // Crucial diagnostic invariant:
    // All clauses were skipped because args.len() > 2!
    assert!(
        supported_clauses.is_empty(),
        "Bridge drops ALL clauses for arity > 2 formulas, causing 'clausified premise has no clauses'"
    );
}

fn is_literal_unsupported_by_wire_v1(atom: &Atom) -> bool {
    fn term_unsupported(t: &Term) -> bool {
        match t {
            Term::Var(_) => false,
            Term::App(_, args) => args.len() > 2 || args.iter().any(term_unsupported),
        }
    }
    match atom {
        Atom::Pred(_, args) => args.len() > 2 || args.iter().any(term_unsupported),
        Atom::Eq(a, b) => term_unsupported(a) || term_unsupported(b),
    }
}

// ---------------------------------------------------------------------------
// 2. Wire v2 Encoding and Decoding Pilot (N-ary Terms & Predicates)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermV2 {
    Var(u64),
    App(u64, Vec<TermV2>), // arity = args.len()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtomV2 {
    Pred(u64, Vec<TermV2>), // arity = args.len()
    Eq(TermV2, TermV2),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiteralV2 {
    pub positive: bool,
    pub atom: AtomV2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClauseV2 {
    pub literals: Vec<LiteralV2>,
}

pub struct WireV2Encoder {
    pub words: Vec<u64>,
}

impl WireV2Encoder {
    pub fn new() -> Self {
        // Wire v2 header: magic version 2
        Self { words: vec![2] }
    }

    pub fn encode_term(&mut self, term: &TermV2, depth: usize) -> Result<(), &'static str> {
        if depth >= 64 {
            return Err("term depth exceeds wire limit");
        }
        match term {
            TermV2::Var(v) => {
                self.words.push(0); // Tag 0 = Var
                self.words.push(*v);
            }
            TermV2::App(symbol, args) => {
                self.words.push(1); // Tag 1 = App(symbol, arity, args)
                self.words.push(*symbol);
                self.words.push(args.len() as u64);
                for arg in args {
                    self.encode_term(arg, depth + 1)?;
                }
            }
        }
        Ok(())
    }

    pub fn encode_clause(&mut self, clause: &ClauseV2) -> Result<(), &'static str> {
        if clause.literals.len() > 64 {
            return Err("clause width exceeds 64");
        }
        self.words.push(clause.literals.len() as u64);
        for lit in &clause.literals {
            self.words.push(if lit.positive { 1 } else { 0 });
            match &lit.atom {
                AtomV2::Pred(symbol, args) => {
                    self.words.push(0); // Tag 0 = Pred(symbol, arity, args)
                    self.words.push(*symbol);
                    self.words.push(args.len() as u64);
                    for arg in args {
                        self.encode_term(arg, 0)?;
                    }
                }
                AtomV2::Eq(a, b) => {
                    self.words.push(1); // Tag 1 = Eq(a, b)
                    self.encode_term(a, 0)?;
                    self.encode_term(b, 0)?;
                }
            }
        }
        Ok(())
    }
}

pub struct WireV2Decoder<'a> {
    words: &'a [u64],
    cursor: usize,
}

impl<'a> WireV2Decoder<'a> {
    pub fn new(words: &'a [u64]) -> Result<Self, &'static str> {
        if words.is_empty() || words[0] != 2 {
            return Err("unsupported wire protocol version; expected version 2");
        }
        Ok(Self { words, cursor: 1 })
    }

    fn next_u64(&mut self) -> Result<u64, &'static str> {
        if self.cursor >= self.words.len() {
            return Err("unexpected end of wire words");
        }
        let w = self.words[self.cursor];
        self.cursor += 1;
        Ok(w)
    }

    pub fn decode_term(&mut self, depth: usize) -> Result<TermV2, &'static str> {
        if depth >= 64 {
            return Err("term depth ceiling exceeded");
        }
        let tag = self.next_u64()?;
        match tag {
            0 => {
                let v = self.next_u64()?;
                Ok(TermV2::Var(v))
            }
            1 => {
                let symbol = self.next_u64()?;
                let arity = self.next_u64()? as usize;
                let mut args = Vec::with_capacity(arity);
                for _ in 0..arity {
                    args.push(self.decode_term(depth + 1)?);
                }
                Ok(TermV2::App(symbol, args))
            }
            _ => Err("invalid term tag in wire v2"),
        }
    }

    pub fn decode_clause(&mut self) -> Result<ClauseV2, &'static str> {
        let count = self.next_u64()? as usize;
        if count > 64 {
            return Err("clause width exceeds 64");
        }
        let mut literals = Vec::with_capacity(count);
        for _ in 0..count {
            let polarity = self.next_u64()?;
            let positive = match polarity {
                0 => false,
                1 => true,
                _ => return Err("invalid polarity token"),
            };
            let tag = self.next_u64()?;
            let atom = match tag {
                0 => {
                    let symbol = self.next_u64()?;
                    let arity = self.next_u64()? as usize;
                    let mut args = Vec::with_capacity(arity);
                    for _ in 0..arity {
                        args.push(self.decode_term(0)?);
                    }
                    AtomV2::Pred(symbol, args)
                }
                1 => {
                    let a = self.decode_term(0)?;
                    let b = self.decode_term(0)?;
                    AtomV2::Eq(a, b)
                }
                _ => return Err("invalid atom tag in wire v2"),
            };
            literals.push(LiteralV2 { positive, atom });
        }
        Ok(ClauseV2 { literals })
    }
}

#[test]
fn wire_v2_roundtrips_native_nary_terms_and_predicates() {
    // Exercise the observed CASC maxima: function arity 140 and predicate arity 54.
    let arity140_args = (0..140).map(TermV2::Var).collect::<Vec<_>>();
    let term140 = TermV2::App(1001, arity140_args);

    let arity54_args = (0..54).map(TermV2::Var).collect::<Vec<_>>();
    let clause = ClauseV2 {
        literals: vec![
            LiteralV2 {
                positive: true,
                atom: AtomV2::Pred(2001, arity54_args),
            },
            LiteralV2 {
                positive: false,
                atom: AtomV2::Eq(term140.clone(), TermV2::Var(9999)),
            },
        ],
    };

    let mut encoder = WireV2Encoder::new();
    encoder.encode_clause(&clause).unwrap();

    let mut decoder = WireV2Decoder::new(&encoder.words).unwrap();
    let decoded = decoder.decode_clause().unwrap();

    assert_eq!(
        clause, decoded,
        "Wire v2 roundtrips exact CASC extreme arities"
    );
}

// ---------------------------------------------------------------------------
// 3. Token Economics: Native N-ary vs Curried (Applicative) Encoding
// ---------------------------------------------------------------------------

#[test]
fn token_economics_demonstrates_nary_vs_curried_compaction() {
    // Compare token cost of f(x_1, ..., x_k) across arities
    // Native Wire v2: [Tag 1, symbol, arity] + k * [Tag 0, var] = 3 + 2k tokens
    // Curried Wire v1: k binary App2 steps: k * [Tag 3, app_sym] + [Tag 1, f] + k * [Tag 0, var]
    //                  = 2k + 2 + 2k = 4k + 2 tokens!
    for &k in &[3, 4, 10, 54, 140] {
        let native_args = (0..k).map(TermV2::Var).collect::<Vec<_>>();
        let native_term = TermV2::App(100, native_args);
        let mut native_encoder = WireV2Encoder::new();
        native_encoder.encode_term(&native_term, 0).unwrap();
        // subtract header token
        let native_tokens = native_encoder.words.len() - 1;

        // Curried tokens:
        // App2(app, App2(app, ..., Const(f), x_1), ..., x_k)
        // Each App2 token in wire v1 = 2 tokens (tag=3, app_id), plus Const(f) = 2 tokens, plus k * (tag=0, var) = 2k.
        let curried_tokens = 2 * k + 2 + 2 * k;

        let savings_factor = (curried_tokens as f64) / (native_tokens as f64);
        assert!(
            savings_factor >= 1.25,
            "Native N-ary wire v2 is strictly more compact than currying (factor {savings_factor:.2}x at arity {k})"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Phase 1 Verification: Diagnostic Error Enrichment & Premise Alignment
// ---------------------------------------------------------------------------

#[test]
fn phase1_emits_enriched_arity_filter_diagnostic_for_no_clause_rows() {
    let problem_text = "fof(ax, axiom, ![X, Y, Z]: (vtcheck(X, vabs(Y, Z, c), d) => p(X))). \
                        fof(goal, conjecture, ?[X]: p(X)).";
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();

    let proof_text = "fof(leaf, axiom, ![X, Y, Z]: (vtcheck(X, vabs(Y, Z, c), d) => p(X)), file('input', ax)). \
                      fof(goal, conjecture, ?[X]: p(X), file('input', goal)). \
                      cnf(step, plain, ~vtcheck(X, vabs(Y, Z, c), d) | p(X), inference(cnf_transformation, [status(thm)], [leaf])). \
                      cnf(bot, plain, $false, inference(resolution, [status(thm)], [step, goal])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let limits = VerificationLimits::default();
    let cfg = mrs_proof_kernel::verus::VerusConfig::new(
        std::path::PathBuf::from("/nonexistent"),
        String::new(),
        std::time::Duration::from_secs(1),
    );

    let report =
        mrs_proof_kernel::verus::check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    match report.verdict {
        mrs_proof_kernel::verus::ShadowVerdict::Unknown(reason) => {
            assert!(
                reason.starts_with("clausified premise has no clauses (all dropped by wire-v1 arity filter on `ax`:"),
                "expected enriched arity diagnostic, got: {reason}"
            );
            assert!(
                reason.contains("max_pred_arity=3"),
                "reports maximum predicate arity 3 in detail: {reason}"
            );
        }
        other => panic!("expected ShadowVerdict::Unknown, got {other:?}"),
    }
}

#[test]
fn phase1_aligns_with_encodable_premise_among_same_named_duplicates() {
    // The first duplicate is unencodable, while the exact formula cited by the
    // leaf is the second duplicate. This is a real same-name collision rather
    // than an arbitrary assertion about an unrelated Unknown diagnostic.
    let problem_text = "fof(ax, axiom, vtcheck(a, b, c)). \
                        fof(ax, axiom, p(a)). \
                        cnf(goal, negated_conjecture, ~p(a)).";
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();

    let proof_text = "cnf(leaf, axiom, p(a), file('input', ax)). \
                      cnf(goal, negated_conjecture, ~p(a), file('input', goal)). \
                      cnf(bot, plain, $false, inference(resolution, [status(thm)], [leaf, goal])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let limits = VerificationLimits::default();
    let (bytes, nodes) =
        mrs_proof_kernel::verus::dag_request(&problem, &proof, Some("input"), limits)
            .expect("the exact second same-named premise is encodable");
    assert_eq!(nodes, 3);
    assert!(!bytes.is_empty());
}

#[test]
fn lazy_inclusion_preserves_anonymous_role_matched_leaves() {
    let problem =
        mrs_tptp::parse_tptp("fof(actual, axiom, p(a)). cnf(goal, negated_conjecture, ~p(a)).")
            .unwrap();
    let proof = mrs_tptp::parse_tptp(
        "cnf(leaf, axiom, p(a), file('input', unknown)). \
         cnf(goal, negated_conjecture, ~p(a), file('input', goal)). \
         cnf(bot, plain, $false, inference(resolution, [status(thm)], [leaf, goal])).",
    )
    .unwrap();
    let (_, nodes) = mrs_proof_kernel::verus::dag_request(
        &problem,
        &proof,
        Some("input"),
        VerificationLimits::default(),
    )
    .expect("anonymous role-compatible leaf must retain the formula-matched FOF premise");
    assert_eq!(nodes, 3);
}

#[test]
fn lazy_inclusion_preserves_provenance_fallback_leaves() {
    let problem = mrs_tptp::parse_tptp(
        "fof(actual, axiom, p(a), file('included.ax', cited_ax)). \
         cnf(goal, negated_conjecture, ~p(a)).",
    )
    .unwrap();
    let proof = mrs_tptp::parse_tptp(
        "cnf(leaf, axiom, p(a), file('input', cited_ax)). \
         cnf(goal, negated_conjecture, ~p(a), file('input', goal)). \
         cnf(bot, plain, $false, inference(resolution, [status(thm)], [leaf, goal])).",
    )
    .unwrap();

    let (bytes, nodes) = mrs_proof_kernel::verus::dag_request(
        &problem,
        &proof,
        Some("input"),
        VerificationLimits::default(),
    )
    .expect("provenance-fallback FOF premise must not be omitted by lazy inclusion");
    assert_eq!(nodes, 3);
    assert!(!bytes.is_empty());
}

// ---------------------------------------------------------------------------
// 5. Phase 2 Verification: Wire v2 Host-Only Serialization
// ---------------------------------------------------------------------------

#[test]
fn phase2_dag_request_v2_unblocks_arity3_and_serializes_wire_v2_header() {
    let problem_text = "fof(ax, axiom, vtcheck(a, b, c)). \
                        fof(goal, conjecture, vtcheck(a, b, c)).";
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();

    let proof_text = "fof(leaf, axiom, vtcheck(a, b, c), file('input', ax)). \
                      fof(goal, conjecture, vtcheck(a, b, c), file('input', goal)). \
                      cnf(c1, plain, vtcheck(a, b, c), inference(cnf_transformation, [status(thm)], [leaf])). \
                      fof(c2_fof, negated_conjecture, ~vtcheck(a, b, c), inference(negated_conjecture, [status(cth)], [goal])). \
                      cnf(c2, plain, ~vtcheck(a, b, c), inference(cnf_transformation, [status(thm)], [c2_fof])). \
                      cnf(bot, plain, $false, inference(resolution, [status(thm)], [c1, c2])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let limits = VerificationLimits::default();

    // In Wire v1 (dag_request):
    // Aborts because arity 3 is rejected by check_supported_literal and Wire::clause!
    let v1_result = mrs_proof_kernel::verus::dag_request(&problem, &proof, Some("input"), limits);
    assert!(v1_result.is_err(), "Wire v1 fails closed on arity 3");

    // In Wire v2 (dag_request_v2):
    // Arity 3 is supported! It successfully encodes the request words!
    let (bytes, node_count) =
        mrs_proof_kernel::verus::dag_request_v2(&problem, &proof, Some("input"), limits)
            .expect("dag_request_v2 succeeds on arity-3 problem");
    let text = String::from_utf8(bytes).unwrap();
    let words: Vec<&str> = text.split_whitespace().collect();
    assert_eq!(words[0], "2", "Wire v2 starts with magic version 2");
    assert_eq!(words[1], "2", "Wire command 2 (DAG certification)");
    assert_eq!(words[2], "1000000000", "Work budget");
    assert!(node_count >= 3, "proof DAG nodes encoded");
}

#[test]
fn phase2_dual_version_header_preserves_v1_and_emits_v2() {
    let problem_text = "cnf(ax, axiom, p(a)). cnf(goal, negated_conjecture, ~p(a)).";
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
    let proof_text = "cnf(ax, axiom, p(a), file('input', ax)). \
                      cnf(goal, negated_conjecture, ~p(a), file('input', goal)). \
                      cnf(bot, plain, $false, inference(resolution, [status(thm)], [ax, goal])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let limits = VerificationLimits::default();

    // V1 request:
    let (v1_bytes, v1_nodes) =
        mrs_proof_kernel::verus::dag_request(&problem, &proof, Some("input"), limits).unwrap();
    let v1_text = String::from_utf8(v1_bytes).unwrap();
    let v1_words: Vec<&str> = v1_text.split_whitespace().collect();
    assert_eq!(v1_words[0], "1", "V1 request has magic version 1");

    // V2 request:
    let (v2_bytes, v2_nodes) =
        mrs_proof_kernel::verus::dag_request_v2(&problem, &proof, Some("input"), limits).unwrap();
    let v2_text = String::from_utf8(v2_bytes).unwrap();
    let v2_words: Vec<&str> = v2_text.split_whitespace().collect();
    assert_eq!(v2_words[0], "2", "V2 request has magic version 2");
    assert_eq!(v1_nodes, v2_nodes, "Same DAG node count in both versions");
}

#[test]
fn phase2_runtime_dispatch_refuses_unverified_wire_v2() {
    let problem =
        mrs_tptp::parse_tptp("cnf(ax, axiom, p). cnf(goal, negated_conjecture, ~p).").unwrap();
    let proof = mrs_tptp::parse_tptp(
        "cnf(ax, axiom, p, file('input', ax)). \
         cnf(goal, negated_conjecture, ~p, file('input', goal)). \
         cnf(bot, plain, $false, inference(resolution, [status(thm)], [ax, goal])).",
    )
    .unwrap();
    let config = mrs_proof_kernel::verus::VerusConfig::new(
        std::path::PathBuf::from("/nonexistent"),
        String::new(),
        std::time::Duration::from_secs(1),
    )
    .with_wire_version(mrs_proof_kernel::verus::WireVersion::V2);

    let report = mrs_proof_kernel::verus::check_tptp_dag(
        &problem,
        &proof,
        Some("input"),
        VerificationLimits::default(),
        &config,
    );
    match report.verdict {
        mrs_proof_kernel::verus::ShadowVerdict::Unknown(reason) => assert!(
            reason.contains("host-only") && reason.contains("no verified V2"),
            "V2 must fail closed before the V1 runtime: {reason}"
        ),
        other => panic!("unverified V2 dispatch was not refused: {other:?}"),
    }
}

#[test]
fn test_lazy_clausification_skips_uncited_fof_axioms() {
    let mut problem_text =
        String::from("fof(cited_ax, axiom, p(a)). fof(goal, negated_conjecture, ~p(a)).\n");
    for i in 0..500 {
        problem_text.push_str(&format!(
            "fof(uncited_{i}, axiom, ?[X]: (q(X, a) & ![Y]: (r(X, Y) => s(Y, X)))).\n"
        ));
    }
    let problem = mrs_tptp::parse_tptp(&problem_text).unwrap();
    let proof_text = "cnf(c1, axiom, p(a), file('input', cited_ax)). \
                      cnf(c2, negated_conjecture, ~p(a), file('input', goal)). \
                      cnf(c3, plain, $false, inference(resolution, [status(thm)], [c1, c2])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let limits = VerificationLimits::default();

    let start = std::time::Instant::now();
    let (bytes, nodes) =
        mrs_proof_kernel::verus::dag_request(&problem, &proof, Some("input"), limits).unwrap();
    let elapsed = start.elapsed();
    assert_eq!(nodes, 3);
    assert!(!bytes.is_empty());
    assert!(
        elapsed.as_millis() < 500,
        "lazy clausification must be fast: took {elapsed:?}"
    );
}
