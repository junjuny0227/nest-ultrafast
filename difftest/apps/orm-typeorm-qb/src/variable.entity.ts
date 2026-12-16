import { Column, Entity, PrimaryGeneratedColumn } from 'typeorm';

@Entity('variables')
export class VariableEntity {
  @PrimaryGeneratedColumn()
  id: number;

  @Column()
  name: string;

  @Column({ type: 'varchar', default: 'global' })
  scope: string;

  @Column({ type: 'varchar', nullable: true })
  workflowId: string | null;

  @Column({ name: 'secret_id', type: 'varchar', nullable: true })
  secretId: string | null;
}
