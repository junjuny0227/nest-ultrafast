import { Controller, ExecutionContext, Get, Injectable, Module, UseGuards } from '@nestjs/common';
import { AuthGuard, PassportModule, PassportStrategy } from '@nestjs/passport';
import { ExtractJwt, Strategy as JwtStrategy } from 'passport-jwt';
import { Strategy as BaseStrategy } from 'passport-strategy';

@Injectable()
export class CustomStrategy extends PassportStrategy(BaseStrategy, 'custom') {
  validate() {
    return true;
  }
}

@Injectable()
export class ProviderStrategy extends PassportStrategy(JwtStrategy, 'provider') {
  constructor() {
    super({
      jwtFromRequest: ExtractJwt.fromAuthHeaderAsBearerToken(),
      secretOrKeyProvider: (request: any, raw: any, done: any) => done(null, 'key'),
    });
  }

  validate(payload: any) {
    return payload;
  }
}

@Injectable()
export class FunctionStrategy extends PassportStrategy(JwtStrategy, 'function') {
  constructor() {
    super({ jwtFromRequest: (request: any) => request.headers.token, secretOrKey: 'key' });
  }

  validate(payload: any) {
    return payload;
  }
}

@Injectable()
export class OptionsGuard extends AuthGuard('jwt') {
  getAuthenticateOptions() {
    return { session: true };
  }
}

@Injectable()
export class ContextGuard extends AuthGuard('jwt') {
  handleRequest(err: any, user: any, info: any, context: ExecutionContext) {
    return context.switchToHttp().getRequest().headers;
  }
}

@Controller()
export class AppController {
  @UseGuards(AuthGuard())
  @Get('default')
  byDefault() {
    return 'default';
  }

  @UseGuards(AuthGuard(['jwt', 'custom']))
  @Get('several')
  several() {
    return 'several';
  }

  @UseGuards(OptionsGuard, ContextGuard)
  @Get('guards')
  guards() {
    return 'guards';
  }
}

@Module({
  imports: [PassportModule.register({ property: 'account' })],
  controllers: [AppController],
  providers: [CustomStrategy, ProviderStrategy, FunctionStrategy],
})
export class AppModule {}
