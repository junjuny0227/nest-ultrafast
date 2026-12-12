import { Body, Controller, Post, UseFilters, UseGuards, UseInterceptors, UsePipes, ValidationPipe } from '@nestjs/common';
import { CreateCatDto } from './cats.dto';
import { TypeGuard } from './cats.guard';
import { RetryInterceptor } from './cats.interceptor';

@Controller('cats')
@UseFilters()
export class CatsController {
  @Post()
  @UseGuards(TypeGuard)
  @UseInterceptors(RetryInterceptor)
  create(@Body() dto: CreateCatDto) {
    return dto;
  }

  @Post('raw')
  @UsePipes(new ValidationPipe({ transform: process.env.T === '1' }))
  raw(@Body() body: unknown) {
    return body;
  }
}
