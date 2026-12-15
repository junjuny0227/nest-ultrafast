import * as colors from '../cats/color.enum';

// Shapes of real apps' example constants: shorthands, spreads of object literals, arrays
// read by a literal index, an enum through a namespace import, regular expressions and
// strings joined with `+`.
const INDUSTRY = { CODE: '1908', NAME: 'Mining' };
const CORE = { BOND: { name: 'Bond', leadDays: { repayments: 5 } } };
const EXTRA = { EXPORT: { name: 'Export', leadDays: { repayments: 10 } } };

export const PRODUCT_CONFIG = { ...CORE, ...EXTRA };

export const EXAMPLES = {
  INDUSTRY,
  DOM: { PRODUCT_CONFIG, RATES: [{ code: 'EUR001', rate: 3.25 }] },
};

export const ENUMS = { COLOR: colors.Color };

export const UK_POSTCODE = /^[A-Z]{1,2}\d[A-Z\d]? ?\d[A-Z]{2}$/i;
export const REGEX = { UK_POSTCODE };

export const HELP = 'One of: owner, admin, viewer.';
export const ROLES = ['owner', 'admin'] as const;
export const MIME_TYPES: readonly string[] = ['application/json', 'text/plain'];
