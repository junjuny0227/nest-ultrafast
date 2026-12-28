//! End-to-end checks of `nest-ultrafast build` through the real TypeScript frontend: the
//! diagnostics both backends share and, with `--native`, the generated Rust (`engine.rs`
//! covers the default, engine mode).
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript and the
//! `@nestjs/*` type declarations the fixtures import).

use std::{path::PathBuf, process::Command};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn nest_ultrafast(args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(args)
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn unsupported_constructs_fail_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");

    let expected = [
        ("NU0006", "src/main.ts:6:3"),              // app.enableVersioning()
        ("NU0005", "src/app.module.ts:7:62"),       // durable
        ("NU0004", "src/cats.controller.ts:10:12"), // return this.cats
        ("NU0002", "src/cats.controller.ts:13:8"),  // '*rest'
        ("NU0003", "src/cats.controller.ts:14:24"), // ParseArrayPipe
        ("NU0001", "src/cats.controller.ts:19:3"),  // @Redirect
        ("NU0003", "src/cats.controller.ts:20:9"),  // @Next()
        ("NU0001", "src/cats.controller.ts:25:13"), // @HttpCode(42)
        ("NU0004", "src/cats.controller.ts:27:21"), // n.length ** 2
    ];
    for (code, location) in expected {
        assert!(
            stderr.contains(&format!("error[{code}]"))
                && stderr.contains(&format!("--> {location}")),
            "missing {code} at {location} in:\n{stderr}"
        );
    }
    // `static count = 0` (line 29) is a module-level value since M10.
    assert!(stderr.contains("(9 errors)"), "{stderr}");
    assert!(
        stderr.contains(
            "error[NU0003]: `@Next` is not supported yet\n  \
             --> src/cats.controller.ts:20:9\n   = help: "
        ),
        "{stderr}"
    );
}

#[test]
fn emit_prints_ir_and_generated_rust() {
    let app = repo().join("difftest/apps/hello-world");
    let (success, stdout, stderr) = nest_ultrafast(&[
        "build",
        "--native",
        "--emit",
        "--app",
        app.to_str().unwrap(),
    ]);
    assert!(success, "{stderr}");
    assert!(stdout.contains("\"irVersion\":40"), "{stdout}");
    assert!(
        stdout.contains("fn get_hello(self: &Arc<Self>) -> Outcome {"),
        "{stdout}"
    );
    assert!(
        stdout.contains("Route::pipeline(Method::Post, \"/items\", 201,"),
        "{stdout}"
    );
}

/// `--native` needs cargo; without it the build says that only `--native` does.
#[test]
fn native_without_cargo_says_rust_is_needed_only_for_native() {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("native-without-cargo");
    let _ = std::fs::remove_dir_all(&app);
    std::fs::create_dir_all(app.join("src")).unwrap();
    let hello = repo().join("difftest/apps/hello-world");
    for file in ["package.json", "tsconfig.json"] {
        std::fs::copy(hello.join(file), app.join(file)).unwrap();
    }
    for entry in std::fs::read_dir(hello.join("src")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), app.join("src").join(entry.file_name())).unwrap();
    }
    let missing = app.join("no-cargo-here");
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["build", "--native", "--app", app.to_str().unwrap()])
        .env("CARGO", &missing)
        .output()
        .expect("run nest-ultrafast");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains(&format!(
            "error: cannot run `{}`: Rust (cargo) is needed only for `--native` builds",
            missing.display()
        )),
        "{stderr}"
    );
    assert!(!app.join("dist/app").exists());
}

#[test]
fn emit_translates_parameters_pipes_and_handler_logic() {
    let app = repo().join("difftest/apps/params");
    let (success, stdout, stderr) = nest_ultrafast(&[
        "build",
        "--native",
        "--emit",
        "--app",
        app.to_str().unwrap(),
    ]);
    assert!(success, "{stderr}");
    for expected in [
        "let e0: pipeline::Pipe = pipeline::parse_pipe(|v| pipes::parse_int(v, pipes::Options::new(400, \"Bad Request\", false)));",
        "ParamSpec { index: 1, extract: Extract::Request(Box::new(|req: &Request| req.param(\"postId\"))), metadata: ArgumentMetadata { param_type: ParamType::Param, data: Some(\"postId\"), metatype: Metatype::Global(\"Number\"), schema: None }, pipes: vec![e0.clone()] }",
        "Route::pipeline(Method::Delete, \"/users/:id\", 204,",
        ".header(\"X-Custom\", \"bottom\").header(\"X-Custom\", \"top\")",
        "return Err(Thrown::builtin(401, \"Unauthorized\", &[]));",
        "req.header(\"x-token\")",
    ] {
        assert!(
            stdout.contains(expected),
            "missing {expected} in:\n{stdout}"
        );
    }
}

#[test]
fn emit_builds_the_container_and_stateful_services() {
    let app = repo().join("difftest/apps/di");
    let (success, stdout, stderr) = nest_ultrafast(&[
        "build",
        "--native",
        "--emit",
        "--app",
        app.to_str().unwrap(),
    ]);
    assert!(success, "{stderr}");
    for expected in [
        "d0: Arc<LoggerService>,",
        "f_cats: Field,",
        "ModuleDef::new(\"SharedModule\").imports(vec![Entry::Defined(3)]).providers(vec![]).controllers(vec![]).exports(vec![Entry::Defined(Export::Module(3))]).injectables(vec![]).enhancers(vec![]),",
        ".on_module_init(|i| di::cast::<CatsService>(i).on_module_init())",
        "let container = match Container::create(&graph, code) {",
        "this.d0.log(",
        "js::filter(&t0, \"this.cats.filter\", |mut s1: Value, _: Value, _: Value| -> Result<Value, Thrown> {",
    ] {
        assert!(
            stdout.contains(expected),
            "missing {expected} in:\n{stdout}"
        );
    }
}

#[test]
fn emit_translates_async_methods_to_the_microtask_queue() {
    let app = repo().join("difftest/apps/async");
    let (success, stdout, stderr) = nest_ultrafast(&[
        "build",
        "--native",
        "--emit",
        "--app",
        app.to_str().unwrap(),
    ]);
    assert!(success, "{stderr}");
    for expected in [
        "\"async\":true",
        "fn step(self: &Arc<Self>, mut s0: Value) -> Outcome {",
        "Ok(js::async_fn(async move {",
        "js::await_value(Value::Null).await?;",
        "js::promise_all(&Value::array(vec![",
        "js::console_log(&[",
    ] {
        assert!(
            stdout.contains(expected),
            "missing {expected} in:\n{stdout}"
        );
    }
}

#[test]
fn emit_translates_guards_interceptors_and_validation() {
    let app = repo().join("difftest/apps/pipeline");
    let (success, stdout, stderr) = nest_ultrafast(&[
        "build",
        "--native",
        "--emit",
        "--app",
        app.to_str().unwrap(),
    ]);
    assert!(success, "{stderr}");
    for expected in [
        "\"irVersion\":40",
        "container.instance::<AppGuard>(1, 3, di::Role::Enhancer)",
        "container.instance::<OuterInterceptor>(1, 4, di::Role::Enhancer)",
        ": pipeline::Pipe = validation::validation_pipe(",
        "Rule::Length(2.0, Some(5.0))",
        "Rule::Min(-1.5)",
        "reflect(Reflect::GetAllAndMerge",
        "rx_pipe(&s1.handle(),",
    ] {
        assert!(
            stdout.contains(expected),
            "missing {expected} in:\n{stdout}"
        );
    }
}

#[test]
fn emit_translates_custom_parameter_decorators_and_parse_pipe_options() {
    let app = repo().join("difftest/apps/params-custom");
    let (success, stdout, stderr) = nest_ultrafast(&[
        "build",
        "--native",
        "--emit",
        "--app",
        app.to_str().unwrap(),
    ]);
    assert!(success, "{stderr}");
    for expected in [
        "extract: Extract::Custom(Box::new({ move |ctx: &Arc<ExecutionContext>| -> Result<Value, Thrown> { let mut s0: Value = Value::str(\"email\"); let s1: Arc<ExecutionContext> = Arc::clone(ctx);",
        "metadata: ArgumentMetadata { param_type: ParamType::Custom, data: Some(\"email\"),",
        "pipeline::parse_pipe(|v| pipes::parse_uuid(v, Some(\"4\"), pipes::Options::new(400, \"Bad Request\", false)))",
        "pipeline::parse_pipe(|v| pipes::parse_int(v, pipes::Options::new(406, \"Not Acceptable\", false)))",
        "pipeline::parse_pipe(|v| pipes::parse_bool(v, pipes::Options::new(418, \"I'm a teapot\", true)))",
        "validate_custom_decorators: true",
    ] {
        assert!(
            stdout.contains(expected),
            "missing {expected} in:\n{stdout}"
        );
    }
}

