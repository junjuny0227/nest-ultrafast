//! Codegen from a hand-written IR document, through the lowering, to the expected Rust
//! text, and the wiring diagnostics of the same document with its dependency injection
//! broken.

use nest_ultrafast_translate::{Program, check, generate, lower, parse_ir};

/// The native backend's Rust for a program: its lowering, printed.
fn native(program: &Program) -> Result<String, String> {
    let lowered = lower(program)?.map_err(|found| format!("{found:?}"))?;
    generate(&lowered)
}

const IR: &str = r#"{
  "irVersion": 39,
  "bootstrap": {
    "rootModule": "AppModule",
    "port": { "kind": "env", "name": "PORT", "default": 3000, "fallback": "nullish" },
    "source": { "file": "src/main.ts", "line": 4, "column": 1 },
    "globals": [
      { "kind": "pipe", "enhancer": { "kind": "validationPipe", "options": { "whitelist": true } }, "source": { "file": "src/main.ts", "line": 6, "column": 22 } }
    ],
    "afterListen": [],
    "shutdownHooks": []
  },
  "modules": [
    { "id": "AppModule", "name": "AppModule", "metatype": "AppModule", "source": { "file": "src/app.module.ts", "line": 5, "column": 14 },
      "global": false, "dynamicImports": 0, "args": [],
      "imports": [{ "class": "CatsModule", "name": "CatsModule", "source": { "file": "src/app.module.ts", "line": 6, "column": 14 } }],
      "providers": [],
      "controllers": [{ "class": "AppController", "name": "AppController", "source": { "file": "src/app.module.ts", "line": 7, "column": 18 } }],
      "exports": [], "enhancers": [] },
    { "id": "CatsModule", "name": "CatsModule", "metatype": "CatsModule", "source": { "file": "src/cats.module.ts", "line": 5, "column": 14 },
      "global": false, "dynamicImports": 0, "args": [],
      "imports": [],
      "providers": [{ "kind": "class", "class": "CatsService", "name": "CatsService", "source": { "file": "src/cats.module.ts", "line": 6, "column": 16 } }],
      "controllers": [{ "class": "CatsController", "name": "CatsController", "source": { "file": "src/cats.module.ts", "line": 7, "column": 18 } }],
      "exports": [{ "token": { "kind": "class", "id": "CatsService", "name": "CatsService" }, "name": "CatsService", "source": { "file": "src/cats.module.ts", "line": 8, "column": 14 } }],
      "enhancers": [] }
  ],
  "providers": [
    { "id": "CatsService", "name": "CatsService", "source": { "file": "src/cats.service.ts", "line": 4, "column": 14 },
      "deps": [],
      "fields": [
        { "name": "cats", "value": { "kind": "array", "items": [] }, "source": { "file": "src/cats.service.ts", "line": 5, "column": 3 } },
        { "name": "nextId", "value": { "kind": "number", "value": "1" }, "source": { "file": "src/cats.service.ts", "line": 6, "column": 3 } }
      ],
      "methods": [
        { "name": "create", "params": ["cat"], "async": false, "source": { "file": "src/cats.service.ts", "line": 8, "column": 3 },
          "body": [
            { "kind": "const", "name": "created", "value": { "kind": "object", "properties": [
              { "kind": "property", "key": "id", "value": { "kind": "update", "target": { "kind": "field", "name": "nextId" }, "op": "++", "prefix": false } },
              { "kind": "spread", "value": { "kind": "local", "name": "cat" } }
            ] } },
            { "kind": "expression", "value": { "kind": "arrayCall", "method": "push", "callee": "this.cats.push",
              "object": { "kind": "field", "name": "cats" }, "args": [{ "kind": "local", "name": "created" }] } },
            { "kind": "return", "value": { "kind": "local", "name": "created" } }
          ] },
        { "name": "findOne", "params": ["id"], "async": true, "source": { "file": "src/cats.service.ts", "line": 14, "column": 3 },
          "body": [
            { "kind": "expression", "value": { "kind": "call", "callee": "console.log", "args": [{ "kind": "string", "value": "find" }, { "kind": "local", "name": "id" }] } },
            { "kind": "const", "name": "cat", "value": { "kind": "await", "value": { "kind": "call", "callee": "Promise.resolve", "args": [
              { "kind": "arrayCall", "method": "find", "callee": "this.cats.find",
              "object": { "kind": "field", "name": "cats" },
              "args": [{ "kind": "arrow", "params": ["c"], "body": [{ "kind": "return", "value": {
                "kind": "binary", "op": "===", "left": { "kind": "member", "object": { "kind": "local", "name": "c" }, "property": "id" },
                "right": { "kind": "local", "name": "id" } } }] }] }] } } },
            { "kind": "if", "test": { "kind": "unary", "op": "!", "operand": { "kind": "local", "name": "cat" } },
              "then": [{ "kind": "throw", "exception": "NotFoundException", "status": null,
                         "args": [{ "kind": "template", "quasis": ["Cat ", " not found"], "values": [{ "kind": "local", "name": "id" }] }] }],
              "otherwise": [] },
            { "kind": "return", "value": { "kind": "local", "name": "cat" } }
          ] }
      ] }
  ],
  "controllers": [
    { "id": "AppController", "name": "AppController", "path": null,
      "source": { "file": "src/app.controller.ts", "line": 3, "column": 14 },
      "deps": [{ "name": "cats", "token": { "kind": "class", "id": "CatsService", "name": "CatsService" }, "optional": false, "kind": "parameterProperty", "usage": { "kind": "object", "class": "CatsService" }, "source": { "file": "src/app.controller.ts", "line": 4, "column": 15 } }],
      "fields": [],
      "methods": [
        { "name": "onModuleInit", "params": [], "async": false, "source": { "file": "src/app.controller.ts", "line": 6, "column": 3 },
          "body": [{ "kind": "expression", "value": { "kind": "methodCall", "receiver": { "kind": "dependency", "name": "cats" },
            "class": "CatsService", "method": "create", "args": [{ "kind": "object", "properties": [
              { "kind": "property", "key": "name", "value": { "kind": "string", "value": "Tom" } }] }] } }] }
      ],
      "routes": [
        { "handler": "getHello", "httpMethod": "GET", "path": null,
          "source": { "file": "src/app.controller.ts", "line": 9, "column": 3 },
          "httpCode": null, "headers": [], "params": [], "async": false,
          "body": [{ "kind": "return", "value": { "kind": "string", "value": "Hello \"World\"!" } }],
          "guards": [], "interceptors": [], "pipes": [], "metadata": [] }
      ],
      "guards": [], "interceptors": [], "pipes": [], "metadata": [] },
    { "id": "CatsController", "name": "CatsController", "path": "cats",
      "source": { "file": "src/cats.controller.ts", "line": 3, "column": 14 },
      "deps": [{ "name": "catsService", "token": { "kind": "class", "id": "CatsService", "name": "CatsService" }, "optional": false, "kind": "parameterProperty", "usage": { "kind": "object", "class": "CatsService" }, "source": { "file": "src/cats.controller.ts", "line": 4, "column": 15 } }],
      "fields": [],
      "methods": [],
      "routes": [
        { "handler": "findOne", "httpMethod": "GET", "path": ":id",
          "source": { "file": "src/cats.controller.ts", "line": 7, "column": 3 },
          "httpCode": 202,
          "headers": [{ "name": "X-A", "value": "top" }, { "name": "X-A", "value": "bottom" }],
          "params": [
            { "name": "id", "decorator": "Param", "key": "id", "pipes": [{ "kind": "parsePipe", "pipe": "ParseIntPipe" }],
              "metatype": { "kind": "global", "name": "Number" } },
            { "name": "token", "decorator": "Headers", "key": "X-Token", "pipes": [], "metatype": { "kind": "global", "name": "String" } }
          ],
          "async": true,
          "body": [
            { "kind": "return", "value": { "kind": "methodCall", "receiver": { "kind": "dependency", "name": "catsService" },
              "class": "CatsService", "method": "findOne", "args": [{ "kind": "local", "name": "id" }, { "kind": "local", "name": "token" }] } }
          ],
          "guards": [], "interceptors": [], "pipes": [], "metadata": [] },
        { "handler": "teapot", "httpMethod": "POST", "path": null,
          "source": { "file": "src/cats.controller.ts", "line": 15, "column": 3 },
          "httpCode": null, "headers": [], "params": [], "async": false,
          "body": [{ "kind": "throw", "exception": "HttpException", "status": 418,
                     "args": [{ "kind": "string", "value": "short and stout" }, { "kind": "number", "value": "418" }] }],
          "guards": [], "interceptors": [], "pipes": [], "metadata": [] }
      ],
      "guards": [], "interceptors": [], "pipes": [], "metadata": [] }
  ],
  "dtos": [],
  "entities": []
}"#;

