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
        param_kinds: vec![],
        locals: 2,
        is_async: false,
        class: Some(0),
        entity: None,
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
        param_kinds: vec![],
        locals: 0,
        is_async: true,
        class: Some(0),
        entity: None,
        code: vec![Op::Null, Op::Await, Op::Return],
        closures: vec![],
    };
    Program {
        lir_version: LIR_VERSION,
        blob: Vec::new(),
        bootstrap: Bootstrap {
            port: Port::Env {
                name: "PORT".into(),
                default: 3000,
                empty_falls_back: false,
            },
            global_prefix: None,
            shutdown_signals: None,
            after_listen: None,
            layers: vec![],
            host: None,
            cors: None,
            start_failure: None,
            before_listen: None,
            providers: vec![],
            logger: None,
            buffer_logs: false,
            failure_handler: None,
            entry: None,
            sites: Vec::new(),
            raw_body: false,
            force_close_connections: false,
            no_body_parser: false,
            no_abort_on_error: false,
            static_assets: Vec::new(),
            serve_files: false,
            swagger: None,
            route_lines: Vec::new(),
            releases: Releases::LATEST,
            context: false,
            fastify: None,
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
            constructor: None,
        }],
        functions: vec![handler, wait],
        globals: vec![],
        scope: vec![],
        values: vec![],
        factories: vec![],
        dtos: vec![],
        entities: vec![],
        instances: vec![],
        packages: vec![],
        schemas: vec![],
        package_classes: vec![],
        gateways: Vec::new(),
        gateway_releases: None,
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
            guards: vec![],
            interceptors: vec![],
            response: ResponseMode::Nest,
            render: None,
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
                    options: ParseOptions::default(),
                }],
                schema: None,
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
    // Function values: an async closure may await, is made by `Op::Function` only.
    assert!(
        check(&|p| p.functions[0].code.push(Op::Function { closure: 9 })).contains("closure 9")
    );
    let closure = |is_async: bool, code: Vec<Op>| Closure {
        params: Vec::new(),
        code,
        is_async,
    };
    assert!(
        check(&|p| p.functions[0]
            .closures
            .push(closure(false, vec![Op::Null, Op::Await])))
        .contains("await")
    );
    let mut program = program();
    program.functions[0]
        .closures
        .push(closure(true, vec![Op::Null, Op::Await, Op::Return]));
    program.functions[0]
        .code
        .insert(0, Op::Function { closure: 0 });
    program.functions[0].code.insert(1, Op::Pop);
    assert_eq!(verify(&program), Ok(()));
    assert!(
        check(&|p| {
            p.functions[0].closures.push(closure(true, Vec::new()));
            p.functions[0].code.insert(
                0,
                Op::CallClosure {
                    closure: 0,
                    argc: 0,
                },
            );
        })
        .contains("called in place")
    );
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

#[test]
fn verify_checks_what_lir_2_added() {
    let check = |edit: &dyn Fn(&mut Program)| {
        let mut program = program();
        edit(&mut program);
        verify(&program).unwrap_err()
    };
    // `this` of an entity, outside an entity's code.
    assert!(check(&|p| p.functions[0].code.push(Op::This)).contains("entity"));
    assert!(
        check(&|p| p.functions[0].code.push(Op::New { entity: 0, argc: 0 })).contains("entity 0")
    );
    // The context and `next` are parameters of their kind.
    assert!(
        check(&|p| p.functions[0].code.push(Op::ContextRequest { param: 0 })).contains("Context")
    );
    assert!(
        check(&|p| {
            p.functions[0].param_kinds = vec![ParamKind::Context];
            p.functions[0].code.push(Op::Handle { param: 0 });
        })
        .contains("CallHandler")
    );
    let mut ok = program();
    ok.functions[0].param_kinds = vec![ParamKind::Context];
    ok.functions[0].code.push(Op::ContextRequest { param: 0 });
    assert!(verify(&ok).is_ok());
    assert!(
        check(&|p| p.functions[0].param_kinds = vec![ParamKind::Value, ParamKind::Value])
            .contains("kinds")
    );
    // An enhancer's method belongs to its class; a package class to its package.
    assert!(
        check(&|p| p.routes[0].guards.push(Enhancer::Class {
            module: 0,
            class: 0,
            role: Role::Injectable,
            method: 7,
            args: vec![EnhancerArg::Context],
        }))
        .contains("function 7")
    );
    assert!(
        check(&|p| p.routes[0].interceptors.push(Enhancer::Package {
            package: 0,
            name: "CacheInterceptor".into(),
            module: 0,
            class: 1,
            role: Role::Injectable,
        }))
        .contains("not a class of package")
    );
    assert!(
        check(&|p| p.functions[0].code.push(Op::RxPipe {
            callee: "x.pipe".into(),
            operators: vec![RxOperator {
                kind: RxOperatorKind::Map,
                closure: Some(3)
            }],
        }))
        .contains("closure 3")
    );
    // The graph's classes are the application's, the packages' and then token classes.
    assert!(
        check(&|p| p.package_classes.push(PackageClass {
            package: 0,
            name: "Extra".into(),
            factory: None,
        }))
        .contains("more classes than the graph has")
    );
}