/// Custom parameter decorators and parse pipe options outside what is translated: each
/// a diagnostic at the factory or the argument, and the route's body is not read.
#[test]
fn unsupported_parameter_forms_fail_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-params");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let expected = [
        (
            "NU0004",
            "src/decorators.ts:3:47",
            "async factories of `createParamDecorator()` are not supported yet",
        ),
        (
            "NU0004",
            "src/decorators.ts:5:89",
            "`request.subdomains` is not supported yet",
        ),
        (
            "NU0003",
            "src/decorators.ts:7:71",
            "the enhancers of `createParamDecorator()` are not supported yet",
        ),
        (
            "NU0003",
            "src/cats.controller.ts:24:12",
            "`constructor` is inherited from a JavaScript prototype; reading it is not supported",
        ),
        (
            "NU0003",
            "src/cats.controller.ts:29:12",
            "the data of `@Field()` must be a string literal here",
        ),
        (
            "NU0003",
            "src/cats.controller.ts:34:38",
            "`exceptionFactory` of `ParseUUIDPipe` is not supported yet (supported: errorHttpStatusCode, optional, version)",
        ),
        (
            "NU0003",
            "src/cats.controller.ts:39:58",
            "`errorHttpStatusCode` must be a status of Nest's `HttpErrorByCode` here (a number or an `HttpStatus` member)",
        ),
    ];
    for (code, location, message) in expected {
        assert!(
            stderr.contains(&format!("error[{code}]: {message}\n  --> {location}\n")),
            "missing {code} {message} at {location} in:\n{stderr}"
        );
    }
    assert!(stderr.contains("(7 errors)"), "{stderr}");
}

/// `Logger` forms outside what is translated: a context or options not known when the
/// application is built, objects, errors and `any`/`unknown` values as arguments, other
/// methods, and the logger as a value. Each a diagnostic at its location.
#[test]
fn unsupported_logger_forms_fail_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-logger");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let expected = [
        (
            "src/cats.controller.ts:8:39",
            "`this` is not supported here",
        ),
        (
            "src/cats.controller.ts:9:59",
            "the `timestamp` option must be `true` or `false` written here",
        ),
        (
            "src/cats.controller.ts:10:54",
            "the options of `new Logger(context, options)` must be written here: `{ timestamp: true }`",
        ),
        (
            "src/cats.controller.ts:14:21",
            "printing an object or an error with Nest's logger is not supported yet: `ConsoleLogger` prints an object with `util.inspect` (a plain object after the message as structured params) and an error with its stack",
        ),
        (
            "src/cats.controller.ts:20:21",
            "a `Logger` argument typed `any` or `unknown` is not supported: it may hold an error or an object, which Nest's `ConsoleLogger` prints with its stack or with `util.inspect`, and nest-ultrafast does not reproduce those",
        ),
        (
            "src/cats.controller.ts:25:33",
            "a `Logger` argument typed `any` or `unknown` is not supported: it may hold an error or an object, which Nest's `ConsoleLogger` prints with its stack or with `util.inspect`, and nest-ultrafast does not reproduce those",
        ),
        (
            "src/cats.controller.ts:29:33",
            "printing an object or an error with Nest's logger is not supported yet: `ConsoleLogger` prints an object with `util.inspect` (a plain object after the message as structured params) and an error with its stack",
        ),
        (
            "src/cats.controller.ts:33:12",
            "`isLevelEnabled()` of `Logger` is not supported yet",
        ),
        (
            "src/cats.controller.ts:37:20",
            "`this.logger` is a `Logger` of @nestjs/common: only its lines can be written here (`this.logger.log(...)`)",
        ),
        (
            "src/cats.controller.ts:42:5",
            "`flush()` of `Logger` is not supported yet",
        ),
    ];
    for (location, message) in expected {
        assert!(
            stderr.contains(&format!("error[NU0004]: {message}\n  --> {location}\n")),
            "missing {message} at {location} in:\n{stderr}"
        );
    }
    assert!(stderr.contains("(10 errors)"), "{stderr}");
}

/// Standard library calls that are not reproduced (M12): each is a located diagnostic
/// naming the built-in and why.
#[test]
fn unsupported_standard_library_calls_fail_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-stdlib");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let icu = "its result depends on ICU locale data (collation, CLDR), which nest-ultrafast does not reproduce";
    let expected = [
        ("8:19", format!("`String.prototype.localeCompare()` is not supported: {icu}")),
        ("13:19", "`String.prototype.normalize()` is not supported: it needs the Unicode normalization data of Node's ICU, which nest-ultrafast does not have yet".to_owned()),
        ("18:17", "`Math.sin()` is not supported: V8 computes it with its own port of fdlibm, which nest-ultrafast has not ported (the platform's math library can differ in the last bit)".to_owned()),
        ("23:32", "a replacement function of `replace()` is not supported yet".to_owned()),
        ("28:17", "`Math.fround()` is not supported yet".to_owned()),
        ("33:19", format!("`String.prototype.toLocaleUpperCase()` is not supported: {icu}")),
        ("38:19", "`String.prototype.includes()` is supported on strings, numbers and booleans only yet; this receiver may be an object".to_owned()),
        ("43:22", "`Array.prototype.toString()` is not supported yet".to_owned()),
        ("48:19", "`String.prototype.match()` is not supported: it takes a regular expression, and nest-ultrafast has no engine with V8's `RegExp` semantics yet".to_owned()),
        ("53:29", format!("`Date.prototype.toLocaleDateString()` is not supported: {icu}")),
        ("58:19", "`Date.prototype.getTime()` is supported on a `Date` only here; this receiver may be another value".to_owned()),
        ("63:16", "`new WeakMap()` is not supported yet".to_owned()),
        ("68:23", "`Set.prototype.forEach()` takes an arrow function here".to_owned()),
        ("78:20", "iterating a value of type `Iterable<string>` is not supported yet: only arrays, strings, `Map`s, `Set`s and their iterators are".to_owned()),
        // `get` on a receiver typed `any` is not resolved to `Map.prototype.get`.
        ("83:12", "this call is not supported yet".to_owned()),
        ("88:34", "a reviver of `JSON.parse()` is not supported yet".to_owned()),
        // A method of the class is no arrow function (its `this` would be unbound).
        ("93:27", "`Array.prototype.sort()` takes an arrow function here".to_owned()),
        ("102:22", "`Array.prototype.keys()` is not supported yet".to_owned()),
    ];
    for (location, message) in &expected {
        assert!(
            stderr.contains(&format!(
                "error[NU0004]: {message}\n  --> src/cats.controller.ts:{location}\n"
            )),
            "missing {message} at {location} in:\n{stderr}"
        );
    }
    // Node's built-ins (M12 slice 5).
    for (location, message) in [
        (
            "10:20",
            "a callback of `randomBytes()` is not supported yet: call it without one",
        ),
        (
            "15:23",
            "`path.win32.join()` is not supported: only the POSIX functions of `node:path` are",
        ),
        ("20:33", "options of `createHash()` are not supported yet"),
        ("25:28", "`Buffer.prototype.write()` is not supported yet"),
    ] {
        assert!(
            stderr.contains(&format!(
                "error[NU0004]: {message}\n  --> src/node.controller.ts:{location}\n"
            )),
            "missing {message} at {location} in:\n{stderr}"
        );
    }
    assert!(stderr.contains("(22 errors)"), "{stderr}");
}

