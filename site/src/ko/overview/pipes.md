---
title: 파이프
description: nest-ultrafast가 번역하는 NestJS 파이프와 빌드를 실패시키는 파이프.
---

# 파이프

파이프는 Nest의 router execution context 안에서 Nest의 순서로 실행됩니다. 전역 파이프, 컨트롤러의 `@UsePipes`, 메서드의 것, 마지막으로 파라미터 자신의 파이프 순서이며, 하나씩 차례로 await합니다. 모든 파라미터는 하나의 `Promise.all`을 거치므로, Node에서처럼 각 파라미터의 파이프는 `await` 지점에서 서로 교차하고 가장 먼저 reject된 것이 이깁니다.

## 내장 파이프 {#built-in-pipes}

`ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe`를 클래스로 또는 옵션 없는 `new X()`로 쓸 수 있으며, 400 본문은 Nest와 같습니다.

```txt
{"message":"Validation failed (numeric string is expected)","error":"Bad Request","statusCode":400}
```

## ValidationPipe {#validationpipe}

**class-validator** DTO와 함께 쓰는 `ValidationPipe`입니다. 런타임은 class-transformer 0.5와 class-validator 0.15 기준으로 `@nestjs/common` 12의 `ValidationPipe.transform`을 재현하며, 400 본문은 메시지 순서까지 Nest와 같습니다(프로퍼티는 선언 순서, 각 프로퍼티의 데코레이터는 아래에서 위로).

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

| 지원 범위 | |
| --- | --- |
| 검증기 | `IsString`, `IsInt`, `IsNumber`(옵션 없이), `IsBoolean`, `IsNotEmpty`, `IsOptional`, `Min(n)`, `Max(n)`, `Length(min, max?)` |
| 옵션 | `whitelist`, `forbidNonWhitelisted`, `transform`, `disableErrorMessages`, `forbidUnknownValues`, `skipMissingProperties`, `stopAtFirstError`(불리언 리터럴) |
| 위치 | `app.useGlobalPipes(new ValidationPipe({ ... }))`, `APP_PIPE`, `@UsePipes(...)`, 파라미터 파이프 |

DTO에는 초기화식 없는 필드만 있어야 하고, 각 필드는 위의 데코레이터를 검증 옵션(`{ each, groups, message }`) 없이 사용해야 하며, 상속과 클래스 데코레이터도 없어야 합니다.

## 애플리케이션의 파이프 {#pipes-of-the-application}

`PipeTransform`을 구현한 클래스는 동기든 `async`든, 의존성이 있든 없든 쓸 수 있습니다. 컨트롤러와 핸들러의 `@UsePipes`, 파라미터, `app.useGlobalPipes()`, `APP_PIPE`에서 동작합니다. `transform(value, metadata)`는 Nest의 `ArgumentMetadata`(`type`, `data`, `metatype`)를 받습니다. 0.18.0까지의 릴리스는 일부 파이프에 잘못된 `metatype`을 줍니다([대상과 할 일](../compatibility#pipe-metatype)).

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

## 빌드를 실패시키는 것 {#what-fails-the-build}

| 구문 | 코드 |
| --- | --- |
| 다른 내장 파이프(`ParseArrayPipe` 등), `errorHttpStatusCode`, `optional`, `ParseUUIDPipe`의 `version`(0.4.0부터) 외의 파싱 파이프 옵션(`exceptionFactory` 등) | [NU0003](../diagnostics#nu0003) |
| 다른 class-validator 데코레이터(`@IsEmail` 등), 검증 옵션, DTO 상속, 필드 초기화식 | [NU0003](../diagnostics#nu0003) |
| 위에 없는 `ValidationPipe` 옵션, 또는 불리언으로 된 객체 리터럴 하나가 아닌 옵션 | [NU0001](../diagnostics#nu0001) |
| 생성자 인자가 있는 파이프 클래스를 `new`로 만든 경우 | [NU0001](../diagnostics#nu0001) |

::: warning 주의
`ValidationPipe`는 실행하는 것이 아니라 재현한 것입니다. `difftest/apps/pipeline`이 실제 패키지와 비교하지만, 다른 버전의 class-validator는 메시지 표현이 다를 수 있습니다. [알려진 차이](../compatibility)를 참고하세요.
:::
