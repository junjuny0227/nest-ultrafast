import { Body, Controller, Get, HttpCode, Post } from '@nestjs/common';
import { ApiExtraModels, ApiOperation, ApiProduces, ApiQuery, ApiResponse, ApiTags } from '@nestjs/swagger';
import { CreateValueDto } from './values.dto';
import { EXAMPLES, HELP, MIME_TYPES, ROLES } from './values.constants';

@ApiTags('values')
@ApiExtraModels(CreateValueDto)
@Controller('values')
export class ValuesController {
  @Get()
  @ApiOperation({ summary: 'List', description: 'Lists the values. ' + HELP })
  @ApiQuery({ name: 'role', required: false, enum: [...ROLES] })
  @ApiProduces(...MIME_TYPES)
  list() {
    return [{ code: 'EUR001', rate: 3.25 }];
  }

  @Post()
  @HttpCode(200)
  @ApiResponse({ status: 200, description: 'The value, as validated. ' + HELP, example: EXAMPLES.DOM.RATES[0] })
  create(@Body() body: CreateValueDto) {
    return body;
  }
}