/// Everyday syntax outside the supported forms (M10): each is a located diagnostic.
#[test]
fn unsupported_syntax_forms_fail_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-syntax");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let expected = [
        (
            "NU0004",
            "src/cats.controller.ts:7:23",
            "regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `RegExp` yet",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:12:19",
            "`==` is supported only against `null` or `undefined` (`x == null`) yet: other operands convert with JavaScript's abstract equality; write `===`",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:17:5",
            "`labeled` statements are not supported yet",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:28:5",
            "`for...in` statements are not supported yet",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:34:12",
            "optional calls (`f?.()`) are not supported yet",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:39:19",
            "an array pattern inside an object pattern is not supported yet",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:45:25",
            "iterating a value of type `Iterable<number>` is not supported yet: only arrays, strings, `Map`s, `Set`s and their iterators are",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:56:28",
            "`shared` is declared in another clause of this `switch`: wrap that clause's statements in a block",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:64:28",
            "the right side of `instanceof` must be a class of this application, `Array`, `Date`, `Map`, `Set`, `Object`, `Error` (or another standard error class), an HttpException class of @nestjs/common or an error class of jsonwebtoken here",
        ),
        (
            "NU0003",
            "src/cats.controller.ts:68:19",
            "rest parameters are not supported yet",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:73:17",
            "an empty object pattern is not supported",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:79:15",
            "holes in array literals are not supported yet",
        ),
    ];
    for (code, location, message) in expected {
        assert!(
            stderr.contains(&format!("error[{code}]: {message}\n  --> {location}\n")),
            "missing {message} at {location} in:\n{stderr}"
        );
    }
    assert!(stderr.contains("(12 errors)"), "{stderr}");
}
#[test]
fn unsupported_exception_forms_fail_the_build_with_every_location() {
    let app =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-exceptions");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let expected = [
        (
            "NU0004",
            "src/errors.controller.ts:17:14",
            "`e.code` of a caught error is not supported: it can be thrown again (`throw e`), tested with `instanceof`, read with `message`, `name`, `String(e)`, `` `${e}` `` and `toString()` (and `getStatus()`, `getResponse()` where it is an HttpException), and printed by `console` and `Logger`; other uses (other properties, passing it to a function or storing it) are not supported yet",
        ),
        (
            "NU0004",
            "src/errors.controller.ts:26:45",
            "`e` holds a caught error: it can be thrown again (`throw e`), tested with `instanceof`, read with `message`, `name`, `String(e)`, `` `${e}` `` and `toString()` (and `getStatus()`, `getResponse()` where it is an HttpException), and printed by `console` and `Logger`; other uses (other properties, passing it to a function or storing it) are not supported yet",
        ),
        (
            "NU0004",
            "src/errors.controller.ts:36:34",
            "`e.stack` is supported only as the second of two arguments of `error(message, e.stack)`, which Nest prints as a stack (without V8's frames here); elsewhere `ConsoleLogger` prints it as a message or reads it as the context",
        ),
        (
            "NU0004",
            "src/errors.controller.ts:46:23",
            "`e` holds a caught error: it can be thrown again (`throw e`), tested with `instanceof`, read with `message`, `name`, `String(e)`, `` `${e}` `` and `toString()` (and `getStatus()`, `getResponse()` where it is an HttpException), and printed by `console` and `Logger`; other uses (other properties, passing it to a function or storing it) are not supported yet",
        ),
        (
            "NU0004",
            "src/errors.controller.ts:55:46",
            "`e.stack` is supported only as the stack of a `Logger` line (`this.logger.error(message, e.stack)`): it holds V8's stack frames, which a binary has none of",
        ),
        (
            "NU0004",
            "src/errors.controller.ts:65:14",
            "`e.getStatus()` of a caught error is supported only where TypeScript knows it is an HttpException (inside `if (e instanceof HttpException)` or one of its subclasses): on another error it throws V8's `TypeError` (`e.getStatus is not a function`)",
        ),
        (
            "NU0004",
            "src/errors.controller.ts:73:14",
            "a pattern in `catch (...)` is not supported: it reads properties of the caught error, whose text may be V8's or a package's",
        ),
        (
            "NU0004",
            "src/errors.controller.ts:80:32",
            "the options of `new Error(message, options)` (`cause`) are not supported yet",
        ),
        (
            "NU0004",
            "src/errors.controller.ts:85:11",
            "only `throw new <HttpException class>(...)`, `throw new Error(message)` and `throw e` of a caught error are supported yet",
        ),
        (
            "NU0004",
            "src/errors.controller.ts:90:15",
            "`AppError` is not an HttpException of @nestjs/common",
        ),
        (
            "NU0004",
            "src/errors.controller.ts:98:7",
            "assigning `e` is not supported here",
        ),
    ];
    for (code, location, message) in expected {
        assert!(
            stderr.contains(&format!("error[{code}]: {message}\n  --> {location}\n")),
            "missing {message} at {location} in:\n{stderr}"
        );
    }
    assert!(stderr.contains("(11 errors)"), "{stderr}");
}

#[test]
fn unsupported_module_scope_and_class_forms_fail_the_build_with_every_location() {
    let app =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-module-scope");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let expected = [
        (
            "NU0004",
            "src/cats.controller.ts:8:12",
            "`counter` is a module-level `let`: only module-level `const`s are supported yet",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:13:12",
            "`a` comes from a destructuring module-level declaration, which is not supported yet",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:18:15",
            "`helper` is a function of this module: it can only be called here (`helper(...)`)",
        ),
        (
            "NU0004",
            "src/cats.controller.ts:29:12",
            "`Computed.Size` is not a constant member of `Computed`: computed enum members are not supported yet",
        ),
        (
            "NU0007",
            "src/cats.service.ts:12:3",
            "setters are not supported yet",
        ),
        (
            "NU0004",
            "src/cats.service.ts:17:5",
            "`this.double` has a getter and no setter: assigning it throws a `TypeError` in a class",
        ),
        (
            "NU0004",
            "src/cats.service.ts:21:5",
            "a constructor that returns a value is not supported",
        ),
        (
            "NU0007",
            "src/cats.service.ts:46:29",
            "extending `Logger` of a package is not supported yet",
        ),
        (
            "NU0004",
            "src/cats.service.ts:40:5",
            "`OrderedService.count` assigns a static field through a subclass, which gives the subclass its own property: assign it on `Base`",
        ),
        (
            "NU0004",
            "src/cats.service.ts:29:5",
            "`this.setup()` is overridden by a subclass: called from a base class's constructor, it would run before the subclass's constructor",
        ),
        (
            "NU0007",
            "src/cats.service.ts:48:14",
            "`PlainChild` uses the constructor of `Plain`, which has no decorator: TypeScript records no parameter types for it, so Nest would inject nothing; add `@Injectable()` to `Plain`",
        ),
        (
            "NU0004",
            "src/values.ts:4:24",
            "rest parameters are not supported yet",
        ),
        (
            "NU0004",
            "src/values.ts:13:14",
            "`EARLY` reads `LATE` (through a function it calls) before it is initialized: Node runs a module's top-level code in import order, top to bottom",
        ),
        (
            "NU0004",
            "src/values.ts:18:14",
            "`SECRET` reads `process.env` while its file loads: whether @nestjs/config has loaded the env files by then depends on the order Node loads the files in, which is not reproduced yet",
        ),
    ];
    for (code, location, message) in expected {
        assert!(
            stderr.contains(&format!("error[{code}]: {message}\n  --> {location}\n")),
            "missing {message} at {location} in:\n{stderr}"
        );
    }
    assert!(stderr.contains("(14 errors)"), "{stderr}");
}

#[test]
fn unsupported_request_and_response_forms_fail_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-reqres");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let expected = [
        (
            "NU0004",
            "src/files.controller.ts:10:9",
            "`res.sendFile()` is not supported yet",
        ),
        (
            "NU0004",
            "src/files.controller.ts:15:5",
            "`res.json()` sends the response, which `@Res({ passthrough: true })` leaves to Nest: return the value instead",
        ),
        (
            "NU0004",
            "src/files.controller.ts:20:15",
            "the methods of `res` can only be called as a statement here (`res.status(201).json(value);`, or `return res.json(value);`)",
        ),
        (
            "NU0004",
            "src/files.controller.ts:26:12",
            "`request.subdomains` is not supported yet",
        ),
        (
            "NU0004",
            "src/files.controller.ts:31:22",
            "`res` can only be used for calling its methods as a statement (`res.status(201).json(value);`) here",
        ),
        (
            "NU0004",
            "src/files.controller.ts:36:29",
            "`Content-Type` must be set to a string literal here",
        ),
        (
            "NU0004",
            "src/files.controller.ts:42:18",
            "the status must be an integer literal between 100 and 999 here",
        ),
        (
            "NU0003",
            "src/files.controller.ts:46:16",
            "`@Res()` takes `{ passthrough: true }` or `{ passthrough: false }` here",
        ),
        (
            "NU0004",
            "src/files.controller.ts:52:26",
            "signed cookies need `cookie-parser`'s secret, which is not supported yet",
        ),
        (
            "NU0004",
            "src/files.controller.ts:57:14",
            "`res.send()` of binary data other than a `Buffer` is not supported yet",
        ),
        (
            "NU0004",
            "src/files.controller.ts:62:5",
            "`res.json()` sends the response: nothing can be chained after it",
        ),
        (
            "NU0004",
            "src/files.controller.ts:67:19",
            "setting `Content-Length` is not supported: it changes how the body is framed",
        ),
        (
            "NU0004",
            "src/files.controller.ts:74:12",
            "`request.get()` takes a header name as a string literal here",
        ),
        (
            "NU0004",
            "src/files.controller.ts:79:12",
            "the methods of `res` can only be called as a statement here (`res.status(201).json(value);`)",
        ),
    ];
    for (code, location, message) in expected {
        assert!(
            stderr.contains(&format!("error[{code}]: {message}\n  --> {location}\n")),
            "missing {message} at {location} in:\n{stderr}"
        );
    }
    assert!(stderr.contains("(14 errors)"), "{stderr}");
}

