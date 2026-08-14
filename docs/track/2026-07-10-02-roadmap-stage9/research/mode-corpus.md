# Mode Corpus — S2 Oracle Input

Committed call-site examples for conservative mode inference (S2). Each entry: `%%CLASS proven-bound | possibly-bound | unknown`; `%%GOAL` is the analyzed call; `%%ARGS` lists expected per-argument classification (`in` / `out` / `unknown`).

%%ID mode-proven-bound-1
%%CLASS proven-bound
%%GOAL edge(X, knows, bob)
%%ARGS in,unknown,in
%%END

%%ID mode-possibly-bound-1
%%CLASS possibly-bound
%%GOAL edge(X, knows, bob)
%%ARGS unknown,unknown,in
%%END

%%ID mode-unknown-1
%%CLASS unknown
%%GOAL edge(X, Y, Z)
%%ARGS unknown,unknown,unknown
%%END

%%ID mode-constant-1
%%CLASS proven-bound
%%GOAL property(alice, name, Name)
%%ARGS in,in,out
%%END
