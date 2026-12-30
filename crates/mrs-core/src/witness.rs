//! Typed proof witnesses and stable proof arena.
//!
//! Provides first-class, explicit inference justification witnesses replacing
//! lossy string-and-parent-pointer annotations.

use smallvec::SmallVec;

use crate::HashMap;
use crate::allocator::{ArenaVec, new_arena_vec};
use crate::clause::ClauseId;
use crate::formula::Formula;
use crate::subst::Substitution;
use crate::symbol::SymbolId;
use crate::term::VarId;

/// A stable identifier for a proof node within one search's proof arena.
///
/// The numeric value is the originating `ClauseId`, not a vector offset.
/// Search removes clauses from indexes but must never reuse their IDs for a
/// different derivation. The arena retains the first registered derivation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProofNodeId(pub u64);

impl std::fmt::Display for ProofNodeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "p{}", self.0)
    }
}

/// Typed witness data explaining the exact justification of an inference step.
#[derive(Clone, Debug, PartialEq)]
pub enum ProofWitness {
    /// Input premise from the problem file.
    Input { name: String, role: String },
    /// Classical binary resolution.
    Resolution {
        parent_left: ProofNodeId,
        parent_right: ProofNodeId,
        lit_idx_left: usize,
        lit_idx_right: usize,
        renaming_offset: VarId,
        unifier: Option<Substitution>,
    },
    /// Positive or negative literal factoring.
    Factoring {
        parent: ProofNodeId,
        retained_lit_idx: usize,
        removed_lit_idx: usize,
        unifier: Option<Substitution>,
    },
    /// Equality resolution: elimination of `t != t`.
    EqualityResolution {
        parent: ProofNodeId,
        lit_idx: usize,
        unifier: Option<Substitution>,
    },
    /// Equality factoring on an equality literal.
    EqualityFactoring {
        parent: ProofNodeId,
        equality_lit_idx: usize,
        other_lit_idx: usize,
        unifier: Option<Substitution>,
    },
    /// Subsumption resolution (backward or forward simplification).
    SubsumptionResolution {
        target: ProofNodeId,
        subsumer: ProofNodeId,
        deleted_lit_idx: usize,
    },
    /// Condensation of duplicate / redundant literals via matching.
    Condensation {
        parent: ProofNodeId,
        retained_indices: Vec<usize>,
    },
    /// First-order superposition (paramodulation).
    Superposition {
        lhs_parent: ProofNodeId,
        rhs_parent: ProofNodeId,
        lhs_lit_idx: usize,
        rhs_lit_idx: usize,
        term_path: Vec<usize>,
        orientation_left: bool,
        unifier: Option<Substitution>,
        /// Exact AC/associative match, present only when the inference was
        /// produced by a theory-aware matcher (whole-subterm AC unification,
        /// AC subset matching, or ordered associative segment matching).
        /// Syntactic superposition leaves this `None`: the kernel re-derives
        /// those steps deterministically, whereas AC replay otherwise has to
        /// search a budgeted permutation/segment space.
        ac_match: Option<AcMatchWitness>,
    },
    /// Multi-step demodulation (deterministic unit rewriting).
    Demodulation {
        target: ProofNodeId,
        rule_parents: Vec<ProofNodeId>,
        steps: Vec<DemodStepWitness>,
    },
    /// Associative-commutative (AC) normalization.
    AcNormalization {
        parent: ProofNodeId,
        ac_symbols: Vec<SymbolId>,
        source_axioms: Vec<ProofNodeId>,
    },
    /// CNF clausification transformation.
    Cnf {
        source_formula: Option<Box<Formula>>,
        source_parents: Vec<ProofNodeId>,
    },
    /// Definitional introduction of fresh symbol.
    Definition {
        symbol: SymbolId,
        defining_formula: Option<Box<Formula>>,
    },
    /// Skolemization step introducing a fresh function or constant symbol.
    Skolemization {
        symbol: SymbolId,
        existential_var: VarId,
        universal_vars: Vec<VarId>,
        parent: Option<ProofNodeId>,
    },
    /// AVATAR propositional branch or split refutation.
    Avatar {
        split_parent: Option<ProofNodeId>,
        branch_roots: Vec<ProofNodeId>,
        context: Vec<u32>,
    },
    /// Cross-strategy lemma exchange.
    SharedLemma {
        original_node: ProofNodeId,
        symbol_mapping: Vec<SymbolId>,
    },
    /// Fallback or legacy inference with rule name and parents.
    Legacy {
        rule: &'static str,
        parents: SmallVec<ProofNodeId, 2>,
    },
}

