//! Chat data model and the pure logic behind it (no UI code here, so it is easy to test).
//!
//! Until the Rust backend exists (step 3), chats live in memory and
//! replies are simulated.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Status {
    Sent,
    Read,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Message {
    pub id: u64,
    pub from_me: bool,
    pub text: String,
    /// "HH:MM"
    pub time: String,
    pub status: Status,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Chat {
    pub id: u32,
    pub name: String,
    pub online: bool,
    pub unread: u32,
    pub messages: Vec<Message>,
}

/// Up to two initials for an avatar: "Aziz Karimov" -> "AK".
pub fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|w| w.chars().next())
        .filter(|c| c.is_alphabetic())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// A stable avatar colour (hue 0–359) for each chat.
pub fn hue(id: u32) -> u32 {
    (id * 67 + 170) % 360
}

/// Chats whose name contains `query` (case-insensitive). Empty query = all chats.
pub fn filter<'a>(chats: &'a [Chat], query: &str) -> Vec<&'a Chat> {
    let q = query.trim().to_lowercase();
    chats
        .iter()
        .filter(|c| q.is_empty() || c.name.to_lowercase().contains(&q))
        .collect()
}

fn next_message_id(chats: &[Chat]) -> u64 {
    chats
        .iter()
        .flat_map(|c| c.messages.iter().map(|m| m.id))
        .max()
        .unwrap_or(0)
        + 1
}

/// Moves the chat with `id` to the top of the list (most recent first).
fn move_to_top(chats: &mut Vec<Chat>, id: u32) {
    if let Some(pos) = chats.iter().position(|c| c.id == id) {
        let chat = chats.remove(pos);
        chats.insert(0, chat);
    }
}

/// Adds a message from me.
pub fn send(chats: &mut Vec<Chat>, id: u32, text: String, time: String) {
    let msg_id = next_message_id(chats);
    if let Some(c) = chats.iter_mut().find(|c| c.id == id) {
        c.messages.push(Message { id: msg_id, from_me: true, text, time, status: Status::Sent });
        move_to_top(chats, id);
    }
}

/// Adds a message from the other person; counts it as unread unless the chat is open.
pub fn receive(chats: &mut Vec<Chat>, id: u32, text: String, time: String, chat_is_open: bool) {
    let msg_id = next_message_id(chats);
    if let Some(c) = chats.iter_mut().find(|c| c.id == id) {
        c.messages.push(Message { id: msg_id, from_me: false, text, time, status: Status::Read });
        if !chat_is_open {
            c.unread += 1;
        }
        move_to_top(chats, id);
    }
}

/// The other person has read all my messages in this chat.
pub fn mark_read(chats: &mut [Chat], id: u32) {
    if let Some(c) = chats.iter_mut().find(|c| c.id == id) {
        for m in c.messages.iter_mut().filter(|m| m.from_me) {
            m.status = Status::Read;
        }
    }
}

/// I opened the chat, so nothing in it is unread any more.
pub fn open(chats: &mut [Chat], id: u32) {
    if let Some(c) = chats.iter_mut().find(|c| c.id == id) {
        c.unread = 0;
    }
}

/// Simulated replies, until real users can answer through the backend.
pub fn reply_for(message_count: usize) -> &'static str {
    const REPLIES: [&str; 6] = [
        "Yaxshi, tushundim 👍",
        "Rahmat!",
        "Hozir biroz bandman, keyinroq gaplashamizmi?",
        "Albatta 🙂",
        "Zo‘r! Ertaga ko‘rishamiz.",
        "Kelishdik ✅",
    ];
    REPLIES[message_count % REPLIES.len()]
}

