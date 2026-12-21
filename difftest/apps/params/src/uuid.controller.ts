import { Controller, Get, Param, ParseUUIDPipe, Query } from '@nestjs/common';

/**
 * ParseUUIDPipe without a version and with version '3'. From @nestjs/common 12.0.3 the
 * default accepts versions 1-8 with the RFC variant (or the Nil/Max UUID), before it any
 * 8-4-4-4-12 hex string; version '3' checks the variant from 12.0.2 (M18, R4).
 */
@Controller('uuid')
export class UuidController {
  @Get('default/:id')
  any(@Param('id', new ParseUUIDPipe()) id: string) {
    return { id };
  }

  @Get('v3/:id')
  v3(@Param('id', new ParseUUIDPipe({ version: '3' })) id: string) {
    return { id, version: 3 };
  }

  @Get('v3')
  v3Query(@Query('id', new ParseUUIDPipe({ version: '3', optional: true })) id?: string) {
    return { id: id ?? 'none' };
  }
}
