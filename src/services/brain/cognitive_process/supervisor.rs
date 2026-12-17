use super::protocol::{
    CognitiveChatReply, CognitiveMessage, MAX_FRAME_BYTES, build_fingerprint, schema_version,
};
use crate::domains::agent_cognitive::contracts::CognitiveRequestContext;
use crate::domains::model_gateway::providers::TokenUsage;
use crossbeam_channel::{Receiver, Sender, TrySendError, bounded, unbounded};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use tokio::sync::oneshot;

const STARTUP_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(2);
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_PROCESS_LAUNCHES: u8 = 2;

#[derive(Default)]
struct SharedProcessState {
    client: Option<Arc<CognitiveProcessClient>>,
    launches: u8,
}

enum IncomingEvent {
    Message(CognitiveMessage),
    Failed(String),
}

struct PendingRequest {
    context: CognitiveRequestContext,
    response: oneshot::Sender<Result<CognitiveChatReply, String>>,
}

pub struct CognitiveProcessClient {
    outgoing: Sender<CognitiveMessage>,
    pending: Arc<Mutex<HashMap<String, PendingRequest>>>,
    runtime_instance_id: String,
    build_fingerprint: String,
    child_pid: u32,
    alive: Arc<AtomicBool>,
}

impl CognitiveProcessClient {
    pub fn shared() -> Result<Arc<Self>, String> {
        static SHARED: OnceLock<Mutex<SharedProcessState>> = OnceLock::new();
        let shared = SHARED.get_or_init(|| Mutex::new(SharedProcessState::default()));
        let mut state = shared
            .lock()
            .map_err(|_| "cognitive process state lock poisoned".to_string())?;
        if let Some(client) = &state.client {
            if client.is_alive() {
                return Ok(client.clone());
            }
        }
        if state.launches >= MAX_PROCESS_LAUNCHES {
            return Err("cognitive child exceeded its bounded restart limit".into());
        }
        state.launches += 1;
        let client = Arc::new(Self::spawn()?);
        state.client = Some(client.clone());
        Ok(client)
    }

    fn spawn() -> Result<Self, String> {
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let mut child = Command::new(executable)
            .arg("--internal-cognitive-brain")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|error| format!("cognitive child spawn failed: {error}"))?;
        let Some(mut stdin) = child.stdin.take() else {
            stop_child(&mut child);
            return Err("cognitive child stdin unavailable".into());
        };
        let Some(stdout) = child.stdout.take() else {
            stop_child(&mut child);
            return Err("cognitive child stdout unavailable".into());
        };
        let (incoming_tx, incoming_rx) = unbounded();
        let alive = Arc::new(AtomicBool::new(true));
        if let Err(error) = spawn_reader(stdout, incoming_tx.clone(), alive.clone()) {
            stop_child(&mut child);
            return Err(error);
        }
        let runtime_instance_id = uuid::Uuid::new_v4().to_string();
        let hello = CognitiveMessage::ParentHello {
            schema_version: schema_version(),
            build_fingerprint: build_fingerprint(),
            runtime_instance_id: runtime_instance_id.clone(),
            parent_pid: std::process::id(),
        };
        if let Err(error) = write_message(&mut stdin, &hello) {
            stop_child(&mut child);
            return Err(format!("cognitive handshake write failed: {error}"));
        }
        let child_pid = match receive_ready(&incoming_rx, &runtime_instance_id) {
            Ok(pid) => pid,
            Err(error) => {
                stop_child(&mut child);
                return Err(error);
            }
        };
        let last_heartbeat = Arc::new(Mutex::new(std::time::Instant::now()));

        let (outgoing, outgoing_rx) = bounded(8);
        if let Err(error) = spawn_writer(stdin, outgoing_rx, incoming_tx.clone(), alive.clone()) {
            stop_child(&mut child);
            return Err(error);
        }
        let pending = Arc::new(Mutex::new(HashMap::new()));
        if let Err(error) = spawn_dispatcher(
            incoming_rx,
            pending.clone(),
            alive.clone(),
            last_heartbeat.clone(),
            runtime_instance_id.clone(),
            child_pid,
        ) {
            stop_child(&mut child);
            return Err(error);
        }
        if let Err(error) = spawn_heartbeat(
            outgoing.clone(),
            incoming_tx.clone(),
            alive.clone(),
            last_heartbeat,
            runtime_instance_id.clone(),
        ) {
            stop_child(&mut child);
            return Err(error);
        }
        spawn_monitor(child, incoming_tx, alive.clone());
        eprintln!(
            "[CognitiveReady] pid={child_pid} runtime={runtime_instance_id} build={}",
            build_fingerprint()
        );
        Ok(Self {
            outgoing,
            pending,
            runtime_instance_id,
            build_fingerprint: build_fingerprint(),
            child_pid,
            alive,
        })
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    pub fn runtime_instance_id(&self) -> &str {
        &self.runtime_instance_id
    }

