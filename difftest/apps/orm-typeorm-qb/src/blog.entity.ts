import { Column, Entity, JoinColumn, ManyToOne, OneToMany, PrimaryGeneratedColumn, type Relation } from 'typeorm';
import { Article } from './article.entity.js';
import { Category } from './category.entity.js';

@Entity()
export class Blog {
  @PrimaryGeneratedColumn('uuid')
  id: string;

  @Column()
  title: string;

  @Column({ type: 'int', nullable: true })
  categoryId: number | null;

  @ManyToOne(() => Category, (category) => category.blogs, { nullable: true })
  @JoinColumn({ name: 'categoryId' })
  category: Relation<Category> | null;

  @OneToMany(() => Article, (article) => article.blog)
  articles: Article[];
}
