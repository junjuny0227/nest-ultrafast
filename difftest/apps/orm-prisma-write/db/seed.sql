-- The tables `prisma migrate` creates for prisma/schema.prisma, and their rows.
CREATE TABLE "user" (
  "id" TEXT NOT NULL,
  "email" TEXT NOT NULL,
  "name" TEXT NOT NULL,
  "credits" INTEGER NOT NULL DEFAULT 0,
  "rating" DOUBLE PRECISION NOT NULL DEFAULT 1,
  "created_at" TIMESTAMP(3) NOT NULL DEFAULT CURRENT_TIMESTAMP,
  "updated_at" TIMESTAMP(3) NOT NULL,
  CONSTRAINT "user_pkey" PRIMARY KEY ("id")
);
CREATE UNIQUE INDEX "user_email_key" ON "user"("email");

CREATE TABLE "profile" (
  "id" TEXT NOT NULL,
  "bio" TEXT NOT NULL,
  "user_id" TEXT NOT NULL,
  CONSTRAINT "profile_pkey" PRIMARY KEY ("id")
);
CREATE UNIQUE INDEX "profile_user_id_key" ON "profile"("user_id");

CREATE TABLE "post" (
  "id" TEXT NOT NULL,
  "title" TEXT NOT NULL,
  "views" INTEGER NOT NULL DEFAULT 0,
  "published" BOOLEAN NOT NULL DEFAULT false,
  "author_id" TEXT,
  "created_at" TIMESTAMP(3) NOT NULL DEFAULT CURRENT_TIMESTAMP,
  CONSTRAINT "post_pkey" PRIMARY KEY ("id")
);

CREATE TABLE "tag" (
  "id" SERIAL NOT NULL,
  "name" TEXT NOT NULL,
  CONSTRAINT "tag_pkey" PRIMARY KEY ("id")
);
CREATE UNIQUE INDEX "tag_name_key" ON "tag"("name");

CREATE TABLE "board_file" (
  "board_id" TEXT NOT NULL,
  "file_id" TEXT NOT NULL,
  "key_version" INTEGER NOT NULL,
  "size" INTEGER NOT NULL,
  CONSTRAINT "board_file_pkey" PRIMARY KEY ("board_id","file_id")
);

CREATE TABLE "notification" (
  "id" TEXT NOT NULL,
  "user_id" TEXT NOT NULL,
  "kind" TEXT NOT NULL,
  "read_at" TIMESTAMP(3),
  "created_at" TIMESTAMP(3) NOT NULL DEFAULT CURRENT_TIMESTAMP,
  CONSTRAINT "notification_pkey" PRIMARY KEY ("id")
);

CREATE TABLE "_PostToTag" (
  "A" TEXT NOT NULL,
  "B" INTEGER NOT NULL,
  CONSTRAINT "_PostToTag_AB_pkey" PRIMARY KEY ("A","B")
);
CREATE INDEX "_PostToTag_B_index" ON "_PostToTag"("B");

ALTER TABLE "profile" ADD CONSTRAINT "profile_user_id_fkey" FOREIGN KEY ("user_id") REFERENCES "user"("id") ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE "post" ADD CONSTRAINT "post_author_id_fkey" FOREIGN KEY ("author_id") REFERENCES "user"("id") ON DELETE SET NULL ON UPDATE CASCADE;
ALTER TABLE "notification" ADD CONSTRAINT "notification_user_id_fkey" FOREIGN KEY ("user_id") REFERENCES "user"("id") ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE "_PostToTag" ADD CONSTRAINT "_PostToTag_A_fkey" FOREIGN KEY ("A") REFERENCES "post"("id") ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE "_PostToTag" ADD CONSTRAINT "_PostToTag_B_fkey" FOREIGN KEY ("B") REFERENCES "tag"("id") ON DELETE CASCADE ON UPDATE CASCADE;

INSERT INTO "user" ("id", "email", "name", "credits", "rating", "created_at", "updated_at") VALUES
  ('u1', 'ada@example.com', 'Ada', 10, 1.5, '2025-01-01 10:00:00', '2025-01-01 10:00:00'),
  ('u2', 'grace@example.com', 'Grace', 0, 2, '2025-01-02 10:00:00', '2025-01-02 10:00:00'),
  ('u3', 'linus@example.com', 'Linus', 3, 0.5, '2025-01-03 10:00:00', '2025-01-03 10:00:00');
INSERT INTO "profile" ("id", "bio", "user_id") VALUES ('pr1', 'Analyst', 'u1');
INSERT INTO "post" ("id", "title", "views", "published", "author_id", "created_at") VALUES
  ('p1', 'Notes', 5, true, 'u1', '2025-02-01 09:00:00'),
  ('p2', 'Drafts', 0, false, 'u1', '2025-02-02 09:00:00'),
  ('p3', 'Compilers', 12, true, 'u2', '2025-02-03 09:00:00');
INSERT INTO "tag" ("name") VALUES ('math'), ('history'), ('systems');
INSERT INTO "_PostToTag" ("A", "B") VALUES ('p1', 1), ('p1', 2), ('p3', 3);
INSERT INTO "board_file" ("board_id", "file_id", "key_version", "size") VALUES ('b1', 'f1', 1, 100);
INSERT INTO "notification" ("id", "user_id", "kind", "read_at", "created_at") VALUES
  ('n1', 'u1', 'invite', NULL, '2025-03-01 08:00:00'),
  ('n2', 'u1', 'mention', NULL, '2025-03-02 08:00:00'),
  ('n3', 'u1', 'mention', '2025-03-03 08:00:00', '2025-03-03 08:00:00'),
  ('n4', 'u2', 'invite', NULL, '2025-03-04 08:00:00');