    pub fn build_fingerprint(&self) -> &str {
        &self.build_fingerprint
    }

    pub fn child_pid(&self) -> u32 {
        self.child_pid
    }

    pub async fn chat_with_tools(
        &self,
        context: CognitiveRequestContext,
        model_override: Option<String>,
        purpose: Option<String>,
        temperature: f64,
        messages: Vec<serde_json::Value>,
        system: Option<String>,
        tools: Option<serde_json::Value>,
    ) -> Result<(serde_json::Value, TokenUsage), String> {
        if context.runtime_instance_id != self.runtime_instance_id {
            return Err("cognitive request runtime identity mismatch".into());
        }
        let message = CognitiveMessage::ChatWithTools {
            context: context.clone(),
            model_override,
            purpose,
            temperature,
            messages,
            system,
            tools,
        };
        self.send_request(context, message).await
    }

    pub async fn chat_raw(
        &self,
        context: CognitiveRequestContext,
        model_override: Option<String>,
        purpose: Option<String>,
        temperature: f64,
        messages: Vec<serde_json::Value>,
        system: Option<String>,
    ) -> Result<(serde_json::Value, TokenUsage), String> {
        if context.runtime_instance_id != self.runtime_instance_id {
            return Err("cognitive request runtime identity mismatch".into());
        }
        let message = CognitiveMessage::ChatRaw {
            context: context.clone(),
            model_override,
            purpose,
            temperature,
            messages,
            system,
        };
        self.send_request(context, message).await
    }

    async fn send_request(
        &self,
        context: CognitiveRequestContext,
        message: CognitiveMessage,
    ) -> Result<(serde_json::Value, TokenUsage), String> {
        if !self.is_alive() {
            return Err("cognitive child is not healthy".into());
        }
        let request_id = context.request_id.clone();
        let (response, receiver) = oneshot::channel();
        insert_pending(&self.pending, request_id.clone(), context.clone(), response)?;
        if let Err(error) = self.outgoing.try_send(message) {
            remove_pending(&self.pending, &request_id);
            return Err(match error {
                TrySendError::Full(_) => "cognitive request queue is full".into(),
                TrySendError::Disconnected(_) => "cognitive child writer stopped".into(),
            });
        }
        match tokio::time::timeout(REQUEST_TIMEOUT, receiver).await {
            Ok(Ok(result)) => result.map(|reply| (reply.message, reply.usage)),
            Ok(Err(_)) => Err("cognitive child response channel closed".into()),
            Err(_) => {
                remove_pending(&self.pending, &request_id);
                let _ = self.outgoing.try_send(CognitiveMessage::Cancel {
                    request_id,
                    cancellation_id: context.cancellation_id,
                });
                Err("cognitive request timed out".into())
            }
        }
    }
}

fn receive_ready(
    incoming: &Receiver<IncomingEvent>,
    runtime_instance_id: &str,
) -> Result<u32, String> {
    match incoming.recv_timeout(STARTUP_TIMEOUT) {
        Ok(IncomingEvent::Message(CognitiveMessage::ChildReady {
            schema_version: version,
            build_fingerprint: fingerprint,
            runtime_instance_id: child_runtime_id,
            child_pid,
            role,
        })) if version == schema_version()
            && fingerprint == build_fingerprint()
            && child_runtime_id == runtime_instance_id
            && role == "cognitive" =>
        {
            Ok(child_pid)
        }
        Ok(IncomingEvent::Message(_)) => Err("cognitive child sent an invalid handshake".into()),
        Ok(IncomingEvent::Failed(error)) => {
            Err(format!("cognitive child failed during startup: {error}"))
        }
        Err(error) => Err(format!("cognitive handshake timed out: {error}")),
    }
}

