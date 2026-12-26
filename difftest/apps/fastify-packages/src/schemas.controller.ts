import { Body, Controller, Get, Param, Post, Query, StandardSchemaValidationPipe, UsePipes } from '@nestjs/common';
import * as v from 'valibot';
import { z } from 'zod';

const Item = z.object({ name: z.string().min(2).max(5), kind: z.enum(['a', 'b']).optional(), price: z.number().optional() });
const Search = z.object({ q: z.string().min(1), page: z.string().max(2).optional() });
const Id = z.string().min(3);
const Upper = v.pipe(
  v.object({ name: v.string() }),
  v.transform((input) => ({ name: input.name.toUpperCase(), length: input.name.length })),
);

@UsePipes(new StandardSchemaValidationPipe())
@Controller('schemas')
export class SchemasController {
  @Post('item')
  item(@Body({ schema: Item }) item: z.infer<typeof Item>) {
    return item;
  }

  @Get('search')
  search(@Query({ schema: Search }) query: z.infer<typeof Search>) {
    return query;
  }

  @Get('id/:id')
  id(@Param('id', { schema: Id }) id: string) {
    return { id };
  }

  @Post('upper')
  upper(@Body({ schema: Upper }) body: unknown) {
    return body;
  }
}
