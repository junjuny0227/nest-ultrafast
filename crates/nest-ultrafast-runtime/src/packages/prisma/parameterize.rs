//! `client-engine-runtime/src/parameterization/{parameterize,classify}.ts` (Prisma
//! 7.10.1): before compiling, the client replaces argument values that the
//! parameterization schema marks as parameters by `{"$type":"Param",...}` placeholders,
//! so one plan serves every value of the same shape. It changes the SQL (a `contains`
//! filter on a placeholder renders `ILIKE ('%' || $n || '%')`), so it is reproduced
//! exactly, including the reuse of one placeholder for equal values.

use serde_json::{Map, Value as J, json};

use super::graph::{
    InputEdge, LIST_OBJECT, OBJECT, PARAM_ENUM, PARAM_LIST_SCALAR, PARAM_SCALAR, ParamGraph, mask,
};

/// A parameterized query and the placeholders' values (`placeholderValues`), in the
/// order they were created.
pub struct Parameterized {
    pub query: J,
    pub values: Vec<(String, J)>,
}

/// `parameterizeQuery(query, view)`.
pub fn parameterize_query(query: &J, graph: &ParamGraph) -> Result<Parameterized, String> {
    let mut parameterizer = Parameterizer {
        graph,
        values: Vec::new(),
        keys: Vec::new(),
        next: 1,
    };
    let model = query.get("modelName").and_then(J::as_str);
    let action = query.get("action").and_then(J::as_str).unwrap_or_default();
    let key = match model {
        Some(model) => format!("{model}.{action}"),
        None => action.to_owned(),
    };
    let (args, output) = graph.root(&key);
    let mut result = query.clone();
    if let (Some(object), Some(selection)) = (result.as_object_mut(), query.get("query")) {
        object.insert(
            "query".into(),
            parameterizer.field_selection(selection, args, output)?,
        );
    }
    Ok(Parameterized {
        query: result,
        values: parameterizer.values,
    })
}

struct Parameterizer<'a> {
    graph: &'a ParamGraph,
    values: Vec<(String, J)>,
    /// `#valueToPlaceholder`: `type:JSON.stringify(value)` -> name.
    keys: Vec<(String, String)>,
    next: usize,
}

/// `PlaceholderType`.
#[derive(Clone, Debug, PartialEq)]
enum Type {
    Named(&'static str),
    List(Box<Type>),
}

impl Type {
    fn key(&self) -> String {
        match self {
            Type::Named(name) => (*name).to_owned(),
            Type::List(inner) => format!("List<{}>", inner.key()),
        }
    }

