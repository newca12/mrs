//! Clause literal index by predicate symbol.
//!
//! Maps `(predicate_symbol, polarity)` to clause IDs that contain a literal
//! with that predicate and polarity. This dramatically reduces the number
//! of clause pairs considered during resolution: instead of trying every
//! processed clause, only those with a complementary predicate are examined.
//!
//! Stores `IdClause` values. The internal `DTree` is keyed on legacy `Term`
//! values converted from `IdAtom` via `TermBank::to_legacy` — this avoids
//! needing `&mut TermBank` at query time while still leveraging the existing
//! discrimination-tree infrastructure.

use crate::{HashMap, HashSet};

use mrs_core::clause::ClauseId;
use mrs_core::symbol::SymbolId;
use mrs_core::term_bank::{IdAtom, IdClause, SearchClause, TermBank, TermId};

use crate::fvi::{FeatureVector, FeatureVectorTree};

/// Key for the literal index: a predicate symbol with a polarity.
#[derive(Clone, Copy, Eq, PartialEq, Hash, Debug)]
struct LitKey {
    pred: SymbolId,
    positive: bool,
}

/// An index mapping predicate symbols (with polarity) to clause IDs.
///
/// Stores `IdClause` values; all indexed terms are kept in an external
/// `TermBank`. The internal discrimination tree uses legacy `Term` values
/// (converted on insert/remove/query) so that query methods only need
/// `&TermBank` (immutable).
pub struct LiteralIndex {
    /// `IdClause`s stored in the index.
    clauses: HashMap<ClauseId, SearchClause>,
    /// Feature vector tree for stored clauses (hierarchical Schulz 2002 subsumption trie).
    fvt: FeatureVectorTree,
    /// Maps clause ID to its feature vector for fast O(1) removal.
    fv_map: HashMap<ClauseId, FeatureVector>,
    /// Maps (predicate, polarity) -> STree of clause IDs.
    pred_index: HashMap<LitKey, crate::stree::STreeId<ClauseId>>,
    /// Maps predicate symbol -> clause IDs containing at least one literal with
    /// that symbol, of either polarity.
    ///
    /// Subsumption resolution between `active` and `target` is only possible
    /// when `active` contains a literal whose symbol also occurs in `target`:
    /// every literal of `active` must match a distinct literal of
    /// `(target \ {L}) ∪ {~L}`, and the symbols of that set are exactly the
    /// symbols of `target`. This posting list turns the candidate set for a
    /// subsumption-resolution query from "every processed clause" into "the
    /// clauses sharing a symbol with the query", which is what makes the
    /// check affordable on problems whose clauses all use the same symbols.
    pred_clauses: HashMap<SymbolId, HashSet<ClauseId>>,
    /// Clause IDs that contain at least one positive equality.
    pos_eq_clauses: HashSet<ClauseId>,
    /// Clause IDs that contain at least one negative equality.
    neg_eq_clauses: HashSet<ClauseId>,
    /// Index of non-variable positive equality LHS/RHS terms -> clause IDs.
    pos_eq_lhs_index: crate::stree::STreeId<ClauseId>,
    /// Index of all non-variable subterms -> clause IDs.
    subterm_index: crate::stree::STreeId<ClauseId>,
}

impl LiteralIndex {
    /// Creates an empty literal index.
    pub fn new() -> Self {
        LiteralIndex {
            clauses: HashMap::default(),
            fvt: FeatureVectorTree::new(),
            fv_map: HashMap::default(),
            pred_index: HashMap::default(),
            pred_clauses: HashMap::default(),
            pos_eq_clauses: HashSet::default(),
            neg_eq_clauses: HashSet::default(),
            pos_eq_lhs_index: crate::stree::STreeId::new(),
            subterm_index: crate::stree::STreeId::new(),
        }
    }

    /// Inserts an `IdClause` into the index.
    pub fn insert(&mut self, clause: IdClause, bank: &TermBank) {
        let clause = SearchClause::try_from(clause)
            .expect("formula provenance cannot enter the active index");
        self.insert_search_clause(clause, bank);
    }

