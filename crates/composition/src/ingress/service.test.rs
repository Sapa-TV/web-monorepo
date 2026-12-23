use super::*;
use crate::events::DomainEventBus;
use model::event::PlatformEventPayload;
use model::platform::PlatformId;

#[tokio::test]
async fn publish_delivers_to_subscriber() {
    let ingress = EventIngress::new(Arc::new(DomainEventBus::new()));
    let mut rx = ingress.subscribe();
    let platform = PlatformId::TWITCH;
    let event = PlatformEvent::chat_message(
        platform,
        "msg-1",
        "1".to_string(),
        "viewer".to_string(),
        "hello".to_string(),
    );

    ingress.publish(event.clone()).await.unwrap();

    let received = rx.recv().await.unwrap();
    assert_eq!(received.platform, platform);
    assert_eq!(received.event_id, "msg-1");
    match &received.payload {
        PlatformEventPayload::ChatMessage(msg) => assert_eq!(msg.text, "hello"),
        PlatformEventPayload::RewardRedemption(_) => unreachable!(),
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn publish_without_subscribers_is_ok() {
    let ingress = EventIngress::new(Arc::new(DomainEventBus::new()));
    let event = PlatformEvent::chat_message(
        PlatformId::YOUTUBE,
        "msg-1",
        "1".to_string(),
        "viewer".to_string(),
        "hello".to_string(),
    );
    ingress.publish(event).await.unwrap();
}

#[tokio::test]
async fn duplicate_event_id_is_dropped() {
    let ingress = EventIngress::new(Arc::new(DomainEventBus::new()));
    let mut rx = ingress.subscribe();
    let event = PlatformEvent::chat_message(
        PlatformId::TWITCH,
        "dup-1",
        "1".to_string(),
        "viewer".to_string(),
        "hello".to_string(),
    );
    let duplicate = event.clone();

    ingress.publish(event).await.unwrap();
    ingress.publish(duplicate).await.unwrap();

    let received = rx.recv().await.unwrap();
    assert_eq!(received.event_id, "dup-1");
    assert!(rx.try_recv().is_err(), "duplicate event must be dropped");
}

#[tokio::test]
async fn accepted_event_is_published_to_domain_stream_once() {
    use domain::events::DomainEvent;

    let bus = DomainEventBus::new();
    let mut domain_rx = bus.subscribe();
    let ingress = EventIngress::new(Arc::new(bus));
    let event = PlatformEvent::chat_message(
        PlatformId::TWITCH,
        "msg-42",
        "1".to_string(),
        "viewer".to_string(),
        "hello".to_string(),
    );
    let duplicate = event.clone();
    let next = PlatformEvent::chat_message(
        PlatformId::TWITCH,
        "msg-43",
        "1".to_string(),
        "viewer".to_string(),
        "next".to_string(),
    );

    ingress.publish(event).await.unwrap();
    ingress.publish(duplicate).await.unwrap();
    ingress.publish(next).await.unwrap();

    let received = domain_rx.recv().await.unwrap();
    match received.as_ref() {
        DomainEvent::Platform { event } => {
            assert_eq!(event.event_id, "msg-42");
        }
        _ => panic!("expected platform event"),
    }
    let received = domain_rx.recv().await.unwrap();
    match received.as_ref() {
        DomainEvent::Platform { event } => {
            assert_eq!(event.event_id, "msg-43");
        }
        _ => panic!("expected platform event"),
    }
    assert!(
        domain_rx.try_recv().is_err(),
        "duplicate must not reach the domain stream"
    );
}
