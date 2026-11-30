//! Client-side chat state and how server events change it.
//! Pure logic with no UI code, so it is easy to test.

use shared::{ChatSummary, Message, User, phone};

#[derive(Clone, PartialEq, Debug)]
pub struct Chat {
    pub id: i64,
    pub peer: User,
    /// Full history once `loaded`; before that only the latest message.
    pub messages: Vec<Message>,
    pub loaded: bool,
    pub unread: u32,
    /// Highest message id the peer has read (my messages up to it show ✓✓).
    pub peer_last_read: i64,
}

impl From<ChatSummary> for Chat {
    fn from(s: ChatSummary) -> Self {
        Chat {
            id: s.id,
            peer: s.peer,
            messages: s.last_message.into_iter().collect(),
            loaded: false,
            unread: s.unread,
            peer_last_read: s.peer_last_read,
        }
    }
}

impl Chat {
    /// Whether the peer has read my message with this id (✓✓).
    pub fn is_read(&self, message_id: i64) -> bool {
        message_id <= self.peer_last_read
    }
}

/// Up to two initials for an avatar: "Aziz Karimov" -> "AK", "+998 90…" -> "90".
pub fn initials(name: &str) -> String {
    if name.starts_with('+') {
        return phone::normalize(name).chars().take(2).collect();
    }
    name.split_whitespace()
        .filter_map(|w| w.chars().next())
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// A stable avatar colour (hue 0–359) per user.
pub fn hue(id: i64) -> u32 {
    (id.unsigned_abs() * 67 + 170) as u32 % 360
}

/// Chats matching the search text, by name or by phone digits.
pub fn filter<'a>(chats: &'a [Chat], query: &str) -> Vec<&'a Chat> {
    let q = query.trim().to_lowercase();
    let digits = phone::digits_only(&q);
    chats
        .iter()
        .filter(|c| {
            q.is_empty()
                || c.peer.name.to_lowercase().contains(&q)
                || (!digits.is_empty() && c.peer.phone.contains(&digits))
        })
        .collect()
}

fn find(chats: &mut [Chat], id: i64) -> Option<&mut Chat> {
    chats.iter_mut().find(|c| c.id == id)
}

fn move_to_top(chats: &mut Vec<Chat>, id: i64) {
    if let Some(pos) = chats.iter().position(|c| c.id == id) {
        let chat = chats.remove(pos);
        chats.insert(0, chat);
    }
}

/// Adds a chat (e.g. one I just started) at the top unless it is already listed.
pub fn add_chat(chats: &mut Vec<Chat>, summary: ChatSummary) {
    if !chats.iter().any(|c| c.id == summary.id) {
        chats.insert(0, summary.into());
    }
}

/// Stores the full history of a chat.
pub fn set_history(chats: &mut [Chat], id: i64, messages: Vec<Message>) {
    if let Some(c) = find(chats, id) {
        c.messages = messages;
        c.loaded = true;
    }
}

/// Applies a new message. Returns false if the chat is unknown, so the
/// caller should reload the chat list (someone started a chat with me).
pub fn add_message(chats: &mut Vec<Chat>, msg: Message, me: i64, chat_is_open: bool) -> bool {
    let id = msg.chat_id;
    let Some(c) = find(chats, id) else { return false };
    if c.messages.iter().any(|m| m.id == msg.id) {
        return true;
    }
    if msg.sender_id != me && !chat_is_open {
        c.unread += 1;
    }
    let pos = c.messages.partition_point(|m| m.id < msg.id);
    c.messages.insert(pos, msg);
    move_to_top(chats, id);
    true
}

/// Someone read the chat: the peer (my ticks turn ✓✓) or me in another tab.
pub fn apply_read(chats: &mut [Chat], chat_id: i64, reader_id: i64, up_to: i64, me: i64) {
    if let Some(c) = find(chats, chat_id) {
        if reader_id == me {
            c.unread = 0;
        } else {
            c.peer_last_read = c.peer_last_read.max(up_to);
        }
    }
}

pub fn set_presence(chats: &mut [Chat], user_id: i64, online: bool) {
    for c in chats.iter_mut().filter(|c| c.peer.id == user_id) {
        c.peer.online = online;
    }
}

/// Removes a deleted chat from the list.
pub fn remove_chat(chats: &mut Vec<Chat>, id: i64) {
    chats.retain(|c| c.id != id);
}

