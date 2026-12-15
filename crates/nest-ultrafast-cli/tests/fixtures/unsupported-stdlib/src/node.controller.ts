import { Body, Controller, Post } from '@nestjs/common';
import { createHash, randomBytes } from 'node:crypto';
import * as path from 'node:path';

/** Node's built-ins in forms nest-ultrafast refuses (M12 slice 5). */
@Controller('node')
export class NodeController {
  @Post('random')
  random() {
    randomBytes(8, () => undefined);
  }

  @Post('windows')
  windows(@Body() body: { a: string }) {
    return path.win32.join(body.a, 'b');
  }

  @Post('options')
  options(@Body() body: { a: string }) {
    return createHash('sha256', {}).update(body.a).digest('hex');
  }

  @Post('write')
  write(@Body() body: { a: string }) {
    return Buffer.alloc(4).write(body.a);
  }
}