fn spawn_reader(
    stdout: std::process::ChildStdout,
    incoming: Sender<IncomingEvent>,
    alive: Arc<AtomicBool>,
) -> Result<(), String> {
    thread::Builder::new()
        .name("cognitive-ipc-reader".into())
        .spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                match read_message(&mut reader) {
                    Ok(Some(message)) => {
                        if incoming.send(IncomingEvent::Message(message)).is_err() {
                            break;
                        }
                    }
                    Ok(None) => {
                        alive.store(false, Ordering::Release);
                        let _ = incoming.send(IncomingEvent::Failed(
                            "cognitive child closed stdout".into(),
                        ));
                        break;
                    }
                    Err(error) => {
                        alive.store(false, Ordering::Release);
                        let _ = incoming.send(IncomingEvent::Failed(format!(
                            "invalid cognitive frame: {error}"
                        )));
                        break;
                    }
                }
            }
        })
        .map(|_| ())
        .map_err(|error| format!("cognitive reader thread failed: {error}"))
}

fn spawn_writer(
    mut stdin: std::process::ChildStdin,
    outgoing: Receiver<CognitiveMessage>,
    incoming: Sender<IncomingEvent>,
    alive: Arc<AtomicBool>,
) -> Result<(), String> {
    thread::Builder::new()
        .name("cognitive-ipc-writer".into())
        .spawn(move || {
            while let Ok(message) = outgoing.recv() {
                if let Err(error) = write_message(&mut stdin, &message) {
                    alive.store(false, Ordering::Release);
                    let _ = incoming.send(IncomingEvent::Failed(format!(
                        "cognitive write failed: {error}"
                    )));
                    break;
                }
            }
        })
        .map(|_| ())
        .map_err(|error| format!("cognitive writer thread failed: {error}"))
}

fn spawn_dispatcher(
    incoming: Receiver<IncomingEvent>,
    pending: Arc<Mutex<HashMap<String, PendingRequest>>>,
    alive: Arc<AtomicBool>,
    last_heartbeat: Arc<Mutex<std::time::Instant>>,
    runtime_instance_id: String,
    child_pid: u32,
) -> Result<(), String> {
    thread::Builder::new()
        .name("cognitive-ipc-dispatcher".into())
        .spawn(move || {
            while let Ok(event) = incoming.recv() {
                match event {
                    IncomingEvent::Message(CognitiveMessage::ChildHeartbeat {
                        runtime_instance_id: child_runtime_id,
                        child_pid: received_pid,
                    }) if child_runtime_id == runtime_instance_id && received_pid == child_pid => {
                        if let Ok(mut last) = last_heartbeat.lock() {
                            *last = std::time::Instant::now();
                        }
                    }
                    IncomingEvent::Message(CognitiveMessage::ChildHeartbeat { .. }) => {
                        alive.store(false, Ordering::Release);
                        fail_pending(&pending, "cognitive heartbeat identity mismatch".into());
                        break;
                    }
                    IncomingEvent::Message(message) => dispatch_message(message, &pending),
                    IncomingEvent::Failed(error) => {
                        alive.store(false, Ordering::Release);
                        fail_pending(&pending, error);
                        break;
                    }
                }
            }
        })
        .map(|_| ())
        .map_err(|error| format!("cognitive dispatcher thread failed: {error}"))
}

fn spawn_heartbeat(
    outgoing: Sender<CognitiveMessage>,
    incoming: Sender<IncomingEvent>,
    alive: Arc<AtomicBool>,
    last_heartbeat: Arc<Mutex<std::time::Instant>>,
    runtime_instance_id: String,
) -> Result<(), String> {
    thread::Builder::new()
        .name("cognitive-heartbeat".into())
        .spawn(move || {
            loop {
                thread::sleep(HEARTBEAT_INTERVAL);
                if !alive.load(Ordering::Acquire) {
                    break;
                }
                let elapsed = last_heartbeat
                    .lock()
                    .map(|last| last.elapsed())
                    .unwrap_or(HEARTBEAT_TIMEOUT);
                if elapsed >= HEARTBEAT_TIMEOUT {
                    alive.store(false, Ordering::Release);
                    let _ = incoming.send(IncomingEvent::Failed(
                        "cognitive child heartbeat timed out".into(),
                    ));
                    break;
                }
                match outgoing.try_send(CognitiveMessage::ParentHeartbeat {
                    runtime_instance_id: runtime_instance_id.clone(),
                }) {
                    Ok(()) | Err(TrySendError::Full(_)) => {}
                    Err(TrySendError::Disconnected(_)) => {
                        alive.store(false, Ordering::Release);
                        let _ = incoming.send(IncomingEvent::Failed(
                            "cognitive heartbeat writer stopped".into(),
                        ));
                        break;
                    }
                }
            }
        })
        .map(|_| ())
        .map_err(|error| format!("cognitive heartbeat thread failed: {error}"))
}

