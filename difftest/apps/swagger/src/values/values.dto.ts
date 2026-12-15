import { ApiProperty, ApiPropertyOptional } from '@nestjs/swagger';
import { IsInt, IsOptional, IsString, Length, Min } from 'class-validator';
import { ENUMS, EXAMPLES, HELP, REGEX, ROLES, UK_POSTCODE } from './values.constants';

export class CreateValueDto {
  @ApiProperty({ example: EXAMPLES.INDUSTRY.CODE, description: 'The industry ' + 'code' })
  @IsString()
  industry: string;

  @ApiProperty({ example: EXAMPLES.DOM.PRODUCT_CONFIG.BOND.leadDays.repayments, description: 'Lead days. ' + HELP + ' At most ' + 30 })
  @IsInt()
  @Min(0)
  leadDays: number;

  @ApiPropertyOptional({ example: EXAMPLES.DOM.PRODUCT_CONFIG.EXPORT.name, enum: [...ROLES, 'viewer'] })
  @IsOptional()
  @IsString()
  role?: string;

  @ApiPropertyOptional({ enum: ENUMS.COLOR, default: ENUMS.COLOR.Black, example: EXAMPLES.DOM.RATES[0].code })
  @IsOptional()
  @IsString()
  color?: string;

  @ApiProperty({ pattern: REGEX.UK_POSTCODE.source, description: `flags: ${UK_POSTCODE.flags}` })
  @IsString()
  @Length(5, 8)
  postcode: string;

  // Documented only: ValidationPipe's whitelist removes it.
  @ApiPropertyOptional({ pattern: UK_POSTCODE as unknown as string, description: 'Not validated. ' + HELP })
  note?: string;
}
