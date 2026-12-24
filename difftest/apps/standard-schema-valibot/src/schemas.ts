import * as v from 'valibot';

const Role = v.object({ id: v.number(), name: v.string() });

export const User = v.object({
  id: v.number(),
  firstName: v.string(),
  lastName: v.string(),
  role: Role,
});

export const UserOut = v.pipe(
  User,
  v.transform((input) => ({
    id: input.id,
    fullName: `${input.firstName} ${input.lastName}`,
    role: input.role.name,
    initials: input.firstName.charAt(0) + input.lastName.charAt(0),
  })),
);

export const Upper = v.pipe(
  v.object({ name: v.string() }),
  v.transform((input) => ({ name: input.name.toUpperCase(), length: input.name.length })),
  v.transform((input) => ({ ...input, twice: input.length * 2 })),
);

export const Fallback = v.object({ ok: v.number() });

export const Pair = v.object({ '0': v.string(), '1': v.number() });
