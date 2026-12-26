import { Body, CanActivate, Controller, ExecutionContext, Get, Injectable, Param, Post, Query, Req, UnauthorizedException, UseGuards } from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';

/** The guard of the Nest docs' authentication chapter. */
@Injectable()
export class JwtGuard implements CanActivate {
  constructor(private readonly jwt: JwtService) {}

  async canActivate(context: ExecutionContext): Promise<boolean> {
    const request = context.switchToHttp().getRequest();
    const [type, token] = request.headers.authorization?.split(' ') ?? [];
    if (type !== 'Bearer' || !token) throw new UnauthorizedException();
    try {
      request.user = await this.jwt.verifyAsync(token);
    } catch {
      throw new UnauthorizedException('bad token');
    }
    return true;
  }
}

@Controller('auth')
export class AuthController {
  constructor(private readonly jwt: JwtService) {}

  @Post('login')
  async login(@Body('name') name: string, @Query('role') role?: string) {
    return { token: await this.jwt.signAsync({ sub: name, role }) };
  }

  @Post('sign')
  sign(@Body() body: Record<string, unknown>) {
    return this.jwt.sign({ ...body });
  }

  @UseGuards(JwtGuard)
  @Get('me')
  me(@Req() request: any) {
    return request.user;
  }

  @UseGuards(JwtGuard)
  @Post('me/:id')
  mine(@Req() request: any, @Param('id') id: string, @Body() body: unknown) {
    return { user: request.user, id, body };
  }

  @Get('decode/:token')
  decode(@Param('token') token: string) {
    return { payload: this.jwt.decode(token) };
  }
}
