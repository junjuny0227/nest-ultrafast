//! Codegen from a hand-written IR document to the expected Rust text, and the wiring
//! diagnostics of the same document with its dependency injection broken.

use nest_ultrafast_translate::{check, generate, parse_ir};

const IR: &str = r#"{
  "irVersion": 4,
  "bootstrap": {
    "rootModule": "AppModule",
    "port": { "kind": "env", "name": "PORT", "default": 3000, "fallback": "nullish" },
    "source": { "file": "src/main.ts", "line": 4, "column": 1 }
  },
  "modules": [
    { "id": "AppModule", "name": "AppModule", "source": { "file": "src/app.module.ts", "line": 5, "column": 14 },
      "imports": [{ "class": "CatsModule", "name": "CatsModule", "source": { "file": "src/app.module.ts", "line": 6, "column": 14 } }],
      "providers": [],
      "controllers": [{ "class": "AppController", "name": "AppController", "source": { "file": "src/app.module.ts", "line": 7, "column": 18 } }],
      "exports": [] },
    { "id": "CatsModule", "name": "CatsModule", "source": { "file": "src/cats.module.ts", "line": 5, "column": 14 },
      "imports": [],
      "providers": [{ "class": "CatsService", "name": "CatsService", "source": { "file": "src/cats.module.ts", "line": 6, "column": 16 } }],
      "controllers": [{ "class": "CatsController", "name": "CatsController", "source": { "file": "src/cats.module.ts", "line": 7, "column": 18 } }],
      "exports": [{ "class": "CatsService", "name": "CatsService", "source": { "file": "src/cats.module.ts", "line": 8, "column": 14 } }] }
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
      "deps": [{ "name": "cats", "token": { "kind": "class", "id": "CatsService", "name": "CatsService" }, "source": { "file": "src/app.controller.ts", "line": 4, "column": 15 } }],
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
          "body": [{ "kind": "return", "value": { "kind": "string", "value": "Hello \"World\"!" } }] }
      ] },
    { "id": "CatsController", "name": "CatsController", "path": "cats",
      "source": { "file": "src/cats.controller.ts", "line": 3, "column": 14 },
      "deps": [{ "name": "catsService", "token": { "kind": "class", "id": "CatsService", "name": "CatsService" }, "source": { "file": "src/cats.controller.ts", "line": 4, "column": 15 } }],
      "fields": [],
      "methods": [],
      "routes": [
        { "handler": "findOne", "httpMethod": "GET", "path": ":id",
          "source": { "file": "src/cats.controller.ts", "line": 7, "column": 3 },
          "httpCode": 202,
          "headers": [{ "name": "X-A", "value": "top" }, { "name": "X-A", "value": "bottom" }],
          "params": [
            { "name": "id", "decorator": "Param", "key": "id", "pipes": ["ParseIntPipe"] },
            { "name": "token", "decorator": "Headers", "key": "X-Token", "pipes": [] }
          ],
          "async": true,
          "body": [
            { "kind": "return", "value": { "kind": "methodCall", "receiver": { "kind": "dependency", "name": "catsService" },
              "class": "CatsService", "method": "findOne", "args": [{ "kind": "local", "name": "id" }, { "kind": "local", "name": "token" }] } }
          ] },
        { "handler": "teapot", "httpMethod": "POST", "path": null,
          "source": { "file": "src/cats.controller.ts", "line": 15, "column": 3 },
          "httpCode": null, "headers": [], "params": [], "async": false,
          "body": [{ "kind": "throw", "exception": "HttpException", "status": 418,
                     "args": [{ "kind": "string", "value": "short and stout" }, { "kind": "number", "value": "418" }] }] }
      ] }
  ]
}"#;

const EXPECTED: &str = r#"// @generated by nest-ultrafast from the NestJS sources named below. Do not edit.
#![allow(unreachable_code, unused_variables, unused_mut, non_snake_case, dead_code)]

use std::{process::ExitCode, sync::Arc};

use nest_ultrafast_runtime::prelude::*;

