import { Controller, Get } from '@nestjs/common';
import { ApiExtraModels, ApiOperation, ApiProduces, ApiQuery, ApiTags } from '@nestjs/swagger';
import { HELP, MIME_TYPES, ROLES } from './constants';
import { RejectedDto } from './rejected.dto';
import { ValuesDto } from './values.dto';

@ApiTags('values')
@ApiExtraModels(ValuesDto, RejectedDto)
@Controller('values')
export class ValuesController {
  @Get()
  @ApiOperation({ summary: 'List', description: 'Lists the values. ' + HELP })
  @ApiQuery({ name: 'role', required: false, enum: [...ROLES] })
  @ApiProduces(...MIME_TYPES)
  list() {
    return { ok: true };
  }
}
