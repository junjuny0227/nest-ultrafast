import { IsInt, IsString, Min } from 'class-validator';

export class ItemDto {
  @IsString()
  name: string;

  @IsInt()
  @Min(1)
  count: number;
}
