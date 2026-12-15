import { Controller, Get, Req, UseGuards } from '@nestjs/common';
import { AuthGuard } from '@nestjs/passport';

@Controller('profile')
export class ProfileController {
  @UseGuards(AuthGuard('jwt'))
  @Get()
  profile(@Req() req: any) {
    return req.user;
  }

  @UseGuards(AuthGuard('jwt'))
  @Get('info')
  info(@Req() req: any) {
    return { user: req.user, info: req.authInfo ?? 'none' };
  }

  @UseGuards(AuthGuard('lenient'))
  @Get('lenient')
  lenient(@Req() req: any) {
    return req.user;
  }

  @UseGuards(AuthGuard('missing'))
  @Get('unknown')
  unknown() {
    return 'never';
  }
}
