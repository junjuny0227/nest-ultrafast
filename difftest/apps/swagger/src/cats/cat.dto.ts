import { ApiExtraModels, ApiHideProperty, ApiProperty, ApiPropertyOptional, ApiSchema, getSchemaPath } from '@nestjs/swagger';
import { IsInt, IsOptional, IsString, Length, Min } from 'class-validator';
import { Color, LIMITS } from './color.enum';

export class OwnerDto {
  @ApiProperty()
  name: string;
}

@ApiSchema({ name: 'NewCat' })
@ApiExtraModels(OwnerDto)
export class CreateCatDto {
  @ApiProperty({ description: 'the name', example: 'Tom', minLength: LIMITS.name.min, maxLength: LIMITS.name.max })
  @IsString()
  @Length(1, 20)
  name: string;

  @ApiPropertyOptional({ enum: Object.values(Color), default: Color.Black })
  @IsOptional()
  @IsString()
  color?: string;

  @ApiProperty({ type: Number, minimum: 0, maximum: LIMITS.age, description: `at most ${LIMITS.age}` })
  @IsInt()
  @Min(0)
  age: number;

  // Documented but not validated: ValidationPipe's whitelist removes it.
  @ApiProperty({ description: 'not validated', required: false })
  nickname?: string;

  @ApiHideProperty()
  @IsOptional()
  @IsString()
  secret?: string;

  @ApiPropertyOptional({ type: () => OwnerDto, oneOf: [{ $ref: getSchemaPath(OwnerDto) }] })
  owner?: OwnerDto;
}

export class RenameCatDto {
  @ApiProperty({ example: 'Felix' })
  @IsString()
  name: string;
}
