//! `@prisma/param-graph` 7.10.1: the generated client's `parameterizationSchema`, the
//! table that tells the client which argument values become query parameters.
//!
//! Serialized as a string table and a base64url byte string: a header of three
//! varuints (input nodes, output nodes, roots), then each input node's edges (field
//! string index, u16 little-endian scalar mask, optional child node, optional enum name
//! index, u8 flags), each output node's edges (field, optional args node, optional
//! output node) and the roots (key string index, optional args node, optional output
//! node). An optional varuint is `0` for none and `n + 1` for `n`.

use std::collections::HashMap;

use base64::Engine;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

/// `EdgeFlag`.
pub const PARAM_SCALAR: u8 = 1;
pub const PARAM_ENUM: u8 = 2;
pub const PARAM_LIST_SCALAR: u8 = 4;
pub const LIST_OBJECT: u8 = 16;
pub const OBJECT: u8 = 32;

/// `ScalarMask`.
pub mod mask {
    pub const STRING: u16 = 1;
    pub const INT: u16 = 2;
    pub const BIGINT: u16 = 4;
    pub const FLOAT: u16 = 8;
    pub const DECIMAL: u16 = 16;
    pub const BOOLEAN: u16 = 32;
    pub const DATETIME: u16 = 64;
    pub const JSON: u16 = 128;
    pub const BYTES: u16 = 256;
}

#[derive(Clone, Copy, Debug)]
pub struct InputEdge {
    pub flags: u8,
    pub child: Option<usize>,
    pub mask: u16,
    pub enum_name: Option<usize>,
}

impl InputEdge {
    pub fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct OutputEdge {
    pub args: Option<usize>,
    pub output: Option<usize>,
}

/// `ParamGraph` with the client's enum lookup (`runtimeDataModel.enums`: value name ->
/// database name).
pub struct ParamGraph {
    strings: Vec<String>,
    index: HashMap<String, usize>,
    inputs: Vec<HashMap<usize, InputEdge>>,
    outputs: Vec<HashMap<usize, OutputEdge>>,
    roots: HashMap<String, (Option<usize>, Option<usize>)>,
    enums: HashMap<String, Vec<(String, String)>>,
}

/// Node's `Buffer.from(text, 'base64url')` accepts padding or none.
const BASE64URL: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::URL_SAFE,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Result<u8, String> {
        let byte = *self
            .bytes
            .get(self.at)
            .ok_or("the parameterization schema ends early")?;
        self.at += 1;
        Ok(byte)
    }

    fn varuint(&mut self) -> Result<usize, String> {
        let mut value = 0usize;
        let mut shift = 0;
        loop {
            let byte = self.byte()?;
            value |= usize::from(byte & 0x7f) << shift;
            shift += 7;
            if byte < 0x80 {
                return Ok(value);
            }
        }
    }

    fn optional(&mut self) -> Result<Option<usize>, String> {
        Ok(self.varuint()?.checked_sub(1))
    }

    fn u16(&mut self) -> Result<u16, String> {
        let low = self.byte()?;
        let high = self.byte()?;
        Ok(u16::from_le_bytes([low, high]))
    }
}

impl ParamGraph {
    pub fn new(
        strings: Vec<String>,
        graph: &str,
        enums: HashMap<String, Vec<(String, String)>>,
    ) -> Result<ParamGraph, String> {
        let bytes = BASE64URL
            .decode(graph)
            .map_err(|error| format!("the parameterization schema is not base64url: {error}"))?;
        let mut reader = Reader {
            bytes: &bytes,
            at: 0,
        };
        let input_count = reader.varuint()?;
        let output_count = reader.varuint()?;
        let root_count = reader.varuint()?;
        let mut inputs = Vec::with_capacity(input_count);
        for _ in 0..input_count {
            let mut edges = HashMap::new();
            for _ in 0..reader.varuint()? {
                let field = reader.varuint()?;
                let mask = reader.u16()?;
                let child = reader.optional()?;
                let enum_name = reader.optional()?;
                let flags = reader.byte()?;
                edges.insert(
                    field,
                    InputEdge {
                        flags,
                        child,
                        mask,
                        enum_name,
                    },
                );
            }
            inputs.push(edges);
        }
        let mut outputs = Vec::with_capacity(output_count);
        for _ in 0..output_count {
            let mut edges = HashMap::new();
            for _ in 0..reader.varuint()? {
                let field = reader.varuint()?;
                let args = reader.optional()?;
                let output = reader.optional()?;
                edges.insert(field, OutputEdge { args, output });
            }
            outputs.push(edges);
        }
        let mut roots = HashMap::new();
        for _ in 0..root_count {
            let key = reader.varuint()?;
            let args = reader.optional()?;
            let output = reader.optional()?;
            let key = strings
                .get(key)
                .ok_or("a root key is not in the string table")?;
            roots.insert(key.clone(), (args, output));
        }
        let mut index = HashMap::new();
        for (i, string) in strings.iter().enumerate() {
            index.insert(string.clone(), i);
        }
        Ok(ParamGraph {
            strings,
            index,
            inputs,
            outputs,
            roots,
            enums,
        })
    }

    /// `root(key)`: the args and output node of `Model.action` (or a raw action).
    pub fn root(&self, key: &str) -> (Option<usize>, Option<usize>) {
        self.roots.get(key).copied().unwrap_or((None, None))
    }

    pub fn input_node(&self, id: Option<usize>) -> Option<usize> {
        id.filter(|&id| id < self.inputs.len())
    }

    pub fn output_node(&self, id: Option<usize>) -> Option<usize> {
        id.filter(|&id| id < self.outputs.len())
    }

    pub fn input_edge(&self, node: Option<usize>, field: &str) -> Option<InputEdge> {
        let field = self.index.get(field)?;
        self.inputs.get(node?)?.get(field).copied()
    }

    pub fn output_edge(&self, node: Option<usize>, field: &str) -> Option<OutputEdge> {
        let field = self.index.get(field)?;
        self.outputs.get(node?)?.get(field).copied()
    }

    /// `enumValues(edge)`: the enum's value names and database names.
    pub fn enum_values(&self, edge: &InputEdge) -> Option<&[(String, String)]> {
        let name = self.strings.get(edge.enum_name?)?;
        self.enums.get(name).map(Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nodes_edges_and_roots() {
        // 1 input node {field 1: mask String, flags ParamScalar}, 1 output node
        // {field 2: args 0}, root "User.findMany" (string 0) -> args 0, output 0.
        let bytes = [1, 1, 1, 1, 1, 1, 0, 0, 0, 1, 1, 2, 1, 0, 0, 1, 1];
        let graph = BASE64URL.encode(bytes);
        let strings = vec!["User.findMany".into(), "email".into(), "posts".into()];
        let graph = ParamGraph::new(strings, &graph, HashMap::new()).unwrap();
        assert_eq!(graph.root("User.findMany"), (Some(0), Some(0)));
        let edge = graph.input_edge(Some(0), "email").unwrap();
        assert_eq!((edge.flags, edge.mask, edge.child), (1, 1, None));
        assert!(graph.input_edge(Some(0), "posts").is_none());
        let out = graph.output_edge(Some(0), "posts").unwrap();
        assert_eq!((out.args, out.output), (Some(0), None));
    }
}
