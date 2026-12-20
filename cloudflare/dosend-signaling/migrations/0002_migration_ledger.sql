CREATE TABLE data_migrations (
  migration_id TEXT PRIMARY KEY,
  completed_at INTEGER NOT NULL,
  imported_devices INTEGER NOT NULL,
  imported_friendships INTEGER NOT NULL,
  imported_blocks INTEGER NOT NULL
);

CREATE UNIQUE INDEX friend_requests_one_pending_pair
  ON friend_requests(min(requester_uid, recipient_uid), max(requester_uid, recipient_uid))
  WHERE state = 'pending';
