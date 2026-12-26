import { Body, Controller, Get, HttpCode, Param, ParseIntPipe, Post, Query, ValidationPipe } from '@nestjs/common';
import { ApiBearerAuth, ApiBody, ApiOperation, ApiParam, ApiProperty, ApiPropertyOptional, ApiQuery, ApiResponse, ApiTags } from '@nestjs/swagger';
import { IsInt, IsOptional, IsString, Length, Min } from 'class-validator';

export class PetDto {
  @ApiProperty({ example: 'Tom', maxLength: 5 })
  @IsString()
  @Length(1, 5)
  name: string;

  @ApiPropertyOptional({ minimum: 0 })
  @IsOptional()
  @IsInt()
  @Min(0)
  age?: number;
}

export class NameDto {
  @ApiProperty()
  @IsString()
  name: string;
}

@ApiTags('pets')
@ApiBearerAuth()
@Controller('pets')
export class PetsController {
  @ApiOperation({ summary: 'a pet' })
  @ApiParam({ name: 'id', type: Number })
  @ApiQuery({ name: 'full', required: false })
  @ApiResponse({ status: 200, type: PetDto })
  @Get(':id')
  one(@Param('id', ParseIntPipe) id: number, @Query('full') full?: string) {
    return { id, full };
  }

  @ApiBody({ type: PetDto })
  @Post()
  create(@Body(new ValidationPipe({ whitelist: true })) pet: PetDto) {
    return pet;
  }

  @HttpCode(200)
  @Post('patch')
  patch(@Body(new ValidationPipe({ transform: true })) pet: NameDto) {
    return { pet, dto: pet instanceof NameDto };
  }

  @Get('by/name')
  byName(@Query(new ValidationPipe({ forbidNonWhitelisted: true, whitelist: true })) query: NameDto) {
    return query;
  }
}