const EXPECTED: &str = r#"// @generated by nest-ultrafast from the NestJS sources named below. Do not edit.
#![allow(unreachable_code, unused_labels, unused_variables, unused_mut, unused_assignments, unused_braces, non_snake_case, non_upper_case_globals, dead_code)]

use std::{process::ExitCode, sync::Arc};

use nest_ultrafast_runtime::prelude::*;

/// `CatsService` (src/cats.service.ts:4)
struct CatsService {
    /// `this.cats`
    f_cats: Field,
    /// `this.nextId`
    f_nextId: Field,
}

impl CatsService {
    /// `new` with the container's dependencies, then the field initializers.
    fn __new(deps: &[Injected]) -> Result<Instance, Thrown> {
        Ok(Arc::new(CatsService {
            f_cats: Field::new(Value::array(vec![])),
            f_nextId: Field::new(Value::Number(1.0)),
        }))
    }

    /// A method by name: `None` when the class has none of that name.
    fn __dispatch(instance: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {
        let this = di::cast::<CatsService>(instance);
        match method {
            "create" => Some(this.create(di::arg(&args, 0))),
            "findOne" => Some(this.find_one(di::arg(&args, 0))),
            _ => None,
        }
    }

    /// `CatsService.create()` (src/cats.service.ts:8)
    fn create(self: &Arc<Self>, mut s0: Value) -> Outcome {
        let this = self;
        let mut s1: Value = Value::Undefined;
        let (t0, t1) = js::update(&this.f_nextId.get(), 1.0)?;
        this.f_nextId.set(t1.clone());
        s1 = { let mut o = Object::new(); js::put(&mut o, "id", t0.clone()); js::spread_into(&mut o, &s0.clone()); Value::from_object(o) };
        let t2 = this.f_cats.get();
        js::method_of(&t2, "push")?;
        let _ = js::push(&t2, "this.cats.push", vec![s1.clone()])?;
        return Ok(s1.clone());
    }

    /// `CatsService.findOne()` (src/cats.service.ts:14)
    fn find_one(self: &Arc<Self>, mut s0: Value) -> Outcome {
        let this = Arc::clone(self);
        Ok(js::async_fn(async move {
            let this = &this;
            let mut s2: Value = Value::Undefined;
            let _ = js::console_log(&[Value::str("find"), s0.clone()])?;
            let t0 = this.f_cats.get();
            js::method_of(&t0, "find")?;
            s2 = js::await_value(js::promise_resolve(js::find(&t0, "this.cats.find", |mut s1: Value, _: Value, _: Value| -> Result<Value, Thrown> { return Ok(Value::Bool(js::strict_equals(&js::get(&s1.clone(), "id")?, &s0.clone()))); })?)).await?;
            if (Value::Bool(!(s2.clone()).truthy())).truthy() {
                return Err(Thrown::builtin(404, "Not Found", &[js::template(&["Cat ", " not found"], &[s0.clone()])?]));
            }
            return Ok(s2.clone());
        }))
    }
}

/// `AppController` (src/app.controller.ts:3)
struct AppController {
    /// dependency 0: `CatsService`
    d0: Arc<CatsService>,
}

impl AppController {
    /// `new` with the container's dependencies, then the field initializers.
    fn __new(deps: &[Injected]) -> Result<Instance, Thrown> {
        Ok(Arc::new(AppController {
            d0: di::dep(deps, 0),
        }))
    }

