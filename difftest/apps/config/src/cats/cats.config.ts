import { registerAs } from '@nestjs/config';

export const catsConfig = registerAs('cats', () => ({
  limit: parseInt(process.env.CATS_LIMIT || '3'),
  greeting: process.env.CATS_GREETING || 'meow',
}));
