import { Body, Controller, Get, Post } from '@nestjs/common';
import * as crypto from 'node:crypto';
import { createHash, createHmac, randomBytes, timingSafeEqual } from 'crypto';

/** A top-level helper, as apps write them. */
function sha256(value: string): string {
  return createHash('sha256').update(value).digest('hex');
}

/**
 * Hashes and HMACs of strings and Buffers in every output encoding, chained updates,
 * input encodings, digest/update after digest, random bytes (masked) and
 * `timingSafeEqual`.
 */
@Controller('crypto')
export class CryptoController {
  @Post('hash')
  hash(@Body() body: any) {
    try {
      const hash = crypto.createHash(body.alg);
      for (const part of body.parts) {
        if (body.enc === undefined) hash.update(part);
        else hash.update(part, body.enc);
      }
      return { digest: body.out === undefined ? hash.digest() : hash.digest(body.out) };
    } catch (e) {
      return { threw: e instanceof TypeError ? 'TypeError' : e instanceof Error ? 'Error' : 'other' };
    }
  }

  @Post('hmac')
  hmac(@Body() body: any) {
    try {
      const key = body.keyEnc === undefined ? body.key : Buffer.from(body.key, body.keyEnc);
      const mac = createHmac(body.alg, key).update(body.data);
      return { digest: body.out === undefined ? mac.digest() : mac.digest(body.out) };
    } catch (e) {
      return { threw: e instanceof TypeError ? 'TypeError' : e instanceof Error ? 'Error' : 'other' };
    }
  }

  @Post('buffer-data')
  bufferData(@Body() body: { hex: string; alg: string }) {
    const data = Buffer.from(body.hex, 'hex');
    return {
      hash: createHash(body.alg).update(data).digest('base64'),
      mac: createHmac(body.alg, data).update(data).digest('base64url'),
      nested: createHash('sha1').update(createHash(body.alg).update(data).digest()).digest('hex'),
      helper: sha256(body.hex),
    };
  }

  @Post('twice')
  twice(@Body() body: { hmac: boolean; out?: string }) {
    const events: string[] = [];
    const hash = body.hmac ? createHmac('sha256', 'k') : createHash('sha256');
    hash.update('a');
    events.push(String(hash.digest('hex')).length + '');
    try {
      const again = body.out === undefined ? hash.digest() : hash.digest(body.out as any);
      events.push(typeof again === 'string' ? `string:${again}` : `buffer:${again.length}`);
    } catch (e) {
      events.push(e instanceof Error ? 'digest threw' : 'other');
    }
    try {
      hash.update('b');
      events.push('updated');
    } catch (e) {
      events.push(e instanceof Error ? 'update threw' : 'other');
    }
    return events;
  }

  @Get('random')
  random() {
    const bytes = randomBytes(16);
    const token = randomBytes(32).toString('base64url');
    return {
      length: bytes.length,
      hex: bytes.toString('hex'),
      hexLength: bytes.toString('hex').length,
      token,
      tokenLength: token.length,
      distinct: randomBytes(8).toString('hex') !== randomBytes(8).toString('hex'),
      empty: randomBytes(0).length,
    };
  }

  @Post('random-size')
  randomSize(@Body() body: { size: any }) {
    try {
      return { length: randomBytes(body.size).length };
    } catch (e) {
      return { threw: e instanceof RangeError ? 'RangeError' : e instanceof TypeError ? 'TypeError' : 'other' };
    }
  }

  @Post('equal')
  equal(@Body() body: { a: string; b: string }) {
    try {
      return { equal: timingSafeEqual(Buffer.from(body.a), Buffer.from(body.b)) };
    } catch (e) {
      return { threw: e instanceof RangeError ? 'RangeError' : 'other' };
    }
  }
}
