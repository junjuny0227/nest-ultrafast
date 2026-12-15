import * as colors from './color.enum';
import { PRODUCT_TYPES } from './products';

const INDUSTRY = { CODE: '1908', NAME: 'Mining' };
const CORE = { BIP: { name: 'Bond', leadDays: { repayments: 5 } } };
const EXTRA = { EXIP: { name: 'Export', leadDays: { repayments: 10 } } };

export const PRODUCT_CONFIG = { ...CORE, ...EXTRA };

export const EXAMPLES = {
  INDUSTRY,
  DOM: { PRODUCT_CONFIG, PRODUCT_TYPES, RATES: [{ code: 'EUR001', rate: 3.25 }] },
};

export const ENUMS = { COLOR: colors.Color };

export const UK_POSTCODE = /^[A-Z]{1,2}\d[A-Z\d]? ?\d[A-Z]{2}$/i;
export const REGEX = { UK_POSTCODE };

export const HELP = 'One of: red, green.';
export const ROLES = ['owner', 'admin'] as const;
export const MIME_TYPES: readonly string[] = ['audio/mpeg', 'audio/wav'];
