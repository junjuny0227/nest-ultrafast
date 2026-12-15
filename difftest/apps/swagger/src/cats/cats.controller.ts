import { Body, Controller, Delete, Get, Header, HttpCode, HttpStatus, Param, ParseIntPipe, Post, Put, Query, UsePipes, ValidationPipe } from '@nestjs/common';
import {
  ApiBasicAuth,
  ApiBearerAuth,
  ApiBody,
  ApiConflictResponse,
  ApiConsumes,
  ApiCookieAuth,
  ApiCreatedResponse,
  ApiDefaultResponse,
  ApiExcludeEndpoint,
  ApiExtension,
  ApiExtraModels,
  ApiHeader,
  ApiHeaders,
  ApiNoContentResponse,
  ApiNotFoundResponse,
  ApiOAuth2,
  ApiOkResponse,
  ApiOperation,
  ApiParam,
  ApiProduces,
  ApiQuery,
  ApiResponse,
  ApiSecurity,
  ApiTags,
  getSchemaPath,
  refs,
} from '@nestjs/swagger';
import { Cat } from './cat.entity';
import { CreateCatDto, RenameCatDto } from './cat.dto';
import { CatsService } from './cats.service';
import { CAT_TAG, Color, Level } from './color.enum';

@ApiTags(CAT_TAG, 'pets')
@ApiBearerAuth()
@ApiSecurity('api_key', ['read'])
@ApiExtraModels(Cat, CreateCatDto)
@ApiResponse({ status: 500, description: 'something broke' })
@ApiHeader({ name: 'x-request-id', required: false, description: 'traced' })
@ApiParam({ name: 'unused', required: false })
@Controller('cats')
export class CatsController {
  constructor(private readonly cats: CatsService) {}

  @Get()
  @ApiOperation({ summary: 'List cats', description: 'up to `limit` cats', deprecated: false })
  @ApiOkResponse({ type: [Cat], description: 'the cats' })
  @ApiQuery({ name: 'limit', required: false, type: Number, example: 10 })
  @ApiQuery({ name: 'level', required: false, enum: Level })
  list(@Query('limit') limit?: string) {
    return this.cats.list(limit === undefined ? 10 : Number(limit));
  }

  @Get('colors')
  @ApiOkResponse({ schema: { type: 'array', items: { type: 'string', enum: Object.values(Color) } } })
  @ApiProduces('application/json')
  colors() {
    return [Color.Black, Color.White, Color.Ginger];
  }

  @Get('hidden')
  @ApiExcludeEndpoint()
  hidden() {
    return { hidden: false };
  }

  @Get(':id')
  @ApiOperation({ summary: 'One cat' })
  @ApiParam({ name: 'id', type: Number, description: 'the id' })
  @ApiOkResponse({ schema: { $ref: getSchemaPath(Cat) } })
  @ApiNotFoundResponse({ description: 'no such cat' })
  @ApiDefaultResponse({ description: 'anything else' })
  @ApiExtension('x-rate-limit', { limit: 5, window: '1m' })
  find(@Param('id', ParseIntPipe) id: number) {
    return this.cats.find(id);
  }

  @Post()
  @ApiOperation({ summary: 'Add a cat' })
  @ApiBody({ type: CreateCatDto, description: 'the new cat' })
  @ApiCreatedResponse({ type: Cat })
  @ApiConflictResponse()
  @ApiConsumes('application/json')
  @ApiOAuth2(['cats:write'])
  create(@Body() dto: CreateCatDto) {
    return { received: dto, cat: this.cats.add(dto.name, Color.Ginger) };
  }

  @Post('strict')
  @UsePipes(new ValidationPipe({ whitelist: true, forbidNonWhitelisted: true }))
  @ApiBody({ schema: { oneOf: refs(CreateCatDto, Cat) } })
  @ApiResponse({ status: HttpStatus.BAD_REQUEST, description: 'invalid', isArray: false })
  strict(@Body() dto: CreateCatDto) {
    return dto;
  }

  @Put(':id')
  @HttpCode(200)
  @Header('x-renamed', 'yes')
  @ApiHeaders([{ name: 'x-trace', required: false }, { name: 'x-mode', enum: ['a', 'b'] }])
  @ApiBasicAuth()
  @ApiCookieAuth()
  @ApiOkResponse({ type: Cat })
  rename(@Param('id', ParseIntPipe) id: number, @Body() dto: RenameCatDto) {
    return this.cats.rename(id, dto.name);
  }

  @Delete(':id')
  @HttpCode(204)
  @ApiNoContentResponse({ description: 'gone' })
  remove(@Param('id', ParseIntPipe) id: number) {
    this.cats.remove(id);
  }
}
