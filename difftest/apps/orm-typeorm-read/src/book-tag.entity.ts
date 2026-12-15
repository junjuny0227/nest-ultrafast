import { Column, Entity, ManyToOne, PrimaryColumn } from 'typeorm';
import { Author } from './author.entity.js';

@Entity()
export class BookTag {
  @PrimaryColumn()
  code: string;

  @Column({ type: 'text' })
  label: string;

  @Column({ type: 'smallint', nullable: true })
  weight: number | null;

  @ManyToOne(() => Author, { nullable: true })
  owner: Author | null;
}
