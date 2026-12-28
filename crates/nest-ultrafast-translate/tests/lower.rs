//! Lowering a hand-written IR document (the one of `codegen.rs`) to LIR: what the
//! program says, and the located `NU0011` diagnostics for what the engine cannot run.

use nest_ultrafast_lir::{self as lir, Op};
use nest_ultrafast_translate::{lower, parse_ir};

const IR: &str = r#"{
  "irVersion": 40,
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

/// The IR with an edit (as JSON).
fn ir(edit: impl FnOnce(&mut serde_json::Value)) -> nest_ultrafast_translate::Program {
    let mut json: serde_json::Value = serde_json::from_str(IR).unwrap();
    edit(&mut json);
    parse_ir(&json.to_string()).unwrap()
}

fn without_global_pipe(json: &mut serde_json::Value) {
    json["bootstrap"]["globals"] = serde_json::json!([]);
}

fn lowered() -> lir::Program {
    lower(&ir(without_global_pipe)).unwrap().unwrap()
}

fn function<'p>(program: &'p lir::Program, name: &str) -> &'p lir::Function {
    program
        .functions
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no function {name}"))
}

#[test]
fn routes_follow_nest_registration_order_and_parameter_order() {
    let program = lowered();
    let routes: Vec<(&str, u16, &str)> = program
        .routes
        .iter()
        .map(|r| (r.path.as_str(), r.status, r.handler_name.as_str()))
        .collect();
    // Modules in the container's order (the native backend's `mapped_routes`), then
    // declaration order.
    assert_eq!(
        routes,
        vec![
            ("/", 200, "getHello"),
            ("/cats/:id", 202, "findOne"),
            ("/cats", 201, "teapot")
        ]
    );
    let find = &program.routes[1];
    // The topmost `@Header()` is set last.
    let headers: Vec<&str> = find.headers.iter().map(|h| h.value.as_str()).collect();
    assert_eq!(headers, vec!["bottom", "top"]);
    // The last parameter first; `@Headers('X-Token')` reads the lower-cased name and
    // gets no pipes; `@Param('id', ParseIntPipe)` keeps its pipe.
    assert_eq!(find.params[0].index, 1);
    assert_eq!(
        find.params[0].extract,
        lir::Extract::Header {
            name: "x-token".into()
        }
    );
    assert_eq!(find.params[0].data.as_deref(), Some("X-Token"));
    assert!(find.params[0].pipes.is_empty());
    assert_eq!(
        find.params[1].pipes,
        vec![lir::Enhancer::ParsePipe {
            pipe: lir::ParsePipe::Int,
            options: lir::ParseOptions::default(),
        }]
    );
    assert_eq!(find.arity, 2);
}

#[test]
fn classes_hold_fields_hooks_and_methods_by_name() {
    let program = lowered();
    let cats = &program.classes[0];
    assert_eq!(cats.name, "CatsService");
    let fields: Vec<&str> = cats.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(fields, vec!["cats", "nextId"]);
    let methods: Vec<&str> = cats
        .dispatch
        .as_ref()
        .unwrap()
        .iter()
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(methods, vec!["create", "findOne"]);
    let app = program
        .classes
        .iter()
        .find(|c| c.name == "AppController")
        .unwrap();
    assert_eq!(app.hooks.len(), 1);
    assert_eq!(app.hooks[0].hook, lir::Hook::OnModuleInit);
    assert!(app.dispatch.is_none());
}

#[test]
fn bodies_become_stack_code() {
    let program = lowered();
    // `return this.catsService.findOne(id, token)`: a static call on the dependency.
    let find = function(&program, "CatsController.findOne");
    assert!(find.is_async);
    assert_eq!(
        find.code,
        vec![
            Op::Load { slot: 0 },
            Op::Load { slot: 1 },
            Op::Call {
                function: function_index(&program, "CatsService.findOne"),
                receiver: lir::Receiver::Dep { index: 0 },
                argc: 2
            },
            Op::Return,
        ]
    );
    // `throw new HttpException('short and stout', 418)`: the status is the constant,
    // the second argument is not evaluated.
    let teapot = function(&program, "CatsController.teapot");
    assert_eq!(
        teapot.code,
        vec![
            Op::String {
                value: "short and stout".into()
            },
            Op::ThrowHttp {
                status: 418,
                options: false
            },
        ]
    );
    // `this.cats.find((c) => c.id === id)` runs a closure on the method's own slots.
    let find_one = function(&program, "CatsService.findOne");
    assert_eq!(find_one.closures.len(), 1);
    assert_eq!(find_one.closures[0].params, vec![1]);
    assert!(find_one.code.contains(&Op::Await));
}

