//! Nest's Standard Schema pipe and serializer with zod and valibot schemas (M21,
//! frontend/lib/standard-schema.mjs, packages/zod.mjs, packages/valibot.mjs): the
//! supported forms check, and every form outside the subset is a located diagnostic with
//! its exact message (the negative controls of difftest/apps/standard-schema-zod,
//! standard-schema-valibot, sample-35-zod-validation and sample-36-valibot-serializer).
//!
//! These need Node.js and `npm install` at the repository root (TypeScript, the
//! `@nestjs/*` declarations, zod 4.6.7; valibot 1.5.0 is copied from the
//! standard-schema-valibot difftest app, since the root's is prisma's 1.4.2).

use std::{
    path::{Path, PathBuf},
    process::Command,
};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";

/// `nest-ultrafast check` of an app with this `src/app.module.ts` (and valibot 1.5.0
/// when `valibot`): success and stderr.
fn check(name: &str, module: &str, valibot: bool) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    for (path, text) in [
        ("tsconfig.json", TSCONFIG),
        ("src/main.ts", MAIN),
        ("src/app.module.ts", module),
    ] {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    if valibot {
        let from = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../difftest/apps/standard-schema-valibot/node_modules/valibot");
        copy_dir(&from, &app.join("node_modules/valibot"));
    }
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &to.join(entry.file_name()));
        } else {
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

/// Exactly these diagnostics (`NUxxxx message`, `line:column` in src/app.module.ts), in
/// this order, and no other.
fn refused(name: &str, module: &str, valibot: bool, expected: &[(&str, &str)]) {
    let (ok, stderr) = check(name, module, valibot);
    assert!(!ok, "{name} was accepted:\n{stderr}");
    let lines: Vec<&str> = stderr.lines().collect();
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if let Some(rest) = line.strip_prefix("error[") {
            let (code, message) = rest.split_once("]: ").unwrap();
            let at = lines[i + 1]
                .trim()
                .trim_start_matches("--> src/app.module.ts:");
            found.push((format!("{code} {message}"), at.to_owned()));
        }
    }
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(m, a)| ((*m).to_owned(), (*a).to_owned()))
        .collect();
    assert_eq!(found, expected, "{name}:\n{stderr}");
    let count = expected.len();
    let summary = if count == 1 {
        "(1 error)".to_owned()
    } else {
        format!("({count} errors)")
    };
    assert!(stderr.contains(&summary), "{name}: {summary}\n{stderr}");
}

#[test]
fn zod_supported_checks() {
    let (ok, stderr) = check(
        "schema-zod-supported",
        r#"import { Body, Controller, Get, Module, Post, Query, SerializeOptions, StandardSchemaValidationPipe, UseInterceptors, UsePipes, StandardSchemaSerializerInterceptor, Headers } from '@nestjs/common';
import { z } from 'zod';
const Inner = z.object({ a: z.literal('x'), b: z.enum(['p', 'q']).nullable() });
const S = z.object({ name: z.string().min(1).max(9), n: z.number().int().min(-1).max(5).optional(), list: z.array(Inner).max(3), ok: z.boolean() });

@Controller()
export class AppController {
  @Post()
  create(@Body({ schema: S }) body: unknown) {
    return body;
  }
  @Get()
  @UsePipes(new StandardSchemaValidationPipe({ transform: false, validateCustomDecorators: true, errorHttpStatusCode: 422, maxErrorMessagesLength: 10 }))
  get(@Query({ schema: S }) q: unknown) {
    return q;
  }
}

@Module({ controllers: [AppController] })
export class AppModule {}
"#,
        false,
    );
    assert!(ok, "{stderr}");
}

#[test]
fn zod_methods_is_refused() {
    refused(
        "schema-zod-methods",
        r#"import { Body, Controller, Get, Module, Post, Query, SerializeOptions, StandardSchemaValidationPipe, UseInterceptors, UsePipes, StandardSchemaSerializerInterceptor, Headers } from '@nestjs/common';
import { z } from 'zod';
const E = z.string().email();
const U = z.union([z.string(), z.number()]);
const M = z.string({ message: 'no' });
const K = z.number().min(1, 'too small');
const D = z.object({ d: z.string().default('x') });
const R = z.object({ e: E, other: z.object({}).strict() });

@Controller()
export class AppController {
  @Post('E')
  rE(@Body({ schema: E }) body: unknown) {
    return body;
  }

  @Post('U')
  rU(@Body({ schema: U }) body: unknown) {
    return body;
  }

  @Post('M')
  rM(@Body({ schema: M }) body: unknown) {
    return body;
  }

  @Post('K')
  rK(@Body({ schema: K }) body: unknown) {
    return body;
  }

  @Post('D')
  rD(@Body({ schema: D }) body: unknown) {
    return body;
  }

  @Post('R')
  rR(@Body({ schema: R }) body: unknown) {
    return body;
  }

}

@Module({ controllers: [AppController] })
export class AppModule {}
"#,
        false,
        &[
            (
                r#"NU0010 `.email()` of a zod schema is not supported yet (supported: .int(), .min(n), .max(n) of z.number(); .min(n), .max(n) of z.string() and z.array(); .optional(), .nullable())"#,
                "3:22",
            ),
            (
                r#"NU0010 `z.union()` is not supported yet in a schema (supported: z.object(), z.string(), z.number(), z.boolean(), z.array(), z.enum(), z.literal())"#,
                "4:11",
            ),
            (
                r#"NU0010 the options of `z.string()` (custom messages) are not supported yet"#,
                "5:20",
            ),
            (
                r#"NU0010 `.min()` takes one number literal here (custom messages are not supported yet)"#,
                "6:29",
            ),
            (
                r#"NU0010 `.default()` of a zod schema is not supported yet (supported: .int(), .min(n), .max(n) of z.number(); .min(n), .max(n) of z.string() and z.array(); .optional(), .nullable())"#,
                "7:36",
            ),
        ],
    );
}

