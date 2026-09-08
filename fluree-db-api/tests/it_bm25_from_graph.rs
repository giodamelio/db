//! A BM25 index whose indexing query names a graph in its `from`: the documents
//! and every property its select reads live in that graph, so the index has to
//! read it there rather than in the default graph.

use fluree_db_api::{Bm25CreateConfig, Fluree, FlureeBuilder};
use serde_json::{json, Value as JsonValue};

const GRAPH: &str = "http://example.org/data";

async fn update(fluree: &Fluree, ledger_id: &str, sparql: &str) {
    fluree
        .graph(ledger_id)
        .transact()
        .sparql_update(&format!("PREFIX ex: <http://example.org/> {sparql}"))
        .commit()
        .await
        .unwrap_or_else(|e| panic!("{sparql}: {e}"));
}

fn from_graph(ledger_id: &str, graph: &str) -> JsonValue {
    json!({
        "@context": {"ex": "http://example.org/"},
        "from": {"@id": ledger_id, "graph": graph},
        "where": [{"@id": "?x", "@type": "ex:Doc", "ex:title": "?title"}],
        "select": {"?x": ["@id", "ex:title"]}
    })
}

async fn docs(fluree: &Fluree, ledger_id: &str, name: &str, query: JsonValue) -> Vec<String> {
    let id = fluree
        .create_full_text_index(Bm25CreateConfig::new(name, ledger_id, query))
        .await
        .expect("create index")
        .graph_source_id;
    let index = fluree.load_bm25_index(&id).await.expect("load index");
    let mut docs: Vec<String> = index
        .iter_doc_keys()
        .map(|key| {
            key.subject_iri
                .trim_start_matches("http://example.org/")
                .trim_start_matches("ex:")
                .to_string()
        })
        .collect();
    docs.sort();
    docs
}

/// Everything about a document is in a named graph and nothing is in the
/// default one. Read on graph 0, as the indexing query once always was, the
/// index came back empty — no error, and every search answered nothing.
#[tokio::test]
async fn an_indexing_query_reads_the_graph_its_from_names() {
    let fluree = FlureeBuilder::memory().build_memory();
    let ledger_id = "bm25-from/named:main";
    fluree
        .create_ledger(ledger_id)
        .await
        .expect("create ledger");
    update(
        &fluree,
        ledger_id,
        &format!(
            "INSERT DATA {{ GRAPH <{GRAPH}> {{ ex:a a ex:Doc ; ex:title \"a report\" . }} \
             ex:b a ex:Doc ; ex:title \"b report\" . }}"
        ),
    )
    .await;

    assert_eq!(
        docs(
            &fluree,
            ledger_id,
            "from-named",
            from_graph(ledger_id, GRAPH)
        )
        .await,
        ["a"],
        "the named graph's document, and not the default graph's"
    );
}

/// A graph nothing has been written to yet is not in the registry. The index
/// is built empty rather than failing, and rather than reading the default
/// graph in its place, which is a different corpus.
#[tokio::test]
async fn an_indexing_query_over_a_graph_not_yet_written_indexes_nothing() {
    let fluree = FlureeBuilder::memory().build_memory();
    let ledger_id = "bm25-from/absent:main";
    fluree
        .create_ledger(ledger_id)
        .await
        .expect("create ledger");
    update(
        &fluree,
        ledger_id,
        "INSERT DATA { ex:b a ex:Doc ; ex:title \"b report\" . }",
    )
    .await;

    assert!(
        docs(
            &fluree,
            ledger_id,
            "from-absent",
            from_graph(ledger_id, GRAPH)
        )
        .await
        .is_empty(),
        "the default graph's document was indexed in place of the absent graph"
    );
}
