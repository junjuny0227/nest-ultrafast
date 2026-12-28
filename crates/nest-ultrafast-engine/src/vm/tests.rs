//! The VM on hand-written programs, checked against what Node.js does for the same
//! JavaScript (noted on each test).

use super::*;
use lir::{Closure, Function, Op, Receiver, Source};
use nest_ultrafast_runtime::{js::json, realm};

fn source() -> Source {
    Source {
        file: "src/test.ts".into(),
        line: 1,
        column: 1,
    }
}

fn function(params: u32, locals: u32, is_async: bool, code: Vec<Op>) -> Function {
    Function {
        name: "Test.f".into(),
        source: source(),
        params,
        param_kinds: vec![],
        locals,
        is_async,
        class: Some(0),
        entity: None,
        code,
        closures: vec![],
    }
}

/// A program of one class (`Test`, one field `count = 0`) and these functions.
fn vm(functions: Vec<Function>) -> &'static Vm {
    vm_with(functions, vec![])
}

/// [`vm`] with entities.
fn vm_with(functions: Vec<Function>, entities: Vec<lir::Entity>) -> &'static Vm {
    let mut functions = functions;
    // The field initializer: `count = 0`.
    functions.push(Function {
        name: "Test.count".into(),
        source: source(),
        params: 0,
        param_kinds: vec![],
        locals: 0,
        is_async: false,
        class: None,
        entity: None,
        code: vec![Op::Number { value: 0.0 }, Op::Return],
        closures: vec![],
    });
    let init = functions.len() as u32 - 1;
    let program = lir::Program {
        lir_version: lir::LIR_VERSION,
        blob: Vec::new(),
        bootstrap: lir::Bootstrap {
            port: lir::Port::Fixed { value: 3000 },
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
            releases: lir::Releases::LATEST,
            context: false,
            fastify: None,
        },
        graph: lir::Graph {
            classes: vec![lir::ClassDef {
                name: "Test".into(),
                deps: vec![],
            }],
            modules: vec![],
            symbols: vec![],
        },
        classes: vec![lir::Class {
            name: "Test".into(),
            source: source(),
            fields: vec![lir::Field {
                name: "count".into(),
                init: lir::FieldInit::Value { function: init },
            }],
            hooks: vec![],
            dispatch: None,
            constructor: None,
        }],
        functions,
        globals: vec![],
        scope: vec![],
        values: vec![],
        factories: vec![],
        dtos: vec![],
        entities,
        instances: vec![],
        packages: vec![],
        schemas: vec![],
        package_classes: vec![],
        gateways: Vec::new(),
        gateway_releases: None,
        routes: vec![],
    };
    lir::verify(&program).unwrap();
    let program: &'static lir::Program = Box::leak(Box::new(program));
    let vm: &'static Vm = Box::leak(Box::new(Vm::new(program)));
    vm.init_entities().unwrap();
    vm.init_globals().unwrap();
    vm
}

/// Calls function `f` on a new instance with the realm held, drains the microtask
/// queue and settles a returned promise.
fn call(vm: &'static Vm, f: u32, args: Vec<Value>) -> Result<Value, Thrown> {
    let _realm = realm::enter();
    let this = vm.construct(0, &[]).unwrap();
    let outcome = vm.call(f, Some(this), args);
    js::run_microtasks();
    match outcome? {
        Value::Promise(promise) => promise.result().expect("settled"),
        value => Ok(value),
    }
}

fn json(value: &Value) -> String {
    json::stringify(value)
        .unwrap()
        .map_or("undefined".into(), |s| s.to_string_lossy())
}

fn num(value: f64) -> Op {
    Op::Number { value }
}

fn string(value: &str) -> Op {
    Op::String {
        value: value.into(),
    }
}

