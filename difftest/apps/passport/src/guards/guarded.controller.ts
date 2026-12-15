import { Controller, Get, UseGuards } from '@nestjs/common';
import { CurrentUser } from './current-user.decorator';
import { JwtAuthGuard } from './jwt-auth.guard';
import { Public } from './public.decorator';

@UseGuards(JwtAuthGuard)
@Controller('guarded')
export class GuardedController {
  @Get('me')
  me(@CurrentUser() user: any) {
    return user;
  }

  @Get('name')
  name(@CurrentUser('username') name: string) {
    return { name };
  }

  @Public()
  @Get('public')
  open() {
    return { public: true };
  }
}