    /// `AppController.getHello()` (src/app.controller.ts:9)
    fn get_hello(self: &Arc<Self>) -> Outcome {
        let this = self;
        return Ok(Value::str("Hello \"World\"!"));
    }

    /// `AppController.onModuleInit()` (src/app.controller.ts:6)
    fn on_module_init(self: &Arc<Self>) -> Outcome {
        let this = self;
        return nest_ultrafast_runtime::stack::room(|| -> Outcome {
        nest_ultrafast_runtime::stack::check()?;
        let _ = this.d0.create(Value::object(vec![("name", Value::str("Tom"))]))?;
        Ok(Value::Undefined)
        });
    }
}

/// `CatsController` (src/cats.controller.ts:3)
struct CatsController {
    /// dependency 0: `CatsService`
    d0: Arc<CatsService>,
}

impl CatsController {
    /// `new` with the container's dependencies, then the field initializers.
    fn __new(deps: &[Injected]) -> Result<Instance, Thrown> {
        Ok(Arc::new(CatsController {
            d0: di::dep(deps, 0),
        }))
    }

    /// `CatsController.findOne()` (src/cats.controller.ts:7)
    fn find_one(self: &Arc<Self>, mut s0: Value, mut s1: Value) -> Outcome {
        let this = Arc::clone(self);
        Ok(js::async_fn(async move {
            let this = &this;
            nest_ultrafast_runtime::stack::check()?;
            return Ok({ let a0 = s0.clone(); let _ = s1.clone(); this.d0.find_one(a0)? });
        }))
    }

