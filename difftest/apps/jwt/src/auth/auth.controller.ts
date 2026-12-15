import { Body, Controller, Get, Post, Req, UseGuards } from '@nestjs/common';
import { AuthService } from './auth.service';
import { JwtGuard } from './jwt.guard';

@Controller('auth')
export class AuthController {
  constructor(private readonly auth: AuthService) {}

  @Post('login')
  login(@Body('username') username: string) {
    return this.auth.login(username);
  }

  @UseGuards(JwtGuard)
  @Get('profile')
  profile(@Req() request: { user: unknown }) {
    return request.user;
  }
}
