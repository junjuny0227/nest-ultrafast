CREATE TYPE "Role" AS ENUM ('USER', 'admin', 'GUEST');

CREATE TABLE "users" (
  "id" SERIAL PRIMARY KEY,
  "email" TEXT NOT NULL UNIQUE,
  "name" TEXT,
  "role" "Role" NOT NULL DEFAULT 'USER',
  "score" DOUBLE PRECISION NOT NULL,
  "level" INTEGER NOT NULL,
  "active" BOOLEAN NOT NULL,
  "created_at" TIMESTAMP(3) NOT NULL,
  "profile" JSONB
);

CREATE TABLE "posts" (
  "id" SERIAL PRIMARY KEY,
  "title" TEXT NOT NULL,
  "published" BOOLEAN NOT NULL DEFAULT false,
  "views" INTEGER NOT NULL DEFAULT 0,
  "author_id" INTEGER NOT NULL REFERENCES "users"("id"),
  "posted_at" TIMESTAMPTZ(3)
);

INSERT INTO "users" ("email", "name", "role", "score", "level", "active", "created_at", "profile") VALUES
  ('ada@example.com', 'Ada Lovelace', 'admin', 9.5, 3, true, '2024-01-02 03:04:05.678', '{"lang": "en", "tags": ["math", "engines"], "n": 1.5}'),
  ('bob@example.com', 'bob', 'USER', 4.25, 1, false, '2024-02-29 23:59:59', NULL),
  ('cy@example.com', NULL, 'GUEST', -1, 0, true, '1999-12-31 00:00:00.001', 'null'),
  ('dee@example.com', 'Dee O''Brien', 'USER', 7, 2, true, '2024-06-15 12:00:00', '[1, "two", {"three": 3}]'),
  ('eve@example.com', 'EVE', 'admin', 0.1, 5, false, '2025-12-31 23:59:59.999', '"text"');

INSERT INTO "posts" ("title", "published", "views", "author_id", "posted_at") VALUES
  ('Notes on the Analytical Engine', true, 120, 1, '2024-01-03 10:00:00+00'),
  ('Draft: on Bernoulli numbers', false, 0, 1, NULL),
  ('Hello, world', true, 7, 2, '2024-03-01 08:30:00.5+02'),
  ('100% pure', true, 33, 4, '2024-06-16 00:00:00+00'),
  ('under_score and back\\slash', false, 2, 5, '2025-01-01 00:00:00+00');
