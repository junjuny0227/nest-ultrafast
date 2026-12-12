import { Expose } from 'class-transformer';

export class RoleEntity {
  id: number;
  name: string;

  @Expose()
  get label(): string {
    return `role ${this.name}`;
  }

  constructor(partial: Partial<RoleEntity>) {
    Object.assign(this, partial);
  }
}
