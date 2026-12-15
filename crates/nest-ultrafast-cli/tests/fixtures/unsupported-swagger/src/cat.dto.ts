import { ApiProperty, ApiPropertyOptional, PartialType } from '@nestjs/swagger';
import { IsString } from 'class-validator';

let counter = 0;
function example() {
  counter += 1;
  return `cat-${counter}`;
}

const CONFIG: { docs?: { title: string } } = { docs: { title: 'cats' } };
const LIMITS = { name: { max: 20 } };

export class CreateCatDto {
  @ApiProperty({ example: example() })
  @IsString()
  name: string;

  @ApiProperty({ description: CONFIG.docs!.title })
  @IsString()
  kind: string;

  // Accepted: literals, an object literal const's nested property, a lazy type.
  @ApiPropertyOptional({ maxLength: LIMITS.name.max, type: () => String, example: 'Tom' })
  @IsString()
  nick?: string;
}

export class UpdateCatDto extends PartialType(CreateCatDto) {}
