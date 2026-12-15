import { Controller, Get, Inject, Query } from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';

@Controller('injected/config')
export class ConfigFactoryController {
  constructor(private readonly jwt: JwtService) {}

  @Get('sign')
  sign() {
    return { token: this.jwt.sign({ sub: 'config', role: 'user' }) };
  }

  @Get('verify')
  verify(@Query('token') token: string) {
    return this.jwt.verify(token);
  }
}

@Controller('injected/async')
export class AsyncFactoryController {
  constructor(private readonly jwt: JwtService) {}

  @Get('sign')
  async sign() {
    return { token: await this.jwt.signAsync({ sub: 'async' }) };
  }
}

@Controller('injected/provider')
export class ProviderFactoryController {
  constructor(private readonly jwt: JwtService) {}

  @Get('sign')
  sign() {
    return { token: this.jwt.sign({ sub: 'provider' }) };
  }
}

@Controller('injected/mixed')
export class MixedFactoryController {
  constructor(
    private readonly jwt: JwtService,
    @Inject('GREETING') private readonly greeting: string,
  ) {}

  @Get('sign')
  sign() {
    return { token: this.jwt.sign({ sub: 'mixed' }), greeting: this.greeting };
  }
}
