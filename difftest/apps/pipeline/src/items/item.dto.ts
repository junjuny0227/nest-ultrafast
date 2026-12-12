import { IsBoolean, IsInt, IsNotEmpty, IsNumber, IsOptional, IsString, Length, Max, Min } from 'class-validator';

export class CreateItemDto {
  @IsString()
  @IsNotEmpty()
  readonly name: string;

  @IsInt()
  @Min(1)
  @Max(99)
  readonly qty: number;

  @IsOptional()
  @IsString()
  @Length(2, 5)
  readonly code?: string;

  @IsBoolean()
  @IsOptional()
  readonly gift?: boolean;

  @IsNumber()
  @IsOptional()
  @Min(-1.5)
  readonly price?: number;
}

export class SearchDto {
  @IsOptional()
  @IsString()
  readonly q?: string;

  @Length(1)
  @IsOptional()
  readonly sort?: string;
}

export interface Item {
  id: number;
  name: string;
  qty: number;
}