    fn json(&self) -> Map<String, J> {
        let mut object = Map::new();
        match self {
            Type::Named(name) => {
                object.insert("type".into(), json!(name));
            }
            Type::List(inner) => {
                object.insert("type".into(), json!("List"));
                object.insert("inner".into(), J::Object(inner.json()));
            }
        }
        object
    }
}

enum Class<'v> {
    Null,
    Primitive,
    Tagged(&'v str),
    Structural,
    Array(&'v Vec<J>),
    Object(&'v Map<String, J>),
}

const SCALAR_TAGS: [&str; 6] = ["DateTime", "Decimal", "BigInt", "Bytes", "Json", "Raw"];

/// `classifyValue`.
fn classify(value: &J) -> Class<'_> {
    match value {
        J::Null => Class::Null,
        J::String(_) | J::Number(_) | J::Bool(_) => Class::Primitive,
        J::Array(items) => Class::Array(items),
        J::Object(object) => match object.get("$type") {
            Some(J::String(tag)) if SCALAR_TAGS.contains(&tag.as_str()) => Class::Tagged(tag),
            Some(J::String(_)) => Class::Structural,
            _ => Class::Object(object),
        },
    }
}

fn is_plain_object(value: &J) -> bool {
    matches!(value, J::Object(object) if !object.contains_key("$type"))
}

/// `getPrimitivePlaceholderType`.
fn primitive_type(value: &J) -> Type {
    match value {
        J::Bool(_) => Type::Named("Boolean"),
        J::Number(n) => {
            let x = n.as_f64().unwrap_or(f64::NAN);
            if x.fract() != 0.0 || !x.is_finite() {
                Type::Named("Float")
            } else if (-2_147_483_648.0..=2_147_483_647.0).contains(&x) {
                Type::Named("Int")
            } else {
                Type::Named("BigInt")
            }
        }
        _ => Type::Named("String"),
    }
}

fn matches_primitive(kind: &Type, mask: u16) -> bool {
    let bits = match kind {
        Type::Named("Boolean") => mask::BOOLEAN,
        Type::Named("Int") => mask::INT | mask::BIGINT | mask::FLOAT,
        Type::Named("BigInt") => mask::BIGINT,
        Type::Named("Float") => mask::FLOAT,
        Type::Named("String") => mask::STRING,
        _ => 0,
    };
    mask & bits != 0
}

fn tagged_type(tag: &str) -> Option<Type> {
    match tag {
        "BigInt" => Some(Type::Named("BigInt")),
        "Bytes" => Some(Type::Named("Bytes")),
        "DateTime" => Some(Type::Named("DateTime")),
        "Json" => Some(Type::Named("Json")),
        // PrismaValueType has no Decimal: Float stands for both.
        "Decimal" => Some(Type::Named("Float")),
        _ => None,
    }
}

fn matches_tagged(tag: &str, mask: u16) -> bool {
    let bits = match tag {
        "DateTime" => mask::DATETIME,
        "Decimal" => mask::DECIMAL,
        "BigInt" => mask::BIGINT,
        "Bytes" => mask::BYTES,
        "Json" => mask::JSON,
        _ => 0,
    };
    mask & bits != 0
}

/// `widenType`: Int -> BigInt -> Float; other differing types give Any.
fn widen(a: Type, b: Type) -> Type {
    if a == Type::Named("Any") {
        return b;
    }
    if b == Type::Named("Any") || a == b {
        return a;
    }
    let width = |t: &Type| match t {
        Type::Named("Int") => Some(0),
        Type::Named("BigInt") => Some(1),
        Type::Named("Float") => Some(2),
        _ => None,
    };
    match (width(&a), width(&b)) {
        (Some(x), Some(y)) => {
            if x >= y {
                a
            } else {
                b
            }
        }
        _ => Type::Named("Any"),
    }
}

fn tagged_value(value: &J) -> J {
    value.get("value").cloned().unwrap_or(J::Null)
}

/// `safeJsonStringify(deserializeJsonObject(value))` of a plain JSON value; a tagged
/// value inside a Json argument is not reproduced.
fn json_text(value: &J) -> Result<String, String> {
    fn plain(value: &J) -> bool {
        match value {
            J::Array(items) => items.iter().all(plain),
            J::Object(object) => !object.contains_key("$type") && object.values().all(plain),
            _ => true,
        }
    }
    if !plain(value) {
        return Err("a Prisma Json argument holding Date, Decimal, BigInt or bytes values".into());
    }
    Ok(super::js_json(value))
}

impl Parameterizer<'_> {
    fn placeholder(&mut self, value: J, kind: Type) -> J {
        let key = format!("{}:{}", kind.key(), super::js_json(&value));
        let name = match self.keys.iter().find(|(k, _)| *k == key) {
            Some((_, name)) => name.clone(),
            None => {
                let name = format!("%{}", self.next);
                self.next += 1;
                self.keys.push((key, name.clone()));
                self.values.push((name.clone(), value));
                name
            }
        };
        let mut inner = Map::new();
        inner.insert("name".into(), J::String(name));
        inner.extend(kind.json());
        json!({ "$type": "Param", "value": J::Object(inner) })
    }

    fn field_selection(
        &mut self,
        selection: &J,
        args: Option<usize>,
        output: Option<usize>,
    ) -> Result<J, String> {
        let args = self.graph.input_node(args);
        let output = self.graph.output_node(output);
        let mut result = selection.clone();
        let Some(object) = result.as_object_mut() else {
            return Ok(result);
        };
        if let Some(J::Object(arguments)) = selection.get("arguments")
            && arguments.get("$type").and_then(J::as_str) != Some("Raw")
        {
            object.insert("arguments".into(), self.object(arguments, args)?);
        }
        if let Some(set @ J::Object(_)) = selection.get("selection") {
            object.insert("selection".into(), self.selection(set, output)?);
        }
        Ok(result)
    }

    fn object(&mut self, object: &Map<String, J>, node: Option<usize>) -> Result<J, String> {
        if node.is_none() {
            return Ok(J::Object(object.clone()));
        }
        let mut result = Map::new();
        for (key, value) in object {
            let value = match self.graph.input_edge(node, key) {
                Some(edge) => self.value(value, &edge)?,
                None => value.clone(),
            };
            result.insert(key.clone(), value);
        }
        Ok(J::Object(result))
    }

    fn value(&mut self, value: &J, edge: &InputEdge) -> Result<J, String> {
        match classify(value) {
            Class::Null | Class::Structural => Ok(value.clone()),
            Class::Primitive => Ok(self.primitive(value, edge)),
            Class::Tagged(tag) => Ok(self.tagged(value, tag, edge)),
            Class::Array(items) => self.array(items, value, edge),
            Class::Object(object) => self.object_value(object, edge),
        }
    }

    fn primitive(&mut self, value: &J, edge: &InputEdge) -> J {
        if edge.has(PARAM_ENUM)
            && edge.enum_name.is_some()
            && let J::String(text) = value
            && let Some(values) = self.graph.enum_values(edge)
            && let Some((_, db)) = values.iter().find(|(name, _)| name == text)
        {
            return self.placeholder(J::String(db.clone()), Type::Named("Enum"));
        }
        if !edge.has(PARAM_SCALAR) || edge.mask == 0 {
            return value.clone();
        }
        let kind = primitive_type(value);
        if !matches_primitive(&kind, edge.mask) {
            return value.clone();
        }
        let value = if edge.mask & mask::JSON != 0 {
            J::String(super::js_json(value))
        } else {
            value.clone()
        };
        self.placeholder(value, kind)
    }

    fn tagged(&mut self, value: &J, tag: &str, edge: &InputEdge) -> J {
        if !edge.has(PARAM_SCALAR) || edge.mask == 0 || !matches_tagged(tag, edge.mask) {
            return value.clone();
        }
        let kind = tagged_type(tag).unwrap_or(Type::Named("Any"));
        self.placeholder(tagged_value(value), kind)
    }

    fn array(&mut self, items: &[J], original: &J, edge: &InputEdge) -> Result<J, String> {
        if edge.has(PARAM_SCALAR) && edge.mask & mask::JSON != 0 {
            let text = json_text(original)?;
            return Ok(self.placeholder(J::String(text), Type::Named("Json")));
        }
        if edge.has(PARAM_ENUM)
            && let Some(values) = self.graph.enum_values(edge)
            && items.iter().all(|item| {
                item.as_str()
                    .is_some_and(|text| values.iter().any(|(name, _)| name == text))
            })
        {
            let kind = Type::List(Box::new(Type::Named("Enum")));
            return Ok(self.placeholder(J::Array(items.to_vec()), kind));
        }
        if edge.has(PARAM_LIST_SCALAR) {
            let valid = items.iter().all(|item| match classify(item) {
                Class::Primitive => {
                    edge.mask != 0 && matches_primitive(&primitive_type(item), edge.mask)
                }
                Class::Tagged(tag) => edge.mask != 0 && matches_tagged(tag, edge.mask),
                _ => false,
            });
            if valid && !items.is_empty() {
                let decoded = items
                    .iter()
                    .map(|item| match classify(item) {
                        Class::Tagged(_) => tagged_value(item),
                        _ => item.clone(),
                    })
                    .collect();
                let mut widest = Type::Named("Any");
                for item in items {
                    let kind = match classify(item) {
                        Class::Primitive => primitive_type(item),
                        Class::Tagged(tag) => tagged_type(tag).unwrap_or(Type::Named("Any")),
                        _ => Type::Named("Any"),
                    };
                    widest = widen(widest, kind);
                }
                return Ok(self.placeholder(J::Array(decoded), Type::List(Box::new(widest))));
            }
        }
        if edge.has(LIST_OBJECT)
            && let Some(child) = self.graph.input_node(edge.child)
        {
            let mut mapped = Vec::with_capacity(items.len());
            for item in items {
                mapped.push(match item {
                    J::Object(object) if is_plain_object(item) => {
                        self.object(object, Some(child))?
                    }
                    _ => item.clone(),
                });
            }
            return Ok(J::Array(mapped));
        }
        Ok(original.clone())
    }

    fn object_value(&mut self, object: &Map<String, J>, edge: &InputEdge) -> Result<J, String> {
        if edge.has(OBJECT)
            && let Some(child) = self.graph.input_node(edge.child)
        {
            return self.object(object, Some(child));
        }
        if edge.mask & mask::JSON != 0 {
            let text = json_text(&J::Object(object.clone()))?;
            return Ok(self.placeholder(J::String(text), Type::Named("Json")));
        }
        Ok(J::Object(object.clone()))
    }

    fn selection(&mut self, selection: &J, node: Option<usize>) -> Result<J, String> {
        let (Some(set), Some(_)) = (selection.as_object(), node) else {
            return Ok(selection.clone());
        };
        let mut result = Map::new();
        for (key, value) in set {
            if key == "$scalars" || key == "$composites" || value.is_boolean() {
                result.insert(key.clone(), value.clone());
                continue;
            }
            let Some(edge) = self.graph.output_edge(node, key) else {
                result.insert(key.clone(), value.clone());
                continue;
            };
            let args = self.graph.input_node(edge.args);
            let output = self.graph.output_node(edge.output);
            let mut nested = Map::new();
            let inner = match value.get("selection") {
                Some(inner) if !inner.is_null() => self.selection(inner, output)?,
                _ => J::Object(Map::new()),
            };
            nested.insert("selection".into(), inner);
            if let Some(J::Object(arguments)) = value.get("arguments") {
                nested.insert("arguments".into(), self.object(arguments, args)?);
            }
            result.insert(key.clone(), J::Object(nested));
        }
        Ok(J::Object(result))
    }
}
