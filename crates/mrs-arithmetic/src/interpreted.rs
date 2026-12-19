//! Conservative, bounded detection of input that must not be erased into
//! ordinary first-order symbols. Returning true on exhaustion is deliberate.

use mrs_tptp::{
    AnnotatedFormula, CNFAtomicFormula, CNFFormula, CNFLiteral, CNFStatement, DefinedType,
    FOFAtomicFormula, FOFFormula, FOFStatement, FOFTerm, TCFAtomicFormula, TCFClause, TCFFormula,
    TCFLiteral, TCFStatement, TFFAtomicFormula, TFFFormula, TFFStatement, TFFTerm, TFFType,
};

pub fn requires_interpretation(input: &AnnotatedFormula<'_>) -> bool {
    let mut scan = Scan { remaining: 100_000 };
    match input {
        AnnotatedFormula::FOF(f) => match &f.formula {
            FOFStatement::Logical(f) => scan.fof(f),
            _ => true,
        },
        AnnotatedFormula::CNF(f) => requires_cnf_interpretation(&f.formula),
        AnnotatedFormula::TFF(f) => match &f.formula {
            TFFStatement::Logical(f) => scan.tff(f),
            TFFStatement::Typing(t) => scan.typ(&t.typ, 0),
            _ => true,
        },
        AnnotatedFormula::TCF(f) => requires_tcf_interpretation(&f.formula),
        _ => true,
    }
}

pub fn requires_cnf_interpretation(statement: &CNFStatement<'_>) -> bool {
    let CNFStatement::Logical(f) = statement;
    Scan { remaining: 100_000 }.cnf(f, 0)
}

pub fn requires_tcf_interpretation(statement: &TCFStatement<'_>) -> bool {
    let mut scan = Scan { remaining: 100_000 };
    match statement {
        TCFStatement::Logical(TCFFormula::Clause(c)) => scan.tcf_clause(c, 0),
        TCFStatement::Logical(TCFFormula::Quantified { variables, clause }) => {
            variables
                .iter()
                .any(|v| v.typ.as_ref().is_some_and(|t| scan.typ(t, 0)))
                || scan.tcf_clause(clause, 0)
        }
        TCFStatement::Typing(t) => scan.typ(&t.typ, 0),
    }
}

struct Scan {
    remaining: usize,
}

impl Scan {
    fn exhausted(&mut self, depth: usize) -> bool {
        if self.remaining == 0 || depth > 256 {
            return true;
        }
        self.remaining -= 1;
        false
    }

    fn fof_term(&mut self, root: &FOFTerm<'_>) -> bool {
        // Explicit stack: plain first-order terms such as Peano numerals can
        // be deeper than any fixed recursion guard. Treating a depth stop as
        // arithmetic would reject valid deep uninterpreted terms (NUM284-1.014
        // c401); the node budget still bounds total work and exhaustion stays
        // conservative (`true`).
        let mut stack = vec![root];
        while let Some(t) = stack.pop() {
            if self.remaining == 0 {
                return true;
            }
            self.remaining -= 1;
            match t {
                FOFTerm::Variable(_) | FOFTerm::DistinctObject(_) => {}
                FOFTerm::Function(_, args) => stack.extend(args.iter()),
                _ => return true,
            }
        }
        false
    }

