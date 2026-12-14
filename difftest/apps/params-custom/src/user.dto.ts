import { IsOptional, IsString, Length } from 'class-validator';

export class UserDto {
  @IsString()
  email: string;

  @Length(3, 8)
  name: string;

  @IsOptional()
  @IsString()
  id?: string;
}
