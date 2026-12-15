import { Controller, Get, HttpCode, Post } from '@nestjs/common';
import { ApiExcludeController, ApiOkResponse, ApiTags } from '@nestjs/swagger';

// Left out of the document, still served.
@ApiExcludeController()
@ApiTags('internal')
@Controller('internal')
export class InternalController {
  @Get('health')
  @ApiOkResponse({ description: 'alive' })
  health() {
    return { status: 'ok' };
  }

  @Post('ping')
  @HttpCode(202)
  ping() {
    return 'pong';
  }
}
