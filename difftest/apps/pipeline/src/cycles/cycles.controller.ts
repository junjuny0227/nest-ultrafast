import { Body, Controller, createParamDecorator, ExecutionContext, Post, UseGuards, UsePipes, ValidationPipe } from '@nestjs/common';
import { CycleGuard } from '../common/cycle.guard';
import { CyclePipe } from '../common/cycle.pipe';
import { ShapeDto } from './shape.dto';

const CircularBody = createParamDecorator((_data: unknown, context: ExecutionContext) => {
  const request = context.switchToHttp().getRequest();
  request.body.held = [request.body];
  return request.body;
});

/** A value that contains itself in ValidationPipe: class-transformer overflows the stack. */
@Controller('cycles')
export class CyclesController {
  @Post('plain')
  @UsePipes(CyclePipe, new ValidationPipe())
  plain(@Body() shape: ShapeDto) {
    return shape;
  }

  @Post('transform')
  @UsePipes(CyclePipe, new ValidationPipe({ transform: true }))
  transform(@Body() shape: ShapeDto) {
    return shape;
  }

  @Post('whitelist')
  @UsePipes(CyclePipe, new ValidationPipe({ whitelist: true }))
  whitelist(@Body() shape: ShapeDto) {
    return shape;
  }

  @Post('guard')
  @UseGuards(CycleGuard)
  guard(@Body() shape: ShapeDto) {
    return shape;
  }

  @Post('decorator')
  decorator(@CircularBody(new ValidationPipe({ validateCustomDecorators: true })) shape: ShapeDto) {
    return shape;
  }
}
