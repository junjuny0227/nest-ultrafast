import { Controller, Get, Post, Req, UseGuards } from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';
import { AuthGuard } from '@nestjs/passport';
import { CurrentUser } from '../guards/current-user.decorator';
import { AsyncJwtGuard } from '../guards/async-jwt.guard';
import { EmptyLocalGuard } from '../guards/empty-local.guard';
import { OptionalJwtGuard } from '../guards/optional-jwt.guard';
import { StrictJwtGuard } from '../guards/strict-jwt.guard';
import { SuperHandleGuard } from '../guards/super-handle.guard';

@Controller('auth')
export class AuthController {
  constructor(private readonly jwt: JwtService) {}

  @UseGuards(AuthGuard('local'))
  @Post('login')
  login(@Req() req: any) {
    return { access_token: this.jwt.sign({ sub: req.user.id, email: req.user.email }), user: req.user };
  }

  @UseGuards(EmptyLocalGuard)
  @Post('login-empty')
  loginEmpty(@CurrentUser() user: any) {
    return user;
  }

  @UseGuards(AuthGuard('plain-local'))
  @Post('plain')
  plain(@Req() req: any) {
    return { user: req.user, info: req.authInfo ?? 'none' };
  }

  @UseGuards(OptionalJwtGuard)
  @Get('optional')
  optional(@Req() req: any) {
    return { user: req.user };
  }

  @UseGuards(StrictJwtGuard)
  @Get('strict')
  strict(@CurrentUser('userId') id: string) {
    return { id };
  }

  @UseGuards(SuperHandleGuard)
  @Get('super-handle')
  superHandle(@CurrentUser() user: any) {
    return user;
  }

  @UseGuards(AsyncJwtGuard)
  @Get('async')
  asyncGuard(@CurrentUser() user: any) {
    return user;
  }
}
