---
title: Providers
description: Which NestJS provider and dependency injection features nest-ultrafast translates, and which ones fail the build.
---

# Providers

Providers and their wiring are resolved by a **runtime container** (`crates/nest-ultrafast-runtime/src/di.rs`) that follows `NestFactory.create()`: the same scan order, the same lookup rules, the same instances, the same lifecycle order. The build runs the same container on the application's graph, so wiring that Nest would reject at startup fails the build instead.

## Class providers

`@Injectable()` classes (without options) with constructor injection **by type**: the token is the value TypeScript writes into `design:paramtypes`, the class for a class type, `Object` for an interface or an `import type`. Nest resolves by exactly this value, so the build records it as a fact of the program rather than guessing.

```ts [difftest/apps/pipeline/src/common/roles.guard.ts]
@Injectable()
export class RolesGuard implements CanActivate {
  constructor(
    private readonly reflector: Reflector,
    private readonly trace: TraceService,
  ) {}
  // ...
}
```

Providers are **singletons per declaring module**: a class listed in two modules' `providers` has two instances, as in Nest.

## Custom providers

| Form | What the container does |
| --- | --- |
| `{ provide, useValue }` | evaluates the value once at startup; every injection gets the same object, shared by reference |
| `{ provide, useFactory, inject }` | calls the function with its `inject` tokens resolved; sync and `async` factories; `{ token, optional: true }` gives `undefined` when nothing provides it |
| `{ provide, useClass }` | an instance of the class, with the class's dependencies, under the provider's token |
| `{ provide, useExisting }` | an alias: injecting the alias or the original gives the same instance |

A token is a class, a string, or a `const` holding a string or a `Symbol()`. `@Inject(token)` works on constructor parameters and on properties, and `@Optional()` turns a missing dependency into `undefined`.

```ts [difftest/apps/providers/src/app.module.ts]
@Module({
  imports: [CoreModule, FlagsModule.forRoot({ beta: false, limit: 2 }), UsersModule, OrdersModule],
  controllers: [AppController],
  providers: [
    { provide: CONFIG, useValue: { env: 'test', retries: 3, tags: ['a', 'b'] } },
    { provide: PREFIX, useFactory: (config: AppConfig) => `${config.env}:`, inject: [CONFIG] },
    { provide: LoggerService, useClass: LoudLogger },
    { provide: 'LOGGER_ALIAS', useExisting: LoggerService },
    GreetingService,
  ],
})
export class AppModule {}
```

When the token says another class than the parameter's type (`{ provide: LoggerService, useClass: LoudLogger }`), the build sees it from the resolved graph and calls that dependency's methods by name on whatever instance the container made. A method the class lacks is V8's `TypeError: this.logger.log is not a function`, which Nest answers with a 500, as on Node.

## Lifecycle hooks

`onModuleInit` and `onApplicationBootstrap` run in Nest's order: global modules first, then modules by distance from the root (deepest first), and within a module by hierarchy level, controllers before providers. Hooks may be `async`; the hooks of one level interleave as they do in Nest's `Promise.all`.

With `app.enableShutdownHooks()`, a signal runs `onModuleDestroy`, `beforeApplicationShutdown(signal)`, closes the server, runs `onApplicationShutdown(signal)`, and ends the process killed by the signal (Unix).

## State

Services keep state in their fields. Arrays and objects are shared by reference as in JavaScript, so `this.cats.push(...)` and `this.nextId++` behave as on Node. A lock (the *realm lock*) keeps Node's guarantee that two requests' code never interleaves, across `await`s included. See [How it works](../how-it-works#concurrency-promises-and-the-realm-lock).

## What fails the build

| Construct | Code |
| --- | --- |
| Wiring Nest rejects at startup: a missing provider, a provider not exported, an interface-typed dependency, provider or module cycles, an unknown export, a provider in `imports` | [NU0009](../diagnostics#nu0009), with Nest's own message |
| `@Injectable()` options (scopes) | [NU0001](../diagnostics#nu0001) |
| `forwardRef()` | [NU0005](../diagnostics#nu0005) |
| A value injected where the code calls methods (`useValue: mockService` for a class type), a class instance a factory reads as a value (since M11, on `main`, a factory parameter typed with a class may call the instance's methods: `(config: ConfigService) => config.get('X')`) | [NU0005](../diagnostics#nu0005) |
| Setters, extending a class of a package or a mixin (other than `PassportStrategy()` and `AuthGuard()` of [`@nestjs/passport`](../packages#nestjs-passport), since M11), decorated methods of a base class, default values of constructor parameters (constructor bodies, getters, statics and inheritance between the application's classes translate since 0.4.0) | [NU0007](../diagnostics#nu0007) |
| Injecting a service of a package that is not supported (`@InjectRepository`, ...; `JwtService` of [`@nestjs/jwt`](../packages#nestjs-jwt) since M11) | [NU0007](../diagnostics#nu0007) |

::: tip
`Reflector` from `@nestjs/core` is injected like any provider, for guards and interceptors that read metadata. Services of the supported packages (`CACHE_MANAGER`, `EventEmitter2`) are injectable too: see [Packages](../packages).
:::
