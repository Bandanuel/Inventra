-- One installation owns one organization. Immutable location paths are constructed
-- from an existing parent, so new nodes cannot form cycles.
CREATE TABLE organization (
 id BIGINT PRIMARY KEY CHECK(id=1), name TEXT NOT NULL, profile TEXT NOT NULL,
 approval BIGINT NOT NULL DEFAULT 0, details TEXT NOT NULL DEFAULT '{}'
);
CREATE TABLE locations (
 id TEXT PRIMARY KEY, parent TEXT REFERENCES locations(id), name TEXT NOT NULL,
 kind TEXT NOT NULL, path TEXT UNIQUE NOT NULL, normal TEXT UNIQUE NOT NULL
);
CREATE TABLE employees (name TEXT PRIMARY KEY, normal TEXT UNIQUE NOT NULL);
CREATE TABLE categories (name TEXT PRIMARY KEY, normal TEXT UNIQUE NOT NULL);
CREATE TABLE users (
 id TEXT PRIMARY KEY, login TEXT UNIQUE NOT NULL, passhash TEXT NOT NULL, role TEXT NOT NULL,
 scope TEXT REFERENCES locations(id), extra TEXT NOT NULL, enabled BIGINT NOT NULL DEFAULT 1
);
CREATE TABLE sessions (digest TEXT PRIMARY KEY, uid TEXT NOT NULL REFERENCES users(id), expires BIGINT NOT NULL);
CREATE INDEX sessions_uid ON sessions(uid);
CREATE TABLE batches (id TEXT PRIMARY KEY, created TEXT NOT NULL, author TEXT NOT NULL REFERENCES users(id),
 label TEXT NOT NULL, undone BIGINT NOT NULL DEFAULT 0, n BIGINT NOT NULL DEFAULT 0);
CREATE TABLE documents (id TEXT PRIMARY KEY, batch TEXT NOT NULL REFERENCES batches(id), filename TEXT NOT NULL, digest TEXT NOT NULL, content BYTEA NOT NULL);
CREATE INDEX docs_hash ON documents(digest);
CREATE TABLE mappings (signature TEXT PRIMARY KEY, fields TEXT NOT NULL);
CREATE TABLE assets (
 id TEXT PRIMARY KEY, version BIGINT NOT NULL CHECK(version>0),
 name TEXT NOT NULL, number TEXT, serial TEXT NOT NULL, category TEXT REFERENCES categories(name),
 place TEXT REFERENCES locations(id), owner TEXT REFERENCES employees(name),
 qty BIGINT NOT NULL CHECK(qty>0), cost BIGINT CHECK(cost>=0),
 state TEXT NOT NULL, status TEXT NOT NULL, data TEXT NOT NULL, search TEXT NOT NULL,
 origin TEXT, active BIGINT NOT NULL DEFAULT 1
);
CREATE UNIQUE INDEX assets_number ON assets(number) WHERE active=1;
CREATE UNIQUE INDEX assets_origin ON assets(origin) WHERE active=1;
CREATE INDEX assets_place ON assets(place,active,name);
CREATE INDEX assets_name ON assets(active,name);
CREATE INDEX assets_serial ON assets(serial);
CREATE INDEX assets_owner ON assets(owner);
CREATE TABLE attachments (id TEXT PRIMARY KEY, asset TEXT REFERENCES assets(id), filename TEXT NOT NULL, content BYTEA NOT NULL);
CREATE TABLE events (
 id TEXT PRIMARY KEY, at TEXT NOT NULL, author TEXT NOT NULL REFERENCES users(id),
 action TEXT NOT NULL, asset TEXT REFERENCES assets(id), batch TEXT REFERENCES batches(id),
 old_data TEXT, new_data TEXT, reason TEXT NOT NULL
);
CREATE INDEX events_item ON events(asset, at);
CREATE INDEX events_batch ON events(batch);
CREATE INDEX events_time ON events(at);
CREATE TABLE receipts (id TEXT NOT NULL, uid TEXT NOT NULL REFERENCES users(id), response TEXT NOT NULL, PRIMARY KEY(id, uid));
CREATE TABLE transfers (id TEXT PRIMARY KEY, author TEXT NOT NULL REFERENCES users(id), created TEXT NOT NULL, status TEXT NOT NULL, payload TEXT NOT NULL);
CREATE TABLE audits (id TEXT PRIMARY KEY, author TEXT NOT NULL REFERENCES users(id), started TEXT NOT NULL, closed TEXT, path TEXT NOT NULL);
CREATE TABLE checks (audit TEXT NOT NULL REFERENCES audits(id), asset TEXT NOT NULL, snapshot TEXT NOT NULL, result TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', revision BIGINT NOT NULL DEFAULT 0, PRIMARY KEY(audit,asset));
