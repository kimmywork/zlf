use zlf_config::ZlfConfig;
use zlf_core::{Edge, Node};
use zlf_query::ZlfDatabase;

use crate::embed_commands::{handle_config, handle_embed};
use crate::io_data::{export_json, import_json};
use crate::mutation_commands::handle_mutation;
use crate::protocol::{Request, Response};
use crate::state::{database_options, ensure_db, AppState};
use crate::values::json_to_properties;

#[allow(clippy::too_many_lines)]
pub(crate) async fn handle_request(request: Request, state: &AppState) -> Response {
    let config = ZlfConfig::load();

    match request {
        Request::CodeInit { .. }
        | Request::CodeIndex { .. }
        | Request::CodeSync { .. }
        | Request::CodeQuery { .. } => {
            let db_path = config.db_path.clone();
            if let Some(response) =
                crate::code_handler::handle_code_request(&request, &db_path).await
            {
                response
            } else {
                Response::Error {
                    code: "UNKNOWN_REQUEST".into(),
                    message: "unhandled code request".into(),
                }
            }
        }
        request if request.is_extended() => handle_mutation(request, &config.db_path, state).await,
        Request::Init { path } => {
            let path = path.unwrap_or_else(|| config.db_path.clone());
            let db_path = std::path::Path::new(&path);

            if db_path.exists() {
                return Response::Error {
                    code: "INIT_FAILED".to_string(),
                    message: format!("Database already exists: {}", path),
                };
            }

            match std::fs::create_dir_all(db_path) {
                Ok(_) => match ZlfDatabase::open_with_options(db_path, database_options(&config)) {
                    Ok(_) => Response::Success {
                        data: serde_json::json!({ "path": path }),
                    },
                    Err(e) => Response::Error {
                        code: "INIT_FAILED".to_string(),
                        message: e.to_string(),
                    },
                },
                Err(e) => Response::Error {
                    code: "INIT_FAILED".to_string(),
                    message: e.to_string(),
                },
            }
        }
        Request::AddNode {
            path,
            labels,
            properties,
        } => {
            let path = path.unwrap_or_else(|| config.db_path.clone());
            match ensure_db(state, &path).await {
                Ok(db) => {
                    let props = json_to_properties(properties);
                    let node = Node::new(labels, props);
                    match db.add_node(node) {
                        Ok(node) => Response::Success {
                            data: serde_json::to_value(node).unwrap(),
                        },
                        Err(e) => Response::Error {
                            code: "ADD_NODE_FAILED".to_string(),
                            message: e.to_string(),
                        },
                    }
                }
                Err(e) => Response::Error {
                    code: "DB_OPEN_FAILED".to_string(),
                    message: e,
                },
            }
        }
        Request::GetNode { path, id } => {
            let path = path.unwrap_or_else(|| config.db_path.clone());
            match ensure_db(state, &path).await {
                Ok(db) => match db.get_node(&id) {
                    Ok(Some(node)) => Response::Success {
                        data: serde_json::to_value(node).unwrap(),
                    },
                    Ok(None) => Response::Error {
                        code: "NODE_NOT_FOUND".to_string(),
                        message: format!("Node {} not found", id),
                    },
                    Err(e) => Response::Error {
                        code: "GET_NODE_FAILED".to_string(),
                        message: e.to_string(),
                    },
                },
                Err(e) => Response::Error {
                    code: "DB_OPEN_FAILED".to_string(),
                    message: e,
                },
            }
        }
        Request::AddEdge {
            path,
            edge_type,
            source,
            target,
            properties,
        } => {
            let path = path.unwrap_or_else(|| config.db_path.clone());
            match ensure_db(state, &path).await {
                Ok(db) => {
                    let props = json_to_properties(properties);
                    let edge = Edge::new(edge_type, source, target, props);
                    match db.add_edge(edge) {
                        Ok(edge) => Response::Success {
                            data: serde_json::to_value(edge).unwrap(),
                        },
                        Err(e) => Response::Error {
                            code: "ADD_EDGE_FAILED".to_string(),
                            message: e.to_string(),
                        },
                    }
                }
                Err(e) => Response::Error {
                    code: "DB_OPEN_FAILED".to_string(),
                    message: e,
                },
            }
        }
        Request::GetEdge { path, id } => {
            let path = path.unwrap_or_else(|| config.db_path.clone());
            match ensure_db(state, &path).await {
                Ok(db) => match db.get_edge(&id) {
                    Ok(Some(edge)) => Response::Success {
                        data: serde_json::to_value(edge).unwrap(),
                    },
                    Ok(None) => Response::Error {
                        code: "EDGE_NOT_FOUND".to_string(),
                        message: format!("Edge {} not found", id),
                    },
                    Err(e) => Response::Error {
                        code: "GET_EDGE_FAILED".to_string(),
                        message: e.to_string(),
                    },
                },
                Err(e) => Response::Error {
                    code: "DB_OPEN_FAILED".to_string(),
                    message: e,
                },
            }
        }
        Request::VectorIndexStatus { path } => {
            let path = path.unwrap_or_else(|| config.db_path.clone());
            match ensure_db(state, &path).await {
                Ok(db) => Response::Success {
                    data: serde_json::to_value(db.vector_index_status()).unwrap(),
                },
                Err(error) => Response::Error {
                    code: "DB_OPEN_FAILED".into(),
                    message: error,
                },
            }
        }
        Request::RebuildVectorIndex { path } => {
            let path = path.unwrap_or_else(|| config.db_path.clone());
            match ensure_db(state, &path).await {
                Ok(db) => match db.request_vector_rebuild() {
                    Ok(started) => Response::Success {
                        data: serde_json::json!({"started":started,"coalesced":!started}),
                    },
                    Err(error) => Response::Error {
                        code: "VECTOR_REBUILD_FAILED".into(),
                        message: error.to_string(),
                    },
                },
                Err(error) => Response::Error {
                    code: "DB_OPEN_FAILED".into(),
                    message: error,
                },
            }
        }
        Request::Query { path, query } => {
            let path = path.unwrap_or_else(|| config.db_path.clone());
            match ensure_db(state, &path).await {
                Ok(db) => match db.query_prolog(&query) {
                    Ok(results) => Response::Success {
                        data: serde_json::json!(results),
                    },
                    Err(e) => Response::Error {
                        code: "QUERY_FAILED".to_string(),
                        message: e.to_string(),
                    },
                },
                Err(e) => Response::Error {
                    code: "DB_OPEN_FAILED".to_string(),
                    message: e,
                },
            }
        }
        Request::Search { path, query } => {
            let path = path.unwrap_or_else(|| config.db_path.clone());
            match ensure_db(state, &path).await {
                Ok(db) => match db.search(&query) {
                    Ok(results) => {
                        let data: Vec<_> = results
                            .into_iter()
                            .map(|(id, score)| serde_json::json!({ "node_id": id, "score": score }))
                            .collect();
                        Response::Success {
                            data: serde_json::json!(data),
                        }
                    }
                    Err(e) => Response::Error {
                        code: "SEARCH_FAILED".to_string(),
                        message: e.to_string(),
                    },
                },
                Err(e) => Response::Error {
                    code: "DB_OPEN_FAILED".to_string(),
                    message: e,
                },
            }
        }
        Request::Import { path, file } => {
            let path = path.unwrap_or_else(|| config.db_path.clone());
            match ensure_db(state, &path).await {
                Ok(db) => match import_json(&db, &file) {
                    Ok(count) => Response::Success {
                        data: serde_json::json!({ "imported": count }),
                    },
                    Err(e) => Response::Error {
                        code: "IMPORT_FAILED".to_string(),
                        message: e,
                    },
                },
                Err(e) => Response::Error {
                    code: "DB_OPEN_FAILED".to_string(),
                    message: e,
                },
            }
        }
        Request::Export { path, file } => {
            let path = path.unwrap_or_else(|| config.db_path.clone());
            match ensure_db(state, &path).await {
                Ok(db) => match export_json(&db, file.as_deref()) {
                    Ok(data) => Response::Success { data },
                    Err(e) => Response::Error {
                        code: "EXPORT_FAILED".to_string(),
                        message: e,
                    },
                },
                Err(e) => Response::Error {
                    code: "DB_OPEN_FAILED".to_string(),
                    message: e,
                },
            }
        }
        Request::Embed {
            text,
            config: embed_config,
        } => handle_embed(text, embed_config, &config).await,
        Request::Config { set, get } => handle_config(set, get, &config),
        _ => unreachable!("mutation requests are handled above"),
    }
}
