use super::*;

pub fn input(id: ClauseId, lits: Vec<Literal>) -> Clause {
    Clause::new(
        id,
        lits,
        mrs_core::clause::ClauseSource::Input {
            name: format!("c{id:?}"),
            role: "axiom".into(),
        },
    )
}

pub fn pred(positive: bool, sym: SymbolId, args: Vec<Term>) -> Literal {
    Literal {
        positive,
        atom: Atom::pred(sym, args),
    }
}

/// Whether `lits` — all ground — is a substitution instance of `clause`.
///
/// Brute force over the clause's variables, which is fine for the shapes a
/// test builds: the soundness property being checked is existential (some
/// substitution works), and an exhaustive witness search is exactly the
/// statement to check against.
pub fn is_instance_of(clause: &Clause, lits: &[Literal]) -> bool {
    let vars: Vec<VarId> = clause_vars_ordered(clause);
    let mut bindings: Vec<(VarId, SymbolId)> = Vec::new();
    let constants = ground_constants_in(lits);
    if constants.is_empty() {
        return lits.is_empty();
    }
    assign(&vars, 0, &constants, &mut bindings, clause, lits)
}

fn ground_constants_in(lits: &[Literal]) -> Vec<SymbolId> {
    let mut out = Vec::new();
    for lit in lits {
        match &lit.atom {
            Atom::Pred(_, args) => {
                for t in args {
                    if let Some(c) = constant_of(t) {
                        out.push(c);
                    }
                }
            }
            Atom::Eq(l, r) => {
                for t in [l, r] {
                    if let Some(c) = constant_of(t) {
                        out.push(c);
                    }
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn assign(
    vars: &[VarId],
    depth: usize,
    constants: &[SymbolId],
    bindings: &mut Vec<(VarId, SymbolId)>,
    clause: &Clause,
    lits: &[Literal],
) -> bool {
    if depth == vars.len() {
        let mut subst = Substitution::new();
        for (v, c) in bindings.iter() {
            subst.bind(*v, Term::constant(*c));
        }
        let want: Vec<Literal> = clause
            .literals
            .iter()
            .map(|l| subst.apply_literal(l))
            .collect();
        let mut got = lits.to_vec();
        let mut want = want;
        got.sort_by_key(|l| format!("{l:?}"));
        want.sort_by_key(|l| format!("{l:?}"));
        return got == want;
    }
    for &c in constants {
        bindings.push((vars[depth], c));
        if assign(vars, depth + 1, constants, bindings, clause, lits) {
            bindings.pop();
            return true;
        }
        bindings.pop();
    }
    false
}
