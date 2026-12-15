import { Body, Controller, Post } from '@nestjs/common';

interface Input {
  s: string;
  x?: any;
  y?: any;
}

@Controller('strings')
export class StringsController {
  @Post('trim')
  trim(@Body() body: Input) {
    const s = body.s;
    return { trim: s.trim(), start: s.trimStart(), end: s.trimEnd(), chained: s.trim().toLowerCase().trim() };
  }

  @Post('case')
  changeCase(@Body() body: Input) {
    const s = body.s;
    return { upper: s.toUpperCase(), lower: s.toLowerCase(), lengths: [s.toUpperCase().length, s.toLowerCase().length] };
  }

  @Post('slices')
  slices(@Body() body: Input) {
    const { s, x, y } = body;
    return {
      slice: s.slice(x, y),
      sliceFrom: s.slice(x),
      substring: s.substring(x, y),
      substringFrom: s.substring(x),
      substr: s.substr(x, y),
      substrFrom: s.substr(x),
    };
  }

  @Post('units')
  units(@Body() body: Input) {
    const { s, x } = body;
    return {
      at: s.at(x) ?? 'none',
      charAt: s.charAt(x),
      charCodeAt: String(s.charCodeAt(x)),
      codePointAt: s.codePointAt(x) ?? 'none',
    };
  }

  @Post('search')
  search(@Body() body: Input) {
    const { s, x, y } = body;
    return {
      includes: s.includes(x, y),
      startsWith: s.startsWith(x, y),
      endsWith: s.endsWith(x, y),
      indexOf: s.indexOf(x, y),
      lastIndexOf: s.lastIndexOf(x, y),
      plain: [s.includes(x), s.startsWith(x), s.endsWith(x), s.indexOf(x), s.lastIndexOf(x)],
    };
  }

  @Post('pad')
  pad(@Body() body: Input) {
    const { s, x, y } = body;
    return { start: s.padStart(x, y), end: s.padEnd(x, y), spaces: `[${s.padStart(x)}|${s.padEnd(x)}]` };
  }

  @Post('repeat')
  repeat(@Body() body: Input) {
    return { repeated: body.s.repeat(body.x), concat: body.s.concat(body.x, '-', body.y) };
  }

  @Post('repeat-caught')
  repeatCaught(@Body() body: Input) {
    try {
      return { repeated: body.s.repeat(body.x) };
    } catch (e) {
      return { caught: e instanceof RangeError, message: e instanceof Error ? e.message : 'none' };
    }
  }

  @Post('split')
  split(@Body() body: Input) {
    const { s, x, y } = body;
    return { split: s.split(x, y), noLimit: s.split(x), parts: s.split(x).length, none: s.split(undefined as any) };
  }

  @Post('replace')
  replace(@Body() body: Input) {
    const { s, x, y } = body;
    return { one: s.replace(x, y), all: s.replaceAll(x, y), literal: s.replace(x, '[$&|$`|$\'|$$|$1|$<n>]') };
  }

  @Post('convert')
  convert(@Body() body: Input) {
    const s = body.s;
    return { toString: s.toString(), valueOf: s.valueOf(), template: `${s.toUpperCase()}:${s.length}` };
  }

  @Post('uri')
  uri(@Body() body: Input) {
    return { encoded: encodeURIComponent(body.x), decoded: decodeURIComponent(body.s) };
  }

  @Post('encode')
  encode(@Body() body: Input) {
    return { encoded: encodeURIComponent(body.s) };
  }

  @Post('real-forms')
  realForms(@Body() body: { email: string; name: string; date: string; pin: number; csv: string }) {
    // Forms of the real-app corpus (canvhq, openclockwork, scrape-dojo).
    const email = body.email.trim().toLowerCase();
    const [year, month] = body.date.split('-');
    return {
      email,
      domain: email.slice(email.indexOf('@') + 1),
      initials: body.name.split(' ').map((part) => part.charAt(0).toUpperCase()),
      year,
      month,
      pin: String(body.pin).padStart(6, '0'),
      fields: body.csv.split(',').map((field) => field.trim()).filter((field) => field.length > 0),
      day: body.date.slice(0, 10),
      id: Math.random().toString(36).substr(2, 9).length > 0,
    };
  }
}
