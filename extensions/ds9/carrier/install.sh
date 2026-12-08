set -e
home=/home/agent/.mozaic
node=v22.12.0
adapter=${1:-0.115.0}
case "$(uname -m)" in aarch64|arm64) arch=arm64 ;; *) arch=x64 ;; esac
mkdir -p "$home"
if [ ! -x "$home/node/bin/node" ]; then
  curl -fsSL "https://nodejs.org/dist/$node/node-$node-linux-$arch.tar.gz" -o /tmp/node.tgz
  mkdir -p "$home/node" && tar -xzf /tmp/node.tgz -C "$home/node" --strip-components 1 && rm /tmp/node.tgz
fi
export PATH="$home/node/bin:$PATH"
dir="$home/adapters/$adapter-bundled"
if [ ! -f "$dir/node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js" ]; then
  mkdir -p "$dir" && echo '{"private":true}' > "$dir/package.json"
  npm install --silent --no-audit --no-fund --prefix "$dir" "@agentclientprotocol/claude-agent-acp@$adapter"
fi
echo "ok $(node --version) adapter $adapter"
