# Negation Corpus — S1 Oracle Input

Committed examples for stratified negation (S1). Each entry uses the block grammar parsed by `crates/zlf-query/tests/corpus_parse.rs`. `%%CLASS accept|reject`; `%%TABLED <p/arity,...>` marks tabled predicates; `%%EXPECT n` is the expected row count of the query that follows it.

%%ID neg-accept-1
%%CLASS accept
%%RULES
p(X) :- \+ q(X).
q(a).
%%QUERIES
?- p(a).
%%EXPECT 0
?- p(b).
%%EXPECT 1
%%END

%%ID neg-reject-direct
%%CLASS reject
%%RULES
p :- \+ p.
%%END

%%ID neg-reject-mutual
%%CLASS reject
%%RULES
p :- \+ q.
q :- p.
%%END

%%ID neg-tabled
%%CLASS accept
%%TABLED q/1
%%RULES
p(X) :- \+ q(X).
q(a).
%%QUERIES
?- p(a).
%%EXPECT 0
?- p(b).
%%EXPECT 1
%%END

%%ID neg-meta-call
%%CLASS accept
%%RULES
p(X) :- call(\+ q(X)).
q(a).
%%QUERIES
?- p(b).
%%EXPECT 1
%%END

%%ID neg-meta-nonground
%%CLASS reject
%%RULES
p(X) :- call(X).
%%END

%%ID neg-double
%%CLASS accept
%%RULES
p(X) :- \+ \+ q(X).
q(a).
%%QUERIES
?- p(a).
%%EXPECT 1
%%END

%%ID neg-external
%%CLASS accept
%%RULES
p(X) :- \+ node(X).
node(a).
%%QUERIES
?- p(a).
%%EXPECT 0
?- p(b).
%%EXPECT 1
%%END
