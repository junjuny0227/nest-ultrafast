import { Body, Controller, Get, Post, Query } from '@nestjs/common';
import { Options, SyntaxService } from './syntax.service';

interface CreateBody {
  title: string;
  tags?: string[];
  meta?: { author?: string | null };
}

@Controller('patterns')
export class PatternsController {
  constructor(private readonly syntax: SyntaxService) {}

  @Post('object')
  object(@Body() body: any) {
    const { a, b: { c } = { c: 'default c' }, d = 'default d', ...rest } = body;
    let { e: renamed = null, 'f-g': dashed, 0: zero } = body;
    renamed = renamed ?? 'was nullish';
    return { a, c, d, rest, renamed, dashed, zero };
  }

  @Post('array')
  array(@Body() body: any) {
    const [x, , y = 'default y', ...tail] = body.list;
    const [[inner] = ['default inner'], second] = body.nested ?? [];
    return { x, y, tail, inner, second };
  }

  // The value of the source is checked before the first property is read.
  @Post('nullish-source')
  nullishSource(@Body() body: any) {
    const { name } = body.user;
    return { name };
  }

  @Post('not-iterable')
  notIterable(@Body() body: any) {
    const [first] = body.value;
    return { first };
  }

  @Post('string')
  string(@Body() body: { text: string }) {
    const [first, ...rest] = body.text;
    return { first, rest, spread: [...body.text] };
  }

  // Route parameters with a default and a pattern.
  @Get('defaults')
  defaults(@Query('name') name = 'nobody', @Query('page') page = '1') {
    return { name, page };
  }

  @Post('param')
  param(@Body() { title, tags = [], meta: { author = 'anonymous' } = {} }: CreateBody) {
    return { title, tags, author };
  }

  @Post('greet')
  greet(@Body() body: { name?: string; options?: Options }) {
    return {
      plain: this.syntax.greet(),
      named: this.syntax.greet(body.name),
      options: this.syntax.greet(body.name, body.options),
      nulls: this.syntax.greet(undefined, { greeting: undefined, punct: null }),
    };
  }

  @Post('ends')
  ends(@Body() body: { list: string[] }) {
    return this.syntax.ends(body.list);
  }

  // Callback parameters with patterns and defaults.
  @Post('callbacks')
  callbacks(@Body() body: { items: { id: number; label?: string }[] }) {
    return body.items.map(({ id, label = `#${id}` }) => `${id}:${label}`);
  }
}