#[test]
fn operators_follow_javascript() {
    // (x) => ({ t: `a${1 + 2}b`, s: x + 1, n: -x, eq: x === '2', ne: 1 !== 1, lt: '10' < '9' })
    let vm = vm(vec![function(
        1,
        1,
        false,
        vec![
            num(1.0),
            num(2.0),
            Op::Binary {
                operator: BinaryOp::Add,
            },
            Op::Template {
                quasis: vec!["a".into(), "b".into()],
            },
            Op::Load { slot: 0 },
            num(1.0),
            Op::Binary {
                operator: BinaryOp::Add,
            },
            Op::Load { slot: 0 },
            Op::Negate,
            Op::Load { slot: 0 },
            string("2"),
            Op::Binary {
                operator: BinaryOp::StrictEquals,
            },
            num(1.0),
            num(1.0),
            Op::Binary {
                operator: BinaryOp::StrictNotEquals,
            },
            string("10"),
            string("9"),
            Op::Binary {
                operator: BinaryOp::Less,
            },
            Op::Object {
                entries: ["t", "s", "n", "eq", "ne", "lt"]
                    .iter()
                    .map(|k| ObjectEntry::Property { key: (*k).into() })
                    .collect(),
            },
            Op::Return,
        ],
    )]);
    let out = call(vm, 0, vec![Value::str("2")]).unwrap();
    assert_eq!(
        json(&out),
        r#"{"t":"a3b","s":"21","n":-2,"eq":true,"ne":false,"lt":true}"#
    );
}

