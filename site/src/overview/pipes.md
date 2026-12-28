---
title: Pipes
description: Which NestJS pipes nest-ultrafast translates, and which ones fail the build.
---

# Pipes

Pipes run inside Nest's router execution context, in Nest's order: the global pipes, then the controller's `@UsePipes`, the method's, then the parameter's own, each awaited in turn. All parameters go through one `Promise.all`, so their pipes interleave at `await`s as in Node, and the first rejection wins.

## Built-in pipes

`ParseIntPipe`, `ParseFloatPipe` and `ParseBoolPipe`, as a class or as `new X()` without options, with Nest's 400 bodies:

```txt
{"message":"Validation failed (numeric string is expected)","error":"Bad Request","statusCode":400}
```

## ValidationPipe

`ValidationPipe` with **class-validator** DTOs. The runtime reproduces `ValidationPipe.transform` of `@nestjs/common` 12 with class-transformer 0.5 and class-validator 0.15, and the 400 bodies match Nest's, message order included (properties in declaration order, each property's decorators bottom up).

```ts [difftest/apps/pipeline/src/items/item.dto.ts]
import { IsBoolean, IsInt, IsNotEmpty, IsOptional, IsString, Length, Max, Min } from 'class-validator';

export class CreateItemDto {
  @IsString()
  @IsNotEmpty()
  readonly name: string;

  @IsInt()
  @Min(1)
  @Max(99)
  readonly qty: number;

  @IsOptional()
  @IsString()
  @Length(2, 5)
  readonly code?: string;

  @IsBoolean()
  @IsOptional()
  readonly gift?: boolean;
}
```

| Supported | |
| --- | --- |
| Validators | `IsString`, `IsInt`, `IsNumber` (without options), `IsBoolean`, `IsNotEmpty`, `IsOptional`, `Min(n)`, `Max(n)`, `Length(min, max?)` |
| Options | `whitelist`, `forbidNonWhitelisted`, `transform`, `disableErrorMessages`, `forbidUnknownValues`, `skipMissingProperties`, `stopAtFirstError` (boolean literals) |
| Where | `app.useGlobalPipes(new ValidationPipe({ ... }))`, `APP_PIPE`, `@UsePipes(...)`, a parameter pipe |

A DTO has only fields without initializers, each with the decorators above and no validation options (`{ each, groups, message }`), no inheritance and no class decorators.

## Pipes of the application

Classes implementing `PipeTransform`, sync or `async`, with dependencies, in `@UsePipes` on controllers and handlers, on parameters, in `app.useGlobalPipes()` and as `APP_PIPE`. `transform(value, metadata)` gets Nest's `ArgumentMetadata` (`type`, `data`, `metatype`). Releases to 0.18.0 give some pipes a wrong `metatype`: [which, and what to do](../compatibility#pipe-metatype).

```ts [difftest/apps/pipeline/src/common/parse-id.pipe.ts]
@Injectable()
export class ParseIdPipe implements PipeTransform<string> {
  async transform(value: string, metadata: ArgumentMetadata) {
    const val = parseInt(value, 10);
    if (isNaN(val)) {
      throw new BadRequestException('Validation failed');
    }
    return val;
  }
}
```

## What fails the build

| Construct | Code |
| --- | --- |
| Other built-in pipes (`ParseArrayPipe`, ...); parse-pipe options other than `errorHttpStatusCode`, `optional` and `ParseUUIDPipe`'s `version` (since 0.4.0), such as `exceptionFactory` | [NU0003](../diagnostics#nu0003) |
| Other class-validator decorators (`@IsEmail`, ...), validation options, DTO inheritance, field initializers | [NU0003](../diagnostics#nu0003) |
| `ValidationPipe` options other than the ones above, or not one object literal of booleans | [NU0001](../diagnostics#nu0001) |
| A pipe class with constructor arguments created with `new` | [NU0001](../diagnostics#nu0001) |

::: warning
`ValidationPipe` is reproduced, not run. `difftest/apps/pipeline` compares it with the real packages; other versions of class-validator may word messages differently. See [Known differences](../compatibility).
:::
