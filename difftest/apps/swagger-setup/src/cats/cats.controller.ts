import { Body, Controller, Get, NotFoundException, Param, ParseIntPipe, Post } from '@nestjs/common';
import { ApiBearerAuth, ApiTags } from '@nestjs/swagger';
import { CatsService } from './cats.service';
import { CreateCatDto } from './dto/create-cat.dto';
import { Cat } from './entities/cat.entity';

@ApiBearerAuth()
@ApiTags('cats')
@Controller('cats')
export class CatsController {
  constructor(private readonly cats: CatsService) {}

  /** Adds a cat */
  @Post()
  create(@Body() dto: CreateCatDto): Cat {
    return this.cats.create(dto);
  }

  /** Lists every cat */
  @Get()
  findAll(): Cat[] {
    return this.cats.findAll();
  }

  /**
   * One cat by its number
   * @throws {NotFoundException} when there is no such cat
   */
  @Get(':id')
  findOne(@Param('id', ParseIntPipe) id: number): Cat {
    const cat = this.cats.findOne(id);
    if (!cat) throw new NotFoundException(`no cat ${id}`);
    return cat;
  }
}