#[test]
fn module_values_read_by_decorators_before_they_exist_fail_the_build() {
    let app =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-load-order");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let tail = "by a decorator or module metadata before it is initialized: Node evaluates them where the class is defined, where a `const` declared below the class throws a `ReferenceError` and one of a file still loading (a circular import) is `undefined`";
    let expected = [
        ("src/cats.controller.ts:13:25", "`ROLES` is read"),
        (
            "src/cats.controller.ts:19:23",
            "`TAG` is read (through a function it calls)",
        ),
        (
            "src/app.module.ts:7:47",
            "`OPTIONS` is read (through a function it calls)",
        ),
    ];
    for (location, message) in expected {
        assert!(
            stderr.contains(&format!(
                "error[NU0004]: {message} {tail}\n  --> {location}\n"
            )),
            "missing {message} at {location} in:\n{stderr}"
        );
    }
    assert!(!stderr.contains("`EARLY`"), "{stderr}");
    assert!(stderr.contains("(3 errors)"), "{stderr}");
}

#[test]
fn unsupported_pipeline_forms_fail_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-pipeline");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let expected = [
        (
            "NU0001",
            "src/cats.controller.ts:7:1",
            "`@UseFilters` is not supported yet",
        ),
        (
            "NU0004",
            "src/cats.guard.ts:6:12",
            "`context.switchToRpc()` is not supported yet",
        ),
        (
            "NU0004",
            "src/cats.interceptor.ts:8:31",
            "only the RxJS operators `map(callback)` and `tap(callback)` are supported yet",
        ),
        (
            "NU0001",
            "src/cats.controller.ts:17:45",
            "`transform` must be `true` or `false` here",
        ),
        (
            "NU0003",
            "src/cats.dto.ts:7:3",
            "`ValidationPipe` cannot validate `CreateCatDto` yet: it has `@IsEmail`",
        ),
    ];
    for (code, location, message) in expected {
        assert!(
            stderr.contains(&format!("error[{code}]: {message}\n  --> {location}\n")),
            "missing {code} {message} at {location} in:\n{stderr}"
        );
    }
    assert!(stderr.contains("(5 errors)"), "{stderr}");
}

#[test]
fn unsupported_async_forms_fail_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-async");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let expected = [
        (
            "src/jobs.controller.ts:10:21",
            "`work` is async: its promise must be awaited or returned here",
        ), // { value: promise }
        (
            "src/jobs.service.ts:13:5",
            "`work` is async: its promise must be awaited or returned here",
        ), // this.work();
        (
            "src/jobs.service.ts:17:21",
            "`work` is async: its promise must be awaited or returned here",
        ), // const pending = ...
        (
            "src/jobs.service.ts:22:24",
            "`.then()` is not supported: write `await` instead",
        ),
        (
            "src/jobs.service.ts:26:12",
            "`new Promise()` is supported only as `new Promise((resolve) => setTimeout(resolve, ms))` yet",
        ),
        (
            "src/jobs.service.ts:30:12",
            "`Promise.any()` is not supported yet",
        ),
        (
            "src/jobs.service.ts:34:25",
            "async callbacks are not supported yet",
        ),
        (
            "src/jobs.service.ts:38:5",
            "`for await...of` statements are not supported yet",
        ),
        (
            "src/jobs.service.ts:44:12",
            "`work` is async: its promise must be awaited or returned here",
        ), // untyped(): any
        (
            "src/jobs.service.ts:48:5",
            "`console.table()` is not supported yet",
        ),
    ];
    for (location, message) in expected {
        assert!(
            stderr.contains(&format!("error[NU0004]: {message}\n  --> {location}\n")),
            "missing NU0004 {message:?} at {location} in:\n{stderr}"
        );
    }
    assert!(stderr.contains("(10 errors)"), "{stderr}");
}

/// Builds a fixture of `tests/fixtures/wiring` and returns its diagnostics' text.
fn wiring_errors(fixture: &str) -> String {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/wiring")
        .join(fixture);
    let (success, _, stderr) = nest_ultrafast(&["build", "--emit", "--app", app.to_str().unwrap()]);
    assert!(!success, "{fixture} built:\n{stderr}");
    assert!(stderr.contains("(1 error)"), "{stderr}");
    stderr
}

// Each wiring error Nest throws at startup fails the build at its source, with Nest's
// message (`node difftest/wiring.mjs` compares these with real Nest, word for word).

#[test]
fn missing_provider() {
    let stderr = wiring_errors("missing-provider");
    assert!(
        stderr.starts_with(
            "error[NU0009]: Nest can't resolve dependencies of the CatsController (LoggerService, ?). Please make \
             sure that the argument CatsService at index [1] is available in the AppModule module.\n  \
             --> src/cats.controller.ts:9:5\n   = help: Potential solutions:\n           \
             - Is AppModule a valid NestJS module?\n"
        ),
        "{stderr}"
    );
}

#[test]
fn provider_not_exported() {
    let stderr = wiring_errors("not-exported");
    assert!(stderr.contains(
        "error[NU0009]: Nest can't resolve dependencies of the AppController (?). Please make sure that the \
         argument CatsService at index [0] is available in the AppModule module.\n  --> src/app.controller.ts:6:15\n"
    ), "{stderr}");
}

#[test]
fn provider_cycle_through_circular_imports() {
    // app.module.ts loads a.service.ts, which loads b.service.ts while a.service.ts is
    // still loading: BService's metadata gets `undefined` for AService.
    let stderr = wiring_errors("provider-cycle");
    assert!(stderr.contains(
        "error[NU0009]: Nest can't resolve dependencies of the BService (?). Please make sure that the argument \
         at index [0] is available in the current module.\n  --> src/b.service.ts:6:15\n   = help: Potential \
         solutions:\n           - The dependency at index [0] appears to be undefined at runtime\n"
    ), "{stderr}");
}

#[test]
fn module_cycle() {
    let stderr = wiring_errors("module-cycle");
    assert!(stderr.contains(
        "error[NU0009]: Nest cannot create the BModule instance.\nThe module at index [0] of the BModule \"imports\" \
         array is undefined.\n  --> src/b.module.ts:5:13\n"
    ), "{stderr}");
    assert!(
        stderr.contains("           Scope [AppModule -> AModule]\n"),
        "{stderr}"
    );
}

#[test]
fn unknown_export() {
    let stderr = wiring_errors("unknown-export");
    assert!(stderr.contains(
        "error[NU0009]: Nest cannot export a provider/module that is not a part of the currently processed module \
         (CatsModule). Please verify whether the exported CatsService is available in this particular context.\n  \
         --> src/cats.module.ts:5:13\n   = help: Possible Solutions:\n"
    ), "{stderr}");
}

#[test]
fn interface_typed_dependency() {
    let stderr = wiring_errors("interface-token");
    assert!(stderr.contains(
        "error[NU0009]: Nest can't resolve dependencies of the CatsService (?). Please make sure that the argument \
         at index [0] is available in the current module.\n  --> src/cats.service.ts:9:15\n"
    ), "{stderr}");
}

#[test]
fn class_used_before_its_declaration() {
    let stderr = wiring_errors("declared-later");
    assert!(stderr.contains(
        "error[NU0009]: ReferenceError: Cannot access 'LoggerService' before initialization\n  --> src/app.module.ts:5:40\n"
    ), "{stderr}");
}

#[test]
fn provider_in_imports() {
    let stderr = wiring_errors("provider-in-imports");
    assert!(stderr.contains(
        "error[NU0009]: \"CatsService\" is decorated with @Injectable() and cannot appear in the \"imports\" array of a \
         module. Please move \"CatsService\" to the \"providers\" array of the importing module instead.\n  \
         --> src/cats.module.ts:5:13\n   = help: Scope [AppModule -> CatsModule]\n"
    ), "{stderr}");
}

// Tokens of custom providers (M4): string, symbol and property dependencies, factories,
// aliases and dynamic modules get Nest's messages too.

#[test]
fn unknown_string_token() {
    let stderr = wiring_errors("unknown-token");
    assert!(stderr.contains(
        "error[NU0009]: Nest can't resolve dependencies of the CatsService (?). Please make sure that the argument \
         \"CONFIG\" at index [0] is available in the AppModule module.\n  --> src/cats.service.ts:5:15\n   = help: \
         Potential solutions:\n           - Is AppModule a valid NestJS module?\n           - If \"CONFIG\" is a \
         provider, is it part of the current AppModule?\n"
    ), "{stderr}");
}

#[test]
fn token_a_dynamic_module_does_not_export() {
    let stderr = wiring_errors("token-not-exported");
    assert!(stderr.contains(
        "error[NU0009]: Nest can't resolve dependencies of the CatsService (?). Please make sure that the argument \
         \"CONFIG\" at index [0] is available in the AppModule module.\n  --> src/cats.service.ts:5:15\n"
    ), "{stderr}");
}

