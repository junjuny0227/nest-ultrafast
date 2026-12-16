-- The tables `prisma migrate` creates for prisma/schema.prisma, and their rows.
CREATE TABLE "organization" (
  "id" TEXT NOT NULL,
  "name" TEXT NOT NULL,
  "slug" TEXT NOT NULL,
  "key_version" INTEGER NOT NULL DEFAULT 1,
  CONSTRAINT "organization_pkey" PRIMARY KEY ("id")
);
CREATE UNIQUE INDEX "organization_slug_key" ON "organization"("slug");

CREATE TABLE "member" (
  "id" TEXT NOT NULL,
  "organization_id" TEXT NOT NULL,
  "user_id" TEXT NOT NULL,
  "role" TEXT NOT NULL,
  CONSTRAINT "member_pkey" PRIMARY KEY ("id")
);
CREATE UNIQUE INDEX "member_organization_id_user_id_key" ON "member"("organization_id", "user_id");

CREATE TABLE "project" (
  "id" TEXT NOT NULL,
  "name" TEXT NOT NULL,
  "revision" INTEGER NOT NULL DEFAULT 0,
  "organization_id" TEXT NOT NULL,
  CONSTRAINT "project_pkey" PRIMARY KEY ("id")
);

CREATE TABLE "audit" (
  "id" SERIAL NOT NULL,
  "message" TEXT NOT NULL,
  CONSTRAINT "audit_pkey" PRIMARY KEY ("id")
);

ALTER TABLE "member" ADD CONSTRAINT "member_organization_id_fkey" FOREIGN KEY ("organization_id") REFERENCES "organization"("id") ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE "project" ADD CONSTRAINT "project_organization_id_fkey" FOREIGN KEY ("organization_id") REFERENCES "organization"("id") ON DELETE CASCADE ON UPDATE CASCADE;

INSERT INTO "organization" ("id", "name", "slug", "key_version") VALUES
  ('o1', 'Acme', 'acme', 1),
  ('o2', 'Globex', 'globex', 3);
INSERT INTO "member" ("id", "organization_id", "user_id", "role") VALUES
  ('m1', 'o1', 'ada', 'owner'),
  ('m2', 'o1', 'bob', 'admin'),
  ('m3', 'o2', 'ada', 'member'),
  ('m4', 'o2', 'cy', 'owner');
INSERT INTO "project" ("id", "name", "revision", "organization_id") VALUES
  ('p1', 'Rocket', 4, 'o1'),
  ('p2', 'Anvil', 0, 'o1'),
  ('p3', 'Laser', 2, 'o2');
