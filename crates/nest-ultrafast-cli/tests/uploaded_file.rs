//! `@UploadedFile()` and `@UploadedFiles()` where the application sets `request.file` or
//! `request.files` itself (frontend/lib/uploaded-file.mjs): Node hands the handler that
//! value, the binary only what an upload interceptor stored, so the assignment is refused.
//!
//! These need Node.js and `npm install` at the repository root.

use std::{path::PathBuf, process::Command};

const TSCONFIG: &str = r#"{ "compilerOptions": { "module": "nodenext", "target": "es2023", "strict": true, "experimentalDecorators": true, "emitDecoratorMetadata": true, "outDir": "dist", "rootDir": "src", "types": ["node"], "skipLibCheck": true }, "include": ["src"] }"#;

/// The diagnostics of `check` with their places. `guard` is line 6 (from column 5) of the
/// module, `parameter` the handler's and `more` line 2.
fn check(
    name: &str,
    fastify: bool,
    guard: &str,
    parameter: &str,
    more: &str,
) -> Vec<(String, String)> {
    let app =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("uploaded-file-{name}-{fastify}"));
    let _ = std::fs::remove_dir_all(&app);
    let (adapter, package) = if fastify {
        ("FastifyAdapter", "platform-fastify")
    } else {
        ("ExpressAdapter", "platform-express")
    };
    let main = format!(
        "import {{ NestFactory }} from '@nestjs/core';\nimport {{ {adapter} }} from '@nestjs/{package}';\nimport {{ AppModule }} from './app.module.js';\nconst app = await NestFactory.create(AppModule, new {adapter}());\nawait app.listen(3000);\n"
    );
    let module = format!(
        "import {{ CanActivate, Controller, createParamDecorator, ExecutionContext, Injectable, Module, Post, Req, UploadedFile, UploadedFiles, UseGuards }} from '@nestjs/common';\n{more}\n@Injectable()\nexport class G implements CanActivate {{\n  canActivate(context: ExecutionContext) {{\n    {guard}\n    return true;\n  }}\n}}\n@Controller()\nexport class C {{\n  @UseGuards(G)\n  @Post()\n  a({parameter}) {{ return 'x'; }}\n}}\n@Module({{ controllers: [C] }})\nexport class AppModule {{}}\nexport type Used = [typeof createParamDecorator, typeof Req, typeof UploadedFile, typeof UploadedFiles];\n"
    );
    for (path, text) in [
        ("package.json", r#"{ "name": "app", "type": "module" }"#),
        ("tsconfig.json", TSCONFIG),
        ("src/main.ts", &main),
        ("src/app.module.ts", &module),
    ] {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = stderr.lines().collect();
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if let Some(rest) = line.strip_prefix("error[") {
            let (code, message) = rest.split_once("]: ").unwrap();
            let at = lines[i + 1].trim().trim_start_matches("--> ");
            found.push((format!("{code} {message}"), at.to_owned()));
        }
    }
    assert_eq!(
        output.status.success(),
        found.is_empty(),
        "{name}: {stderr}"
    );
    found
}

fn message(target: &str, decorator: &str) -> String {
    format!(
        "NU0004 assigning `{target}` is not supported in an application that uses `@{decorator}()`: set on the request, it is what Nest gives the handler, and nest-ultrafast reads only what an upload interceptor stored"
    )
}

#[test]
fn a_file_the_application_sets_is_refused_with_the_decorator() {
    const REQUEST: &str = "const request = context.switchToHttp().getRequest();";
    const FILE: &str = "@UploadedFile() file: unknown";
    for fastify in [false, true] {
        for (name, guard, parameter, more, target, decorator, at) in [
            (
                "member",
                format!("{REQUEST} request.file = 1;"),
                FILE,
                "",
                "request.file",
                "UploadedFile",
                "src/app.module.ts:6:58",
            ),
            (
                "element",
                format!("{REQUEST} request['file'] = 1;"),
                FILE,
                "",
                "request['file']",
                "UploadedFile",
                "src/app.module.ts:6:58",
            ),
            (
                "files",
                format!("{REQUEST} request.files = [];"),
                "@UploadedFiles() files: unknown",
                "",
                "request.files",
                "UploadedFiles",
                "src/app.module.ts:6:58",
            ),
            (
                "increment",
                format!("{REQUEST} request.file++;"),
                FILE,
                "",
                "request.file",
                "UploadedFile",
                "src/app.module.ts:6:58",
            ),
            (
                "inline",
                "context.switchToHttp().getRequest<R>().file = 1;".to_owned(),
                FILE,
                "interface R { file?: unknown }",
                "context.switchToHttp().getRequest<R>().file",
                "UploadedFile",
                "src/app.module.ts:6:5",
            ),
            // The request in another object, and given to a function.
            (
                "held",
                format!("{REQUEST} const o = {{ request }}; o.request.file = 1;"),
                FILE,
                "",
                "o.request.file",
                "UploadedFile",
                "src/app.module.ts:6:81",
            ),
            (
                "helper",
                "put(context.switchToHttp().getRequest());".to_owned(),
                FILE,
                "function put(r: { file?: unknown }) { r.file = 1; }",
                "r.file",
                "UploadedFile",
                "src/app.module.ts:2:39",
            ),
            (
                "decorator",
                String::new(),
                "@Put() put: unknown, @UploadedFile() file: unknown",
                "const Put = createParamDecorator((d: unknown, c: ExecutionContext) => { const r = c.switchToHttp().getRequest(); r.file = 1; return d; });",
                "r.file",
                "UploadedFile",
                "src/app.module.ts:2:114",
            ),
        ] {
            assert_eq!(
                check(name, fastify, &guard, parameter, more),
                [(message(target, decorator), at.to_owned())],
                "{name}"
            );
        }
    }
}

#[test]
fn other_assignments_stay_accepted() {
    const REQUEST: &str = "const request = context.switchToHttp().getRequest();";
    const FILE: &str = "@UploadedFile() file: unknown";
    for fastify in [false, true] {
        for (name, guard, parameter, more) in [
            // Without the decorator, or with the other one.
            (
                "alone",
                format!("{REQUEST} request.file = 1;"),
                "@Req() request: any",
                "",
            ),
            ("other", format!("{REQUEST} request.files = [];"), FILE, ""),
            (
                "own-name",
                format!("{REQUEST} request.avatar = 1;"),
                FILE,
                "",
            ),
            (
                "read",
                format!("{REQUEST} if (request.file) request.user = 1;"),
                FILE,
                "",
            ),
            // Objects that are no request.
            (
                "object",
                "const out: any = {}; out.file = 1;".to_owned(),
                FILE,
                "",
            ),
            (
                "class",
                "const d = new D(); d.file = 1;".to_owned(),
                FILE,
                "class D { file = 0; }",
            ),
        ] {
            assert_eq!(check(name, fastify, &guard, parameter, more), [], "{name}");
        }
    }
}
