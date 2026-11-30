//! SQLite storage for users, sessions, chats and messages.
//!
//! All queries use bound parameters (`?1`), never string formatting,
//! so user input can't change the SQL (no SQL injection).

use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use shared::{ChatSummary, Message, User, phone};

pub type DbResult<T> = rusqlite::Result<T>;

pub struct Db {
    conn: Mutex<Connection>,
}

/// A user row as stored; `name` is None until the user picks one.
#[derive(Clone, Debug)]
pub struct UserRow {
    pub id: i64,
    pub phone: String,
    pub name: Option<String>,
}

impl UserRow {
    /// Public view of the user. Users without a name are shown by phone number.
    pub fn to_user(&self, online: bool) -> User {
        User {
            id: self.id,
            phone: self.phone.clone(),
            name: self.name.clone().unwrap_or_else(|| phone::format_international(&self.phone)),
            online,
        }
    }
}

const SCHEMA: &str = "
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS users (
    id         INTEGER PRIMARY KEY,
    phone      TEXT NOT NULL UNIQUE,
    name       TEXT,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS chats (
    id         INTEGER PRIMARY KEY,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS chat_members (
    chat_id   INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    user_id   INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    last_read INTEGER NOT NULL DEFAULT 0,
    -- 'Delete for me': messages up to this id are gone for this user,
    -- and the chat stays out of their list until a new message arrives.
    cleared_up_to INTEGER NOT NULL DEFAULT 0,
    hidden        INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (chat_id, user_id)
);
CREATE TABLE IF NOT EXISTS messages (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    chat_id   INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    sender_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    text      TEXT NOT NULL,
    sent_at   INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS messages_by_chat ON messages(chat_id, id);
CREATE INDEX IF NOT EXISTS members_by_user ON chat_members(user_id);
";

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Only a SHA-256 hash of each session token is stored, so a leaked
/// database does not give anyone working logins.
fn hash_token(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn new_token() -> String {
    let mut bytes = [0u8; 32];
    rand::fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Brings databases created by older versions up to the current schema.
fn migrate(conn: &Connection) -> DbResult<()> {
    let columns: Vec<String> = conn
        .prepare("SELECT name FROM pragma_table_info('chat_members')")?
        .query_map([], |r| r.get(0))?
        .collect::<DbResult<_>>()?;
    for (name, sql) in [
        ("cleared_up_to", "ALTER TABLE chat_members ADD COLUMN cleared_up_to INTEGER NOT NULL DEFAULT 0"),
        ("hidden", "ALTER TABLE chat_members ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0"),
    ] {
        if !columns.iter().any(|c| c == name) {
            conn.execute_batch(sql)?;
        }
    }
    Ok(())
}

fn user_from_row(r: &rusqlite::Row) -> rusqlite::Result<UserRow> {
    Ok(UserRow { id: r.get(0)?, phone: r.get(1)?, name: r.get(2)? })
}

fn message_from_row(r: &rusqlite::Row) -> rusqlite::Result<Message> {
    Ok(Message {
        id: r.get(0)?,
        chat_id: r.get(1)?,
        sender_id: r.get(2)?,
        text: r.get(3)?,
        sent_at: r.get(4)?,
    })
}

impl Db {
    pub fn open(path: &str) -> DbResult<Db> {
        let conn = Connection::open(path)?;
        if path != ":memory:" {
            conn.pragma_update(None, "journal_mode", "WAL")?;
        }
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        Ok(Db { conn: Mutex::new(conn) })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        // A panic while holding the lock can't leave SQLite half-written
        // (each statement is atomic), so a poisoned lock is safe to reuse.
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ── Users and sessions ──

    /// Finds the user with this phone, creating them on first login.
    pub fn user_for_login(&self, phone: &str) -> DbResult<UserRow> {
        let c = self.conn();
        c.execute(
            "INSERT OR IGNORE INTO users (phone, created_at) VALUES (?1, ?2)",
            params![phone, now_ms()],
        )?;
        c.query_row("SELECT id, phone, name FROM users WHERE phone = ?1", [phone], user_from_row)
    }

    pub fn user(&self, id: i64) -> DbResult<Option<UserRow>> {
        self.conn()
            .query_row("SELECT id, phone, name FROM users WHERE id = ?1", [id], user_from_row)
            .optional()
    }

    pub fn user_by_phone(&self, phone: &str) -> DbResult<Option<UserRow>> {
        self.conn()
            .query_row("SELECT id, phone, name FROM users WHERE phone = ?1", [phone], user_from_row)
            .optional()
    }

    pub fn set_name(&self, user_id: i64, name: &str) -> DbResult<()> {
        self.conn().execute("UPDATE users SET name = ?1 WHERE id = ?2", params![name, user_id])?;
        Ok(())
    }

    /// Creates a session and returns the raw token (shown to the client once).
    pub fn create_session(&self, user_id: i64) -> DbResult<String> {
        let token = new_token();
        self.conn().execute(
            "INSERT INTO sessions (token_hash, user_id, created_at) VALUES (?1, ?2, ?3)",
            params![hash_token(&token), user_id, now_ms()],
        )?;
        Ok(token)
    }

    pub fn user_by_token(&self, token: &str) -> DbResult<Option<UserRow>> {
        self.conn()
            .query_row(
                "SELECT u.id, u.phone, u.name FROM sessions s JOIN users u ON u.id = s.user_id
                 WHERE s.token_hash = ?1",
                [hash_token(token)],
                user_from_row,
            )
            .optional()
    }

    pub fn delete_session(&self, token: &str) -> DbResult<()> {
        self.conn().execute("DELETE FROM sessions WHERE token_hash = ?1", [hash_token(token)])?;
        Ok(())
    }

    // ── Chats ──

    /// The one-to-one chat between two users, created if it doesn't exist yet.
    pub fn direct_chat(&self, a: i64, b: i64) -> DbResult<i64> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        let existing: Option<i64> = tx
            .query_row(
                "SELECT m1.chat_id FROM chat_members m1
                 JOIN chat_members m2 ON m2.chat_id = m1.chat_id
                 WHERE m1.user_id = ?1 AND m2.user_id = ?2",
                params![a, b],
                |r| r.get(0),
            )
            .optional()?;
        let id = match existing {
            Some(id) => {
                // Starting a chat I had deleted for myself brings it back (empty).
                tx.execute(
                    "UPDATE chat_members SET hidden = 0 WHERE chat_id = ?1 AND user_id = ?2",
                    params![id, a],
                )?;
                id
            }
            None => {
                tx.execute("INSERT INTO chats (created_at) VALUES (?1)", [now_ms()])?;
                let id = tx.last_insert_rowid();
                tx.execute(
                    "INSERT INTO chat_members (chat_id, user_id) VALUES (?1, ?2), (?1, ?3)",
                    params![id, a, b],
                )?;
                id
            }
        };
        tx.commit()?;
        Ok(id)
    }

    /// The other member of a one-to-one chat, if `user_id` belongs to it.
    pub fn chat_peer(&self, chat_id: i64, user_id: i64) -> DbResult<Option<i64>> {
        self.conn()
            .query_row(
                "SELECT m2.user_id FROM chat_members m1
                 JOIN chat_members m2 ON m2.chat_id = m1.chat_id AND m2.user_id != m1.user_id
                 WHERE m1.chat_id = ?1 AND m1.user_id = ?2",
                params![chat_id, user_id],
                |r| r.get(0),
            )
            .optional()
    }

    /// Everyone who shares a chat with `user_id` (they see this user's online status).
    pub fn contacts(&self, user_id: i64) -> DbResult<Vec<i64>> {
        let c = self.conn();
        let mut st = c.prepare(
            "SELECT DISTINCT m2.user_id FROM chat_members m1
             JOIN chat_members m2 ON m2.chat_id = m1.chat_id AND m2.user_id != m1.user_id
             WHERE m1.user_id = ?1",
        )?;
        st.query_map([user_id], |r| r.get(0))?.collect()
    }

    /// The user's chats, most recently active first.
    pub fn chat_summaries(
        &self,
        user_id: i64,
        is_online: impl Fn(i64) -> bool,
    ) -> DbResult<Vec<ChatSummary>> {
        let ids: Vec<i64> = {
            let c = self.conn();
            let mut st = c.prepare(
                "SELECT m.chat_id FROM chat_members m JOIN chats ch ON ch.id = m.chat_id
                 WHERE m.user_id = ?1 AND m.hidden = 0
                 ORDER BY COALESCE((SELECT MAX(sent_at) FROM messages WHERE chat_id = m.chat_id),
                                   ch.created_at) DESC",
            )?;
            st.query_map([user_id], |r| r.get(0))?.collect::<DbResult<_>>()?
        };
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(s) = self.chat_summary(id, user_id, &is_online)? {
                out.push(s);
            }
        }
        Ok(out)
    }

    pub fn chat_summary(
        &self,
        chat_id: i64,
        user_id: i64,
        is_online: impl Fn(i64) -> bool,
    ) -> DbResult<Option<ChatSummary>> {
        let Some(peer_id) = self.chat_peer(chat_id, user_id)? else { return Ok(None) };
        let Some(peer) = self.user(peer_id)? else { return Ok(None) };
        let c = self.conn();
        let (my_last_read, cleared): (i64, i64) = c.query_row(
            "SELECT last_read, cleared_up_to FROM chat_members WHERE chat_id = ?1 AND user_id = ?2",
            params![chat_id, user_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let last_message = c
            .query_row(
                "SELECT id, chat_id, sender_id, text, sent_at FROM messages
                 WHERE chat_id = ?1 AND id > ?2 ORDER BY id DESC LIMIT 1",
                params![chat_id, cleared],
                message_from_row,
            )
            .optional()?;
        let peer_last_read: i64 = c.query_row(
            "SELECT last_read FROM chat_members WHERE chat_id = ?1 AND user_id = ?2",
            params![chat_id, peer_id],
            |r| r.get(0),
        )?;
        let unread: u32 = c.query_row(
            "SELECT COUNT(*) FROM messages WHERE chat_id = ?1 AND sender_id = ?2 AND id > ?3",
            params![chat_id, peer_id, my_last_read.max(cleared)],
            |r| r.get(0),
        )?;
        Ok(Some(ChatSummary {
            id: chat_id,
            peer: peer.to_user(is_online(peer_id)),
            last_message,
            unread,
            peer_last_read,
        }))
    }

    // ── Messages ──

    /// The latest `limit` messages of a chat that `user_id` can see, oldest first.
    pub fn messages(&self, chat_id: i64, user_id: i64, limit: u32) -> DbResult<Vec<Message>> {
        let c = self.conn();
        let mut st = c.prepare(
            "SELECT id, chat_id, sender_id, text, sent_at FROM
               (SELECT * FROM messages
                WHERE chat_id = ?1 AND id > (SELECT cleared_up_to FROM chat_members
                                             WHERE chat_id = ?1 AND user_id = ?3)
                ORDER BY id DESC LIMIT ?2)
             ORDER BY id ASC",
        )?;
        st.query_map(params![chat_id, limit, user_id], message_from_row)?.collect()
    }

    pub fn add_message(&self, chat_id: i64, sender_id: i64, text: &str) -> DbResult<Message> {
        let c = self.conn();
        let sent_at = now_ms();
        c.execute(
            "INSERT INTO messages (chat_id, sender_id, text, sent_at) VALUES (?1, ?2, ?3, ?4)",
            params![chat_id, sender_id, text, sent_at],
        )?;
        let id = c.last_insert_rowid();
        // A new message brings the chat back for anyone who deleted it for themselves.
        c.execute("UPDATE chat_members SET hidden = 0 WHERE chat_id = ?1", [chat_id])?;
        // Your own message counts as read by you.
        c.execute(
            "UPDATE chat_members SET last_read = ?1 WHERE chat_id = ?2 AND user_id = ?3",
            params![id, chat_id, sender_id],
        )?;
        Ok(Message { id, chat_id, sender_id, text: text.to_string(), sent_at })
    }

    /// "Delete for me": hides the chat and its current messages from `user_id` only.
    pub fn clear_for_user(&self, chat_id: i64, user_id: i64) -> DbResult<()> {
        let c = self.conn();
        let max_id: i64 = c.query_row(
            "SELECT COALESCE(MAX(id), 0) FROM messages WHERE chat_id = ?1",
            [chat_id],
            |r| r.get(0),
        )?;
        c.execute(
            "UPDATE chat_members
             SET cleared_up_to = ?1, last_read = MAX(last_read, ?1), hidden = 1
             WHERE chat_id = ?2 AND user_id = ?3",
            params![max_id, chat_id, user_id],
        )?;
        Ok(())
    }

    /// "Delete for everyone": removes the chat and all its messages.
    pub fn delete_chat(&self, chat_id: i64) -> DbResult<()> {
        self.conn().execute("DELETE FROM chats WHERE id = ?1", [chat_id])?;
        Ok(())
    }

    /// Marks everything in the chat as read by `user_id`; returns the new last-read id.
    pub fn mark_read(&self, chat_id: i64, user_id: i64) -> DbResult<i64> {
        let c = self.conn();
        let max_id: i64 = c.query_row(
            "SELECT COALESCE(MAX(id), 0) FROM messages WHERE chat_id = ?1",
            [chat_id],
            |r| r.get(0),
        )?;
        c.execute(
            "UPDATE chat_members SET last_read = MAX(last_read, ?1) WHERE chat_id = ?2 AND user_id = ?3",
            params![max_id, chat_id, user_id],
        )?;
        Ok(max_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db_with_two_users() -> (Db, i64, i64) {
        let db = Db::open(":memory:").unwrap();
        let a = db.user_for_login("901111111").unwrap().id;
        let b = db.user_for_login("932222222").unwrap().id;
        (db, a, b)
    }

    #[test]
    fn login_creates_user_once() {
        let db = Db::open(":memory:").unwrap();
        let first = db.user_for_login("901111111").unwrap();
        let again = db.user_for_login("901111111").unwrap();
        assert_eq!(first.id, again.id);
        assert_eq!(first.to_user(false).name, "+998 90 111 11 11");
    }

    #[test]
    fn sessions_work_and_store_only_hashes() {
        let (db, a, _) = db_with_two_users();
        let token = db.create_session(a).unwrap();
        assert_eq!(db.user_by_token(&token).unwrap().unwrap().id, a);
        assert!(db.user_by_token("wrong").unwrap().is_none());

        let stored: String = db
            .conn()
            .query_row("SELECT token_hash FROM sessions", [], |r| r.get(0))
            .unwrap();
        assert_ne!(stored, token);

        db.delete_session(&token).unwrap();
        assert!(db.user_by_token(&token).unwrap().is_none());
    }

    #[test]
    fn direct_chat_is_reused_in_both_directions() {
        let (db, a, b) = db_with_two_users();
        let c1 = db.direct_chat(a, b).unwrap();
        let c2 = db.direct_chat(b, a).unwrap();
        assert_eq!(c1, c2);
        assert_eq!(db.chat_peer(c1, a).unwrap(), Some(b));
        assert_eq!(db.chat_peer(c1, b).unwrap(), Some(a));
    }

    #[test]
    fn outsiders_are_not_members() {
        let (db, a, b) = db_with_two_users();
        let c = db.user_for_login("943333333").unwrap().id;
        let chat = db.direct_chat(a, b).unwrap();
        assert_eq!(db.chat_peer(chat, c).unwrap(), None);
    }

    #[test]
    fn unread_and_read_receipts() {
        let (db, a, b) = db_with_two_users();
        let chat = db.direct_chat(a, b).unwrap();
        db.add_message(chat, a, "Salom").unwrap();
        let m2 = db.add_message(chat, a, "Qalaysan?").unwrap();

        let for_b = db.chat_summary(chat, b, |_| false).unwrap().unwrap();
        assert_eq!(for_b.unread, 2);
        assert_eq!(for_b.last_message.unwrap().text, "Qalaysan?");

        let for_a = db.chat_summary(chat, a, |_| false).unwrap().unwrap();
        assert_eq!(for_a.unread, 0);
        assert_eq!(for_a.peer_last_read, 0);

        assert_eq!(db.mark_read(chat, b).unwrap(), m2.id);
        assert_eq!(db.chat_summary(chat, b, |_| false).unwrap().unwrap().unread, 0);
        assert_eq!(db.chat_summary(chat, a, |_| false).unwrap().unwrap().peer_last_read, m2.id);
    }

    #[test]
    fn chats_are_sorted_by_latest_message() {
        let (db, a, b) = db_with_two_users();
        let c = db.user_for_login("943333333").unwrap().id;
        let with_b = db.direct_chat(a, b).unwrap();
        let with_c = db.direct_chat(a, c).unwrap();
        db.add_message(with_c, c, "1").unwrap();
        db.add_message(with_b, b, "2").unwrap();
        let ids: Vec<i64> = db.chat_summaries(a, |_| false).unwrap().iter().map(|s| s.id).collect();
        assert_eq!(ids, vec![with_b, with_c]);
        assert_eq!(db.contacts(a).unwrap().len(), 2);
    }

    #[test]
    fn messages_are_returned_oldest_first_with_limit() {
        let (db, a, b) = db_with_two_users();
        let chat = db.direct_chat(a, b).unwrap();
        for i in 0..5 {
            db.add_message(chat, a, &i.to_string()).unwrap();
        }
        let texts: Vec<String> = db.messages(chat, a, 3).unwrap().into_iter().map(|m| m.text).collect();
        assert_eq!(texts, vec!["2", "3", "4"]);
    }

    #[test]
    fn delete_for_me_hides_until_a_new_message() {
        let (db, a, b) = db_with_two_users();
        let chat = db.direct_chat(a, b).unwrap();
        db.add_message(chat, b, "eski").unwrap();
        db.clear_for_user(chat, a).unwrap();

        // Gone for A, untouched for B.
        assert!(db.chat_summaries(a, |_| false).unwrap().is_empty());
        assert!(db.messages(chat, a, 50).unwrap().is_empty());
        assert_eq!(db.messages(chat, b, 50).unwrap().len(), 1);
        assert_eq!(db.chat_summaries(b, |_| false).unwrap().len(), 1);

        // A new message brings it back for A, with only the new history.
        db.add_message(chat, b, "yangi").unwrap();
        let s = db.chat_summaries(a, |_| false).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].unread, 1);
        let texts: Vec<String> = db.messages(chat, a, 50).unwrap().into_iter().map(|m| m.text).collect();
        assert_eq!(texts, vec!["yangi"]);
    }

    #[test]
    fn starting_a_deleted_chat_again_shows_it_empty() {
        let (db, a, b) = db_with_two_users();
        let chat = db.direct_chat(a, b).unwrap();
        db.add_message(chat, a, "salom").unwrap();
        db.clear_for_user(chat, a).unwrap();
        assert_eq!(db.direct_chat(a, b).unwrap(), chat);
        let s = db.chat_summary(chat, a, |_| false).unwrap().unwrap();
        assert!(s.last_message.is_none());
        assert_eq!(db.chat_summaries(a, |_| false).unwrap().len(), 1);
    }

    #[test]
    fn delete_for_everyone_removes_chat_and_messages() {
        let (db, a, b) = db_with_two_users();
        let chat = db.direct_chat(a, b).unwrap();
        db.add_message(chat, a, "salom").unwrap();
        db.delete_chat(chat).unwrap();
        assert!(db.chat_summaries(a, |_| false).unwrap().is_empty());
        assert!(db.chat_summaries(b, |_| false).unwrap().is_empty());
        assert_eq!(db.chat_peer(chat, a).unwrap(), None);
        let left: i64 = db.conn().query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn old_databases_are_migrated() {
        let path = std::env::temp_dir().join(format!("suhbat-migrate-{}.db", std::process::id()));
        let path = path.to_str().unwrap();
        let _ = std::fs::remove_file(path);
        {
            let c = Connection::open(path).unwrap();
            c.execute_batch(
                "CREATE TABLE chat_members (chat_id INTEGER NOT NULL, user_id INTEGER NOT NULL,
                 last_read INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (chat_id, user_id));",
            )
            .unwrap();
        }
        let db = Db::open(path).unwrap();
        let n: i64 = db
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('chat_members')
                 WHERE name IN ('cleared_up_to', 'hidden')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 2);
        drop(db);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{path}{suffix}"));
        }
    }
}
