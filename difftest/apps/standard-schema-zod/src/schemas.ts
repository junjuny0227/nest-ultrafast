import { z } from 'zod';

export const Nested = z.object({ id: z.number().int().min(1), note: z.string().max(3).nullable() });

export const Item = z.object({
  name: z.string().min(2).max(5),
  price: z.number().min(0).max(100),
  tags: z.array(z.string().min(1)).min(1).max(2).optional(),
  kind: z.enum(['a', 'b']),
  flag: z.boolean().nullable(),
  version: z.literal(2).optional(),
  nested: Nested.optional(),
  '0': z.string().optional(),
});

export type ItemDto = z.infer<typeof Item>;

export const Id = z.string().min(3).max(6);

export const Search = z.object({ q: z.string().min(1), page: z.string().max(2).optional() });

export const Many = z.array(z.object({ n: z.number() })).max(3);

export const Out = z.object({ id: z.number(), name: z.string() });

export const Short = z.object({ id: z.number() });
