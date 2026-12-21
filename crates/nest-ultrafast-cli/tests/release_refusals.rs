//! Forms whose answer below a fixing release nest-ultrafast cannot reproduce and refuses
//! instead (frontend/lib/versions.mjs `FIXED_IN`): `ParseUUIDPipe`'s `version` 1, 2, 6, 8
//! and `'all'` below @nestjs/common 12.1.2 (`uuidVersions`), and, below @nestjs/common
//! 12.1.1 in an application that sets log levels, a `Logger` the runtime cannot tell
//! apart from another of its context and `timestamp` option (`loggerInstances`, R7).
//! Each is a located NU0010 naming the installed and the fixing release (the text
//! scripts/ci/drift.mjs leaves the floor job's apps out by).
//!
//! These need Node.js and `npm install` at the repository root; the installed release is
//! faked in a copy of the repository's `@nestjs/common` in each scratch app (its types
//! are the newest release's, as a cast would make them).

use std::{
    path::{Path, PathBuf},
    process::Command,
};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN_LEVELS: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule, { logger: ['error', 'warn', 'log'] });\n  await app.listen(3000);\n}\nvoid bootstrap();\n";
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";
const MODULE: &str =
    "import { Controller, Get, Logger, Module, Param, ParseUUIDPipe } from '@nestjs/common';

const CONTEXT = 'Shared';

@Controller()
export class AppController {
  private readonly logger = new Logger(AppController.name);
  private readonly shared = new Logger(CONTEXT);
  private readonly timed = new Logger(CONTEXT, { timestamp: true });

  @Get('one/:id')
  one(@Param('id', new ParseUUIDPipe({ version: '1' })) id: string) {
    this.logger.log(id);
    return id;
  }

  @Get('all/:id')
  all(@Param('id', new ParseUUIDPipe({ version: 'all' })) id: string) {
    return id;
  }

  @Get('four/:id')
  four(@Param('id', new ParseUUIDPipe({ version: '4' })) id: string) {
    return id;
  }

  @Get('log')
  log() {
    const local = new Logger('Local');
    local.log('x');
    this.shared.log('y');
    this.timed.log('z');
    return 'ok';
  }
}

@Controller('other')
export class OtherController {
  private readonly again = new Logger('Shared');

  @Get()
  get() {
    this.again.log('a');
    return 'b';
  }
}

@Module({ controllers: [AppController, OtherController] })
export class AppModule {}
";

/// `line:column` (1-based) of `text` (+ `offset`) in `MODULE`.
fn location(text: &str, offset: usize) -> String {
    let at = MODULE.find(text).expect(text) + offset;
    let line_start = MODULE[..at].rfind('\n').map_or(0, |i| i + 1);
    format!(
        "{}:{}",
        MODULE[..at].matches('\n').count() + 1,
        at - line_start + 1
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

/// `nest-ultrafast check` of `MODULE` (with `main`) under a copy of the repository's
/// `@nestjs/common` whose `version` is `common`: success and stderr.
fn check(name: &str, main: &str, common: &str) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    for (path, text) in [
        ("tsconfig.json", TSCONFIG),
        ("src/main.ts", main),
        ("src/app.module.ts", MODULE),
    ] {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../node_modules");
    let dir = app.join("node_modules/@nestjs/common");
    copy_dir(&root.join("@nestjs/common"), &dir);
    let manifest = std::fs::read_to_string(dir.join("package.json")).unwrap();
    let key = "\"version\": \"";
    let start = manifest.find(key).expect("a version") + key.len();
    let end = start + manifest[start..].find('"').unwrap();
    let manifest = format!("{}{common}{}", &manifest[..start], &manifest[end..]);
    std::fs::write(dir.join("package.json"), manifest).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn uuid_refusals(common: &str) -> Vec<String> {
    vec![
        format!(
            "error[NU0010]: `ParseUUIDPipe` `version: '1'` of @nestjs/common {common}, before 12.1.2, has no pattern for it, so every value fails with `Validation failed (uuid v 1 is expected)`, which nest-ultrafast does not reproduce: update @nestjs/common to 12.1.2 or later\n  --> src/app.module.ts:{}\n",
            location("version: '1'", 0)
        ),
        format!(
            "error[NU0010]: `ParseUUIDPipe` `version: 'all'` of @nestjs/common {common}, before 12.1.2, rejects a value with `Validation failed (uuid v all is expected)`, which nest-ultrafast does not reproduce: update @nestjs/common to 12.1.2 or later\n  --> src/app.module.ts:{}\n",
            location("version: 'all'", 0)
        ),
    ]
}

fn logger_refusals(common: &str) -> Vec<String> {
    vec![
        format!(
            "error[NU0010]: `new Logger('Local')` of @nestjs/common {common}, before 12.1.1, is made anew on each call here, and each keeps the log levels its first call finds (the application sets log levels), which nest-ultrafast does not reproduce: update @nestjs/common to 12.1.1 or later\n  --> src/app.module.ts:{}\n",
            location("new Logger('Local')", 0)
        ),
        format!(
            "error[NU0010]: `new Logger('Shared')` of @nestjs/common {common}, before 12.1.1, is another `Logger` with the context and `timestamp` option of the one at src/app.module.ts:{}, and each keeps the log levels its first call finds (the application sets log levels), which nest-ultrafast does not reproduce: update @nestjs/common to 12.1.1 or later\n  --> src/app.module.ts:{}\n",
            location("new Logger(CONTEXT);", 0),
            location("new Logger('Shared')", 0)
        ),
    ]
}

fn assert_exactly(name: &str, main: &str, common: &str, expected: &[String]) {
    let (success, stderr) = check(name, main, common);
    assert_eq!(success, expected.is_empty(), "{name}: {stderr}");
    for diagnostic in expected {
        assert!(
            stderr.contains(diagnostic.as_str()),
            "{name}: missing {diagnostic:?} in:\n{stderr}"
        );
    }
    assert_eq!(
        stderr.matches("error[NU").count(),
        expected.len(),
        "{name}: other diagnostics in:\n{stderr}"
    );
}

/// The floor job's @nestjs/common (12.0.0) and 12.1.0: both refusals; the `Logger`s only
/// in an application that sets log levels.
#[test]
fn below_12_1_1_uuid_versions_and_shared_loggers_are_refused() {
    for common in ["12.0.0", "12.1.0"] {
        let mut both = uuid_refusals(common);
        both.extend(logger_refusals(common));
        assert_exactly(
            &format!("release-refusals-levels-{common}"),
            MAIN_LEVELS,
            common,
            &both,
        );
        assert_exactly(
            &format!("release-refusals-{common}"),
            MAIN,
            common,
            &uuid_refusals(common),
        );
    }
}

/// From 12.1.1 a `Logger` follows the levels; from 12.1.2 every `version` has a pattern.
#[test]
fn each_refusal_ends_at_its_fixing_release() {
    assert_exactly(
        "release-refusals-12-1-1",
        MAIN_LEVELS,
        "12.1.1",
        &uuid_refusals("12.1.1"),
    );
    assert_exactly("release-refusals-12-1-2", MAIN_LEVELS, "12.1.2", &[]);
}
