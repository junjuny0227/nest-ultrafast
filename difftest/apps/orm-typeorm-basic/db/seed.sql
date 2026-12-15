CREATE TABLE item (
  id serial PRIMARY KEY,
  name text NOT NULL UNIQUE,
  price numeric(10, 2),
  qty integer NOT NULL DEFAULT 0,
  active boolean NOT NULL DEFAULT true,
  tags text[],
  meta jsonb,
  created timestamptz
);
INSERT INTO item (name, price, qty, tags, meta, created) VALUES
  ('apple', 1.25, 10, ARRAY['fruit', 'red'], '{"origin": "KR", "grade": 1}', '2024-01-02 03:04:05.678+00'),
  ('bread', 3.50, 0, ARRAY['bakery'], '{"sliced": true}', '2024-02-29 23:59:59+09'),
  ('cheese', NULL, 4, NULL, NULL, NULL);