    /// Owned typed insertion; active storage can never contain formula nodes.
    pub fn insert_search_clause(&mut self, clause: SearchClause, bank: &TermBank) {
        let id = clause.id;
        // Replacing an existing ID must remove all old postings first; simply
        // overwriting `clauses` would leave stale predicate/equality entries.
        if self.clauses.contains_key(&id) {
            self.remove(id, bank);
        }
        let fv = FeatureVector::from_id_clause(&clause, bank);
        self.fvt.insert(id, fv);
        self.fv_map.insert(id, fv);

        for lit in &clause.literals {
            match &lit.atom {
                IdAtom::Pred(sym, args) => {
                    self.pred_index
                        .entry(LitKey {
                            pred: *sym,
                            positive: lit.positive,
                        })
                        .or_default()
                        .insert_atom(&lit.atom, bank, id);
                    self.pred_clauses.entry(*sym).or_default().insert(id);
                    for &arg in args {
                        for subterm in bank.non_variable_subterms(arg) {
                            self.subterm_index.insert(subterm, bank, id);
                        }
                    }
                }
                IdAtom::Eq(l, r) => {
                    if lit.positive {
                        self.pos_eq_clauses.insert(id);
                        if !matches!(bank.get(*l), mrs_core::term_bank::TermNode::Var(_)) {
                            self.pos_eq_lhs_index.insert(*l, bank, id);
                        }
                        if !matches!(bank.get(*r), mrs_core::term_bank::TermNode::Var(_)) {
                            self.pos_eq_lhs_index.insert(*r, bank, id);
                        }
                    } else {
                        self.neg_eq_clauses.insert(id);
                    }
                    for subterm in bank.non_variable_subterms(*l) {
                        self.subterm_index.insert(subterm, bank, id);
                    }
                    for subterm in bank.non_variable_subterms(*r) {
                        self.subterm_index.insert(subterm, bank, id);
                    }
                }
            }
        }
        self.clauses.insert(id, clause);
    }

    /// Removes a clause from the index by ID. Returns the removed clause if found.
    pub fn remove(&mut self, id: ClauseId, bank: &TermBank) -> Option<IdClause> {
        if let Some(fv) = self.fv_map.remove(&id) {
            self.fvt.remove(id, &fv);
        }
        if let Some(clause) = self.clauses.remove(&id) {
            // Remove the clause from each unique predicate posting once.
            let predicate_symbols: HashSet<SymbolId> = clause
                .literals
                .iter()
                .filter_map(|literal| match &literal.atom {
                    IdAtom::Pred(symbol, _) => Some(*symbol),
                    IdAtom::Eq(..) => None,
                })
                .collect();
            for symbol in predicate_symbols {
                let remove_posting = if let Some(set) = self.pred_clauses.get_mut(&symbol) {
                    set.remove(&id);
                    set.is_empty()
                } else {
                    false
                };
                if remove_posting {
                    self.pred_clauses.remove(&symbol);
                }
            }
            for lit in &clause.literals {
                match &lit.atom {
                    IdAtom::Pred(sym, args) => {
                        if let Some(tree) = self.pred_index.get_mut(&LitKey {
                            pred: *sym,
                            positive: lit.positive,
                        }) {
                            tree.remove_atom(&lit.atom, bank, &id);
                        }
                        for &arg in args {
                            for subterm in bank.non_variable_subterms(arg) {
                                self.subterm_index.remove(subterm, bank, &id);
                            }
                        }
                    }
                    IdAtom::Eq(l, r) => {
                        if lit.positive {
                            self.pos_eq_clauses.remove(&id);
                            if !matches!(bank.get(*l), mrs_core::term_bank::TermNode::Var(_)) {
                                self.pos_eq_lhs_index.remove(*l, bank, &id);
                            }
                            if !matches!(bank.get(*r), mrs_core::term_bank::TermNode::Var(_)) {
                                self.pos_eq_lhs_index.remove(*r, bank, &id);
                            }
                        } else {
                            self.neg_eq_clauses.remove(&id);
                        }
                        for subterm in bank.non_variable_subterms(*l) {
                            self.subterm_index.remove(subterm, bank, &id);
                        }
                        for subterm in bank.non_variable_subterms(*r) {
                            self.subterm_index.remove(subterm, bank, &id);
                        }
                    }
                }
            }
            Some(clause.into_inner())
        } else {
            None
        }
    }