#[test]
fn factory_with_an_unknown_symbol() {
    let stderr = wiring_errors("factory-unknown-symbol");
    assert!(stderr.contains(
        "error[NU0009]: Nest can't resolve dependencies of the GREETING (NAME, ?). Please make sure that the \
         argument Symbol(PREFIX) at index [1] is available in the AppModule module.\n  --> src/app.module.ts:7:111\n"
    ), "{stderr}");
}

#[test]
fn factory_class_instance_not_in_imports() {
    let stderr = wiring_errors("factory-config-missing");
    assert!(stderr.contains(
        "error[NU0009]: Nest can't resolve dependencies of the JWT_MODULE_OPTIONS (?). Please make sure that the \
         argument ConfigService at index [0] is available in the JwtModule module.\n  --> src/app.module.ts:11:16\n"
    ), "{stderr}");
}

#[test]
fn factory_class_instance_provided_nowhere() {
    let stderr = wiring_errors("factory-provider-missing");
    assert!(stderr.contains(
        "error[NU0009]: Nest can't resolve dependencies of the GREETING (ConfigService, ?). Please make sure that \
         the argument SecretsService at index [1] is available in the AppModule module.\n  --> src/app.module.ts:11:31\n"
    ), "{stderr}");
}

// A factory calls the methods of the class instances `inject` gives it through
// parameters typed with their class; a parameter read as a value cannot hold one, and
// a parameter whose methods it calls cannot hold a value.
#[test]
fn factory_parameters_and_what_inject_gives() {
    let module = r#"import { Module } from '@nestjs/common';
import { ConfigModule, ConfigService } from '@nestjs/config';

@Module({
  imports: [ConfigModule],
  providers: [
    { provide: 'NAME', useValue: 'cats' },
    { provide: 'A', inject: [ConfigService], useFactory: (config: unknown) => [config] },
    { provide: 'B', inject: ['NAME'], useFactory: (name: ConfigService) => name.get('X') },
    { provide: 'C', inject: [ConfigService, 'NAME'], useFactory: (config: ConfigService) => config.get('X') },
  ],
})
export class AppModule {}
"#;
    let app = scratch_app(
        "factory-parameters",
        &[
            ("tsconfig.json", WIRING_TSCONFIG),
            ("src/main.ts", WIRING_MAIN),
            ("src/app.module.ts", module),
        ],
    );
    let (success, _, stderr) = nest_ultrafast(&["build", "--emit", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    assert!(stderr.contains("(2 errors)"), "{stderr}");
    assert_diagnostics(
        &stderr,
        "NU0005",
        &[
            (
                "`config` is used as a value here (its type is not a class), but this factory gets an instance of `ConfigService`: type the parameter with its class (`config: ConfigService`) to call its methods; reading class instances as values is not supported yet",
                "src/app.module.ts:8:30",
            ),
            (
                "`name` is an object whose methods are called here, but this factory gets a value (`useValue`, `useFactory`, or nothing for an optional token): calling methods of injected values is not supported yet",
                "src/app.module.ts:9:30",
            ),
        ],
    );
}

// `config.get()` on a factory parameter without a class type: the parameter is a value.
#[test]
fn factory_parameter_without_a_class_type() {
    let module = r#"import { Module } from '@nestjs/common';
import { ConfigModule, ConfigService } from '@nestjs/config';

@Module({
  imports: [ConfigModule],
  providers: [{ provide: 'A', inject: [ConfigService], useFactory: (config: any) => config.get('X') }],
})
export class AppModule {}
"#;
    let app = scratch_app(
        "factory-untyped-parameter",
        &[
            ("tsconfig.json", WIRING_TSCONFIG),
            ("src/main.ts", WIRING_MAIN),
            ("src/app.module.ts", module),
        ],
    );
    let (success, _, stderr) = nest_ultrafast(&["build", "--emit", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    assert_diagnostics(
        &stderr,
        "NU0005",
        &[(
            "`config.get()` calls a method of a factory parameter whose type is not a class: give it the class of what `inject` gives it (`(config: ConfigService) => ...`)",
            "src/app.module.ts:6:85",
        )],
    );
}

const WIRING_TSCONFIG: &str = include_str!("fixtures/wiring/missing-provider/tsconfig.json");
const WIRING_MAIN: &str = include_str!("fixtures/wiring/missing-provider/src/main.ts");

#[test]
fn unknown_exported_token() {
    let stderr = wiring_errors("unknown-export-token");
    assert!(stderr.contains(
        "error[NU0009]: Nest cannot export a provider/module that is not a part of the currently processed module \
         (CatsModule). Please verify whether the exported DOGS is available in this particular context.\n  \
         --> src/cats.module.ts:5:21\n"
    ), "{stderr}");
}

#[test]
fn unknown_property_token() {
    let stderr = wiring_errors("property-token");
    assert!(stderr.contains(
        "error[NU0009]: Nest can't resolve dependencies of the CatsController. Please make sure that the \"prefix\" \
         property is available in the current context.\n  --> src/cats.controller.ts:5:3\n"
    ), "{stderr}");
}

#[test]
fn alias_of_an_unknown_token() {
    let stderr = wiring_errors("existing-missing");
    assert!(stderr.contains(
        "error[NU0009]: Nest can't resolve dependencies of the ALIAS (?). Please make sure that the argument \
         \"DOGS\" at index [0] is available in the AppModule module.\n  --> src/app.module.ts:6:5\n"
    ), "{stderr}");
}

#[test]
fn unsupported_package_options_fail_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-packages");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let expected = [
        (
            "`rootPath`: `where` is not a literal",
            "src/app.module.ts:10:17",
        ),
        (
            "`renderPath` is not supported yet",
            "src/app.module.ts:11:7",
        ),
        (
            "`serveRoot` must be a plain path",
            "src/app.module.ts:12:18",
        ),
        (
            "`serveStaticOptions.setHeaders` is not supported yet",
            "src/app.module.ts:13:29",
        ),
        (
            "`serveStaticOptions.maxAge` must be a number",
            "src/app.module.ts:13:66",
        ),
        (
            "`serveStaticOptions.index` must be `false`",
            "src/app.module.ts:13:79",
        ),
        (
            "`ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not supported yet",
            "src/app.module.ts:15:5",
        ),
    ];
    for (message, location) in expected {
        assert!(
            stderr.contains(&format!("error[NU0010]: {message}"))
                && stderr.contains(&format!("--> {location}")),
            "missing {message} at {location} in:\n{stderr}"
        );
    }
    // The fixture's `where = ...` at the top level runs when the file loads in Node.
    assert!(
        stderr.contains(
            "error[NU0004]: the assignment to `where` at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet\n  --> src/app.module.ts:5:1\n"
        ),
        "{stderr}"
    );
    assert!(stderr.contains("(8 errors)"), "{stderr}");
}

/// `@nestjs/cache-manager` and `@nestjs/event-emitter` beyond what is reproduced: other
/// stores and options, factories, instances of `CacheInterceptor`, wildcards, async
/// listeners, other events and services of the package. Each one is located.
#[test]
fn unsupported_cache_and_event_usage_fails_the_build_with_every_location() {
    let app =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-cache-events");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let expected = [
        (
            "`CacheInterceptor` of @nestjs/cache-manager is supported by class only",
            "src/app.module.ts:8:18",
        ),
        (
            "`@CacheTTL()`: a function is not supported here",
            "src/app.module.ts:11:13",
        ),
        (
            "`@CacheKey()` takes a string here",
            "src/app.module.ts:12:13",
        ),
        (
            "injecting `EventEmitterReadinessWatcher` of @nestjs/event-emitter is not supported yet",
            "src/app.module.ts:20:41",
        ),
        (
            "`@OnEvent()` takes a string event name here",
            "src/app.module.ts:22:12",
        ),
        ("`async` is not supported yet", "src/app.module.ts:25:19"),
        (
            "`suppressErrors` is supported as `true` (the default) only",
            "src/app.module.ts:25:48",
        ),
        ("`nextTick` is not supported yet", "src/app.module.ts:25:55"),
        (
            "`listenerCount()` of `EventEmitter2` (@nestjs/event-emitter) is not supported yet",
            "src/app.module.ts:29:24",
        ),
        (
            "`ttl` must be a number of milliseconds here",
            "src/app.module.ts:35:33",
        ),
        ("`stores` is not supported yet", "src/app.module.ts:35:48"),
        (
            "`max` is not an option of `CacheModule.register()` that nest-ultrafast supports",
            "src/app.module.ts:35:60",
        ),
        (
            "`CacheModule.registerAsync()` of @nestjs/cache-manager is not supported yet",
            "src/app.module.ts:36:5",
        ),
        (
            "`wildcard` is not an option of `EventEmitterModule.forRoot()` that nest-ultrafast supports",
            "src/app.module.ts:37:34",
        ),
    ];
    for (message, location) in expected {
        assert!(
            stderr.contains(&format!("error[NU0010]: {message}"))
                && stderr.contains(&format!("--> {location}")),
            "missing {message} at {location} in:\n{stderr}"
        );
    }
    assert!(stderr.contains("(14 errors)"), "{stderr}");
}

/// The version policy: a supported package in another version than the ones its
/// support was difftested against fails the build where it is used. The app gets an
/// `@nestjs/serve-static` 12.0.0 of its own; the rest resolves from the repository.
#[test]
fn an_unsupported_package_version_fails_the_build() {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("serve-static-12.0.0");
    let _ = std::fs::remove_dir_all(&app);
    let package = app.join("node_modules/@nestjs/serve-static");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::create_dir_all(app.join("src")).unwrap();
    let files = [
        (
            package.join("package.json"),
            r#"{ "name": "@nestjs/serve-static", "version": "12.0.0", "types": "index.d.ts" }"#,
        ),
        (
            package.join("index.d.ts"),
            "export declare class ServeStaticModule { static forRoot(...options: object[]): any; }\n",
        ),
        (
            app.join("tsconfig.json"),
            include_str!("fixtures/unsupported-packages/tsconfig.json"),
        ),
        (
            app.join("src/main.ts"),
            include_str!("fixtures/unsupported-packages/src/main.ts"),
        ),
        (
            app.join("src/app.module.ts"),
            "import { Module } from '@nestjs/common';\nimport { ServeStaticModule } from '@nestjs/serve-static';\n\n@Module({ imports: [ServeStaticModule.forRoot({ rootPath: 'client' })] })\nexport class AppModule {}\n",
        ),
    ];
    for (path, text) in files {
        std::fs::write(path, text).unwrap();
    }
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    assert!(
        stderr.contains(
            "error[NU0010]: @nestjs/serve-static 12.0.0 is installed; nest-ultrafast supports >=12.1.1 <13.0.0\n  --> src/app.module.ts:4:21"
        ),
        "{stderr}"
    );
}

/// Writes a throwaway application under the test target directory: `(path, text)`
/// pairs relative to it. Packages resolve from the repository's `node_modules`.
fn scratch_app(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    for (path, text) in files {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    app
}

fn assert_diagnostics(stderr: &str, code: &str, expected: &[(&str, &str)]) {
    for (message, location) in expected {
        assert!(
            stderr.contains(&format!("error[{code}]: {message}"))
                && stderr.contains(&format!("--> {location}")),
            "missing {message} at {location} in:\n{stderr}"
        );
    }
}

/// @nestjs/observe is supported as `nest new` wires it, unconnected; everything else
/// of the package is a located NU0010 (docs/diagnostics.md#nu0010-unsupported-package-api-or-version).
#[test]
fn unsupported_observe_use_fails_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-observe");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    assert_diagnostics(
        &stderr,
        "NU0010",
        &[
            (
                "`attachTraceIdToLogs` of `createObserveModule()` is not supported yet",
                "src/app.module.ts:4:75",
            ),
            (
                "`createObserveModule()` of @nestjs/observe is supported only as `export const { ObserveModule, ObserveInstrument } = createObserveModule();` at the top level of a file",
                "src/app.module.ts:5:24",
            ),
            (
                "`defaultTraceIdGenerator()` of @nestjs/observe at the top level of a file is not supported yet",
                "src/app.module.ts:6:19",
            ),
            (
                "`appKey` is not the placeholder 'YOUR_APP_KEY' of `nest new`",
                "src/app.module.ts:25:15",
            ),
            (
                "`appSecret` from the environment alone connects Observe",
                "src/app.module.ts:26:18",
            ),
            (
                "`endpoint` configures what Observe sends",
                "src/app.module.ts:28:7",
            ),
            (
                "`debug` is not an option of `ObserveModule.forRoot()` that nest-ultrafast supports",
                "src/app.module.ts:29:7",
            ),
            (
                "`ObserveModule.forRootAsync()` of @nestjs/observe is not supported yet",
                "src/app.module.ts:31:5",
            ),
            (
                "`@Objective` of @nestjs/observe is not supported yet",
                "src/app.module.ts:16:3",
            ),
            (
                "injecting `TracerService` of @nestjs/observe is not supported yet",
                "src/app.module.ts:10:40",
            ),
        ],
    );
    assert!(stderr.contains("(11 errors)"), "{stderr}");
}

