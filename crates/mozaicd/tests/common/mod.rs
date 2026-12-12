#![allow(dead_code)]

use std::path::Path;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use mozaic_window::{Key, KeyName, KeyPress, Mods, Request, Text, ToDaemon, ToWindow, Watch};
use mozaicd::Paths;
use serde_json::Value;
use tempfile::TempDir;
use tokio::net::UnixStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

pub enum Received {
    Text(ToWindow),
    Frame(Vec<u8>),
}

pub fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

pub fn rebuild_reactor(extension: &Path) {
    let path = extension.join("reactor.wasm");
    let mut wasm = std::fs::read(&path).unwrap();
    wasm.extend_from_slice(&[0, 6, 5, b'b', b'u', b'i', b'l', b't']);
    std::fs::write(path, wasm).unwrap();
}

pub fn repo() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn built(path: &str) -> std::path::PathBuf {
    std::env::var_os("MOZAIC_BUILT")
        .map_or_else(|| repo().join("target"), std::path::PathBuf::from)
        .join(path)
}

pub struct Daemon {
    pub paths: Paths,
    pub thread: Option<JoinHandle<anyhow::Result<()>>>,
    pub dir: TempDir,
}

impl Daemon {
    pub fn start() -> Self {
        Self::start_with(tempfile::tempdir().unwrap(), |_| {})
    }

    pub fn start_with(dir: TempDir, adjust: impl FnOnce(&mut Paths)) -> Self {
        let mut paths = Paths::under(dir.path(), &repo());
        paths.builtins = built("extensions");
        paths.compiled = built("compiled");
        adjust(&mut paths);
        let mut daemon = Daemon {
            thread: Some(spawn(paths.clone())),
            paths,
            dir,
        };
        daemon.wait_until_serving();
        daemon
    }

    pub fn wait_until_serving(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(60);
        while std::os::unix::net::UnixStream::connect(self.paths.socket()).is_err() {
            if self.thread.as_ref().is_some_and(JoinHandle::is_finished) {
                panic!("the daemon stopped before serving: {:?}", self.join());
            }
            assert!(
                Instant::now() < deadline,
                "the daemon never started serving"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn join(&mut self) -> anyhow::Result<()> {
        self.thread.take().unwrap().join().unwrap()
    }

    pub fn restart(&mut self) {
        self.stop();
        self.thread = Some(spawn(self.paths.clone()));
        self.wait_until_serving();
    }

    fn stop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let socket = self.paths.socket();
            drop(
                std::thread::spawn(move || {
                    tokio::runtime::Runtime::new().unwrap().block_on(async {
                        if let Ok(mut client) = Client::connect(&socket).await {
                            client.send(&ToDaemon::Stop).await;
                        }
                    });
                })
                .join(),
            );
            drop(thread.join());
        }
    }
}

pub fn reboot_shells(dir: &Path) {
    end_held(dir);
    let deadline = Instant::now() + Duration::from_secs(60);
    while std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some()) {
        assert!(Instant::now() < deadline, "the shells' holders never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn end_held(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if let Ok(mut held) = std::os::unix::net::UnixStream::connect(entry.path()) {
            drop(mozaic_holder::ToHolder::End.write(&mut held));
        }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.stop();
        end_held(&self.paths.held());
    }
}

pub fn spawn(paths: Paths) -> JoinHandle<anyhow::Result<()>> {
    std::thread::spawn(move || tokio::runtime::Runtime::new()?.block_on(mozaicd::serve(paths)))
}

pub struct Client {
    socket: WebSocketStream<UnixStream>,
    pub patience: Duration,
}

impl Client {
    pub async fn connect(path: &Path) -> anyhow::Result<Self> {
        let stream = UnixStream::connect(path).await?;
        let (socket, _) = tokio_tungstenite::client_async("ws://mozaicd/", stream).await?;
        Ok(Client {
            socket,
            patience: Duration::from_secs(60),
        })
    }

