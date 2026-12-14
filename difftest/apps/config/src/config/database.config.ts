import { registerAs } from '@nestjs/config';

export default registerAs('database', () => ({
  host: process.env.DATABASE_HOST ?? 'localhost',
  port: parseInt(process.env.DATABASE_PORT ?? '5432', 10),
  name: process.env.DATABASE_NAME,
  ssl: process.env.DATABASE_SSL === 'true',
  url: `postgres://${process.env.DATABASE_HOST}:${process.env.DATABASE_PORT}`,
}));
