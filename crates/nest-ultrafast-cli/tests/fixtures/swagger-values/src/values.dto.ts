import { ApiProperty, ApiPropertyOptional } from '@nestjs/swagger';
import { EXAMPLES, ENUMS, HELP, REGEX, ROLES, UK_POSTCODE } from './constants';

// Every argument here only reads values that exist when the class is defined.
export class ValuesDto {
  @ApiProperty({ example: EXAMPLES.INDUSTRY.CODE, description: 'The industry ' + 'code' })
  industry: string;

  @ApiProperty({ example: EXAMPLES.DOM.PRODUCT_CONFIG.BIP.leadDays.repayments, description: 'Lead days. ' + HELP + ' Max: ' + 30 })
  leadDays: number;

  @ApiProperty({ example: EXAMPLES.DOM.PRODUCT_CONFIG.EXIP.name, enum: [...ROLES, 'viewer'] })
  role: string;

  @ApiProperty({ example: EXAMPLES.DOM.RATES[0].code })
  rate: string;

  @ApiPropertyOptional({ enum: ENUMS.COLOR, default: ENUMS.COLOR.Red })
  color?: string;

  @ApiProperty({ pattern: REGEX.UK_POSTCODE.source, description: `flags: ${UK_POSTCODE.flags}` })
  postcode: string;

  @ApiProperty({ pattern: UK_POSTCODE as unknown as string, example: EXAMPLES.DOM.PRODUCT_TYPES.BIP })
  postcodeAgain: string;
}
