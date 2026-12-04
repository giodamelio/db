# Bugs and issues in this fork

These turned up while keeping SHACL shapes in one named graph validating data
in another, and while making access policy carry per-key auth for
[cthulhu](https://github.com/giodamelio/cthulhu). Commits are named by title,
because rebasing onto upstream changes their hashes.

This line is rebased onto upstream v5.0.1. The previous line sat on 4.2.1
(`ffeeec55`) and carried more; what became of each of its commits is under
"Dropped in the v5 rebase".

Most of the graph bugs share a root cause: Fluree numbers graphs in two spaces.

- **Transaction-local ids** are assigned fresh per transaction, from
  `FIRST_USER_GRAPH_ID` (3), in parse order.
- **Ledger ids** come from `GraphRegistry`, which keys the staged overlay,
  novelty, and every per-graph index partition. `GraphDbRef` takes one of these.

Reading per-graph data with the wrong id returns **another graph's data**,
never an error. A ledger with a single named graph never reproduces any of it.

## Fixed in this fork, not upstream

- **Publishing an index renumbered the graph registry.**
  - What happened: graphs registered since the index were carried forward by
    IRI through `apply_delta`, which sorts them. That reordered ids handed out
    one per commit. Novelty is keyed by graph id, so rows were read back as
    another graph's, misfiled rather than lost.
  - Fix: `merge_preserving_ids` carries the ids, and the indexer's
    `apply_graph_delta` numbers graphs in the registry's order. It goes
    through `graph_dict_id_or_insert`, so another ledger's config graph IRI
    takes the config graph's id as `apply_delta` gives it, rather than the
    next one. *fix(ledger): keep graph ids when an index reseeds the registry*.
  - Not covered: `CommitResolver::resolve_blob` applies no graph delta. It has
    no caller outside tests.

- **A BM25 indexing query could not index a named graph.**
  - What happened: `execute_bm25_indexing_query` builds its view on graph 0,
    hard-coded, so a graph selector in the indexing query matched nothing.
    Upstream now lets a `["graph", …]` pattern in the `where` choose
    documents from a named graph, but the select still crawls their
    properties on graph 0 (`to_jsonld_async(ledger.as_graph_db_ref(0))`), so
    a document's text held in the named graph never reaches the index.
  - Fix: the graph named in the query's `from` is resolved with
    `existing_graph_id` at the ledger's `t`. A graph that does not exist yet,
    or was dropped, indexes nothing rather than falling back to the default
    graph. *fix(bm25): honour a graph selector on an indexing query*.

- **A read-side policy condition read the default graph.**
  - What happened: the enforcer built its condition executor without the
    flake's graph id, while the write path passed it. Every `f:query` over
    named-graph data consulted graph 0.
  - Fix: *fix(query): read a policy condition from its flake's named graph*.
  - Tests: `it_policy_named_graphs::policy_condition_reads_the_named_graph_of_its_flake`.

## Fixed upstream; this fork's regression test kept

Each of these was fixed here first and fixed upstream independently. The fork's
fix was dropped in a rebase; its test stays as evidence that upstream's fix
covers the case.

- **SHACL validated focus nodes against the wrong graph.** Writes to a ledger's
  second named graph were accepted with shapes present. Failed **open**.
  Tests: `it_shapes_named_focus_graph`.

- **`f:enforceUnique` scanned the wrong graph.** It missed real duplicates,
  including within one transaction, and could invent one from an unrelated
  subject. Tests: `it_unique_second_named_graph`.

- **Merging a branch that created a named graph failed, and two named graphs
  collapsed into one.** Tests: `it_merge_graph_delta_collision`.

- **A class rule could be judged against another ledger's classes, and a
  cache miss read as "no classes".** Upstream keys class lookups on the state
  a read sees (graph, `t`, index root, overlay content version), which no two
  ledgers share, and the enforcer resolves every subject it judges. Tests in
  `fluree-db-query`'s `policy::enforcer`:
  - `a_class_deny_applies_when_nothing_populated_the_cache`
  - `a_subject_cached_from_one_ledger_does_not_answer_for_another`
  - `a_class_grant_in_one_ledger_does_not_reach_another`

## Dropped in the v5 rebase

- *indexer: accept f:message and f:author as system txn-meta*: upstream's
  `fluree_vocab::txn_meta::may_hold` admits every txn-meta name of the Fluree
  namespace.
- *fix(transact): route unmatched typed literals through the canonical
  coercer*: upstream sends every typed literal through `coerce_string_value`,
  and refuses an ill-typed one where this fork stored it as a string.
- *fix(query): honour the graph selector on a history range*: upstream refuses
  a graph on a history range on purpose ("a history range reads a whole
  ledger"). A caller that needs one graph's history builds
  `DataSetDb::single(<view of that graph>).with_history_range(from, to)` and
  runs it with `query_dataset`, which reaches the same code path.
- *fix(shacl): resolve a value node against the graph that describes it*:
  upstream's `f:additionalDataSource` on `f:shaclDefaults` names graphs every
  constraint reads alongside the validated one. It reads their union, where
  this fork let the focus graph win.
- The test `a_subject_with_no_classes_is_cached_as_having_none`: upstream
  deliberately does not cache an untyped subject from the batch path.
- `derive_graph_routing` may fabricate a colliding graph id (listed as
  outstanding): upstream now takes the ids from the registry's
  `provisional_ids` and refuses a graph it cannot place.

## Issues

- **Use `cargo nextest run`, not `cargo test`.**
  `it_sync_graph::whole_graph_scan_backstop_fails_loud_before_materializing`
  sets `FLUREE_MAX_GRAPH_SCAN_FLAKES=2` and relies on nextest's
  process-per-test isolation; under `cargo test` the variable leaks into other
  tests in the same binary.

- **`it_exists_semijoin_correlation` does not compile under rustc 1.98.** The
  compiler reports that queries overflow the depth limit. `rust-toolchain.toml`
  pins 1.97.0, which a nix devShell does not honour. Build the test groups you
  need rather than every target.

- **`--all-features` tests do not fit on a machine with about 50 GB free.**
  `cargo check --workspace --all-features --all-targets` is the cheap way to
  get compile coverage.