    /// Returns cloned `IdClause`s that have a literal with the given predicate
    /// and *complementary* polarity, whose arguments are unifiable with the query.
    ///
    /// Returns owned `IdClause` values (cheap: fields are vectors of `u32` handles)
    /// so callers can freely use `&mut TermBank` for inference without borrow conflicts.
    pub fn get_unifiable_resolution_partners(
        &self,
        atom: &IdAtom,
        positive: bool,
        bank: &TermBank,
    ) -> Vec<IdClause> {
        self.resolution_partner_ids(atom, positive, bank)
            .into_iter()
            .filter_map(|id| self.clauses.get(&id).cloned().map(SearchClause::into_inner))
            .collect()
    }

    /// Sorted, unique candidate IDs. Callers can apply cheap gates before
    /// borrowing/cloning a partner; terms remain in the worker-local bank.
    pub fn resolution_partner_ids(
        &self,
        atom: &IdAtom,
        positive: bool,
        bank: &TermBank,
    ) -> Vec<ClauseId> {
        if let IdAtom::Pred(sym, _args) = atom {
            let key = LitKey {
                pred: *sym,
                positive: !positive,
            };
            if let Some(tree) = self.pred_index.get(&key) {
                let mut ids = tree.get_unifications_atom(atom, bank);
                ids.sort_unstable();
                ids.dedup();
                return ids;
            }
        }
        Vec::new()
    }

    /// Returns all clauses that contain a positive equality literal (cloned).
    pub fn get_positive_equality_clauses(&self) -> Vec<IdClause> {
        let mut res: Vec<IdClause> = self
            .pos_eq_clauses
            .iter()
            .filter_map(|id| self.clauses.get(id).cloned().map(SearchClause::into_inner))
            .collect();
        res.sort_unstable_by_key(|c| c.id);
        res
    }

    /// Returns the IDs of clauses that could potentially subsume the target.
    ///
    /// Callers borrow the clause with [`LiteralIndex::get`]. This avoids
    /// cloning every candidate, which dominated the cost of forward and
    /// backward subsumption once a search had processed thousands of clauses.
    pub fn subsumption_candidate_ids(&self, target_fv: &FeatureVector) -> Vec<ClauseId> {
        let mut candidate_ids = Vec::new();
        self.fvt.query_subsumers(target_fv, &mut candidate_ids);
        candidate_ids.sort_unstable();
        candidate_ids
    }

    /// Returns the IDs of clauses that could potentially BE subsumed by the
    /// given clause. See [`LiteralIndex::subsumption_candidate_ids`].
    pub fn subsumed_candidate_ids(&self, subsumer_fv: &FeatureVector) -> Vec<ClauseId> {
        let mut candidate_ids = Vec::new();
        self.fvt.query_subsumed(subsumer_fv, &mut candidate_ids);
        candidate_ids.sort_unstable();
        candidate_ids
    }

    /// Returns the IDs of clauses that could potentially subsumption-resolve
    /// the target. See [`LiteralIndex::subsumption_candidate_ids`].
    pub fn subsumption_resolution_candidate_ids(&self, target_fv: &FeatureVector) -> Vec<ClauseId> {
        let mut candidate_ids = Vec::new();
        self.fvt
            .query_subsumption_resolution(target_fv, &mut candidate_ids);
        candidate_ids.sort_unstable();
        candidate_ids
    }

    /// Returns the IDs of clauses in the index that could potentially BE
    /// subsumption-resolved by `simplifier_fv`. See
    /// [`LiteralIndex::subsumption_candidate_ids`].
    pub fn backward_subsumption_resolution_candidate_ids(
        &self,
        simplifier_fv: &FeatureVector,
    ) -> Vec<ClauseId> {
        let mut candidate_ids = Vec::new();
        self.fvt
            .query_backward_subsumption_resolution(simplifier_fv, &mut candidate_ids);
        candidate_ids.sort_unstable();
        candidate_ids
    }

