CREATE TABLE "category" (
  "id" SERIAL NOT NULL,
  "name" character varying NOT NULL,
  CONSTRAINT "PK_category" PRIMARY KEY ("id")
);
CREATE TABLE "blog" (
  "id" uuid NOT NULL DEFAULT gen_random_uuid(),
  "title" character varying NOT NULL,
  "categoryId" integer REFERENCES "category" ("id"),
  CONSTRAINT "PK_blog" PRIMARY KEY ("id")
);
CREATE TABLE "article" (
  "id" SERIAL NOT NULL,
  "blogId" uuid NOT NULL REFERENCES "blog" ("id") ON DELETE CASCADE,
  "title" character varying NOT NULL,
  "link" character varying NOT NULL,
  "date" TIMESTAMP WITH TIME ZONE NOT NULL,
  "read" boolean NOT NULL DEFAULT false,
  CONSTRAINT "UQ_article_link" UNIQUE ("link"),
  CONSTRAINT "PK_article" PRIMARY KEY ("id")
);
CREATE TABLE "variables" (
  "id" SERIAL NOT NULL,
  "name" character varying NOT NULL,
  "scope" character varying NOT NULL DEFAULT 'global',
  "workflowId" character varying,
  "secret_id" character varying,
  CONSTRAINT "PK_variables" PRIMARY KEY ("id")
);
CREATE TABLE "runs" (
  "id" SERIAL NOT NULL,
  "scrape_id" character varying NOT NULL,
  "startTime" TIMESTAMP WITH TIME ZONE NOT NULL,
  CONSTRAINT "PK_runs" PRIMARY KEY ("id")
);
CREATE TABLE "app_user" (
  "id" uuid NOT NULL,
  "email" character varying NOT NULL,
  "refreshTokenHash" character varying,
  "mfaSecret" text,
  "mfaEnabled" boolean NOT NULL DEFAULT false,
  "updatedAt" TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  CONSTRAINT "PK_app_user" PRIMARY KEY ("id")
);
INSERT INTO "category" ("name") VALUES ('Tech'), ('Art'), ('Empty');
INSERT INTO "blog" ("id", "title", "categoryId") VALUES
  ('0b000000-0000-4000-8000-000000000001', 'Rust weekly', 1),
  ('0b000000-0000-4000-8000-000000000002', 'Paint', 2),
  ('0b000000-0000-4000-8000-000000000003', 'Nest notes', 1),
  ('0b000000-0000-4000-8000-000000000004', 'Uncategorized', NULL);
INSERT INTO "article" ("blogId", "title", "link", "date", "read") VALUES
  ('0b000000-0000-4000-8000-000000000001', 'Ownership', 'https://r.example/1', '2024-03-01T10:00:00Z', true),
  ('0b000000-0000-4000-8000-000000000001', 'Lifetimes', 'https://r.example/2', '2024-03-05T10:00:00Z', false),
  ('0b000000-0000-4000-8000-000000000002', 'Oils', 'https://p.example/1', '2024-03-03T08:30:00Z', false),
  ('0b000000-0000-4000-8000-000000000003', 'Modules', 'https://n.example/1', '2024-03-05T10:00:00Z', false),
  ('0b000000-0000-4000-8000-000000000003', 'Guards', 'https://n.example/2', '2024-02-20T00:00:00Z', true),
  ('0b000000-0000-4000-8000-000000000004', 'Misc', 'https://u.example/1', '2024-01-01T00:00:00Z', false);
INSERT INTO "variables" ("name", "scope", "workflowId", "secret_id") VALUES
  ('API_URL', 'global', NULL, NULL),
  ('TOKEN', 'workflow', 'wf-1', 's-1'),
  ('TOKEN', 'workflow', 'wf-2', 's-1'),
  ('PASSWORD', 'workflow', 'wf-1', 's-2'),
  ('REGION', 'global', NULL, NULL),
  ('LIMIT', 'workflow', 'wf-2', NULL);
INSERT INTO "runs" ("scrape_id", "startTime") VALUES
  ('alpha', '2024-01-01T00:00:00Z'),
  ('beta', '2024-02-01T00:00:00Z'),
  ('alpha', '2024-03-01T00:00:00Z'),
  ('gamma', '2024-04-01T12:00:00Z'),
  ('beta', '2024-05-01T00:00:00Z');
INSERT INTO "app_user" ("id", "email", "refreshTokenHash", "mfaSecret", "mfaEnabled", "updatedAt") VALUES
  ('a0000000-0000-4000-8000-000000000001', 'ada@example.org', NULL, NULL, false, '2024-01-01T00:00:00Z'),
  ('a0000000-0000-4000-8000-000000000002', 'bob@example.org', 'old', 'secret', true, '2024-01-02T00:00:00Z');
