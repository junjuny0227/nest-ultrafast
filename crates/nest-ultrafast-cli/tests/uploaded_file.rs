//! `@UploadedFile()` and `@UploadedFiles()` where the application sets `request.file` or
//! `request.files` itself, or an object that is no request: nothing is refused, since the
//! handler gets what is on the request (difftest/apps/uploaded-file).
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

#[test]
fn whatever_sets_a_file_is_accepted() {
    const REQUEST: &str = "const request = context.switchToHttp().getRequest();";
    const FILE: &str = "@UploadedFile() file: unknown";
    const BOTH: &str = "@UploadedFile() file: unknown, @UploadedFiles() files: unknown";
    const GIVEN: &str = "context.switchToHttp().getRequest()";
    for fastify in [false, true] {
        for (name, guard, parameter, more) in [
            // On the request.
            ("member", format!("{REQUEST} request.file = 1;"), FILE, ""),
            (
                "element",
                format!("{REQUEST} request['file'] = 1;"),
                FILE,
                "",
            ),
            ("files", format!("{REQUEST} request.files = [];"), BOTH, ""),
            (
                "inline",
                "context.switchToHttp().getRequest<R>().file = 1;".to_owned(),
                FILE,
                "interface R { file?: unknown }",
            ),
            (
                "assign",
                format!("Object.assign({GIVEN}, {{ file: 'x' }});"),
                BOTH,
                "",
            ),
            (
                "helper",
                format!("put({GIVEN});"),
                FILE,
                "function put(r: { file?: unknown }) { r.file = 1; }",
            ),
            (
                "decorator",
                String::new(),
                "@Put() put: unknown, @UploadedFile() file: unknown",
                "const Put = createParamDecorator((d: unknown, c: ExecutionContext) => { const r = c.switchToHttp().getRequest(); r.file = 1; return d; });",
            ),
            // On something else.
            (
                "rows",
                "const rows: any[] = [{}]; for (const row of rows) row.file = 'q';".to_owned(),
                FILE,
                "",
            ),
            (
                "parsed",
                "const m = JSON.parse('{}'); m.file = 'x';".to_owned(),
                FILE,
                "",
            ),
            (
                "fill",
                "fill({});".to_owned(),
                FILE,
                "function fill(target: any) { target.file = 'a'; }",
            ),
        ] {
            assert_eq!(check(name, fastify, &guard, parameter, more), [], "{name}");
        }
    }
}
