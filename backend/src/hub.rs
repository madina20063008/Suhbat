//! Tracks open WebSocket connections and delivers events to users.
//! One user can be connected from several tabs or devices at once.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use shared::ServerMsg;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// user id → that user's open connections (connection id, event sender).
type Connections = HashMap<i64, Vec<(u64, UnboundedSender<ServerMsg>)>>;

#[derive(Default)]
pub struct Hub {
    conns: Mutex<Connections>,
    next_id: AtomicU64,
}

impl Hub {
    fn lock(&self) -> std::sync::MutexGuard<'_, Connections> {
        self.conns.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Registers a connection. Returns its id, its event stream, and whether
    /// the user just came online (this is their first connection).
    pub fn connect(&self, user_id: i64) -> (u64, UnboundedReceiver<ServerMsg>, bool) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = unbounded_channel();
        let mut conns = self.lock();
        let list = conns.entry(user_id).or_default();
        let came_online = list.is_empty();
        list.push((id, tx));
        (id, rx, came_online)
    }

    /// Removes a connection; returns true if the user is now offline.
    pub fn disconnect(&self, user_id: i64, conn_id: u64) -> bool {
        let mut conns = self.lock();
        let Some(list) = conns.get_mut(&user_id) else { return false };
        list.retain(|(id, _)| *id != conn_id);
        if list.is_empty() {
            conns.remove(&user_id);
            true
        } else {
            false
        }
    }

    pub fn is_online(&self, user_id: i64) -> bool {
        self.lock().contains_key(&user_id)
    }

    /// Sends an event to every open connection of a user.
    pub fn send(&self, user_id: i64, msg: &ServerMsg) {
        if let Some(list) = self.lock().get(&user_id) {
            for (_, tx) in list {
                let _ = tx.send(msg.clone());
            }
        }
    }

    pub fn send_all(&self, user_ids: &[i64], msg: &ServerMsg) {
        for id in user_ids {
            self.send(*id, msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_follows_connections() {
        let hub = Hub::default();
        let (c1, _rx1, first) = hub.connect(1);
        let (c2, _rx2, second) = hub.connect(1);
        assert!(first);
        assert!(!second);
        assert!(hub.is_online(1));
        assert!(!hub.disconnect(1, c1));
        assert!(hub.disconnect(1, c2));
        assert!(!hub.is_online(1));
    }

    #[test]
    fn events_reach_every_tab() {
        let hub = Hub::default();
        let (_, mut rx1, _) = hub.connect(7);
        let (_, mut rx2, _) = hub.connect(7);
        let msg = ServerMsg::Presence { user_id: 9, online: true };
        hub.send(7, &msg);
        assert_eq!(rx1.try_recv().unwrap(), msg);
        assert_eq!(rx2.try_recv().unwrap(), msg);
    }
}
