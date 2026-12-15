import { ApiHideProperty, ApiProperty, ApiPropertyOptional, ApiSchema } from '@nestjs/swagger';
import { Color, Level } from './color.enum';

// A class the service creates with `new`: its swagger decorators record metadata only,
// so `secret` is serialized like any other field.
@ApiSchema({ name: 'Kitten', description: 'a cat as stored' })
export class Cat {
  @ApiProperty({ example: 1, readOnly: true })
  id: number;

  @ApiProperty({ description: 'the name', minLength: 1 })
  name: string;

  @ApiProperty({ enum: Color, enumName: 'Color' })
  color: Color;

  @ApiPropertyOptional({ enum: Level, default: Level.Low })
  level: Level;

  @ApiHideProperty()
  secret: string;

  @ApiProperty({ type: () => [String], isArray: true })
  tags: string[];

  constructor(id: number, name: string, color: Color, level: Level) {
    this.id = id;
    this.name = name;
    this.color = color;
    this.level = level;
    this.secret = `s-${id}`;
    this.tags = [];
  }

  @ApiProperty({ description: 'computed' })
  get label() {
    return `${this.name} (${this.color})`;
  }
}