    /// Returns the IDs of processed clauses that could subsumption-resolve
    /// `target`.
    ///
    /// Combines the symbol-sharing filter described on
    /// [`LiteralIndex::pred_clauses`] with the feature-vector test, so the
    /// result is a superset of the clauses that can actually simplify
    /// `target` while being proportional to the clauses that share a symbol
    /// with it rather than to the whole processed set.
    pub fn subsumption_resolution_candidates_for(
        &self,
        target: &IdClause,
        target_fv: &FeatureVector,
    ) -> Vec<ClauseId> {
        let mut ids = HashSet::default();
        let mut has_equality = false;
        for lit in &target.literals {
            match &lit.atom {
                IdAtom::Pred(sym, _) => {
                    if let Some(set) = self.pred_clauses.get(sym) {
                        ids.extend(set.iter().copied());
                    }
                }
                IdAtom::Eq(..) => has_equality = true,
            }
        }
        if has_equality {
            // A literal of `target` is an equality, so the flipped position is
            // an equality too, and the active clause must contain an equality
            // literal of some polarity to match it.
            ids.extend(self.pos_eq_clauses.iter().copied());
            ids.extend(self.neg_eq_clauses.iter().copied());
        }
        let mut out: Vec<ClauseId> = ids
            .into_iter()
            .filter(|id| {
                self.fv_map
                    .get(id)
                    .is_some_and(|fv| fv.can_subsumption_resolve(target_fv))
            })
            .collect();
        out.sort_unstable();
        out
    }

    /// Returns the IDs of processed clauses that `simplifier` could
    /// subsumption-resolve.
    ///
    /// Mirror image of [`LiteralIndex::subsumption_resolution_candidates_for`]:
    /// the candidate `target` is simplified by removing a literal `L` and
    /// matching the rest, so it must contain a literal whose symbol also occurs
    /// in `simplifier`.
    ///
    /// The feature-vector test is oriented the way the search loop uses it:
    /// `subsumption::subsumption_resolution_id(candidate, simplifier)` requires
    /// `candidate` to be no wider than `simplifier`, because it is the active
    /// clause of that call. The feature-vector-tree query
    /// `query_backward_subsumption_resolution` filters the other way round,
    /// which matches a call with the arguments the other way, so it cannot be
    /// reused here.
    pub fn backward_subsumption_resolution_candidates_for(
        &self,
        simplifier: &IdClause,
        simplifier_fv: &FeatureVector,
    ) -> Vec<ClauseId> {
        let mut ids = HashSet::default();
        let mut has_equality = false;
        for lit in &simplifier.literals {
            match &lit.atom {
                IdAtom::Pred(sym, _) => {
                    if let Some(set) = self.pred_clauses.get(sym) {
                        ids.extend(set.iter().copied());
                    }
                }
                IdAtom::Eq(..) => has_equality = true,
            }
        }
        if has_equality {
            ids.extend(self.pos_eq_clauses.iter().copied());
            ids.extend(self.neg_eq_clauses.iter().copied());
        }
        let mut out: Vec<ClauseId> = ids
            .into_iter()
            .filter(|id| {
                self.fv_map
                    .get(id)
                    .is_some_and(|candidate_fv| simplifier_fv.can_subsumption_resolve(candidate_fv))
            })
            .collect();
        out.sort_unstable();
        out
    }

    /// Returns clauses that could potentially subsume the target (cloned).
    pub fn get_subsumption_candidates(&self, target_fv: &FeatureVector) -> Vec<IdClause> {
        self.subsumption_candidate_ids(target_fv)
            .into_iter()
            .filter_map(|id| self.clauses.get(&id).cloned().map(SearchClause::into_inner))
            .collect()
    }

    /// Returns validated search clauses that could potentially subsume the target.
    pub fn get_subsumption_candidate_search_clauses(
        &self,
        target_fv: &FeatureVector,
    ) -> Vec<SearchClause> {
        self.subsumption_candidate_ids(target_fv)
            .into_iter()
            .filter_map(|id| self.clauses.get(&id).cloned())
            .collect()
    }

    /// Returns clauses that could potentially BE subsumed by the given clause (cloned).
    pub fn get_subsumed_candidates(&self, subsumer_fv: &FeatureVector) -> Vec<IdClause> {
        self.subsumed_candidate_ids(subsumer_fv)
            .into_iter()
            .filter_map(|id| self.clauses.get(&id).cloned().map(SearchClause::into_inner))
            .collect()
    }

    /// Returns clauses that could potentially subsumption-resolve the target (cloned).
    pub fn get_subsumption_resolution_candidates(
        &self,
        target_fv: &FeatureVector,
    ) -> Vec<IdClause> {
        self.subsumption_resolution_candidate_ids(target_fv)
            .into_iter()
            .filter_map(|id| self.clauses.get(&id).cloned().map(SearchClause::into_inner))
            .collect()
    }