fn dispatch_message(message: CognitiveMessage, pending: &Mutex<HashMap<String, PendingRequest>>) {
    let CognitiveMessage::ChatWithToolsResult { context, result } = message else {
        return;
    };
    let Ok(mut guard) = pending.lock() else {
        return;
    };
    if let Some(request) = guard.remove(&context.request_id) {
        let checked_result = if request.context == context {
            result
        } else {
            Err("cognitive response context mismatch".into())
        };
        let _ = request.response.send(checked_result);
    }
}

fn fail_pending(pending: &Mutex<HashMap<String, PendingRequest>>, error: String) {
    let Ok(mut guard) = pending.lock() else {
        return;
    };
    for (_, request) in guard.drain() {
        let _ = request.response.send(Err(error.clone()));
    }
}

fn remove_pending(pending: &Mutex<HashMap<String, PendingRequest>>, request_id: &str) {
    if let Ok(mut guard) = pending.lock() {
        guard.remove(request_id);
    }
}

fn insert_pending(
    pending: &Mutex<HashMap<String, PendingRequest>>,
    request_id: String,
    context: CognitiveRequestContext,
    response: oneshot::Sender<Result<CognitiveChatReply, String>>,
) -> Result<(), String> {
    let mut guard = pending
        .lock()
        .map_err(|_| "cognitive pending-request lock poisoned".to_string())?;
    if guard.contains_key(&request_id) {
        return Err("duplicate cognitive request id".into());
    }
    guard.insert(request_id, PendingRequest { context, response });
    Ok(())
}

fn spawn_monitor(mut child: Child, incoming: Sender<IncomingEvent>, alive: Arc<AtomicBool>) {
    let _ = thread::Builder::new()
        .name("cognitive-process-monitor".into())
        .spawn(move || {
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        alive.store(false, Ordering::Release);
                        let _ = incoming.send(IncomingEvent::Failed(format!(
                            "cognitive child exited: {status}"
                        )));
                        break;
                    }
                    Ok(None) => thread::sleep(Duration::from_millis(200)),
                    Err(error) => {
                        alive.store(false, Ordering::Release);
                        let _ = incoming.send(IncomingEvent::Failed(format!(
                            "cognitive child monitor failed: {error}"
                        )));
                        break;
                    }
                }
            }
        });
}

fn stop_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn read_message(reader: &mut impl BufRead) -> io::Result<Option<CognitiveMessage>> {
    let Some(frame) = read_frame(reader)? else {
        return Ok(None);
    };
    serde_json::from_slice(&frame)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn read_frame(reader: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut frame = Vec::new();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return if frame.is_empty() {
                Ok(None)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "partial IPC frame",
                ))
            };
        }
        let newline = available.iter().position(|byte| *byte == b'\n');
        let count = newline.map_or(available.len(), |index| index + 1);
        if frame.len().saturating_add(count) > MAX_FRAME_BYTES + 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "IPC frame too large",
            ));
        }
        frame.extend_from_slice(&available[..count]);
        reader.consume(count);
        if newline.is_some() {
            frame.pop();
            if frame.len() > MAX_FRAME_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "IPC frame too large",
                ));
            }
            return Ok(Some(frame));
        }
    }
}

fn write_message(writer: &mut impl Write, message: &CognitiveMessage) -> io::Result<()> {
    let mut frame = serde_json::to_vec(message)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    if frame.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "IPC frame too large",
        ));
    }
    frame.push(b'\n');
    writer.write_all(&frame)?;
    writer.flush()
}