impl ProofWitness {
    /// Visit every proof-node reference, including references inside rewrite
    /// traces. Used when importing a derivation into another worker's ID space.
    pub fn map_parent_ids(&mut self, mut map: impl FnMut(ProofNodeId) -> ProofNodeId) {
        let mut apply = |id: &mut ProofNodeId| *id = map(*id);
        match self {
            Self::Input { .. } | Self::Definition { .. } => {}
            Self::Resolution {
                parent_left,
                parent_right,
                ..
            } => {
                apply(parent_left);
                apply(parent_right);
            }
            Self::Factoring { parent, .. }
            | Self::EqualityResolution { parent, .. }
            | Self::EqualityFactoring { parent, .. }
            | Self::Condensation { parent, .. } => apply(parent),
            Self::SubsumptionResolution {
                target, subsumer, ..
            } => {
                apply(target);
                apply(subsumer);
            }
            Self::Superposition {
                lhs_parent,
                rhs_parent,
                ..
            } => {
                apply(lhs_parent);
                apply(rhs_parent);
            }
            Self::Demodulation {
                target,
                rule_parents,
                steps,
            } => {
                apply(target);
                for parent in rule_parents {
                    apply(parent);
                }
                for step in steps {
                    apply(&mut step.rule_parent);
                }
            }
            Self::AcNormalization {
                parent,
                source_axioms,
                ..
            } => {
                apply(parent);
                for axiom in source_axioms {
                    apply(axiom);
                }
            }
            Self::Cnf { source_parents, .. } => {
                for parent in source_parents {
                    apply(parent);
                }
            }
            Self::Legacy { parents, .. } => {
                for parent in parents {
                    apply(parent);
                }
            }
            Self::Skolemization { parent, .. } => {
                if let Some(parent) = parent {
                    apply(parent);
                }
            }
            Self::Avatar {
                split_parent,
                branch_roots,
                ..
            } => {
                if let Some(parent) = split_parent {
                    apply(parent);
                }
                for root in branch_roots {
                    apply(root);
                }
            }
            Self::SharedLemma { original_node, .. } => apply(original_node),
        }
    }

    /// Referenced IDs, including duplicate uses of an equality in a trace.
    pub fn parent_ids(&self) -> Vec<ProofNodeId> {
        match self {
            Self::Input { .. } | Self::Definition { .. } => Vec::new(),
            Self::Resolution {
                parent_left,
                parent_right,
                ..
            } => vec![*parent_left, *parent_right],
            Self::Factoring { parent, .. }
            | Self::EqualityResolution { parent, .. }
            | Self::EqualityFactoring { parent, .. }
            | Self::Condensation { parent, .. } => vec![*parent],
            Self::SubsumptionResolution {
                target, subsumer, ..
            } => vec![*target, *subsumer],
            Self::Superposition {
                lhs_parent,
                rhs_parent,
                ..
            } => vec![*lhs_parent, *rhs_parent],
            Self::Demodulation {
                target,
                rule_parents,
                steps,
            } => std::iter::once(*target)
                .chain(rule_parents.iter().copied())
                .chain(steps.iter().map(|step| step.rule_parent))
                .collect(),
            Self::AcNormalization {
                parent,
                source_axioms,
                ..
            } => std::iter::once(*parent)
                .chain(source_axioms.iter().copied())
                .collect(),
            Self::Cnf { source_parents, .. } => source_parents.clone(),
            Self::Legacy { parents, .. } => parents.to_vec(),
            Self::Skolemization { parent, .. } => parent.iter().copied().collect(),
            Self::Avatar {
                split_parent,
                branch_roots,
                ..
            } => split_parent
                .iter()
                .copied()
                .chain(branch_roots.iter().copied())
                .collect(),
            Self::SharedLemma { original_node, .. } => vec![*original_node],
        }
    }
}

