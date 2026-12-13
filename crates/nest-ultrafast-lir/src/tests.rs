use super::*;

fn source() -> Source {
    Source {
        file: "src/app.controller.ts".into(),
        line: 4,
        column: 1,
    }
}

/// A controller with one route whose handler returns `{ n: -0, nan: NaN, s: "é" }` and
/// an async method that awaits.
fn program() -> Program {
    let handler = Function {
        name: "AppController.get".into(),
        source: source(),
        params: 1,
        locals: 2,
        is_async: false,
        class: Some(0),
        code: vec![
            Op::Load { slot: 0 },
            Op::Store { slot: 1 },
            Op::Number { value: -0.0 },
            Op::Number { value: f64::NAN },
            Op::Number {
                value: f64::NEG_INFINITY,
            },
            Op::String { value: "é".into() },
            Op::Load { slot: 1 },
            Op::If {
                then: vec![Op::Bool { value: true }],
                otherwise: vec![Op::Null],
            },
            Op::Object {
                entries: vec![
                    ObjectEntry::Property { key: "n".into() },
                    ObjectEntry::Property { key: "nan".into() },
                    ObjectEntry::Property { key: "inf".into() },
                    ObjectEntry::Property { key: "s".into() },
                    ObjectEntry::Property { key: "b".into() },
                ],
            },
            Op::Return,
        ],
        closures: vec![],
    };
    let wait = Function {
        name: "AppController.wait".into(),
        source: source(),
        params: 0,
        locals: 0,
        is_async: true,
        class: Some(0),
        code: vec![Op::Null, Op::Await, Op::Return],
        closures: vec![],
    };
    Program {
        lir_version: LIR_VERSION,
        bootstrap: Bootstrap {
            port: Port::Env {
                name: "PORT".into(),
                default: 3000,
                empty_falls_back: false,
            },
            global_prefix: None,
            shutdown_signals: None,
            after_listen: None,
        },
        graph: Graph {
            classes: vec![ClassDef {
                name: "AppController".into(),
                deps: vec![],
            }],
            modules: vec![ModuleDef {
                name: "AppModule".into(),
                metatype: "AppModule".into(),
                global: false,
                imports: vec![],
                dynamic_imports: 0,
                providers: vec![],
                controllers: vec![Some(0)],
                exports: vec![],
                injectables: vec![],
                enhancers: vec![],
            }],
            symbols: vec![],
        },
        classes: vec![Class {
            name: "AppController".into(),
            source: source(),
            fields: vec![],
            hooks: vec![],
            dispatch: None,
        }],
        functions: vec![handler, wait],
        globals: vec![],
        values: vec![],
        factories: vec![],
        dtos: vec![],
        routes: vec![Route {
            method: HttpMethod::Get,
            path: "/:id".into(),
            status: 200,
            headers: vec![],
            module: 0,
            class: 0,
            handler: 0,
            class_name: "AppController".into(),
            handler_name: "get".into(),
            class_metadata: vec![],
            handler_metadata: vec![],
            params: vec![Param {
                index: 0,
                extract: Extract::Param {
                    name: Some("id".into()),
                },
                param_type: ParamType::Param,
                data: Some("id".into()),
                metatype: Metatype::Global {
                    name: "Number".into(),
                },
                pipes: vec![Enhancer::ParsePipe {
                    pipe: ParsePipe::Int,
                }],
            }],
            arity: 1,
        }],
    }
}

#[test]
fn round_trips_through_json() {
    let program = program();
    let bytes = encode(&program);
    let decoded = decode(&bytes).unwrap();
    // `NaN != NaN`, so compare the bytes of a second encoding, and the numbers by bits.
    assert_eq!(encode(&decoded), bytes);
    let numbers: Vec<u64> = decoded.functions[0]
        .code
        .iter()
        .filter_map(|op| match op {
            Op::Number { value } => Some(value.to_bits()),
            _ => None,
        })
        .collect();
    assert_eq!(
        numbers,
        vec![
            (-0.0f64).to_bits(),
            f64::NAN.to_bits(),
            f64::NEG_INFINITY.to_bits()
        ]
    );
}

#[test]
fn numbers_are_exact_strings() {
    let text = String::from_utf8(encode(&program())).unwrap();
    assert!(text.contains(r#"{"op":"number","value":"-0.0"}"#), "{text}");
    assert!(text.contains(r#""value":"NaN""#));
    assert!(text.contains(r#""value":"-Infinity""#));
    for value in [0.1, 1e21, 5e-324, f64::MAX, 123456789.125] {
        assert_eq!(number::from_text(&number::to_text(value)), Some(value));
    }
    assert_eq!(number::from_text("inf"), None);
    assert_eq!(number::from_text(" 1"), None);
}

#[test]
fn another_version_is_refused_before_anything_else() {
    let mut program = program();
    program.lir_version = LIR_VERSION + 1;
    // A field this version does not know: still reported as a version mismatch.
    let mut json: serde_json::Value = serde_json::from_slice(&encode(&program)).unwrap();
    json["somethingNew"] = serde_json::json!(true);
    let bytes = serde_json::to_vec(&json).unwrap();
    assert_eq!(
        decode(&bytes),
        Err(DecodeError::Version {
            found: LIR_VERSION + 1
        })
    );
    assert!(
        decode(&bytes)
            .unwrap_err()
            .to_string()
            .contains("LIR version")
    );
}

#[test]
fn unknown_fields_and_garbage_are_invalid() {
    let mut json: serde_json::Value = serde_json::from_slice(&encode(&program())).unwrap();
    json["somethingNew"] = serde_json::json!(true);
    assert!(matches!(
        decode(&serde_json::to_vec(&json).unwrap()),
        Err(DecodeError::Invalid(_))
    ));
    assert!(matches!(decode(b"\x00\x01"), Err(DecodeError::Invalid(_))));
}

#[test]
fn verify_rejects_dangling_indices() {
    let check = |edit: &dyn Fn(&mut Program)| {
        let mut program = program();
        edit(&mut program);
        verify(&program).unwrap_err()
    };
    assert!(verify(&program()).is_ok());
    assert!(check(&|p| p.routes[0].handler = 9).contains("function 9"));
    assert!(check(&|p| p.functions[0].code.push(Op::Load { slot: 2 })).contains("slot 2"));
    assert!(check(&|p| p.functions[0].code.push(Op::GetField { field: 0 })).contains("field 0"));
    assert!(check(&|p| p.functions[0].code.push(Op::Await)).contains("await"));
    assert!(
        check(&|p| p.functions[0].code.push(Op::CallClosure {
            closure: 0,
            argc: 0
        }))
        .contains("closure 0")
    );
    assert!(
        check(&|p| p.functions[0].code.push(Op::If {
            then: vec![],
            otherwise: vec![Op::LoadGlobal { index: 0 }]
        }))
        .contains("global 0")
    );
    assert!(check(&|p| p.graph.modules[0].controllers.push(Some(4))).contains("class 4"));
    assert!(check(&|p| p.routes[0].params[0].index = 1).contains("arity"));
}
