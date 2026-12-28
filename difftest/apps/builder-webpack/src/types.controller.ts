import { ArgumentMetadata, Body, Controller, Injectable, PipeTransform, Post } from '@nestjs/common';
import type { CreateDto as TypeOnlyDto, Event, Id, Shape } from './dto';
import { CreateDto } from './dto';

enum Level {
  Low,
  High,
}

enum Color {
  Red = 'red',
}

type LocalId = number;

@Injectable()
export class NamePipe implements PipeTransform {
  transform(_value: unknown, { metatype }: ArgumentMetadata) {
    return [typeof metatype, metatype?.name, metatype === CreateDto];
  }
}

/** The type the builder writes, which knows one file at a time. */
@Controller('types')
export class TypesController {
  @Post('dto')
  ofDto(@Body(NamePipe) value: CreateDto) {
    return { value };
  }

  @Post('type-only')
  ofTypeOnly(@Body(NamePipe) value: TypeOnlyDto) {
    return { value };
  }

  @Post('alias')
  ofAlias(@Body(NamePipe) value: Id) {
    return { value };
  }

  @Post('local-alias')
  ofLocalAlias(@Body(NamePipe) value: LocalId) {
    return { value };
  }

  @Post('level')
  ofLevel(@Body(NamePipe) value: Level) {
    return { value };
  }

  @Post('color')
  ofColor(@Body(NamePipe) value: Color) {
    return { value };
  }

  @Post('shape')
  ofShape(@Body(NamePipe) value: Shape) {
    return { value };
  }

  @Post('event')
  ofEvent(@Body(NamePipe) value: Event) {
    return { value };
  }

  @Post('readonly')
  ofReadonly(@Body(NamePipe) value: readonly string[]) {
    return { value };
  }

  @Post('partial')
  ofPartial(@Body(NamePipe) value: Partial<CreateDto>) {
    return { value };
  }

  @Post('dto-twice')
  ofDtoTwice(@Body(NamePipe) value: CreateDto | CreateDto) {
    return { value };
  }

  @Post('unknown-and')
  ofUnknownAnd(@Body(NamePipe) value: CreateDto & unknown) {
    return { value };
  }

  @Post('extracted')
  ofExtracted(@Body(NamePipe) value: Extract<'a' | 1, string>) {
    return { value };
  }

  @Post('self')
  ofSelf(@Body(NamePipe) value: TypesController) {
    return { value };
  }

  @Post('nullable')
  ofNullable(@Body(NamePipe) value: string | null) {
    return { value };
  }

  @Post('literals')
  ofLiterals(@Body(NamePipe) value: 'a' | 'b') {
    return { value };
  }

  @Post('no-type')
  ofNothing(@Body(NamePipe) value = 5) {
    return { value };
  }
}
