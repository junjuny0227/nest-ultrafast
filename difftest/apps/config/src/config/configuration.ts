// A plain `load` factory: merged into the root of the configuration.
export default () => ({
  appName: process.env.APP_NAME ?? 'unnamed',
  features: {
    search: process.env.FEATURE_SEARCH === 'on',
    limit: Number(process.env.LIMIT ?? 10),
  },
  shared: process.env.SHARED,
  list: [process.env.NUM, 'two'],
  nothing: null,
});