#[test]
fn short_circuits_skip_the_right_side() {
    // (a) => a && (() => { throw new Error('evaluated') })()  ...  and a ?? 'd'
    let throws = vec![Op::ThrowError {
        message: "Error: evaluated".into(),
    }];
    let vm = vm(vec![
        function(
            1,
            1,
            false,
            vec![Op::Load { slot: 0 }, Op::And { right: throws }, Op::Return],
        ),
        function(
            1,
            1,
            false,
            vec![
                Op::Load { slot: 0 },
                Op::Nullish {
                    right: vec![string("d")],
                },
                Op::Return,
            ],
        ),
        function(
            1,
            1,
            false,
            vec![
                Op::Load { slot: 0 },
                Op::Or {
                    right: vec![string("falsy")],
                },
                Op::Return,
            ],
        ),
    ]);
    assert_eq!(json(&call(vm, 0, vec![num_value(0.0)]).unwrap()), "0");
    assert!(matches!(
        call(vm, 0, vec![Value::Bool(true)]),
        Err(Thrown::Error(message)) if message.text() == "Error: evaluated"
    ));
    assert_eq!(json(&call(vm, 1, vec![Value::Null]).unwrap()), r#""d""#);
    assert_eq!(json(&call(vm, 1, vec![num_value(0.0)]).unwrap()), "0");
    assert_eq!(
        json(&call(vm, 2, vec![Value::str("")]).unwrap()),
        r#""falsy""#
    );
}

fn num_value(value: f64) -> Value {
    Value::Number(value)
}

#[test]
fn a_return_inside_nested_blocks_ends_the_function() {
    // (a) => { if (a) { if (a === 2) { return 'two'; } return 'truthy'; } return 'falsy'; }
    let vm = vm(vec![function(
        1,
        1,
        false,
        vec![
            Op::Load { slot: 0 },
            Op::If {
                then: vec![
                    Op::Load { slot: 0 },
                    num(2.0),
                    Op::Binary {
                        operator: BinaryOp::StrictEquals,
                    },
                    Op::If {
                        then: vec![string("two"), Op::Return],
                        otherwise: vec![],
                    },
                    string("truthy"),
                    Op::Return,
                ],
                otherwise: vec![],
            },
            string("falsy"),
            Op::Return,
        ],
    )]);
    assert_eq!(
        json(&call(vm, 0, vec![num_value(2.0)]).unwrap()),
        r#""two""#
    );
    assert_eq!(
        json(&call(vm, 0, vec![num_value(1.0)]).unwrap()),
        r#""truthy""#
    );
    assert_eq!(json(&call(vm, 0, vec![Value::Null]).unwrap()), r#""falsy""#);
    // A body that ends without `return` gives `undefined`.
    let vm2 = super::tests::vm(vec![function(0, 0, false, vec![num(1.0), Op::Pop])]);
    assert!(matches!(call(vm2, 0, vec![]).unwrap(), Value::Undefined));
}

#[test]
fn closures_share_the_enclosing_variables() {
    // (items) => { let seen = 0; const big = items.filter((x) => { seen++; return x > 1; });
    //   const bump = (n) => { seen += n; }; bump(10); return [big, seen]; }
    // Node: [[2,3],13]
    let mut f = function(
        1,
        5,
        false,
        vec![
            num(0.0),
            Op::Store { slot: 1 },
            Op::Load { slot: 0 },
            Op::MethodOf {
                method: "filter".into(),
            },
            Op::Iterate {
                method: ArrayMethod::Filter,
                callee: "items.filter".into(),
                closure: 0,
            },
            Op::Store { slot: 3 },
            num(10.0),
            Op::CallClosure {
                closure: 1,
                argc: 1,
            },
            Op::Pop,
            Op::Load { slot: 3 },
            Op::Load { slot: 1 },
            Op::Array { count: 2 },
            Op::Return,
        ],
    );
    f.closures = vec![
        Closure {
            is_async: false,
            params: vec![2],
            code: vec![
                Op::Load { slot: 1 },
                Op::Update {
                    delta: 1.0,
                    prefix: false,
                },
                Op::Store { slot: 1 },
                Op::Pop,
                Op::Load { slot: 2 },
                num(1.0),
                Op::Binary {
                    operator: BinaryOp::Greater,
                },
                Op::Return,
            ],
        },
        Closure {
            is_async: false,
            params: vec![4],
            code: vec![
                Op::Load { slot: 1 },
                Op::Load { slot: 4 },
                Op::Binary {
                    operator: BinaryOp::Add,
                },
                Op::Dup,
                Op::Store { slot: 1 },
                Op::Pop,
            ],
        },
    ];
    let vm = vm(vec![f]);
    let items = Value::array(vec![num_value(1.0), num_value(2.0), num_value(3.0)]);
    assert_eq!(json(&call(vm, 0, vec![items]).unwrap()), "[[2,3],13]");
    // `null.filter(...)` throws V8's TypeError before the callback is touched.
    assert!(matches!(
        call(vm, 0, vec![Value::Null]),
        Err(Thrown::Error(message)) if message.text() == "TypeError: Cannot read properties of null (reading 'filter')"
    ));
}

#[test]
fn function_values_run_on_a_copy_of_the_frame() {
    // (x) => [async (y) => { await null; return x + y; }, (y) => x * y]  with x = 40
    // Node: the first called with 2 resolves to 42 after a microtask, the second with 3
    // returns 120; both are functions.
    let mut f = function(
        1,
        3,
        false,
        vec![
            Op::Function { closure: 0 },
            Op::Function { closure: 1 },
            Op::Array { count: 2 },
            Op::Return,
        ],
    );
    f.closures = vec![
        Closure {
            is_async: true,
            params: vec![1],
            code: vec![
                Op::Null,
                Op::Await,
                Op::Pop,
                Op::Load { slot: 0 },
                Op::Load { slot: 1 },
                Op::Binary {
                    operator: BinaryOp::Add,
                },
                Op::Return,
            ],
        },
        Closure {
            is_async: false,
            params: vec![2],
            code: vec![
                Op::Load { slot: 0 },
                Op::Load { slot: 2 },
                Op::Binary {
                    operator: BinaryOp::Multiply,
                },
                Op::Return,
            ],
        },
    ];
    let vm = vm(vec![f]);
    let pair = call(vm, 0, vec![num_value(40.0)]).unwrap();
    let _realm = realm::enter();
    let Value::Array(items) = &pair else {
        panic!("an array of two functions")
    };
    let items = items.borrow().clone();
    let Value::Promise(promise) = items[0]
        .as_function()
        .unwrap()
        .call(vec![num_value(2.0)])
        .unwrap()
    else {
        panic!("an async function returns a promise")
    };
    assert!(promise.result().is_none());
    js::run_microtasks();
    assert_eq!(json(&promise.result().unwrap().unwrap()), "42");
    let product = items[1]
        .as_function()
        .unwrap()
        .call(vec![num_value(3.0)])
        .unwrap();
    assert_eq!(json(&product), "120");
    assert_eq!(json(&js::syntax::type_of(&items[0])), r#""function""#);
}

#[test]
fn updates_return_the_old_or_the_new_value() {
    // (x) => [x++, ++x, x]  with x = '1'  -> Node: [1,3,3]
    let update = |prefix| Op::Update { delta: 1.0, prefix };
    let vm = vm(vec![function(
        1,
        1,
        false,
        vec![
            Op::Load { slot: 0 },
            update(false),
            Op::Store { slot: 0 },
            Op::Load { slot: 0 },
            update(true),
            Op::Store { slot: 0 },
            Op::Load { slot: 0 },
            Op::Array { count: 3 },
            Op::Return,
        ],
    )]);
    assert_eq!(
        json(&call(vm, 0, vec![Value::str("1")]).unwrap()),
        "[1,3,3]"
    );
}

#[test]
fn methods_see_this_and_its_fields() {
    // class Test { count = 0; add(n) { this.count += n; return this.count; }
    //   twice() { this.add(2); return this.add(3); } }
    let vm = vm(vec![
        function(
            1,
            1,
            false,
            vec![
                Op::GetField { field: 0 },
                Op::Load { slot: 0 },
                Op::Binary {
                    operator: BinaryOp::Add,
                },
                Op::Dup,
                Op::SetField { field: 0 },
                Op::Pop,
                Op::GetField { field: 0 },
                Op::Return,
            ],
        ),
        function(
            0,
            0,
            false,
            vec![
                num(2.0),
                Op::Call {
                    function: 0,
                    receiver: Receiver::This,
                    argc: 1,
                },
                Op::Pop,
                // An extra argument is evaluated and dropped.
                num(3.0),
                string("extra"),
                Op::Call {
                    function: 0,
                    receiver: Receiver::This,
                    argc: 2,
                },
                Op::Return,
            ],
        ),
    ]);
    assert_eq!(json(&call(vm, 1, vec![]).unwrap()), "5");
}

#[test]
fn async_functions_suspend_at_await_in_node_order() {
    // async function f(log) { log.push('a'); await null; log.push('b'); return 'done'; }
    // f(log); log.push('sync')  -> Node: ["a","sync","b"], resolves to "done"
    let push = |text: &str| {
        vec![
            Op::Load { slot: 0 },
            Op::MethodOf {
                method: "push".into(),
            },
            string(text),
            Op::Push {
                callee: "log.push".into(),
                argc: 1,
            },
            Op::Pop,
        ]
    };
    let mut code = push("a");
    code.extend([Op::Null, Op::Await, Op::Pop]);
    code.extend(push("b"));
    code.extend([string("done"), Op::Return]);
    let vm = vm(vec![function(1, 1, true, code)]);
    let log = Value::array(vec![]);
    let _realm = realm::enter();
    let this = vm.construct(0, &[]).unwrap();
    let promise = vm.call(0, Some(this), vec![log.clone()]).unwrap();
    js::push(&log, "log.push", vec![Value::str("sync")]).unwrap();
    let Value::Promise(promise) = promise else {
        panic!("an async function returns a promise")
    };
    assert!(promise.result().is_none());
    js::run_microtasks();
    assert_eq!(json(&log), r#"["a","sync","b"]"#);
    assert_eq!(json(&promise.result().unwrap().unwrap()), r#""done""#);
}

#[test]
fn exceptions_are_nest_exceptions() {
    // throw new NotFoundException(`User ${id} not found`)
    // throw new HttpException('I am a teapot', 418)
    let vm = vm(vec![
        function(
            1,
            1,
            false,
            vec![
                Op::Load { slot: 0 },
                Op::Template {
                    quasis: vec!["User ".into(), " not found".into()],
                },
                Op::ThrowBuiltin {
                    status: 404,
                    description: "Not Found".into(),
                    argc: 1,
                },
            ],
        ),
        function(
            0,
            0,
            false,
            vec![
                string("I am a teapot"),
                Op::ThrowHttp {
                    status: 418,
                    options: false,
                },
            ],
        ),
        // `missing.length` of `undefined`
        function(
            1,
            1,
            false,
            vec![
                Op::Load { slot: 0 },
                Op::Get {
                    key: "length".into(),
                },
                Op::Return,
            ],
        ),
    ]);
    assert_eq!(
        call(vm, 0, vec![num_value(7.0)]).unwrap_err().describe(),
        r#"404 {"message":"User 7 not found","error":"Not Found","statusCode":404}"#
    );
    assert_eq!(
        call(vm, 1, vec![]).unwrap_err().describe(),
        r#"418 {"statusCode":418,"message":"I am a teapot"}"#
    );
    assert!(matches!(
        call(vm, 2, vec![]),
        Err(Thrown::Error(message)) if message.text() == "TypeError: Cannot read properties of undefined (reading 'length')"
    ));
}

#[test]
fn malformed_code_is_an_error_not_a_crash() {
    let vm = vm(vec![function(0, 0, false, vec![Op::Pop])]);
    assert!(matches!(
        call(vm, 0, vec![]),
        Err(Thrown::Error(message)) if message.text().contains("invalid engine bytecode")
    ));
}

/// A function of entity 0, whose instance is `this`.
fn entity_function(params: u32, code: Vec<Op>) -> Function {
    Function {
        class: None,
        entity: Some(0),
        ..function(params, params, false, code)
    }
}

#[test]
fn entities_are_objects_of_their_class() {
    // class User {
    //   first; last = 'x';                       (`useDefineForClassFields`)
    //   constructor(first, last) { this.last = last; }
    //   get fullName() { return `${this.first} ${this.last}`; }
    // }
    // (u = new User('Ada', 'Lovelace')) => [u.fullName, JSON.stringify(u)]
    // and `u.fullName = 'x'`, which strict code may not do.
    let get = |key: &str| Op::Get { key: key.into() };
    let functions = vec![
        // 0: `new User('Ada', 'Lovelace')` and the reads
        function(
            0,
            1,
            false,
            vec![
                string("Ada"),
                string("Lovelace"),
                Op::New { entity: 0, argc: 2 },
                Op::Store { slot: 0 },
                Op::Load { slot: 0 },
                get("fullName"),
                Op::Load { slot: 0 },
                Op::CallGlobal {
                    function: GlobalFunction::JsonStringify,
                    argc: 1,
                },
                Op::Array { count: 2 },
                Op::Return,
            ],
        ),
        // 1: the constructor
        entity_function(
            2,
            vec![
                Op::This,
                Op::Load { slot: 0 },
                Op::Define {
                    key: "first".into(),
                },
                Op::This,
                string("x"),
                Op::Define { key: "last".into() },
                Op::This,
                Op::Load { slot: 1 },
                Op::Set { key: "last".into() },
                // What a constructor returns is dropped.
                string("ignored"),
                Op::Return,
            ],
        ),
        // 2: the getter
        entity_function(
            0,
            vec![
                Op::This,
                get("first"),
                Op::This,
                get("last"),
                Op::Template {
                    quasis: vec!["".into(), " ".into(), "".into()],
                },
                Op::Return,
            ],
        ),
        // 3: `new User('a', 'b').fullName = 'x'`
        function(
            0,
            0,
            false,
            vec![
                string("a"),
                string("b"),
                Op::New { entity: 0, argc: 2 },
                string("x"),
                Op::Set {
                    key: "fullName".into(),
                },
                Op::Undefined,
                Op::Return,
            ],
        ),
    ];
    let user = lir::Entity {
        name: "User".into(),
        source: source(),
        constructor: 1,
        getters: vec![lir::MethodRef {
            name: "fullName".into(),
            function: 2,
        }],
        exposed: vec![],
        excluded: vec![],
        transforms: vec![],
    };
    let vm = vm_with(functions, vec![user]);
    assert_eq!(
        json(&call(vm, 0, vec![]).unwrap()),
        r#"["Ada Lovelace","{\"first\":\"Ada\",\"last\":\"Lovelace\"}"]"#
    );
    assert!(matches!(
        call(vm, 3, vec![]),
        Err(Thrown::Error(message)) if message.text() == "TypeError: Cannot set property fullName of #<User> which has only a getter"
    ));
}

/// The names of a request's properties agree: the frontend's, which refuses them where it
/// sees the request, and the runtime's, which does it for one passed on as `any`.
#[test]
fn request_names_agree() {
    use nest_ultrafast_runtime::request::{EXPRESS_NAMES, FASTIFY_NAMES};
    for (file, list, names) in [
        (
            "handler.mjs",
            "const EXPRESS_REQUEST_NAMES = ",
            EXPRESS_NAMES,
        ),
        ("fastify.mjs", "const REQUEST_NAMES = ", FASTIFY_NAMES),
    ] {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/lib/");
        let source = std::fs::read_to_string(format!("{path}{file}")).unwrap();
        let start = source.find(list).unwrap();
        let end = start + source[start..].find("]);").unwrap();
        let frontend: Vec<&str> = source[start..end].split('\'').skip(1).step_by(2).collect();
        assert_eq!(frontend, names, "{file}");
    }
}

/// The three lists of built-ins agree: the frontend's registry (`SUPPORTED` in
/// frontend/lib/builtins.mjs), the LIR's `BUILTINS` (what `verify` accepts) and the
/// runtime's `IDS` (what `builtins::call` runs).
#[test]
fn builtin_lists_agree() {
    assert_eq!(lir::BUILTINS, js::builtins::IDS);
    let registry = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../frontend/lib/builtins.mjs"
    ))
    .unwrap();
    let start = registry.find("SUPPORTED = new Set([").unwrap();
    let end = start + registry[start..].find("]);").unwrap();
    let frontend: Vec<&str> = registry[start..end]
        .lines()
        .skip(1)
        .map(|line| line.trim().trim_end_matches(',').trim_matches('\''))
        .filter(|id| !id.is_empty())
        .collect();
    assert_eq!(frontend, lir::BUILTINS);
    // Each runs: a refusal names an id the runtime lacks. Local time is reproduced in
    // UTC only (this machine's zone may be another).
    nest_ultrafast_runtime::env::set("TZ", "UTC");
    for id in lir::BUILTINS {
        let this = id
            .contains(".prototype.")
            .then(|| match id.split('.').next() {
                Some("Number") => Value::Number(1.0),
                Some("Boolean") => Value::Bool(true),
                Some("Date") => Value::date(0.0),
                Some("Array") => Value::array(Vec::new()),
                Some("Buffer") => js::node::buffer(vec![1, 2, 3, 4]),
                Some("Hash" | "Hmac") => {
                    js::builtins::call("crypto.createHash", None, &[Value::str("md5")], "x", &[])
                        .unwrap()
                }
                Some("URL") => {
                    js::builtins::call("new URL", None, &[Value::str("http://a/")], "x", &[])
                        .unwrap()
                }
                Some("URLSearchParams") => {
                    js::builtins::call("new URLSearchParams", None, &[], "x", &[]).unwrap()
                }
                Some("Timeout") => {
                    let noop = js::function::Function::new(|_| Ok(Value::Undefined));
                    let args = [Value::function(noop), Value::Number(60_000.0)];
                    js::builtins::call("setTimeout", None, &args, "x", &[]).unwrap()
                }
                _ => Value::str("a"),
            });
        let result = js::builtins::call(id, this.as_ref(), &[], "x.f", &[]);
        assert!(
            !matches!(result, Err(Thrown::Unsupported(_))),
            "{id}: {result:?}"
        );
    }
}
