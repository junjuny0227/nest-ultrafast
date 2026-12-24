import { Body, Controller, Get, Post, Query } from '@nestjs/common';
import { ShapeDto } from '../cycles/shape.dto';
import { DepthService } from './depth.service';

/** Values that nest deeply: none may end the process or keep it from answering. */
@Controller('depth')
export class DepthController {
  constructor(private readonly depthService: DepthService) {}

  @Post('plain')
  plain() {
    return 'read';
  }

  @Post('echo')
  echo(@Body() body: unknown) {
    return body;
  }

  @Post('validated')
  validated(@Body() shape: ShapeDto) {
    return shape;
  }

  @Post('text')
  text(@Body() body: unknown) {
    return String(body);
  }

  @Post('count')
  count(@Body() body: unknown) {
    return { levels: this.depthService.levels(body) };
  }

  @Post('indented')
  indented(@Body() body: unknown) {
    return JSON.stringify(body, null, 2);
  }

  @Get('endless')
  endless() {
    return { levels: this.depthService.endless(1) };
  }

  @Get('query')
  query(@Query() query: Record<string, string>) {
    return query;
  }
}
