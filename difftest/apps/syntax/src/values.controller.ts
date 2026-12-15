import { Body, Controller, NotFoundException, Post, ValidationPipe } from '@nestjs/common';
import { ItemDto } from './item.dto';
import { Point } from './point';

@Controller('values')
export class ValuesController {
  @Post('optional')
  optional(@Body() body: any) {
    const data = body.data;
    return {
      b: data?.a.b,
      length: data?.a.b.length,
      first: data?.list?.[0],
      mapped: data?.list?.map((x: number) => x * 2),
      deep: data?.a?.c?.d,
      key: data?.['a'],
      fallback: data?.missing ?? 'fallback',
      chain: body.other?.x,
    };
  }

  @Post('optional-breaks')
  optionalBreaks(@Body() body: any) {
    // `(a?.b).c` is not one chain: the parenthesized part can be `undefined`.
    return { value: (body.data?.a).c };
  }

  @Post('spread')
  spread(@Body() body: { a: number[]; b: number[] }) {
    const joined = [...body.a, 0, ...body.b];
    const copy = [...body.a];
    copy.push(99);
    const self = [...body.a, body.a.push(7), ...body.a];
    return { joined, copy, original: body.a, self, empty: [...[]] };
  }

  @Post('spread-nothing')
  spreadNothing(@Body() body: any) {
    return [...body.missing];
  }

  @Post('typeof')
  typeOf(@Body() body: any) {
    return {
      s: typeof body.s,
      n: typeof body.n,
      b: typeof body.b,
      nil: typeof body.nil,
      o: typeof body.o,
      arr: typeof body.arr,
      missing: typeof body.missing,
      point: typeof new Point(1, 2),
      undef: typeof undefined,
      template: typeof `${body.n}`,
      isString: typeof body.s === 'string',
    };
  }

  @Post('instanceof')
  instanceOf(@Body() body: any) {
    const point = new Point(body.x ?? 1, 2);
    return {
      point: point instanceof Point,
      plain: body instanceof Point,
      array: body.list instanceof Array,
      notArray: body instanceof Array,
      exception: body instanceof NotFoundException,
      sum: point.sum,
    };
  }

  @Post('dto')
  dto(@Body(new ValidationPipe({ transform: true })) dto: ItemDto) {
    return { dto: dto instanceof ItemDto, point: dto instanceof Point, name: dto.name };
  }

  @Post('nullish')
  nullish(@Body() body: any) {
    return {
      isNull: body.x == null,
      notNull: body.x != undefined,
      reversed: null == body.x,
      zero: body.zero == null,
      empty: body.empty != null,
    };
  }
}
