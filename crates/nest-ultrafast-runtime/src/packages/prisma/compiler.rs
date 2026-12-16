//! Prisma's query compiler, linked as the crate the generated client of Prisma 7.10.1
//! ships as WASM (`query_compiler_fast_bg.wasm`, engine hash `d1b3f37`).
//!
//! Set up as `query-compiler-wasm/src/compiler.rs` does it for `QueryCompiler`:
//! the schema parsed without validation for the Postgres connector, the query schema
//! built with relation-join support as adapter-pg reports it, and an external
//! connection to Postgres in schema `public` unless the adapter names another one.
//! The plan is handed out as the JSON the WASM build gives the client
//! (`serde` of [`query_compiler::Expression`]), because that is what Prisma's
//! TypeScript interpreter reads.

use std::sync::Arc;

use psl::parser_database::NoExtensionTypes;
use quaint::connector::{ConnectionInfo, ExternalConnectionInfo};
use quaint::prelude::SqlFamily;
use query_core::{QueryDocument, protocol::EngineProtocol, with_sync_unevaluated_request_context};
use request_handlers::RequestBody;

const REGISTRY: psl::ConnectorRegistry<'_> = &[psl::builtin_connectors::POSTGRES];

/// A compiler for one data model (`config.inlineSchema` of the generated client).
pub struct Compiler {
    schema: Arc<schema::QuerySchema>,
    connection: ConnectionInfo,
}

impl Compiler {
    /// `schema` is the Prisma schema text; `schema_name` is adapter-pg's
    /// `getConnectionInfo().schemaName` (its `schema` option), `None` for `public`.
    pub fn new(datamodel: &str, schema_name: Option<&str>) -> Self {
        // adapter-pg's `getConnectionInfo()`: `supportsRelationJoins: true`.
        let relation_joins = true;
        let parsed = Arc::new(psl::parse_without_validation(
            datamodel.to_owned().into(),
            REGISTRY,
            &NoExtensionTypes,
        ));
        let schema = Arc::new(
            schema::build(parsed, true).with_db_version_supports_join_strategy(relation_joins),
        );
        // `JsConnectionInfo::into_external_connection_info` for the postgres provider:
        // the schema name defaults to `public`.
        let connection = ConnectionInfo::External(ExternalConnectionInfo::new(
            SqlFamily::Postgres,
            Some(schema_name.unwrap_or("public").to_owned()),
            None,
            relation_joins,
        ));
        Compiler { schema, connection }
    }

    /// `QueryCompiler.compile(request)`: one JSON-protocol request to its plan, as JSON.
    /// A failure is the compiler's message (the client turns it into an error whose
    /// text the runtime does not reproduce).
    pub fn compile(&self, request: &str) -> Result<serde_json::Value, String> {
        with_sync_unevaluated_request_context(|| {
            let body = RequestBody::try_from_str(request, EngineProtocol::Json)
                .map_err(|error| error.to_string())?;
            let QueryDocument::Single(operation) = body
                .into_doc(&self.schema)
                .map_err(|error| error.to_string())?
            else {
                return Err("Unexpected batch request".to_owned());
            };
            let plan = query_compiler::compile(&self.schema, operation, &self.connection)
                .map_err(|error| error.to_string())?;
            serde_json::to_value(&plan).map_err(|error| error.to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Compiler;

    const SCHEMA: &str = r#"
datasource db {
  provider = "postgresql"
}

model User {
  id    Int    @id
  email String @unique
  name  String?
}
"#;

    #[test]
    fn compiles_a_find_unique_to_one_select() {
        let compiler = Compiler::new(SCHEMA, None);
        let plan = compiler
            .compile(
                r#"{"modelName":"User","action":"findUnique","query":{"arguments":{"where":{"id":1}},"selection":{"$scalars":true}}}"#,
            )
            .unwrap();
        let text = plan.to_string();
        assert!(text.contains(r#""type":"dataMap""#), "{text}");
        assert!(text.contains(r#"FROM \"public\".\"User\""#), "{text}");
    }

    #[test]
    fn reports_an_unknown_model() {
        let compiler = Compiler::new(SCHEMA, None);
        let error = compiler
            .compile(r#"{"modelName":"Nope","action":"findUnique","query":{"arguments":{},"selection":{"$scalars":true}}}"#)
            .unwrap_err();
        assert!(!error.is_empty());
    }
}
