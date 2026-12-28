import { Body, Controller, createParamDecorator, ExecutionContext, Get, Param, Post, Query, ValidationPipe } from '@nestjs/common';
import type { TypeOnlyDto } from './dto';
import { CreateDto, ExtendedDto } from './dto';
import { GuardedPipe, InheritedPipe, NamePipe, PrintPipe, ToValidatePipe } from './pipes';

const Url = createParamDecorator((_data: string, context: ExecutionContext) => context.switchToHttp().getRequest().url);

@Controller()
export class PipesController {
  @Post('guarded')
  guarded(@Body(GuardedPipe) dto: CreateDto) {
    return dto;
  }

  @Post('to-validate')
  toValidate(@Body(ToValidatePipe) dto: CreateDto) {
    return dto;
  }

  @Get('to-validate/:id')
  toValidateParam(@Param('id', ToValidatePipe) id: number, @Query(ToValidatePipe) query: Record<string, string>) {
    return { id, query };
  }

  @Post('inherited')
  inherited(@Body(InheritedPipe) dto: CreateDto) {
    return dto;
  }

  @Post('inherited/extended')
  inheritedExtended(@Body('x', InheritedPipe) dto: ExtendedDto) {
    return dto;
  }

  @Get('inherited/:id')
  inheritedParam(@Param('id', InheritedPipe) id: number, @Query('q', InheritedPipe) q: string) {
    return { id, q };
  }

  @Get('custom')
  custom(@Url('k', NamePipe) url: string) {
    return { url };
  }

  @Post('print')
  print(@Body(PrintPipe) dto: ExtendedDto) {
    return dto;
  }

  @Get('print')
  printQuery(@Query('q', PrintPipe) q: string) {
    return { q };
  }

  // `null` makes the type `Object` under `strictNullChecks`: nothing is converted.
  @Get('transform')
  transform(@Query('a', new ValidationPipe({ transform: true })) a: number, @Query('b', new ValidationPipe({ transform: true })) b: number | null) {
    return { a: typeof a, b: typeof b };
  }

  // The class is not there when the program runs: nothing is validated.
  @Post('type-only')
  typeOnly(@Body(new ValidationPipe()) dto: TypeOnlyDto) {
    return dto;
  }
}