/// Every option of `NestFactory.create()` is read by name: the `instrument` of
/// @nestjs/observe, Nest's defaults, and the rest reported where it is written.
#[test]
fn nest_factory_create_options_are_read_by_name() {
    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-create-options");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", fixture.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    assert_diagnostics(
        &stderr,
        "NU0006",
        &[
            (
                "`ObserveModule` of @nestjs/observe is not an instrument",
                "src/main.ts:6:17",
            ),
            (
                "a logger object as the `logger` option of `NestFactory.create()` is not supported",
                "src/main.ts:9:5",
            ),
            (
                "`snapshot` of `NestFactory.create()` must be `true` or `false` here",
                "src/main.ts:10:15",
            ),
            (
                "`unknownOption` is not an option of `NestFactory.create()` that nest-ultrafast supports",
                "src/main.ts:11:5",
            ),
        ],
    );
    assert!(stderr.contains("(4 errors)"), "{stderr}");

    let tsconfig = include_str!("fixtures/unsupported-create-options/tsconfig.json");
    let module = include_str!("fixtures/unsupported-create-options/src/app.module.ts");
    let adapter = scratch_app(
        "create-with-adapter",
        &[
            ("tsconfig.json", tsconfig),
            ("src/app.module.ts", module),
            (
                "src/main.ts",
                "import { NestFactory } from '@nestjs/core';\nimport { ExpressAdapter } from '@nestjs/platform-express';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule, new ExpressAdapter());\n  await app.listen(3000);\n}\nbootstrap();\n",
            ),
        ],
    );
    let (success, _, stderr) = nest_ultrafast(&["check", "--app", adapter.to_str().unwrap()]);
    // `new ExpressAdapter()`, Nest's default adapter, is read since M15.
    assert!(success, "{stderr}");
}