/// Shape of a theory-aware (AC/associative) superposition match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcMatchKind {
    /// `σ(from) ≡ subterm` modulo the cited AC axioms (whole subterm).
    Whole,
    /// `σ(from) ≡ f(consumed operands)` for a non-empty sub-multiset of the
    /// target subterm's flattened AC operands; requires commutativity.
    Subset,
    /// `σ(from) ≡ f(consumed operands)` where the consumed operands form a
    /// contiguous segment; justified by associativity alone.
    AssocSegment,
}

/// Exact operand matching and substitution used by one AC/associative
/// superposition step.
///
/// This is evidence, not trust: a verifier recomputes the resolvent from the
/// cited parents, `substitution`, and `consumed`, and accepts only when the
/// recomputation reproduces the recorded conclusion. Recording the match
/// lets replay be deterministic instead of re-running the producer's
/// budgeted permutation/segment search, which is what turned valid FEQ/UEQ
/// steps into `Unknown` once the search budget ran out.
#[derive(Clone, Debug, PartialEq)]
pub struct AcMatchWitness {
    pub kind: AcMatchKind,
    /// Full path to the rewritten subterm: an argument index for a predicate
    /// atom, `0`/`1` for the left/right side of an equality atom, followed by
    /// the subterm path inside that argument.
    pub term_path: Vec<usize>,
    /// Indices into the flattened target-subterm operand list that the match
    /// consumed, in ascending order. Empty for [`AcMatchKind::Whole`].
    pub consumed: Vec<usize>,
    /// The substitution σ the producer's matcher found, in the
    /// standardized-apart frame (equation variables as in the equation
    /// parent, target variables shifted by the producer's renaming offset).
    pub substitution: Substitution,
}

/// Witness for a single demodulation rewrite step.
#[derive(Clone, Debug, PartialEq)]
pub struct DemodStepWitness {
    pub rule_parent: ProofNodeId,
    pub lit_idx: usize,
    pub term_path: Vec<usize>,
    pub substitution: Option<Substitution>,
}

/// A node in the append-only proof arena.
#[derive(Clone, Debug, PartialEq)]
pub struct ProofNode {
    pub id: ProofNodeId,
    pub clause_id: ClauseId,
    pub witness: ProofWitness,
    pub parents: SmallVec<ProofNodeId, 2>,
}

/// An append-only proof arena that preserves the entire derivation history
/// independently of given-clause loop index pruning or deletion.
#[derive(Clone, Debug, PartialEq)]
pub struct ProofArena {
    nodes: ArenaVec<ProofNode>,
    clause_to_position: HashMap<ClauseId, usize>,
}

impl Default for ProofArena {
    fn default() -> Self {
        Self {
            nodes: new_arena_vec(),
            clause_to_position: HashMap::default(),
        }
    }
}

impl ProofArena {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn alloc(
        &mut self,
        clause_id: ClauseId,
        witness: ProofWitness,
        parents: SmallVec<ProofNodeId, 2>,
    ) -> ProofNodeId {
        let id = ProofNodeId(clause_id.0);
        if self.clause_to_position.contains_key(&clause_id) {
            return id;
        }
        let node = ProofNode {
            id,
            clause_id,
            witness,
            parents,
        };
        self.clause_to_position.insert(clause_id, self.nodes.len());
        self.nodes.push(node);
        id
    }

    pub fn get(&self, id: ProofNodeId) -> Option<&ProofNode> {
        self.clause_to_position
            .get(&ClauseId(id.0))
            .and_then(|&position| self.nodes.get(position))
    }

