//! File uploads (frontend/lib/packages/multer.mjs, frontend/lib/parse-file-pipe.mjs): the
//! forms nest-ultrafast does not reproduce are located diagnostics (the negative controls
//! of difftest/apps/multer and difftest/apps/sample-29-file-upload).
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript and the
//! `@nestjs/*` type declarations).

use std::{path::PathBuf, process::Command};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";

/// `nest-ultrafast check` of an app whose `app.module.ts` imports `imports` and whose
/// controller is `controller` (a class body after `@Controller()`): success and stderr.
fn check(name: &str, imports: &str, controller: &str) -> (bool, String) {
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
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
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
        "  @Post()\n  @UseInterceptors(FileFieldsInterceptor([{ name: 'a', maxCount: 1 }, { name: 'b' }], { limits: { files: 2 * 2 } }))\n  upload(@UploadedFiles(new ParseFilePipe({ validators: [new MaxFileSizeValidator({ maxSize: 10 })] })) files: unknown, @Body() body: unknown) {\n    return [files, body];\n  }\n\n  @Post('one')\n  @UseInterceptors(FileInterceptor('file'))\n  one(@UploadedFile(new ParseFilePipeBuilder().addFileTypeValidator({ fileType: 'png', skipMagicNumbersValidation: true }).build()) file: unknown) {\n    return String(file);\n  }\n",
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
fn file_type_detection_from_the_content_is_refused() {
    assert_refused(
        "multer-file-type-magic",
        "",
        "  @Post()\n  @UseInterceptors(FileInterceptor('file'))\n  upload(@UploadedFile(new ParseFilePipeBuilder().addFileTypeValidator({ fileType: 'jpeg' }).build()) file: unknown) {\n    return String(file);\n  }\n",
        "NU0003",
        "8:72",
        "`FileTypeValidator` detects the type from the file's content with the file-type package (magic numbers), which nest-ultrafast does not reproduce yet: with `skipMagicNumbersValidation: true` it matches the type the client sent, which is supported",
    );
}

#[test]
fn a_file_type_regular_expression_is_refused() {
    assert_refused(
        "multer-file-type-regexp",
        "",
        "  @Post()\n  @UseInterceptors(FileInterceptor('file'))\n  upload(@UploadedFile(new ParseFilePipe({ validators: [new FileTypeValidator({ fileType: /png$/, skipMagicNumbersValidation: true })] })) file: unknown) {\n    return String(file);\n  }\n",
        "NU0003",
        "8:91",
        "`fileType` must be a string literal here (a regular expression is not supported yet)",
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
