import { Column, CreateDateColumn, Entity, JoinColumn, ManyToOne, PrimaryGeneratedColumn, type Relation, UpdateDateColumn } from 'typeorm';
import { Folder } from './folder.entity.js';

@Entity()
export class Note {
  @PrimaryGeneratedColumn()
  id: number;

  @Column()
  title: string;

  @Column({ type: 'text', nullable: true })
  body: string | null;

  @Column({ default: 0 })
  votes: number;

  @Column({ default: true })
  open: boolean;

  @Column({ type: 'numeric', precision: 8, scale: 2, nullable: true })
  price: string | null;

  @Column({ type: 'varchar', unique: true, nullable: true })
  slug: string | null;

  @Column({ name: 'folder_code', type: 'varchar', nullable: true })
  folderCode: string | null;

  @ManyToOne(() => Folder, (folder) => folder.notes, { nullable: true })
  @JoinColumn({ name: 'folder_code' })
  folder: Relation<Folder>;

  @Column({ type: 'jsonb', nullable: true })
  meta: Record<string, unknown> | null;

  @CreateDateColumn({ type: 'timestamptz' })
  createdAt: Date;

  @UpdateDateColumn({ type: 'timestamptz' })
  updatedAt: Date;
}