#[test]
fn process_env_reads_are_a_global_call() {
    // `return process.env.APP_NAME` in the teapot route.
    let program = lower(&ir(|json| {
        without_global_pipe(json);
        for controller in json["controllers"].as_array_mut().unwrap() {
            for route in controller["routes"].as_array_mut().unwrap() {
                if route["handler"] == "teapot" {
                    route["body"] = serde_json::json!([{ "kind": "return", "value": {
                        "kind": "call", "callee": "process.env",
                        "args": [{ "kind": "string", "value": "APP_NAME" }] } }]);
                }
            }
        }
    }))
    .unwrap()
    .unwrap();
    assert_eq!(
        function(&program, "CatsController.teapot").code,
        vec![
            Op::String {
                value: "APP_NAME".into()
            },
            Op::CallGlobal {
                function: lir::GlobalFunction::ProcessEnv,
                argc: 1
            },
            Op::Return,
        ]
    );
}

fn function_index(program: &lir::Program, name: &str) -> u32 {
    program
        .functions
        .iter()
        .position(|f| f.name == name)
        .unwrap() as u32
}

#[test]
fn the_program_round_trips_and_verifies() {
    let program = lowered();
    let decoded = lir::decode(&lir::encode(&program)).unwrap();
    assert_eq!(lir::encode(&decoded), lir::encode(&program));
}

#[test]
fn enhancers_are_lowered_in_nest_order_with_their_arguments() {
    // The global `ValidationPipe`, then a guard class with `canActivate(context)` on
    // the route: the guard's method gets the context, the pipe applies to every
    // pipeable parameter before the parameter's own pipes.
    let program = lower(&ir(|json| {
        let methods = &mut json["providers"][0]["methods"];
        methods.as_array_mut().unwrap().push(serde_json::json!({
            "name": "canActivate", "params": ["context"], "paramKinds": ["context"], "async": false,
            "source": { "file": "src/cats.service.ts", "line": 20, "column": 3 },
            "body": [{ "kind": "return", "value": { "kind": "contextName", "context": "context", "target": "handler" } }]
        }));
        let route = &mut json["controllers"][1]["routes"][0];
        route["guards"] = serde_json::json!([{ "kind": "class", "class": "CatsService" }]);
    }))
    .unwrap()
    .unwrap();
    let find = &program.routes[1];
    let can_activate = function_index(&program, "CatsService.canActivate");
    assert_eq!(
        find.guards,
        vec![lir::Enhancer::Class {
            module: 1,
            class: 0,
            role: lir::Role::Injectable,
            method: can_activate,
            args: vec![lir::EnhancerArg::Context],
        }]
    );
    assert_eq!(
        find.params[1].pipes[0],
        lir::Enhancer::ValidationPipe {
            exception_factory: None,
            options: lir::ValidationOptions {
                whitelist: Some(true),
                ..Default::default()
            }
        }
    );
    assert!(matches!(
        find.params[1].pipes[1],
        lir::Enhancer::ParsePipe { .. }
    ));
    // `@Headers()` gets no pipes, not even the global ones.
    assert!(find.params[0].pipes.is_empty());
    // The context is no value: its slot is named by the instruction that reads it.
    let guard = &program.functions[can_activate as usize];
    assert_eq!(guard.param_kinds, vec![lir::ParamKind::Context]);
    assert_eq!(
        guard.code,
        vec![
            Op::ContextName {
                param: 0,
                target: lir::ReflectTarget::Handler
            },
            Op::Return
        ]
    );
    // A provider's method that takes a context cannot be called by name.
    let names: Vec<&str> = program.classes[0]
        .dispatch
        .as_ref()
        .unwrap()
        .iter()
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(names, vec!["create", "findOne"]);
}

#[test]
fn what_the_engine_cannot_run_is_a_located_diagnostic() {
    // An arrow function as a value (not called, not a callback): nothing in LIR holds a
    // function as a value, so the build stops where the function is.
    let found = lower(&ir(|json| {
        without_global_pipe(json);
        let route = &mut json["controllers"][1]["routes"][1];
        route["body"] = serde_json::json!([{ "kind": "return", "value": { "kind": "arrow", "params": [], "body": [] } }]);
    }))
    .unwrap()
    .unwrap_err();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, "NU0011");
    assert!(
        found[0]
            .message
            .contains("an arrow function used as a value")
    );
    assert_eq!(
        (found[0].file.as_str(), found[0].line, found[0].column),
        ("src/cats.controller.ts", 15, 3)
    );
}
