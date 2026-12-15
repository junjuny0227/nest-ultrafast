import { Controller, Get } from '@nestjs/common';
import { DataSource } from 'typeorm';

@Controller('types')
export class TypesController {
  constructor(private readonly dataSource: DataSource) {}

  @Get('numbers')
  numbers() {
    return this.dataSource.query(
      "SELECT 1::int2 AS a, 2147483647::int4 AS b, 9007199254740993::int8 AS c, 12.50::numeric AS d, 1.5::float4 AS e, 'NaN'::float8 AS f, 0.1::float8 AS g, 26::oid AS h, -0.0::float8 AS i",
    );
  }

  @Get('text')
  text() {
    return this.dataSource.query(
      "SELECT 'x'::text AS a, 'c'::char(3) AS b, 'v'::varchar(4) AS c, 'a1b2c3d4-0000-4000-8000-000000000001'::uuid AS d, true AS e, false AS f, null::int4 AS g, '' AS h, 'é ✓'::text AS i",
    );
  }

  @Get('dates')
  dates() {
    return this.dataSource.query(
      "SELECT '2024-02-29'::date AS a, '2024-02-29 13:14:15.123456'::timestamp AS b, '2024-02-29 13:14:15.1+02'::timestamptz AS c, 'infinity'::timestamptz AS d, '-infinity'::timestamp AS e, '1999-12-31 23:59:59'::timestamptz AS f, '0001-01-01 00:00:00'::timestamptz AS g",
    );
  }

  @Get('json')
  json() {
    return this.dataSource.query(
      "SELECT '{\"z\":1,\"a\":[2,{\"b\":null}]}'::jsonb AS a, '{\"z\":1,\"a\":2}'::json AS b, '\"s\"'::jsonb AS c, 'null'::jsonb AS d, '\\xdeadbeef'::bytea AS e, ''::bytea AS f",
    );
  }

  @Get('arrays')
  arrays() {
    return this.dataSource.query(
      "SELECT ARRAY[1, null, 3]::int4[] AS a, ARRAY['b,c', '\"q\"', null, 'NULL', '']::text[] AS b, ARRAY[1.5, 2]::numeric[] AS c, '{}'::int4[] AS d, ARRAY[9007199254740993]::int8[] AS e, ARRAY[true, false]::bool[] AS f, '{{1,2},{3,4}}'::int4[] AS g, ARRAY['2024-01-02 03:04:05+00']::timestamptz[] AS h, ARRAY['{\"k\":1}']::jsonb[] AS i, ARRAY[1.25]::float8[] AS j",
    );
  }

  @Get('columns')
  columns() {
    return this.dataSource.query('SELECT 1 AS dup, 2 AS dup, 3 AS "10", 4 AS b, 5 AS "2"');
  }

  @Get('params')
  params() {
    return this.dataSource.query(
      'SELECT $1::text AS a, $2::text AS b, $3::text AS c, $4::text AS d, $5::text AS e, $6::text AS f, $7::text AS g, $8::text AS h, $9::text AS i',
      [null, undefined, true, 1.5, [1, 'a', null, [2, 'b,"c']], { k: [1, 'x'], n: null }, new Date(Date.UTC(2024, 1, 29, 13, 14, 15, 123)), 1e21, -0],
    );
  }

  @Get('multi')
  multi() {
    return this.dataSource.query('SELECT 1 AS one; SELECT 2 AS two');
  }

  @Get('empty-params')
  emptyParams() {
    return this.dataSource.query('SELECT 1 AS one', []);
  }

  @Get('command')
  command() {
    return this.dataSource.query('SET search_path TO public');
  }
}
