//! Event bus port.

use lpm_domain::event::DomainEvent;
use tokio::sync::broadcast;

/// Publishes domain events to any number of subscribers.
pub trait EventPublisher: Send + Sync {
    /// Publishes (never blocks; dropped if nobody listens).
    fn publish(&self, event: DomainEvent);
    /// New subscription.
    fn subscribe(&self) -> broadcast::Receiver<DomainEvent>;
}
