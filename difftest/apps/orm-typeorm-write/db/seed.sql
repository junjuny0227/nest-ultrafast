CREATE TABLE "folder" (
  "code" character varying NOT NULL,
  "name" character varying NOT NULL,
  "position" integer NOT NULL DEFAULT 0,
  CONSTRAINT "PK_folder" PRIMARY KEY ("code")
);
CREATE TABLE "note" (
  "id" SERIAL NOT NULL,
  "title" character varying NOT NULL,
  "body" text,
  "votes" integer NOT NULL DEFAULT 0,
  "open" boolean NOT NULL DEFAULT true,
  "price" numeric(8,2),
  "slug" character varying,
  "folder_code" character varying REFERENCES "folder" ("code"),
  "meta" jsonb,
  "createdAt" TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  "updatedAt" TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  CONSTRAINT "UQ_note_slug" UNIQUE ("slug"),
  CONSTRAINT "PK_note" PRIMARY KEY ("id")
);
INSERT INTO "folder" ("code", "name", "position") VALUES ('inbox', 'Inbox', 0), ('work', 'Work', 1);
INSERT INTO "note" ("title", "body", "votes", "open", "price", "slug", "folder_code", "meta", "createdAt", "updatedAt") VALUES
  ('First', 'hello', 0, true, 1.50, 'first', 'inbox', '{"b": 1, "a": [1, 2]}', '2024-01-02T03:04:05.678Z', '2024-01-02T03:04:05.678Z'),
  ('Second', NULL, 3, true, NULL, NULL, NULL, NULL, '2024-02-03T04:05:06Z', '2024-02-03T04:05:06Z'),
  ('Third', 'x', 0, false, 10, 'third', 'work', NULL, '2024-03-04T05:06:07Z', '2024-03-04T05:06:07Z');
