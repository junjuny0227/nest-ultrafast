import { SetMetadata } from '@nestjs/common';
import { Reflector } from '@nestjs/core';

export const Roles = Reflector.createDecorator<string[]>();
export const Public = () => SetMetadata('isPublic', true);
export const Tags = (...tags: string[]) => SetMetadata('tags', tags);
export const Note = (note: string) => SetMetadata('note', note);