/// Sample chats shown after login.
pub fn demo_chats() -> Vec<Chat> {
    let mut next = 0u64;
    let mut m = |from_me: bool, text: &str, time: &str| {
        next += 1;
        Message {
            id: next,
            from_me,
            text: text.to_string(),
            time: time.to_string(),
            status: Status::Read,
        }
    };
    let mut chats = vec![
        Chat {
            id: 1,
            name: "Jamshid Toshmatov".into(),
            online: true,
            unread: 2,
            messages: vec![
                m(true, "Salom! Qalaysan?", "17:58"),
                m(false, "Bugun futbolga borasanmi? ⚽", "18:05"),
                m(false, "Soat 19:00 da, odatiy joyda", "18:06"),
            ],
        },
        Chat {
            id: 2,
            name: "Oyijon".into(),
            online: true,
            unread: 0,
            messages: vec![
                m(false, "Kechki ovqatga kelasanmi?", "17:30"),
                m(true, "Ha, albatta 😊", "17:32"),
            ],
        },
        Chat {
            id: 3,
            name: "Aziz Karimov".into(),
            online: false,
            unread: 1,
            messages: vec![
                m(false, "Salom! Ertangi uchrashuv kuchdami?", "09:12"),
                m(true, "Salom, ha, soat 10:00 da", "09:14"),
                m(false, "Zo‘r, kelishdik 👍", "09:15"),
            ],
        },
        Chat {
            id: 4,
            name: "Dilnoza Rahimova".into(),
            online: false,
            unread: 0,
            messages: vec![
                m(true, "Hujjatlarni pochtangizga yubordim", "08:40"),
                m(false, "Rahmat, ko‘rib chiqaman", "08:52"),
            ],
        },
        Chat {
            id: 5,
            name: "Malika Yusupova".into(),
            online: false,
            unread: 0,
            messages: vec![m(true, "Loyiha tayyor bo‘ldi, ko‘rib chiqing", "08:10")],
        },
    ];
    // The last message to Malika has not been read yet.
    chats[4].messages[0].status = Status::Sent;
    chats
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_initials() {
        assert_eq!(initials("Aziz Karimov"), "AK");
        assert_eq!(initials("Oyijon"), "O");
        assert_eq!(initials("  dilnoza   rahimova  yusuf "), "DR");
        assert_eq!(initials("Азиз Каримов"), "АК");
    }

    #[test]
    fn filters_by_name_ignoring_case() {
        let chats = demo_chats();
        let found = filter(&chats, "  aziz ");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Aziz Karimov");
        assert_eq!(filter(&chats, "").len(), chats.len());
        assert!(filter(&chats, "nobody").is_empty());
    }

    #[test]
    fn sending_adds_message_and_moves_chat_to_top() {
        let mut chats = demo_chats();
        send(&mut chats, 4, "Salom".into(), "12:00".into());
        assert_eq!(chats[0].id, 4);
        let last = chats[0].messages.last().unwrap();
        assert!(last.from_me);
        assert_eq!(last.status, Status::Sent);
        assert_eq!(last.text, "Salom");
    }

    #[test]
    fn message_ids_are_unique() {
        let mut chats = demo_chats();
        send(&mut chats, 1, "a".into(), "12:00".into());
        receive(&mut chats, 2, "b".into(), "12:01".into(), false);
        let mut ids: Vec<u64> = chats.iter().flat_map(|c| c.messages.iter().map(|m| m.id)).collect();
        let total = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), total);
    }

    #[test]
    fn receiving_counts_unread_only_when_chat_is_closed() {
        let mut chats = demo_chats();
        receive(&mut chats, 4, "Hi".into(), "12:00".into(), false);
        assert_eq!(chats[0].id, 4);
        assert_eq!(chats[0].unread, 1);
        receive(&mut chats, 4, "Hi again".into(), "12:01".into(), true);
        assert_eq!(chats[0].unread, 1);
    }

    #[test]
    fn opening_clears_unread_and_mark_read_updates_ticks() {
        let mut chats = demo_chats();
        open(&mut chats, 1);
        assert_eq!(chats.iter().find(|c| c.id == 1).unwrap().unread, 0);

        mark_read(&mut chats, 5);
        let malika = chats.iter().find(|c| c.id == 5).unwrap();
        assert!(malika.messages.iter().all(|m| m.status == Status::Read));
    }

    #[test]
    fn unknown_chat_id_is_ignored() {
        let mut chats = demo_chats();
        let before = chats.clone();
        send(&mut chats, 999, "x".into(), "12:00".into());
        assert_eq!(chats, before);
    }
}