    /// `CatsController.teapot()` (src/cats.controller.ts:15)
    fn teapot(self: &Arc<Self>) -> Outcome {
        let this = self;
        return Err(Thrown::http_exception(Value::str("short and stout"), 418, None));
    }
}

/// `bootstrap()`: `NestFactory.create()`, then `app.listen(...)`.
fn main() -> ExitCode {
    nest_ultrafast_runtime::releases::set(nest_ultrafast_runtime::releases::Releases { prefix_not_found: true, excluded_not_found: true, builtin_error_code: true, uuid_v3_variant: true, uuid_all: true, console_logger_1211: true, logger_args: true, strip_falsy_constructor: true, express_53: true, property_hierarchy: true, flush_on_init_failure: true, listen_flush: true, filter_error_code: true, json_content_type: true, object_body_warning: true, sse_message_copy: true, sse_error_event: true, schema_path_keys: true, schema_messages_cut: true, schema_items_in_turn: true, render_copies: true, to_html_checked: true, view_settings_checked: true, closes_on_shutdown: true, });
    let graph = Graph {
        classes: vec![
            /* 0 */ ClassDef::new("CatsService", vec![]),
            /* 1 */ ClassDef::new("AppController", vec![Dep::new(Token::Class(0))]),
            /* 2 */ ClassDef::new("CatsController", vec![Dep::new(Token::Class(0))]),
        ],
        modules: vec![
            /* 0 */ ModuleDef::new("AppModule").imports(vec![Entry::Defined(1)]).providers(vec![]).controllers(vec![Entry::Defined(1)]).exports(vec![]).injectables(vec![]).enhancers(vec![]),
            /* 1 */ ModuleDef::new("CatsModule").imports(vec![]).providers(vec![Entry::Defined(ProviderDef::new(Token::Class(0), Provide::Class(0)))]).controllers(vec![Entry::Defined(2)]).exports(vec![Entry::Defined(Export::Token(Token::Class(0)))]).injectables(vec![]).enhancers(vec![]),
        ],
        symbols: vec![],
    };
    let classes = vec![
        Factory::new(CatsService::__new).dispatch(CatsService::__dispatch),
        Factory::new(AppController::__new).on_module_init(|i| di::cast::<AppController>(i).on_module_init()),
        Factory::new(CatsController::__new),
    ];
    let values: Vec<di::ValueFn> = vec![
    ];
    let factories: Vec<di::FactoryFn> = vec![
    ];
    let code = Code { classes, values, factories };
    let _ = nest_ultrafast_runtime::log::start(None, false);
    let container = match Container::create(&graph, code) {
        Ok(container) => container,
        Err(error) => {
            if let nest_ultrafast_runtime::boot::Zone::Ended = nest_ultrafast_runtime::boot::create_failed(&error.message) { return ExitCode::FAILURE; }
            eprintln!("nest-ultrafast: {}", error.message);
            return ExitCode::FAILURE;
        }
    };
    if let Err(message) = container.init() {
        eprintln!("nest-ultrafast: {message}");
        return ExitCode::FAILURE;
    }
    let app_controller = container.controller::<AppController>(0, 1);
    let cats_controller = container.controller::<CatsController>(1, 2);
    let e0: pipeline::Pipe = validation::validation_pipe(validation::Options { transform: false, disable_error_messages: false, whitelist: Some(true), forbid_non_whitelisted: None, forbid_unknown_values: None, skip_missing_properties: None, stop_at_first_error: None, validate_custom_decorators: false });
    let e1: pipeline::Pipe = pipeline::parse_pipe(|v| pipes::parse_int(v, pipes::Options::new(400, "Bad Request", false)));
    App::new(Port::env_or("PORT", 3000))
        .route(Route::pipeline(Method::Get, "/", 200, Handler { route: Arc::new(RouteInfo { class_name: "AppController", handler_name: "getHello", class_metadata: Metadata::new(vec![]), handler_metadata: Metadata::new(vec![]) }), guards: vec![], interceptors: vec![], params: vec![], arity: 0, call: Box::new({ let c = Arc::clone(&app_controller); move |args: Vec<Value>| c.get_hello() }) }))
        .route(Route::pipeline(Method::Get, "/cats/:id", 202, Handler { route: Arc::new(RouteInfo { class_name: "CatsController", handler_name: "findOne", class_metadata: Metadata::new(vec![]), handler_metadata: Metadata::new(vec![]) }), guards: vec![], interceptors: vec![], params: vec![ParamSpec { index: 1, extract: Extract::Request(Box::new(|req: &Request| req.header("x-token"))), metadata: ArgumentMetadata { param_type: ParamType::Headers, data: Some("X-Token"), metatype: Metatype::Global("String"), schema: None }, pipes: vec![] }, ParamSpec { index: 0, extract: Extract::Request(Box::new(|req: &Request| req.param("id"))), metadata: ArgumentMetadata { param_type: ParamType::Param, data: Some("id"), metatype: Metatype::Global("Number"), schema: None }, pipes: vec![e0.clone(), e1.clone()] }], arity: 2, call: Box::new({ let c = Arc::clone(&cats_controller); move |args: Vec<Value>| c.find_one(args[0].clone(), args[1].clone()) }) }).header("X-A", "bottom").header("X-A", "top"))
        .route(Route::pipeline(Method::Post, "/cats", 201, Handler { route: Arc::new(RouteInfo { class_name: "CatsController", handler_name: "teapot", class_metadata: Metadata::new(vec![]), handler_metadata: Metadata::new(vec![]) }), guards: vec![], interceptors: vec![], params: vec![], arity: 0, call: Box::new({ let c = Arc::clone(&cats_controller); move |args: Vec<Value>| c.teapot() }) }))
        .run()
}
"#;

#[test]
fn generates_classes_container_and_route_table() {
    let program = parse_ir(IR).expect("valid IR");
    assert_eq!(check(&program).unwrap(), vec![]);
    assert_eq!(native(&program).expect("generates"), EXPECTED);
}

#[test]
fn reports_wiring_nest_rejects_at_its_source() {
    // CatsModule stops exporting CatsService, which AppController needs.
    let program = parse_ir(&IR.replace(
        r#""exports": [{ "token": { "kind": "class", "id": "CatsService", "name": "CatsService" }, "name": "CatsService", "source": { "file": "src/cats.module.ts", "line": 8, "column": 14 } }]"#,
        r#""exports": []"#,
    ))
    .expect("valid IR");
    let diagnostics = check(&program).unwrap();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic.code, "NU0009");
    assert_eq!(
        (diagnostic.file.as_str(), diagnostic.line, diagnostic.column),
        ("src/app.controller.ts", 4, 15)
    );
    assert_eq!(
        diagnostic.message,
        "Nest can't resolve dependencies of the AppController (?). Please make sure that the argument \
         CatsService at index [0] is available in the AppModule module."
    );
    assert!(
        diagnostic
            .help
            .as_deref()
            .unwrap()
            .starts_with("Potential solutions:\n- Is AppModule a valid NestJS module?\n"),
        "{diagnostic:?}"
    );
    assert!(
        native(&program)
            .unwrap_err()
            .contains("Nest can't resolve dependencies")
    );
}

