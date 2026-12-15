import { Controller, Get } from '@nestjs/common';
import { Computed, EARLY, Flag, SECRET, a, counter, helper } from './values';

@Controller('cats')
export class CatsController {
  @Get('let')
  readLet() {
    return counter;
  }

  @Get('destructured')
  destructured() {
    return a;
  }

  @Get('function')
  fn() {
    const f = helper;
    return f;
  }

  @Get('const-enum')
  constEnum() {
    return Flag.On;
  }

  @Get('computed')
  computed() {
    return Computed.Size;
  }

  @Get('early')
  early() {
    return EARLY;
  }

  @Get('secret')
  secret() {
    return SECRET;
  }

  @Get('rest')
  rest() {
    return helper(1, 2);
  }
}
