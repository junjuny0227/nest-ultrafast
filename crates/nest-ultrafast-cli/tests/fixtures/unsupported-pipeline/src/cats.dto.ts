import { IsEmail, IsString } from 'class-validator';

export class CreateCatDto {
  @IsString()
  name!: string;

  @IsEmail()
  owner!: string;
}
