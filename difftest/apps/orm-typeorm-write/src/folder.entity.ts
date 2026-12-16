import { Column, Entity, OneToMany, PrimaryColumn } from 'typeorm';
import { Note } from './note.entity.js';

@Entity()
export class Folder {
  @PrimaryColumn()
  code: string;

  @Column()
  name: string;

  @Column({ type: 'int', default: 0 })
  position: number;

  @OneToMany(() => Note, (note) => note.folder)
  notes: Note[];
}
