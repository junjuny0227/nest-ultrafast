import { Column, Entity, JoinColumn, ManyToOne, PrimaryGeneratedColumn, type Relation } from 'typeorm';
import { Blog } from './blog.entity.js';

@Entity()
export class Article {
  @PrimaryGeneratedColumn()
  id: number;

  @Column({ type: 'uuid' })
  blogId: string;

  @ManyToOne(() => Blog, (blog) => blog.articles, { onDelete: 'CASCADE' })
  @JoinColumn({ name: 'blogId' })
  blog: Relation<Blog>;

  @Column()
  title: string;

  @Column({ unique: true })
  link: string;

  @Column({ type: 'timestamptz' })
  date: Date;

  @Column({ default: false })
  read: boolean;
}
