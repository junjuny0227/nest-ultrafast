import { Column, Entity, PrimaryGeneratedColumn } from 'typeorm';

@Entity()
export class Item {
  @PrimaryGeneratedColumn()
  id: number;

  @Column({ type: 'text' })
  name: string;

  @Column({ default: 0 })
  count: number;

  @Column({ type: 'text', unique: true, nullable: true })
  slug: string | null;
}
