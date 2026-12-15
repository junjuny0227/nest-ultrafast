CREATE TABLE "author" (
  "id" SERIAL NOT NULL,
  "name" character varying NOT NULL,
  "email" character varying(100),
  "active" boolean NOT NULL DEFAULT true,
  "rank" integer NOT NULL DEFAULT 0,
  "createdAt" TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  CONSTRAINT "PK_author" PRIMARY KEY ("id")
);
CREATE TABLE "books" (
  "id" uuid NOT NULL DEFAULT gen_random_uuid(),
  "title" character varying NOT NULL,
  "price" numeric(8,2) NOT NULL,
  "copies" bigint NOT NULL,
  "meta" jsonb,
  "published" date,
  "rating" double precision,
  "author_id" integer NOT NULL REFERENCES "author" ("id"),
  "updatedAt" TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  CONSTRAINT "PK_books" PRIMARY KEY ("id")
);
CREATE TABLE "book_tag" (
  "code" character varying NOT NULL,
  "label" text NOT NULL,
  "weight" smallint,
  "ownerId" integer REFERENCES "author" ("id"),
  CONSTRAINT "PK_book_tag" PRIMARY KEY ("code")
);
INSERT INTO "author" ("name", "email", "active", "rank", "createdAt") VALUES
  ('Ada', 'ada@a.org', true, 5, '2024-01-02T03:04:05.678Z'),
  ('Brian', NULL, true, 2, '2024-02-03T04:05:06Z'),
  ('carol', 'carol@b.net', false, 9, '2024-03-04T05:06:07.1Z'),
  ('Dmitri', 'dm@b.io', true, 0, '2023-12-31T23:59:59.999Z'),
  ('Eve', NULL, false, 1, '2024-05-06T07:08:09Z');
INSERT INTO "books" ("id", "title", "price", "copies", "meta", "published", "rating", "author_id", "updatedAt") VALUES
  ('8f2d7a10-1c2b-4d5e-9f00-000000000001', 'Notes', 12.50, 9007199254740993, '{"z": 1, "a": [1, null]}', '1843-10-01', 4.5, 1, '2024-06-01T00:00:00Z'),
  ('8f2d7a10-1c2b-4d5e-9f00-000000000002', 'Engines', 3.10, 12, NULL, NULL, NULL, 1, '2024-06-02T00:00:00Z'),
  ('8f2d7a10-1c2b-4d5e-9f00-000000000003', 'C', 7, 400, '{"tags": ["x"]}', '1978-02-22', 3, 3, '2024-06-03T00:00:00Z'),
  ('8f2d7a10-1c2b-4d5e-9f00-000000000004', 'Unix', 10.00, 0, '"text"', '1984-01-01', NULL, 4, '2024-06-04T12:30:00Z');
INSERT INTO "book_tag" ("code", "label", "weight", "ownerId") VALUES
  ('cs', 'Computer science', 3, 1),
  ('hist', 'History', NULL, NULL),
  ('math', 'Mathematics', 1, 3),
  ('os', 'Operating systems', 1, NULL);
