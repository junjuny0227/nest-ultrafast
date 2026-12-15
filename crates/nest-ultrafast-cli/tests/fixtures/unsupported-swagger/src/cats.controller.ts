import { Body, Controller, Get, Patch, Post, UseGuards } from '@nestjs/common';
import { ApiExtension, ApiLink, ApiOkResponse, ApiOperation, ApiProperty, ApiQuery, ApiResponse, ApiTags } from '@nestjs/swagger';
import { CreateCatDto, UpdateCatDto } from './cat.dto';
import { CatsService } from './cats.service';
import { DocGuard } from './doc.guard';

enum Kind {
  Cat = 'cat',
}
const SHARED = { status: 200, description: 'shared' };
const PREFIX = 'cats';

@ApiTags({ name: 'cats' })
@Controller('cats')
export class CatsController {
  constructor(private readonly cats: CatsService) {}

  @Get()
  @ApiResponse(SHARED)
  @ApiExtension('rate', { limit: 1 })
  @ApiQuery({ name: 'kind', enum: (() => Kind) as any })
  @ApiLink({ from: CatsController, routeParam: 'id' })
  list() {
    return this.cats.list();
  }

  // Accepted: a template of a const, an enum, a class.
  @Get('ok')
  @ApiOkResponse({ type: CreateCatDto, description: `${PREFIX} ok` })
  @ApiQuery({ name: 'kind', enum: Kind })
  @ApiOperation({ summary: 'fine' })
  fine() {
    return 'fine';
  }

  @Get('field')
  @ApiProperty()
  field() {
    return 'field';
  }

  @Get('doc')
  @UseGuards(DocGuard)
  doc() {
    return 'doc';
  }

  @Post()
  create(@Body() dto: CreateCatDto) {
    return dto;
  }

  @Patch()
  update(@Body() dto: UpdateCatDto) {
    return dto;
  }
}
