import { Body, Controller, Get, Param, Post, Query } from '@nestjs/common';
import { Prisma } from '@prisma/client';
import { PrismaService } from './prisma.service.js';

type Credit = { id: string; credits: number };

@Controller('raw')
export class RawController {
  constructor(private readonly prisma: PrismaService) {}

  @Get('health')
  async health() {
    let db = 'up';
    try {
      await this.prisma.$queryRaw`SELECT 1`;
    } catch {
      db = 'down';
    }
    return { db };
  }

  @Get('types')
  async types() {
    return await this.prisma.$queryRaw`SELECT 7::int2 AS small, 42::int4 AS int, 1.25::float8 AS double, 0.5::float4 AS float, 12.500::numeric(10,3) AS price, 'x'::text AS text, 'pad'::char(5) AS fixed, 'v'::varchar(3) AS short, true AS yes, '{"b": 1, "a": [1, 2.5, null], "2": "two"}'::jsonb AS doc, '[1, 2]'::json AS list, '2025-02-03'::date AS day, '10:20:30.5'::time AS at, '04:05:06+02'::timetz AS attz, '2025-01-02 03:04:05.678'::timestamp(3) AS stamp, '2025-01-02 03:04:05.6+02'::timestamptz AS stamptz, 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'::uuid AS id, NULL AS nothing, '\\x0102ff'::bytea AS bytes`;
  }

  @Get('rows')
  async rows(@Query('min') min: string) {
    const rows = await this.prisma.$queryRaw<Credit[]>`SELECT "id", "credits" FROM "user" WHERE "credits" >= ${Number(min)} ORDER BY "id"`;
    return rows.map((row) => ({ ...row, label: `${row.id}:${row.credits}` }));
  }

  @Post('params')
  async params(@Body() body: { text: string; n: number; when: string; flag: boolean; doc: { a: number } }) {
    return await this.prisma.$queryRaw`SELECT ${body.text}::text AS text, ${body.n}::int AS n, ${body.n} AS untyped, ${new Date(body.when)}::timestamp(3) AS "when", ${body.flag}::boolean AS flag, ${null}::text AS nothing, ${body.doc}::jsonb AS doc`;
  }

  @Post('in')
  async inList(@Body() body: { ids: string[] }) {
    const users = await this.prisma.$queryRaw<{ id: string; email: string }[]>`SELECT "id", "email" FROM "user" WHERE "id" IN (${Prisma.join(body.ids)}) ORDER BY "id"`;
    return users;
  }

  @Post('compose')
  async compose(@Body() body: { ids: string[]; column: string }) {
    const where = Prisma.sql`WHERE "id" IN (${Prisma.join(body.ids, ', ', '', '')}) AND "credits" >= ${0}`;
    const query = Prisma.sql`SELECT ${Prisma.raw(`"${body.column}"`)} AS value FROM "user" ${where} ORDER BY "id"`;
    const rows = await this.prisma.$queryRaw(query);
    return { text: query.text, sql: query.sql, statement: query.statement, values: query.values, rows };
  }

  @Post('execute')
  async execute(@Body() body: { ids: string[]; by: number }) {
    const updated = await this.prisma.$executeRaw`UPDATE "user" SET "credits" = "credits" + ${body.by} WHERE "id" IN (${Prisma.join(body.ids)})`;
    const none = await this.prisma.$executeRaw`UPDATE "user" SET "credits" = 0 WHERE "id" = ${'nobody'}`;
    return { updated, none };
  }

  @Post('unsafe')
  async unsafe(@Body() body: { id: string; by: number }) {
    const changed = await this.prisma.$executeRawUnsafe('UPDATE "user" SET "credits" = "credits" + $1 WHERE "id" = $2', body.by, body.id);
    const rows = await this.prisma.$queryRawUnsafe('SELECT "id", "credits", "rating" FROM "user" WHERE "credits" > $1 ORDER BY "id"', 0);
    return { changed, rows };
  }

  @Post('returning')
  async returning(@Body() body: { seconds: number }) {
    return await this.prisma.$queryRaw<{ id: string; kind: string }[]>`
      UPDATE "notification"
      SET "read_at" = '2025-06-01 00:00:00'::timestamp + make_interval(secs => ${body.seconds})
      WHERE "id" IN (SELECT "id" FROM "notification" WHERE "read_at" IS NULL ORDER BY "id" LIMIT ${2})
      RETURNING "id", "kind", "read_at"`;
  }

  @Get('count')
  async count() {
    const [{ count }] = await this.prisma.$queryRaw<[{ count: number }]>`SELECT COUNT(*) AS count FROM "user"`;
    return { count };
  }

  @Get('count-int')
  async countInt() {
    const [{ count }] = await this.prisma.$queryRaw<[{ count: number }]>`SELECT COUNT(*)::int AS count FROM "user"`;
    return { count };
  }

  @Get('missing/:table')
  async missing(@Param('table') table: string) {
    try {
      return await this.prisma.$queryRawUnsafe(`SELECT * FROM "${table}"`);
    } catch (e) {
      if (e instanceof Prisma.PrismaClientKnownRequestError) {
        return { code: e.code, meta: e.meta };
      }
      throw e;
    }
  }

  @Post('duplicate')
  async duplicate() {
    try {
      return await this.prisma.$executeRaw`INSERT INTO "user" ("id", "email", "name", "updated_at") VALUES ('u1', 'x@example.com', 'X', now())`;
    } catch (e) {
      if (e instanceof Prisma.PrismaClientKnownRequestError) {
        return { name: e.name, code: e.code, meta: e.meta };
      }
      throw e;
    }
  }
}