#[test]
fn package_data_has_one_shape() {
    use packages::{cache_manager::CacheManager, read, write};
    let data = write(&CacheManager { ttl: Some(5000.0) });
    assert_eq!(data, serde_json::json!({ "ttl": 5000.0 }));
    assert_eq!(
        read::<CacheManager>(&data, "the cache").unwrap(),
        CacheManager { ttl: Some(5000.0) }
    );
    // A factory without data stays a factory through JSON (`null` would not).
    let class = PackageClass {
        package: 0,
        name: "CacheInterceptor".into(),
        factory: Some(packages::no_data()),
    };
    let json = serde_json::to_vec(&class).unwrap();
    assert_eq!(
        serde_json::from_slice::<PackageClass>(&json).unwrap(),
        class
    );
    let error = read::<CacheManager>(&serde_json::json!({ "max": 1 }), "the cache").unwrap_err();
    assert!(
        error.contains("the cache is invalid") && error.contains("max"),
        "{error}"
    );
}

#[test]
fn schedule_and_throttler_data_have_one_shape() {
    use packages::{
        read,
        schedule::{Data, Job, Kind, Options, Release, Zone},
        throttler::Storage,
        write,
    };
    let data = Data {
        options: Options {
            cron_jobs: true,
            intervals: true,
            timeouts: false,
        },
        jobs: vec![
            Job {
                class: 3,
                method: "handleCron".into(),
                kind: Kind::Cron {
                    source: "45 * * * * *".into(),
                    zone: Zone::Named {
                        name: "Asia/Seoul".into(),
                    },
                    name: None,
                    wait_for_completion: true,
                    threshold: None,
                    disabled: false,
                    initial_delay: Some(10.0),
                    unref_timeout: false,
                    release: Release {
                        repeated_hour_fix: true,
                        southern_jump_fix: true,
                    },
                },
            },
            Job {
                class: 3,
                method: "handleInterval".into(),
                kind: Kind::Interval {
                    name: Some("tick".into()),
                    ms: 10000.0,
                },
            },
        ],
    };
    let json = write(&data);
    assert_eq!(json["jobs"][0]["kind"]["kind"], "cron");
    assert_eq!(json["jobs"][0]["kind"]["waitForCompletion"], true);
    assert_eq!(json["jobs"][0]["kind"]["zone"]["kind"], "named");
    assert_eq!(json["jobs"][0]["kind"]["release"]["southernJumpFix"], true);
    assert_eq!(json["jobs"][1]["kind"]["kind"], "interval");
    assert_eq!(read::<Data>(&json, "the jobs").unwrap(), data);
    let system = serde_json::json!({ "kind": "system" });
    assert_eq!(read::<Zone>(&system, "the zone").unwrap(), Zone::System);
    // An unknown option of a cron job is refused, as everywhere else.
    let mut extra = json.clone();
    extra["jobs"][0]["kind"]["runOnInit"] = true.into();
    let error = read::<Data>(&extra, "the jobs").unwrap_err();
    assert!(error.contains("runOnInit"), "{error}");
    let storage = Storage {
        reset_before_hit: true,
    };
    let json = write(&storage);
    assert_eq!(json, serde_json::json!({ "resetBeforeHit": true }));
    assert_eq!(read::<Storage>(&json, "the storage").unwrap(), storage);
}