    pub fn node_for_clause(&self, clause_id: ClauseId) -> Option<ProofNodeId> {
        self.clause_to_position
            .contains_key(&clause_id)
            .then_some(ProofNodeId(clause_id.0))
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn nodes(&self) -> &[ProofNode] {
        &self.nodes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remapping_covers_nested_rewrite_references() {
        let mut witness = ProofWitness::Demodulation {
            target: ProofNodeId(10),
            rule_parents: vec![ProofNodeId(20)],
            steps: vec![DemodStepWitness {
                rule_parent: ProofNodeId(20),
                lit_idx: 0,
                term_path: vec![1],
                substitution: None,
            }],
        };
        witness.map_parent_ids(|id| ProofNodeId(id.0 + 100));
        assert_eq!(
            witness.parent_ids(),
            vec![ProofNodeId(110), ProofNodeId(120), ProofNodeId(120)]
        );
    }

    #[test]
    fn sparse_ids_and_forward_references_survive_registration_order() {
        let mut arena = ProofArena::new();
        let child = arena.alloc(
            ClauseId(7),
            ProofWitness::Legacy {
                rule: "copy",
                parents: smallvec::SmallVec::from([ProofNodeId(900)]),
            },
            smallvec::SmallVec::from([ProofNodeId(900)]),
        );
        let parent = arena.alloc(
            ClauseId(900),
            ProofWitness::Input {
                name: "axiom".into(),
                role: "axiom".into(),
            },
            SmallVec::new(),
        );
        assert_eq!(child, ProofNodeId(7));
        assert_eq!(parent, ProofNodeId(900));
        assert_eq!(arena.get(child).unwrap().parents[0], parent);
        assert_eq!(arena.get(parent).unwrap().clause_id, ClauseId(900));
        assert!(arena.get(ProofNodeId(0)).is_none());
        arena.alloc(
            ClauseId(900),
            ProofWitness::Legacy {
                rule: "forged",
                parents: SmallVec::new(),
            },
            SmallVec::new(),
        );
        assert_eq!(arena.len(), 2);
        assert!(matches!(
            arena.get(parent).unwrap().witness,
            ProofWitness::Input { .. }
        ));
    }

    #[test]
    fn test_proof_arena_allocation_and_lookup() {
        let mut arena = ProofArena::new();
        assert!(arena.is_empty());

        let id0 = arena.alloc(
            ClauseId(10),
            ProofWitness::Input {
                name: "c1".to_string(),
                role: "axiom".to_string(),
            },
            smallvec::SmallVec::new(),
        );
        let id1 = arena.alloc(
            ClauseId(11),
            ProofWitness::Input {
                name: "c2".to_string(),
                role: "axiom".to_string(),
            },
            smallvec::SmallVec::new(),
        );

        let id2 = arena.alloc(
            ClauseId(12),
            ProofWitness::Resolution {
                parent_left: id0,
                parent_right: id1,
                lit_idx_left: 0,
                lit_idx_right: 0,
                renaming_offset: 0,
                unifier: None,
            },
            smallvec::SmallVec::from([id0, id1]),
        );

        assert_eq!(arena.len(), 3);
        assert_eq!(arena.node_for_clause(ClauseId(10)), Some(id0));
        assert_eq!(arena.node_for_clause(ClauseId(11)), Some(id1));
        assert_eq!(arena.node_for_clause(ClauseId(12)), Some(id2));

        let node2 = arena.get(id2).expect("node2 exists");
        assert_eq!(node2.clause_id, ClauseId(12));
        assert_eq!(node2.parents.as_slice(), &[id0, id1]);
        match &node2.witness {
            ProofWitness::Resolution {
                parent_left,
                parent_right,
                lit_idx_left,
                lit_idx_right,
                ..
            } => {
                assert_eq!(*parent_left, id0);
                assert_eq!(*parent_right, id1);
                assert_eq!(*lit_idx_left, 0);
                assert_eq!(*lit_idx_right, 0);
            }
            other => panic!("expected Resolution witness, got {:?}", other),
        }
    }
}
