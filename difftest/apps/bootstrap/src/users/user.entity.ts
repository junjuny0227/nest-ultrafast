import { Exclude, Expose, Transform } from 'class-transformer';
import { RoleEntity } from './role.entity';

export class UserEntity {
  id: number;
  firstName: string;
  lastName: string;

  @Exclude()
  password: string;

  @Expose()
  get fullName(): string {
    return `${this.firstName} ${this.lastName}`;
  }

  @Transform(({ value }) => value.name)
  role: RoleEntity;

  @Transform(({ value, key, obj }) => `${key}:${value}:${obj.id}`)
  @Transform(({ value }) => (value === undefined ? 'none' : value), { toPlainOnly: true })
  nickname?: string;

  @Transform(({ value }) => 'only when deserializing', { toClassOnly: true })
  @Exclude({ toClassOnly: true })
  tags: string[] = [];

  constructor(partial: Partial<UserEntity>) {
    Object.assign(this, partial);
  }
}
