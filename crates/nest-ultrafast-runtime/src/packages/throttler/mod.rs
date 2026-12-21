//! `@nestjs/throttler` 6.6 to 6.8 (M17): not supported yet.
//!
//! What lands here (M17 scope, sections 3 and 6.7): `ThrottlerGuard`'s `canActivate` and
//! `handleRequest` (calling the application's overrides on `this` by name), the in-memory
//! `ThrottlerStorageService`, and `normalizeIp` (ip.js). Until then nothing calls into
//! this module: the build refuses every form of the package.
