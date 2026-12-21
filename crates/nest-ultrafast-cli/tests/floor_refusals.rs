//! File uploads below the releases nest-ultrafast reproduces them from
//! (frontend/lib/versions.mjs `FIXED_IN`: `multerUploads`, @nestjs/platform-express 12.5.0,
//! and `parseFilePipe`, @nestjs/common 12.5.0): every form is a located NU0010 naming the
//! installed and the fixing release (`<package> <installed>, before <fix>,`, the text
//! scripts/ci/drift.mjs leaves the floor job's apps out by), each package by its own
//! installed release, and accepted from 12.5.0 on. `@UploadedFile()` by itself reads
//! `req.file` as every 12.x release does and is accepted.
//!
//! These need Node.js and `npm install` at the repository root; the installed releases
//! are faked in copies of the repository's `@nestjs/common` and `@nestjs/platform-express`
//! in each scratch app (a link would resolve to the repository's own).

use std::{
    path::{Path, PathBuf},
    process::Command,
};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";
const MODULE: &str = "import { Controller, MaxFileSizeValidator, Module, ParseFilePipe, ParseFilePipeBuilder, Post, UploadedFile, UploadedFiles, UseInterceptors } from '@nestjs/common';
import { FileInterceptor, FilesInterceptor, MulterModule } from '@nestjs/platform-express';

@Controller()
export class AppController {
  @Post('one')
  @UseInterceptors(FileInterceptor('file'))
  one(@UploadedFile(new ParseFilePipe({ validators: [new MaxFileSizeValidator({ maxSize: 1000 })] })) file: unknown) {
    return 'one';
  }

  @Post('built')
  @UseInterceptors(FileInterceptor('file', { limits: { fileSize: 2000 } }))
  built(@UploadedFile(new ParseFilePipeBuilder().addMaxSizeValidator({ maxSize: 1000 }).build()) file: unknown) {
    return 'built';
  }

  @Post('many')
  @UseInterceptors(FilesInterceptor('files', 2))
  many(@UploadedFiles(ParseFilePipe) files: unknown) {
    return 'many';
  }

  @Post('plain')
  plain(@UploadedFile() file: unknown) {
    return 'plain';
  }
}

@Module({ imports: [MulterModule] })
export class PlainModule {}

@Module({ imports: [PlainModule, MulterModule.register({ limits: { fileSize: 4000 } })], controllers: [AppController] })
export class AppModule {}
";

const MULTER_WHY: &str = "answers file uploads with other error messages and limits (Nest's multer interceptors changed up to 12.5.0, and it runs multer 2.2.0 to 2.4.0 before 12.3.0), which nest-ultrafast does not reproduce: update @nestjs/platform-express to 12.5.0 or later";
const PIPE_WHY: &str = "validates uploaded files with other code (its file pipe and validators changed up to 12.5.0, and it detects types with another file-type release before 12.3.3), which nest-ultrafast does not reproduce: update @nestjs/common to 12.5.0 or later";

/// The multer forms of `MODULE`: (what, the text it starts at, the offset of the
/// location in that text).
const MULTER_FORMS: &[(&str, &str, usize)] = &[
    ("`FileInterceptor()`", "FileInterceptor('file'))", 0),
    ("`FileInterceptor()`", "FileInterceptor('file', {", 0),
    ("`FilesInterceptor()`", "FilesInterceptor('files', 2)", 0),
    ("`MulterModule`", "imports: [MulterModule]", 10),
    ("`MulterModule.register()`", "MulterModule.register(", 0),
];
/// The same for `ParseFilePipe` and its builder.
const PIPE_FORMS: &[(&str, &str, usize)] = &[
    ("`ParseFilePipe`", "new ParseFilePipe({", 4),
    ("`ParseFilePipeBuilder`", "new ParseFilePipeBuilder()", 4),
    ("`ParseFilePipe`", "UploadedFiles(ParseFilePipe)", 14),
];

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

/// A copy of the repository's `package` in the app's `node_modules`, its `version`
/// replaced by `version`.
fn fake(app: &Path, package: &str, version: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../node_modules");
    let dir = app.join("node_modules").join(package);
    copy_dir(&root.join(package), &dir);
    let manifest = std::fs::read_to_string(dir.join("package.json")).unwrap();
    let key = "\"version\": \"";
    let start = manifest.find(key).expect("a version") + key.len();
    let end = start + manifest[start..].find('"').unwrap();
    let manifest = format!("{}{version}{}", &manifest[..start], &manifest[end..]);
    std::fs::write(dir.join("package.json"), manifest).unwrap();
}

/// `nest-ultrafast check` of `MODULE` with `@nestjs/common` and `@nestjs/platform-express`
/// faked at `common` and `platform`: success and stderr.
fn check(name: &str, common: &str, platform: &str) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    for (path, text) in [
        ("tsconfig.json", TSCONFIG),
        ("src/main.ts", MAIN),
        ("src/app.module.ts", MODULE),
    ] {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    fake(&app, "@nestjs/common", common);
    fake(&app, "@nestjs/platform-express", platform);
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Every form of `multer` (at platform-express `platform`) and `pipes` (at common
/// `common`) refused at its location, and nothing else.
fn assert_refused(name: &str, common: &str, platform: &str, multer: bool, pipes: bool) {
    let (success, stderr) = check(name, common, platform);
    assert!(!success, "{name}: {stderr}");
    let mut expected = Vec::new();
    if multer {
        for (what, text, offset) in MULTER_FORMS {
            expected.push(format!(
                "error[NU0010]: {what} of @nestjs/platform-express {platform}, before 12.5.0, {MULTER_WHY}\n  --> src/app.module.ts:{}\n",
                location(text, *offset)
            ));
        }
    }
    if pipes {
        for (what, text, offset) in PIPE_FORMS {
            expected.push(format!(
                "error[NU0010]: {what} of @nestjs/common {common}, before 12.5.0, {PIPE_WHY}\n  --> src/app.module.ts:{}\n",
                location(text, *offset)
            ));
        }
    }
    for diagnostic in &expected {
        assert!(
            stderr.contains(diagnostic),
            "{name}: missing {diagnostic:?} in:\n{stderr}"
        );
    }
    assert_eq!(
        stderr.matches("error[NU").count(),
        expected.len(),
        "{name}: other diagnostics in:\n{stderr}"
    );
}

#[test]
fn uploads_before_12_5_0_are_refused_naming_both_releases() {
    assert_refused("floor-refusals-12-4-2", "12.4.2", "12.4.2", true, true);
}

/// The floor job's install (@nestjs/common 12.0.0, @nestjs/platform-express 12.0.1).
#[test]
fn uploads_at_the_floor_are_refused_naming_both_releases() {
    assert_refused("floor-refusals-floor", "12.0.0", "12.0.1", true, true);
}

/// Each package by its own installed release (npm overrides can mix them).
#[test]
fn each_package_refuses_by_its_own_release() {
    assert_refused(
        "floor-refusals-old-express",
        "12.5.0",
        "12.4.2",
        true,
        false,
    );
    assert_refused("floor-refusals-old-common", "12.4.2", "12.5.0", false, true);
}

#[test]
fn uploads_from_12_5_0_are_accepted() {
    let (success, stderr) = check("floor-refusals-12-5-0", "12.5.0", "12.5.0");
    assert!(success, "{stderr}");
}
