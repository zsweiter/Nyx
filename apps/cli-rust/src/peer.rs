use base64::{engine::general_purpose::STANDARD, Engine as _};
use libp2p::{
    core::upgrade,
    futures::StreamExt,
    gossipsub, identity,
    mdns::{tokio::Behaviour as Mdns, Config as MdnsConfig, Event as MdnsEvent},
    noise,
    swarm::{NetworkBehaviour, Swarm, SwarmEvent},
    tcp, yamux, PeerId, Transport,
};
use std::collections::{hash_map::DefaultHasher, HashSet};
use std::hash::{Hash, Hasher};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

/* ----------------------------- Behaviour ----------------------------- */

#[derive(NetworkBehaviour)]
pub struct MyBehaviour {
    pub mdns: Mdns,
    pub gossipsub: gossipsub::Behaviour,
}

/* ----------------------------- Model ----------------------------- */

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub sender: PeerId,
    pub content: Vec<u8>,
    pub timestamp: u64,
    pub room_id: String,
}

/* ----------------------------- Commands ----------------------------- */

#[derive(Debug)]
pub enum NodeCommand {
    JoinRoom(String),
    LeaveRoom(String),
    SendMessage { room_id: String, content: Vec<u8> },
}

/* ----------------------------- Public API Handle ----------------------------- */

#[derive(Clone)]
pub struct NodeHandle {
    cmd_tx: mpsc::UnboundedSender<NodeCommand>,
}

impl NodeHandle {
    pub fn join_room(&self, room: impl Into<String>) {
        let _ = self.cmd_tx.send(NodeCommand::JoinRoom(room.into()));
    }

    pub fn leave_room(&self, room: impl Into<String>) {
        let _ = self.cmd_tx.send(NodeCommand::LeaveRoom(room.into()));
    }

    pub fn send_message(&self, room: impl Into<String>, content: Vec<u8>) {
        let _ = self.cmd_tx.send(NodeCommand::SendMessage {
            room_id: room.into(),
            content,
        });
    }
}

/* ----------------------------- Node (public) ----------------------------- */

pub struct Node {
    pub handle: NodeHandle,
    task: tokio::task::JoinHandle<()>,
}

impl Node {
    pub async fn new(
        message_sender: mpsc::UnboundedSender<ChatMessage>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let id_keys = identity::Keypair::generate_ed25519();
        let peer_id = PeerId::from(id_keys.public());

        /* ---------- transport ---------- */
        let transport = tcp::tokio::Transport::new(tcp::Config::default().nodelay(true))
            .upgrade(upgrade::Version::V1)
            .authenticate(noise::Config::new(&id_keys)?)
            .multiplex(yamux::Config::default())
            .boxed();

        /* ---------- gossipsub ---------- */
        let message_id_fn = |message: &gossipsub::Message| {
            let mut s = DefaultHasher::new();
            message.data.hash(&mut s);
            gossipsub::MessageId::from(s.finish().to_string())
        };

        let gossipsub_config = gossipsub::ConfigBuilder::default()
            .heartbeat_interval(Duration::from_secs(1))
            .validation_mode(gossipsub::ValidationMode::Strict)
            .message_id_fn(message_id_fn)
            .build()
            .map_err(|e| format!("gossipsub config error: {e:?}"))?;

        let mut gossipsub = gossipsub::Behaviour::new(
            gossipsub::MessageAuthenticity::Signed(id_keys.clone()),
            gossipsub_config,
        )
        .map_err(|e| format!("gossipsub error: {e:?}"))?;

        gossipsub.subscribe(&gossipsub::IdentTopic::new("nyx-global"))?;

        /* ---------- mdns ---------- */
        let mdns = Mdns::new(MdnsConfig::default(), peer_id)?;

        /* ---------- swarm ---------- */
        let swarm = Swarm::new(
            transport,
            MyBehaviour { mdns, gossipsub },
            peer_id,
            libp2p::swarm::Config::with_tokio_executor()
                .with_idle_connection_timeout(Duration::from_secs(60)),
        );

        /* ---------- channels ---------- */
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();

        /* ---------- inner state ---------- */
        let inner = NodeInner {
            peer_id,
            swarm,
            rooms: HashSet::new(),
            message_sender,
            cmd_rx,
        };

        let task = tokio::spawn(inner.run());

        Ok(Self {
            handle: NodeHandle { cmd_tx },
            task,
        })
    }
}