/// `CatsService` (src/cats.service.ts:4)
struct CatsService {
    /// `this.cats` (src/cats.service.ts:5)
    f_cats: Field,
    /// `this.nextId` (src/cats.service.ts:6)
    f_nextId: Field,
}

impl CatsService {
    /// `new` with the container's dependencies, then the field initializers.
    fn __new(deps: &[Instance]) -> Result<Instance, Thrown> {
        Ok(Arc::new(CatsService {
            f_cats: Field::new(Value::array(vec![])),
            f_nextId: Field::new(Value::Number(1.0)),
        }))
    }

    /// `create()` (src/cats.service.ts:8)
    fn create(self: &Arc<Self>, mut v_cat: Value) -> Outcome {
        let this = self;
        let v_created = { let mut o = Object::new(); js::put(&mut o, "id", { let (old, new) = js::update(&this.f_nextId.get(), 1.0)?; this.f_nextId.set(new.clone()); old }); js::spread_into(&mut o, &v_cat.clone()); Value::from_object(o) };
        let _ = { let o = this.f_cats.get(); js::method_of(&o, "push")?; js::push(&o, "this.cats.push", vec![v_created.clone()])? };
        return Ok(v_created.clone());
        Ok(Value::Undefined)
    }

    /// `findOne()` (src/cats.service.ts:14)
    fn find_one(self: &Arc<Self>, mut v_id: Value) -> Outcome {
        let this = Arc::clone(self);
        Ok(js::async_fn(async move {
            let this = &this;
            let _ = js::console_log(&[Value::str("find"), v_id.clone()])?;
            let v_cat = js::await_value(js::promise_resolve({ let o = this.f_cats.get(); js::method_of(&o, "find")?; js::find(&o, "this.cats.find", |mut v_c: Value, _: Value, _: Value| -> Result<Value, Thrown> { return Ok(Value::Bool(js::strict_equals(&js::get(&v_c.clone(), "id")?, &v_id.clone()))); Ok(Value::Undefined) })? })).await?;
            if (Value::Bool(!(v_cat.clone()).truthy())).truthy() {
                return Err(Thrown::builtin(404, "Not Found", &[js::template(&["Cat ", " not found"], &[v_id.clone()])?]));
            }
            return Ok(v_cat.clone());
            Ok(Value::Undefined)
        }))
    }
}

/// `AppController` (src/app.controller.ts:3)
struct AppController {
    /// `this.cats` (src/app.controller.ts:4)
    d_cats: Arc<CatsService>,
}

impl AppController {
    /// `new` with the container's dependencies, then the field initializers.
    fn __new(deps: &[Instance]) -> Result<Instance, Thrown> {
        Ok(Arc::new(AppController {
            d_cats: di::dep(deps, 0),
        }))
    }

    /// `@Get()` getHello (src/app.controller.ts:9)
    fn get_hello(self: &Arc<Self>) -> Outcome {
        let this = self;
        return Ok(Value::str("Hello \"World\"!"));
        Ok(Value::Undefined)
    }

    /// `onModuleInit()` (src/app.controller.ts:6)
    fn on_module_init(self: &Arc<Self>) -> Outcome {
        let this = self;
        let _ = this.d_cats.create(Value::object(vec![("name", Value::str("Tom"))]))?;
        Ok(Value::Undefined)
    }
}

/// `CatsController` (src/cats.controller.ts:3)
struct CatsController {
    /// `this.catsService` (src/cats.controller.ts:4)
    d_catsService: Arc<CatsService>,
}

impl CatsController {
    /// `new` with the container's dependencies, then the field initializers.
    fn __new(deps: &[Instance]) -> Result<Instance, Thrown> {
        Ok(Arc::new(CatsController {
            d_catsService: di::dep(deps, 0),
        }))
    }

    /// `@Get(":id")` findOne (src/cats.controller.ts:7)
    fn find_one(self: &Arc<Self>, mut v_id: Value, mut v_token: Value) -> Outcome {
        let this = Arc::clone(self);
        Ok(js::async_fn(async move {
            let this = &this;
            return Ok({ let a0 = v_id.clone(); let _ = v_token.clone(); this.d_catsService.find_one(a0)? });
            Ok(Value::Undefined)
        }))
    }

