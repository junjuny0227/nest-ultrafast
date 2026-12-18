# Benchmarks

The benchmark compares real Nest on Node.js with the two builds of the same apps:
`nest-ultrafast build` (engine mode, the default) and `nest-ultrafast build --native`.
This page is for contributors running it. The results and what they do and do not show are
on the site's [benchmarks page](https://junjuny0227.github.io/nest-ultrafast/benchmarks.html);
the method, every table and the raw runs are in [bench/README.md](../bench/README.md).

```sh
cargo install oha --version 1.17.0 --locked               # the load generator, once
npm ci
node bench/run.mjs                                        # the db suite, about 15 minutes; --quick checks the harness
node bench/charts.mjs bench/results/<date>-<rev>-db.json  # one SVG chart per metric
```

- **`bench/run.mjs`** exports the committed revision with `git archive`, builds the CLI and
  the engine there in release mode, builds each app of the suite as Node, engine and native,
  checks that every route answers each build like Node, then measures startup, memory,
  size, load and build time. Suites live in `bench/config.json`: `db` (the default; Prisma
  and TypeORM difftest apps on an embedded PostgreSQL) and `http` (`--suite http`, the
  four apps without a database). Other options (`--quick`, `--apps`, `--repeats`, `--work`,
  `--out`): [bench/README.md](../bench/README.md#running-it).
- **`bench/charts.mjs`** turns one results file into
  `<name>-{startup,idle-rss,load-rss,size,throughput,latency}.svg`, the charts README and
  the site embed.
- **Results** go to `bench/results/<date>-<revision>[-db].json` (raw) and `.md` (tables).
  The current run is
  [2026-12-17-374c06a-db](../bench/results/2026-12-17-374c06a-db.md); the earlier run
  without a database is [2026-12-13-1f3fc26](../bench/results/2026-12-13-1f3fc26.md).
