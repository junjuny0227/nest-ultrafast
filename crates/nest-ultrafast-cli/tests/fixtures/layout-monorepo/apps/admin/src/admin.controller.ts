import { Controller, Get } from '@nestjs/common';

@Controller()
export class AdminController {
  @Get()
  getHello(): string {
    return 'admin';
  }
  @Get('users')
  getUsers(): string {
    return 'users';
  }
}
