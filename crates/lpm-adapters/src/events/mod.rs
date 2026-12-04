//! Event bus adapter (tokio broadcast).

use lpm_application::ports::EventPublisher;
use lpm_domain::event::DomainEvent;
use tokio::sync::broadcast;

/// Broadcast-channel event bus. Lagging subscribers lose events and must resync.
pub struct BroadcastEventBus {
    tx: broadcast::Sender<DomainEvent>,
}

impl BroadcastEventBus {
    /// Creates a bus with the given buffer capacity.
    pub fn new(capacity: usize) -> Self {
        Self {
            tx: broadcast::channel(capacity.max(16)).0,
        }
    }
}

impl Default for BroadcastEventBus {
    fn default() -> Self {
        Self::new(4096)
    }
}

impl EventPublisher for BroadcastEventBus {
    fn publish(&self, event: DomainEvent) {
        let _ = self.tx.send(event);
    }

    fn subscribe(&self) -> broadcast::Receiver<DomainEvent> {
        self.tx.subscribe()
    }
}