#[test]
fn reports_undefined_imports_at_the_entry() {
    let program = parse_ir(&IR.replace(
        r#""imports": [{ "class": "CatsModule", "name": "CatsModule","#,
        r#""imports": [{ "class": null, "name": "CatsModule","#,
    ))
    .expect("valid IR");
    let diagnostics = check(&program).unwrap();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(
        diagnostics[0].message,
        "Nest cannot create the AppModule instance.\nThe module at index [0] of the AppModule \"imports\" array is undefined."
    );
    assert_eq!((diagnostics[0].line, diagnostics[0].column), (6, 14));
    assert!(
        diagnostics[0]
            .help
            .as_deref()
            .unwrap()
            .ends_with("Scope []")
    );
}

#[test]
fn rejects_other_ir_versions() {
    let error = parse_ir(&IR.replace("\"irVersion\": 39", "\"irVersion\": 7")).unwrap_err();
    assert!(error.contains("IR version 7"), "{error}");
}

#[test]
fn rejects_unknown_fields() {
    let error =
        parse_ir(&IR.replace("\"irVersion\": 39", "\"irVersion\": 39, \"extra\": 0")).unwrap_err();
    assert!(error.contains("unknown field"), "{error}");
}

#[test]
fn rejects_unknown_exception_classes() {
    let program = parse_ir(&IR.replace("NotFoundException", "MadeUpException")).expect("valid IR");
    let error = native(&program).unwrap_err();
    assert!(error.contains("MadeUpException"), "{error}");
}

