import { BadRequestException } from '@nestjs/common';
import { COUNTER, LIMITS, Level } from './constants';

export function clamp(n: number): number {
  return n < LIMITS.min ? LIMITS.min : n > LIMITS.max ? LIMITS.max : n;
}

export const label = (name: string, level: Level = Level.Mid) => `${name}:${level}`;

export function fib(n: number): number {
  return n < 2 ? n : fib(n - 1) + fib(n - 2);
}

export function bump(): number {
  COUNTER.hits += 1;
  return COUNTER.hits;
}

export function describe({ id, tags = [] }: { id: number; tags?: string[] }) {
  return `${id}/${tags.length}`;
}

export function positive(n: number): number {
  if (n <= 0) throw new BadRequestException(`${n} is not positive`);
  return n;
}

export async function shout(value: string): Promise<string> {
  await Promise.resolve();
  return `${value}!`;
}

export const twice = async (value: string) => {
  const once = await shout(value);
  return `${once}${once}`;
};

// A module-level value computed by a function at load.
export const TOP = clamp(99);
