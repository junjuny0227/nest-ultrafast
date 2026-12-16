import { MigrationInterface, QueryRunner } from 'typeorm';

export class AddPrice1700000000001 implements MigrationInterface {
  name = 'AddPrice1700000000001';

  public async up(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(`ALTER TABLE "item" ADD "price" numeric(8,2)`);
    await queryRunner.query('UPDATE "item" SET "price" = 1.5');
  }

  public async down(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(`ALTER TABLE "item" DROP COLUMN "price"`);
  }
}
