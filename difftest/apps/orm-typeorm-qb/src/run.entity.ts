import { Column, Entity, PrimaryGeneratedColumn } from 'typeorm';

@Entity('runs')
export class RunEntity {
  @PrimaryGeneratedColumn()
  id: number;

  @Column({ name: 'scrape_id' })
  scrapeId: string;

  @Column({ type: 'timestamptz' })
  startTime: Date;
}
