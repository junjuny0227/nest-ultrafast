import { ApiProperty } from '@nestjs/swagger';
import { EXAMPLES, REGEX } from './constants';

const OPTIONS = { a: 1 };
const ROLE_SET = new Set(['owner']);
const NAME = 'cats';
const BIG = 10n;
const ROWS: { x: number }[] = [];
const AFTER_SPREAD = [...ROWS, { x: 1 }];
const HOLES = [, { x: 1 }];
function dynamicBase() {
  return { k: { v: 1 } };
}
const DYNAMIC = { ...dynamicBase() };
let current = { v: 1 };
const HOLDER = { current };

// Neighbours of the accepted forms that the build cannot prove: each one is located.
export class RejectedDto {
  @ApiProperty({ description: 'Options: ' + OPTIONS })
  options: string;

  @ApiProperty({ enum: [...ROLE_SET] })
  roles: string;

  @ApiProperty({ enum: [...NAME] })
  letters: string;

  @ApiProperty({ description: 'Big: ' + BIG })
  big: string;

  @ApiProperty({ example: REGEX.UK_POSTCODE.global })
  global: boolean;

  @ApiProperty({ example: EXAMPLES.DOM.RATES[1].code })
  missing: string;

  @ApiProperty({ example: AFTER_SPREAD[1].x })
  afterSpread: number;

  @ApiProperty({ example: HOLES[0]!.x })
  hole: number;

  @ApiProperty({ example: DYNAMIC.k.v })
  dynamic: number;

  @ApiProperty({ example: HOLDER.current.v })
  holder: number;
}
