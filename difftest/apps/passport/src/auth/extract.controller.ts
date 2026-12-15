import { Controller, Get, Post, Req, UseGuards } from '@nestjs/common';
import { AuthGuard } from '@nestjs/passport';

@UseGuards(AuthGuard('extract'))
@Controller('extract')
export class ExtractController {
  @Get()
  read(@Req() req: any) {
    return req.user;
  }

  @Post()
  write(@Req() req: any) {
    return req.user;
  }
}
