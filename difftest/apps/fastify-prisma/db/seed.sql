CREATE TABLE "item" (
  "id" SERIAL NOT NULL,
  "name" TEXT NOT NULL,
  "count" INTEGER NOT NULL DEFAULT 0,
  "slug" TEXT,
  CONSTRAINT "item_pkey" PRIMARY KEY ("id")
);
CREATE UNIQUE INDEX "item_slug_key" ON "item"("slug");
INSERT INTO "item" ("name", "count", "slug") VALUES ('first', 1, 'a'), ('second', 2, NULL), ('third', 0, 'c');