    pub async fn send(&mut self, message: &ToDaemon) {
        self.send_text(serde_json::to_string(message).unwrap())
            .await;
    }

    pub async fn send_text(&mut self, text: String) {
        self.socket.send(Message::Text(text.into())).await.unwrap();
    }

    pub async fn receive(&mut self) -> ToWindow {
        loop {
            if let Received::Text(message) = self.next().await {
                return message;
            }
        }
    }

    pub async fn next(&mut self) -> Received {
        loop {
            let message = tokio::time::timeout(self.patience, self.socket.next())
                .await
                .expect("the daemon never answered")
                .unwrap()
                .unwrap();
            match message {
                Message::Text(text) => return Received::Text(serde_json::from_str(&text).unwrap()),
                Message::Binary(bytes) => return Received::Frame(bytes.to_vec()),
                _ => {}
            }
        }
    }

    pub async fn until<T>(&mut self, mut found: impl FnMut(&ToWindow) -> Option<T>) -> T {
        loop {
            if let Received::Text(message) = self.next().await
                && let Some(value) = found(&message)
            {
                return value;
            }
        }
    }
}

pub const NONE: Mods = Mods {
    shift: false,
    alt: false,
    ctrl: false,
};

pub async fn open(client: &mut Client, stream: Option<&str>) -> String {
    open_in(client, stream, None).await
}

const OPENING: u32 = 900;

pub async fn open_in(client: &mut Client, stream: Option<&str>, cwd: Option<&str>) -> String {
    let stream = stream.map_or_else(
        || format!("terminal:{}", ulid::Ulid::generate()),
        str::to_owned,
    );
    let payload = serde_json::json!({"columns": 100, "rows": 30, "cwd": cwd});
    let reply = ask(client, OPENING, &stream, "mozaic:terminal/open", payload).await;
    assert_eq!(reply["_tag"], "ok", "opening {stream}: {reply}");
    stream
}

pub async fn watch(client: &mut Client, id: u32, stream: &str, query: &str, args: Value) {
    client
        .send(&ToDaemon::Watch(Watch {
            id,
            strm: stream.into(),
            query: query.into(),
            args: args.to_string(),
        }))
        .await;
}

pub async fn answer_where(client: &mut Client, id: u32, found: impl Fn(&Value) -> bool) -> Value {
    client
        .until(|message| match message {
            ToWindow::Answer(answer) if answer.id == id => {
                let value: Value = serde_json::from_str(&answer.answer).unwrap();
                found(&value).then_some(value)
            }
            _ => None,
        })
        .await
}

pub async fn run(client: &mut Client, stream: &str, command: &str) {
    client
        .send(&ToDaemon::Text(Text {
            strm: stream.into(),
            text: command.into(),
            paste: false,
        }))
        .await;
    client
        .send(&ToDaemon::Key(KeyPress {
            strm: stream.into(),
            key: Key::Named {
                value: KeyName::Enter,
            },
            mods: NONE,
        }))
        .await;
}

pub async fn ask(
    client: &mut Client,
    id: u32,
    stream: &str,
    type_name: &str,
    payload: Value,
) -> Value {
    client
        .send(&ToDaemon::Request(Request {
            id,
            strm: stream.into(),
            typ: type_name.into(),
            payload: payload.to_string(),
        }))
        .await;
    client
        .until(|message| match message {
            ToWindow::Replied(replied) if replied.id == id => {
                Some(serde_json::from_str(&replied.reply).unwrap())
            }
            _ => None,
        })
        .await
}

pub async fn last_turn_where(
    client: &mut Client,
    id: u32,
    found: impl Fn(&Value) -> bool,
) -> Value {
    let turns = answer_where(client, id, |turns| {
        turns
            .as_array()
            .and_then(|turns| turns.last())
            .is_some_and(&found)
    })
    .await;
    turns.as_array().unwrap().last().unwrap().clone()
}
