cnf(p6, axiom, (is_a_theorem(or(not(or(not(X1),X2)),or(X3,or(X4,X2))))|~is_a_theorem(or(not(or(not(X2),X5)),or(X3,or(X1,X4)))))).
cnf(p23, axiom, (is_a_theorem(or(not(or(not(X1),X2)),or(or(X3,X2),or(not(X2),or(or(or(not(X4),X5),X4),X6))))))).
cnf(goal, negated_conjecture, (~is_a_theorem(or(not(or(not(not(X1)),X2)),or(or(X3,X1),or(or(or(or(not(X4),X5),X4),X6),X2)))))).