    /// Returns clauses in the index that could potentially BE subsumption-resolved by `simplifier_fv` (cloned).
    pub fn get_backward_subsumption_resolution_candidates(
        &self,
        simplifier_fv: &FeatureVector,
    ) -> Vec<IdClause> {
        self.backward_subsumption_resolution_candidate_ids(simplifier_fv)
            .into_iter()
            .filter_map(|id| self.clauses.get(&id).cloned().map(SearchClause::into_inner))
            .collect()
    }

    /// Returns a reference to a specific clause by ID.
    pub fn get(&self, id: ClauseId) -> Option<&IdClause> {
        self.clauses.get(&id).map(|clause| &**clause)
    }

    /// Returns a reference to a validated `SearchClause` by ID.
    pub fn get_search_clause(&self, id: ClauseId) -> Option<&SearchClause> {
        self.clauses.get(&id)
    }

    /// Returns a borrowed `SearchClauseRef` for the indexed clause by ID.
    pub fn get_search_ref(&self, id: ClauseId) -> Option<mrs_core::term_bank::SearchClauseRef<'_>> {
        self.clauses.get(&id).map(SearchClause::as_search_ref)
    }

    /// Returns the feature vector recorded for `id`, if it is indexed.
    ///
    /// Lets a caller re-apply [`FeatureVector::can_subsumption_resolve`]
    /// against a target that has changed since its candidate list was built,
    /// without rebuilding the list.
    pub fn feature_vector(&self, id: ClauseId) -> Option<&FeatureVector> {
        self.fv_map.get(&id)
    }

    /// Returns an iterator over all stored clauses.
    pub fn iter(&self) -> impl Iterator<Item = &IdClause> {
        self.clauses.values().map(|clause| &**clause)
    }

    /// Returns the number of stored clauses.
    pub fn len(&self) -> usize {
        self.clauses.len()
    }

    /// Returns true if the index is empty.
    pub fn is_empty(&self) -> bool {
        self.clauses.is_empty()
    }

    /// Returns candidate target clauses that contain at least one non-variable subterm
    /// unifiable with `term` (e.g. for superposition from an equality side `term` into active clauses).
    pub fn get_superposition_targets(&self, term: TermId, bank: &TermBank) -> Vec<IdClause> {
        self.superposition_target_ids(term, bank)
            .into_iter()
            .filter_map(|id| self.clauses.get(&id).cloned().map(SearchClause::into_inner))
            .collect()
    }

    pub fn superposition_target_ids(&self, term: TermId, bank: &TermBank) -> Vec<ClauseId> {
        let mut ids = self.subterm_index.get_unifications(term, bank);
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Returns candidate equation clauses that contain a positive equality whose LHS or RHS
    /// is unifiable with `query_subterm` (e.g. for superposition from active positive equalities into `query_subterm`).
    pub fn get_superposition_sources(
        &self,
        query_subterm: TermId,
        bank: &TermBank,
    ) -> Vec<IdClause> {
        self.superposition_source_ids(query_subterm, bank)
            .into_iter()
            .filter_map(|id| self.clauses.get(&id).cloned().map(SearchClause::into_inner))
            .collect()
    }

    pub fn superposition_source_ids(
        &self,
        query_subterm: TermId,
        bank: &TermBank,
    ) -> Vec<ClauseId> {
        let mut ids = self.pos_eq_lhs_index.get_unifications(query_subterm, bank);
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Drains all clauses from the index, returning them as a Vec.
    pub fn drain(&mut self) -> Vec<IdClause> {
        self.pred_index.clear();
        self.pred_clauses.clear();
        self.pos_eq_clauses.clear();
        self.neg_eq_clauses.clear();
        self.pos_eq_lhs_index = crate::stree::STreeId::new();
        self.subterm_index = crate::stree::STreeId::new();
        self.fvt.clear();
        self.fv_map.clear();
        self.clauses.drain().map(|(_, c)| c.into_inner()).collect()
    }

    /// Retains only clauses satisfying the predicate. Rebuilds the index.
    pub fn retain<F: FnMut(&IdClause) -> bool>(&mut self, mut f: F, bank: &TermBank) {
        let to_remove: Vec<ClauseId> = self
            .clauses
            .values()
            .filter(|c| !f(c))
            .map(|c| c.id)
            .collect();
        for id in to_remove {
            self.remove(id, bank);
        }
    }
}

impl Default for LiteralIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrs_core::SymbolTable;
    use mrs_core::clause::{ClauseId, ClauseSource};
    use mrs_core::term_bank::{IdAtom, IdLiteral, TermBank};

    #[test]
    fn test_literal_index_subsumption_resolution_candidates() {
        let mut index = LiteralIndex::new();
        let mut bank = TermBank::new();
        let mut syms = SymbolTable::new();

        let p_sym = syms.intern("p");
        let q_sym = syms.intern("q");
        let a_sym = syms.intern("a");
        let a = bank.intern_app(a_sym, smallvec::SmallVec::from([]));

        let p_a = IdLiteral {
            positive: true,
            atom: IdAtom::Pred(p_sym, smallvec::SmallVec::from([a])),
        };
        let not_q_a = IdLiteral {
            positive: false,
            atom: IdAtom::Pred(q_sym, smallvec::SmallVec::from([a])),
        };

        let c1 = IdClause::new(
            ClauseId(1),
            vec![p_a.clone(), not_q_a.clone()],
            ClauseSource::Inference {
                rule: "input",
                parents: vec![].into(),
            },
        );
        index.insert(c1, &bank);

        let q_a = IdLiteral {
            positive: true,
            atom: IdAtom::Pred(q_sym, smallvec::SmallVec::from([a])),
        };
        let c2 = IdClause::new(
            ClauseId(2),
            vec![q_a],
            ClauseSource::Inference {
                rule: "input",
                parents: vec![].into(),
            },
        );

        let c2_fv = FeatureVector::from_id_clause(&c2, &bank);
        let backward_candidates = index.get_backward_subsumption_resolution_candidates(&c2_fv);
        assert_eq!(backward_candidates.len(), 1);
        assert_eq!(backward_candidates[0].id, ClauseId(1));
    }

    #[test]
    fn test_literal_index_superposition() {
        let mut index = LiteralIndex::new();
        let mut bank = TermBank::new();
        let mut syms = SymbolTable::new();

        let f_sym = syms.intern("f");
        let a_sym = syms.intern("a");
        let b_sym = syms.intern("b");

        let a = bank.intern_app(a_sym, smallvec::SmallVec::from([]));
        let b = bank.intern_app(b_sym, smallvec::SmallVec::from([]));
        let f_a = bank.intern_app(f_sym, smallvec::SmallVec::from([a]));

        // C1: f(a) = b
        let c1 = IdClause::new(
            ClauseId(1),
            vec![IdLiteral {
                positive: true,
                atom: IdAtom::Eq(f_a, b),
            }],
            ClauseSource::Inference {
                rule: "input",
                parents: vec![].into(),
            },
        );

        // C2: p(f(a))
        let p_sym = syms.intern("p");
        let c2 = IdClause::new(
            ClauseId(2),
            vec![IdLiteral {
                positive: true,
                atom: IdAtom::Pred(p_sym, smallvec::SmallVec::from([f_a])),
            }],
            ClauseSource::Inference {
                rule: "input",
                parents: vec![].into(),
            },
        );

        index.insert(c1, &bank);
        index.insert(c2, &bank);

        // Query targets for f(a) -> should find C2 (and C1)
        let targets = index.get_superposition_targets(f_a, &bank);
        assert!(targets.iter().any(|c| c.id == ClauseId(2)));

        // Query sources for f(a) -> should find C1
        let sources = index.get_superposition_sources(f_a, &bank);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].id, ClauseId(1));
    }

    #[test]
    fn test_literal_index_subsumption_candidates() {
        let mut index = LiteralIndex::new();
        let mut bank = TermBank::new();
        let mut syms = SymbolTable::new();

        let p_sym = syms.intern("p");
        let q_sym = syms.intern("q");
        let a_sym = syms.intern("a");
        let b_sym = syms.intern("b");

        let a = bank.intern_app(a_sym, smallvec::SmallVec::from([]));
        let b = bank.intern_app(b_sym, smallvec::SmallVec::from([]));

        // C1: p(a)  (1 literal, 1 pos, 0 neg)
        let c1 = IdClause::new(
            ClauseId(1),
            vec![IdLiteral {
                positive: true,
                atom: IdAtom::Pred(p_sym, smallvec::SmallVec::from([a])),
            }],
            ClauseSource::Inference {
                rule: "input",
                parents: vec![].into(),
            },
        );

        // C2: p(a) | q(b)  (2 literals, 2 pos, 0 neg)
        let c2 = IdClause::new(
            ClauseId(2),
            vec![
                IdLiteral {
                    positive: true,
                    atom: IdAtom::Pred(p_sym, smallvec::SmallVec::from([a])),
                },
                IdLiteral {
                    positive: true,
                    atom: IdAtom::Pred(q_sym, smallvec::SmallVec::from([b])),
                },
            ],
            ClauseSource::Inference {
                rule: "input",
                parents: vec![].into(),
            },
        );

        index.insert(c1.clone(), &bank);
        index.insert(c2.clone(), &bank);

        let c1_fv = FeatureVector::from_id_clause(&c1, &bank);
        let c2_fv = FeatureVector::from_id_clause(&c2, &bank);

        // C1 can subsume C2:
        // When checking subsumers of C2, C1 should be found:
        let subsumers_of_c2 = index.get_subsumption_candidates(&c2_fv);
        assert!(subsumers_of_c2.iter().any(|c| c.id == ClauseId(1)));

        // When checking what C1 can subsume, C2 should be found:
        let subsumed_by_c1 = index.get_subsumed_candidates(&c1_fv);
        assert!(subsumed_by_c1.iter().any(|c| c.id == ClauseId(2)));

        // Removal test
        index.remove(ClauseId(1), &bank);
        let subsumers_after = index.get_subsumption_candidates(&c2_fv);
        assert!(!subsumers_after.iter().any(|c| c.id == ClauseId(1)));
    }

    #[test]
    fn predicate_postings_remove_deleted_ids_including_duplicate_literals() {
        let mut index = LiteralIndex::new();
        let mut bank = TermBank::new();
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let a_sym = syms.intern("a");
        let a = bank.intern_app(a_sym, smallvec::SmallVec::from([]));
        let clause = IdClause::new(
            ClauseId(1),
            vec![
                IdLiteral {
                    positive: true,
                    atom: IdAtom::Pred(p, smallvec::SmallVec::from([a])),
                },
                IdLiteral {
                    positive: false,
                    atom: IdAtom::Pred(p, smallvec::SmallVec::from([a])),
                },
            ],
            ClauseSource::Inference {
                rule: "input",
                parents: vec![].into(),
            },
        );
        index.insert(clause, &bank);

        let query = IdClause::new(
            ClauseId(2),
            vec![
                IdLiteral {
                    positive: true,
                    atom: IdAtom::Pred(p, smallvec::SmallVec::from([a])),
                },
                IdLiteral {
                    positive: false,
                    atom: IdAtom::Pred(p, smallvec::SmallVec::from([a])),
                },
            ],
            ClauseSource::Inference {
                rule: "input",
                parents: vec![].into(),
            },
        );
        let fv = FeatureVector::from_id_clause(&query, &bank);
        assert!(
            index
                .subsumption_resolution_candidates_for(&query, &fv)
                .contains(&ClauseId(1))
        );

        index
            .remove(ClauseId(1), &bank)
            .expect("remove indexed clause");
        assert!(
            index
                .subsumption_resolution_candidates_for(&query, &fv)
                .is_empty()
        );
    }

    #[test]
    fn replacement_id_updates_predicate_postings() {
        let mut index = LiteralIndex::new();
        let mut bank = TermBank::new();
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let a = bank.intern_app(syms.intern("a"), smallvec::SmallVec::from([]));
        let make = |symbol| {
            IdClause::new(
                ClauseId(1),
                vec![IdLiteral {
                    positive: true,
                    atom: IdAtom::Pred(symbol, smallvec::SmallVec::from([a])),
                }],
                ClauseSource::Inference {
                    rule: "input",
                    parents: vec![].into(),
                },
            )
        };
        index.insert(make(p), &bank);
        index.insert(make(q), &bank);

        let p_query = make(p);
        let p_fv = FeatureVector::from_id_clause(&p_query, &bank);
        assert!(
            !index
                .subsumption_resolution_candidates_for(&p_query, &p_fv)
                .contains(&ClauseId(1))
        );
        let q_query = make(q);
        let q_fv = FeatureVector::from_id_clause(&q_query, &bank);
        assert!(
            index
                .subsumption_resolution_candidates_for(&q_query, &q_fv)
                .contains(&ClauseId(1))
        );
    }
}
