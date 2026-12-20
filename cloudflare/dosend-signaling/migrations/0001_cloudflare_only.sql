PRAGMA foreign_keys = ON;

CREATE TABLE devices (
  uid TEXT PRIMARY KEY,
  public_key TEXT NOT NULL,
  key_hash TEXT NOT NULL UNIQUE,
  certificate_fingerprint TEXT NOT NULL UNIQUE,
  device_id TEXT NOT NULL UNIQUE,
  display_name TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE auth_sessions (
  token_hash TEXT PRIMARY KEY,
  device_uid TEXT NOT NULL REFERENCES devices(uid) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL,
  revoked_at INTEGER
);
CREATE INDEX auth_sessions_device_expiry ON auth_sessions(device_uid, expires_at);

CREATE TABLE friend_requests (
  id TEXT PRIMARY KEY,
  requester_uid TEXT NOT NULL REFERENCES devices(uid) ON DELETE CASCADE,
  recipient_uid TEXT NOT NULL REFERENCES devices(uid) ON DELETE CASCADE,
  state TEXT NOT NULL CHECK (state IN ('pending', 'accepted', 'rejected', 'cancelled')),
  created_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL,
  CHECK (requester_uid <> recipient_uid)
);
CREATE INDEX friend_requests_incoming ON friend_requests(recipient_uid, state, created_at DESC);
CREATE INDEX friend_requests_outgoing ON friend_requests(requester_uid, state, created_at DESC);
CREATE UNIQUE INDEX friend_requests_one_pending_direction
  ON friend_requests(requester_uid, recipient_uid) WHERE state = 'pending';

CREATE TABLE friendships (
  uid TEXT NOT NULL REFERENCES devices(uid) ON DELETE CASCADE,
  friend_uid TEXT NOT NULL REFERENCES devices(uid) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (uid, friend_uid),
  CHECK (uid <> friend_uid)
);
CREATE INDEX friendships_by_peer ON friendships(friend_uid, uid);

CREATE TABLE blocked_devices (
  owner_uid TEXT NOT NULL REFERENCES devices(uid) ON DELETE CASCADE,
  blocked_uid TEXT NOT NULL REFERENCES devices(uid) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (owner_uid, blocked_uid),
  CHECK (owner_uid <> blocked_uid)
);

CREATE TABLE durable_events (
  receiver_uid TEXT NOT NULL REFERENCES devices(uid) ON DELETE CASCADE,
  event_id TEXT NOT NULL,
  event_type TEXT NOT NULL,
  payload TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL,
  delivered_at INTEGER,
  PRIMARY KEY (receiver_uid, event_id)
);
CREATE INDEX durable_events_pending ON durable_events(receiver_uid, expires_at)
  WHERE delivered_at IS NULL;

