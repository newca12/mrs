//! Formal verification pilot for Long-Term Formal Core Recommendation:
//! Soundness of Cone-Gated DAG Validation without 100% Root-Closure Requirement.
//!
//! This module formally proves the semantic soundness theorem:
//! 1. Formal specification of a ProofDag and its backward reachability cone.
//! 2. Well-formedness of the reachability cone: root is empty, and parents of reachable nodes are reachable.
//! 3. Inductive entailment lemma: all nodes marked reachable in the cone are valid in any model of the input clauses.
//! 4. The Cone-Gated Soundness Theorem: if a supplied cone is backward-closed
//!    and all nodes in it are locally validated, the cone has no model of its
//!    input leaves, regardless of unreferenced dead nodes outside the cone.
//!
//! This abstract pilot does not prove construction of a cone from Rust/TPTP
//! data, host remapping, or correspondence to the production decoded IR.

use vstd::prelude::*;

verus! {

pub struct Term {
    pub id: u64,
}

pub struct Clause {
    pub literals: Seq<u64>,
}

pub enum NodeKind {
    Input(usize),
    Inference,
}

pub struct Node {
    pub clause: Clause,
    pub parents: Seq<usize>,
    pub kind: NodeKind,
}

pub struct Dag {
    pub input_clauses: Seq<Clause>,
    pub nodes: Seq<Node>,
    pub root: usize,
}

/// Abstract semantic interpretation over domain `D`.
#[verifier::reject_recursive_types(D)]
pub struct Interpretation<D> {
    pub domain: ISet<D>,
    pub clause_valid: spec_fn(Clause) -> bool,
}

/// The root clause is empty (a contradiction).
pub open spec fn dag_proves_empty(dag: Dag) -> bool {
    dag.root < dag.nodes.len() && dag.nodes[dag.root as int].clause.literals.len() == 0
}

/// The reachability cone is well-formed:
/// - The root empty clause is in the cone.
/// - The cone is backward-closed under parent references: if a node is in the cone,
///   all of its parents are in the cone and topologically precede it.
pub open spec fn cone_well_formed(dag: Dag, in_cone: Seq<bool>) -> bool {
    &&& in_cone.len() == dag.nodes.len()
    &&& dag.root < dag.nodes.len()
    &&& in_cone[dag.root as int]
    &&& forall|i: int| 0 <= i < dag.nodes.len() && in_cone[i] ==> {
        forall|j: int| 0 <= j < dag.nodes[i].parents.len() ==> {
            let p = #[trigger] dag.nodes[i].parents[j];
            0 <= p < i && in_cone[p as int]
        }
    }
}

/// An inference step is locally sound under interpretation `interp`:
/// if all parents are valid, the conclusion is valid.
pub open spec fn local_step_sound<D>(node: Node, nodes: Seq<Node>, interp: Interpretation<D>) -> bool {
    (forall|j: int| 0 <= j < node.parents.len() ==> (interp.clause_valid)(nodes[node.parents[j] as int].clause))
        ==> (interp.clause_valid)(node.clause)
}

/// A node in the DAG is locally validated:
/// - If it is an input leaf, its literal sequence is exactly one input clause.
/// - If it is an inference, it is sound with respect to its parents.
pub open spec fn node_validated<D>(dag: Dag, i: int, interp: Interpretation<D>) -> bool {
    match dag.nodes[i].kind {
        NodeKind::Input(idx) => {
            idx < dag.input_clauses.len()
                && dag.nodes[i].clause.literals
                    =~= dag.input_clauses[idx as int].literals
                && (interp.clause_valid)(dag.input_clauses[idx as int])
                && (interp.clause_valid)(dag.nodes[i].clause)
        },
        NodeKind::Inference => local_step_sound(dag.nodes[i], dag.nodes, interp),
    }
}

/// Inductive Lemma: For any index `k`, all nodes in the cone up to `k` are valid in any model of the inputs.
pub proof fn lemma_cone_nodes_valid<D>(
    dag: Dag,
    in_cone: Seq<bool>,
    interp: Interpretation<D>,
    k: int,
)
    requires
        cone_well_formed(dag, in_cone),
        0 <= k <= dag.nodes.len(),
        forall|i: int| 0 <= i < dag.nodes.len() && in_cone[i] ==> node_validated(dag, i, interp),
        // Empty clause is false in any interpretation
        (interp.clause_valid)(Clause { literals: Seq::empty() }) == false,
    ensures
        forall|i: int| 0 <= i < k && in_cone[i] ==> (interp.clause_valid)(dag.nodes[i].clause),
    decreases k
{
    if k == 0 {
    } else {
        lemma_cone_nodes_valid(dag, in_cone, interp, k - 1);
        let idx = k - 1;
        if in_cone[idx] {
            assert(node_validated(dag, idx, interp));
            match dag.nodes[idx].kind {
                NodeKind::Input(input_idx) => {
                    assert((interp.clause_valid)(dag.nodes[idx].clause));
                },
                NodeKind::Inference => {
                    assert(forall|j: int| 0 <= j < dag.nodes[idx].parents.len() ==> {
                        let p = #[trigger] dag.nodes[idx].parents[j];
                        0 <= p < idx && in_cone[p as int]
                    });
                    assert(forall|j: int| 0 <= j < dag.nodes[idx].parents.len() ==> {
                        let p = #[trigger] dag.nodes[idx].parents[j];
                        (interp.clause_valid)(dag.nodes[p as int].clause)
                    });
                    assert((interp.clause_valid)(dag.nodes[idx].clause));
                },
            }
        }
    }
}

/// The Fundamental Soundness Theorem of Cone-Gated DAG Validation:
/// If all nodes in the reachability cone of the empty clause are locally valid,
/// then the input clauses have NO model (they are unsatisfiable).
///
/// Unreferenced dead nodes outside the cone have ZERO impact on the soundness of the refutation.
pub proof fn theorem_validated_cone_has_no_model<D>(
    dag: Dag,
    in_cone: Seq<bool>,
    interp: Interpretation<D>,
)
    requires
        dag_proves_empty(dag),
        cone_well_formed(dag, in_cone),
        // Only nodes in the cone are required to be validated!
        forall|i: int| 0 <= i < dag.nodes.len() && in_cone[i] ==> node_validated(dag, i, interp),
        (interp.clause_valid)(Clause { literals: Seq::empty() }) == false,
    ensures
        false
{
    lemma_cone_nodes_valid(dag, in_cone, interp, dag.nodes.len() as int);
    assert(in_cone[dag.root as int]);
    assert(0 <= dag.root < dag.nodes.len());
    assert((interp.clause_valid)(dag.nodes[dag.root as int].clause));
    assert(dag.nodes[dag.root as int].clause.literals =~= Seq::empty());
}

fn main() {}

} // verus!
