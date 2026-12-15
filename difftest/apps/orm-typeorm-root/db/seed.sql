CREATE TABLE note (
  id serial PRIMARY KEY,
  body text NOT NULL
);
INSERT INTO note (body) VALUES ('first'), ('second');