#[test]
fn reports_a_value_where_methods_are_called() {
    // CatsModule provides CatsService as a value; the controllers call its methods.
    let program = parse_ir(&IR.replace(
        r#"{ "kind": "class", "class": "CatsService", "name": "CatsService", "source": { "file": "src/cats.module.ts", "line": 6, "column": 16 } }"#,
        r#"{ "kind": "useValue", "token": { "kind": "class", "id": "CatsService", "name": "CatsService" }, "value": { "kind": "null" }, "source": { "file": "src/cats.module.ts", "line": 6, "column": 16 } }"#,
    ))
    .expect("valid IR");
    let diagnostics = check(&program).unwrap();
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    assert_eq!(diagnostics[0].code, "NU0005");
    assert_eq!(
        (diagnostics[0].file.as_str(), diagnostics[0].line),
        ("src/app.controller.ts", 4)
    );
    assert!(
        diagnostics[0]
            .message
            .starts_with("`cats` is an object whose methods are called here, but `CatsService` is provided by a value"),
        "{diagnostics:?}"
    );
}

/// `ServeStaticModule.forRoot({ rootPath: join(__dirname, '..', 'client'), exclude })`
/// imported before `CatsModule`, as the frontend's package module records it.
fn with_serve_static(version: &str, exclude: &str) -> String {
    let module = format!(
        r#"    {{ "id": "ServeStaticModule", "name": "ServeStaticModule", "metatype": "ServeStaticModule", "source": {{ "file": "src/app.module.ts", "line": 9, "column": 5 }},
      "global": false, "dynamicImports": 0, "args": [], "imports": [], "providers": [], "controllers": [], "exports": [], "enhancers": [],
      "package": {{ "specifier": "@nestjs/serve-static", "version": "{version}", "export": "ServeStaticModule", "method": "forRoot",
        "options": [{{ "rootPath": {{ "base": "app", "path": "client" }}, "exclude": ["{exclude}"] }}] }} }}"#
    );
    IR.replacen(
        r#""imports": [{ "class": "CatsModule""#,
        r#""imports": [{ "class": "ServeStaticModule", "name": "ServeStaticModule.forRoot({...})", "source": { "file": "src/app.module.ts", "line": 9, "column": 5 } }, { "class": "CatsModule""#,
        1,
    )
    .replacen("\n  ],\n  \"providers\": [", &format!(",\n{module}\n  ],\n  \"providers\": ["), 1)
}

#[test]
fn a_package_module_mounts_its_middleware_after_the_routes() {
    let program = parse_ir(&with_serve_static("12.1.1", "/api/{*rest}")).expect("valid IR");
    assert_eq!(check(&program).expect("checks"), vec![]);
    let main_rs = native(&program).expect("generates");
    let layers = main_rs.find("        .layers(packages::serve_static::register(vec![packages::serve_static::Options { root_path: FsPath::app(\"client\"), exclude: vec![\"/api/{*rest}\".to_owned()], ..Default::default() }], \"\"))").expect("mounts serve-static");
    let last_route = main_rs.rfind(".route(Route::pipeline(").expect("routes");
    assert!(last_route < layers, "after the routes:\n{main_rs}");
}

#[test]
fn package_versions_and_options_the_build_cannot_reproduce_are_located_errors() {
    let program = parse_ir(&with_serve_static("12.0.0", "/api/{*rest}")).expect("valid IR");
    let diagnostics = check(&program).expect("checks");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "NU0010");
    assert_eq!(
        diagnostics[0].message,
        "`@nestjs/serve-static` 12.0.0 is installed; nest-ultrafast supports >=12.1.1 <13.0.0"
    );
    assert_eq!(
        (diagnostics[0].file.as_str(), diagnostics[0].line),
        ("src/app.module.ts", 9)
    );

    let program = parse_ir(&with_serve_static("12.1.1", "/api/{")).expect("valid IR");
    let diagnostics = check(&program).expect("checks");
    assert_eq!(diagnostics.len(), 1);
    assert!(
        diagnostics[0].message.starts_with(
            "`exclude` entry \"/api/{\" of `ServeStaticModule.forRoot()` is not a path: "
        ),
        "{}",
        diagnostics[0].message
    );
}