pub fn open(chats: &mut [Chat], id: i64) {
    if let Some(c) = find(chats, id) {
        c.unread = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: i64 = 1;

    fn user(id: i64, name: &str, phone: &str) -> User {
        User { id, phone: phone.into(), name: name.into(), online: false }
    }

    fn msg(id: i64, chat_id: i64, sender_id: i64, text: &str) -> Message {
        Message { id, chat_id, sender_id, text: text.into(), sent_at: 0 }
    }

    fn sample() -> Vec<Chat> {
        vec![
            ChatSummary {
                id: 10,
                peer: user(2, "Aziz Karimov", "901111111"),
                last_message: Some(msg(5, 10, 2, "Salom")),
                unread: 1,
                peer_last_read: 0,
            }
            .into(),
            ChatSummary {
                id: 20,
                peer: user(3, "Dilnoza", "932222222"),
                last_message: None,
                unread: 0,
                peer_last_read: 0,
            }
            .into(),
        ]
    }

    #[test]
    fn makes_initials() {
        assert_eq!(initials("Aziz Karimov"), "AK");
        assert_eq!(initials("Oyijon"), "O");
        assert_eq!(initials("Азиз Каримов"), "АК");
        assert_eq!(initials("+998 90 123 45 67"), "90");
    }

    #[test]
    fn filters_by_name_or_phone() {
        let chats = sample();
        assert_eq!(filter(&chats, " aziz ").len(), 1);
        assert_eq!(filter(&chats, "93 222").len(), 1);
        assert_eq!(filter(&chats, "").len(), 2);
        assert!(filter(&chats, "nobody").is_empty());
    }

    #[test]
    fn incoming_message_moves_chat_up_and_counts_unread() {
        let mut chats = sample();
        assert!(add_message(&mut chats, msg(6, 20, 3, "Hi"), ME, false));
        assert_eq!(chats[0].id, 20);
        assert_eq!(chats[0].unread, 1);
        assert!(add_message(&mut chats, msg(7, 20, 3, "Again"), ME, true));
        assert_eq!(chats[0].unread, 1);
    }

    #[test]
    fn my_own_message_is_not_unread_and_duplicates_are_ignored() {
        let mut chats = sample();
        add_message(&mut chats, msg(6, 20, ME, "Hi"), ME, false);
        add_message(&mut chats, msg(6, 20, ME, "Hi"), ME, false);
        assert_eq!(chats[0].unread, 0);
        assert_eq!(chats[0].messages.len(), 1);
    }

    #[test]
    fn unknown_chat_asks_for_reload() {
        let mut chats = sample();
        assert!(!add_message(&mut chats, msg(9, 99, 4, "?"), ME, false));
    }

    #[test]
    fn read_receipts() {
        let mut chats = sample();
        add_message(&mut chats, msg(6, 20, ME, "Hi"), ME, true);
        let (m, c) = (chats[0].messages[0].clone(), &chats[0]);
        assert!(!c.is_read(m.id));
        apply_read(&mut chats, 20, 3, 6, ME);
        assert!(chats[0].is_read(m.id));
        // An older read event never moves the marker back.
        apply_read(&mut chats, 20, 3, 2, ME);
        assert_eq!(chats[0].peer_last_read, 6);
        // Reading in another tab of mine clears my unread count.
        apply_read(&mut chats, 10, ME, 5, ME);
        assert_eq!(chats.iter().find(|c| c.id == 10).unwrap().unread, 0);
    }

    #[test]
    fn presence_and_history() {
        let mut chats = sample();
        set_presence(&mut chats, 2, true);
        assert!(chats[0].peer.online);
        set_history(&mut chats, 10, vec![msg(1, 10, 2, "a"), msg(5, 10, 2, "Salom")]);
        assert!(chats[0].loaded);
        assert_eq!(chats[0].messages.len(), 2);
    }

    #[test]
    fn starting_a_known_chat_does_not_duplicate_it() {
        let mut chats = sample();
        let again = ChatSummary {
            id: 20,
            peer: user(3, "Dilnoza", "932222222"),
            last_message: None,
            unread: 0,
            peer_last_read: 0,
        };
        add_chat(&mut chats, again);
        assert_eq!(chats.len(), 2);
    }

    #[test]
    fn removing_a_chat() {
        let mut chats = sample();
        remove_chat(&mut chats, 10);
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].id, 20);
        remove_chat(&mut chats, 999);
        assert_eq!(chats.len(), 1);
    }
}
