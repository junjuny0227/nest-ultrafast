import { Controller, Get } from '@nestjs/common';
import { UsersService } from './users.service';

@Controller('users')
export class UsersController {
  constructor(private readonly service: UsersService) {}

  @Get('next')
  next() {
    return this.service.next();
  }

  @Get('label')
  label() {
    return this.service.label();
  }

  @Get('flags')
  flags() {
    return this.service.flags();
  }
}