/// The `nest new` wiring with an Observe outside the tested range, and with two
/// `ObserveModule.forRoot()` calls.
#[test]
fn observe_needs_a_tested_version_and_one_module() {
    let tsconfig = include_str!("fixtures/unsupported-create-options/tsconfig.json");
    let main = include_str!("fixtures/unsupported-observe/src/main.ts");
    let wiring = |imports: &str| {
        format!(
            "import {{ Module }} from '@nestjs/common';\nimport {{ createObserveModule }} from '@nestjs/observe';\n\nexport const {{ ObserveModule, ObserveInstrument }} = createObserveModule();\nconst options = {{ appKey: process.env.OBSERVE_APP_KEY ?? 'YOUR_APP_KEY', appSecret: 'YOUR_APP_SECRET', serviceId: 'x' }};\n\n@Module({{ imports: [{imports}] }})\nexport class AppModule {{}}\n"
        )
    };
    let one = wiring("ObserveModule.forRoot(options)");
    let old = scratch_app(
        "observe-0.3.29",
        &[
            ("tsconfig.json", tsconfig),
            ("src/main.ts", main),
            ("src/app.module.ts", &one),
            (
                "node_modules/@nestjs/observe/package.json",
                r#"{ "name": "@nestjs/observe", "version": "0.3.29", "types": "index.d.ts" }"#,
            ),
            (
                "node_modules/@nestjs/observe/index.d.ts",
                "export declare function createObserveModule(): { ObserveModule: { forRoot(options: object): any }; ObserveInstrument: { instanceDecorator(instance: unknown): unknown } };\n",
            ),
        ],
    );
    let (success, _, stderr) = nest_ultrafast(&["check", "--app", old.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let installed = "@nestjs/observe 0.3.29 is installed; nest-ultrafast supports >=0.3.30 <0.4.0";
    assert_diagnostics(
        &stderr,
        "NU0010",
        &[
            (installed, "src/app.module.ts:4:53"),
            (installed, "src/main.ts:5:65"),
        ],
    );

    let two = wiring("ObserveModule.forRoot(options), ObserveModule.forRoot(options)");
    let twice = scratch_app(
        "observe-twice",
        &[
            ("tsconfig.json", tsconfig),
            ("src/main.ts", main),
            ("src/app.module.ts", &two),
        ],
    );
    let (success, _, stderr) = nest_ultrafast(&["check", "--app", twice.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    assert_diagnostics(
        &stderr,
        "NU0010",
        &[(
            "only one `ObserveModule.forRoot()` per application is supported",
            "src/app.module.ts:7:53",
        )],
    );
}

/// The entry file and an empty root module, for the version policy's scratch apps.
const VERSION_MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nbootstrap();\n";
const NEST_CORE_TYPES: &str =
    "export declare class NestFactory { static create(module: unknown): Promise<any>; }\n";

/// @nestjs/passport with passport-jwt and passport-local is supported in the forms
/// docs/diagnostics.md lists; other strategies, options and overrides are located
/// diagnostics, every one of them.
#[test]
fn unsupported_passport_forms_fail_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-passport");
    let (success, _, stderr) = nest_ultrafast(&["check", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    assert_diagnostics(
        &stderr,
        "NU0010",
        &[
            (
                "`property` other than `'user'` is not supported yet",
                "src/app.module.ts:74:49",
            ),
            (
                "`AuthGuard()` without a strategy name is not supported yet",
                "src/app.module.ts:54:14",
            ),
            (
                "`AuthGuard([...])` with several strategies is not supported yet",
                "src/app.module.ts:60:24",
            ),
            (
                "`BaseStrategy` is not a strategy nest-ultrafast supports",
                "src/app.module.ts:7:54",
            ),
            (
                "`secretOrKeyProvider` is not supported yet",
                "src/app.module.ts:18:7",
            ),
            (
                "`jwtFromRequest` must be one of `ExtractJwt`'s extractors of passport-jwt here",
                "src/app.module.ts:30:29",
            ),
        ],
    );
    assert_diagnostics(
        &stderr,
        "NU0007",
        &[(
            "`getAuthenticateOptions` of `AuthGuard('jwt')` cannot be replaced here",
            "src/app.module.ts:40:3",
        )],
    );
    assert_diagnostics(
        &stderr,
        "NU0004",
        &[(
            "`context` is not supported here: the `ExecutionContext` that `AuthGuard('jwt')` passes `handleRequest()` is not passed on yet",
            "src/app.module.ts:47:49",
        )],
    );
    assert!(stderr.contains("(8 errors)"), "{stderr}");
}

fn package_json(name: &str, version: &str) -> String {
    format!(r#"{{ "name": "{name}", "version": "{version}", "types": "index.d.ts" }}"#)
}

/// Nest core takes its tested version up to the next major: another `@nestjs/core`,
/// or `@nestjs/platform-express` or Express as Nest loads them from it, fails where the
/// application calls `NestFactory.create()`; a newer in-range one passes.
#[test]
fn nest_core_needs_a_tested_version() {
    let tsconfig = include_str!("fixtures/unsupported-create-options/tsconfig.json");
    let module =
        "import { Module } from '@nestjs/common';\n\n@Module({})\nexport class AppModule {}\n";
    let app = |name: &str, extra: &[(&str, &str)]| {
        let mut files = vec![
            ("tsconfig.json", tsconfig),
            ("src/main.ts", VERSION_MAIN),
            ("src/app.module.ts", module),
            ("node_modules/@nestjs/core/index.d.ts", NEST_CORE_TYPES),
        ];
        files.extend_from_slice(extra);
        scratch_app(name, &files)
    };
    let help = "help: nest-ultrafast supports NestJS (@nestjs/common, @nestjs/core, @nestjs/platform-express) >=12.0.0 <13.0.0 on express >=5.2.1 <6.0.0 and rxjs >=7.8.2 <8.0.0";
    for version in [
        "11.2.14",
        "13.0.0",
        "13.0.0-beta.1",
        "12.0.0-alpha.7",
        "12.7.0-rc.1",
    ] {
        let core = package_json("@nestjs/core", version);
        let old = app(
            &format!("nest-core-{version}"),
            &[("node_modules/@nestjs/core/package.json", &core)],
        );
        let (success, _, stderr) = nest_ultrafast(&["check", "--app", old.to_str().unwrap()]);
        assert!(!success, "{version}: {stderr}");
        assert_diagnostics(
            &stderr,
            "NU0010",
            &[(
                &format!(
                    "@nestjs/core {version} is installed; nest-ultrafast supports >=12.0.0 <13.0.0"
                ),
                "src/main.ts:5:21",
            )],
        );
        assert!(stderr.contains(help), "{stderr}");
    }

    for version in ["12.0.0", "12.0.1", "12.4.2", "12.5.0", "12.6.2", "12.9.9"] {
        let core = package_json("@nestjs/core", version);
        let newer = app(
            &format!("nest-core-{version}"),
            &[("node_modules/@nestjs/core/package.json", &core)],
        );
        let (success, _, stderr) = nest_ultrafast(&["check", "--app", newer.to_str().unwrap()]);
        assert!(success, "{version}: {stderr}");
    }

    // Nest loads `@nestjs/platform-express` from `@nestjs/core`, and Express from it:
    // 5.2.1 (what @nestjs/platform-express before 12.2.0 pins) up to the next major.
    let core = package_json("@nestjs/core", "12.6.3");
    let adapter = package_json("@nestjs/platform-express", "12.6.3");
    for (version, supported) in [
        ("6.0.0", false),
        ("5.2.0", false),
        ("5.2.1", true),
        ("5.3.0", true),
    ] {
        let express = package_json("express", version);
        let installed = app(
            &format!("nest-core-express-{version}"),
            &[
                ("node_modules/@nestjs/core/package.json", &core),
                (
                    "node_modules/@nestjs/core/node_modules/@nestjs/platform-express/package.json",
                    &adapter,
                ),
                (
                    "node_modules/@nestjs/core/node_modules/@nestjs/platform-express/node_modules/express/package.json",
                    &express,
                ),
            ],
        );
        let (success, _, stderr) = nest_ultrafast(&["check", "--app", installed.to_str().unwrap()]);
        assert_eq!(success, supported, "express {version}: {stderr}");
        if !supported {
            assert_diagnostics(
                &stderr,
                "NU0010",
                &[(
                    &format!(
                        "@nestjs/core runs express {version}, which nest-ultrafast does not reproduce: it supports express >=5.2.1 <6.0.0"
                    ),
                    "src/main.ts:5:21",
                )],
            );
        }
    }
}

/// `ValidationPipe` takes the class-validator and class-transformer that
/// `@nestjs/common` loads in their tested version up to the next minor (0.x).
#[test]
fn validation_pipe_needs_tested_class_validator_and_class_transformer() {
    let tsconfig = include_str!("fixtures/unsupported-create-options/tsconfig.json");
    let main = "import { ValidationPipe } from '@nestjs/common';\nimport { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  app.useGlobalPipes(new ValidationPipe());\n  await app.listen(3000);\n}\nbootstrap();\n";
    let module =
        "import { Module } from '@nestjs/common';\n\n@Module({})\nexport class AppModule {}\n";
    let common_types = "export declare function Module(metadata: object): ClassDecorator;\nexport declare class ValidationPipe { constructor(options?: object); transform(value: any, metadata: any): any; }\n";
    let common = package_json("@nestjs/common", "12.6.3");
    let check = |name: &str, validator: &str, transformer: &str| {
        let validator = package_json("class-validator", validator);
        let transformer = package_json("class-transformer", transformer);
        let app = scratch_app(
            name,
            &[
                ("tsconfig.json", tsconfig),
                ("src/main.ts", main),
                ("src/app.module.ts", module),
                ("node_modules/@nestjs/common/package.json", &common),
                ("node_modules/@nestjs/common/index.d.ts", common_types),
                ("node_modules/class-validator/package.json", &validator),
                ("node_modules/class-transformer/package.json", &transformer),
            ],
        );
        nest_ultrafast(&["check", "--app", app.to_str().unwrap()])
    };
    let (success, _, stderr) = check("validation-0.14", "0.14.1", "0.5.1");
    assert!(!success, "{stderr}");
    assert_diagnostics(
        &stderr,
        "NU0010",
        &[(
            "@nestjs/common runs class-validator 0.14.1, which nest-ultrafast does not reproduce: it supports class-validator >=0.15.1 <0.16.0",
            "src/main.ts:7:22",
        )],
    );
    let (success, _, stderr) = check("validation-transformer-0.6", "0.15.1", "0.6.0");
    assert!(!success, "{stderr}");
    assert_diagnostics(
        &stderr,
        "NU0010",
        &[(
            "@nestjs/common runs class-transformer 0.6.0, which nest-ultrafast does not reproduce: it supports class-transformer >=0.5.1 <0.6.0",
            "src/main.ts:7:22",
        )],
    );
    let (success, _, stderr) = check("validation-0.15.9", "0.15.9", "0.5.9");
    assert!(success, "{stderr}");
}

/// A supported package below its tested version fails; a newer one before the next
/// major passes; what it runs is resolved as Node loads it (es-toolkit from
/// `@nestjs/config`, not from dotenv) and takes its tested range too.
#[test]
fn package_versions_take_their_tested_range() {
    let tsconfig = include_str!("fixtures/unsupported-create-options/tsconfig.json");
    let module = "import { Module } from '@nestjs/common';\nimport { ConfigModule } from '@nestjs/config';\n\n@Module({ imports: [ConfigModule] })\nexport class AppModule {}\n";
    let types = "export declare class ConfigModule { static forRoot(options?: object): any; }\n";
    let check = |name: &str, extra: &[(&str, &str)]| {
        let mut files = vec![
            ("tsconfig.json", tsconfig),
            ("src/main.ts", VERSION_MAIN),
            ("src/app.module.ts", module),
            ("node_modules/@nestjs/config/index.d.ts", types),
        ];
        files.extend_from_slice(extra);
        let app = scratch_app(name, &files);
        nest_ultrafast(&["check", "--app", app.to_str().unwrap()])
    };
    let located = "src/app.module.ts:4:21";

    let old = package_json("@nestjs/config", "12.1.0");
    let (success, _, stderr) = check(
        "config-12.1.0",
        &[("node_modules/@nestjs/config/package.json", &old)],
    );
    assert!(!success, "{stderr}");
    assert_diagnostics(
        &stderr,
        "NU0010",
        &[(
            "@nestjs/config 12.1.0 is installed; nest-ultrafast supports >=12.1.1 <13.0.0",
            located,
        )],
    );

    let newer = package_json("@nestjs/config", "12.9.9");
    let (success, _, stderr) = check(
        "config-12.9.9",
        &[("node_modules/@nestjs/config/package.json", &newer)],
    );
    assert!(success, "{stderr}");

    let dotenv = package_json("dotenv", "19.0.0");
    let (success, _, stderr) = check(
        "config-dotenv-19",
        &[
            ("node_modules/@nestjs/config/package.json", &newer),
            (
                "node_modules/@nestjs/config/node_modules/dotenv/package.json",
                &dotenv,
            ),
        ],
    );
    assert!(!success, "{stderr}");
    assert_diagnostics(
        &stderr,
        "NU0010",
        &[(
            "@nestjs/config runs dotenv 19.0.0, which nest-ultrafast does not reproduce: it supports dotenv >=18.0.3 <19.0.0",
            located,
        )],
    );

    // dotenv resolves from the repository (18.0.3); es-toolkit 2 sits beside the package.
    let toolkit = package_json("es-toolkit", "2.0.0");
    let (success, _, stderr) = check(
        "config-es-toolkit-2",
        &[
            ("node_modules/@nestjs/config/package.json", &newer),
            (
                "node_modules/@nestjs/config/node_modules/es-toolkit/package.json",
                &toolkit,
            ),
        ],
    );
    assert!(!success, "{stderr}");
    assert_diagnostics(
        &stderr,
        "NU0010",
        &[(
            "@nestjs/config runs es-toolkit 2.0.0, which nest-ultrafast does not reproduce: it supports es-toolkit >=1.53.1 <2.0.0",
            located,
        )],
    );
}

#[test]
fn unsupported_swagger_forms_fail_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported-swagger");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    let expected = [
        // `DocumentBuilder`/`SwaggerModule` in main.ts and @nestjs/swagger's plugin with the
        // tsc builder are served as the build computes them (M16, tests/swagger_setup.rs).
        (
            "NU0010",
            "nest-cli.json:7:17",
            "the compiler plugin `@nestjs/graphql` is not supported: with the tsc builder it rewrites the JavaScript that `nest build` emits, which the build does not reproduce",
        ),
        (
            "NU0010",
            "src/cat.dto.ts:14:27",
            "`@ApiProperty()`: `example()` runs code when the class is defined: nest-ultrafast accepts literals, object and array literals, classes, enums, module-level `const`s and functions (which it does not call) here",
        ),
        (
            "NU0010",
            "src/cat.dto.ts:18:31",
            "`@ApiProperty()`: `CONFIG.docs!` could be `null` or `undefined` when this decorator runs: nest-ultrafast reads properties of enums, classes, namespace imports and object literal `const`s here",
        ),
        (
            "NU0010",
            "src/cats.controller.ts:13:10",
            "`@ApiTags()` takes tag names (strings) here: for an object, @nestjs/swagger reads `name` and warns about `parent` and `kind` when the class is defined",
        ),
        (
            "NU0010",
            "src/cats.controller.ts:19:16",
            "`@ApiResponse()` takes an object literal of options here: @nestjs/swagger reads its properties and writes `type`, `isArray` and `description` into it when the class is defined",
        ),
        (
            "NU0010",
            "src/cats.controller.ts:20:17",
            "`@ApiExtension()` takes a key that starts with `x-` (a string literal) here: @nestjs/swagger throws when the class is defined otherwise",
        ),
        (
            "NU0010",
            "src/cats.controller.ts:21:36",
            "a function `enum` of `@ApiQuery()` is called when the class is defined; pass the enum itself here",
        ),
        (
            "NU0010",
            "src/cats.controller.ts:22:3",
            "`@ApiLink` of @nestjs/swagger is not supported yet",
        ),
        (
            "NU0004",
            "src/doc.guard.ts:9:42",
            "`swagger/apiOperation` is metadata that the decorators of @nestjs/swagger write, which the build leaves out; reading it is not supported",
        ),
        (
            "NU0001",
            "src/cats.service.ts:4:1",
            "`@ApiTags` is not supported yet",
        ),
        (
            "NU0003",
            "src/cat.dto.ts:28:27",
            "`ValidationPipe` cannot validate `UpdateCatDto` yet: it has class inheritance",
        ),
    ];
    for (code, location, message) in expected {
        assert!(
            stderr.contains(&format!("error[{code}]: {message}\n  --> {location}\n")),
            "missing {code} {message} at {location} in:\n{stderr}"
        );
    }
    // The accepted forms (literals, a nested property of an object literal `const`, a lazy
    // type, a template of a `const`, an enum, a class, `@ApiProperty()` on a method) are not
    // reported.
    for line in [
        "src/cat.dto.ts:23:",
        "src/cats.controller.ts:29:",
        "src/cats.controller.ts:30:",
        "src/cats.controller.ts:31:",
        "src/cats.controller.ts:37:",
    ] {
        assert!(
            !stderr.contains(&format!("--> {line}")),
            "{line} in:\n{stderr}"
        );
    }
    assert!(stderr.contains("(11 errors)"), "{stderr}");
}

/// @nestjs/swagger outside its tested range fails once, at the first decorator; the
/// swc builder runs its CLI plugin read-only (it only writes `metadata.ts`), so the
/// plugin is accepted there.
#[test]
fn swagger_versions_and_the_swc_builder_plugin() {
    let tsconfig = include_str!("fixtures/unsupported-swagger/tsconfig.json");
    let main = include_str!("fixtures/unsupported-reqres/src/main.ts");
    let module = "import { Module } from '@nestjs/common';\nimport { CatsController } from './cats.controller';\n\n@Module({ controllers: [CatsController] })\nexport class AppModule {}\n";
    let controller = "import { Controller, Get } from '@nestjs/common';\nimport { ApiOperation, ApiTags } from '@nestjs/swagger';\n\n@ApiTags('cats')\n@Controller('cats')\nexport class CatsController {\n  @Get()\n  @ApiOperation({ summary: 'list' })\n  list() {\n    return [];\n  }\n}\n";
    let old = scratch_app(
        "swagger-old",
        &[
            (
                "node_modules/@nestjs/swagger/package.json",
                r#"{ "name": "@nestjs/swagger", "version": "12.1.1", "types": "index.d.ts" }"#,
            ),
            (
                "node_modules/@nestjs/swagger/index.d.ts",
                "export declare function ApiTags(...tags: string[]): ClassDecorator & MethodDecorator;\nexport declare function ApiOperation(options: object): MethodDecorator;\n",
            ),
            ("tsconfig.json", tsconfig),
            ("src/main.ts", main),
            ("src/app.module.ts", module),
            ("src/cats.controller.ts", controller),
        ],
    );
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", old.to_str().unwrap()]);
    assert!(!success, "{stderr}");
    assert!(
        stderr.contains("error[NU0010]: @nestjs/swagger 12.1.1 is installed; nest-ultrafast supports >=12.1.2 <13.0.0\n  --> src/cats.controller.ts:4:1"),
        "{stderr}"
    );
    assert!(stderr.contains("(1 error)"), "{stderr}");

    let swc = scratch_app(
        "swagger-swc",
        &[
            (
                "nest-cli.json",
                r#"{ "sourceRoot": "src", "compilerOptions": { "builder": "swc", "typeCheck": true, "plugins": ["@nestjs/swagger"] } }"#,
            ),
            ("tsconfig.json", tsconfig),
            ("src/main.ts", main),
            ("src/app.module.ts", module),
            ("src/cats.controller.ts", controller),
        ],
    );
    let (success, _, stderr) = nest_ultrafast(&["check", "--app", swc.to_str().unwrap()]);
    assert!(success, "{stderr}");
}
