import { IsOptional, IsString } from 'class-validator';

export class ItemDto {
  @IsString()
  name: string;

  @IsOptional()
  @IsString()
  note?: string;
}
