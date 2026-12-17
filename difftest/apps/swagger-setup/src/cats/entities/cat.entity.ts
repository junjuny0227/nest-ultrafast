import { ApiProperty } from '@nestjs/swagger';
import { CatColor } from '../cat-color.enum';

export class Cat {
  /** The cat's number */
  id: number;

  name: string;

  @ApiProperty({ example: 3, description: 'Age in years' })
  age: number;

  color: CatColor;
}
