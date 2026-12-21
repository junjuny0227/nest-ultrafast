// @nestjs/throttler (M17): `ThrottlerModule.forRoot()`/`forRootAsync()`, `ThrottlerGuard`
// (as `APP_GUARD`, in `@UseGuards()`, and as the base of an application class),
// `@Throttle()` and `@SkipThrottle()`, with the in-memory `ThrottlerStorageService`.
//
// Not supported yet: this module is in `PENDING_PACKAGES` (./index.mjs), not in
// `PACKAGES`, so the build still refuses every form of the package with the core's
// diagnostics. The readers land with the throttler node (M17 b2), which moves the package
// into `PACKAGES`. The runtime half is crates/nest-ultrafast-runtime/src/packages/throttler.
//
// Versions (M17 scope 1.3): 6.6.0 is the first release whose peers accept Nest 12. The
// package has no runtime dependencies (node:crypto's sha256 and `net.isIP` only). The
// runtime reproduces the installed release where 6.7.0 and 6.8.0 changed the tracker and
// the block order (../versions.mjs `MODELLED_IN.throttlerTracker`,
// `throttlerBlockOrder`), and the forms that answer differently below 6.7.1 or 6.8.0 are
// refused there (`FIXED_IN.throttlerNumbers`, `throttlerEmptyList`,
// `throttlerAsyncSkipIf`, `throttlerUserAgentLastIndex`). Storages other than the
// in-memory one (Redis, application classes) stay refused.

export default {
  specifier: '@nestjs/throttler',
  versions: ['>=6.6.0 <7.0.0'],
  help: 'nest-ultrafast does not support @nestjs/throttler yet',
  modules: {},
};
