---
title: Modules
description: Which NestJS module features nest-ultrafast translates, and which ones fail the build.
---

# Modules

Every module is a `@Module()` class with one object literal of `imports`, `providers`, `controllers` and `exports`. The container scans them as Nest does: depth first from the root module, imports in array order, every module once. That order is observable (it decides route registration order and the order of lifecycle hooks), so it is reproduced, not approximated.

## Imports, exports and visibility

- Several modules with `imports` and `exports`, and re-exported modules.
- Nest's visibility rules: a module's own providers first, then its imports in order, looking below the first level only through modules that the importing module re-exports; the first module that both exports and provides the token wins.
- `exports` entries are classes (providers or modules) and string or symbol tokens.
- `@Global()` and `global: true` make a module visible everywhere without an import, after the module's own imports, and its lifecycle hooks run first.

## Dynamic modules of the application

A static method of a `@Module()` class whose body is a single `return { module, imports, providers, controllers, exports, global }`:

```ts [difftest/apps/providers/src/counter/counter.module.ts]
@Module({})
export class CounterModule {
  static register(options: CounterOptions): DynamicModule {
    return {
      module: CounterModule,
      providers: [
        { provide: COUNTER_OPTIONS, useValue: options },
        CounterService,
        {
          provide: 'COUNTER_LABEL',
          useFactory: (counter: CounterOptions) => `${counter.name} from ${counter.start}`,
          inject: [COUNTER_OPTIONS],
        },
      ],
      exports: [CounterService, 'COUNTER_LABEL'],
    };
  }
}
```

Every call is a module of its own, with its own arguments, as in Nest (`X.register(a)` and `X.register(b)` are two modules; the same `const m = X.register()` used twice is one). The arguments are constant expressions: literals, objects, arrays and module-level `const`s of literals.

Dynamic modules of the **supported packages** (`ServeStaticModule.forRoot()`, `CacheModule.register()`, `EventEmitterModule.forRoot()`) are read by that package's support. See [Packages](../packages).

## Wiring errors are build errors

Nest only finds bad wiring when the application starts. nest-ultrafast finds it at build time and reports Nest's exception message word for word, at the import, export or constructor parameter it is about:

```txt
error[NU0009]: Nest can't resolve dependencies of the CatsController (LoggerService, ?). Please make sure that the argument CatsService at index [1] is available in the AppModule module.
  --> src/cats.controller.ts:9:5
   = help: Potential solutions:
           - Is AppModule a valid NestJS module?
           - If CatsService is a provider, is it part of the current AppModule?
           - If CatsService is exported from a separate @Module, is that module imported within AppModule?
```

`node difftest/wiring.mjs` starts real Nest on each wiring fixture and checks that the build reports the same text: 16/16 match. See [Verification](../verification).

## What fails the build

| Construct | Code |
| --- | --- |
| Dynamic modules of packages without support (`ScheduleModule.forRoot()`, `ThrottlerModule.forRootAsync()`, ...) | [NU0005](../diagnostics#nu0005) |
| Async dynamic modules of the application, `ConfigurableModuleBuilder` | [NU0005](../diagnostics#nu0005) |
| `forRootAsync()` / `registerAsync()` of a supported package | [NU0010](../diagnostics#nu0010) |
| Spread elements in `imports` | [NU0005](../diagnostics#nu0005) |
| Module classes with members other than static methods, module inheritance | [NU0007](../diagnostics#nu0007) |

::: info
A module class may only have static methods (its dynamic modules), so the application's own middleware, set up in `NestModule.configure()`, does not translate yet. Express middleware is a runtime extension point since M5, used by `@nestjs/serve-static`; see [How it works](../how-it-works#packages). Since 0.9.0 (M15), middleware mounted in `main.ts` with `app.use()` translates: [the bootstrap](../compatibility#bootstrap).
:::