    /// `@Post()` teapot (src/cats.controller.ts:15)
    fn teapot(self: &Arc<Self>) -> Outcome {
        let this = self;
        return Err(Thrown::http_exception(Value::str("short and stout"), 418, None));
        Ok(Value::Undefined)
    }
}

/// `bootstrap()` (src/main.ts:4): `NestFactory.create(AppModule)`, then `app.listen(...)`.
fn main() -> ExitCode {
    let graph = Graph {
        classes: vec![
            /* 0 */ ClassDef::new("CatsService", vec![]),
            /* 1 */ ClassDef::new("AppController", vec![Dep::Class(0)]),
            /* 2 */ ClassDef::new("CatsController", vec![Dep::Class(0)]),
        ],
        modules: vec![
            /* 0 */ ModuleDef::new("AppModule").imports(vec![Entry::Defined(1)]).providers(vec![]).controllers(vec![Entry::Defined(1)]).exports(vec![]),
            /* 1 */ ModuleDef::new("CatsModule").imports(vec![]).providers(vec![Entry::Defined(0)]).controllers(vec![Entry::Defined(2)]).exports(vec![Entry::Defined(Export::Provider(0))]),
        ],
    };
    let factories = vec![
        Factory::new(CatsService::__new),
        Factory::new(AppController::__new).on_module_init(|i| di::cast::<AppController>(i).on_module_init()),
        Factory::new(CatsController::__new),
    ];
    let container = match Container::start(&graph, factories) {
        Ok(container) => container,
        Err(message) => {
            eprintln!("nest-ultrafast: {message}");
            return ExitCode::FAILURE;
        }
    };
    let app_controller = container.controller::<AppController>(0, 1);
    let cats_controller = container.controller::<CatsController>(1, 2);
    App::new(Port::env_or("PORT", 3000))
        .route(Route::new(Method::Get, "/", 200, { let c = Arc::clone(&app_controller); move |req: &Request<'_>| c.get_hello() }))
        .route(Route::new(Method::Get, "/cats/:id", 202, { let c = Arc::clone(&cats_controller); move |req: &Request<'_>| c.find_one(pipes::parse_int(req.param("id"))?, req.header("x-token")) }).header("X-A", "bottom").header("X-A", "top"))
        .route(Route::new(Method::Post, "/cats", 201, { let c = Arc::clone(&cats_controller); move |req: &Request<'_>| c.teapot() }))
        .run()
}
"#;

#[test]
fn generates_classes_container_and_route_table() {
    let program = parse_ir(IR).expect("valid IR");
    assert_eq!(check(&program).unwrap(), vec![]);
    assert_eq!(generate(&program).expect("generates"), EXPECTED);
}

#[test]
fn reports_wiring_nest_rejects_at_its_source() {
    // CatsModule stops exporting CatsService, which AppController needs.
    let program = parse_ir(&IR.replace(
        r#""exports": [{ "class": "CatsService", "name": "CatsService", "source": { "file": "src/cats.module.ts", "line": 8, "column": 14 } }]"#,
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
        generate(&program)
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
    let error = parse_ir(&IR.replace("\"irVersion\": 4", "\"irVersion\": 3")).unwrap_err();
    assert!(error.contains("IR version 3"), "{error}");
}

#[test]
fn rejects_unknown_fields() {
    let error =
        parse_ir(&IR.replace("\"irVersion\": 4", "\"irVersion\": 4, \"extra\": 0")).unwrap_err();
    assert!(error.contains("unknown field"), "{error}");
}

#[test]
fn rejects_unknown_exception_classes() {
    let program = parse_ir(&IR.replace("NotFoundException", "MadeUpException")).expect("valid IR");
    let error = generate(&program).unwrap_err();
    assert!(error.contains("MadeUpException"), "{error}");
}