    fn fof(&mut self, root: &FOFFormula<'_>) -> bool {
        let mut stack = vec![root];
        while let Some(f) = stack.pop() {
            if self.remaining == 0 {
                return true;
            }
            self.remaining -= 1;
            match f {
                FOFFormula::Atomic(a) => match a {
                    FOFAtomicFormula::Plain(_, args) => {
                        for t in args {
                            if self.fof_term(t) {
                                return true;
                            }
                        }
                    }
                    FOFAtomicFormula::Defined(word, args) if word.0 == "distinct" => {
                        for t in args {
                            if self.fof_term(t) {
                                return true;
                            }
                        }
                    }
                    FOFAtomicFormula::True | FOFAtomicFormula::False => {}
                    _ => return true,
                },
                FOFFormula::Negation(inner) | FOFFormula::Parens(inner) => {
                    stack.push(inner.as_ref());
                }
                FOFFormula::Quantified { formula: inner, .. } => {
                    stack.push(inner.as_ref());
                }
                FOFFormula::Binary { left, right, .. } => {
                    stack.push(right.as_ref());
                    stack.push(left.as_ref());
                }
                FOFFormula::Equality(l, r) | FOFFormula::Inequality(l, r) => {
                    if self.fof_term(l) || self.fof_term(r) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn cnf(&mut self, f: &CNFFormula<'_>, depth: usize) -> bool {
        if self.exhausted(depth) {
            return true;
        }
        match f {
            CNFFormula::Parens(f) => self.cnf(f, depth + 1),
            CNFFormula::Disjunction(literals) => literals.iter().any(|l| {
                if self.exhausted(depth + 1) {
                    return true;
                }
                match l {
                    CNFLiteral::Positive(a) | CNFLiteral::Negative(a) => match a {
                        CNFAtomicFormula::Plain(_, args) => args.iter().any(|t| self.fof_term(t)),
                        CNFAtomicFormula::Defined(word, args) if word.0 == "distinct" => {
                            args.iter().any(|t| self.fof_term(t))
                        }
                        CNFAtomicFormula::True | CNFAtomicFormula::False => false,
                        _ => true,
                    },
                    CNFLiteral::Equality(l, r) | CNFLiteral::Inequality(l, r) => {
                        self.fof_term(l) || self.fof_term(r)
                    }
                }
            }),
        }
    }

    fn tff(&mut self, root: &TFFFormula<'_>) -> bool {
        let mut stack = vec![root];
        while let Some(f) = stack.pop() {
            if self.remaining == 0 {
                return true;
            }
            self.remaining -= 1;
            match f {
                TFFFormula::Atomic(a) => match a {
                    TFFAtomicFormula::Plain(_, args) => {
                        for t in args {
                            if self.tff_term(t) {
                                return true;
                            }
                        }
                    }
                    TFFAtomicFormula::Defined(word, args) if word.0 == "distinct" => {
                        for t in args {
                            if self.tff_term(t) {
                                return true;
                            }
                        }
                    }
                    TFFAtomicFormula::True
                    | TFFAtomicFormula::False
                    | TFFAtomicFormula::Variable(_) => {}
                    _ => return true,
                },
                TFFFormula::Negation(inner) | TFFFormula::Parens(inner) => {
                    stack.push(inner.as_ref());
                }
                TFFFormula::Quantified {
                    variables, formula, ..
                } => {
                    if variables
                        .iter()
                        .any(|v| v.typ.as_ref().is_some_and(|t| self.typ(t, 0)))
                    {
                        return true;
                    }
                    stack.push(formula.as_ref());
                }
                TFFFormula::Binary { left, right, .. } => {
                    stack.push(right.as_ref());
                    stack.push(left.as_ref());
                }
                TFFFormula::Equality(l, r) | TFFFormula::Inequality(l, r) => {
                    if self.tff_term(l) || self.tff_term(r) {
                        return true;
                    }
                }
                _ => return true,
            }
        }
        false
    }

    fn tff_term(&mut self, root: &TFFTerm<'_>) -> bool {
        let mut stack = vec![root];
        while let Some(t) = stack.pop() {
            if self.remaining == 0 {
                return true;
            }
            self.remaining -= 1;
            match t {
                TFFTerm::Variable(_) | TFFTerm::DistinctObject(_) => {}
                TFFTerm::Function(_, args) => stack.extend(args.iter()),
                TFFTerm::Parens(inner) => stack.push(inner),
                _ => return true,
            }
        }
        false
    }

    fn typ(&mut self, t: &TFFType<'_>, depth: usize) -> bool {
        if self.exhausted(depth) {
            return true;
        }
        match t {
            TFFType::Defined(DefinedType::Int | DefinedType::Rat | DefinedType::Real) => true,
            TFFType::Function { args, result } => {
                args.iter().any(|t| self.typ(t, depth + 1)) || self.typ(result, depth + 1)
            }
            TFFType::Parens(t) => self.typ(t, depth + 1),
            TFFType::Atomic(_) | TFFType::Defined(_) | TFFType::Variable(_) => false,
            _ => true,
        }
    }

    fn tcf_clause(&mut self, c: &TCFClause<'_>, depth: usize) -> bool {
        if self.exhausted(depth) {
            return true;
        }
        match c {
            TCFClause::Parens(c) => self.tcf_clause(c, depth + 1),
            TCFClause::Disjunction(literals) => {
                literals.iter().any(|l| self.tcf_literal(l, depth + 1))
            }
        }
    }

    fn tcf_literal(&mut self, l: &TCFLiteral<'_>, depth: usize) -> bool {
        if self.exhausted(depth) {
            return true;
        }
        match l {
            TCFLiteral::Parens(l) => self.tcf_literal(l, depth + 1),
            TCFLiteral::Positive(a) | TCFLiteral::Negative(a) => match a {
                TCFAtomicFormula::Plain(_, args) => args.iter().any(|t| self.tff_term(t)),
                TCFAtomicFormula::Defined(word, args) if word.0 == "distinct" => {
                    args.iter().any(|t| self.tff_term(t))
                }
                TCFAtomicFormula::True | TCFAtomicFormula::False => false,
                _ => true,
            },
            TCFLiteral::Equality(l, r) | TCFLiteral::Inequality(l, r) => {
                self.tff_term(l) || self.tff_term(r)
            }
        }
    }
}