#[test]
fn zod_not_a_const_is_refused() {
    refused(
        "schema-zod-not-a-const",
        r#"import { Body, Controller, Get, Module, Post, Query, SerializeOptions, StandardSchemaValidationPipe, UseInterceptors, UsePipes, StandardSchemaSerializerInterceptor, Headers } from '@nestjs/common';
import { z } from 'zod';
const make = () => z.object({ a: z.string() });
let L = z.string();

@Controller()
export class AppController {
  @Post()
  a(@Body({ schema: make() }) body: unknown) {
    return body;
  }

  @Post('l')
  l(@Body({ schema: L }) body: unknown) {
    return body;
  }
}

@Module({ controllers: [AppController] })
export class AppModule {}
"#,
        false,
        &[
            (
                r#"NU0003 `schema` must name a top-level `const` holding a zod or valibot schema here"#,
                "9:21",
            ),
            (
                r#"NU0003 `L` must name a top-level `const` initialized with the schema (read at build time): a `let`, a destructured or a nested declaration is not supported"#,
                "14:21",
            ),
        ],
    );
}

#[test]
fn zod_config_is_refused() {
    refused(
        "schema-zod-config",
        r#"import { Body, Controller, Get, Module, Post, Query, SerializeOptions, StandardSchemaValidationPipe, UseInterceptors, UsePipes, StandardSchemaSerializerInterceptor, Headers } from '@nestjs/common';
import { z } from 'zod';
z.config({ jitless: true });
const S = z.object({ toString: z.string(), constructor: z.number() });

@Controller()
export class AppController {
  @Post()
  create(@Body({ schema: S }) body: unknown) {
    return body;
  }
}

@Module({ controllers: [AppController] })
export class AppModule {}
"#,
        false,
        &[
            (
                r#"NU0010 `z.config` of zod changes how every schema answers (its messages, its locale): it is not supported"#,
                "3:1",
            ),
            (
                r#"NU0010 the key `toString` is inherited from a JavaScript prototype, so the schema would read the inherited value: it is not supported"#,
                "4:22",
            ),
        ],
    );
}

#[test]
fn zod_parse_in_code_is_refused() {
    refused(
        "schema-zod-parse-in-code",
        r#"import { Body, Controller, Get, Module, Post, Query, SerializeOptions, StandardSchemaValidationPipe, UseInterceptors, UsePipes, StandardSchemaSerializerInterceptor, Headers } from '@nestjs/common';
import { z } from 'zod';
const S = z.object({ a: z.string() });

@Controller()
export class AppController {
  @Post()
  create(@Body() body: unknown) {
    return S.parse(body);
  }
}

@Module({ controllers: [AppController] })
export class AppModule {}
"#,
        false,
        &[(
            r#"NU0010 `S.parse()` is code of the package zod: calling it is not supported"#,
            "9:12",
        )],
    );
}

#[test]
fn options_is_refused() {
    refused(
        "schema-options",
        r#"import { Body, Controller, Get, Module, Post, Query, SerializeOptions, StandardSchemaValidationPipe, UseInterceptors, UsePipes, StandardSchemaSerializerInterceptor, Headers } from '@nestjs/common';
import { z } from 'zod';
const S = z.object({ a: z.string() });

@Controller()
export class AppController {
  @Post()
  @UsePipes(new StandardSchemaValidationPipe({ exceptionFactory: () => new Error('x') }))
  a(@Body({ schema: S }) body: unknown) {
    return body;
  }

  @Post('b')
  @UsePipes(new StandardSchemaValidationPipe({ errorHttpStatusCode: 499 as 400 }))
  b(@Body({}) body: unknown) {
    return body;
  }

  @Get()
  @UseInterceptors(StandardSchemaSerializerInterceptor)
  @SerializeOptions({ excludeExtraneousValues: true })
  c(@Headers({ schema: S } as any) h: unknown) {
    return h;
  }
}

@Module({ controllers: [AppController] })
export class AppModule {}
"#,
        false,
        &[
            (
                r#"NU0001 the option `exceptionFactory` of `StandardSchemaValidationPipe` is not supported yet (supported: transform, validateCustomDecorators, errorHttpStatusCode, maxErrorMessagesLength)"#,
                "8:48",
            ),
            (
                r#"NU0001 `errorHttpStatusCode` must be a status of `HttpErrorByCode` (a number or an `HttpStatus` member) here"#,
                "14:69",
            ),
            (
                r#"NU0003 `@Body({})`: an object without `schema` or `pipes` is taken as a pipe by Nest, which is not supported"#,
                "15:11",
            ),
            (
                r#"NU0001 `@SerializeOptions()` takes `{ schema }` here (the options of class-transformer and `validateOptions` are not supported yet)"#,
                "21:21",
            ),
            (
                r#"NU0003 `@Headers()` takes a header name as a string literal"#,
                "22:14",
            ),
        ],
    );
}

