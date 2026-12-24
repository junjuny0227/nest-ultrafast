import { IsOptional, IsString } from 'class-validator';

export class ShapeDto {
  @IsString()
  kind: string;

  @IsOptional()
  held?: unknown;
}
