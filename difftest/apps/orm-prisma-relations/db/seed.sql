CREATE TYPE "Role" AS ENUM ('owner', 'admin', 'member');

CREATE TABLE "user" (
  "id" TEXT PRIMARY KEY,
  "name" TEXT NOT NULL,
  "email" TEXT NOT NULL UNIQUE,
  "image" TEXT,
  "created_at" TIMESTAMP(3) NOT NULL
);

CREATE TABLE "session" (
  "id" TEXT PRIMARY KEY,
  "user_id" TEXT NOT NULL REFERENCES "user"("id"),
  "user_agent" TEXT,
  "expires_at" TIMESTAMP(3) NOT NULL,
  "created_at" TIMESTAMP(3) NOT NULL
);

CREATE TABLE "organization" (
  "id" TEXT PRIMARY KEY,
  "name" TEXT NOT NULL,
  "slug" TEXT NOT NULL UNIQUE,
  "created_at" TIMESTAMP(3) NOT NULL
);

CREATE TABLE "member" (
  "id" TEXT PRIMARY KEY,
  "organization_id" TEXT NOT NULL REFERENCES "organization"("id"),
  "user_id" TEXT NOT NULL REFERENCES "user"("id"),
  "role" "Role" NOT NULL,
  "created_at" TIMESTAMP(3) NOT NULL,
  UNIQUE ("organization_id", "user_id")
);

CREATE TABLE "invitation" (
  "id" TEXT PRIMARY KEY,
  "organization_id" TEXT NOT NULL REFERENCES "organization"("id"),
  "email" TEXT NOT NULL,
  "role" "Role" NOT NULL,
  "status" TEXT NOT NULL,
  "inviter_id" TEXT REFERENCES "user"("id"),
  "expires_at" TIMESTAMP(3) NOT NULL,
  "created_at" TIMESTAMP(3) NOT NULL
);

CREATE TABLE "project" (
  "id" TEXT PRIMARY KEY,
  "name" TEXT NOT NULL,
  "organization_id" TEXT NOT NULL REFERENCES "organization"("id"),
  "key_version" INTEGER NOT NULL
);

CREATE TABLE "project_member" (
  "id" TEXT PRIMARY KEY,
  "project_id" TEXT NOT NULL REFERENCES "project"("id"),
  "user_id" TEXT NOT NULL REFERENCES "user"("id"),
  "role" "Role" NOT NULL,
  "encrypted_project_key" TEXT,
  "created_at" TIMESTAMP(3) NOT NULL,
  UNIQUE ("project_id", "user_id")
);

CREATE TABLE "board" (
  "id" SERIAL PRIMARY KEY,
  "title" TEXT NOT NULL,
  "project_id" TEXT NOT NULL REFERENCES "project"("id"),
  "revision" INTEGER NOT NULL,
  "payload_bytes" INTEGER NOT NULL,
  "is_public" BOOLEAN NOT NULL,
  "public_share_token" TEXT UNIQUE,
  "updated_at" TIMESTAMPTZ(3) NOT NULL
);

CREATE TABLE "board_file" (
  "id" SERIAL PRIMARY KEY,
  "board_id" INTEGER NOT NULL REFERENCES "board"("id"),
  "file_id" TEXT NOT NULL,
  "size" INTEGER NOT NULL,
  UNIQUE ("board_id", "file_id")
);

CREATE TABLE "ledger" (
  "id" INTEGER PRIMARY KEY,
  "label" TEXT NOT NULL,
  "amount" DECIMAL(20, 6) NOT NULL,
  "rate" DECIMAL(65, 30),
  "total" BIGINT NOT NULL,
  "serial" BIGINT,
  "payload" BYTEA
);

INSERT INTO "user" ("id", "name", "email", "image", "created_at") VALUES
  ('u1', 'Ada', 'ada@example.com', 'https://img/ada.png', '2024-01-01 10:00:00'),
  ('u2', 'Bob', 'bob@example.com', NULL, '2024-01-02 10:00:00'),
  ('u3', 'Cy', 'cy@example.com', NULL, '2024-01-03 10:00:00.5'),
  ('u4', 'ada', 'ada2@example.com', 'https://img/a2.png', '2024-01-04 10:00:00'),
  ('u5', 'Eve', 'eve@example.com', NULL, '2024-01-05 10:00:00');

