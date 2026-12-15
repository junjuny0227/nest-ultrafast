import { Controller, Get, NotFoundException, Param, Query, UnauthorizedException } from '@nestjs/common';
import { JsonWebTokenError, JwtService, NotBeforeError, TokenExpiredError } from '@nestjs/jwt';
import { OTHER_SECRET } from '../secrets';

@Controller('tokens')
export class TokensController {
  constructor(private readonly jwt: JwtService) {}

  @Get('sign')
  sign() {
    return { token: this.jwt.sign({ sub: 'u1', roles: ['admin', 'user'], n: 1.5, nested: { ok: true } }) };
  }

  @Get('sign/:form')
  signForm(@Param('form') form: string) {
    const payload = { sub: 'u2' };
    switch (form) {
      case 'seconds':
        return { token: this.jwt.sign(payload, { expiresIn: 60 }) };
      case 'minutes':
        return { token: this.jwt.sign(payload, { expiresIn: '5 minutes' }) };
      case 'days':
        return { token: this.jwt.sign(payload, { expiresIn: '7d' }) };
      case 'fraction':
        return { token: this.jwt.sign(payload, { expiresIn: '1.5h' }) };
      case 'claims':
        return { token: this.jwt.sign({ name: 'claims' }, { audience: ['web', 'app'], subject: 'someone', jwtid: 'id-1', notBefore: '10s' }) };
      case 'hs384':
        return { token: this.jwt.sign(payload, { algorithm: 'HS384' }) };
      case 'hs512':
        return { token: this.jwt.sign(payload, { algorithm: 'HS512', keyid: 'k1' }) };
      case 'secret':
        return { token: this.jwt.sign(payload, { secret: OTHER_SECRET, expiresIn: 30 }) };
      case 'conflict':
        return { token: this.jwt.sign(payload, { subject: 'other' }) };
      case 'bad-expires':
        return { token: this.jwt.sign(payload, { expiresIn: 'soon' as never }) };
    }
    throw new NotFoundException();
  }

  @Get('string')
  signString() {
    return { token: this.jwt.sign('hello') };
  }

  @Get('verify')
  verify(@Query('token') token: string) {
    try {
      return this.jwt.verify(token);
    } catch (e) {
      if (e instanceof TokenExpiredError) throw new UnauthorizedException('expired');
      if (e instanceof NotBeforeError) throw new UnauthorizedException('not active');
      if (e instanceof JsonWebTokenError) throw new UnauthorizedException('invalid');
      throw e;
    }
  }

  @Get('verify/:form')
  verifyForm(@Param('form') form: string, @Query('token') token: string) {
    try {
      switch (form) {
        case 'audience':
          return this.jwt.verify(token, { audience: 'web' });
        case 'ignore-exp':
          return this.jwt.verify(token, { ignoreExpiration: true });
        case 'complete':
          return this.jwt.verify(token, { complete: true });
        case 'max-age':
          return this.jwt.verify(token, { maxAge: '1h' });
        case 'algorithms':
          return this.jwt.verify(token, { algorithms: ['HS384'] });
        case 'secret':
          return this.jwt.verify(token, { secret: OTHER_SECRET, issuer: undefined });
      }
    } catch (e) {
      if (e instanceof TokenExpiredError) throw new UnauthorizedException('expired');
      if (e instanceof JsonWebTokenError) throw new UnauthorizedException('invalid');
      throw e;
    }
    throw new NotFoundException();
  }

  @Get('verify-async')
  async verifyAsync(@Query('token') token: string) {
    try {
      return await this.jwt.verifyAsync(token);
    } catch (e) {
      if (e instanceof TokenExpiredError) throw new UnauthorizedException('expired');
      if (e instanceof JsonWebTokenError) throw new UnauthorizedException('invalid');
      throw e;
    }
  }

  @Get('verify-raw')
  verifyRaw(@Query('token') token: string) {
    return this.jwt.verify(token);
  }

  @Get('decode')
  decode(@Query('token') token: string) {
    return { payload: this.jwt.decode(token), complete: this.jwt.decode(token, { complete: true }) };
  }

  @Get('roundtrip')
  async roundtrip() {
    const token = await this.jwt.signAsync({ user: 'u3' }, { expiresIn: '2h' });
    const payload = await this.jwt.verifyAsync<{ user: string; iss: string; iat: number; exp: number }>(token);
    return { user: payload.user, iss: payload.iss, ttl: payload.exp - payload.iat };
  }
}
