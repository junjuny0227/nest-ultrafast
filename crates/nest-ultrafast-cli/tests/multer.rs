//! File uploads (frontend/lib/packages/multer.mjs, frontend/lib/parse-file-pipe.mjs): the
//! forms nest-ultrafast does not reproduce are located diagnostics (the negative controls
//! of difftest/apps/multer and difftest/apps/sample-29-file-upload).
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript and the
//! `@nestjs/*` type declarations).

use std::{
    path::{Path, PathBuf},
    process::Command,
};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";

/// `nest-ultrafast check` of an app whose `app.module.ts` imports `imports` and whose
/// controller is `controller` (a class body after `@Controller()`): success and stderr.
fn check(name: &str, imports: &str, controller: &str) -> (bool, String) {
    check_with(name, imports, controller, &[])
}

/// [`check`] with `packages` (name, version) faked in the app's own `node_modules`
/// beside a copy of the repository's `@nestjs/common` (a link would resolve to the
/// repository's, whose dependencies are the real ones).
fn check_with(
    name: &str,
    imports: &str,
    controller: &str,
    packages: &[(&str, &str)],
) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    let module = format!(
        "import {{ Body, Controller, FileTypeValidator, MaxFileSizeValidator, Module, ParseFilePipe, ParseFilePipeBuilder, Post, UploadedFile, UploadedFiles, UseInterceptors }} from '@nestjs/common';\nimport {{ FileFieldsInterceptor, FileInterceptor, FilesInterceptor, MulterModule }} from '@nestjs/platform-express';\n\n@Controller()\nexport class AppController {{\n{controller}}}\n\n@Module({{ imports: [{imports}], controllers: [AppController] }})\nexport class AppModule {{}}\n"
    );
    for (path, text) in [
        ("tsconfig.json", TSCONFIG.to_owned()),
        ("src/main.ts", MAIN.to_owned()),
        ("src/app.module.ts", module),
    ] {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    if !packages.is_empty() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../node_modules");
        copy_dir(
            &root.join("@nestjs/common"),
            &app.join("node_modules/@nestjs/common"),
        );
        for (package, version) in packages {
            let dir = app.join("node_modules").join(package);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("package.json"),
                format!("{{ \"name\": \"{package}\", \"version\": \"{version}\" }}\n"),
            )
            .unwrap();
        }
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

fn assert_refused(
    name: &str,
    imports: &str,
    controller: &str,
    code: &str,
    line_col: &str,
    message: &str,
) {
    let (success, stderr) = check(name, imports, controller);
    assert!(!success, "{name}: {stderr}");
    let expected = format!("error[{code}]: {message}\n  --> src/app.module.ts:{line_col}\n");
    assert!(
        stderr.contains(&expected),
        "{name}: missing {expected:?} in:\n{stderr}"
    );
}

const ONE: &str = "  @Post()\n  @UseInterceptors(FileInterceptor('file'))\n  upload(@UploadedFile() file: unknown) {\n    return String(file);\n  }\n";

#[test]
fn uploads_are_accepted() {
    let (success, stderr) = check(
        "multer-accepted",
        "MulterModule.register({ limits: { fileSize: 1024 * 1024 } })",
        "  @Post()\n  @UseInterceptors(FileFieldsInterceptor([{ name: 'a', maxCount: 1 }, { name: 'b' }], { limits: { files: 2 * 2 } }))\n  upload(@UploadedFiles(new ParseFilePipe({ validators: [new MaxFileSizeValidator({ maxSize: 10 })] })) files: unknown, @Body() body: unknown) {\n    return [files, body];\n  }\n\n  @Post('one')\n  @UseInterceptors(FileInterceptor('file'))\n  one(@UploadedFile(new ParseFilePipeBuilder().addFileTypeValidator({ fileType: 'png', skipMagicNumbersValidation: true }).build()) file: unknown) {\n    return String(file);\n  }\n\n  @Post('content')\n  @UseInterceptors(FileInterceptor('file'))\n  content(@UploadedFile(new ParseFilePipe({ validators: [new FileTypeValidator({ fileType: /^image\\//, fallbackToMimetype: true, overrideMimeType: false })] })) file: unknown) {\n    return String(file);\n  }\n",
    );
    assert!(success, "{stderr}");
}

