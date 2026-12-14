// The configuration `load` merges into the root: the port and the name the bootstrap
// reads with `getOrThrow()`. `NO_NAME` leaves the name out, so `getOrThrow()` throws.
export const configuration = () => ({
  app: {
    port: Number(process.env.PORT ?? 3000),
    name: process.env.NO_NAME ? undefined : 'config-app',
  },
});

export type Env = ReturnType<typeof configuration> & { BIND_HOST?: string; MODE?: string; PORT?: string };
