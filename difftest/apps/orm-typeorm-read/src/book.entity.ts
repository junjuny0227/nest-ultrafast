import { Column, Entity, JoinColumn, ManyToOne, PrimaryGeneratedColumn, type Relation, UpdateDateColumn } from 'typeorm';
import { Author } from './author.entity.js';

@Entity('books')
export class Book {
  @PrimaryGeneratedColumn('uuid')
  id: string;

  @Column()
  title: string;

  @Column({ type: 'numeric', precision: 8, scale: 2 })
  price: string;

  @Column({ type: 'bigint' })
  copies: string;

  @Column({ type: 'jsonb', nullable: true })
  meta: Record<string, unknown> | null;

  @Column({ type: 'date', nullable: true })
  published: string | null;

  @Column({ type: 'double precision', nullable: true })
  rating: number | null;

  @Column({ name: 'author_id' })
  authorId: number;

  @ManyToOne(() => Author, (author) => author.books)
  @JoinColumn({ name: 'author_id' })
  author: Relation<Author>;

  @UpdateDateColumn({ type: 'timestamptz' })
  updatedAt: Date;
}
