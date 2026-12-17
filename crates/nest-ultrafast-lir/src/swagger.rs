//! `SwaggerModule.setup()` of @nestjs/swagger, as the build computed it (M16).
//!
//! The frontend runs the application's JavaScript in Node when the application is built
//! (`NestFactory.create(AppModule, { preview: true })`, its own `DocumentBuilder` chain,
//! `SwaggerModule.createDocument()` and `setup()`), and records what `setup()` registered
//! on Express, in order, with what each route answers: [`SwaggerSetup::layers`]. The
//! files of swagger-ui-dist travel once per program, as one zstd frame after the program's
//! JSON ([`crate::Program::blob`]), described by [`Swagger::assets`].

use serde::{Deserialize, Serialize};

/// The `SwaggerModule` calls of the bootstrap's code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Swagger {
    /// `SwaggerModule.createDocument()` calls ([`crate::BootCall::SwaggerDocument`]).
    pub documents: Vec<SwaggerDocument>,
    /// `SwaggerModule.setup()` calls ([`crate::BootCall::Swagger`]).
    pub setups: Vec<SwaggerSetup>,
    /// The static directories the setups serve; their files are in the program's blob.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assets: Vec<AssetRoot>,
    /// The length of the blob's files once decompressed.
    #[serde(default)]
    pub assets_size: u64,
}

/// A `SwaggerModule.createDocument()` call: the build computed the document with the
/// global prefix of the `app.setGlobalPrefix()` sites in `prefix_sites`
/// ([`crate::Bootstrap::sites`]), so they must have run before it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SwaggerDocument {
    pub prefix_sites: Vec<u32>,
    /// `file:line:column` of the call.
    pub at: String,
}

/// A `SwaggerModule.setup()` call and what it registers on Express, in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SwaggerSetup {
    pub prefix_sites: Vec<u32>,
    /// `file:line:column` of the call.
    pub at: String,
    pub layers: Vec<SwaggerLayer>,
}

/// One registration of `setup()` on Express.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SwaggerLayer {
    /// `httpAdapter.get(path, handler)`: a route (plain path) and what its handler does.
    Route { path: String, answer: SwaggerAnswer },
    /// `app.use(mount, guard)`: `next(new NotFoundException())` for `/index.html` and
    /// `/LICENSE` of swagger-ui-dist under `mount`; for every method (`every_method`,
    /// @nestjs/swagger 12.1.2) or for `GET` and `HEAD` only (12.1.3).
    Guard { mount: String, every_method: bool },
    /// `app.useStaticAssets(dir, { prefix: mount, index: false })`, `dir` being
    /// [`Swagger::assets`]`[root]`.
    Static { mount: String, root: u32 },
}

/// What a route's handler does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SwaggerAnswer {
    /// `res.type(...)` then `res.send(text)`: `folder` when the request's pathname ends
    /// with `/` or `/index.html` (the HTML page's base URL is then `./`), else `plain`.
    Send {
        content_type: String,
        plain: String,
        folder: String,
    },
    /// `throw new NotFoundException()` (`{path}/LICENSE`).
    NotFound,
}

/// A static directory of the build machine and its files, in the blob.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssetRoot {
    /// The directory's absolute path on the build machine (`send`'s `root`).
    pub root: String,
    pub files: Vec<AssetFile>,
}

/// A file of an [`AssetRoot`]: its path under the root (`/`-separated), where its bytes
/// are in the decompressed blob, and its modification time in milliseconds, which
/// `send`'s `ETag` and `Last-Modified` show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssetFile {
    pub name: String,
    pub offset: u64,
    pub size: u64,
    pub mtime: f64,
}