/// What @nestjs/common's `FileTypeValidator` loads to read a file's bytes: file-type
/// exactly 22.3.0 and its dependencies in their tested ranges, checked only where the
/// bytes are read (not with `skipMagicNumbersValidation: true`).
#[test]
fn file_type_detection_needs_file_type_22_3_0() {
    let controller = |skip: &str| {
        format!(
            "  @Post()\n  @UseInterceptors(FileInterceptor('file'))\n  upload(@UploadedFile(new ParseFilePipeBuilder().addFileTypeValidator({{ fileType: 'jpeg'{skip} }}).build()) file: unknown, @UploadedFile(new ParseFilePipe({{ validators: [new FileTypeValidator({{ fileType: 'png'{skip} }})] }})) again: unknown) {{\n    return String(file) + String(again);\n  }}\n"
        )
    };
    let refused = |name: &str, packages: &[(&str, &str)], message: &str| {
        let (success, stderr) = check_with(name, "", &controller(""), packages);
        assert!(!success, "{name}: {stderr}");
        for line_col in ["8:51", "8:165"] {
            let expected =
                format!("error[NU0010]: {message}\n  --> src/app.module.ts:{line_col}\n");
            assert!(
                stderr.contains(&expected),
                "{name}: missing {expected:?} in:\n{stderr}"
            );
        }
    };
    refused(
        "multer-file-type-22.4",
        &[("file-type", "22.4.0")],
        "@nestjs/common runs file-type 22.4.0, which nest-ultrafast does not reproduce: it supports file-type 22.3.0",
    );
    refused(
        "multer-file-type-22.2",
        &[("file-type", "22.2.0")],
        "@nestjs/common runs file-type 22.2.0, which nest-ultrafast does not reproduce: it supports file-type 22.3.0",
    );
    refused(
        "multer-file-type-strtok3-11",
        &[("file-type", "22.3.0"), ("strtok3", "11.0.0")],
        "@nestjs/common runs strtok3 11.0.0, which nest-ultrafast does not reproduce: it supports strtok3 >=10.8.0 <11.0.0",
    );
    let (success, stderr) = check_with(
        "multer-file-type-newest",
        "",
        &controller(""),
        &[
            ("file-type", "22.3.0"),
            ("strtok3", "10.10.1"),
            ("token-types", "6.2.1"),
        ],
    );
    assert!(success, "{stderr}");
    let (success, stderr) = check_with(
        "multer-file-type-skipped",
        "",
        &controller(", skipMagicNumbersValidation: true"),
        &[("file-type", "22.4.0")],
    );
    assert!(success, "{stderr}");
}

#[test]
fn disk_storage_in_the_module_is_refused() {
    assert_refused(
        "multer-dest",
        "MulterModule.register({ dest: './uploads' })",
        ONE,
        "NU0010",
        "13:45",
        "`dest` is not supported: nest-ultrafast keeps uploaded files in memory (multer's memory storage); disk storage writes files, which a build does not reproduce",
    );
}

#[test]
fn a_storage_engine_of_an_interceptor_is_refused() {
    assert_refused(
        "multer-storage",
        "",
        "  @Post()\n  @UseInterceptors(FileInterceptor('file', { storage: {} as never }))\n  upload(@UploadedFile() file: unknown) {\n    return String(file);\n  }\n",
        "NU0010",
        "7:46",
        "`storage` is not supported: nest-ultrafast keeps uploaded files in memory (multer's memory storage); storage engines are application code multer calls back",
    );
}