INSERT INTO "session" ("id", "user_id", "user_agent", "expires_at", "created_at") VALUES
  ('s1', 'u1', 'Firefox', '2030-01-01 00:00:00', '2025-01-01 00:00:00'),
  ('s2', 'u1', NULL, '2030-02-01 00:00:00', '2025-02-01 00:00:00'),
  ('s3', 'u2', 'curl', '2030-03-01 00:00:00', '2025-03-01 00:00:00'),
  ('s4', 'u1', 'Safari', '2030-04-01 00:00:00', '2025-04-01 00:00:00');

INSERT INTO "organization" ("id", "name", "slug", "created_at") VALUES
  ('o1', 'Acme', 'acme', '2023-05-05 05:05:05'),
  ('o2', 'Globex', 'globex', '2023-06-06 06:06:06'),
  ('o3', 'Empty', 'empty', '2023-07-07 07:07:07');

INSERT INTO "member" ("id", "organization_id", "user_id", "role", "created_at") VALUES
  ('m1', 'o1', 'u1', 'owner', '2024-02-01 00:00:00'),
  ('m2', 'o1', 'u2', 'admin', '2024-02-02 00:00:00'),
  ('m3', 'o1', 'u3', 'member', '2024-02-03 00:00:00'),
  ('m4', 'o2', 'u2', 'owner', '2024-02-04 00:00:00'),
  ('m5', 'o2', 'u4', 'member', '2024-02-05 00:00:00'),
  ('m6', 'o1', 'u4', 'member', '2024-02-06 00:00:00');

INSERT INTO "invitation" ("id", "organization_id", "email", "role", "status", "inviter_id", "expires_at", "created_at") VALUES
  ('i1', 'o1', 'new@example.com', 'member', 'pending', 'u1', '2026-01-01 00:00:00', '2025-01-01 00:00:00'),
  ('i2', 'o1', 'old@example.com', 'admin', 'accepted', NULL, '2025-01-01 00:00:00', '2024-01-01 00:00:00'),
  ('i3', 'o2', 'x@example.com', 'member', 'pending', 'u2', '2026-06-01 00:00:00', '2025-06-01 00:00:00');

INSERT INTO "project" ("id", "name", "organization_id", "key_version") VALUES
  ('p1', 'Apollo', 'o1', 3),
  ('p2', 'Borealis', 'o1', 1),
  ('p3', 'Cygnus', 'o2', 2),
  ('p4', 'Draco', 'o2', 1);

INSERT INTO "project_member" ("id", "project_id", "user_id", "role", "encrypted_project_key", "created_at") VALUES
  ('pm1', 'p1', 'u1', 'owner', 'k-a', '2024-03-01 00:00:00'),
  ('pm2', 'p1', 'u2', 'member', NULL, '2024-03-02 00:00:00'),
  ('pm3', 'p2', 'u3', 'member', 'k-c', '2024-03-03 00:00:00'),
  ('pm4', 'p3', 'u2', 'owner', 'k-b', '2024-03-04 00:00:00'),
  ('pm5', 'p3', 'u4', 'admin', 'k-d', '2024-03-05 00:00:00'),
  ('pm6', 'p2', 'u1', 'admin', NULL, '2024-03-06 00:00:00');

INSERT INTO "board" ("title", "project_id", "revision", "payload_bytes", "is_public", "public_share_token", "updated_at") VALUES
  ('Roadmap', 'p1', 4, 1200, true, 'tok-1', '2025-01-01 00:00:00+00'),
  ('Sketches', 'p1', 1, 300, false, NULL, '2025-01-02 00:00:00+00'),
  ('Specs', 'p2', 7, 0, false, NULL, '2025-01-03 00:00:00+00'),
  ('Ideas', 'p3', 2, 900, true, 'tok-4', '2025-01-04 00:00:00+00'),
  ('Archive', 'p3', 0, 50, false, NULL, '2025-01-05 00:00:00+00');

INSERT INTO "board_file" ("board_id", "file_id", "size") VALUES
  (1, 'f-a', 100),
  (1, 'f-b', 250),
  (2, 'f-c', 40),
  (4, 'f-d', 700),
  (4, 'f-e', 1);

INSERT INTO "ledger" ("id", "label", "amount", "rate", "total", "serial", "payload") VALUES
  (1, 'plain', 12.5, 0.075, 42, NULL, '\x68656c6c6f'),
  (2, 'tiny', 0.000001, 0.00000001, 9007199254740993, 1, ''),
  (3, 'negative', -1234.567890, NULL, -7, -9223372036854775808, NULL),
  (4, 'huge', 99999999999999.999999, 123456789012345678901234567890.123456789, 0, 0, '\x00ff10'),
  (5, 'zero', 0, 0, 1, NULL, NULL);
