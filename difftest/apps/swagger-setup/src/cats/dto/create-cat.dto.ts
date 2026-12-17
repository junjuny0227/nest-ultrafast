import { IsInt, IsOptional, IsString, Min } from 'class-validator';
import { CatColor } from '../cat-color.enum';

export class CreateCatDto {
  /**
   * The cat's name
   * @example Kitty
   */
  @IsString()
  name: string;

  /** Age in years */
  @IsInt()
  @Min(0)
  age: number;

  /** The coat: the plugin documents the enum, which loads its file first */
  @IsOptional()
  @IsString()
  color?: CatColor;

  @IsOptional()
  @IsString()
  nickname?: string;
}
