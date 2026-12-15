import { Body, Controller, Post } from '@nestjs/common';

/**
 * `Buffer.from(string, encoding)` and `buf.toString(encoding, start, end)` for every
 * encoding (malformed base64 and hex decode as Node's lenient decoders do; lone
 * surrogates become EF BF BD), `Buffer.from(array | buffer | { type, data })`,
 * `alloc`, `concat`, `byteLength`, `isBuffer`, `equals`, `subarray`/`slice`, the
 * integer readers, indices, `String(buf)`, JSON and `console.log`.
 */
@Controller('buffers')
export class BuffersController {
  @Post('from')
  from(@Body() body: any) {
    try {
      const buf = Buffer.from(body.text, body.enc);
      return {
        length: buf.length,
        json: buf.toJSON(),
        text: buf.toString(body.out, body.start, body.end),
        hex: buf.toString('hex'),
      };
    } catch (e) {
      return { threw: e instanceof TypeError ? 'TypeError' : 'other' };
    }
  }

  @Post('to')
  to(@Body() body: { bytes: number[]; out?: string }) {
    const buf = Buffer.from(body.bytes);
    try {
      return {
        text: body.out === undefined ? buf.toString() : buf.toString(body.out as any),
        string: String(buf),
        template: `${buf}`,
        first: buf[0],
        second: buf[1],
        size: buf.byteLength,
      };
    } catch (e) {
      return { threw: e instanceof TypeError ? 'TypeError' : 'other' };
    }
  }

  @Post('raw')
  raw(@Body() body: { text: string; enc?: string }) {
    return Buffer.from(body.text, body.enc as any);
  }

  @Post('nested')
  nested(@Body() body: { text: string }) {
    const buf = Buffer.from(body.text);
    return { buf, list: [buf, Buffer.from(buf), Buffer.from(buf.toJSON() as any)], json: JSON.stringify({ buf }), spread: { ...buf } };
  }

  @Post('alloc')
  alloc(@Body() body: { size: any; fill?: any; enc?: string }) {
    try {
      const buf = body.fill === undefined ? Buffer.alloc(body.size) : Buffer.alloc(body.size, body.fill, body.enc as any);
      return buf.toString('hex');
    } catch (e) {
      return { threw: e instanceof RangeError ? 'RangeError' : e instanceof TypeError ? 'TypeError' : 'other' };
    }
  }

  @Post('concat')
  concat(@Body() body: { parts: string[]; length?: number }) {
    const list = body.parts.map((p) => Buffer.from(p, 'hex'));
    const joined = body.length === undefined ? Buffer.concat(list) : Buffer.concat(list, body.length);
    return { hex: joined.toString('hex'), length: joined.length, isBuffer: Buffer.isBuffer(joined), plain: Buffer.isBuffer(body.parts) };
  }

  @Post('byte-length')
  byteLength(@Body() body: { text: string; enc?: any }) {
    return { length: Buffer.byteLength(body.text, body.enc), ofBuffer: Buffer.byteLength(Buffer.from(body.text)) };
  }

  @Post('compare')
  compare(@Body() body: { a: string; b: string }) {
    const a = Buffer.from(body.a, 'hex');
    const b = Buffer.from(body.b, 'hex');
    return { equals: a.equals(b), same: a.equals(a), strict: a === b };
  }

  @Post('slice')
  slice(@Body() body: { hex: string; start?: any; end?: any }) {
    const buf = Buffer.from(body.hex, 'hex');
    return {
      sub: buf.subarray(body.start, body.end).toString('hex'),
      slice: buf.slice(body.start, body.end).toString('hex'),
      from: buf.subarray(body.start).toString('hex'),
    };
  }

  @Post('read')
  read(@Body() body: { hex: string; method: string; offset?: any }) {
    const buf = Buffer.from(body.hex, 'hex');
    try {
      switch (body.method) {
        case 'readUInt8':
          return buf.readUInt8(body.offset);
        case 'readUInt16LE':
          return buf.readUInt16LE(body.offset);
        case 'readUInt16BE':
          return buf.readUInt16BE(body.offset);
        case 'readUInt32LE':
          return buf.readUInt32LE(body.offset);
        case 'readUInt32BE':
          return buf.readUInt32BE(body.offset);
        case 'readUint32BE':
          return buf.readUint32BE(body.offset);
        case 'readInt8':
          return buf.readInt8(body.offset);
        case 'readInt16LE':
          return buf.readInt16LE(body.offset);
        case 'readInt16BE':
          return buf.readInt16BE(body.offset);
        case 'readInt32LE':
          return buf.readInt32LE(body.offset);
        default:
          return buf.readInt32BE(body.offset);
      }
    } catch (e) {
      return { threw: e instanceof RangeError ? 'RangeError' : e instanceof TypeError ? 'TypeError' : 'other' };
    }
  }

  @Post('log')
  log(@Body() body: { hex: string }) {
    const buf = Buffer.from(body.hex, 'hex');
    console.log(buf);
    console.log({ buf, n: 1 }, [buf]);
    return 'logged';
  }
}