#[test]
fn a_file_filter_is_refused() {
    assert_refused(
        "multer-file-filter",
        "",
        "  @Post()\n  @UseInterceptors(FilesInterceptor('files', 2, { fileFilter: (req, file, cb) => cb(null, true) }))\n  upload(@UploadedFiles() files: unknown) {\n    return String(files);\n  }\n",
        "NU0010",
        "7:51",
        "`fileFilter` is not supported yet: a function multer calls back for each file",
    );
}

#[test]
fn limits_as_a_function_are_refused() {
    assert_refused(
        "multer-limits-function",
        "",
        "  @Post()\n  @UseInterceptors(FileInterceptor('file', { limits: (() => ({})) as never }))\n  upload(@UploadedFile() file: unknown) {\n    return String(file);\n  }\n",
        "NU0010",
        "7:54",
        "`limits` as a function of the request is not supported yet",
    );
}

#[test]
fn a_computed_limit_is_refused() {
    assert_refused(
        "multer-limit-env",
        "",
        "  @Post()\n  @UseInterceptors(FileInterceptor('file', { limits: { fileSize: Number(process.env.MAX) } }))\n  upload(@UploadedFile() file: unknown) {\n    return String(file);\n  }\n",
        "NU0010",
        "7:66",
        "`limits.fileSize` must be a number the build can compute (a literal, or arithmetic on literals)",
    );
}

#[test]
fn register_async_with_a_class_is_refused() {
    assert_refused(
        "multer-use-class",
        "MulterModule.registerAsync({ useClass: AppController as never })",
        ONE,
        "NU0010",
        "13:50",
        "`useClass` is not supported yet: nest-ultrafast reads `useFactory` (with `inject`)",
    );
}

#[test]
fn a_file_type_regular_expression_with_flags_or_groups_is_refused() {
    assert_refused(
        "multer-file-type-regexp",
        "",
        "  @Post()\n  @UseInterceptors(FileInterceptor('file'))\n  upload(@UploadedFile(new ParseFilePipe({ validators: [new FileTypeValidator({ fileType: /png$/i, skipMagicNumbersValidation: true })] })) file: unknown) {\n    return String(file);\n  }\n",
        "NU0003",
        "8:91",
        "`fileType` must be a regular expression without flags here (`i`)",
    );
    assert_refused(
        "multer-file-type-regexp-group",
        "",
        "  @Post()\n  @UseInterceptors(FileInterceptor('file'))\n  upload(@UploadedFile(new ParseFilePipe({ validators: [new FileTypeValidator({ fileType: /image\\/(png|jpeg)/ })] })) file: unknown) {\n    return String(file);\n  }\n",
        "NU0003",
        "8:91",
        "`fileType` is a regular expression that nest-ultrafast reads only with letters, digits, `-`, `_`, ` `, `.`, `\\/`, `\\.` and `|` in it, and `^` or `$` at the ends of an alternative",
    );
    assert_refused(
        "multer-file-type-flag",
        "",
        "  @Post()\n  @UseInterceptors(FileInterceptor('file'))\n  upload(@UploadedFile(new ParseFilePipe({ validators: [new FileTypeValidator({ fileType: 'png', fallbackToMimetype: 1 as never })] })) file: unknown) {\n    return String(file);\n  }\n",
        "NU0003",
        "8:118",
        "`fallbackToMimetype` must be `true` or `false` here",
    );
}

#[test]
fn an_uploaded_file_under_another_key_is_refused() {
    assert_refused(
        "multer-file-key",
        "",
        "  @Post()\n  @UseInterceptors(FileInterceptor('avatar'))\n  upload(@UploadedFile('avatar') file: unknown) {\n    return String(file);\n  }\n",
        "NU0003",
        "8:24",
        "`@UploadedFile('avatar')` reads `req.avatar`, which multer does not set: nest-ultrafast reads `@UploadedFile()` (`req.file`)",
    );
}
