import { Body, Controller, Post } from '@nestjs/common';
import type { Shape, TypeOnlyDto } from './dto';
import { Color, CreateDto, ExtendedDto, Level } from './dto';
import { NamePipe } from './pipes';

/** What TypeScript writes for each kind of type. */
@Controller('types')
export class TypesController {
  @Post('dto')
  ofDto(@Body(NamePipe) value: CreateDto) {
    return { value };
  }

  @Post('extended')
  ofExtended(@Body(NamePipe) value: ExtendedDto) {
    return { value };
  }

  @Post('type-only')
  ofTypeOnly(@Body(NamePipe) value: TypeOnlyDto) {
    return { value };
  }

  @Post('string')
  ofString(@Body(NamePipe) value: string) {
    return { value };
  }

  @Post('number')
  ofNumber(@Body(NamePipe) value: number) {
    return { value };
  }

  @Post('boolean')
  ofBoolean(@Body(NamePipe) value: boolean) {
    return { value };
  }

  @Post('any')
  ofAny(@Body(NamePipe) value: any) {
    return { value };
  }

  @Post('unknown')
  ofUnknown(@Body(NamePipe) value: unknown) {
    return { value };
  }

  @Post('shape')
  ofShape(@Body(NamePipe) value: Shape) {
    return { value };
  }

  @Post('list')
  ofList(@Body(NamePipe) value: CreateDto[]) {
    return { value };
  }

  @Post('tuple')
  ofTuple(@Body(NamePipe) value: [number, string]) {
    return { value };
  }

  @Post('readonly')
  ofReadonly(@Body(NamePipe) value: readonly string[]) {
    return { value };
  }

  @Post('literals')
  ofLiterals(@Body(NamePipe) value: 'a' | 'b') {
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

  @Post('date')
  ofDate(@Body(NamePipe) value: Date) {
    return { value };
  }

  @Post('map')
  ofMap(@Body(NamePipe) value: Map<string, number>) {
    return { value };
  }

  @Post('buffer')
  ofBuffer(@Body(NamePipe) value: Buffer) {
    return { value };
  }

  @Post('function')
  ofFunction(@Body(NamePipe) value: () => void) {
    return { value };
  }

  @Post('nullable')
  ofNullable(@Body(NamePipe) value: string | null) {
    return { value };
  }

  @Post('dto-nullable')
  ofDtoNullable(@Body(NamePipe) value: CreateDto | null) {
    return { value };
  }

  @Post('partial')
  ofPartial(@Body(NamePipe) value: Partial<CreateDto>) {
    return { value };
  }

  @Post('both')
  ofBoth(@Body(NamePipe) value: CreateDto & Shape) {
    return { value };
  }

  @Post('indexed')
  ofIndexed(@Body(NamePipe) value: CreateDto['age']) {
    return { value };
  }

  @Post('keyof')
  ofKeyof(@Body(NamePipe) value: keyof CreateDto) {
    return { value };
  }

  @Post('null')
  ofNull(@Body(NamePipe) value: null) {
    return { value };
  }

  @Post('undefined')
  ofUndefined(@Body(NamePipe) value: undefined) {
    return { value };
  }

  @Post('bigint')
  ofBigint(@Body(NamePipe) value: bigint) {
    return { value };
  }

  @Post('extracted')
  ofExtracted(@Body(NamePipe) value: Extract<'a' | 1, string>) {
    return { value };
  }
}
