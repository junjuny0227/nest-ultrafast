import {
  Body,
  Controller,
  Delete,
  Get,
  Header,
  Headers,
  HttpCode,
  Param,
  ParseBoolPipe,
  ParseIntPipe,
  Post,
  Query,
  UseGuards,
  UseInterceptors,
  UsePipes,
  ValidationPipe,
} from '@nestjs/common';
import { AsyncInterceptor } from '../common/async.interceptor';
import { BreakInterceptor } from '../common/break.interceptor';
import { Note, Roles, Tags } from '../common/metadata';
import { ParseIdPipe } from '../common/parse-id.pipe';
import { QueryGuard } from '../common/query.guard';
import { RolesGuard } from '../common/roles.guard';
import { SuffixPipe } from '../common/suffix.pipe';
import { TagPipe } from '../common/tag.pipe';
import { TagsInterceptor } from '../common/tags.interceptor';
import { TraceService } from '../core/trace.service';
import { CreateItemDto, SearchDto } from './item.dto';
import { ItemsService } from './items.service';

@Controller('items')
@UseGuards(RolesGuard)
@UseInterceptors(TagsInterceptor)
@Tags('items')
@Note('class note')
export class ItemsController {
  constructor(
    private readonly items: ItemsService,
    private readonly trace: TraceService,
  ) {}

  @Get()
  @Tags('list', 'read')
  findAll() {
    return this.items.findAll();
  }

  @Post()
  @Roles(['admin'])
  @Note('admins only')
  create(@Body() dto: CreateItemDto) {
    return this.items.create(dto);
  }

  @Post('strict')
  @UsePipes(new ValidationPipe({ whitelist: true, forbidNonWhitelisted: true }))
  strict(@Body() dto: CreateItemDto) {
    return dto;
  }

  @Post('clean')
  @UsePipes(new ValidationPipe({ whitelist: true }))
  clean(@Body() dto: CreateItemDto) {
    return dto;
  }

  @Post('quiet')
  @UsePipes(new ValidationPipe({ disableErrorMessages: true }))
  quiet(@Body() dto: CreateItemDto) {
    return dto;
  }

  @Get('typed/:id')
  @UsePipes(new ValidationPipe({ transform: true }))
  typed(@Param('id') id: number, @Query('flag') flag: boolean, @Query('name') name: string) {
    return { id, flag, name, next: id + 1 };
  }

  @Get('search')
  search(@Query() query: SearchDto) {
    return query;
  }

  @Get('blocked')
  @UseGuards(new QueryGuard())
  blocked() {
    return 'open';
  }

  @Get('slow')
  @UseInterceptors(AsyncInterceptor)
  slow() {
    this.trace.add('handler:slow');
    return 'done';
  }

  @Get('boom')
  @UseInterceptors(new BreakInterceptor())
  @Header('X-Route', 'boom')
  boom() {
    return { fine: true };
  }

  @Get('tagged/:word')
  @UsePipes(TagPipe)
  tagged(@Param('word', new SuffixPipe()) word: string, @Query('x') x: string, @Headers('x-tag') tag: string) {
    this.trace.add(`handler:tagged ${word} ${x}`);
    return { word, x, tag };
  }

  @Get('pair/:a/:b')
  pair(@Param('a', ParseIntPipe) a: number, @Param('b', ParseBoolPipe) b: boolean) {
    return { a, b };
  }

  @Get(':id')
  findOne(@Param('id', new ParseIdPipe()) id: number) {
    return this.items.findOne(id);
  }

  @Delete(':id')
  @Roles(['admin'])
  @HttpCode(204)
  @Header('X-Removed', 'yes')
  remove(@Param('id', ParseIntPipe) id: number) {
    this.items.remove(id);
  }
}