#[test]
fn valibot_supported_checks() {
    let (ok, stderr) = check(
        "schema-valibot-supported",
        r#"import { Body, Controller, Get, Module, Post, Query, SerializeOptions, StandardSchemaValidationPipe, UseInterceptors, UsePipes, StandardSchemaSerializerInterceptor, Headers } from '@nestjs/common';
import * as v from 'valibot';
const S = v.pipe(v.object({ a: v.string(), n: v.number() }), v.transform((input) => ({ ...input, both: input.a + input.n })));

@Controller()
export class AppController {
  @Post()
  create(@Body({ schema: S }) body: unknown) {
    return body;
  }
  @Get()
  @UseInterceptors(StandardSchemaSerializerInterceptor)
  @SerializeOptions({ schema: S })
  get() {
    return {};
  }
}

@Module({ controllers: [AppController] })
export class AppModule {}
"#,
        true,
    );
    assert!(ok, "{stderr}");
}

#[test]
fn valibot_refused_is_refused() {
    refused(
        "schema-valibot-refused",
        r#"import { Body, Controller, Get, Module, Post, Query, SerializeOptions, StandardSchemaValidationPipe, UseInterceptors, UsePipes, StandardSchemaSerializerInterceptor, Headers } from '@nestjs/common';
import * as v from 'valibot';
v.setGlobalConfig({ lang: 'de' });
const O = v.object({ o: v.optional(v.string()) });
const T = v.pipe(v.string(), v.transform(async (x) => x));
const F = v.pipe(v.string(), v.transform(function (x) { return x; }));
const C = v.pipe(v.string(), v.minLength(2));
const M = v.string('custom');
const P = v.object({ toString: v.string(), length: v.number(), map: v.string() });

@Controller()
export class AppController {
  @Post('O')
  rO(@Body({ schema: O }) body: unknown) {
    return body;
  }

  @Post('T')
  rT(@Body({ schema: T }) body: unknown) {
    return body;
  }

  @Post('F')
  rF(@Body({ schema: F }) body: unknown) {
    return body;
  }

  @Post('C')
  rC(@Body({ schema: C }) body: unknown) {
    return body;
  }

  @Post('M')
  rM(@Body({ schema: M }) body: unknown) {
    return body;
  }

  @Post('P')
  rP(@Body({ schema: P }) body: unknown) {
    return body;
  }

}

@Module({ controllers: [AppController] })
export class AppModule {}
"#,
        true,
        &[
            (
                r#"NU0010 `v.setGlobalConfig` of valibot changes how every schema answers (its messages, its configuration): it is not supported"#,
                "3:1",
            ),
            (
                r#"NU0010 `v.optional()` is not supported yet in a schema (supported: v.object(), v.string(), v.number(), v.pipe() with v.transform())"#,
                "4:25",
            ),
            (
                r#"NU0010 an async function in `v.transform()` is not supported (the transformed value would be its promise)"#,
                "5:42",
            ),
            (
                r#"NU0010 `v.transform()` takes an arrow function here"#,
                "6:42",
            ),
            (
                r#"NU0010 `v.minLength(2)` in `v.pipe()` is not supported yet (supported: `v.transform(arrow function)`)"#,
                "7:30",
            ),
            (
                r#"NU0010 a custom message of `v.string()` is not supported yet"#,
                "8:20",
            ),
            (
                r#"NU0010 the key `toString` is inherited from a JavaScript prototype, so the schema would read the inherited value: it is not supported"#,
                "9:22",
            ),
        ],
    );
}

#[test]
fn valibot_old_is_refused() {
    refused(
        "schema-valibot-old",
        r#"import { Body, Controller, Get, Module, Post, Query, SerializeOptions, StandardSchemaValidationPipe, UseInterceptors, UsePipes, StandardSchemaSerializerInterceptor, Headers } from '@nestjs/common';
import * as v from 'valibot';
const S = v.object({ a: v.string() });

@Controller()
export class AppController {
  @Post()
  create(@Body({ schema: S }) body: unknown) {
    return body;
  }
}

@Module({ controllers: [AppController] })
export class AppModule {}
"#,
        false,
        &[(
            r#"NU0010 valibot 1.4.2 is installed; nest-ultrafast supports >=1.5.0 <2.0.0"#,
            "8:26",
        )],
    );
}