/* ----------------------------- Inner runtime ----------------------------- */

struct NodeInner {
    peer_id: PeerId,
    swarm: Swarm<MyBehaviour>,
    rooms: HashSet<String>,
    message_sender: mpsc::UnboundedSender<ChatMessage>,
    cmd_rx: mpsc::UnboundedReceiver<NodeCommand>,
}

impl NodeInner {
    async fn run(mut self) {
        let addr: libp2p::Multiaddr = "/ip4/0.0.0.0/tcp/0".parse().unwrap();
        let _ = self.swarm.listen_on(addr);

        loop {
            tokio::select! {
                Some(cmd) = self.cmd_rx.recv() => {
                    self.handle_command(cmd);
                }

                event = self.swarm.select_next_some() => {
                    self.handle_event(event);
                }
            }
        }
    }

    fn handle_command(&mut self, cmd: NodeCommand) {
        match cmd {
            NodeCommand::JoinRoom(room_id) => {
                let topic = gossipsub::IdentTopic::new(format!("nyx-room-{room_id}"));
                let _ = self.swarm.behaviour_mut().gossipsub.subscribe(&topic);
                self.rooms.insert(room_id);
            }

            NodeCommand::LeaveRoom(room_id) => {
                let topic = gossipsub::IdentTopic::new(format!("nyx-room-{room_id}"));
                let _ = self.swarm.behaviour_mut().gossipsub.unsubscribe(&topic);
                self.rooms.remove(&room_id);
            }

            NodeCommand::SendMessage { room_id, content } => {
                let topic = gossipsub::IdentTopic::new(format!("nyx-room-{room_id}"));

                let payload = serde_json::json!({
                    "sender": self.peer_id.to_string(),
                    "content": STANDARD.encode(&content),
                    "timestamp": now(),
                    "room_id": room_id,
                });

                let _ = self
                    .swarm
                    .behaviour_mut()
                    .gossipsub
                    .publish(topic, payload.to_string().into_bytes());
            }
        }
    }

    fn handle_event(&mut self, event: SwarmEvent<MyBehaviourEvent>) {
        match event {
            SwarmEvent::NewListenAddr { address, .. } => {
                println!("Listening on {address}");
            }

            SwarmEvent::Behaviour(MyBehaviourEvent::Mdns(MdnsEvent::Discovered(list))) => {
                for (peer, _) in list {
                    let _ = self
                        .swarm
                        .behaviour_mut()
                        .gossipsub
                        .add_explicit_peer(&peer);
                }
            }

            SwarmEvent::Behaviour(MyBehaviourEvent::Gossipsub(gossipsub::Event::Message {
                message,
                ..
            })) => {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&message.data) {
                    let content = v.get("content").and_then(|c| c.as_str()).unwrap_or("");
                    let room_id = v.get("room_id").and_then(|r| r.as_str()).unwrap_or("");
                    let timestamp = v.get("timestamp").and_then(|t| t.as_u64()).unwrap_or(0);

                    let msg = ChatMessage {
                        sender: message.source.unwrap_or(self.peer_id),
                        content: STANDARD.decode(content).unwrap_or_default(),
                        timestamp,
                        room_id: room_id.to_string(),
                    };

                    let _ = self.message_sender.send(msg);
                }
            }

            _ => {}
        }
    }
}

/* ----------------------------- utils ----------------------------- */

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
