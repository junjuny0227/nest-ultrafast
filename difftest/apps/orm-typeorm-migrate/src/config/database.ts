import { join } from 'node:path';
import type { DataSourceOptions } from 'typeorm';
import { Init1700000000000 } from '../init.migration';
import { Item } from '../item.entity';

// pwa-rss-reader's form: options from a helper, migrations from a glob next to the compiled file.
export function databaseOptions(url: string): DataSourceOptions {
  return {
    type: 'postgres',
    url,
    entities: [Item],
    migrations: [Init1700000000000, join(__dirname, '../migrations/*.js')],
    synchronize: false,
    migrationsRun: true,
  };
}
